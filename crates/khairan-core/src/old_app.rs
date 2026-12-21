//! macOS: Sténo 1.x's app (`Steno.app`, bundle identifier [`BUNDLE_ID`]) left next to
//! `Khairan.app`, which replaces it (D-015, D-019).
//!
//! It stays installed when Khairan was dragged from the .dmg (no script runs), when
//! `scripts/install.sh` or `make install` ran while Sténo was open (they never quit it, and leave
//! it), or after a source build was updated by the 1.x updater while Sténo was running. Two apps
//! then claim `.steno` files and may both start at login.
//!
//! Khairan offers to move it to the Trash, on the user's click only (`trash_old_app`): never
//! deleted, never while one of its processes runs (it is never quit: it may be recording a
//! meeting, AGENTS.md rule 4), and only a bundle whose `Info.plist` says exactly [`BUNDLE_ID`].
//! The move itself is the caller's (the app: `NSFileManager`); `khairan serve` refuses it.
//! Nothing to do on Linux (the .deb replaces `steno`, `make install` cleans its files) nor on
//! Windows (no 1.x release there).

use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use crate::core::Core;

/// Bundle identifier of Sténo 1.x: a `Steno.app` with any other is never touched.
pub const BUNDLE_ID: &str = "app.getsteno.steno";
/// Name of Sténo 1.x's app in an applications folder.
const APP_NAME: &str = "Steno.app";
/// `runtime` key set by « Ne plus demander »: the app is no longer offered to the Trash.
const DISMISSED_KEY: &str = "old_app_dismissed";
/// An `Info.plist` is a few kilobytes; a bigger one is not read (not Sténo, left alone).
const MAX_INFO_PLIST: u64 = 1024 * 1024;

/// Sténo 1.x's app found in an applications folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OldApp {
    /// Full path of the bundle (`/Applications/Steno.app`).
    pub path: String,
    /// One of its processes is running (or Khairan could not tell): it is not moved.
    pub running: bool,
}

/// Folders where Sténo 1.x's app is looked for: `/Applications`, `~/Applications` and the folder
/// Khairan.app runs from. Empty outside macOS, and in unit tests (never the user's own folders).
fn search_dirs() -> Vec<PathBuf> {
    if !cfg!(target_os = "macos") || cfg!(test) {
        return Vec::new();
    }
    dirs_from(dirs::home_dir().as_deref(), std::env::current_exe().ok().as_deref())
}

fn dirs_from(home: Option<&Path>, exe: Option<&Path>) -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("/Applications")];
    if let Some(home) = home {
        out.push(home.join("Applications"));
    }
    // `…/Khairan.app/Contents/MacOS/khairan-app` → `…`.
    let running_from = exe.and_then(|e| e.ancestors().find(|p| p.extension().is_some_and(|x| x == "app"))).and_then(Path::parent);
    if let Some(dir) = running_from
        && !out.iter().any(|d| same_place(d, dir))
    {
        out.push(dir.to_path_buf());
    }
    out
}

/// The same folder, even through a symbolic link.
fn same_place(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// The first `Steno.app` of `dirs` that is Sténo 1.x's.
fn find(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(APP_NAME)).find(|app| is_old_app(app))
}

/// Whether `app` is a bundle whose `Info.plist` says exactly [`BUNDLE_ID`]. A plist that cannot
/// be read (missing, too large, binary, not XML) is not Sténo's: it is left alone.
fn is_old_app(app: &Path) -> bool {
    if !app.is_dir() {
        return false;
    }
    let Ok(bytes) = crate::inbound::bytes::read_bounded_file(&app.join("Contents").join("Info.plist"), MAX_INFO_PLIST) else {
        return false;
    };
    std::str::from_utf8(&bytes).ok().and_then(bundle_id).as_deref() == Some(BUNDLE_ID)
}

/// `CFBundleIdentifier` of an XML property list: the `<string>` right after that `<key>` in the
/// top-level `<dict>`; keys of nested dictionaries are not read.
fn bundle_id(xml: &str) -> Option<String> {
    use quick_xml::events::Event;
    // plist (1) > dict (2) > key and values (3).
    const ENTRY: usize = 3;
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut depth = 0usize;
    let mut text = String::new();
    // The top-level key whose value comes next.
    let mut key: Option<String> = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(_) => {
                depth += 1;
                if depth == ENTRY {
                    text.clear();
                }
            }
            Event::Text(t) if depth == ENTRY => text.push_str(&t.xml10_content()),
            Event::End(e) => {
                if depth == ENTRY {
                    match e.local_name().as_ref() {
                        "key" => key = Some(std::mem::take(&mut text)),
                        "string" if key.as_deref() == Some("CFBundleIdentifier") => return Some(text),
                        _ => key = None,
                    }
                }
                depth = depth.checked_sub(1)?;
            }
            // A value written as an empty element (`<true/>`, `<string/>`).
            Event::Empty(_) if depth == ENTRY - 1 => key = None,
            Event::Eof => return None,
            _ => {}
        }
    }
}

