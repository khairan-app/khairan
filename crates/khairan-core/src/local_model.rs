//! Local language model for the summaries (issue #507): the catalogue of models offered, their
//! files on disk, the download (on demand, size shown first, SHA-256 checked, cancellable,
//! removable), the helper program that runs them (`khairan-llm`) and which ones this machine can run.
//!
//! The models only write summaries: questions, correlation, action checks, project status and
//! every other agent feature need tools and stay with the user's agent (see
//! [`crate::core::AgentCapabilities`]). Nothing is downloaded at install time; nothing leaves the
//! computer at run time. The only network access is the download of a model file the user asked
//! for, from Hugging Face, with `curl` (the system's certificate settings apply, and on Windows its
//! proxy, as for the update check).
//!
//! The catalogue is data (`agent/local-models.json`, versioned): a model is added there, with
//! its URL, SHA-256, size and metadata, without code changes. An `agent/local-models.json` in the
//! data folder replaces it, like the other files of `agent/`.

use crate::core::Inner;
use crate::events::CoreEvent;
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Agent id of the local model (`agent.provider`, `agent.tiers.summary.agent`).
pub const AGENT_ID: &str = "local";

/// Catalogue format understood by this version.
const CATALOG_VERSION: u32 = 1;

/// How long an antivirus may look at a model that was just downloaded, which weighs gigabytes, before
/// it can be put in its place, or deleted ([`crate::paths::rename_if_within`]).
const LOOKED_AT: Duration = Duration::from_secs(60);

const BUILTIN_CATALOG: &str = include_str!("../../../agent/local-models.json");

/// Quality measured by the evaluation of `docs/local-model.md` on the synthetic daily meeting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quality {
    /// Overall score, 0 to 100.
    pub score: f32,
    /// The model passed the documented threshold.
    pub passed: bool,
    /// Minutes for the 45-minute fixture on the reference machine.
    pub minutes: Option<f32>,
    /// Where it was measured (machine, date).
    pub measured_on: String,
}

/// A model Khairan can download and run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
    /// Model family (`Ministral 3`, `Qwen3`…): Settings groups the catalogue by it.
    #[serde(default)]
    pub family: String,
    /// `fast`, `balanced` or `best`.
    pub size_class: String,
    /// File name on disk.
    pub file: String,
    pub url: String,
    pub sha256: String,
    /// Size in bytes.
    pub size: u64,
    pub license: String,
    pub author: String,
    /// Languages it writes well (ISO 639-1).
    pub languages: Vec<String>,
    /// Billions of parameters.
    pub params_b: f32,
    /// Memory needed to run it with a long meeting in context (GiB).
    pub min_ram_gb: u32,
    /// Context window used for a summary (tokens).
    pub n_ctx: u32,
    /// `None`: not measured yet.
    pub quality: Option<Quality>,
}

#[derive(Debug, Clone, Deserialize)]
struct CatalogFile {
    version: u32,
    default: String,
    models: Vec<CatalogModel>,
}

impl CatalogModel {
    /// Tested, and under the threshold: never advised, and offered only to who has it already.
    fn failed(&self) -> bool {
        self.quality.as_ref().is_some_and(|q| !q.passed)
    }
}

/// An entry is usable: a file name without a path, an https URL, a SHA-256, a size.
fn valid_entry(m: &CatalogModel) -> bool {
    !m.id.is_empty()
        && m.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_')
        && m.file.ends_with(".gguf")
        && !m.file.contains(['/', '\\'])
        && !m.file.starts_with('.')
        && m.url.starts_with("https://")
        && m.sha256.len() == 64
        && m.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        && m.size > 0
        && m.n_ctx >= 4096
}

fn parse_catalog(text: &str) -> Option<(String, Vec<CatalogModel>)> {
    let f: CatalogFile = serde_json::from_str(text).ok()?;
    if f.version != CATALOG_VERSION {
        return None;
    }
    let models: Vec<CatalogModel> = f
        .models
        .into_iter()
        .filter(valid_entry)
        .map(|mut m| {
            m.sha256 = m.sha256.to_ascii_lowercase();
            m
        })
        .collect();
    if models.is_empty() {
        return None;
    }
    let default = if models.iter().any(|m| m.id == f.default) { f.default } else { models[0].id.clone() };
    Some((default, models))
}

/// Default model id and the models offered: the data folder's catalogue when it reads, else the
/// built-in one.
pub fn catalog() -> (String, Vec<CatalogModel>) {
    let custom = std::fs::read_to_string(crate::paths::home().join("agent").join("local-models.json")).ok();
    if let Some(c) = custom.as_deref().and_then(parse_catalog) {
        return c;
    }
    parse_catalog(BUILTIN_CATALOG).unwrap_or_default()
}

/// The model `id`; when none is chosen (or the catalogue no longer offers it), see [`unchosen`].
pub(crate) fn model(id: &str) -> Option<CatalogModel> {
    let (default, models) = catalog();
    models.iter().find(|m| m.id == id).or_else(|| unchosen(&default, &models, &machine(), installed)).cloned()
}

/// The model used when none is chosen: the default when it is already downloaded, else the
/// recommended one, else (nothing fits) the default.
fn unchosen<'a>(
    default: &str,
    models: &'a [CatalogModel],
    hw: &Machine,
    installed: impl Fn(&CatalogModel) -> bool,
) -> Option<&'a CatalogModel> {
    let usual = models.iter().find(|m| m.id == default);
    usual.filter(|m| installed(m)).or_else(|| recommended(default, models, hw)).or(usual)
}

/// The model to advise on this machine, among those it can run: the one with the best score of those
/// tested and passed, then the default, then the best one (size class, then the default's family,
/// then the catalogue's order). `None`: none can run.
fn recommended<'a>(default: &str, models: &'a [CatalogModel], hw: &Machine) -> Option<&'a CatalogModel> {
    let usual = models.iter().find(|m| m.id == default);
    let rank = |m: &CatalogModel| {
        let class = match m.size_class.as_str() {
            "best" => 0,
            "balanced" => 1,
            "fast" => 2,
            _ => 3,
        };
        (m.id != default, class, usual.is_none_or(|u| u.family != m.family))
    };
    // Untested: under every score.
    let score = |m: &CatalogModel| m.quality.as_ref().map_or(-1.0, |q| q.score);
    models
        .iter()
        .filter(|m| verdict(m, hw) != "insufficient" && !m.failed())
        .min_by(|a, b| score(b).total_cmp(&score(a)).then_with(|| rank(a).cmp(&rank(b))))
}

/// Folder of the downloaded models: `<data>/models/llm`.
pub(crate) fn models_dir() -> PathBuf {
    crate::paths::home().join("models").join("llm")
}

pub(crate) fn model_path(m: &CatalogModel) -> PathBuf {
    models_dir().join(&m.file)
}

fn partial_path(m: &CatalogModel) -> PathBuf {
    models_dir().join(format!("{}.part", m.file))
}

/// Record of a model file whose SHA-256 was checked: `<file>.verified`, with the checksum, the
/// size and the modification time it was checked at.
fn marker_path(m: &CatalogModel) -> PathBuf {
    models_dir().join(format!("{}.verified", m.file))
}

fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let md = std::fs::metadata(path).ok()?;
    let mtime = md.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    md.is_file().then_some((md.len(), mtime))
}

