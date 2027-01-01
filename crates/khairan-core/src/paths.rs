//! Emplacements des fichiers. `KHAIRAN_HOME` (ou `STENO_HOME`) remplace tout (tests, Linux, dev).
//!
//! Also where the programs Khairan starts are looked up ([`effective_path`]): Khairan never writes
//! its own environment, it hands the completed `PATH` to each lookup and each child process.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

/// Environment override for the data folder: `KHAIRAN_HOME` first, then `STENO_HOME` for
/// compatibility with earlier installs and scripts.
fn env_home() -> Option<PathBuf> {
    env_home_from(std::env::var("KHAIRAN_HOME").ok().as_deref(), std::env::var("STENO_HOME").ok().as_deref())
}

fn env_home_from(khairan: Option<&str>, steno: Option<&str>) -> Option<PathBuf> {
    khairan.filter(|h| !h.is_empty()).or_else(|| steno.filter(|h| !h.is_empty())).map(PathBuf::from)
}

/// Whether the data is somewhere else than in the user's usual folder: tests, development, a trial of
/// the app, a phone.
pub(crate) fn data_folder_is_given() -> bool {
    env_home().is_some() || APP_FOLDERS.get().is_some()
}

/// The folders the app gave ([`use_app_folders`]).
static APP_FOLDERS: OnceLock<AppFolders> = OnceLock::new();

struct AppFolders {
    data: PathBuf,
    cache: PathBuf,
}

/// Keeps everything in the folders given by the app that embeds the core: on a phone, an app has
/// folders of its own, which only the system's own interfaces name. To call once, before anything
/// else of the core; returns `false`, and changes nothing, once the folders are chosen.
pub fn use_app_folders(data: PathBuf, cache: PathBuf) -> bool {
    APP_FOLDERS.set(AppFolders { data, cache }).is_ok()
}

/// The folder the app gave, else the one asked for by the environment (tests, development). In that order: cargo sets
/// `KHAIRAN_HOME` for all it starts (`.cargo/config.toml`), the tests of the app that gives its folders included.
fn given_folder(app: Option<&PathBuf>, env: Option<PathBuf>) -> Option<PathBuf> {
    app.cloned().or(env)
}

/// Resolves the app folder under `parent`: `Khairan` by default, falling back to an existing
/// `Steno` folder when `Khairan` does not exist yet so earlier installs keep their data untouched.
fn resolve_app_dir(parent: Option<PathBuf>) -> PathBuf {
    let base = parent.unwrap_or_else(|| PathBuf::from("."));
    let khairan = base.join("Khairan");
    let legacy = base.join("Steno");
    if !khairan.exists() && legacy.exists() { legacy } else { khairan }
}

/// Dossier des données : `~/Library/Application Support/Khairan` sur macOS,
/// `~/.local/share/Khairan` sous Linux (`$XDG_DATA_HOME/Khairan`), `%LOCALAPPDATA%\Khairan` on
/// Windows (falling back to an existing `Steno` folder if present).
pub(crate) fn home() -> PathBuf {
    // Unit tests keep to their own folders, whatever the environment (see `user_dir`).
    if !cfg!(test)
        && let Some(h) = given_folder(APP_FOLDERS.get().map(|f| &f.data), env_home())
    {
        return h;
    }
    user_dir("data", data_parent())
}

/// The user's folder that holds Khairan's data folder: `dirs::data_dir()` on macOS and Linux, the
/// local `%LOCALAPPDATA%` on Windows rather than the roaming `%APPDATA%` that `dirs::data_dir()`
/// names there: the database, the kept audio and the models (about 700 MB) belong to this
/// computer and must not follow a roaming profile to a server.
fn data_parent() -> Option<PathBuf> {
    if cfg!(windows) { dirs::data_local_dir() } else { dirs::data_dir() }
}

/// Khairan's folder in one of the user's own (`kind`: `data` or `cache`).
#[cfg(not(test))]
fn user_dir(_kind: &str, parent: Option<PathBuf>) -> PathBuf {
    resolve_app_dir(parent)
}

/// Unit tests never read, write or delete the user's own folders: each one has its own (it runs on
/// one thread), under the system's temporary folder. See [`test_dirs`].
#[cfg(test)]
fn user_dir(kind: &str, _parent: Option<PathBuf>) -> PathBuf {
    test_dirs::own().join(kind)
}

/// Folders of the unit tests: one per thread, inside a private folder new to this test run (never
/// one an earlier run left behind). A thread's folder is removed when the thread ends, a failed
/// test included (its panic ends the thread), and the run folder once no thread uses it.
#[cfg(test)]
mod test_dirs {
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// The run folder and how many threads use it.
    static RUN: Mutex<Option<(PathBuf, usize)>> = Mutex::new(None);

    struct Own(PathBuf);

    impl Own {
        fn new() -> Own {
            let mut run = RUN.lock().unwrap_or_else(|e| e.into_inner());
            let (dir, users) = run.get_or_insert_with(|| {
                let mut new = tempfile::Builder::new();
                new.prefix("steno-unit-tests-");
                #[cfg(unix)]
                new.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
                (new.tempdir().expect("temporary folder for the unit tests").keep(), 0)
            });
            *users += 1;
            let thread: String = format!("{:?}", std::thread::current().id()).chars().filter(char::is_ascii_digit).collect();
            Own(dir.join(thread))
        }
    }

    impl Drop for Own {
        fn drop(&mut self) {
            let mut run = RUN.lock().unwrap_or_else(|e| e.into_inner());
            let _ = std::fs::remove_dir_all(&self.0);
            if let Some((dir, users)) = run.as_mut() {
                *users -= 1;
                if *users == 0 {
                    let _ = std::fs::remove_dir_all(dir);
                    *run = None;
                }
            }
        }
    }

    thread_local!(static OWN: Own = Own::new());

    /// This thread's folder.
    pub(super) fn own() -> PathBuf {
        OWN.with(|own| own.0.clone())
    }
}

/// The database: `khairan.db`, or Sténo 1.x's `steno.db` as long as it has not been renamed
/// ([`ensure_dirs`] renames it; when that fails, the data stays where it is and is still found).
pub fn db_path() -> PathBuf {
    db_path_in(&home())
}

fn db_path_in(dir: &Path) -> PathBuf {
    let db = dir.join(DB_FILE);
    let legacy = dir.join(LEGACY_DB_FILE);
    if !db.exists() && legacy.exists() { legacy } else { db }
}

/// The database's file name.
const DB_FILE: &str = "khairan.db";
/// Its name before the rename (Sténo 1.x).
const LEGACY_DB_FILE: &str = "steno.db";

/// Reads `KHAIRAN_<suffix>` first, falling back to `STENO_<suffix>` for backward compatibility.
pub fn env_var(suffix: &str) -> Option<String> {
    std::env::var(format!("KHAIRAN_{suffix}"))
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var(format!("STENO_{suffix}")).ok().filter(|v| !v.is_empty()))
}

/// Reads `KHAIRAN_<suffix>` first (as `OsString`), falling back to `STENO_<suffix>`.
pub fn env_var_os(suffix: &str) -> Option<OsString> {
    std::env::var_os(format!("KHAIRAN_{suffix}"))
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os(format!("STENO_{suffix}")).filter(|v| !v.is_empty()))
}

/// Tampons audio temporaires : `~/Library/Caches/Khairan` sur macOS, `~/.cache/Khairan` sous
/// Linux (with fallback to an existing `Steno` folder), `%LOCALAPPDATA%\Khairan\cache` on Windows
/// (the system's cache folder there is `%LOCALAPPDATA%` itself, which already holds the data
/// folder).
pub(crate) fn cache_dir() -> PathBuf {
    if let Some(folders) = APP_FOLDERS.get() {
        return folders.cache.clone();
    }
    if !cfg!(test) && (cfg!(windows) || env_home().is_some()) {
        return home().join("cache");
    }
    user_dir("cache", dirs::cache_dir())
}

/// The files a phone was given to import, for as long as the import takes.
pub fn import_dir() -> PathBuf {
    cache_dir().join("import")
}

/// Dossiers d'exécution des agents (un par réunion, stable pour la reprise de session).
pub(crate) fn runs_dir() -> PathBuf {
    home().join("runs")
}

