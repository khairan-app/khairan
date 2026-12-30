//! Skill « Khairan » pour l'agent de l'utilisateur, hors de l'app : `agent/skills/khairan/SKILL.md`
//! copié dans les dossiers de skills des CLI, et serveur MCP `khairan mcp` (lecture seule)
//! déclaré dans leur configuration. Rien n'est installé sans une action de l'utilisateur
//! (`khairan skill install` ou bouton des réglages).

use crate::inbound::text::single_line;
use anyhow::{Result, bail};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Contenu du skill (intégré au binaire).
pub(crate) const SKILL_MD: &str = include_str!("../../../../agent/skills/khairan/SKILL.md");
/// Nom du skill et du serveur MCP.
pub(crate) const NAME: &str = "khairan";
/// Name of the skill and of the MCP server before the rename (Sténo 1.x): `install` and
/// `uninstall` remove them, and `status` reports such a server as stale.
pub(crate) const LEGACY_NAME: &str = "steno";
/// Largest agent settings file read to find the `khairan` server (Gemini CLI's `settings.json`).
const SETTINGS_MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Finds a program (`paths::resolve_program`; fake CLIs in tests).
type Resolve<'a> = dyn Fn(&str) -> Option<PathBuf> + Sync + 'a;

/// Un dossier de skills et l'état du skill Khairan dedans.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SkillTarget {
    /// Agents qui lisent ce dossier.
    pub agents: String,
    pub path: String,
    /// `missing`, `current` ou `outdated`.
    pub state: String,
}

/// Déclaration du serveur MCP `khairan` dans un CLI d'agent.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct McpTarget {
    pub agent: String,
    /// Declared, and it runs the current CLI's `khairan mcp`.
    pub registered: bool,
    /// Why the last attempt to declare it failed (what the agent's CLI answered), if it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The command the agent runs for `khairan` when it is not the current CLI's `khairan mcp` (a
    /// former install, a deleted binary): `registered` is then false and `install` replaces it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct SkillStatus {
    pub targets: Vec<SkillTarget>,
    pub mcp: Vec<McpTarget>,
    /// Agents present on the computer whose CLI cannot declare the server without asking
    /// questions (OpenCode): the user adds `<cli> mcp` to their configuration by hand.
    pub manual: Vec<String>,
    /// CLI `khairan` utilisée par le serveur MCP (`None` : introuvable).
    pub cli: Option<String>,
    /// macOS: `cli` is the one inside `Khairan.app` and the terminal has no `khairan` command;
    /// [`link_cli`] makes it available there.
    pub offer_cli_link: bool,
}

/// Dossiers de skills des agents présents sur la machine : `~/.claude/skills` (Claude Code) et
/// `~/.agents/skills` (dossier commun lu par Codex et d'autres CLI).
pub(crate) fn skill_dirs(home: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut out = vec![];
    if home.join(".claude").is_dir() {
        out.push(("Claude Code", home.join(".claude").join("skills").join(NAME)));
    }
    if [".agents", ".codex", ".gemini", ".config/opencode"].iter().any(|d| home.join(d).is_dir()) {
        out.push(("Codex, Gemini CLI, OpenCode…", home.join(".agents").join("skills").join(NAME)));
    }
    out
}

/// Both skills folders for the skill `name`, whether or not their agent is present.
fn all_skill_dirs(home: &Path, name: &str) -> [PathBuf; 2] {
    [home.join(".claude").join("skills").join(name), home.join(".agents").join("skills").join(name)]
}

/// Removes the `SKILL.md` of a skill folder, then the folder when nothing else is in it (a file
/// the user put there stays). `ours`: only when its content passes this test.
fn remove_skill(dir: &Path, ours: impl Fn(&str) -> bool) -> std::io::Result<()> {
    let file = dir.join("SKILL.md");
    match std::fs::read_to_string(&file) {
        Ok(text) if ours(&text) => std::fs::remove_file(&file)?,
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

/// Whether a `SKILL.md` is the skill Sténo 1.x installed (its front matter names it `steno`).
fn is_legacy_skill(text: &str) -> bool {
    text.starts_with(&format!("---\nname: {LEGACY_NAME}\n"))
}

fn target_state(dir: &Path) -> &'static str {
    match std::fs::read_to_string(dir.join("SKILL.md")) {
        Ok(s) if s == SKILL_MD => "current",
        Ok(_) => "outdated",
        Err(_) => "missing",
    }
}

/// Where the `khairan` CLI was found.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FoundCli {
    pub path: PathBuf,
    /// Only next to the running executable (inside `Khairan.app` on macOS): the terminal has no
    /// `khairan` command.
    pub bundled: bool,
}

/// The `khairan` CLI: the one `make install` and the install script put in `~/.local/bin`, else
/// the one in the `PATH`; as a last resort, the one next to the running executable
/// (`Khairan.app/Contents/MacOS/khairan`, which the .dmg ships; `/usr/bin/khairan` next to the
/// packaged app on Linux), before Sténo 1.x's `steno` binary, which is older than any of them.
pub(crate) fn find_cli(home: &Path) -> Option<FoundCli> {
    find_cli_in(home, current_exe_dir().as_deref(), &resolve_program)
}

/// The folder of the running executable (the app, or the CLI itself).
fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// The CLI shipped next to the executable in `exe_dir`, if it is there.
fn bundled_cli(exe_dir: &Path) -> Option<PathBuf> {
    Some(exe_dir.join(crate::paths::exe_name(NAME))).filter(|p| p.is_file())
}

fn find_cli_in(home: &Path, exe_dir: Option<&Path>, resolve: &Resolve<'_>) -> Option<FoundCli> {
    let bin = home.join(".local").join("bin");
    let installed = |name: &str| Some(bin.join(name)).filter(|p| p.is_file()).or_else(|| resolve(name));
    if let Some(path) = installed(NAME) {
        return Some(FoundCli { path, bundled: false });
    }
    if let Some(path) = exe_dir.and_then(bundled_cli) {
        return Some(FoundCli { path, bundled: true });
    }
    installed(LEGACY_NAME).map(|path| FoundCli { path, bundled: false })
}

/// How Khairan finds the command an agent runs for the `khairan` server.
enum Lookup {
    /// `<cli> mcp get <name>`: `Command: …` and `Args: …` (Claude Code), `command: …` and
    /// `args: …` (Codex).
    McpGet,
    /// No `mcp get`: `mcpServers.<name>.command` and `args` in this settings file (Gemini CLI's
    /// user settings, the scope Khairan declares it in).
    Settings(PathBuf),
}

/// An agent CLI that declares MCP servers from the command line, without asking questions.
struct McpCli {
    agent: &'static str,
    bin: &'static str,
    add: Vec<String>,
    /// Removes a server: the arguments before its name.
    remove: Vec<&'static str>,
    lookup: Lookup,
}

impl McpCli {
    fn remove_args<'a>(&self, name: &'a str) -> Vec<&'a str> {
        let mut args = self.remove.clone();
        args.push(name);
        args
    }
}