fn write_marker(m: &CatalogModel) -> Result<()> {
    let (size, mtime) = file_stamp(&model_path(m)).context("modèle local non téléchargé : Réglages → Agent IA → Modèle local")?;
    let marker = serde_json::json!({ "sha256": m.sha256, "size": size, "mtime": mtime });
    crate::paths::write_private(&marker_path(m), marker.to_string().as_bytes())?;
    Ok(())
}

/// The model's file is there, with the size, checksum and modification time recorded when it was
/// downloaded and checked: a file replaced or changed since is not used.
pub(crate) fn installed(m: &CatalogModel) -> bool {
    let Some((size, mtime)) = file_stamp(&model_path(m)) else { return false };
    let Some(marker) = std::fs::read_to_string(marker_path(m)).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else {
        return false;
    };
    size == m.size && marker["sha256"] == m.sha256 && marker["size"] == size && marker["mtime"] == mtime
}

/// Shown to the user: a model that failed the test only where it is already downloaded.
pub(crate) fn offered(m: &CatalogModel) -> bool {
    !m.failed() || installed(m)
}

/// Checks the SHA-256 of a model file put in place by hand (tests, evaluation, a copy from
/// another computer) and records it: `true` when it matches the catalogue.
pub fn verify_installed(id: &str) -> Result<bool> {
    let m = catalog_model(id)?;
    if sha256_file(&model_path(&m))? != m.sha256 {
        return Ok(false);
    }
    write_marker(&m)?;
    Ok(true)
}

/// The catalogue comes from the data folder (`agent/local-models.json`), not from Khairan.
pub(crate) fn catalog_overridden() -> bool {
    std::fs::read_to_string(crate::paths::home().join("agent").join("local-models.json")).ok().and_then(|t| parse_catalog(&t)).is_some()
}

/// The helper program, as installed with Khairan: `khairan-llm` next to the running program (app
/// bundle, Linux install folder, `.deb`), or in the app's install folders (the CLI in
/// `~/.local/bin`). A development build (debug assertions on) also takes `KHAIRAN_LLM`, the Cargo
/// binary `khairan-llm-runner` next to it, and the `PATH`: a release build never runs a helper
/// found elsewhere.
pub(crate) fn helper() -> Option<PathBuf> {
    let dev = cfg!(debug_assertions);
    #[cfg(test)]
    if let Some(helper) = pretend::HELPER.with_borrow(Clone::clone) {
        return Some(helper);
    }
    if dev && let Some(p) = crate::paths::env_var_os("LLM") {
        return Some(PathBuf::from(p));
    }
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let mut candidates = vec![];
    if let Some(d) = &exe_dir {
        // The Cargo binary first: in a development build, `tauri-build` leaves the placeholder
        // of `bundle.externalBin` as `khairan-llm` next to it.
        if dev {
            candidates.push(d.join(crate::paths::exe_name("khairan-llm-runner")));
        }
        candidates.push(d.join(crate::paths::exe_name("khairan-llm")));
    }
    if let Some(h) = dirs::home_dir() {
        candidates.push(h.join(".local/lib/khairan").join(crate::paths::exe_name("khairan-llm")));
        // Installs made before the rename (Sténo 1.x).
        candidates.push(h.join(".local/lib/steno").join(crate::paths::exe_name("steno-llm")));
        if cfg!(target_os = "macos") {
            candidates.push(h.join("Applications/Khairan.app/Contents/MacOS/khairan-llm"));
            candidates.push(h.join("Applications/Steno.app/Contents/MacOS/steno-llm"));
        }
    }
    candidates.push(PathBuf::from("/Applications/Khairan.app/Contents/MacOS/khairan-llm"));
    candidates.push(PathBuf::from("/Applications/Steno.app/Contents/MacOS/steno-llm"));
    candidates.into_iter().find(|p| p.is_file()).or_else(|| if dev { crate::paths::resolve_program("khairan-llm").ok() } else { None })
}

#[cfg(test)]
mod pretend {
    thread_local!(pub(super) static HELPER: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) });
}

/// Unit tests: the helper counts as installed on this test's thread. It is never started.
#[cfg(test)]
pub(crate) fn pretend_helper() {
    pretend::HELPER.set(Some(PathBuf::from("khairan-llm")));
}

/// Unit tests: the helper of this test's thread is the program at `path` (a fake one).
#[cfg(all(test, unix))]
pub(crate) fn pretend_helper_at(path: PathBuf) {
    pretend::HELPER.set(Some(path));
}

/// This machine.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Machine {
    pub ram_gb: Option<u32>,
    pub cores: u32,
    /// Apple Silicon: the model runs on the GPU (Metal).
    pub apple_silicon: bool,
    /// x86-64 CPU with AVX2 and FMA, which the helper needs (`false` on an older CPU).
    pub cpu_supported: bool,
}

/// Total memory in GiB, from `MemTotal` of `/proc/meminfo`.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_meminfo(text: &str) -> Option<u32> {
    let kb: u64 = text.lines().find_map(|l| l.strip_prefix("MemTotal:"))?.trim().trim_end_matches("kB").trim().parse().ok()?;
    u32::try_from(kb.div_ceil(1024 * 1024)).ok()
}

#[cfg(target_os = "linux")]
fn total_ram_gb() -> Option<u32> {
    parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

#[cfg(target_os = "macos")]
fn total_ram_gb() -> Option<u32> {
    // Asked once: `model` reads it, often, when no model is chosen.
    static RAM: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *RAM.get_or_init(|| {
        let out = crate::paths::command("sysctl").args(["-n", "hw.memsize"]).output().ok()?;
        let bytes: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
        u32::try_from(bytes.div_ceil(1024 * 1024 * 1024)).ok()
    })
}

#[cfg(windows)]
fn total_ram_gb() -> Option<u32> {
    u32::try_from(crate::win32::total_memory_bytes()?.div_ceil(1024 * 1024 * 1024)).ok()
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn total_ram_gb() -> Option<u32> {
    None
}

/// The CPU has the instructions the helper was built for (AVX2 and FMA on x86-64).
#[cfg(target_arch = "x86_64")]
fn cpu_supported() -> bool {
    std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")
}

#[cfg(not(target_arch = "x86_64"))]
fn cpu_supported() -> bool {
    true
}

pub(crate) fn machine() -> Machine {
    Machine {
        ram_gb: total_ram_gb(),
        cores: u32::try_from(std::thread::available_parallelism().map_or(1, |n| n.get())).unwrap_or(u32::MAX),
        apple_silicon: cfg!(all(target_os = "macos", target_arch = "aarch64")),
        cpu_supported: cpu_supported(),
    }
}

/// Time to write the summary of a 45-minute meeting (about 14 000 tokens read, 3 000 written,
/// self-check included), from throughputs measured on the reference machines of
/// `docs/local-model.md`, scaled by the model size and the number of cores.
pub(crate) fn estimate_minutes(m: &CatalogModel, apple_silicon: bool, cores: u32) -> u32 {
    let (read_tok, written_tok) = (14_000.0_f32, 3_000.0_f32);
    let scale = (m.params_b / 8.0).max(0.1);
    let (read_rate, write_rate) = if apple_silicon {
        // M1-class GPU, 8B Q4: ≈ 250 tokens/s read, ≈ 15 tokens/s written.
        (250.0 / scale, 15.0 / scale)
    } else {
        // CPU with AVX2, 8B Q4, per 4 cores: ≈ 20 tokens/s read, ≈ 3 tokens/s written.
        let c = (cores.clamp(2, 16) as f32) / 4.0;
        (20.0 * c / scale, 3.0 * c.sqrt() / scale)
    };
    let seconds = read_tok / read_rate + written_tok / write_rate;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positive rates give a positive, finite estimate, and a float-to-integer `as` saturates"
    )]
    let minutes = (seconds / 60.0).ceil() as u32;
    minutes
}