/// Meeting id usable as a folder name: 1 to 128 characters among `A-Z a-z 0-9 _ -`
/// (never `.`, `..` or `/`).
pub(crate) fn valid_meeting_id(id: &str) -> bool {
    (1..=128).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Folder of a meeting, direct child of `base` (`runs`, `cache`); `None` if the id cannot
/// name such a folder.
pub(crate) fn meeting_subdir(base: &Path, id: &str) -> Option<PathBuf> {
    if !valid_meeting_id(id) {
        return None;
    }
    let dir = base.join(id);
    (dir.parent() == Some(base) && dir.file_name().map(|n| n == id).unwrap_or(false)).then_some(dir)
}

/// Kept meeting audio (D-004), one file per meeting whose audio the user chose to keep.
pub(crate) fn audio_dir() -> PathBuf {
    home().join("audio")
}

/// Files attached to notes (#1095), each named by the SHA-256 of its content.
pub(crate) fn files_dir() -> PathBuf {
    home().join("files")
}

/// Temporary copies of attached files opened in another app, one private folder each, removed
/// when Khairan quits (and by the cleanup at its next start after a crash).
pub(crate) fn opened_files_dir() -> PathBuf {
    cache_dir().join("opened")
}

pub(crate) fn backups_dir() -> PathBuf {
    home().join("backups")
}

pub fn logs_dir() -> PathBuf {
    home().join("logs")
}

/// Size above which a log file is rotated before it is opened ([`rotate_log`]): `khairan.log` at
/// each start of the app, `update.log` at each update.
pub const LOG_ROTATE_BYTES: u64 = 10 * 1024 * 1024;

/// Keeps a log file bounded: when `path` is larger than `max_bytes`, it is renamed to
/// `<name>.1`, replacing the previous one, so at most two files are kept. Returns whether it was
/// rotated; a missing file is left alone.
pub fn rotate_log(path: &Path, max_bytes: u64) -> std::io::Result<bool> {
    let len = match std::fs::metadata(path) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if len <= max_bytes {
        return Ok(false);
    }
    let mut previous = path.as_os_str().to_owned();
    previous.push(".1");
    std::fs::rename(path, previous)?;
    Ok(true)
}

/// Modèles audio du sidecar Linux (Parakeet, Silero…) : `KHAIRAN_MODELS_DIR` / `STENO_MODELS_DIR`,
/// sinon `$KHAIRAN_HOME/models` / `$STENO_HOME/models`, sinon `~/.local/share/Khairan/models`
/// (avec repli sur `Steno/models` si le dossier existe déjà).
/// (Sur macOS, le sidecar Swift range ses modèles lui-même, via FluidAudio.)
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "only the Linux sidecar has a models folder"))]
pub(crate) fn models_dir() -> PathBuf {
    let models = env_var("MODELS_DIR");
    let home_env = env_home().map(|p| p.to_string_lossy().into_owned());
    models_dir_from(models.as_deref(), home_env.as_deref(), data_parent())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "only the Linux sidecar has a models folder"))]
fn models_dir_from(models: Option<&str>, steno_home: Option<&str>, data: Option<PathBuf>) -> PathBuf {
    if let Some(m) = models.filter(|m| !m.is_empty()) {
        return PathBuf::from(m);
    }
    if let Some(h) = steno_home.filter(|h| !h.is_empty()) {
        return PathBuf::from(h).join("models");
    }
    resolve_app_dir(data).join("models")
}

/// Reprend les données de l'ancien nom de l'app (« Scribe ») : dossiers des données et des
/// tampons, et base `scribe.db` → `steno.db` (avec ses fichiers WAL). Sans effet si les
/// nouveaux emplacements existent déjà ou si `KHAIRAN_HOME` / `STENO_HOME` est fixé.
pub fn migrate_legacy() -> std::io::Result<()> {
    // Unit tests never move the user's own folders (see `user_dir`).
    // The former name never shipped on Windows: a `Scribe` folder there belongs to another app.
    if cfg!(test) || cfg!(windows) || data_folder_is_given() {
        return Ok(());
    }
    for (base, new) in [(data_parent(), home()), (dirs::cache_dir(), cache_dir())] {
        let Some(old) = base.map(|b| b.join("Scribe")) else { continue };
        if old.is_dir() && !new.exists() {
            std::fs::rename(&old, &new)?;
        }
    }
    migrate_db_file(&home())
}

/// Renames the database of a former name (`steno.db`, `scribe.db`) to `khairan.db`, with its WAL
/// files. These go first, and come back if the database itself cannot be renamed (a file another
/// program keeps open on Windows): a database is never left without the WAL that holds its last
/// writes, and [`db_path`] keeps finding it under its former name.
fn migrate_db_file(dir: &Path) -> std::io::Result<()> {
    if dir.join(DB_FILE).exists() {
        return Ok(());
    }
    let Some(legacy) = [LEGACY_DB_FILE, "scribe.db"].into_iter().find(|f| dir.join(f).exists()) else {
        return Ok(());
    };
    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    for suffix in ["-wal", "-shm", ""] {
        let (old, new) = (dir.join(format!("{legacy}{suffix}")), dir.join(format!("{DB_FILE}{suffix}")));
        if !old.exists() {
            continue;
        }
        if let Err(e) = std::fs::rename(&old, &new) {
            for (old, new) in moved.iter().rev() {
                let _ = std::fs::rename(new, old);
            }
            return Err(e);
        }
        moved.push((old, new));
    }
    Ok(())
}

pub fn ensure_dirs() -> std::io::Result<()> {
    if let Err(e) = migrate_legacy() {
        tracing::warn!("data kept under the former name could not be taken over: {e}");
    }
    if let Err(e) = migrate_db_file(&home()) {
        tracing::warn!("the database keeps its former name, it could not be renamed to {DB_FILE}: {e}");
    }
    for d in [home(), cache_dir(), runs_dir(), backups_dir(), logs_dir()] {
        create_private_dir(&d)?;
    }
    Ok(())
}

/// Creates a folder (and its parents) readable by the user only (0700 on Unix); an existing
/// folder is brought back to 0700 when possible. Transcripts, prompts and logs are stored
/// there.
///
/// On Windows the folder gets a protected access list (nothing inherited from its parent) that
/// grants the user, `SYSTEM` and the administrators only, as the user's profile does, and that
/// every file and folder inside inherits: the same under `%LOCALAPPDATA%` and in a `KHAIRAN_HOME`
/// elsewhere. A folder whose list is already protected is left as it is (`win32::make_owner_only`).
/// A volume without access lists (FAT, some network shares) only gets a warning in the log.
pub(crate) fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    if dir.as_os_str().is_empty() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        Ok(())
    }
    #[cfg(windows)]
    {
        std::fs::create_dir_all(dir)?;
        if let Err(e) = crate::win32::make_owner_only(dir) {
            tracing::warn!("{}: access list not restricted to the user: {e}", dir.display());
        }
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        std::fs::create_dir_all(dir)
    }
}

/// Writes a file readable by the user only (0600 on Unix), even if it already existed. On Windows
/// it inherits its folder's owner-only access list (see [`create_private_dir`]).
pub(crate) fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        opts.mode(0o600);
        let mut f = opts.open(path)?;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        f.write_all(data)
    }
    #[cfg(not(unix))]
    {
        opts.open(path)?.write_all(data)
    }
}

// MARK: - Programs

/// Marks the `PATH` printed by the login shell, so whatever its profile prints is ignored.
#[cfg_attr(windows, allow(dead_code, reason = "no login shell on Windows"))]
const PATH_MARKER: &str = "__KHAIRAN_PATH__";

/// Time the login shell gets to print its `PATH`: a profile that waits for a terminal must not
/// block every program lookup.
#[cfg_attr(windows, allow(dead_code, reason = "no login shell on Windows"))]
const LOGIN_SHELL_TIMEOUT: Duration = Duration::from_secs(10);

/// `PATH` for the programs Khairan looks up and starts (agent CLIs, document converters, build
/// tools, the sidecar).
///
/// Started from the Finder, the Dock, a desktop shortcut or the session (launchd on macOS, the
/// applications menu or autostart on Linux), the app inherits a minimal `PATH` without the agent
/// CLIs (`~/.local/bin/claude`, Homebrew, nvm…). In order, without duplicates or empty entries:
/// 1. the process `PATH`, read on every call, so an explicit `PATH` (a terminal, the tests, the
///    fake agents of `fixtures/fake-bin`) always wins;
/// 2. the `PATH` of the user's login shell (rustup, asdf, mise, nvm… set up in the profile),
///    asked once per process, and only when it has no controlling terminal; on Windows, the
///    system and user `Path` of the registry instead, read once per process (a program installed
///    after the session started is found without logging out);
/// 3. the usual install directories (`~/.local/bin`, `~/.cargo/bin`, Homebrew, `/usr/local/bin`,
///    npm, Bun and Volta, Snap, `/usr/bin`, `/bin`; on Windows: npm, WinGet, Scoop, Cargo,
///    `~\.local\bin`, Node.js and `System32`).
pub fn effective_path() -> OsString {
    // An app on a phone starts no program, and has no login shell to ask.
    if cfg!(any(target_os = "ios", target_os = "android")) {
        return OsString::new();
    }
    let current = std::env::var_os("PATH").unwrap_or_default();
    merge_paths(&[&current, login_shell_path()], &standard_dirs())
}

/// The real path of `path`, links followed, as people and other programs write it: for a path that is shown, or given to
/// the agent.
///
/// On Windows, [`Path::canonicalize`] answers `\\?\C:\Code`. Nobody writes a path so, and Git Bash, where the agent runs its
/// commands, reads it as another one.
///
/// # Errors
///
/// Those of [`Path::canonicalize`]: nothing is there, or it cannot be read.
pub fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    let real = path.canonicalize()?;
    // Some names only mean what they say in the long form: Windows drops a final dot, and `aux` is a device.
    let written = real.to_str().and_then(without_prefix).filter(|p| p.canonicalize().is_ok_and(|again| again == real));
    Ok(written.unwrap_or(real))
}