/// Whether one of `executables` (full paths of the running processes) is inside `app`.
fn runs_from(app: &Path, executables: &[PathBuf]) -> bool {
    let real = app.canonicalize().ok();
    executables.iter().any(|exe| exe.starts_with(app) || real.as_deref().is_some_and(|r| exe.starts_with(r)))
}

/// Full paths of the executables of the running processes (`/bin/ps -axww -o comm=`, one per
/// line on macOS); `None` when they could not be listed.
fn running_executables() -> Option<Vec<PathBuf>> {
    let out = std::process::Command::new("/bin/ps")
        .args(["-axww", "-o", "comm="])
        .output()
        .inspect_err(|e| tracing::warn!("listing processes: {e}"))
        .ok()?;
    if !out.status.success() {
        tracing::warn!("listing processes: ps exited with {}", out.status);
        return None;
    }
    Some(parse_ps(&String::from_utf8_lossy(&out.stdout)))
}

/// Lines of `ps -o comm=`: the absolute paths, trimmed (a path may hold spaces, never a line break).
fn parse_ps(out: &str) -> Vec<PathBuf> {
    out.lines().map(str::trim).filter(|l| l.starts_with('/')).map(PathBuf::from).collect()
}

/// Sténo 1.x's app in `dirs`, and whether it runs. Processes that could not be listed count as
/// running: the app is then never moved.
fn status_in(dirs: &[PathBuf], executables: impl FnOnce() -> Option<Vec<PathBuf>>) -> Option<OldApp> {
    let app = find(dirs)?;
    let running = executables().is_none_or(|exes| runs_from(&app, &exes));
    Some(OldApp { path: app.display().to_string(), running })
}

/// Moves Sténo 1.x's app found in `dirs` with `trash`, unless it is running. Returns what is left
/// to offer: `None` once there is none, the running app untouched, or another copy found next.
fn trash_in(
    dirs: &[PathBuf],
    executables: impl Fn() -> Option<Vec<PathBuf>>,
    trash: impl FnOnce(&Path) -> Result<()>,
) -> Result<Option<OldApp>> {
    let Some(found) = status_in(dirs, &executables) else { return Ok(None) };
    if found.running {
        return Ok(Some(found));
    }
    let path = PathBuf::from(&found.path);
    trash(&path)?;
    tracing::info!("Sténo 1.x moved to the Trash: {}", path.display());
    Ok(status_in(dirs, executables))
}

impl Core {
    /// Sténo 1.x's app left installed next to Khairan, to offer to move it to the Trash; `None`
    /// when there is none (always outside macOS), or the user said « Plus tard » during this run
    /// of the app or « Ne plus demander ».
    pub fn old_app_status(&self) -> Result<Option<OldApp>> {
        if self.inner.old_app_later.load(Ordering::Relaxed) || self.inner.db.get_runtime(DISMISSED_KEY)?.is_some() {
            return Ok(None);
        }
        Ok(status_in(&search_dirs(), running_executables))
    }

    /// « Plus tard » (`forever` false): not offered again until the app restarts. « Ne plus
    /// demander » (`forever`): never again.
    pub fn dismiss_old_app(&self, forever: bool) -> Result<()> {
        self.inner.old_app_later.store(true, Ordering::Relaxed);
        if forever {
            self.inner.db.set_runtime(DISMISSED_KEY, "1")?;
        }
        Ok(())
    }