/// CLI d'agent qui savent déclarer un serveur MCP (`docs/adapters.md`).
fn mcp_clis(home: &Path, cli: &Path) -> Vec<McpCli> {
    let exe = cli.display().to_string();
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    vec![
        McpCli {
            agent: "Claude Code",
            bin: "claude",
            add: args(&["mcp", "add", "--scope", "user", NAME, "--", &exe, "mcp"]),
            // Without `--scope`, from whichever scope holds it.
            remove: vec!["mcp", "remove"],
            lookup: Lookup::McpGet,
        },
        McpCli {
            agent: "Codex",
            bin: "codex",
            add: args(&["mcp", "add", NAME, "--", &exe, "mcp"]),
            remove: vec!["mcp", "remove"],
            lookup: Lookup::McpGet,
        },
        McpCli {
            agent: "Gemini CLI",
            bin: "gemini",
            add: args(&["mcp", "add", "--scope", "user", NAME, &exe, "mcp"]),
            remove: vec!["mcp", "remove", "--scope", "user"],
            lookup: Lookup::Settings(home.join(".gemini").join("settings.json")),
        },
    ]
}

/// Agents present whose `khairan` server is added by hand: OpenCode, whose `mcp add` has changed
/// form between versions (scope, configuration format) and asks questions in older ones.
fn manual_agents(home: &Path, resolve: &Resolve<'_>) -> Vec<String> {
    let mut out = vec![];
    if home.join(".config").join("opencode").is_dir() || resolve("opencode").is_some() {
        out.push("OpenCode".to_string());
    }
    out
}

/// Where an agent's `khairan` server stands.
#[derive(Debug, PartialEq)]
enum Registration {
    Missing,
    /// It runs the current CLI's `khairan mcp`, or its command cannot be read (left as it is).
    Current,
    /// It runs something else: the command line, to show.
    Stale(String),
}

/// The command line in an `mcp get` output (Claude Code, Codex), if there is one.
fn command_from_get(out: &str) -> Option<Vec<String>> {
    let field = |key: &str| {
        out.lines().find_map(|l| {
            let (k, v) = l.trim().split_once(':')?;
            k.eq_ignore_ascii_case(key).then(|| v.trim().to_string())
        })
    };
    let mut argv = vec![field("command").filter(|c| !c.is_empty())?];
    argv.extend(field("args").unwrap_or_default().split_whitespace().filter(|a| *a != "-").map(String::from));
    Some(argv)
}

/// The command line of `mcpServers.<name>` in a Gemini CLI settings file: `None` when the file,
/// the entry or its command is missing, or the file is not JSON.
fn command_from_settings(file: &Path, name: &str) -> Option<Option<Vec<String>>> {
    let bytes = crate::inbound::bytes::read_bounded_file(file, SETTINGS_MAX_BYTES).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let server = json.get("mcpServers")?.get(name)?;
    let Some(command) = server.get("command").and_then(|c| c.as_str()) else {
        return Some(None);
    };
    let mut argv = vec![single_line(command, 4096)];
    let args = server.get("args").and_then(|a| a.as_array()).map(Vec::as_slice).unwrap_or_default();
    argv.extend(args.iter().take(100).map(|a| single_line(a.as_str().unwrap_or_default(), 4096)));
    Some(Some(argv))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Whether a registered command line is the current CLI's `khairan mcp` (the same file, through a
/// link or the PATH); without a current CLI, whether its program still exists.
fn judge(argv: &[String], cli: Option<&Path>, resolve: &Resolve<'_>) -> Registration {
    let program = argv.first().and_then(|c| if Path::new(c).is_absolute() { Some(PathBuf::from(c)) } else { resolve(c) });
    let same = match (program, cli) {
        (Some(p), Some(cli)) => same_file(&p, cli),
        (Some(p), None) => p.is_file(),
        (None, _) => false,
    };
    if same && argv.get(1..) == Some(&["mcp".to_string()][..]) { Registration::Current } else { Registration::Stale(argv.join(" ")) }
}

/// The command an agent runs for its server `name`: `None` when it has no such server,
/// `Some(None)` when its command cannot be read.
async fn registered_command(c: &McpCli, bin: &Path, name: &str) -> Option<Option<Vec<String>>> {
    match &c.lookup {
        Lookup::McpGet => run(bin, &["mcp", "get", name]).await.ok().map(|out| command_from_get(&out)),
        Lookup::Settings(file) => command_from_settings(file, name),
    }
}

async fn registration(c: &McpCli, bin: &Path, cli: Option<&Path>, resolve: &Resolve<'_>) -> Registration {
    match registered_command(c, bin, NAME).await {
        None => Registration::Missing,
        Some(Some(argv)) => judge(&argv, cli, resolve),
        Some(None) => Registration::Current,
    }
}

/// The server Sténo 1.x declared under its former name, if the agent still has it: its command
/// line, or the former name when the command cannot be read.
async fn legacy_registration(c: &McpCli, bin: &Path) -> Option<String> {
    registered_command(c, bin, LEGACY_NAME).await.map(|argv| argv.map_or_else(|| LEGACY_NAME.to_string(), |a| a.join(" ")))
}

/// Runs an agent CLI: its output, or `Err` with what it said (last line of its error output,
/// else of its output, on a single line of at most 300 characters), or why it could not run.
/// Its output is read as an agent's (`process::run_streaming`: bounded, the process group killed
/// at the end).
async fn run(bin: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = crate::paths::async_command(bin);
    cmd.args(args);
    let out = super::process::run_streaming(cmd, None, Duration::from_secs(30), CancellationToken::new(), |_| {}).await;
    match out {
        Err(e) => Err(single_line(&format!("{e:#}"), 300)),
        Ok(o) if o.timed_out => Err("pas de réponse après 30 s".into()),
        Ok(o) if o.success() => Ok(o.stdout),
        Ok(o) => {
            let last = |s: &str| s.lines().map(|l| single_line(l, 300)).rfind(|l| !l.is_empty());
            Err(last(&o.stderr_tail).or_else(|| last(&o.stdout)).unwrap_or_else(|| format!("code de sortie {}", o.code.unwrap_or(-1))))
        }
    }
}

fn resolve_program(bin: &str) -> Option<PathBuf> {
    crate::paths::resolve_program(bin).ok()
}

/// État du skill et du serveur MCP.
pub async fn status() -> SkillStatus {
    let home = dirs::home_dir().unwrap_or_default();
    let cli = find_cli(&home);
    let mut st = status_in(&home, cli.as_ref().map(|c| c.path.as_path()), &resolve_program).await;
    st.offer_cli_link = offers_link(cli.as_ref());
    st
}

/// Whether Settings offers [`link_cli`] for `cli`: on macOS, when it is only found inside the app
/// bundle.
pub(crate) fn offers_link(cli: Option<&FoundCli>) -> bool {
    cfg!(target_os = "macos") && cli.is_some_and(|c| c.bundled && c.path.parent().is_some_and(in_app_bundle))
}

/// Whether `dir` is the `Contents/MacOS` folder of a `.app` bundle.
fn in_app_bundle(dir: &Path) -> bool {
    dir.ends_with("Contents/MacOS") && dir.parent().and_then(Path::parent).and_then(Path::extension).is_some_and(|e| e == "app")
}

async fn status_in(home: &Path, cli: Option<&Path>, resolve: &Resolve<'_>) -> SkillStatus {
    let targets = skill_dirs(home)
        .into_iter()
        .map(|(agents, dir)| SkillTarget { agents: agents.into(), state: target_state(&dir).into(), path: dir.display().to_string() })
        .collect();
    let mut mcp = vec![];
    for c in mcp_clis(home, cli.unwrap_or(Path::new("khairan"))) {
        if let Some(path) = resolve(c.bin) {
            let (registered, stale) = match registration(&c, &path, cli, resolve).await {
                Registration::Current => (true, None),
                // Only the former install's server: `install` replaces it.
                Registration::Missing => (false, legacy_registration(&c, &path).await.map(|cmd| single_line(&cmd, 300))),
                Registration::Stale(cmd) => (false, Some(single_line(&cmd, 300))),
            };
            mcp.push(McpTarget { agent: c.agent.into(), registered, error: None, stale });
        }
    }
    let manual = manual_agents(home, resolve);
    SkillStatus { targets, mcp, manual, cli: cli.map(|c| c.display().to_string()), offer_cli_link: false }
}

/// Copie le skill dans les dossiers des agents présents et déclare le serveur MCP là où il
/// manque, or replaces it where it runs another command. Relancer met le skill à jour.
pub async fn install() -> Result<SkillStatus> {
    let home = dirs::home_dir().unwrap_or_default();
    let Some(cli) = find_cli(&home) else {
        bail!(
            "application en ligne de commande « khairan » introuvable : réinstallez Khairan (script d'installation, ou « make install » s'il est compilé depuis les sources)"
        );
    };
    let mut st = install_in(&home, &cli.path, &resolve_program).await?;
    st.offer_cli_link = offers_link(Some(&cli));
    Ok(st)
}

async fn install_in(home: &Path, cli: &Path, resolve: &Resolve<'_>) -> Result<SkillStatus> {
    let dirs = skill_dirs(home);
    let clis: Vec<_> = mcp_clis(home, cli).into_iter().filter_map(|c| resolve(c.bin).map(|p| (c, p))).collect();
    if dirs.is_empty() && clis.is_empty() {
        bail!("aucun agent compatible trouvé (Claude Code, Codex…)");
    }
    for (_, dir) in &dirs {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("SKILL.md"), SKILL_MD)?;
    }
    for dir in all_skill_dirs(home, LEGACY_NAME) {
        remove_skill(&dir, is_legacy_skill)?;
    }
    let mut errors: Vec<(&str, String)> = vec![];
    for (c, path) in clis {
        if legacy_registration(&c, &path).await.is_some() {
            tracing::info!("{}: the MCP server {LEGACY_NAME} of a former install, removed", c.agent);
            if let Err(e) = run(&path, &c.remove_args(LEGACY_NAME)).await {
                tracing::warn!("{}: cannot remove the former MCP server {LEGACY_NAME}: {e:?}", c.agent);
                errors.push((c.agent, e));
            }
        }
        match registration(&c, &path, Some(cli), resolve).await {
            Registration::Current => continue,
            Registration::Missing => {}
            Registration::Stale(old) => {
                tracing::info!("{}: the MCP server {NAME} runs another command, replaced", c.agent);
                tracing::debug!("{}: former MCP command: {old}", c.agent);
                if let Err(e) = run(&path, &c.remove_args(NAME)).await {
                    tracing::warn!("{}: cannot remove the former MCP server {NAME}: {e:?}", c.agent);
                    errors.push((c.agent, e));
                    continue;
                }
            }
        }
        let args: Vec<&str> = c.add.iter().map(String::as_str).collect();
        if let Err(e) = run(&path, &args).await {
            tracing::warn!("{}: cannot declare the MCP server {NAME}: {e:?}", c.agent);
            errors.push((c.agent, e));
        }
    }
    let mut st = status_in(home, Some(cli), resolve).await;
    // Shown next to the agent: the user sees why, instead of a bare « not declared ».
    for m in st.mcp.iter_mut().filter(|m| !m.registered) {
        m.error = errors.iter().find(|(a, _)| *a == m.agent).map(|(_, e)| e.clone());
    }
    Ok(st)
}

