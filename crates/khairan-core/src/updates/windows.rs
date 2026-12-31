//! In-app update on Windows (issue #971): the NSIS installer of the release, verified, then run
//! silently once the app has quit.
//!
//! `scripts/install.sh` does not run on Windows (no `/bin/sh`, and `ssh-keygen` is an optional
//! feature there), so the core does the same checks itself, in this order, and stops at the first
//! failure:
//! 1. `SHA256SUMS` is signed by a release key (`SHA256SUMS.sig`, namespace `steno-release`,
//!    checked by the Rust verifier [`super::sshsig`] against the keys compiled into this binary);
//! 2. it lists the installer's file name on exactly one line;
//! 3. the downloaded installer has that SHA-256.
//!
//! Only then is the installer kept, in Khairan's own data folder, as the *staged* update. It runs
//! (`/S`, silent; `/R` also starts the new version) when the user quits or restarts Khairan: the
//! NSIS installer cannot replace the files of a running app. Its hash is checked again just
//! before it starts. The version that it installed removes it; the old one, still there, says that the update did not go through
//! ([`not_installed`]). The installer carries no Authenticode signature (`docs/decisions.md`, D-005): nothing here checks one, and
//! nothing skips the checks above.

use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::sync::Mutex;

/// Namespace of the release checksums signature (`scripts/sign-release.sh`).
const NAMESPACE: &str = "steno-release";
/// Largest `SHA256SUMS` or `SHA256SUMS.sig` accepted: a few lines.
const MAX_SMALL_FILE: u64 = 64 * 1024;
/// Largest installer accepted (the NSIS bundle is about 100 MB with the speech runtime).
const MAX_INSTALLER: u64 = 1024 * 1024 * 1024;
/// Room on the disk for an update: the installer (25 MB) and what it asks for (about 230 MB, `installer-hooks.nsh`), with some
/// to spare. The installer refuses too, but in silence, once the app has closed.
const ROOM: u64 = 500_000_000;

/// Release asset name of the Windows installer of `version` (`.github/workflows/release.yml`).
pub(crate) fn installer_name(version: &str) -> String {
    format!("Khairan-{version}-windows-x64-setup.exe")
}

/// The SHA-256 that the signed `sums` give for `file`: exactly one line `<64 hex>  <file>`, as
/// `sha256sum` writes it. Any other line is ignored; a second line for `file` is refused.
pub(super) fn listed_hash(sums: &str, file: &str) -> Result<[u8; 32]> {
    let mut found = None;
    for line in sums.lines() {
        let Some((hash, name)) = line.split_once("  ") else { continue };
        if name != file {
            continue;
        }
        if found.is_some() {
            bail!("{file} figure plusieurs fois dans SHA256SUMS");
        }
        found = Some(parse_hex(hash).with_context(|| format!("empreinte de {file} illisible dans SHA256SUMS"))?);
    }
    found.with_context(|| format!("{file} ne figure pas dans le SHA256SUMS signé"))
}