    /// Moves Sténo 1.x's app to the Trash with `trash` (the app's `NSFileManager`), on the user's
    /// click: not when one of its processes runs (it is never quit). Returns what is left to offer,
    /// as [`Core::old_app_status`] reads it apart from « Plus tard »: `None`, the running app, or
    /// another copy.
    pub fn trash_old_app(&self, trash: impl FnOnce(&Path) -> Result<()>) -> Result<Option<OldApp>> {
        trash_in(&search_dirs(), running_executables, |path| {
            trash(path).with_context(|| self.inner.tr("Sténo n’a pas pu être mis à la corbeille", "Sténo could not be moved to the Trash"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn plist(id: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDocumentTypes</key>
  <array><dict><key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string></dict></array>
  <key>CFBundleExecutable</key>
  <string>steno-app</string>
  <key>LSUIElement</key>
  <true/>
  <key>CFBundleIdentifier</key>
  <string>{id}</string>
</dict>
</plist>"#
        )
    }

    /// A fake `<dir>/Steno.app` whose `Info.plist` holds `info`.
    fn bundle(dir: &Path, info: &str) -> PathBuf {
        let app = dir.join(APP_NAME);
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), info).unwrap();
        std::fs::write(app.join("Contents/MacOS/steno-app"), "").unwrap();
        app
    }

    fn no_process() -> Option<Vec<PathBuf>> {
        Some(vec![PathBuf::from("/usr/bin/true")])
    }

    #[test]
    fn reads_the_top_level_bundle_identifier_only() {
        assert_eq!(bundle_id(&plist("app.khairan.app")).as_deref(), Some("app.khairan.app"));
        assert_eq!(bundle_id(&plist(BUNDLE_ID)).as_deref(), Some(BUNDLE_ID));
        // Only inside a nested dictionary: not the app's.
        let nested =
            format!("<plist><dict><key>X</key><dict><key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string></dict></dict></plist>");
        assert_eq!(bundle_id(&nested), None);
        // The key followed by another kind of value, or by nothing.
        assert_eq!(bundle_id("<plist><dict><key>CFBundleIdentifier</key><true/><key>A</key><string>x</string></dict></plist>"), None);
        assert_eq!(bundle_id("<plist><dict><key>CFBundleIdentifier</key></dict></plist>"), None);
        assert_eq!(bundle_id("bplist00\u{1}garbage"), None);
        assert_eq!(bundle_id("<plist><dict><key>CFBundleIdentifier</key><string>a</dict>"), None, "malformed");
    }

    #[test]
    fn only_steno_1x_is_found() {
        let tmp = tempfile::tempdir().unwrap();
        let (other, mine, missing) = (tmp.path().join("other"), tmp.path().join("mine"), tmp.path().join("missing"));
        bundle(&other, &plist("org.example.steno"));
        let app = bundle(&mine, &plist(BUNDLE_ID));
        // A bundle whose identifier merely contains Sténo's, a binary plist, a plain file.
        let near = tmp.path().join("near");
        bundle(&near, &plist(&format!("{BUNDLE_ID}.helper")));
        let binary = tmp.path().join("binary");
        bundle(&binary, "bplist00\u{0}\u{1}");
        let file = tmp.path().join("file");
        std::fs::create_dir_all(&file).unwrap();
        std::fs::write(file.join(APP_NAME), plist(BUNDLE_ID)).unwrap();

        assert_eq!(find(&[missing.clone(), other.clone(), near.clone(), binary.clone(), file.clone()]), None);
        assert_eq!(find(&[missing, other, near, binary, file, mine]), Some(app));
    }

    #[test]
    fn a_process_inside_the_bundle_counts_as_running() {
        let tmp = tempfile::tempdir().unwrap();
        let app = bundle(tmp.path(), &plist(BUNDLE_ID));
        let exe = app.join("Contents/MacOS/steno-app");
        assert!(runs_from(&app, &[PathBuf::from("/bin/zsh"), exe.clone()]));
        assert!(runs_from(&app, &[app.join("Contents/MacOS/steno-audio")]), "its sidecar too");
        // Through the real path of the folder (a symbolic link in the way).
        assert!(runs_from(&app, &[exe.canonicalize().unwrap()]));
        assert!(!runs_from(&app, &[tmp.path().join("Steno.app.old/Contents/MacOS/steno-app"), PathBuf::from("/bin/zsh")]));
        assert!(!runs_from(&app, &[]));
    }

    #[test]
    fn ps_lines_are_paths() {
        let out = "  /sbin/launchd\n/Applications/Steno.app/Contents/MacOS/steno-app\n/System/Library/Software Update.app/Contents/Resources/suhelperd\n(sh)\n\n";
        assert_eq!(
            parse_ps(out),
            [
                PathBuf::from("/sbin/launchd"),
                PathBuf::from("/Applications/Steno.app/Contents/MacOS/steno-app"),
                PathBuf::from("/System/Library/Software Update.app/Contents/Resources/suhelperd"),
            ]
        );
    }

    #[test]
    fn status_says_whether_it_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = [tmp.path().to_path_buf()];
        assert_eq!(status_in(&dirs, no_process), None, "nothing installed");
        let app = bundle(tmp.path(), &plist(BUNDLE_ID));
        let path = app.display().to_string();
        assert_eq!(status_in(&dirs, no_process), Some(OldApp { path: path.clone(), running: false }));
        let exe = app.join("Contents/MacOS/steno-app");
        assert_eq!(status_in(&dirs, || Some(vec![exe.clone()])), Some(OldApp { path: path.clone(), running: true }));
        assert_eq!(status_in(&dirs, || None), Some(OldApp { path, running: true }), "unknown counts as running");
    }

    #[test]
    fn trash_moves_steno_1x_and_reports_the_next_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let (first, second) = (tmp.path().join("Applications"), tmp.path().join("home/Applications"));
        let a = bundle(&first, &plist(BUNDLE_ID));
        let b = bundle(&second, &plist(BUNDLE_ID));
        let dirs = [first, second];
        let trashed = RefCell::new(Vec::new());
        let trash = |p: &Path| {
            trashed.borrow_mut().push(p.to_path_buf());
            std::fs::rename(p, tmp.path().join(format!("trashed-{}", trashed.borrow().len())))?;
            Ok(())
        };
        let left = trash_in(&dirs, no_process, trash).unwrap();
        assert_eq!(*trashed.borrow(), std::slice::from_ref(&a));
        assert!(!a.exists());
        assert_eq!(left, Some(OldApp { path: b.display().to_string(), running: false }), "the other copy is offered next");
        assert_eq!(trash_in(&dirs, no_process, trash).unwrap(), None);
        assert_eq!(*trashed.borrow(), [a, b]);
        assert_eq!(trash_in(&dirs, no_process, |_| panic!("nothing left to move")).unwrap(), None);
    }