/// Undoes [`install`]: removes the skill from both skills folders (the `SKILL.md` Khairan wrote,
/// then its folder if nothing else is in it) and the `khairan` MCP server from the agent CLIs that
/// declare it, whatever command it runs; the same for Sténo 1.x's `steno` skill and server. For uninstalling Khairan: otherwise each agent session
/// keeps starting a server whose binary may be gone. OpenCode's server, added by hand, is left
/// for the user to remove (`manual`).
pub async fn uninstall() -> Result<SkillStatus> {
    let home = dirs::home_dir().unwrap_or_default();
    let cli = find_cli(&home);
    let mut st = uninstall_in(&home, cli.as_ref().map(|c| c.path.as_path()), &resolve_program).await?;
    st.offer_cli_link = offers_link(cli.as_ref());
    Ok(st)
}

async fn uninstall_in(home: &Path, cli: Option<&Path>, resolve: &Resolve<'_>) -> Result<SkillStatus> {
    // Both folders, even when the agent that reads one is gone since. One that cannot be removed does not keep the rest: its
    // error is given at the end.
    let mut skills = vec![];
    for dir in all_skill_dirs(home, NAME) {
        skills.push(remove_skill(&dir, |_| true));
    }
    for dir in all_skill_dirs(home, LEGACY_NAME) {
        skills.push(remove_skill(&dir, is_legacy_skill));
    }
    let mut errors: Vec<(&str, String)> = vec![];
    for c in mcp_clis(home, cli.unwrap_or(Path::new("khairan"))) {
        let Some(path) = resolve(c.bin) else { continue };
        for name in [NAME, LEGACY_NAME] {
            if registered_command(&c, &path, name).await.is_none() {
                continue;
            }
            if let Err(e) = run(&path, &c.remove_args(name)).await {
                tracing::warn!("{}: cannot remove the MCP server {name}: {e:?}", c.agent);
                errors.push((c.agent, e));
            }
        }
    }
    skills.into_iter().collect::<std::io::Result<()>>()?;
    let mut st = status_in(home, cli, resolve).await;
    for m in &mut st.mcp {
        m.error = errors.iter().find(|(a, _)| *a == m.agent).map(|(_, e)| e.clone());
    }
    Ok(st)
}

/// What [`link_cli`] did.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CliLink {
    /// `created`: the link was made (or replaced a link to a file that is gone); `present`: it was
    /// already there; `conflict`: another file is there, left as it is.
    pub state: String,
    /// `~/.local/bin/khairan`.
    pub link: String,
    /// The CLI inside the app bundle.
    pub target: String,
    /// The line to add to `profile` when `~/.local/bin` is not in the `PATH` of the user's login
    /// shell (not given when that `PATH` is unknown).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_line: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