/// `C:\Code` for `\\?\C:\Code`, `\\server\code` for `\\?\UNC\server\code`, `None` for anything else.
fn without_prefix(real: &str) -> Option<PathBuf> {
    let path = real.strip_prefix(r"\\?\")?;
    if let Some(share) = path.strip_prefix(r"UNC\") {
        return Some(format!(r"\\{share}").into());
    }
    path.get(1..)?.starts_with(r":\").then(|| path.into())
}

/// File name of the program `name` on this system: `name.exe` on Windows, `name` elsewhere. For
/// the programs installed with Khairan and looked up by path (the audio sidecar, `khairan-llm`);
/// [`resolve_program`] adds the suffix by itself.
pub fn exe_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Full path of `bin`, searched in [`effective_path`]; a name with a `/` is taken as a path
/// relative to the current directory.
pub fn resolve_program(bin: impl AsRef<OsStr>) -> Result<PathBuf, which::Error> {
    resolve_in(bin, &effective_path())
}

/// Windows: the creation flag of every program Khairan starts, so that none opens a terminal window.
///
/// The app has no console. Windows gives each console program it starts (the audio sidecar, an agent,
/// curl) one of its own, in a window that comes in front of the user's work. With this flag the
/// program gets its console without the window, and so do the programs it starts in turn, which share
/// it (`DETACHED_PROCESS` would give it none: each of those would then open its own).
///
/// `creation_flags` replaces the flags set before: a command that needs another one sets both.
#[cfg(windows)]
pub(crate) const NO_WINDOW: u32 = windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

/// What the `curl` of this system is given for every download.
///
/// That of Windows asks whether the certificate of a site was revoked, and refuses the site when the certificate does not
/// say where to ask. The network of many companies looks into the connections and puts certificates of its own in place
/// of the sites', which say nothing of it: no new version was found there, and the model of the local AI did not come.
/// With this option, it asks where it can. A certificate that was revoked is still refused, and so is one that the
/// computer does not trust.
pub(crate) const CURL_OPTIONS: &[&str] = if cfg!(windows) { &["--ssl-revoke-best-effort"] } else { &[] };

/// What `curl` is given for each file it brings, so that it never waits for ever: it gives up on a connection that does
/// not come (30 s), and on one that goes silent (under 1 kB/s for a minute), as when the computer wakes up elsewhere.
pub(crate) const CURL_GIVES_UP: &[&str] = &["--connect-timeout", "30", "--speed-limit", "1000", "--speed-time", "60"];

/// What `curl` is given to go through `proxy`, that `khairan_protocol::proxy` found for the address it brings.
pub(crate) fn curl_through(proxy: Option<String>) -> Vec<String> {
    proxy.map(|proxy| vec!["--proxy".into(), proxy]).unwrap_or_default()
}

/// What `curl` writes when a proxy that asks who the user is refused it: status 407, in the words of a recent one, of any
/// when a status is an error for it (`--fail`), then of an older one.
pub(crate) const PROXY_ASKS_WHO: &[&str] = &["response 407", "error: 407", "HTTP code 407"];

/// Whether `curl`, that wrote `said`, was refused by a proxy that asks who the user is.
pub(crate) fn proxy_asks_who(said: &str) -> bool {
    PROXY_ASKS_WHO.iter().any(|status| said.contains(status))
}

/// Why `curl`, that wrote `said`, failed, as the user reads it.
pub(crate) fn why_curl_failed(said: &str) -> &str {
    if proxy_asks_who(said) { khairan_protocol::proxy::ASKS_WHO } else { said.trim() }
}

/// `std::process::Command` for `program`, whose `PATH` is [`effective_path`]: a script it runs
/// (`#!/usr/bin/env node`) finds its interpreter the same way Khairan found the script. On Windows,
/// it opens no terminal window.
pub fn command(program: impl AsRef<OsStr>) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    cmd.env("PATH", effective_path());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, NO_WINDOW);
    cmd
}

/// Tokio version of [`command`].
pub(crate) fn async_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    command(program).into()
}

fn resolve_in(bin: impl AsRef<OsStr>, path: &OsStr) -> Result<PathBuf, which::Error> {
    resolve_preferring(bin.as_ref(), path, std::env::consts::EXE_SUFFIX)
}

/// Looks `bin` up in `path`, a bare name first as `<bin><native>` in every directory of `path`.
///
/// On Windows (`native` = `.exe`), npm installs each CLI as a `.cmd` shim, which Windows runs
/// through `cmd.exe`: Rust then refuses the arguments it cannot quote safely for it, and the
/// shim adds a `cmd.exe` between Khairan and the agent. When the same CLI also has a native
/// `.exe` (Claude Code's installer, WinGet, Scoop), that one wins even when the shim's folder
/// comes first in the `PATH`. Elsewhere `native` is empty and this is a plain lookup.
fn resolve_preferring(bin: &OsStr, path: &OsStr, native: &str) -> Result<PathBuf, which::Error> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir());
    if !native.is_empty() && Path::new(bin).components().count() == 1 {
        let mut name = bin.to_os_string();
        name.push(native);
        if let Ok(found) = which::which_in(&name, Some(path), &cwd) {
            return Ok(found);
        }
    }
    which::which_in(bin, Some(path), cwd)
}

/// Usual install directories of command-line tools on this system.
fn standard_dirs() -> Vec<PathBuf> {
    if cfg!(windows) {
        windows_standard_dirs(|name| std::env::var_os(name))
    } else {
        unix_standard_dirs(std::env::var_os("HOME").as_deref())
    }
}