    #[test]
    fn a_running_steno_is_left_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let app = bundle(tmp.path(), &plist(BUNDLE_ID));
        let exe = app.join("Contents/MacOS/steno-app");
        let dirs = [tmp.path().to_path_buf()];
        let left = trash_in(&dirs, || Some(vec![exe.clone()]), |_| panic!("a running Sténo is never moved")).unwrap();
        assert_eq!(left, Some(OldApp { path: app.display().to_string(), running: true }));
        let left = trash_in(&dirs, || None, |_| panic!("nor one Khairan could not check")).unwrap();
        assert_eq!(left.map(|a| a.running), Some(true));
        assert!(app.join("Contents/Info.plist").exists());
    }

    #[test]
    fn another_bundle_identifier_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let app = bundle(tmp.path(), &plist("app.khairan.app"));
        let left = trash_in(&[tmp.path().to_path_buf()], no_process, |_| panic!("not Sténo 1.x")).unwrap();
        assert_eq!(left, None);
        assert!(app.exists());
    }

    #[test]
    fn a_failed_move_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let app = bundle(tmp.path(), &plist(BUNDLE_ID));
        let e = trash_in(&[tmp.path().to_path_buf()], no_process, |_| anyhow::bail!("refused")).unwrap_err();
        assert_eq!(format!("{e:#}"), "refused");
        assert!(app.exists());
    }

    #[test]
    fn looked_for_in_the_applications_folders_and_where_khairan_runs() {
        let home = Path::new("/Users/sacha");
        assert_eq!(
            dirs_from(Some(home), Some(Path::new("/Users/sacha/Outils/Khairan.app/Contents/MacOS/khairan-app"))),
            [PathBuf::from("/Applications"), home.join("Applications"), PathBuf::from("/Users/sacha/Outils")]
        );
        // Already one of them, or not run from a bundle (a build from source).
        assert_eq!(
            dirs_from(Some(home), Some(Path::new("/Applications/Khairan.app/Contents/MacOS/khairan-app"))),
            [PathBuf::from("/Applications"), home.join("Applications")]
        );
        assert_eq!(dirs_from(None, Some(Path::new("/opt/khairan/target/debug/khairan-app"))), [PathBuf::from("/Applications")]);
        // Unit tests never look at the user's own folders.
        assert!(search_dirs().is_empty());
    }

    #[test]
    fn later_hides_it_until_restart_and_never_again_for_good() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        assert_eq!(core.old_app_status().unwrap(), None, "no folder is searched in unit tests");
        core.dismiss_old_app(false).unwrap();
        assert!(core.inner.old_app_later.load(Ordering::Relaxed));
        assert!(core.db().get_runtime(DISMISSED_KEY).unwrap().is_none(), "« Plus tard » is not saved");
        core.dismiss_old_app(true).unwrap();
        assert!(core.db().get_runtime(DISMISSED_KEY).unwrap().is_some());
        // Nothing to move: the trash function is not called.
        assert_eq!(core.trash_old_app(|_| panic!("nothing to move")).unwrap(), None);
    }
}