/// macOS: makes the CLI bundled in `Khairan.app` available in the terminal, as
/// `~/.local/bin/khairan` (a symbolic link to it). Never replaces another file: `conflict` then.
pub async fn link_cli() -> Result<CliLink> {
    if !cfg!(target_os = "macos") {
        bail!("disponible sur macOS uniquement");
    }
    let home = dirs::home_dir().unwrap_or_default();
    let Some(target) = current_exe_dir().filter(|d| in_app_bundle(d)).as_deref().and_then(bundled_cli) else {
        bail!("pas d'application en ligne de commande « khairan » dans l'app : réinstallez Khairan");
    };
    if runs_from_a_temporary_place(&target) {
        bail!("Khairan tourne depuis l'image disque : glissez-le dans Applications, ouvrez-le de là, puis réessayez");
    }
    crate::paths::program_lookup_ready().await;
    let path = crate::paths::terminal_path();
    let shell = std::env::var_os("SHELL").unwrap_or_default();
    Ok(link_cli_in(&home, &target, path.as_deref(), &shell)?)
}

/// Whether `path` is in the mounted .dmg (`/Volumes/…`) or in the read-only copy macOS runs a
/// downloaded app from until it is moved (App Translocation): a link there breaks once the image
/// is ejected or the app moved.
fn runs_from_a_temporary_place(path: &Path) -> bool {
    path.starts_with("/Volumes") || path.components().any(|c| c.as_os_str() == "AppTranslocation")
}

fn link_cli_in(home: &Path, target: &Path, terminal_path: Option<&std::ffi::OsStr>, shell: &std::ffi::OsStr) -> std::io::Result<CliLink> {
    let dir = home.join(".local").join("bin");
    let link = dir.join(NAME);
    let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y);
    let state = match std::fs::symlink_metadata(&link) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(&dir)?;
            symlink(target, &link)?;
            "created"
        }
        Err(e) => return Err(e),
        Ok(_) if same(&link, target) => "present",
        // A link to a file that is gone (the app moved since): nothing is lost by replacing it.
        Ok(meta) if meta.file_type().is_symlink() && !link.exists() => {
            std::fs::remove_file(&link)?;
            symlink(target, &link)?;
            "created"
        }
        Ok(_) => "conflict",
    };
    let in_path = |p: &std::ffi::OsStr| std::env::split_paths(p).any(|d| d == dir);
    let advice = terminal_path.filter(|p| state != "conflict" && !p.is_empty() && !in_path(p)).map(|_| path_advice(shell));
    let (profile, path_line) = advice.map_or((None, None), |(f, l)| (Some(f.to_string()), Some(l.to_string())));
    Ok(CliLink { state: state.into(), link: link.display().to_string(), target: target.display().to_string(), path_line, profile })
}

/// macOS, when the app starts: the copy of the CLI that install scripts put in
/// `~/.local/bin/khairan` before 2.1.0 becomes the link [`link_cli`] makes. A copy keeps its version
/// when the .dmg or Homebrew updates the app, while the terminal and the agents go on running it
/// (#1661). Returns the version it had, `None` when there was nothing to replace.
pub async fn replace_copied_cli() -> Result<Option<String>> {
    // An app tried on a data folder of its own leaves the user's command alone.
    if !cfg!(target_os = "macos") || crate::paths::data_folder_is_given() {
        return Ok(None);
    }
    let Some(home) = dirs::home_dir() else { return Ok(None) };
    let bundled = current_exe_dir().filter(|d| in_app_bundle(d)).as_deref().and_then(bundled_cli);
    let Some(target) = bundled.filter(|t| !runs_from_a_temporary_place(t)) else { return Ok(None) };
    let version_of = async |cli: &Path| super::detect_binary(&cli.display().to_string()).await.version;
    Ok(replace_copied_cli_in(&home, &target, env!("CARGO_PKG_VERSION"), version_of).await?)
}

/// `own` is the version of the CLI at `target`; `version_of` is what a program answers to
/// `--version`.
async fn replace_copied_cli_in(
    home: &Path,
    target: &Path,
    own: &str,
    version_of: impl AsyncFn(&Path) -> Option<String>,
) -> std::io::Result<Option<String>> {
    let dir = home.join(".local").join("bin");
    let command = dir.join(NAME);
    if !std::fs::symlink_metadata(&command).is_ok_and(|m| m.is_file()) || !is_macos_program(&command) {
        return Ok(None);
    }
    let said = version_of(&command).await.unwrap_or_default();
    let version = [NAME, LEGACY_NAME].iter().find_map(|name| said.strip_prefix(name)?.strip_prefix(' '));
    let Some(version) = version.filter(|v| crate::updates::valid_version(v) && !crate::updates::newer(v, own)) else {
        return Ok(None);
    };
    // Renamed over the copy: the command is there at every moment.
    let new = dir.join(".khairan.new");
    if let Err(e) = std::fs::remove_file(&new)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e);
    }
    symlink(target, &new)?;
    std::fs::rename(&new, &command)?;
    Ok(Some(version.to_string()))
}