/// Whether this machine can run `m`: `ok`, `slow` (on the CPU, minutes per meeting) or
/// `insufficient` (not enough memory, or a CPU without AVX2).
pub(crate) fn verdict(m: &CatalogModel, hw: &Machine) -> &'static str {
    if !hw.cpu_supported || hw.ram_gb.is_some_and(|r| r < m.min_ram_gb) {
        "insufficient"
    } else if hw.apple_silicon {
        "ok"
    } else {
        "slow"
    }
}

/// A catalogue entry with its state on this machine.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LocalModelEntry {
    #[serde(flatten)]
    pub model: CatalogModel,
    pub installed: bool,
    /// `ok`, `slow` (on the CPU) or `insufficient` on this machine.
    pub verdict: String,
    /// Estimated minutes for a 45-minute meeting (`None` when it cannot run).
    pub minutes_per_meeting: Option<u32>,
}

/// Download in progress (one at a time).
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Download {
    pub model: String,
    pub received: u64,
    pub total: u64,
    /// `downloading`, `verifying`, `done`, `failed` or `cancelled`.
    pub state: String,
    pub error: Option<String>,
}

impl Download {
    fn goes_on(&self) -> bool {
        matches!(self.state.as_str(), "downloading" | "verifying")
    }
}

/// The catalogue, the model chosen in the settings and this machine, for Settings and `khairan doctor`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LocalModelStatus {
    /// Model chosen in the settings (`agent.local_model`); with none, the default one when it is
    /// downloaded, else the recommended one.
    pub active: String,
    /// The model advised for this machine; `None` when it can run none.
    pub recommended: Option<String>,
    pub models: Vec<LocalModelEntry>,
    /// The helper program was found (it ships with the app).
    pub helper: bool,
    pub machine: Machine,
    pub download: Option<Download>,
    /// The catalogue is the data folder's `agent/local-models.json`, not Khairan's own.
    pub catalog_overridden: bool,
}

pub(crate) fn status(inner: &Inner) -> LocalModelStatus {
    let hw = machine();
    let (default, models) = catalog();
    let recommended = recommended(&default, &models, &hw).map(|m| m.id.clone());
    let active = model(&inner.settings().agent.local_model).map(|m| m.id).unwrap_or_default();
    LocalModelStatus {
        active,
        recommended,
        models: models
            .into_iter()
            .filter(offered)
            .map(|m| {
                let v = verdict(&m, &hw);
                LocalModelEntry {
                    installed: installed(&m),
                    verdict: v.into(),
                    minutes_per_meeting: (v != "insufficient").then(|| estimate_minutes(&m, hw.apple_silicon, hw.cores)),
                    model: m,
                }
            })
            .collect(),
        helper: helper().is_some(),
        machine: hw,
        download: inner.local_download.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(d, _)| d.clone()),
        catalog_overridden: catalog_overridden(),
    }
}

/// SHA-256 of a file, hex.
fn sha256_file(path: &Path) -> Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Keeps where a download is, and tells it. Cancelled, it only says so, and only when no other one took its place.
fn set_download(inner: &Inner, d: Download, cancel: &CancellationToken) {
    let mut current = inner.local_download.lock().unwrap_or_else(|e| e.into_inner());
    // [`delete`] cancels under this lock.
    if cancel.is_cancelled() && (d.state != "cancelled" || taken_since(&current)) {
        return;
    }
    *current = Some((d.clone(), cancel.clone()));
    drop(current);
    inner.emit(CoreEvent::LocalModel(d));
}

/// Whether another download was started since the one that was cancelled.
fn taken_since(current: &Option<(Download, CancellationToken)>) -> bool {
    current.as_ref().is_some_and(|(_, its)| !its.is_cancelled())
}

/// Removes the partial file of a cancelled download, as soon as nobody holds it any more, unless another download of the
/// same model, started since, goes on from there.
async fn clean_up(inner: &Inner, m: &CatalogModel) {
    let start = std::time::Instant::now();
    let remove = || {
        let current = inner.local_download.lock().unwrap_or_else(|e| e.into_inner());
        let goes_on = current.as_ref().is_some_and(|(d, its)| d.model == m.id && !its.is_cancelled());
        if goes_on { Ok(()) } else { std::fs::remove_file(partial_path(m)) }
    };
    loop {
        match remove() {
            Err(e) if crate::paths::may_be_held(&e) && start.elapsed() < LOOKED_AT => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            // Of no harm: the next download of this model goes on from there.
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return tracing::warn!("partial file of {} not removed: {e}", m.id),
            _ => return,
        }
    }
}

fn given_up() -> anyhow::Error {
    anyhow!("téléchargement annulé")
}

/// Puts a file that was checked in its place, unless the download is cancelled first: whether it did.
async fn put_in_place(m: &CatalogModel, cancel: &CancellationToken) -> Result<bool> {
    let (part, place, cancel) = (partial_path(m), model_path(m), cancel.clone());
    let put = move || crate::paths::rename_if_within(&part, &place, LOOKED_AT, || !cancel.is_cancelled());
    Ok(tokio::task::spawn_blocking(put).await??)
}

fn catalog_model(id: &str) -> Result<CatalogModel> {
    catalog()
        .1
        .into_iter()
        .find(|m| m.id == id)
        .with_context(|| format!("modèle local inconnu : {}", crate::prompts::sanitize_inline(id, 60)))
}

/// Starts downloading the model `id` (nothing if it is already there; refused while another one
/// is being downloaded). Progress comes as `steno://local-model` events.
pub(crate) fn start_download(inner: std::sync::Arc<Inner>, id: &str) -> Result<LocalModelStatus> {
    let m = catalog_model(id)?;
    if installed(&m) {
        return Ok(status(&inner));
    }
    start(inner, m, crate::paths::resolve_program("curl").context("curl introuvable")?)
}