/// Usual install directories of command-line tools on Windows, from the environment variables
/// `var` gives (`USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `ProgramFiles`, `SystemRoot`): the
/// native installers of the agent CLIs (`%USERPROFILE%\.local\bin`), Cargo, npm's global folder,
/// WinGet, Scoop, Bun, Volta, Node.js, then the system's own folders. A directory whose variable
/// is missing or not an absolute path is left out.
#[cfg_attr(not(windows), allow(dead_code, reason = "only used on Windows, tested everywhere"))]
fn windows_standard_dirs(var: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let under = |name: &str, parts: &[&str]| {
        let base = PathBuf::from(var(name)?);
        base.is_absolute().then(|| parts.iter().fold(base, |dir, part| dir.join(part)))
    };
    [
        under("USERPROFILE", &[".local", "bin"]),
        under("USERPROFILE", &[".cargo", "bin"]),
        under("APPDATA", &["npm"]),
        under("LOCALAPPDATA", &["Microsoft", "WinGet", "Links"]),
        under("USERPROFILE", &["scoop", "shims"]),
        under("USERPROFILE", &[".bun", "bin"]),
        under("LOCALAPPDATA", &["Volta", "bin"]),
        under("ProgramFiles", &["nodejs"]),
        under("SystemRoot", &["System32"]),
        under("SystemRoot", &[]),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Usual install directories of command-line tools on macOS and Linux. Those under `home` are
/// left out when it is missing or not an absolute path.
#[cfg_attr(windows, allow(dead_code, reason = "not used on Windows"))]
fn unix_standard_dirs(home: Option<&OsStr>) -> Vec<PathBuf> {
    let home = home.map(Path::new).filter(|h| h.is_absolute());
    let in_home = |dir: &str| home.map(|h| h.join(dir));
    let system = |dir: &str| Some(PathBuf::from(dir));
    [
        in_home(".local/bin"),
        in_home(".cargo/bin"),
        system("/opt/homebrew/bin"),
        // Rust installed by Homebrew (rustup is keg-only): needed by updates built from source.
        system("/opt/homebrew/opt/rustup/bin"),
        system("/opt/homebrew/sbin"),
        system("/usr/local/bin"),
        in_home(".npm-global/bin"),
        in_home(".bun/bin"),
        in_home(".volta/bin"),
        system("/snap/bin"),
        system("/home/linuxbrew/.linuxbrew/bin"),
        system("/usr/bin"),
        system("/bin"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Joins the `PATH` lists in `lists`, then the directories of `extra`, keeping the first
/// occurrence of each directory, with this system's separator (`:`, `;` on Windows). Empty
/// entries (the current directory, for a shell) and entries that a `PATH` cannot hold (a NUL
/// byte; a `:` on Unix, a `"` on Windows) are dropped. A `C:\…` entry is kept on Windows.
fn merge_paths(lists: &[&OsStr], extra: &[PathBuf]) -> OsString {
    let mut dirs: Vec<PathBuf> = vec![];
    for dir in lists.iter().flat_map(std::env::split_paths).chain(extra.iter().cloned()) {
        let bytes = dir.as_os_str().as_encoded_bytes();
        if !bytes.is_empty() && !bytes.contains(&0) && std::env::join_paths([&dir]).is_ok() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    // Cannot fail: every entry was checked above.
    std::env::join_paths(&dirs).unwrap_or_default()
}

/// `PATH` of the user's login shell, asked once per process (empty when the shell fails).
///
/// Not asked when the process has a controlling terminal: it was started from a shell, whose
/// `PATH` it already has, and an interactive shell would take over the terminal's foreground
/// process group (Ctrl-C would reach the shell, not Khairan).
fn login_shell_path() -> &'static OsStr {
    LOGIN_PATH.get_or_init(ask_login_shell)
}

#[cfg(not(windows))]
fn ask_login_shell() -> OsString {
    if has_controlling_terminal() { OsString::new() } else { probe_login_shell().unwrap_or_default() }
}

/// Windows has no login shell to ask: the session's `PATH` is built from the registry, the
/// system's `Path` then the user's, which is read again here (see [`registry`]).
#[cfg(windows)]
fn ask_login_shell() -> OsString {
    registry::session_path()
}

static LOGIN_PATH: OnceLock<OsString> = OnceLock::new();

/// The `PATH` a new terminal gets: this process's own when it was started from one, else the
/// login shell's (Windows: the registry's). `None` when it could not be read. Call
/// [`program_lookup_ready`] first from async code.
pub(crate) fn terminal_path() -> Option<OsString> {
    #[cfg(not(windows))]
    if has_controlling_terminal() {
        return std::env::var_os("PATH");
    }
    Some(login_shell_path().to_os_string()).filter(|p| !p.is_empty())
}

/// Asks the login shell for its `PATH` now, on a thread of its own, rather than at the first
/// program lookup: `steno serve` and the app call it as they start (#375).
pub fn warm_up_program_lookup() {
    let spawned = std::thread::Builder::new().name("login-shell-path".into()).spawn(|| {
        tracing::debug!("PATH: {} directories", std::env::split_paths(&effective_path()).count());
    });
    if let Err(e) = spawned {
        tracing::debug!("login shell PATH asked at the first lookup: {e}");
    }
}

/// Waits, off the async runtime, until the login shell's `PATH` is known. The probe can take up
/// to [`LOGIN_SHELL_TIMEOUT`]: an async function about to look a program up calls this first,
/// so the probe (or a wait for the one [`warm_up_program_lookup`] started) never holds a Tokio
/// worker that sidecar events and agent output share (#375). Immediate once it is known.
pub(crate) async fn program_lookup_ready() {
    init_off_runtime(&LOGIN_PATH, ask_login_shell).await;
}

/// Fills `cell` with `init` on Tokio's blocking pool, unless it is already filled.
async fn init_off_runtime(cell: &'static OnceLock<OsString>, init: fn() -> OsString) {
    if cell.get().is_none()
        && let Err(e) = tokio::task::spawn_blocking(move || {
            cell.get_or_init(init);
        })
        .await
    {
        tracing::debug!("login shell PATH: {e}");
    }
}

#[cfg(not(windows))]
fn has_controlling_terminal() -> bool {
    cfg!(unix) && std::fs::File::open("/dev/tty").is_ok()
}

/// Expands the `%NAME%` references of a registry value of type `REG_EXPAND_SZ` with `var`, as
/// Windows does when it builds a session's environment. An unknown variable, or a lone `%`, is
/// left as it is.
#[cfg_attr(not(windows), allow(dead_code, reason = "only used on Windows, tested everywhere"))]
fn expand_env_refs(value: &str, var: impl Fn(&str) -> Option<OsString>) -> OsString {
    let mut out = OsString::new();
    let mut rest = value;
    while let Some(start) = rest.find('%') {
        let (before, after) = rest.split_at(start);
        out.push(before);
        let after = after.get(1..).unwrap_or_default();
        match after.find('%') {
            Some(end) => {
                let name = after.get(..end).unwrap_or_default();
                match (!name.is_empty()).then(|| var(name)).flatten() {
                    Some(v) => out.push(v),
                    None => {
                        out.push("%");
                        out.push(name);
                        out.push("%");
                    }
                }
                rest = after.get(end + 1..).unwrap_or_default();
            }
            None => {
                out.push("%");
                rest = after;
            }
        }
    }
    out.push(rest);
    out
}

/// The `PATH` that Windows gives a new session, and other values, read from the registry.
#[cfg(windows)]
pub mod registry {
    use std::ffi::{OsStr, OsString};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_EXPAND_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW,
    };

    const SYSTEM_ENVIRONMENT: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

    /// The system's `Path`, then the user's, their `%NAME%` references expanded (empty when
    /// neither can be read).
    pub(super) fn session_path() -> OsString {
        let system = string_value(HKEY_LOCAL_MACHINE, SYSTEM_ENVIRONMENT, "Path").unwrap_or_default();
        let user = string_value(HKEY_CURRENT_USER, "Environment", "Path").unwrap_or_default();
        super::merge_paths(&[&system, &user], &[])
    }

    /// A string value under `HKEY_LOCAL_MACHINE` (`machine`) or `HKEY_CURRENT_USER`, `None` when
    /// missing or unreadable (Windows build, WebView2 version for `steno doctor`; the app's entry
    /// at login).
    pub fn read_string(machine: bool, key: &str, name: &str) -> Option<String> {
        let root = if machine { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER };
        string_value(root, key, name).map(|v| v.to_string_lossy().into_owned())
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    /// A `REG_SZ` or `REG_EXPAND_SZ` value, expanded with this process's environment.
    fn string_value(root: HKEY, key: &str, name: &str) -> Option<OsString> {
        let (key, name) = (wide(key), wide(name));
        let mut buf: Vec<u16> = vec![0; 1024];
        for _ in 0..4 {
            let mut bytes = u32::try_from(buf.len() * 2).ok()?;
            let mut kind = 0u32;
            let status = get_value(root, &key, &name, &mut kind, &mut buf, &mut bytes);
            if status == ERROR_MORE_DATA {
                buf.resize(usize::try_from(bytes).ok()?.div_ceil(2) + 1, 0);
                continue;
            }
            if status != ERROR_SUCCESS {
                return None;
            }
            buf.truncate(usize::try_from(bytes).ok()? / 2);
            while buf.last() == Some(&0) {
                buf.pop();
            }
            let text = OsString::from_wide(&buf);
            if kind != REG_EXPAND_SZ {
                return Some(text);
            }
            return Some(super::expand_env_refs(&text.to_string_lossy(), |v| std::env::var_os(v)));
        }
        None
    }

    /// `RegGetValueW` for a string value, unexpanded; `bytes` holds the size of `buf` in bytes
    /// and receives the size of the value.
    #[expect(unsafe_code, reason = "reading the registry is a Win32 call; std has no API for it")]
    fn get_value(root: HKEY, key: &[u16], name: &[u16], kind: &mut u32, buf: &mut [u16], bytes: &mut u32) -> u32 {
        if key.last() != Some(&0) || name.last() != Some(&0) || usize::try_from(*bytes).map_or(true, |b| b > buf.len() * 2) {
            return u32::MAX;
        }
        // SAFETY: `key` and `name` are NUL-terminated UTF-16 strings (checked above) that outlive
        // the call; `buf` is writable for `*bytes` bytes (checked above), and `kind` and `bytes`
        // are valid for writes. `RegGetValueW` writes no more than `*bytes` bytes into `buf` and
        // returns `ERROR_MORE_DATA` when the value does not fit. A predefined root key needs no
        // closing.
        unsafe {
            RegGetValueW(
                root,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
                kind,
                buf.as_mut_ptr().cast(),
                bytes,
            )
        }
    }
}

#[cfg(not(windows))]
fn probe_login_shell() -> Option<OsString> {
    use std::io::Read;
    use std::process::Stdio;
    let default_shell = if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/bash" };
    let shell = std::env::var_os("SHELL").filter(|s| !s.is_empty()).unwrap_or_else(|| default_shell.into());
    let mut child = match std::process::Command::new(&shell)
        .args(["-ilc", &format!("printf '{PATH_MARKER}%s{PATH_MARKER}' \"$PATH\"")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            tracing::warn!("login shell PATH unavailable ({}): {e}", Path::new(&shell).display());
            return None;
        }
    };
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Up to the closing marker only: a process the profile left running in the background
        // may keep the pipe open long after the shell exited.
        let mut out = Vec::new();
        let mut chunk = [0u8; 4096];
        let read = loop {
            match stdout.read(&mut chunk) {
                Ok(0) => break Ok(out),
                Ok(n) => {
                    out.extend_from_slice(chunk.get(..n).unwrap_or_default());
                    if marked_path(&out).is_some() {
                        break Ok(out);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => break Err(e),
            }
        };
        // Nobody listens any more once the probe timed out.
        let _ = tx.send(read);
    });
    let received = rx.recv_timeout(LOGIN_SHELL_TIMEOUT);
    // The shell exits right after printing; give it a moment before stopping it.
    for _ in 0..50 {
        if !matches!(child.try_wait(), Ok(None)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Answered or not, the shell does not outlive the probe.
    if matches!(child.try_wait(), Ok(None))
        && let Err(e) = child.kill()
    {
        tracing::debug!("login shell: {e}");
    }
    if let Err(e) = child.wait() {
        tracing::debug!("login shell: {e}");
    }
    match received {
        Ok(Ok(out)) => marked_path(&out),
        Ok(Err(e)) => {
            tracing::warn!("login shell PATH unreadable: {e}");
            None
        }
        Err(_) => {
            tracing::warn!("login shell PATH: no answer within {} s", LOGIN_SHELL_TIMEOUT.as_secs());
            None
        }
    }
}

/// The text between the first two [`PATH_MARKER`]s of `out`.
#[cfg_attr(windows, allow(dead_code, reason = "no login shell on Windows"))]
fn marked_path(out: &[u8]) -> Option<OsString> {
    let out = String::from_utf8_lossy(out);
    let (_, rest) = out.split_once(PATH_MARKER)?;
    let (path, _) = rest.split_once(PATH_MARKER)?;
    Some(path.into())
}

/// Test support: whether a program that `start` gives, started by the installed app, gets a terminal
/// window. The app has no console, so Windows gives each console program it starts one of its own.
///
/// `test`, the path of the test that asks, runs again in a process without a console (the app), which
/// runs it once more through `start` (the program), whose exit code says what it was given.
#[cfg(test)]
#[cfg(windows)]
pub(crate) fn opens_a_terminal(test: &str, start: impl Fn(&Path) -> std::process::Command) -> bool {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::DETACHED_PROCESS;
    const ROLE: &str = "KHAIRAN_TEST_TERMINAL";
    const WITHOUT: i32 = 40;
    const WITH: i32 = 41;
    let itself = std::env::current_exe().unwrap();
    let run = |mut cmd: std::process::Command, role: &str| cmd.args([test, "--exact"]).env(ROLE, role).status().unwrap().code().unwrap();
    match std::env::var(ROLE).as_deref() {
        Ok("program") => std::process::exit(if has_a_terminal() { WITH } else { WITHOUT }),
        Ok(_) => std::process::exit(run(start(&itself), "program")),
        Err(_) => {}
    }
    let mut app = std::process::Command::new(&itself);
    app.creation_flags(DETACHED_PROCESS);
    match run(app, "app") {
        WITH => true,
        WITHOUT => false,
        code => panic!("{test}: exit code {code}"),
    }
}

/// Test support: whether this process has a console with a window.
#[cfg(test)]
#[cfg(windows)]
#[expect(unsafe_code, reason = "GetConsoleWindow is a Win32 call that std has no API for")]
fn has_a_terminal() -> bool {
    // SAFETY: the call takes nothing, and only says which window the console of this process has.
    !unsafe { windows_sys::Win32::System::Console::GetConsoleWindow() }.is_null()
}

/// How long another program may look at a file that was just written ([`rename`]).
const LOOKED_AT: Duration = Duration::from_secs(3);

/// Puts the file `from`, just written, at `to`, in place of what is there: [`std::fs::rename`]. On
/// Windows, an antivirus, a backup or the client of an online drive may be looking at it, and nobody
/// renames a file that another program holds: tried again for [`LOOKED_AT`].
///
/// # Errors
///
/// [`std::fs::rename`]'s, at the last try.
pub(crate) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    rename_if(from, to, || true).map(|_| ())
}

/// [`rename`] when something must be true at that moment (nobody wrote at `to`, the note may still be
/// written): `allowed` is asked before each try, since the program that holds a file may be the one
/// that writes in it. Whether it was renamed.
///
/// # Errors
///
/// [`rename`]'s.
pub(crate) fn rename_if(from: &Path, to: &Path, allowed: impl Fn() -> bool) -> std::io::Result<bool> {
    rename_if_within(from, to, LOOKED_AT, allowed)
}

/// [`rename_if`], tried for `patience`: a large file is looked at for longer.
///
/// # Errors
///
/// [`rename`]'s.
pub(crate) fn rename_if_within(from: &Path, to: &Path, patience: Duration, allowed: impl Fn() -> bool) -> std::io::Result<bool> {
    let start = std::time::Instant::now();
    let mut pause = Duration::from_millis(10);
    while allowed() {
        match std::fs::rename(from, to) {
            Err(e) if may_be_held(&e) && start.elapsed() < patience => std::thread::sleep(pause),
            done => return done.map(|()| true),
        }
        pause = (pause * 2).min(Duration::from_millis(200));
    }
    Ok(false)
}

/// The first thing that stays where all was to go, and why.
#[derive(Debug)]
pub(crate) struct Stays {
    pub path: PathBuf,
    pub why: std::io::Error,
}

impl Stays {
    /// What the user reads of it: `what`, with the path in the place of its `{}`.
    pub(crate) fn context(self, what: &str) -> anyhow::Error {
        anyhow::Error::new(self.why).context(what.replace("{}", &self.path.display().to_string()))
    }
}

/// Removes the folder `dir` and all that it holds. [`std::fs::remove_dir_all`] stops at the first thing that resists and leaves
/// what comes after it: here the rest goes all the same. On Windows, nobody removes a file that another program holds, nor the
/// folder that it works in, and an agent just stopped may still be ending, or writing: tried again for [`LOOKED_AT`]. Fine when
/// there is no such folder.
///
/// # Errors
///
/// What stays, at the last try.
pub(crate) fn remove_folder(dir: &Path) -> Result<(), Stays> {
    while_held(|| remove_what_goes(dir))
}

/// Removes the file `path`, tried again as a folder is ([`remove_folder`]). Fine when there is no such file.
///
/// # Errors
///
/// The file, when it stays.
pub(crate) fn remove_file(path: &Path) -> Result<(), Stays> {
    while_held(|| gone(path, std::fs::remove_file(path)))
}

/// Calls `remove`, which goes on from where it was, until nothing of it is held by another program, for [`LOOKED_AT`] at most.
///
/// # Errors
///
/// What stays, at the last try.
pub(crate) fn while_held(remove: impl Fn() -> Result<(), Stays>) -> Result<(), Stays> {
    let start = std::time::Instant::now();
    let mut pause = Duration::from_millis(10);
    loop {
        match remove() {
            Err(Stays { why, .. })
                if (may_be_held(&why) || why.kind() == std::io::ErrorKind::DirectoryNotEmpty) && start.elapsed() < LOOKED_AT =>
            {
                std::thread::sleep(pause);
            }
            done => return done,
        }
        pause = (pause * 2).min(Duration::from_millis(200));
    }
}

/// What came of removing `path`. What is no longer there is removed too: another program may have taken it away meanwhile.
///
/// # Errors
///
/// `path`, when it stays.
pub(crate) fn gone(path: &Path, removed: std::io::Result<()>) -> Result<(), Stays> {
    match removed {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(Stays { path: path.to_path_buf(), why }),
        _ => Ok(()),
    }
}

/// [`remove_folder`], tried once.
fn remove_what_goes(dir: &Path) -> Result<(), Stays> {
    let Err(refused) = gone(dir, std::fs::remove_dir_all(dir)) else { return Ok(()) };
    // A link is never followed: what it leads to is not ours.
    if !std::fs::symlink_metadata(dir).is_ok_and(|found| found.is_dir()) {
        return Err(refused);
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return Err(refused) };
    let mut told = Ok(());
    for entry in entries.flatten() {
        let path = entry.path();
        told = told.and(if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            remove_what_goes(&path)
        } else {
            // Windows removes a link to a folder as it removes a folder.
            gone(&path, std::fs::remove_file(&path)).or_else(|stays| std::fs::remove_dir(&path).or(Err(stays)))
        });
    }
    // Nothing stays of a folder that goes.
    gone(dir, std::fs::remove_dir(dir)).or_else(|stays| told.and(Err(stays)))
}

/// Whether Windows may have refused because of another program that holds the file
/// (`ERROR_SHARING_VIOLATION`), or the one it takes the place of (`ERROR_ACCESS_DENIED`, which also
/// says that the user may not write there).
pub(crate) fn may_be_held(e: &std::io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32))
}

/// Whether another program does hold the file. [`may_be_held`] is for what is tried again: it also takes the answer that Windows
/// gives to someone who has no right to the file, and whom waiting does not help.
pub(crate) fn is_held(e: &std::io::Error) -> bool {
    cfg!(windows) && e.raw_os_error() == Some(32)
}

/// Holds the file `path` for `time`, as an antivirus, a backup or the client of an online drive may do
/// on Windows: the others may read and write it, and neither rename nor remove it.
#[cfg(test)]
#[cfg(windows)]
pub(crate) fn hold(path: &Path, time: Duration) -> std::thread::JoinHandle<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const TO_READ_AND_WRITE: u32 = 1 | 2;
    let held = std::fs::OpenOptions::new().read(true).share_mode(TO_READ_AND_WRITE).open(path).unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(time);
        drop(held);
    })
}