/// Whether the file is a compiled macOS program (Mach-O, for one processor or several), and not a
/// script, which may be the user's own around the CLI.
fn is_macos_program(path: &Path) -> bool {
    use std::io::Read;
    let mut start = [0; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok()
        && matches!(start, [0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe])
}

/// The profile file of the login shell `shell` (macOS: zsh when unknown) and the line that adds
/// `~/.local/bin` to its `PATH`.
fn path_advice(shell: &std::ffi::OsStr) -> (&'static str, &'static str) {
    const EXPORT: &str = r#"export PATH="$HOME/.local/bin:$PATH""#;
    match Path::new(shell).file_name().and_then(|n| n.to_str()).unwrap_or("") {
        "bash" => ("~/.bash_profile", EXPORT),
        "fish" => ("~/.config/fish/config.fish", "fish_add_path $HOME/.local/bin"),
        "zsh" | "" => ("~/.zprofile", EXPORT),
        _ => ("~/.profile", EXPORT),
    }
}

#[cfg(unix)]
fn symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(not(unix))]
fn symlink(_target: &Path, _link: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "symbolic links: Unix only"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_valide() {
        let fm = SKILL_MD.strip_prefix("---\n").and_then(|s| s.split_once("\n---\n")).map(|(f, _)| f).unwrap();
        assert!(fm.lines().any(|l| l == "name: khairan"));
        assert!(fm.lines().any(|l| l.starts_with("description: ") && l.len() < 1100));
        // Chaque outil cité existe dans le serveur MCP.
        for tool in [
            "search_meetings",
            "get_meeting",
            "get_report",
            "get_transcript",
            "list_decisions",
            "list_actions",
            "list_report_templates",
            "list_notes",
            "get_note",
        ] {
            assert!(SKILL_MD.contains(tool), "{tool}");
        }
        // Installed on macOS and Linux alike, for meetings in any call app.
        for platform in ["Teams", "Zoom", "Mac", "Linux"] {
            assert!(!SKILL_MD.contains(platform), "{platform}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cli_error_is_reported() {
        let d = tempfile::tempdir().unwrap();
        let script = |name: &str, body: &str| {
            let p = d.path().join(name);
            crate::test_programs::write(&p, &format!("#!/bin/sh\n{body}\n"));
            p
        };
        let fails = script("fails", "echo 'starting…'; echo 'error: unknown command \"mcp\"' >&2; echo >&2; exit 2");
        assert_eq!(run(&fails, &["mcp", "add"]).await, Err("error: unknown command \"mcp\"".into()));
        let quiet = script("quiet", "exit 3");
        assert_eq!(run(&quiet, &[]).await, Err("code de sortie 3".into()));
        let ok = script("ok", "echo ok");
        assert_eq!(run(&ok, &[]).await, Ok("ok\n".to_string()));
        assert!(run(&d.path().join("absent"), &[]).await.is_err());
    }

    #[test]
    fn registered_command_is_read_from_mcp_get() {
        let claude = "steno:\n  Scope: User config (available in all your projects)\n  Status: ✗ Failed to connect\n  Type: stdio\n  Command: /old/bin/steno\n  Args: mcp\n  Environment:\n\nTo remove this server, run: claude mcp remove \"steno\" -s user\n";
        assert_eq!(command_from_get(claude), Some(vec!["/old/bin/steno".to_string(), "mcp".into()]));
        let codex = "steno\n  enabled: true\n  transport: stdio\n  command: /usr/bin/steno\n  args: mcp\n  cwd: -\n  env: -\n  remove: codex mcp remove steno\n";
        assert_eq!(command_from_get(codex), Some(vec!["/usr/bin/steno".to_string(), "mcp".into()]));
        // No command (remote server, unknown format): nothing to compare.
        assert_eq!(command_from_get("steno:\n  Type: http\n  URL: http://127.0.0.1:9/mcp\n"), None);
    }

    #[cfg(unix)]
    #[test]
    fn registration_is_judged_against_the_current_cli() {
        let d = tempfile::tempdir().unwrap();
        let cli = d.path().join("khairan");
        std::fs::write(&cli, "").unwrap();
        let link = d.path().join("steno-link");
        std::os::unix::fs::symlink(&cli, &link).unwrap();
        let none = |_: &str| None;
        let argv = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let exe = cli.display().to_string();
        assert_eq!(judge(&argv(&[&exe, "mcp"]), Some(&cli), &none), Registration::Current);
        // The same file through a symbolic link, or found in the PATH.
        assert_eq!(judge(&argv(&[&link.display().to_string(), "mcp"]), Some(&cli), &none), Registration::Current);
        let found = |b: &str| (b == "khairan").then(|| link.clone());
        assert_eq!(judge(&argv(&["khairan", "mcp"]), Some(&cli), &found), Registration::Current);
        // Another binary (a former install), a deleted one, other arguments.
        let old = d.path().join("old").join("khairan").display().to_string();
        assert_eq!(judge(&argv(&[&old, "mcp"]), Some(&cli), &none), Registration::Stale(format!("{old} mcp")));
        assert_eq!(judge(&argv(&["khairan", "mcp"]), Some(&cli), &none), Registration::Stale("khairan mcp".into()));
        assert_eq!(judge(&argv(&[&exe, "serve"]), Some(&cli), &none), Registration::Stale(format!("{exe} serve")));
        // No current CLI: only a command that no longer exists is stale.
        assert_eq!(judge(&argv(&[&exe, "mcp"]), None, &none), Registration::Current);
        assert_eq!(judge(&argv(&[&old, "mcp"]), None, &none), Registration::Stale(format!("{old} mcp")));
    }

    /// Fake agent CLIs in `bin/` that log their arguments to `log` and keep their `khairan`
    /// registration like the real ones: Claude Code in a state file read by `mcp get`, Gemini
    /// CLI in `<home>/.gemini/settings.json`.
    #[cfg(unix)]
    struct FakeAgents {
        _dir: tempfile::TempDir,
        home: PathBuf,
        bin: PathBuf,
        log: PathBuf,
        cli: PathBuf,
    }

    #[cfg(unix)]
    impl FakeAgents {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let (home, bin) = (dir.path().join("home"), dir.path().join("bin"));
            std::fs::create_dir_all(&home).unwrap();
            std::fs::create_dir_all(&bin).unwrap();
            let cli = bin.join("khairan");
            std::fs::write(&cli, "").unwrap();
            let log = dir.path().join("calls.log");
            Self { home, bin, log, cli, _dir: dir }
        }

        fn script(&self, name: &str, body: &str) {
            let text = format!("#!/bin/sh\necho \"{name} $*\" >> '{}'\n{body}\n", self.log.display());
            crate::test_programs::write(&self.bin.join(name), &text);
        }

        fn claude(&self, registered: Option<&str>) {
            self.claude_as(NAME, registered);
        }

        /// Claude Code, with the server `name` declared to run `registered` (one state file per
        /// server name).
        fn claude_as(&self, name: &str, registered: Option<&str>) {
            std::fs::create_dir_all(self.home.join(".claude")).unwrap();
            if let Some(cmd) = registered {
                std::fs::write(self.bin.join(format!("claude.{name}.state")), format!("{cmd}\nmcp\n")).unwrap();
            }
            let b = self.bin.display();
            self.script(
                "claude",
                &format!(
                    r#"case "$1 $2" in
"mcp get") s="{b}/claude.$3.state"; [ -f "$s" ] || {{ echo "No MCP server found with name: $3" >&2; exit 1; }}
  printf '%s:\n  Scope: User config\n  Type: stdio\n  Command: %s\n  Args: %s\n' "$3" "$(sed -n 1p "$s")" "$(sed -n 2p "$s")" ;;
"mcp remove") rm "{b}/claude.$3.state" ;;
"mcp add") s="{b}/claude.$5.state"; [ -f "$s" ] && {{ echo "MCP server $5 already exists in user config" >&2; exit 1; }}
  printf '%s\n%s\n' "$7" "$8" > "$s" ;;
esac"#
                ),
            );
        }

        fn gemini(&self, registered: Option<&str>) {
            self.gemini_as(NAME, registered);
        }

        /// Gemini CLI, with the server `name` declared in its user settings to run `registered`.
        /// Its `mcp remove` empties the settings and its `mcp add` writes the one server added.
        fn gemini_as(&self, name: &str, registered: Option<&str>) {
            let settings = self.home.join(".gemini").join("settings.json");
            std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
            if let Some(cmd) = registered {
                let json = serde_json::json!({"theme": "x", "mcpServers": {name: {"command": cmd, "args": ["mcp"]}}});
                std::fs::write(&settings, json.to_string()).unwrap();
            }
            let s = settings.display();
            self.script(
                "gemini",
                &format!(
                    r#"case "$1 $2" in
"mcp remove") echo '{{}}' > '{s}' ;;
"mcp add") printf '{{"mcpServers":{{"%s":{{"command":"%s","args":["%s"]}}}}}}' "$5" "$6" "$7" > '{s}' ;;
esac"#
                ),
            );
        }

        fn resolve(&self) -> impl Fn(&str) -> Option<PathBuf> + '_ {
            |b: &str| Some(self.bin.join(b)).filter(|p| p.is_file())
        }

        fn calls(&self) -> Vec<String> {
            std::fs::read_to_string(&self.log).unwrap_or_default().lines().map(String::from).collect()
        }

        fn exe(&self) -> String {
            self.cli.display().to_string()
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn stale_claude_registration_is_replaced() {
        let f = FakeAgents::new();
        f.claude(Some("/old/bin/steno"));
        let st = status_in(&f.home, Some(&f.cli), &f.resolve()).await;
        assert_eq!(st.mcp.len(), 1);
        assert!(!st.mcp[0].registered);
        assert_eq!(st.mcp[0].stale.as_deref(), Some("/old/bin/steno mcp"));

        let st = install_in(&f.home, &f.cli, &f.resolve()).await.unwrap();
        let exe = f.exe();
        let calls = f.calls();
        assert!(calls.contains(&"claude mcp remove khairan".to_string()), "{calls:?}");
        assert!(calls.contains(&format!("claude mcp add --scope user khairan -- {exe} mcp")), "{calls:?}");
        assert_eq!(st.mcp[0], McpTarget { agent: "Claude Code".into(), registered: true, error: None, stale: None });
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn current_registration_is_left_alone() {
        let f = FakeAgents::new();
        f.claude(Some(&f.exe()));
        f.gemini(Some(&f.exe()));
        let st = install_in(&f.home, &f.cli, &f.resolve()).await.unwrap();
        assert!(st.mcp.iter().all(|m| m.registered && m.stale.is_none()), "{:?}", st.mcp);
        assert!(f.calls().iter().all(|c| !c.contains(" add") && !c.contains(" remove")), "{:?}", f.calls());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn gemini_cli_gets_the_mcp_server() {
        let f = FakeAgents::new();
        f.gemini(None);
        let st = status_in(&f.home, Some(&f.cli), &f.resolve()).await;
        assert_eq!(st.mcp, vec![McpTarget { agent: "Gemini CLI".into(), registered: false, error: None, stale: None }]);
        let st = install_in(&f.home, &f.cli, &f.resolve()).await.unwrap();
        let exe = f.exe();
        assert_eq!(f.calls(), vec![format!("gemini mcp add --scope user khairan {exe} mcp")]);
        assert!(st.mcp[0].registered, "{:?}", st.mcp);
        assert_eq!(st.targets.len(), 1);
        assert_eq!(target_state(Path::new(&st.targets[0].path)), "current");

        // A former install: removed from the user settings, then added again.
        std::fs::write(
            f.home.join(".gemini/settings.json"),
            serde_json::json!({"mcpServers": {"khairan": {"command": "/old/steno", "args": ["mcp"]}}}).to_string(),
        )
        .unwrap();
        let st = status_in(&f.home, Some(&f.cli), &f.resolve()).await;
        assert_eq!(st.mcp[0].stale.as_deref(), Some("/old/steno mcp"));
        install_in(&f.home, &f.cli, &f.resolve()).await.unwrap();
        assert_eq!(
            f.calls()[1..],
            ["gemini mcp remove --scope user khairan".to_string(), format!("gemini mcp add --scope user khairan {exe} mcp")]
        );
    }

    /// `khairan skill uninstall` removes what `install` added, and a former install's server too,
    /// but leaves a file the user put in the skill's folder.
    #[cfg(unix)]
    #[tokio::test]
    async fn uninstall_removes_the_skill_and_the_mcp_servers() {
        let f = FakeAgents::new();
        f.claude(None);
        f.gemini(Some("/old/steno"));
        install_in(&f.home, &f.cli, &f.resolve()).await.unwrap();
        let claude_dir = f.home.join(".claude/skills/khairan");
        let agents_dir = f.home.join(".agents/skills/khairan");
        assert!(claude_dir.join("SKILL.md").is_file() && agents_dir.join("SKILL.md").is_file());
        std::fs::write(agents_dir.join("notes.md"), "mine").unwrap();
        let before = f.calls().len();

        let st = uninstall_in(&f.home, Some(&f.cli), &f.resolve()).await.unwrap();
        let removes: Vec<String> = f.calls()[before..].iter().filter(|c| c.contains(" remove")).cloned().collect();
        assert_eq!(removes, ["claude mcp remove khairan", "gemini mcp remove --scope user khairan"]);
        assert!(st.mcp.iter().all(|m| !m.registered && m.stale.is_none() && m.error.is_none()), "{:?}", st.mcp);
        assert!(st.targets.iter().all(|t| t.state == "missing"), "{:?}", st.targets);
        assert!(!claude_dir.exists(), "the skill's folder goes with it");
        assert!(!agents_dir.join("SKILL.md").exists() && agents_dir.join("notes.md").is_file(), "the user's file stays");

        // Nothing left to remove: no agent CLI is asked to remove anything.
        let before = f.calls().len();
        uninstall_in(&f.home, Some(&f.cli), &f.resolve()).await.unwrap();
        assert!(f.calls()[before..].iter().all(|c| !c.contains("remove")), "{:?}", f.calls());
    }

    /// A folder in the place of the file: it can be neither read nor removed.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_skill_that_cannot_be_removed_does_not_keep_the_rest() {
        let f = FakeAgents::new();
        f.claude(Some(&f.exe()));
        let agents_dir = f.home.join(".agents/skills/khairan");
        std::fs::create_dir_all(f.home.join(".claude/skills/khairan/SKILL.md")).unwrap();
        std::fs::create_dir_all(&agents_dir).unwrap();
        std::fs::write(agents_dir.join("SKILL.md"), SKILL_MD).unwrap();

        assert!(uninstall_in(&f.home, Some(&f.cli), &f.resolve()).await.is_err(), "the failure is told");
        assert!(!agents_dir.exists(), "the other skill is removed");
        assert!(f.calls().contains(&"claude mcp remove khairan".to_string()), "{:?}", f.calls());
    }

    /// Sténo 1.x declared the server and copied the skill as `steno`: `status` shows that server
    /// as stale, `install` replaces it with `khairan` and removes the former skill, but leaves a
    /// `steno` skill that is not Sténo's.
    #[cfg(unix)]
    #[tokio::test]
    async fn install_replaces_the_former_steno_server_and_skill() {
        let f = FakeAgents::new();
        f.claude_as(LEGACY_NAME, Some("/usr/local/bin/steno"));
        f.gemini_as(LEGACY_NAME, Some("/usr/local/bin/steno"));
        let [claude_old, agents_old] = all_skill_dirs(&f.home, LEGACY_NAME);
        std::fs::create_dir_all(&claude_old).unwrap();
        std::fs::write(claude_old.join("SKILL.md"), "---\nname: steno\ndescription: Réunions transcrites par Sténo\n---\n").unwrap();
        std::fs::create_dir_all(&agents_old).unwrap();
        std::fs::write(agents_old.join("SKILL.md"), "---\nname: other\n---\n").unwrap();

        let st = status_in(&f.home, Some(&f.cli), &f.resolve()).await;
        assert!(st.mcp.iter().all(|m| !m.registered && m.stale.as_deref() == Some("/usr/local/bin/steno mcp")), "{:?}", st.mcp);

        let st = install_in(&f.home, &f.cli, &f.resolve()).await.unwrap();
        let exe = f.exe();
        let calls = f.calls();
        for call in [
            "claude mcp remove steno".to_string(),
            format!("claude mcp add --scope user khairan -- {exe} mcp"),
            "gemini mcp remove --scope user steno".to_string(),
            format!("gemini mcp add --scope user khairan {exe} mcp"),
        ] {
            assert!(calls.contains(&call), "{call}: {calls:?}");
        }
        assert!(st.mcp.iter().all(|m| m.registered && m.stale.is_none() && m.error.is_none()), "{:?}", st.mcp);
        assert!(!claude_old.exists(), "Sténo's former skill is removed");
        assert!(agents_old.join("SKILL.md").is_file(), "another skill named steno stays");

        // Nothing of the former install left: uninstall only removes the `khairan` server.
        let before = f.calls().len();
        uninstall_in(&f.home, Some(&f.cli), &f.resolve()).await.unwrap();
        let removes: Vec<String> = f.calls()[before..].iter().filter(|c| c.contains(" remove")).cloned().collect();
        assert_eq!(removes, ["claude mcp remove khairan", "gemini mcp remove --scope user khairan"]);
    }

    #[test]
    fn opencode_mcp_server_is_added_by_hand() {
        let d = tempfile::tempdir().unwrap();
        assert!(manual_agents(d.path(), &|_| None).is_empty());
        std::fs::create_dir_all(d.path().join(".config/opencode")).unwrap();
        assert_eq!(manual_agents(d.path(), &|_| None), vec!["OpenCode".to_string()]);
    }

    #[test]
    fn dossiers_et_etat() {
        let d = tempfile::tempdir().unwrap();
        assert!(skill_dirs(d.path()).is_empty());
        std::fs::create_dir_all(d.path().join(".claude")).unwrap();
        std::fs::create_dir_all(d.path().join(".codex")).unwrap();
        let dirs = skill_dirs(d.path());
        assert_eq!(dirs.len(), 2);
        assert!(dirs[0].1.ends_with(".claude/skills/khairan") && dirs[1].1.ends_with(".agents/skills/khairan"));
        let dir = &dirs[0].1;
        assert_eq!(target_state(dir), "missing");
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), "ancien").unwrap();
        assert_eq!(target_state(dir), "outdated");
        std::fs::write(dir.join("SKILL.md"), SKILL_MD).unwrap();
        assert_eq!(target_state(dir), "current");
    }

    /// `~/.local/bin` first, then the `PATH`, then the CLI next to the running executable (the one
    /// the .dmg ships in Khairan.app), and Sténo 1.x's `steno` only after all of them.
    #[test]
    fn the_cli_next_to_the_app_is_the_last_resort_before_the_former_steno() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let app = d.path().join("Khairan.app/Contents/MacOS");
        let path_dir = d.path().join("path");
        for dir in [&home.join(".local/bin"), &app, &path_dir] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let in_path = |b: &str| Some(path_dir.join(b)).filter(|p| p.is_file());
        assert_eq!(find_cli_in(&home, Some(&app), &in_path), None);

        std::fs::write(home.join(".local/bin/steno"), "").unwrap();
        assert_eq!(find_cli_in(&home, Some(&app), &in_path), Some(FoundCli { path: home.join(".local/bin/steno"), bundled: false }));

        let bundled = app.join(crate::paths::exe_name("khairan"));
        std::fs::write(&bundled, "").unwrap();
        let found = find_cli_in(&home, Some(&app), &in_path);
        assert_eq!(found, Some(FoundCli { path: bundled.clone(), bundled: true }));
        assert_eq!(offers_link(found.as_ref()), cfg!(target_os = "macos"));
        assert_eq!(find_cli_in(&home, None, &in_path).map(|c| c.path), Some(home.join(".local/bin/steno")));

        std::fs::write(path_dir.join("khairan"), "").unwrap();
        assert_eq!(find_cli_in(&home, Some(&app), &in_path), Some(FoundCli { path: path_dir.join("khairan"), bundled: false }));

        std::fs::write(home.join(".local/bin/khairan"), "").unwrap();
        let found = find_cli_in(&home, Some(&app), &in_path);
        assert_eq!(found, Some(FoundCli { path: home.join(".local/bin/khairan"), bundled: false }));
        assert!(!offers_link(found.as_ref()));
    }

    /// The link is offered only for a CLI inside a `.app` bundle: not for one next to a
    /// development build (`target/debug`) or the packaged Linux app (`/usr/bin`).
    #[test]
    fn only_a_cli_inside_an_app_bundle_is_offered_a_link() {
        assert!(in_app_bundle(Path::new("/Applications/Khairan.app/Contents/MacOS")));
        assert!(in_app_bundle(Path::new("/Users/x/Applications/Khairan.app/Contents/MacOS")));
        assert!(!in_app_bundle(Path::new("/usr/bin")));
        assert!(!in_app_bundle(Path::new("/src/khairan/target/debug")));
        assert!(!in_app_bundle(Path::new("/Applications/Khairan/Contents/MacOS")));
        let dev = FoundCli { path: PathBuf::from("/src/khairan/target/debug/khairan"), bundled: true };
        assert!(!offers_link(Some(&dev)));
    }

    #[cfg(unix)]
    #[test]
    fn link_cli_creates_the_link_and_never_replaces_another_file() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let app = d.path().join("Khairan.app/Contents/MacOS");
        std::fs::create_dir_all(&app).unwrap();
        let target = app.join("khairan");
        std::fs::write(&target, "#!/bin/sh\n").unwrap();
        let link = home.join(".local/bin/khairan");
        let bin = home.join(".local/bin");
        let with_bin = std::env::join_paths([Path::new("/usr/bin"), &bin]).unwrap();

        // No ~/.local/bin yet, and a login shell PATH without it: created, with the line to add.
        let r = link_cli_in(&home, &target, Some(std::ffi::OsStr::new("/usr/bin:/bin")), std::ffi::OsStr::new("/bin/zsh")).unwrap();
        assert_eq!(r.state, "created");
        assert_eq!(std::fs::read_link(&link).unwrap(), target);
        assert_eq!((r.profile.as_deref(), r.path_line.as_deref()), (Some("~/.zprofile"), Some(r#"export PATH="$HOME/.local/bin:$PATH""#)));
        assert_eq!((r.link, r.target), (link.display().to_string(), target.display().to_string()));

        // Already there, in the PATH: nothing to do, nothing to add.
        let r = link_cli_in(&home, &target, Some(&with_bin), std::ffi::OsStr::new("/bin/zsh")).unwrap();
        assert_eq!((r.state.as_str(), r.path_line), ("present", None));
        // The PATH could not be read: no advice either.
        let r = link_cli_in(&home, &target, None, std::ffi::OsStr::new("/bin/zsh")).unwrap();
        assert_eq!((r.state.as_str(), r.path_line), ("present", None));

        // A link to a file that is gone (the app moved): replaced.
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(d.path().join("gone/khairan"), &link).unwrap();
        let r = link_cli_in(&home, &target, Some(&with_bin), std::ffi::OsStr::new("")).unwrap();
        assert_eq!(r.state, "created");
        assert_eq!(std::fs::read_link(&link).unwrap(), target);

        // Another file (the user's own script, a link to another program): left as it is.
        std::fs::remove_file(&link).unwrap();
        std::fs::write(&link, "mine").unwrap();
        let r = link_cli_in(&home, &target, Some(std::ffi::OsStr::new("/usr/bin")), std::ffi::OsStr::new("/bin/zsh")).unwrap();
        assert_eq!((r.state.as_str(), r.path_line), ("conflict", None));
        assert_eq!(std::fs::read_to_string(&link).unwrap(), "mine");
        std::fs::remove_file(&link).unwrap();
        let other = d.path().join("other");
        std::fs::write(&other, "other").unwrap();
        std::os::unix::fs::symlink(&other, &link).unwrap();
        assert_eq!(link_cli_in(&home, &target, None, std::ffi::OsStr::new("")).unwrap().state, "conflict");
        assert_eq!(std::fs::read_link(&link).unwrap(), other);
    }

    /// The start of a compiled macOS program, as the CLI is.
    #[cfg(unix)]
    const PROGRAM: &[u8] = &[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 1];

    /// A home whose `~/.local/bin/khairan` is a copy, and the CLI inside the app.
    #[cfg(unix)]
    fn copied_cli(content: &[u8]) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let app = d.path().join("Khairan.app/Contents/MacOS");
        std::fs::create_dir_all(&app).unwrap();
        let target = app.join("khairan");
        std::fs::write(&target, PROGRAM).unwrap();
        let bin = d.path().join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let command = bin.join("khairan");
        std::fs::write(&command, content).unwrap();
        (d, target, command)
    }

    /// The copy an install script left at an older version (#1661), or at this one, becomes the link
    /// to the app's CLI: the next update of the app, whatever makes it, is the command's too.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_copy_of_the_cli_becomes_the_link_to_the_app() {
        for said in ["khairan 2.0.0", "khairan 2.1.0", "steno 1.2.1"] {
            let (d, target, command) = copied_cli(PROGRAM);
            std::os::unix::fs::symlink("khairan", d.path().join(".local/bin/steno")).unwrap();
            let was = replace_copied_cli_in(d.path(), &target, "2.1.0", async |_: &Path| Some(said.to_string())).await.unwrap();
            assert_eq!(was.as_deref(), said.split_once(' ').map(|(_, v)| v), "{said}");
            assert_eq!(std::fs::read_link(&command).unwrap(), target, "{said}");
            // Sténo 1.x's name follows, and nothing else is left in the folder.
            assert_eq!(d.path().join(".local/bin/steno").canonicalize().unwrap(), target.canonicalize().unwrap());
            assert_eq!(std::fs::read_dir(d.path().join(".local/bin")).unwrap().count(), 2, "{said}");
        }
    }

    /// Whatever is not an older copy of the CLI stays as it is: a newer one, another program, one
    /// that does not answer.
    #[cfg(unix)]
    #[tokio::test]
    async fn another_command_named_khairan_is_never_replaced() {
        for said in [Some("khairan 2.2.0"), Some("khairan 10.0.0"), Some("caravan 1.0.0"), Some("khairan"), Some("khairan next"), None] {
            let (d, target, command) = copied_cli(PROGRAM);
            let was = replace_copied_cli_in(d.path(), &target, "2.1.0", async |_: &Path| said.map(String::from)).await.unwrap();
            assert_eq!(was, None, "{said:?}");
            assert!(std::fs::symlink_metadata(&command).unwrap().is_file(), "{said:?}");
            assert_eq!(std::fs::read(&command).unwrap(), PROGRAM, "{said:?}");
        }
    }

    /// A script of the user around the CLI answers with the CLI's version, and a link is someone's
    /// choice: neither is even started.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_script_or_a_link_named_khairan_is_not_started() {
        let asked = async |_: &Path| -> Option<String> { panic!("started") };
        let (d, target, command) = copied_cli(b"#!/bin/sh\nexec /opt/khairan \"$@\"\n");
        assert_eq!(replace_copied_cli_in(d.path(), &target, "2.1.0", asked).await.unwrap(), None);
        assert!(std::fs::read(&command).unwrap().starts_with(b"#!/bin/sh"));

        let other = d.path().join("other");
        std::fs::write(&other, PROGRAM).unwrap();
        std::fs::remove_file(&command).unwrap();
        std::os::unix::fs::symlink(&other, &command).unwrap();
        assert_eq!(replace_copied_cli_in(d.path(), &target, "2.1.0", asked).await.unwrap(), None);
        assert_eq!(std::fs::read_link(&command).unwrap(), other);

        // No command: none is made (that is the user's click, `link_cli`).
        std::fs::remove_file(&command).unwrap();
        assert_eq!(replace_copied_cli_in(d.path(), &target, "2.1.0", asked).await.unwrap(), None);
        assert!(!command.exists());
    }

    #[test]
    fn no_link_to_the_disk_image_or_a_translocated_app() {
        assert!(runs_from_a_temporary_place(Path::new("/Volumes/Khairan 9.9.9/Khairan.app/Contents/MacOS/khairan")));
        assert!(runs_from_a_temporary_place(Path::new(
            "/private/var/folders/xy/T/AppTranslocation/0000-1111/d/Khairan.app/Contents/MacOS/khairan"
        )));
        assert!(!runs_from_a_temporary_place(Path::new("/Applications/Khairan.app/Contents/MacOS/khairan")));
    }

    #[test]
    fn path_advice_follows_the_login_shell() {
        let advice = |s: &str| path_advice(std::ffi::OsStr::new(s));
        assert_eq!(advice("/bin/zsh").0, "~/.zprofile");
        assert_eq!(advice("").0, "~/.zprofile");
        assert_eq!(advice("/opt/homebrew/bin/bash").0, "~/.bash_profile");
        assert_eq!(advice("/usr/local/bin/fish"), ("~/.config/fish/config.fish", "fish_add_path $HOME/.local/bin"));
        assert_eq!(advice("/bin/ksh").0, "~/.profile");
    }
}