fn start(inner: std::sync::Arc<Inner>, m: CatalogModel, curl: PathBuf) -> Result<LocalModelStatus> {
    crate::paths::create_private_dir(&models_dir())?;
    let received = std::fs::metadata(partial_path(&m)).map(|md| md.len()).unwrap_or(0);
    // Room for the rest of the file, and 1 GB to spare.
    if let Some(free) = available_bytes(&models_dir())
        && free < m.size.saturating_sub(received) + 1_000_000_000
    {
        bail!("espace disque insuffisant pour le modèle local ({:.1} Go nécessaires)", m.size as f64 / 1e9);
    }
    let cancel = CancellationToken::new();
    let first = Download { model: m.id.clone(), received, total: m.size, state: "downloading".into(), error: None };
    {
        // Checked and set under one lock: two clicks never start two downloads of the same file.
        let mut current = inner.local_download.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((d, _)) = current.as_ref().filter(|(d, _)| d.goes_on()) {
            if d.model == m.id {
                drop(current);
                return Ok(status(&inner));
            }
            bail!("un autre modèle local est en cours de téléchargement");
        }
        *current = Some((first.clone(), cancel.clone()));
    }
    inner.emit(CoreEvent::LocalModel(first));
    let task_inner = inner.clone();
    inner.tasks.spawn(async move {
        let result = download(&task_inner, &m, &curl, khairan_protocol::proxy::for_url, &cancel).await;
        let mut d = Download { model: m.id.clone(), received: 0, total: m.size, state: String::new(), error: None };
        match result {
            Ok(()) => {
                d.received = m.size;
                d.state = "done".into();
            }
            Err(_) if cancel.is_cancelled() => d.state = "cancelled".into(),
            Err(e) => {
                tracing::warn!("local model download failed: {e:#}");
                d.state = "failed".into();
                d.error = Some(crate::i18n_messages::localize(task_inner.lang(), &format!("{e:#}")));
            }
        }
        set_download(&task_inner, d, &cancel);
    });
    Ok(status(&inner))
}

/// Free space of the file system holding `dir`, from `df -Pk` (`None` when it cannot tell).
#[cfg(not(windows))]
pub(crate) fn available_bytes(dir: &Path) -> Option<u64> {
    let out = crate::paths::command("df").arg("-Pk").arg(dir).output().ok()?;
    parse_df(&String::from_utf8_lossy(&out.stdout))
}

/// Free space for this user on the volume holding `dir` (`None` when it cannot tell).
#[cfg(windows)]
pub(crate) fn available_bytes(dir: &Path) -> Option<u64> {
    crate::win32::available_bytes(dir)
}

/// Available kilobytes of `df -Pk`'s second line (fourth column), in bytes.
#[cfg(any(not(windows), test))]
pub(crate) fn parse_df(text: &str) -> Option<u64> {
    let kb: u64 = text.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb * 1024)
}

/// curl arguments: https only (redirects included), no URL globbing, no user `.curlrc` (`-q`,
/// first), at most the catalogue's size, resuming a partial file (`-C -`). No `--retry`: curl then
/// throws away what it had just received, [`download`] goes on from there.
pub(crate) fn curl_args(m: &CatalogModel, part: &Path) -> Vec<std::ffi::OsString> {
    let mut v: Vec<std::ffi::OsString> =
        ["-q", "-fsSL", "--proto", "=https", "--proto-redir", "=https", "--globoff", "--max-filesize"].iter().map(Into::into).collect();
    v.push(m.size.to_string().into());
    v.extend(crate::paths::CURL_OPTIONS.iter().chain(crate::paths::CURL_GIVES_UP).map(Into::into));
    v.extend(["-C".into(), "-".into(), "-o".into(), part.as_os_str().to_owned(), m.url.clone().into()]);
    v
}

/// curl's exit codes when it is the network that stopped it, and not the file or the disk: no address, no connection, an
/// answer that is an error, a transfer that was cut or went silent.
const NETWORK_STOPS: &[i32] = &[5, 6, 7, 16, 18, 22, 28, 35, 52, 55, 56, 92];

/// Seconds waited before each new attempt, as long as they bring nothing: a computer that wakes up takes a while to find
/// a network again. A download that never received anything has the first three only: its user is told sooner.
const PAUSES: [u64; 5] = [1, 2, 4, 8, 16];

fn in_progress(m: &CatalogModel, received: u64, state: &str) -> Download {
    Download { model: m.id.clone(), received, total: m.size, state: state.into(), error: None }
}

fn size_of(file: &Path) -> u64 {
    std::fs::metadata(file).map(|md| md.len()).unwrap_or(0)
}

/// One `curl`, to its end: how it ended, and what it said.
async fn run_curl(
    inner: &Inner,
    m: &CatalogModel,
    curl: &Path,
    part: &Path,
    proxy: impl FnOnce(&str) -> Option<String> + Send + 'static,
    cancel: &CancellationToken,
) -> Result<(std::process::ExitStatus, String)> {
    let url = m.url.clone();
    // Windows may take long to say it.
    let asked = tokio::task::spawn_blocking(move || proxy(&url));
    let Some(proxy) = cancel.run_until_cancelled(asked).await else { return Err(given_up()) };
    let mut child = crate::paths::async_command(curl)
        .args(curl_args(m, part))
        .args(crate::paths::curl_through(proxy?))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("téléchargement du modèle local impossible")?;
    let status = loop {
        tokio::select! {
            s = child.wait() => break s?,
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                return Err(given_up());
            }
            _ = tokio::time::sleep(Duration::from_millis(700)) => {
                let received = size_of(part);
                if received > m.size {
                    let _ = child.kill().await;
                    let _ = std::fs::remove_file(part);
                    bail!("fichier du modèle local corrompu (somme de contrôle différente) : téléchargez-le à nouveau");
                }
                set_download(inner, in_progress(m, received, "downloading"), cancel);
            }
        }
    };
    let mut said = String::new();
    if let Some(mut e) = child.stderr.take() {
        use tokio::io::AsyncReadExt;
        let _ = e.read_to_string(&mut said).await;
    }
    Ok((status, crate::prompts::sanitize_inline(said.trim(), 300)))
}

/// Downloads the model and checks it. Cancelled, whatever ended it, it leaves nothing behind.
async fn download(
    inner: &Inner,
    m: &CatalogModel,
    curl: &Path,
    proxy: impl Fn(&str) -> Option<String> + Clone + Send + 'static,
    cancel: &CancellationToken,
) -> Result<()> {
    let done = receive(inner, m, curl, proxy, cancel).await;
    if done.is_err() && cancel.is_cancelled() {
        clean_up(inner, m).await;
    }
    done
}

/// Receives the model, from where a partial file ends, and checks it. Goes on by itself when the network stops it.
/// `proxy` says which one leads to an address, asked before each attempt: the network may be another one since the last.
async fn receive(
    inner: &Inner,
    m: &CatalogModel,
    curl: &Path,
    proxy: impl Fn(&str) -> Option<String> + Clone + Send + 'static,
    cancel: &CancellationToken,
) -> Result<()> {
    let part = partial_path(m);
    let at_first = size_of(&part);
    let mut waited = 0;
    loop {
        let before = size_of(&part);
        let (status, said) = run_curl(inner, m, curl, &part, proxy.clone(), cancel).await?;
        if status.success() {
            break;
        }
        let received = size_of(&part);
        if received > before {
            waited = 0;
        }
        let attempts = if received > at_first { PAUSES.len() } else { 3 };
        // A proxy that asks who the user is would only ask again.
        let by_the_network = status.code().is_some_and(|c| NETWORK_STOPS.contains(&c)) && !crate::paths::proxy_asks_who(&said);
        if waited == attempts || !by_the_network {
            bail!("téléchargement du modèle local impossible : {}", crate::paths::why_curl_failed(&said));
        }
        tracing::warn!("local model download stopped by the network at {received} of {} bytes, tried again: {said}", m.size);
        tokio::select! {
            _ = cancel.cancelled() => return Err(given_up()),
            _ = tokio::time::sleep(Duration::from_secs(PAUSES[waited])) => waited += 1,
        }
    }
    set_download(inner, in_progress(m, m.size, "verifying"), cancel);
    let path = part.clone();
    let sum = tokio::task::spawn_blocking(move || sha256_file(&path)).await??;
    if cancel.is_cancelled() {
        return Err(given_up());
    }
    if sum != m.sha256 {
        let _ = std::fs::remove_file(&part);
        bail!("fichier du modèle local corrompu (somme de contrôle différente) : téléchargez-le à nouveau");
    }
    if !put_in_place(m, cancel).await? {
        return Err(given_up());
    }
    write_marker(m)?;
    tracing::info!("local model {} downloaded and checked", m.id);
    Ok(())
}