/// 64 lowercase hexadecimal digits, as `sha256sum` writes them.
fn parse_hex(hex: &str) -> Option<[u8; 32]> {
    let digits = hex.as_bytes();
    if digits.len() != 64 || !digits.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, pair) in digits.chunks(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

/// SHA-256 of the file at `path`, read in chunks.
pub(super) fn file_sha256(path: &Path) -> Result<[u8; 32]> {
    let mut f = std::fs::File::open(path).with_context(|| format!("lecture de {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().into())
}

/// Checks a downloaded release, in the order of the module documentation: the signature of
/// `sums` (by a key of `signers`), then the line for `file`, then the hash of `installer`. The
/// installer is not even read when the signature or the line is wrong. Returns its SHA-256.
pub(super) fn verify_download(signers: &str, sums: &[u8], sig: &[u8], file: &str, installer: &Path) -> Result<[u8; 32]> {
    sshsig::verify(signers, NAMESPACE, sums, sig).context("SHA256SUMS n'est pas signé par une clé de publication de Khairan")?;
    let sums = std::str::from_utf8(sums).context("SHA256SUMS illisible")?;
    let expected = listed_hash(sums, file)?;
    let got = file_sha256(installer)?;
    if got != expected {
        bail!("{file} ne correspond pas au SHA256SUMS signé");
    }
    Ok(got)
}

/// An installer that passed [`verify_download`], waiting for the app to quit.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Staged {
    pub(super) path: PathBuf,
    pub(super) sha256: [u8; 32],
}

/// The staged update of this process, if any.
static STAGED: Mutex<Option<Staged>> = Mutex::new(None);

/// Folder where the installers are downloaded and kept, one folder per version: inside Khairan's data
/// folder, which only this user can read or write (`paths`).
fn staging_root() -> PathBuf {
    crate::paths::home().join("updates")
}

/// Folder of the installer of `version`, in [`staging_root`].
fn staging_dir(version: &str) -> PathBuf {
    staging_root().join(version)
}

/// Removes every installer kept. The caller says that none of them waits to run ([`STAGED`]).
pub(super) fn remove_installers() -> std::io::Result<()> {
    match std::fs::remove_dir_all(staging_root()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// curl arguments of [`download`].
pub(super) fn download_args(url: &str, dest: &Path, max: u64) -> Vec<std::ffi::OsString> {
    let mut args: Vec<std::ffi::OsString> =
        ["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--retry", "3", "--max-time", "1800", "--max-filesize"]
            .iter()
            .map(Into::into)
            .collect();
    args.extend([max.to_string().into(), "-H".into(), "User-Agent: khairan-updater".into(), "-o".into(), dest.into()]);
    args.extend(crate::paths::CURL_OPTIONS.iter().chain(crate::paths::CURL_GIVES_UP).map(Into::into));
    args.push(url.into());
    args
}

/// Downloads `url` to `dest` with curl, HTTPS only (redirects included), at most `max` bytes.
fn download(url: &str, dest: &Path, max: u64, log: &mut std::fs::File) -> Result<()> {
    use std::io::Write;
    writeln!(log, "downloading {url}")?;
    let curl = crate::paths::resolve_program("curl").ok().context("curl introuvable")?;
    let mut curl = crate::paths::command(curl);
    curl.args(download_args(url, dest, max)).args(crate::paths::curl_through(khairan_protocol::proxy::for_url(url)));
    let out = curl.stdin(std::process::Stdio::null()).output().context("curl introuvable")?;
    log.write_all(&out.stderr)?;
    if !out.status.success() {
        bail!("téléchargement impossible : {url}");
    }
    let size = std::fs::metadata(dest)?.len();
    if size > max {
        bail!("téléchargement impossible : {url}");
    }
    Ok(())
}

/// Reads a small downloaded file (bounded by [`MAX_SMALL_FILE`]).
fn read_small(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(MAX_SMALL_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SMALL_FILE {
        bail!("{} est trop grand", path.display());
    }
    Ok(bytes)
}

/// What is free where the installer is kept, where it unpacks and where it writes the programs: one disk on most computers.
fn room() -> Option<u64> {
    let programs = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    let places = [Some(crate::paths::home()), Some(std::env::temp_dir()), programs];
    places.iter().flatten().filter_map(|place| crate::local_model::available_bytes(place)).min()
}

/// Refuses an update when less than [`ROOM`] is `free`. Nobody knows: it goes on, and the installer asks again.
fn check_room(free: Option<u64>) -> Result<()> {
    match free {
        Some(free) if free < ROOM => {
            bail!("espace disque insuffisant pour la mise à jour ({} Mo libres, {} Mo nécessaires)", free / 1_000_000, ROOM / 1_000_000)
        }
        _ => Ok(()),
    }
}

/// Downloads the Windows installer of `version` with the release's `SHA256SUMS` and
/// `SHA256SUMS.sig`, verifies them ([`verify_download`], against [`RELEASE_SIGNERS`]) and stages
/// the installer. Nothing is staged, and the downloaded files are removed, when a check fails.
pub(super) fn stage(version: &str, log: &Path) -> Result<()> {
    stage_from(&format!("https://github.com/{REPO}/releases/download/v{version}"), version, log, room())
}

/// [`stage`], for the files of the release at the address `base`, on a disk with that many bytes `free`.
fn stage_from(base: &str, version: &str, log: &Path, free: Option<u64>) -> Result<()> {
    use std::io::Write;
    if !valid_version(version) {
        bail!("numéro de version invalide : {version}");
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(log)?;
    let head = format!("\n=== {} : Windows installer of {version} ===", crate::now_iso());
    if let Err(e) = check_room(free) {
        // A full disk may not take it either: what the user is told matters more.
        let _ = writeln!(f, "{head}\n{e:#}. Nothing was installed.");
        return Err(e);
    }
    writeln!(f, "{head}")?;
    let dir = staging_dir(version);
    // A fresh folder: never a file a previous attempt (or anyone else) left there.
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    let file = installer_name(version);
    let files = [("SHA256SUMS", MAX_SMALL_FILE), ("SHA256SUMS.sig", MAX_SMALL_FILE), (file.as_str(), MAX_INSTALLER)];
    let downloaded = files.into_iter().try_for_each(|(name, max)| download(&format!("{base}/{name}"), &dir.join(name), max, &mut f));
    let verify = || -> Result<[u8; 32]> {
        let sums = read_small(&dir.join("SHA256SUMS"))?;
        let sig = read_small(&dir.join("SHA256SUMS.sig"))?;
        verify_download(RELEASE_SIGNERS, &sums, &sig, &file, &dir.join(&file))
    };
    // The user reads what `explain` makes of these words: a download that fails says nothing against the release.
    let result = match downloaded {
        Ok(()) => verify().map_err(|e| ("verification failed", e)),
        Err(e) => Err(("failed to download", e)),
    };
    match result {
        Ok(sha256) => {
            writeln!(f, "verified: SHA256SUMS signed by a release key, {file} matches it")?;
            *STAGED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Staged { path: dir.join(&file), sha256 });
            writeln!(f, "=== staged: runs when Khairan quits or restarts ===")?;
            Ok(())
        }
        Err((what, e)) => {
            writeln!(f, "{what}: {e:#}. Nothing was installed.")?;
            let _ = std::fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

/// Arguments of the staged installer: silent, and `/R` to start the new version afterwards
/// (Tauri's NSIS template, `.onInstSuccess`).
pub(super) fn installer_args(relaunch: bool) -> Vec<&'static str> {
    if relaunch { vec!["/S", "/R"] } else { vec!["/S"] }
}

/// The staged installer, if its file still has the verified hash. Taken: it runs at most once.
pub(super) fn take_checked(staged: &Mutex<Option<Staged>>) -> Result<Option<Staged>> {
    let Some(s) = staged.lock().unwrap_or_else(|e| e.into_inner()).take() else { return Ok(None) };
    if file_sha256(&s.path)? != s.sha256 {
        bail!("l'installateur téléchargé a changé depuis sa vérification : rien n'a été installé");
    }
    Ok(Some(s))
}

/// Refuses, while the app is still there to say why, the restart that would start the staged installer on a disk that
/// filled up since the download.
pub(crate) fn room_for_staged() -> Result<()> {
    room_for(&STAGED, room())
}

/// [`room_for_staged`], on a disk with that many bytes `free`.
fn room_for(staged: &Mutex<Option<Staged>>, free: Option<u64>) -> Result<()> {
    if staged.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
        return Ok(());
    }
    check_room(free)
}

/// File left beside an installer that is about to start.
pub(super) const TRIED: &str = "tried";

/// The version that was to be installed when Khairan last closed, when it was not: this one, older, still runs.
pub(super) fn not_installed() -> Option<String> {
    let kept = std::fs::read_dir(staging_root()).ok()?.flatten();
    let tried = kept.filter(|folder| folder.path().join(TRIED).exists());
    tried.filter_map(|folder| folder.file_name().into_string().ok()).find(|version| valid_version(version) && newer(version, CURRENT))
}

/// Starts the staged installer, if any, detached from this process, which is about to exit.
/// `relaunch`: the installer starts the new version once done ("Restart"). Returns whether an
/// installer was started. Called once the core has wound down.
pub(crate) fn launch_staged(relaunch: bool) -> Result<bool> {
    launch(&STAGED, relaunch, room)
}

/// [`launch_staged`], on a disk with that many bytes `free`.
fn launch(staged: &Mutex<Option<Staged>>, relaunch: bool, free: impl FnOnce() -> Option<u64>) -> Result<bool> {
    let tried = staged.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.path.with_file_name(TRIED));
    if let Some(Err(e)) = tried.map(|file| std::fs::write(file, b"")) {
        tracing::warn!("the user will not be told if this update is not installed: {e}");
    }
    let Some(s) = take_checked(staged)? else { return Ok(false) };
    // It may have waited for days, and « Quitter » asks nothing ([`room_for_staged`] is for a restart): the old version stays, and
    // offers the update again.
    check_room(free())?;
    let mut cmd = std::process::Command::new(&s.path);
    cmd.args(installer_args(relaunch)).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::null());
    spawn_detached(cmd).with_context(|| format!("lancement de {}", s.path.display()))?;
    tracing::info!("update installer started: {}", s.path.display());
    Ok(true)
}

/// Starts `cmd` without a console and outside this process's console group: it outlives the app.
#[cfg(windows)]
fn spawn_detached(mut cmd: std::process::Command) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
    cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP).spawn()?;
    Ok(())
}

/// Only Windows stages an installer ([`stage`] runs on Windows only).
#[cfg(not(windows))]
fn spawn_detached(cmd: std::process::Command) -> Result<()> {
    bail!("{} : seul Windows installe une mise à jour ainsi", cmd.get_program().to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::super::sshsig::testing::TestKey;
    use super::*;

    const FILE: &str = "Khairan-9.9.9-windows-x64-setup.exe";

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A release key line allowing `namespaces`, for the throwaway key `key`.
    fn signers(key: &TestKey, namespaces: &str) -> String {
        format!("release@test namespaces=\"{namespaces}\" {}\n", key.public())
    }

    /// A folder with the installer `content`, and the `SHA256SUMS` that lists it.
    fn release(content: &[u8]) -> (tempfile::TempDir, PathBuf, String) {
        let d = tempfile::tempdir().unwrap();
        let installer = d.path().join(FILE);
        std::fs::write(&installer, content).unwrap();
        let sums = format!(
            "{}  Khairan-9.9.9-macos-arm64.tar.gz\n{}  {FILE}\n{}  install.sh\n",
            "0".repeat(64),
            hex(&Sha256::digest(content)),
            "1".repeat(64)
        );
        (d, installer, sums)
    }

    fn refused(r: Result<[u8; 32]>, why: &str) {
        let e = format!("{:#}", r.unwrap_err());
        assert!(e.contains(why), "expected \"{why}\", got \"{e}\"");
    }

    #[test]
    fn the_installer_signed_and_listed_is_accepted() {
        let key = TestKey::new(7);
        let (_d, installer, sums) = release(b"installer");
        let sig = key.sign(NAMESPACE, sums.as_bytes());
        let got = verify_download(&signers(&key, "git,steno-release"), sums.as_bytes(), sig.as_bytes(), FILE, &installer).unwrap();
        assert_eq!(got, <[u8; 32]>::from(Sha256::digest(b"installer")));
    }

    #[test]
    fn the_signature_is_checked_before_the_installer_is_read() {
        // A bad signature is refused for what it is, whether the installer matches the checksums
        // or is missing (it is never opened).
        let (key, stranger) = (TestKey::new(7), TestKey::new(8));
        let (d, installer, sums) = release(b"installer");
        let missing = d.path().join("nothing-here.exe");
        let not_signed = "n'est pas signé par une clé de publication";
        for target in [&installer, &missing] {
            let by_stranger = stranger.sign(NAMESPACE, sums.as_bytes());
            refused(verify_download(&signers(&key, "steno-release"), sums.as_bytes(), by_stranger.as_bytes(), FILE, target), not_signed);
            // Signed for tags, not for checksums.
            let for_tags = key.sign("git", sums.as_bytes());
            refused(verify_download(&signers(&key, "git,steno-release"), sums.as_bytes(), for_tags.as_bytes(), FILE, target), not_signed);
            // A key allowed for tags only.
            let sig = key.sign(NAMESPACE, sums.as_bytes());
            refused(verify_download(&signers(&key, "git"), sums.as_bytes(), sig.as_bytes(), FILE, target), not_signed);
            // Checksums changed after signing.
            let tampered = sums.replace(&"0".repeat(64), &"2".repeat(64));
            refused(verify_download(&signers(&key, "steno-release"), tampered.as_bytes(), sig.as_bytes(), FILE, target), not_signed);
            // No signature at all.
            refused(verify_download(&signers(&key, "steno-release"), sums.as_bytes(), b"", FILE, target), not_signed);
        }
        // Then the line, still before the installer is read.
        let sig = key.sign(NAMESPACE, sums.as_bytes());
        refused(
            verify_download(
                &signers(&key, "steno-release"),
                sums.as_bytes(),
                sig.as_bytes(),
                "Khairan-9.9.8-windows-x64-setup.exe",
                &missing,
            ),
            "ne figure pas dans le SHA256SUMS signé",
        );
    }

    #[test]
    fn an_installer_that_does_not_match_the_signed_checksums_is_refused() {
        let key = TestKey::new(7);
        let (_d, installer, sums) = release(b"installer");
        let sig = key.sign(NAMESPACE, sums.as_bytes());
        std::fs::write(&installer, b"something else").unwrap();
        refused(
            verify_download(&signers(&key, "steno-release"), sums.as_bytes(), sig.as_bytes(), FILE, &installer),
            "ne correspond pas au SHA256SUMS signé",
        );
    }

    #[test]
    fn the_installer_must_be_listed_exactly_once_with_a_well_formed_hash() {
        let h = "ab".repeat(32);
        assert_eq!(listed_hash(&format!("{h}  {FILE}\n"), FILE).unwrap(), [0xab; 32]);
        assert_eq!(listed_hash(&format!("{h}  {FILE}"), FILE).unwrap(), [0xab; 32], "no final line break");
        let refused = |sums: String, why: &str| {
            let e = format!("{:#}", listed_hash(&sums, FILE).unwrap_err());
            assert!(e.contains(why), "{sums:?}: expected \"{why}\", got \"{e}\"");
        };
        refused(format!("{h}  {FILE}\n{h}  {FILE}\n"), "plusieurs fois");
        refused(format!("{h}  {FILE}.sigstore.json\n{h}  x{FILE}\n{h} {FILE}\n{h}  *{FILE}\n"), "ne figure pas");
        refused(String::new(), "ne figure pas");
        for bad in ["AB".repeat(32), "ab".repeat(31), "ab".repeat(33), format!("{}zz", "ab".repeat(31)), format!("+{}", "a".repeat(63))] {
            refused(format!("{bad}  {FILE}\n"), "illisible");
        }
    }

    #[test]
    fn a_staged_installer_changed_after_its_check_never_runs() {
        let (_d, installer, _) = release(b"installer");
        let sha256: [u8; 32] = Sha256::digest(b"installer").into();
        let staged = Mutex::new(None);
        assert_eq!(take_checked(&staged).unwrap(), None, "nothing staged");
        *staged.lock().unwrap() = Some(Staged { path: installer.clone(), sha256 });
        assert_eq!(take_checked(&staged).unwrap(), Some(Staged { path: installer.clone(), sha256 }));
        assert_eq!(take_checked(&staged).unwrap(), None, "it runs at most once");
        std::fs::write(&installer, b"replaced").unwrap();
        *staged.lock().unwrap() = Some(Staged { path: installer.clone(), sha256 });
        assert!(take_checked(&staged).unwrap_err().to_string().contains("a changé depuis sa vérification"));
        assert_eq!(take_checked(&staged).unwrap(), None, "a refused installer is dropped");
        std::fs::remove_file(&installer).unwrap();
        *staged.lock().unwrap() = Some(Staged { path: installer, sha256 });
        assert!(take_checked(&staged).is_err(), "a missing installer");
    }

    #[test]
    fn a_download_that_fails_is_told_as_one() {
        let d = tempfile::tempdir().unwrap();
        let log = d.path().join("update.log");
        // Nobody answers there.
        assert!(stage_from("https://127.0.0.1:9", "9.9.9", &log, None).is_err());
        let told = explain::explain_failure(&std::fs::read_to_string(&log).unwrap(), &log).unwrap();
        assert!(told.contains("téléchargement impossible. Vérifiez la connexion"), "{told}");
        assert!(!staging_dir("9.9.9").exists());
    }

    #[test]
    fn a_disk_without_room_for_the_update_is_told_before_the_download() {
        let d = tempfile::tempdir().unwrap();
        let log = d.path().join("update.log");
        let told = format!("{:#}", stage_from("https://127.0.0.1:9", "9.9.9", &log, Some(59_900_000)).unwrap_err());
        assert_eq!(told, "espace disque insuffisant pour la mise à jour (59 Mo libres, 500 Mo nécessaires)");
        let written = std::fs::read_to_string(&log).unwrap();
        assert!(written.contains(&told) && !written.contains("downloading"), "{written}");
        // No other cause is read there: the user is told the one above.
        assert_eq!(explain::explain_failure(&written, &log), None);
        // The disk may fill up between the download and the restart: asked again just before the installer runs.
        assert!(check_room(Some(ROOM - 1)).is_err());
        assert!(check_room(Some(ROOM)).is_ok() && check_room(None).is_ok());
        assert!(room().is_some_and(|free| free > 0));
    }

    #[test]
    fn a_restart_that_would_install_an_update_is_refused_without_the_room_for_it() {
        let (_d, path, _) = release(b"installer");
        let staged = Mutex::new(Some(Staged { path, sha256: Sha256::digest(b"installer").into() }));
        assert!(room_for(&staged, Some(ROOM)).is_ok());
        let told = room_for(&staged, Some(ROOM - 1)).unwrap_err().to_string();
        assert!(told.starts_with("espace disque insuffisant pour la mise à jour (499 Mo libres"), "{told}");
        assert!(staged.lock().unwrap().is_some(), "it goes on waiting for the room");
        // Nothing waits: the app only restarts.
        assert!(room_for(&Mutex::new(None), Some(0)).is_ok());
    }

    /// Whatever stops it: no room left, an installer that an antivirus took away, or one that does not start.
    #[test]
    fn an_update_that_was_to_be_installed_is_remembered() {
        assert!(!launch(&Mutex::new(None), true, || None).unwrap(), "nothing waits");
        assert_eq!(not_installed(), None);
        for (what, there, free) in [("no room", true, Some(ROOM - 1)), ("taken away", false, None), ("not a program", true, None)] {
            let path = staging_dir("9.9.9").join(FILE);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            if there {
                std::fs::write(&path, b"installer").unwrap();
            }
            assert_eq!(not_installed(), None, "{what}: it still waits");
            let staged = Mutex::new(Some(Staged { path, sha256: Sha256::digest(b"installer").into() }));
            assert!(launch(&staged, true, || free).is_err(), "{what}");
            assert_eq!(not_installed().as_deref(), Some("9.9.9"), "{what}");
            remove_installers().unwrap();
            assert_eq!(not_installed(), None, "{what}");
        }
    }

    #[test]
    fn the_installer_runs_silently_and_restarts_the_app_only_on_restart() {
        assert_eq!(installer_args(false), ["/S"]);
        assert_eq!(installer_args(true), ["/S", "/R"]);
        assert_eq!(installer_name("1.2.3"), "Khairan-1.2.3-windows-x64-setup.exe");
    }
}