/// Nobody removes the file `path` until this is dropped: another program holds it on Windows, and its folder is closed to writing
/// elsewhere.
#[cfg(test)]
pub(crate) struct Kept {
    #[cfg(windows)]
    _held: std::fs::File,
    #[cfg(unix)]
    folder: PathBuf,
}

#[cfg(test)]
impl Kept {
    pub(crate) fn new(path: &Path) -> Kept {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            Kept { _held: std::fs::OpenOptions::new().read(true).share_mode(1 | 2).open(path).unwrap() }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let folder = path.parent().unwrap().to_path_buf();
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).unwrap();
            Kept { folder }
        }
    }
}

#[cfg(all(test, unix))]
impl Drop for Kept {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.folder, std::fs::Permissions::from_mode(0o700));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder holding these files.
    fn holding(files: &[String]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("runs");
        for file in files {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), "said in the meeting").unwrap();
        }
        (dir, root)
    }

    #[test]
    fn what_resists_does_not_keep_the_rest_of_a_folder() {
        // As many on each side of the one that resists: the order in which a folder gives what it holds is the system's.
        let others: Vec<_> = (0..20).flat_map(|n| [format!("{n:02}/said"), format!("held/{n:02}")]).collect();
        let (_dir, root) = holding(&[others.as_slice(), &["held/by/another".into()]].concat());
        let kept = Kept::new(&root.join("held/by/another"));
        assert_eq!(remove_folder(&root).unwrap_err().path, root.join("held/by/another"));
        assert_eq!(others.iter().filter(|other| root.join(other).exists()).collect::<Vec<_>>(), Vec::<&String>::new());
        assert!(root.join("held/by/another").exists());
        drop(kept);
        remove_folder(&root).unwrap();
        assert!(!root.exists());
        remove_folder(&root).unwrap();
    }

    #[test]
    fn what_another_program_took_away_meanwhile_is_removed() {
        let (_dir, root) = holding(&["said".into()]);
        remove_file(&root.join("said")).unwrap();
        assert!(!root.join("said").exists());
        remove_file(&root.join("said")).unwrap();
    }

    /// A link to a folder, that anyone may make: a junction on Windows.
    fn link(at: &Path, to: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd.exe").args(["/c", "mklink", "/J"]).args([at, to]).output().unwrap().status.success());
    }

    #[test]
    fn a_link_goes_and_what_it_leads_to_stays() {
        let (_photos, photos) = holding(&["one".into()]);
        let (_dir, root) = holding(&["held/by/another".into()]);
        link(&root.join("photos"), &photos);
        let kept = Kept::new(&root.join("held/by/another"));
        remove_folder(&root).unwrap_err();
        assert!(std::fs::symlink_metadata(root.join("photos")).is_err());
        assert!(photos.join("one").exists());
        drop(kept);
    }

    /// The folder itself is a link, that nobody may remove.
    #[cfg(unix)]
    #[test]
    fn what_a_link_that_resists_leads_to_stays() {
        let (_photos, photos) = holding(&["one".into()]);
        let (_dir, root) = holding(&["said".into()]);
        link(&root.join("photos"), &photos);
        let _kept = Kept::new(&root.join("photos"));
        assert_eq!(remove_folder(&root.join("photos")).unwrap_err().path, root.join("photos"));
        assert!(photos.join("one").exists());
    }

    /// An agent just stopped is ending: until then, Windows keeps the folder it works in.
    #[cfg(windows)]
    #[test]
    fn the_folder_of_a_program_that_ends_goes_with_the_others() {
        use std::io::Read;
        let (_dir, root) = holding(&["a/one".into(), "b/two".into()]);
        // It takes the folder by itself, a moment after `spawn`, and says so; it ends once its input is closed.
        let mut working = std::process::Command::new("cmd.exe")
            .args(["/c", "echo here& set /p wait="])
            .current_dir(root.join("a"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        working.stdout.as_mut().unwrap().read_exact(&mut [0; 4]).unwrap();
        std::fs::remove_dir_all(&root).unwrap_err();
        assert!(root.join("a").exists() && root.join("b/two").exists(), "the standard library stops there");
        drop(working.stdin.take());
        remove_folder(&root).unwrap();
        assert!(!root.exists());
        working.wait().unwrap();
    }

    #[test]
    fn a_file_takes_the_place_of_another_and_one_that_is_not_there_is_told_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let (new, place) = (dir.path().join("new"), dir.path().join("place"));
        std::fs::write(&new, "new").unwrap();
        std::fs::write(&place, "old").unwrap();
        rename(&new, &place).unwrap();
        assert_eq!(std::fs::read_to_string(&place).unwrap(), "new");
        let start = std::time::Instant::now();
        assert_eq!(rename(&new, &place).unwrap_err().kind(), std::io::ErrorKind::NotFound);
        assert!(start.elapsed() < LOOKED_AT / 2);
    }

    #[test]
    fn a_file_is_not_renamed_when_it_is_not_allowed() {
        let dir = tempfile::tempdir().unwrap();
        let (new, place) = (dir.path().join("new"), dir.path().join("place"));
        std::fs::write(&new, "new").unwrap();
        assert!(!rename_if(&new, &place, || false).unwrap());
        assert!(new.exists() && !place.exists());
        assert!(rename_if(&new, &place, || !place.exists()).unwrap());
        assert!(!new.exists() && place.exists());
    }

    /// Asked once, before the first try, it would be written over.
    #[cfg(windows)]
    #[test]
    fn what_came_there_while_a_file_was_held_is_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let (new, place) = (dir.path().join("new"), dir.path().join("place"));
        std::fs::write(&new, "new").unwrap();
        let holder = hold(&new, Duration::from_millis(400));
        let theirs = std::thread::spawn({
            let place = place.clone();
            move || {
                std::thread::sleep(Duration::from_millis(100));
                std::fs::write(place, "theirs").unwrap();
            }
        });
        assert!(!rename_if(&new, &place, || !place.exists()).unwrap());
        theirs.join().unwrap();
        holder.join().unwrap();
        assert_eq!(std::fs::read_to_string(&place).unwrap(), "theirs");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_another_program_holds_is_renamed_once_it_lets_go() {
        let dir = tempfile::tempdir().unwrap();
        let (new, place) = (dir.path().join("new"), dir.path().join("place"));
        // The one just written, then the one it takes the place of.
        for held in [&new, &place] {
            std::fs::write(&new, "new").unwrap();
            std::fs::write(&place, "old").unwrap();
            let holder = hold(held, Duration::from_millis(400));
            rename(&new, &place).unwrap();
            holder.join().unwrap();
            assert_eq!(std::fs::read_to_string(&place).unwrap(), "new");
            assert!(!new.exists());
        }
        // One that is not let go of: the refusal, after the patience asked for.
        std::fs::write(&new, "newer").unwrap();
        let holder = hold(&new, Duration::from_secs(2));
        assert_eq!(rename_if_within(&new, &place, Duration::from_millis(100), || true).unwrap_err().raw_os_error(), Some(32));
        holder.join().unwrap();
        assert_eq!(std::fs::read_to_string(&place).unwrap(), "new");
    }

    #[test]
    fn the_folder_the_app_gave_comes_before_the_one_of_the_environment() {
        let (env, app) = (PathBuf::from("/tmp/env"), PathBuf::from("/data/app"));
        assert_eq!(given_folder(Some(&app), Some(env.clone())), Some(app));
        assert_eq!(given_folder(None, Some(env.clone())), Some(env));
        assert_eq!(given_folder(None, None), None);
    }

    #[test]
    fn a_real_path_of_windows_is_written_as_people_write_it() {
        let written = |real| without_prefix(real).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(written(r"\\?\C:\Code\nova").as_deref(), Some(r"C:\Code\nova"));
        assert_eq!(written(r"\\?\C:\").as_deref(), Some(r"C:\"));
        assert_eq!(written(r"\\?\UNC\serveur\code").as_deref(), Some(r"\\serveur\code"));
        for other in [r"C:\Code", r"\\serveur\code", r"\\?\Volume{0f7d}\Code", r"\\?\", "/home/demo/code"] {
            assert_eq!(written(other), None, "{other}");
        }
    }

    #[test]
    fn a_real_path_leads_to_the_same_folder() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("Équipe produit");
        std::fs::create_dir(&folder).unwrap();
        let real = real_path(&folder.join("..").join("Équipe produit")).unwrap();
        assert_eq!(real.canonicalize().unwrap(), folder.canonicalize().unwrap());
        assert!(!real.to_string_lossy().contains('?'), "{}", real.display());
        assert!(real_path(&d.path().join("absent")).is_err());
    }

    /// Windows drops a final dot, unless the path says to take the name as it is.
    #[cfg(windows)]
    #[test]
    fn a_name_that_windows_would_change_keeps_the_form_that_means_it() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().canonicalize().unwrap().join("nova.");
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(real_path(&folder).unwrap(), folder);
    }

    #[test]
    fn dossier_des_modeles() {
        let data = Some(PathBuf::from("/home/u/.local/share"));
        assert_eq!(models_dir_from(Some("/m"), Some("/h"), data.clone()), PathBuf::from("/m"));
        assert_eq!(models_dir_from(Some(""), Some("/h"), data.clone()), PathBuf::from("/h/models"));
        assert_eq!(models_dir_from(None, None, data), PathBuf::from("/home/u/.local/share/Khairan/models"));
    }

    #[test]
    fn reprise_de_la_base_de_l_ancien_nom() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("scribe.db"), b"db").unwrap();
        std::fs::write(d.path().join("scribe.db-wal"), b"wal").unwrap();
        migrate_db_file(d.path()).unwrap();
        assert_eq!(std::fs::read(d.path().join("khairan.db")).unwrap(), b"db");
        assert_eq!(std::fs::read(d.path().join("khairan.db-wal")).unwrap(), b"wal");
        assert!(!d.path().join("scribe.db").exists());
        // Déjà migrée : rien ne bouge.
        std::fs::write(d.path().join("scribe.db"), b"ancienne").unwrap();
        migrate_db_file(d.path()).unwrap();
        assert_eq!(std::fs::read(d.path().join("khairan.db")).unwrap(), b"db");
    }

    /// Sténo 1.x's `steno.db` becomes `khairan.db`, with its WAL files; until then it is the
    /// database.
    #[test]
    fn steno_database_is_renamed_with_its_wal() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(db_path_in(d.path()), d.path().join("khairan.db"), "a new install");
        for (suffix, data) in [("", "db"), ("-wal", "wal"), ("-shm", "shm")] {
            std::fs::write(d.path().join(format!("steno.db{suffix}")), data).unwrap();
        }
        assert_eq!(db_path_in(d.path()), d.path().join("steno.db"), "not renamed yet");
        migrate_db_file(d.path()).unwrap();
        for (suffix, data) in [("", "db"), ("-wal", "wal"), ("-shm", "shm")] {
            assert_eq!(std::fs::read_to_string(d.path().join(format!("khairan.db{suffix}"))).unwrap(), data);
            assert!(!d.path().join(format!("steno.db{suffix}")).exists());
        }
        assert_eq!(db_path_in(d.path()), d.path().join("khairan.db"));
    }

    /// A rename that fails half way puts back what it moved: the database keeps its former name
    /// and its WAL, and is still the one opened.
    #[test]
    fn a_failed_database_rename_puts_its_wal_back() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("steno.db"), "db").unwrap();
        std::fs::write(d.path().join("steno.db-wal"), "wal").unwrap();
        std::fs::write(d.path().join("steno.db-shm"), "shm").unwrap();
        // A non-empty folder in the way: renaming the `-shm` file onto it fails.
        std::fs::create_dir_all(d.path().join("khairan.db-shm").join("in-the-way")).unwrap();
        assert!(migrate_db_file(d.path()).is_err());
        assert_eq!(std::fs::read_to_string(d.path().join("steno.db-wal")).unwrap(), "wal");
        assert!(!d.path().join("khairan.db-wal").exists() && !d.path().join("khairan.db").exists());
        assert_eq!(db_path_in(d.path()), d.path().join("steno.db"));
    }

    #[test]
    fn a_log_over_the_limit_is_rotated_and_only_two_files_are_kept() {
        let d = tempfile::tempdir().unwrap();
        let log = d.path().join("khairan.log");
        let old = d.path().join("khairan.log.1");
        std::fs::write(&old, b"oldest").unwrap();
        std::fs::write(&log, b"0123456789").unwrap();
        assert!(rotate_log(&log, 9).unwrap());
        assert!(!log.exists());
        assert_eq!(std::fs::read(&old).unwrap(), b"0123456789");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_log_within_the_limit_or_missing_is_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let log = d.path().join("update.log");
        assert!(!rotate_log(&log, 10).unwrap());
        assert!(!log.exists());
        std::fs::write(&log, b"0123456789").unwrap();
        assert!(!rotate_log(&log, 10).unwrap());
        assert_eq!(std::fs::read(&log).unwrap(), b"0123456789");
        assert!(!d.path().join("update.log.1").exists());
    }

    #[test]
    fn meeting_ids_without_traversal() {
        let base = Path::new("/donnees/runs");
        for id in ["2026-11-27-1030-daily-cygne", "_global", "_test", "m1", "a_b-C9"] {
            assert_eq!(meeting_subdir(base, id), Some(base.join(id)), "{id}");
        }
        for id in ["", ".", "..", "../..", "../steno.db", "a/b", "/etc", "a\\b", "réunion", "a b", "x\0y", "x".repeat(129).as_str()] {
            assert!(meeting_subdir(base, id).is_none(), "{id:?}");
        }
    }

    /// A unit test's data and cache folders go when its thread ends, even when it fails: nothing
    /// piles up in the temporary folder and no later test sees what an earlier one left.
    #[test]
    fn a_test_s_own_folders_go_when_it_ends_even_on_failure() {
        let write_in_own_folders = || {
            let (data, cache) = (home(), cache_dir());
            for dir in [&data, &cache] {
                std::fs::create_dir_all(dir.join("m1")).unwrap();
                std::fs::write(dir.join("m1/me.wav"), b"RIFF").unwrap();
            }
            (data, cache)
        };
        let (data, cache) = std::thread::spawn(write_in_own_folders).join().unwrap();
        assert_ne!(data, home(), "each thread has its own folders");
        for dir in [&data, &cache] {
            assert!(!dir.exists(), "{} left behind", dir.display());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let failed = std::thread::spawn(move || {
            tx.send(write_in_own_folders()).unwrap();
            panic!("made-up test failure");
        })
        .join();
        assert!(failed.is_err());
        let (data, cache) = rx.recv().unwrap();
        for dir in [&data, &cache] {
            assert!(!dir.exists(), "{} left behind by a failed test", dir.display());
        }
    }

    /// The folder that holds them is new and private to this test run: never one an earlier run
    /// with the same process id left behind.
    #[cfg(unix)]
    #[test]
    fn the_test_run_folder_is_new_and_private() {
        use std::os::unix::fs::PermissionsExt;
        let own = home();
        let run = own.parent().and_then(Path::parent).unwrap();
        assert!(run.starts_with(std::env::temp_dir()), "{}", run.display());
        assert_ne!(run, std::env::temp_dir().join(format!("steno-unit-tests-{}", std::process::id())));
        assert_eq!(std::fs::metadata(run).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn private_folders_and_files() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("runs/reunion");
        create_private_dir(&dir).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        create_private_dir(&dir).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700, "existing folder tightened");
        let f = dir.join("prompt.md");
        std::fs::write(&f, "ancien").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&f, b"transcription").unwrap();
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(&f).unwrap(), b"transcription");
    }

    #[cfg(unix)]
    #[test]
    fn process_path_comes_first_then_login_shell_then_standard_dirs() {
        let merged = merge_paths(
            &[OsStr::new("/fake/bin::/usr/bin:"), OsStr::new("/login/bin:/fake/bin:/a\0b")],
            &[PathBuf::from("/usr/bin"), PathBuf::from("/opt/tools/bin"), PathBuf::from(""), PathBuf::from("/home/we:ird/.local/bin")],
        );
        assert_eq!(merged, "/fake/bin:/usr/bin:/login/bin:/opt/tools/bin");
        assert_eq!(merge_paths(&[OsStr::new("")], &[]), "");
    }

    /// Windows: entries are separated by `;` and every one holds a `:` after its drive letter.
    #[cfg(windows)]
    #[test]
    fn windows_entries_with_a_drive_letter_are_kept() {
        let merged = merge_paths(
            &[OsStr::new(r"C:\Fake\bin;;C:\Windows\System32;"), OsStr::new("C:\\Login\\bin;C:\\Fake\\bin;C:\\a\0b")],
            &[PathBuf::from(r"C:\Program Files\nodejs"), PathBuf::from(""), PathBuf::from(r#"C:\we"ird"#)],
        );
        assert_eq!(merged, r"C:\Fake\bin;C:\Windows\System32;C:\Login\bin;C:\Program Files\nodejs");
    }

    /// Whatever the system: a list built with its own separator comes back whole, in order and
    /// without duplicates, and an entry that cannot be written in a `PATH` is dropped.
    #[test]
    fn merged_path_uses_this_system_s_separator() {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        let dir = |name: &str| Path::new(root).join("made-up").join(name);
        let process = std::env::join_paths([dir("one"), dir("two")]).unwrap();
        let login = std::env::join_paths([dir("two"), dir("three")]).unwrap();
        let separator = if cfg!(windows) { "a;b" } else { "a:b" };
        let merged = merge_paths(&[&process, &login], &[dir("four"), dir("one"), PathBuf::from(format!("{root}{separator}"))]);
        let back: Vec<PathBuf> = std::env::split_paths(&merged).collect();
        if cfg!(windows) {
            // Windows quotes an entry that holds its separator, and keeps it.
            assert_eq!(back[..4], [dir("one"), dir("two"), dir("three"), dir("four")]);
        } else {
            assert_eq!(back, [dir("one"), dir("two"), dir("three"), dir("four")]);
        }
    }

    #[test]
    fn standard_dirs_depend_on_an_absolute_home() {
        // An absolute home on this system (`/home/…` is not one on Windows).
        let home = Path::new(if cfg!(windows) { r"C:\Users\ines" } else { "/home/ines" });
        let dirs = unix_standard_dirs(Some(home.as_os_str()));
        assert_eq!(dirs[..2], [home.join(".local/bin"), home.join(".cargo/bin")]);
        assert!(dirs.contains(&home.join(".volta/bin")));
        assert_eq!(dirs[dirs.len() - 2..], [PathBuf::from("/usr/bin"), PathBuf::from("/bin")]);
        let system_only = unix_standard_dirs(None);
        assert_eq!(system_only.len(), dirs.len() - 5);
        assert!(system_only.iter().all(|d| !d.starts_with(home)));
        // An absolute path on this system (`/…` is not one on Windows).
        if cfg!(unix) {
            assert_eq!(unix_standard_dirs(Some(OsStr::new(""))), system_only);
            assert_eq!(unix_standard_dirs(Some(OsStr::new("relative/home"))), system_only);
        }
    }

    #[test]
    fn windows_standard_dirs_come_from_the_user_s_folders() {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        let profile = Path::new(root).join("Users").join("ines");
        let env = |profile: &Path| {
            let profile = profile.to_path_buf();
            move |name: &str| -> Option<OsString> {
                Some(match name {
                    "USERPROFILE" => profile.clone().into(),
                    "APPDATA" => profile.join("AppData").join("Roaming").into(),
                    "LOCALAPPDATA" => profile.join("AppData").join("Local").into(),
                    "SystemRoot" => Path::new(root).join("Windows").into(),
                    _ => return None,
                })
            }
        };
        let dirs = windows_standard_dirs(env(&profile));
        assert_eq!(dirs[..2], [profile.join(".local").join("bin"), profile.join(".cargo").join("bin")]);
        assert!(dirs.contains(&profile.join("AppData").join("Roaming").join("npm")));
        assert!(dirs.contains(&profile.join("AppData").join("Local").join("Microsoft").join("WinGet").join("Links")));
        // `ProgramFiles` is missing: no Node.js folder.
        assert!(!dirs.iter().any(|d| d.ends_with("nodejs")));
        assert_eq!(dirs[dirs.len() - 2..], [Path::new(root).join("Windows").join("System32"), Path::new(root).join("Windows")]);
        // A relative variable is no folder.
        let relative = windows_standard_dirs(env(Path::new("relative")));
        assert!(relative.iter().all(|d| d.is_absolute()));
        assert_eq!(relative.len(), 2);
        assert!(windows_standard_dirs(|_| None).is_empty());
    }

    #[test]
    fn registry_values_expand_their_variables() {
        let var = |name: &str| match name {
            "SystemRoot" => Some(OsString::from(r"C:\Windows")),
            "USERPROFILE" => Some(OsString::from(r"C:\Users\ines")),
            _ => None,
        };
        assert_eq!(
            expand_env_refs(r"%SystemRoot%\system32;%USERPROFILE%\.local\bin", var),
            r"C:\Windows\system32;C:\Users\ines\.local\bin"
        );
        assert_eq!(expand_env_refs(r"%Unknown%\bin;50%;%%", var), r"%Unknown%\bin;50%;%%");
        assert_eq!(expand_env_refs(r"C:\Tools", var), r"C:\Tools");
        assert_eq!(expand_env_refs("", var), "");
    }

    #[test]
    fn program_file_names_have_this_system_s_suffix() {
        assert_eq!(exe_name("khairan-audio"), if cfg!(windows) { "khairan-audio.exe" } else { "khairan-audio" });
    }

    #[tokio::test(flavor = "current_thread")]
    async fn program_lookup_waits_off_the_async_runtime() {
        // A slow login shell (up to 10 s) must not stall the runtime the live session and agent
        // output share: on a single-threaded one, another task keeps running meanwhile (#375).
        static SLOW: OnceLock<OsString> = OnceLock::new();
        let ticks = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counter = ticks.clone();
        let ticker = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(10)).await;
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        init_off_runtime(&SLOW, || {
            std::thread::sleep(Duration::from_millis(300));
            "/opt/made-up/bin".into()
        })
        .await;
        assert_eq!(SLOW.get().map(OsString::as_os_str), Some(OsStr::new("/opt/made-up/bin")));
        assert!(ticks.load(std::sync::atomic::Ordering::SeqCst) >= 5, "the runtime stalled during the probe");
        // Known: no second probe.
        init_off_runtime(&SLOW, || unreachable!("asked twice")).await;
        ticker.abort();
        // The real one: known once it returns.
        program_lookup_ready().await;
        assert!(LOGIN_PATH.get().is_some());
    }

    #[test]
    fn effective_path_starts_with_the_process_path() {
        let current = std::env::var_os("PATH").unwrap_or_default();
        let mut expected: Vec<PathBuf> = vec![];
        for d in std::env::split_paths(&current) {
            if !d.as_os_str().is_empty() && !expected.contains(&d) {
                expected.push(d);
            }
        }
        let effective: Vec<PathBuf> = std::env::split_paths(&effective_path()).collect();
        assert_eq!(effective[..expected.len()], expected[..]);
        let system_dir = standard_dirs().pop().unwrap();
        assert!(effective.contains(&system_dir), "{}", system_dir.display());
        assert_eq!(command("true").get_envs().find(|(k, _)| *k == "PATH").and_then(|(_, v)| v), Some(effective_path().as_os_str()));
        let tokio_cmd = async_command("true");
        assert_eq!(tokio_cmd.as_std().get_envs().find(|(k, _)| *k == "PATH").and_then(|(_, v)| v), Some(effective_path().as_os_str()));
    }

    #[cfg(windows)]
    #[test]
    fn a_program_the_app_starts_opens_no_terminal() {
        assert!(!opens_a_terminal("paths::tests::a_program_the_app_starts_opens_no_terminal", |program| command(program)));
    }

    #[cfg(windows)]
    #[test]
    fn an_agent_or_the_audio_sidecar_opens_no_terminal() {
        assert!(!opens_a_terminal("paths::tests::an_agent_or_the_audio_sidecar_opens_no_terminal", |program| {
            async_command(program).into_std()
        }));
    }

    /// What the tests above look for is seen when it is there.
    #[cfg(windows)]
    #[test]
    fn a_program_started_without_care_opens_a_terminal() {
        assert!(opens_a_terminal("paths::tests::a_program_started_without_care_opens_a_terminal", |program| {
            std::process::Command::new(program)
        }));
    }

    #[test]
    fn login_shell_output_is_read_between_markers() {
        assert_eq!(marked_path(b"motd\n__KHAIRAN_PATH__/a:/b__KHAIRAN_PATH__trailer"), Some("/a:/b".into()));
        assert_eq!(marked_path(b"__KHAIRAN_PATH____KHAIRAN_PATH__"), Some("".into()));
        assert_eq!(marked_path(b"__KHAIRAN_PATH__/a:/b"), None);
        assert_eq!(marked_path(b""), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_script_found_in_an_extra_dir_finds_its_interpreter_there() {
        let dir = tempfile::tempdir().unwrap();
        let script = |name: &str, body: &str| {
            let p = dir.path().join(name);
            crate::test_programs::write(&p, body);
            p
        };
        script("steno-test-interpreter", "#!/bin/sh\necho \"interpreted $(basename \"$1\")\"\n");
        let tool = script("steno-test-tool", "#!/usr/bin/env steno-test-interpreter\n");
        let before = std::env::var_os("PATH");
        let current = before.clone().unwrap_or_default();
        let path = merge_paths(&[dir.path().as_os_str(), &current], &unix_standard_dirs(None));
        assert!(resolve_in("steno-test-tool", &current).is_err());
        let found = resolve_in("steno-test-tool", &path).unwrap();
        assert_eq!(found, tool);
        let out = std::process::Command::new(&found).env("PATH", &path).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout), "interpreted steno-test-tool\n");
        assert_eq!(std::env::var_os("PATH"), before, "the process environment is never written");
    }

    /// Windows' `.exe` over an npm `.cmd` shim, played on Unix with a made-up suffix: the native
    /// program wins even in a later directory, the shim is the fallback, and a path is taken as
    /// it is.
    #[cfg(unix)]
    #[test]
    fn a_native_program_wins_over_a_shim_earlier_in_the_path() {
        use std::os::unix::fs::PermissionsExt;
        let (shims, native) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let program = |dir: &Path, name: &str| {
            let p = dir.join(name);
            std::fs::write(&p, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let shim = program(shims.path(), "made-up-agent");
        let exe = program(native.path(), "made-up-agent.native");
        let path = std::env::join_paths([shims.path(), native.path()]).unwrap();
        let find = |bin: &str, suffix: &str| resolve_preferring(OsStr::new(bin), &path, suffix).unwrap();
        assert_eq!(find("made-up-agent", ".native"), exe);
        assert_eq!(find("made-up-agent", ""), shim);
        std::fs::remove_file(&exe).unwrap();
        assert_eq!(find("made-up-agent", ".native"), shim);
        assert_eq!(find(shim.to_str().unwrap(), ".native"), shim);
    }

    #[test]
    fn app_dir_prefers_khairan_and_falls_back_to_existing_steno() {
        let parent = tempfile::tempdir().unwrap();
        // Fresh install: uses Khairan.
        assert_eq!(resolve_app_dir(Some(parent.path().to_path_buf())), parent.path().join("Khairan"));
        // Existing Steno install: keeps reading Steno automatically.
        std::fs::create_dir(parent.path().join("Steno")).unwrap();
        assert_eq!(resolve_app_dir(Some(parent.path().to_path_buf())), parent.path().join("Steno"));
        // Once Khairan exists, Khairan wins even if Steno is still present.
        std::fs::create_dir(parent.path().join("Khairan")).unwrap();
        assert_eq!(resolve_app_dir(Some(parent.path().to_path_buf())), parent.path().join("Khairan"));
    }

    #[test]
    fn khairan_home_takes_precedence_over_steno_home() {
        assert_eq!(env_home_from(Some("/a"), Some("/b")), Some(PathBuf::from("/a")));
        assert_eq!(env_home_from(Some(""), Some("/b")), Some(PathBuf::from("/b")));
        assert_eq!(env_home_from(None, Some("/b")), Some(PathBuf::from("/b")));
        assert_eq!(env_home_from(None, None), None);
    }
}