/// Removes a model's file, and stops its download.
pub(crate) fn delete(inner: &Inner, id: &str) -> Result<LocalModelStatus> {
    let m = catalog_model(id)?;
    let mut stopped = false;
    {
        let mut current = inner.local_download.lock().unwrap_or_else(|e| e.into_inner());
        if current.as_ref().is_some_and(|(d, _)| d.model == m.id)
            && let Some((d, cancel)) = current.take()
        {
            cancel.cancel();
            stopped = d.goes_on();
        }
    }
    for p in [model_path(&m), partial_path(&m), marker_path(&m)] {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // On Windows, `curl` still holds it: the download deletes it once it has ended it ([`clean_up`]).
            Err(e) if stopped && p == partial_path(&m) && crate::paths::may_be_held(&e) => {}
            // Windows does not delete a model that the local AI is loading, which takes some seconds. Once it writes, the file goes
            // and the text goes on to its end, as on macOS and Linux.
            Err(e) if p == model_path(&m) && crate::paths::is_held(&e) => {
                bail!("ce modèle local est en train de servir : réessayez dans un instant")
            }
            Err(e) => return Err(e).with_context(|| format!("suppression de {}", p.display())),
        }
    }
    Ok(status(inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_catalogue_is_well_formed() {
        let (default, models) = parse_catalog(BUILTIN_CATALOG).expect("built-in catalogue");
        let raw: serde_json::Value = serde_json::from_str(BUILTIN_CATALOG).unwrap();
        assert_eq!(models.len(), raw["models"].as_array().unwrap().len(), "every built-in entry is valid");
        assert!(models.len() >= 2 && models.iter().any(|m| m.id == default));
        // Two families to choose from, each with a fast, a balanced and a best option.
        for family in ["Ministral 3", "Qwen3"] {
            let mut classes: Vec<&str> = models.iter().filter(|m| m.family == family).map(|m| m.size_class.as_str()).collect();
            classes.sort_unstable();
            assert_eq!(classes, ["balanced", "best", "fast"], "{family}");
        }
        for m in &models {
            assert!(m.url.starts_with("https://huggingface.co/") && m.url.ends_with(&m.file), "{}", m.id);
            assert!(["Apache-2.0", "MIT"].contains(&m.license.as_str()), "{}: redistributable license", m.id);
            assert!(m.languages.iter().any(|l| l == "fr") && m.languages.iter().any(|l| l == "en"), "{}", m.id);
            assert!(["fast", "balanced", "best"].contains(&m.size_class.as_str()), "{}", m.id);
        }
    }

    #[test]
    fn invalid_entries_are_left_out() {
        let entry = |id: &str, file: &str, url: &str| {
            serde_json::json!({ "id": id, "name": "n", "size_class": "fast", "file": file, "url": url,
                "sha256": "a".repeat(64), "size": 1, "license": "MIT", "author": "a", "languages": ["fr"],
                "params_b": 1.0, "min_ram_gb": 1, "n_ctx": 8192, "quality": null })
        };
        let text = serde_json::json!({ "version": 1, "default": "absent", "models": [
            entry("ok", "m.gguf", "https://example.test/m.gguf"),
            entry("path", "../m.gguf", "https://example.test/m.gguf"),
            entry("http", "m.gguf", "http://example.test/m.gguf"),
            entry("bad id", "m.gguf", "https://example.test/m.gguf"),
        ]})
        .to_string();
        let (default, models) = parse_catalog(&text).unwrap();
        assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["ok"]);
        assert_eq!(default, "ok", "an unknown default falls back to the first model");
        assert!(parse_catalog(&text.replace("\"version\":1", "\"version\":2")).is_none(), "a newer format is not read");
        assert!(parse_catalog("{").is_none());
    }

    #[test]
    fn estimates_and_verdicts_follow_the_hardware() {
        let (_, models) = parse_catalog(BUILTIN_CATALOG).unwrap();
        let m = models.iter().find(|m| m.size_class == "balanced").unwrap();
        let mac = estimate_minutes(m, true, 8);
        let cpu4 = estimate_minutes(m, false, 4);
        let cpu16 = estimate_minutes(m, false, 16);
        assert!(mac < cpu16 && cpu16 < cpu4, "{mac} {cpu16} {cpu4}");
        let small = models.iter().find(|m| m.size_class == "fast").unwrap();
        assert!(estimate_minutes(small, false, 4) < cpu4);
        let hw = |ram, apple, cpu| Machine { ram_gb: Some(ram), cores: 8, apple_silicon: apple, cpu_supported: cpu };
        assert_eq!(verdict(m, &hw(16, true, true)), "ok");
        assert_eq!(verdict(m, &hw(16, false, true)), "slow");
        assert_eq!(verdict(m, &hw(8, true, true)), "insufficient", "not enough memory");
        assert_eq!(verdict(m, &hw(64, false, false)), "insufficient", "no AVX2");
    }

    fn hw(ram_gb: Option<u32>, cpu_supported: bool) -> Machine {
        Machine { ram_gb, cores: 8, apple_silicon: true, cpu_supported }
    }

    fn advised(ram_gb: Option<u32>, cpu_supported: bool) -> Option<String> {
        let (default, models) = catalog();
        recommended(&default, &models, &hw(ram_gb, cpu_supported)).map(|m| m.id.clone())
    }

    #[test]
    fn the_best_score_this_computer_can_run_is_recommended() {
        for (ram, id) in [(8, "ministral-3-3b"), (12, "qwen3-8b"), (16, "qwen3-8b"), (36, "qwen3-8b")] {
            assert_eq!(advised(Some(ram), true).as_deref(), Some(id), "{ram} GB");
        }
        assert_eq!(advised(None, true).as_deref(), Some("qwen3-8b"), "unknown memory rules nothing out");
        assert_eq!(advised(Some(7), true), None, "nothing fits");
        assert_eq!(advised(Some(36), false), None, "no AVX2");
    }

    #[test]
    fn a_model_that_failed_is_never_recommended_and_the_default_wins_a_tie() {
        let (default, mut models) = parse_catalog(BUILTIN_CATALOG).unwrap();
        let advised = |models: &[CatalogModel], ram| recommended(&default, models, &hw(Some(ram), true)).map(|m| m.id.clone());
        let tested = |score, passed| Some(Quality { score, passed, minutes: None, measured_on: "test".into() });
        for m in &mut models {
            m.quality = tested(80.0, true);
        }
        assert_eq!(advised(&models, 16), Some(default.clone()), "the same score: the default");
        let at = models.iter().position(|m| m.id == default).unwrap();
        models[at].quality = tested(99.0, false);
        assert_eq!(advised(&models, 16).as_deref(), Some("qwen3-8b"), "a good score behind a failed gate does not count");
        for m in &mut models {
            m.quality = tested(40.0, false);
        }
        assert_eq!(advised(&models, 16), None);
    }

    #[test]
    fn a_model_that_failed_is_offered_only_where_it_is_already_downloaded() {
        let core = crate::core::Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let offered = || status(&core.inner).models.into_iter().map(|e| e.model.id).collect::<Vec<_>>();
        assert!(!offered().contains(&"qwen3-4b".to_string()));
        assert!(offered().contains(&"qwen3-8b".to_string()));
        // A stand-in for the file and its checked record: nothing of 2.5 GB in a test.
        let mut catalogue: serde_json::Value = serde_json::from_str(BUILTIN_CATALOG).unwrap();
        for m in catalogue["models"].as_array_mut().unwrap() {
            m["size"] = 3.into();
        }
        let folder = crate::paths::home().join("agent");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("local-models.json"), catalogue.to_string()).unwrap();
        let m = catalog_model("qwen3-4b").unwrap();
        std::fs::create_dir_all(models_dir()).unwrap();
        std::fs::write(model_path(&m), "abc").unwrap();
        write_marker(&m).unwrap();
        assert!(offered().contains(&"qwen3-4b".to_string()), "whoever has it can still use it, or delete it");
        std::fs::remove_dir_all(models_dir()).unwrap();
        std::fs::remove_file(folder.join("local-models.json")).unwrap();
    }

    #[test]
    fn the_recommendation_follows_a_replaced_catalogue() {
        let entry = |id: &str, family: &str, class: &str, ram: u32| {
            serde_json::json!({ "id": id, "name": id, "family": family, "size_class": class, "file": format!("{id}.gguf"),
                "url": "https://example.test/m.gguf", "sha256": "a".repeat(64), "size": 1, "license": "MIT", "author": "a",
                "languages": ["fr"], "params_b": 1.0, "min_ram_gb": ram, "n_ctx": 8192, "quality": null })
        };
        let catalogue = serde_json::json!({ "version": 1, "default": "usual", "models": [
            entry("small", "A", "fast", 4),
            entry("other-family", "B", "balanced", 12),
            entry("middle", "A", "balanced", 12),
            entry("usual", "A", "best", 24),
        ]});
        let dir = crate::paths::home().join("agent");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("local-models.json"), catalogue.to_string()).unwrap();
        assert_eq!(advised(Some(36), true).as_deref(), Some("usual"));
        assert_eq!(advised(Some(16), true).as_deref(), Some("middle"), "the best class that fits, the default's family first");
        assert_eq!(advised(Some(8), true).as_deref(), Some("small"));
        // With tested models, only they are ranked, in the same order.
        let mut tested = catalogue.clone();
        for i in [0, 1, 2] {
            tested["models"][i]["quality"] = serde_json::json!({ "score": 80, "passed": true, "measured_on": "test" });
        }
        std::fs::write(dir.join("local-models.json"), tested.to_string()).unwrap();
        assert_eq!(advised(Some(36), true).as_deref(), Some("middle"), "tested before the untested default");
        assert_eq!(advised(Some(8), true).as_deref(), Some("small"));
        std::fs::remove_file(dir.join("local-models.json")).unwrap();
    }

    #[test]
    fn with_no_model_chosen_the_recommended_one_is_used_unless_the_default_is_there() {
        let (default, models) = parse_catalog(BUILTIN_CATALOG).unwrap();
        let unchosen = |ram, there: bool| unchosen(&default, &models, &hw(Some(ram), true), |_| there).map(|m| m.id.clone());
        assert_eq!(unchosen(8, false).as_deref(), Some("ministral-3-3b"));
        assert_eq!(unchosen(16, false).as_deref(), Some("qwen3-8b"));
        assert_eq!(unchosen(8, true), Some(default.clone()), "a default already downloaded stays in use");
        assert_eq!(unchosen(16, true), Some(default.clone()), "a default already downloaded stays in use");
        assert_eq!(unchosen(4, false), Some(default.clone()), "nothing fits: the default, as before");
    }

    #[test]
    fn the_catalogue_publishes_only_the_measured_scores() {
        let (_, models) = parse_catalog(BUILTIN_CATALOG).unwrap();
        let tested: Vec<_> =
            models.iter().filter_map(|m| m.quality.as_ref().map(|q| (m.id.as_str(), q.score, q.passed, q.minutes))).collect();
        // The middle one of three runs for the 8B models, one run for the others (`docs/local-model.md`).
        let measured = [
            ("ministral-3-3b", 77.5, true, Some(17.7)),
            ("ministral-3-8b", 81.0, true, Some(56.4)),
            ("qwen3-4b", 45.0, false, Some(27.8)),
            ("qwen3-8b", 96.7, true, Some(26.8)),
        ];
        assert_eq!(tested, measured);
    }

    #[test]
    fn memory_from_meminfo() {
        assert_eq!(parse_meminfo("MemTotal:       16303428 kB\nMemFree: 1 kB\n"), Some(16));
        assert_eq!(parse_meminfo("MemFree: 1 kB\n"), None);
    }

    #[test]
    fn free_space_and_curl_arguments() {
        let df = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/vda 263174212 63000000 9650000 87% /\n";
        assert_eq!(parse_df(df), Some(9_650_000 * 1024));
        assert_eq!(parse_df("garbage"), None);
        let (_, models) = parse_catalog(BUILTIN_CATALOG).unwrap();
        let args: Vec<String> = curl_args(&models[0], Path::new("/tmp/m.part")).iter().map(|a| a.to_string_lossy().to_string()).collect();
        assert_eq!(args[0], "-q", "the user's .curlrc is ignored (must come first)");
        for w in [["--proto", "=https"], ["--proto-redir", "=https"], ["--max-filesize", &models[0].size.to_string()], ["-C", "-"]] {
            assert!(args.windows(2).any(|p| p[0] == w[0] && p[1] == w[1]), "{w:?} in {args:?}");
        }
        assert!(crate::paths::CURL_GIVES_UP.iter().all(|o| args.iter().any(|a| a == o)), "a silent server is not waited for: {args:?}");
        assert!(!args.contains(&"--retry".to_string()), "curl's own attempts throw away what they had received: {args:?}");
        assert!(args.contains(&"--globoff".to_string()));
        assert!(crate::paths::CURL_OPTIONS.iter().all(|o| args.iter().any(|a| a == o)), "{args:?}");
        assert_eq!(args.last(), Some(&models[0].url));
    }

    fn core() -> crate::core::Core {
        crate::core::Core::new(crate::db::Db::open_in_memory().unwrap(), crate::core::CoreOptions::default()).unwrap()
    }

    /// A model whose file holds `text`, not downloaded yet.
    fn model_holding(text: &str) -> CatalogModel {
        use sha2::Digest;
        let mut m = parse_catalog(BUILTIN_CATALOG).unwrap().1.remove(0);
        m.size = text.len() as u64;
        m.sha256 = sha2::Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect();
        crate::paths::create_private_dir(&models_dir()).unwrap();
        m
    }

    /// A `curl` that plays `turns`, one each time it is started: what it adds to the file, then its exit code. After
    /// them, it finds no network. The second function says how many times it was started.
    #[cfg(unix)]
    fn curl_that_plays(dir: &Path, turns: &[(&str, i32)]) -> (PathBuf, impl Fn() -> usize) {
        let turns: String =
            turns.iter().enumerate().map(|(i, (text, code))| format!("{}) printf '{text}' >> \"$file\"; exit {code};;\n", i + 1)).collect();
        let script = format!(
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do [ \"$1\" = -o ] && file=$2; shift; done\necho >> \"$0.starts\"\n\
             case $(grep -c '' \"$0.starts\") in\n{turns}esac\necho 'curl: (6) Could not resolve host' >&2\nexit 6\n"
        );
        let (curl, starts) = (dir.join("curl"), dir.join("curl.starts"));
        crate::test_programs::write(&curl, &script);
        (curl, move || std::fs::read_to_string(&starts).unwrap_or_default().lines().count())
    }

    #[cfg(unix)]
    #[tokio::test(start_paused = true)]
    async fn a_download_that_is_cut_goes_on_from_where_it_was() {
        let (core, dir, m) = (core(), tempfile::tempdir().unwrap(), model_holding("abcdef"));
        // The server goes silent (28), then the network changes (56), then the rest comes.
        let (curl, starts) = curl_that_plays(dir.path(), &[("abc", 28), ("de", 56), ("f", 0)]);
        download(&core.inner, &m, &curl, |_| None, &CancellationToken::new()).await.unwrap();
        assert_eq!(std::fs::read_to_string(model_path(&m)).unwrap(), "abcdef");
        assert!(installed(&m) && starts() == 3, "{} starts", starts());
    }

    #[cfg(unix)]
    #[tokio::test(start_paused = true)]
    async fn a_download_without_a_network_ends_and_says_why() {
        let (core, dir, m) = (core(), tempfile::tempdir().unwrap(), model_holding("abcdef"));
        let (curl, starts) = curl_that_plays(dir.path(), &[]);
        let e = download(&core.inner, &m, &curl, |_| None, &CancellationToken::new()).await.unwrap_err().to_string();
        assert!(e.contains("Could not resolve host"), "{e}");
        assert_eq!(starts(), 4, "nothing came yet: told soon");
        // Half of it came, then the network is gone: longer, for a computer that wakes up. What came is kept.
        let dir = tempfile::tempdir().unwrap();
        let (curl, starts) = curl_that_plays(dir.path(), &[("abc", 56)]);
        assert!(download(&core.inner, &m, &curl, |_| None, &CancellationToken::new()).await.is_err());
        assert_eq!(starts(), 6);
        assert_eq!(std::fs::read_to_string(partial_path(&m)).unwrap(), "abc");
    }

    /// By the computer's own `curl`, which does not say it in the same words when a status is an error for it (`--fail`).
    /// Such a proxy would ask again each time.
    #[tokio::test(start_paused = true)]
    async fn a_proxy_that_asks_who_you_are_is_told_at_once() {
        use std::io::Write;
        let (core, mut m, curl) = (core(), model_holding("abcdef"), crate::paths::resolve_program("curl").unwrap());
        // Whoever runs the tests may have set some addresses to go without a proxy: nothing is there.
        m.url = "https://models.example/m.gguf".into();
        let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let place = proxy.local_addr().unwrap().to_string();
        let (tell, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in proxy.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 1024]);
                tell.send(()).unwrap();
                let answer = "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Negotiate\r\nContent-Length: 0\r\n\r\n";
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        let through = move |_: &str| Some(place.clone());
        let e = download(&core.inner, &m, &curl, through, &CancellationToken::new()).await.unwrap_err().to_string();
        assert_eq!(
            e,
            "téléchargement du modèle local impossible : le proxy de votre réseau demande de s'identifier, ce que Khairan ne sait pas faire"
        );
        assert_eq!(asked.try_iter().count(), 1);
    }

    #[cfg(unix)]
    #[tokio::test(start_paused = true)]
    async fn a_download_that_the_network_did_not_stop_is_not_tried_again() {
        let (core, dir, m) = (core(), tempfile::tempdir().unwrap(), model_holding("abcdef"));
        // 23: curl could not write, the disk is full.
        let (curl, starts) = curl_that_plays(dir.path(), &[("abc", 23), ("def", 0)]);
        assert!(download(&core.inner, &m, &curl, |_| None, &CancellationToken::new()).await.is_err());
        assert_eq!(starts(), 1);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_download_is_cancelled_while_it_waits_for_the_network() {
        let (core, dir, m) = (core(), tempfile::tempdir().unwrap(), model_holding("abcdef"));
        let (curl, starts) = curl_that_plays(dir.path(), &[("abc", 28)]);
        let cancel = CancellationToken::new();
        let stop = async {
            for _ in 0..500 {
                if starts() >= 3 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            cancel.cancel();
            std::time::Instant::now()
        };
        let (result, stopped) = tokio::join!(download(&core.inner, &m, &curl, |_| None, &cancel), stop);
        let e = result.unwrap_err().to_string();
        assert!(e.contains("annulé"), "{e}");
        assert!(stopped.elapsed() < Duration::from_secs(2), "the pause does not go to its end");
        assert!(!partial_path(&m).exists());
    }

    /// A script or a dead address in the settings of Windows: it takes up to 40 seconds to say which proxy it is.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_download_is_cancelled_while_the_proxy_is_looked_up() {
        let (core, dir, m) = (core(), tempfile::tempdir().unwrap(), model_holding("abcdef"));
        let (curl, starts) = curl_that_plays(dir.path(), &[("abcdef", 0)]);
        let (asked, was_asked) = std::sync::mpsc::channel();
        let (answer, answered) = std::sync::mpsc::channel::<()>();
        let answered = std::sync::Arc::new(std::sync::Mutex::new(answered));
        let slow = move |_: &str| {
            asked.send(()).unwrap();
            let _ = answered.lock().unwrap().recv();
            None
        };
        let cancel = CancellationToken::new();
        let stop = async {
            tokio::task::spawn_blocking(move || was_asked.recv_timeout(Duration::from_secs(10))).await.unwrap().unwrap();
            cancel.cancel();
        };
        let both = async { tokio::join!(download(&core.inner, &m, &curl, slow, &cancel), stop) };
        let ended = tokio::time::timeout(Duration::from_secs(10), both).await;
        drop(answer);
        let e = ended.expect("the answer is waited for").0.unwrap_err().to_string();
        assert!(e.contains("annulé") && starts() == 0, "{e}, {} starts", starts());
    }

    /// Nobody deletes there a file that a program has open, as the local AI has its model while it loads it.
    #[cfg(windows)]
    #[test]
    fn a_model_that_is_being_used_is_told_so_and_stays_whole() {
        let (core, m) = (core(), model_holding("abc"));
        std::fs::write(model_path(&m), "abc").unwrap();
        write_marker(&m).unwrap();
        let used = crate::paths::hold(&model_path(&m), Duration::from_millis(500));
        let e = delete(&core.inner, &m.id).unwrap_err().to_string();
        assert_eq!(e, "ce modèle local est en train de servir : réessayez dans un instant");
        assert!(installed(&m));
        // Someone who has no right to the file is not told to wait.
        assert!(!crate::paths::is_held(&std::io::Error::from_raw_os_error(5)));
        used.join().unwrap();
        delete(&core.inner, &m.id).unwrap();
        assert!(!model_path(&m).exists() && !marker_path(&m).exists());
    }

    /// « Annuler », then « Télécharger » at once: the first one still has to end its `curl`.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_cancelled_download_leaves_alone_the_one_started_since() {
        let (core, dir, m) = (core(), tempfile::tempdir().unwrap(), model_holding("abcdef"));
        let (curl, starts) = (dir.path().join("curl"), dir.path().join("starts"));
        // Each one writes its number, and goes on until it is ended.
        let script = "#!/bin/sh\nwhile [ $# -gt 0 ]; do [ \"$1\" = -o ] && file=$2; shift; done\necho >> \"${0%/*}/starts\"\n\
                      grep -c '' \"${0%/*}/starts\" > \"$file\"\nexec sleep 60\n";
        crate::test_programs::write(&curl, script);
        let nth = async |n: usize| {
            for _ in 0..500 {
                if std::fs::read_to_string(&starts).is_ok_and(|s| s.lines().count() == n) && size_of(&partial_path(&m)) > 0 {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            panic!("curl was not started {n} times");
        };
        start(core.inner.clone(), m.clone(), curl.clone()).unwrap();
        nth(1).await;
        delete(&core.inner, &m.id).unwrap();
        start(core.inner.clone(), m.clone(), curl).unwrap();
        while core.inner.tasks.len() > 1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let now = status(&core.inner).download.unwrap();
        assert_eq!(now.state, "downloading", "the second one's");
        nth(2).await;
        assert_eq!(std::fs::read_to_string(partial_path(&m)).unwrap().trim(), "2");
        delete(&core.inner, &m.id).unwrap();
        while !core.inner.tasks.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(status(&core.inner).download.unwrap().state, "cancelled");
        assert!(!partial_path(&m).exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_download_cancelled_while_it_is_checked_installs_nothing() {
        // Its file stays: something held it as the user cancelled. Then one that cannot be read, being a folder.
        for received in ["printf abcdef >", "ln -s /"] {
            let (core, dir, m) = (core(), tempfile::tempdir().unwrap(), model_holding("abcdef"));
            let (cancel, mut events, curl) = (CancellationToken::new(), core.subscribe(), dir.path().join("curl"));
            let script = format!("#!/bin/sh\nwhile [ $# -gt 0 ]; do [ \"$1\" = -o ] && file=$2; shift; done\n{received} \"$file\"\n");
            crate::test_programs::write(&curl, &script);
            let stop = async {
                while !matches!(events.recv().await.unwrap(), CoreEvent::LocalModel(d) if d.state == "verifying") {}
                cancel.cancel();
            };
            // `stop` first, at each turn: the check, which takes no time here, could otherwise end before it is cancelled.
            let ((), result) = tokio::join!(biased; stop, download(&core.inner, &m, &curl, |_| None, &cancel));
            assert!(result.is_err() && !installed(&m) && !model_path(&m).exists(), "{received}");
            assert!(!partial_path(&m).exists(), "{received}: it stays");
        }
    }

    /// « Annuler » on a model, then « Télécharger » on another one, before the first `curl` has ended.
    #[tokio::test]
    async fn a_cancelled_download_leaves_no_file_behind_when_another_model_comes_next() {
        let (core, m) = (core(), model_holding("abcdef"));
        let other = catalog().1.into_iter().find(|o| o.id != m.id).unwrap();
        let download_of = |of: &CatalogModel| set_download(&core.inner, in_progress(of, 3, "downloading"), &CancellationToken::new());
        std::fs::write(partial_path(&m), "abc").unwrap();
        download_of(&m);
        clean_up(&core.inner, &m).await;
        assert!(partial_path(&m).exists(), "the same one goes on from there");
        download_of(&other);
        clean_up(&core.inner, &m).await;
        assert!(!partial_path(&m).exists());
    }

    /// Nobody deletes a file that another program holds on Windows, and `curl` still has it when the user cancels.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_download_is_cancelled_although_its_file_is_held() {
        let (core, m) = (core(), model_holding("abcdef"));
        for state in ["downloading", "verifying"] {
            std::fs::write(partial_path(&m), "abc").unwrap();
            let held = crate::paths::hold(&partial_path(&m), Duration::from_millis(500));
            let cancel = CancellationToken::new();
            set_download(&core.inner, in_progress(&m, 3, state), &cancel);
            let now = delete(&core.inner, &m.id).unwrap();
            assert!(cancel.is_cancelled() && now.download.is_none(), "{state}: {:?}", now.download);
            assert!(partial_path(&m).exists(), "{state}: nothing held it");
            clean_up(&core.inner, &m).await;
            assert!(!partial_path(&m).exists(), "{state}: it stays");
            held.join().unwrap();
        }
    }

    /// Nothing holds it that will end by itself: the user must know that it stays.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_deleted_is_told() {
        let (core, m) = (core(), model_holding("abcdef"));
        // Not a file: it cannot be deleted as one.
        std::fs::create_dir(partial_path(&m)).unwrap();
        for state in ["downloading", "failed"] {
            set_download(&core.inner, in_progress(&m, 3, state), &CancellationToken::new());
            assert!(delete(&core.inner, &m.id).is_err(), "{state}");
        }
    }

    #[tokio::test]
    async fn a_download_cancelled_before_its_file_is_in_place_installs_nothing() {
        let m = model_holding("abcdef");
        std::fs::write(partial_path(&m), "abcdef").unwrap();
        let cancel = CancellationToken::new();
        // An antivirus looks at it for a while, and the user has enough of it.
        #[cfg(windows)]
        let held = crate::paths::hold(&partial_path(&m), Duration::from_secs(2));
        #[cfg(not(windows))]
        cancel.cancel();
        let start = std::time::Instant::now();
        let stop = async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            cancel.cancel();
        };
        let (put, ()) = tokio::join!(put_in_place(&m, &cancel), stop);
        assert!(!put.unwrap() && !model_path(&m).exists() && start.elapsed() < Duration::from_millis(1500));
        #[cfg(windows)]
        held.join().unwrap();
        assert!(put_in_place(&m, &CancellationToken::new()).await.unwrap() && model_path(&m).exists());
    }

    #[test]
    fn a_model_file_is_used_only_as_checked() {
        let m = CatalogModel {
            file: "essai.gguf".into(),
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            size: 3,
            ..parse_catalog(BUILTIN_CATALOG).unwrap().1[0].clone()
        };
        std::fs::create_dir_all(models_dir()).unwrap();
        std::fs::write(model_path(&m), b"abc").unwrap();
        assert!(!installed(&m), "not checked yet");
        write_marker(&m).unwrap();
        assert!(installed(&m));
        // Replaced by another file of the same size: its modification time changed.
        std::thread::sleep(Duration::from_millis(1100));
        std::fs::write(model_path(&m), b"xyz").unwrap();
        assert!(!installed(&m));
        for p in [model_path(&m), marker_path(&m)] {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn checksum_of_a_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("f");
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(sha256_file(&p).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
