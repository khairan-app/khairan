//! Moving a Sténo 1.x install to Khairan (`docs/decisions.md`, D-019).
//!
//! From 2.0.0 ([`FIRST_KHAIRAN`]), releases carry the Khairan names: the install script
//! (`scripts/install.sh`) and the Windows updater pick the matching assets. Installing such a
//! version does not replace the running app in place, as a 1.x update does:
//! - macOS: `Khairan.app` is installed next to `Steno.app`. The install script leaves a running
//!   `Steno.app` alone (it never quits Sténo), so once Sténo has quit, a helper removes it (only
//!   when it is Sténo 1.x's, by its bundle identifier) and, on "Restart", opens `Khairan.app`
//!   instead of starting Sténo again;
//! - Linux: the `khairan` package replaces `steno`; "Restart" starts the new app's program once
//!   Sténo has exited (a build from source no longer has the program Sténo was started from).
//!
//! Nothing changes for a version below 2.0.0: no move is staged, and quitting or restarting does
//! what it always did.

use super::*;
use std::sync::Mutex;

/// First version published under the Khairan name: `FIRST_KHAIRAN` in `scripts/install.sh`
/// (a test keeps them identical).
pub(crate) const FIRST_KHAIRAN: &str = "2.0.0";

/// `version` (`X.Y.Z`) is published under the Khairan name: [`FIRST_KHAIRAN`] or newer.
pub(crate) fn is_khairan(version: &str) -> bool {
    !newer(FIRST_KHAIRAN, version)
}

/// What is left to do, once Sténo has quit, after Khairan was installed.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Move {
    /// macOS: `Khairan.app` is in this folder, next to the running `Steno.app`, which goes.
    MacApp(PathBuf),
    /// Linux: the installed Khairan app, started by "Restart".
    Program(PathBuf),
}

/// The move staged by the last install of this process, if any.
static STAGED: Mutex<Option<Move>> = Mutex::new(None);

/// The Khairan app program a Linux install of `version` puts in place: in `~/.local/lib` for a
/// build from source (`make install`), from the package otherwise.
pub(super) fn linux_program(source: bool, home: &Path) -> PathBuf {
    if source { home.join(".local/lib/khairan/khairan-app") } else { PathBuf::from("/usr/bin/khairan-app") }
}

/// The move to stage after `version` was installed by the app running `exe`. `None` below 2.0.0,
/// or when what Khairan's install should have put in place is not there.
/// macOS: only when `exe` is inside a `Steno.app` and `Khairan.app` now sits in the same folder.
pub(super) fn planned(version: &str, macos: bool, exe: &Path, program: &Path) -> Option<Move> {
    if !valid_version(version) || !is_khairan(version) {
        return None;
    }
    if macos {
        let steno = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))?;
        let dir = steno.parent()?;
        return (steno.file_name()? == "Steno.app" && dir.join("Khairan.app").is_dir()).then(|| Move::MacApp(dir.to_path_buf()));
    }
    program.is_file().then(|| Move::Program(program.to_path_buf()))
}

/// Records the move to do once Sténo quits, after `version` was installed (`source`: by
/// `make install`). Called after every successful install that is not staged by
/// [`super::windows`]: below 2.0.0 it records nothing.
pub(super) fn stage(version: &str, source: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let m = planned(version, cfg!(target_os = "macos"), &exe, &linux_program(source, &home));
    if let Some(m) = &m {
        tracing::info!("moving to Khairan once Sténo quits: {m:?}");
    }
    *STAGED.lock().unwrap_or_else(|e| e.into_inner()) = m;
}

/// Waits (at most 60 s) for process `$1` to end.
const WAIT: &str = r#"i=0
while kill -0 "$1" 2>/dev/null; do
  i=$((i + 1))
  [ "$i" -le 300 ] || break
  sleep 0.2
done
"#;

/// macOS: then waits (at most 30 s more) for every process run from `$2/Steno.app` to end (the
/// audio sidecar and the local AI helper stop with the app).
const WAIT_APP: &str = r#"i=0
while pgrep -f "$2/Steno.app/Contents/MacOS/" >/dev/null 2>&1; do
  i=$((i + 1))
  [ "$i" -le 150 ] || break
  sleep 0.2
done
"#;

/// The body of the shell function `name` in `script`, from its first line to its closing brace.
pub(super) fn shell_function<'a>(script: &'a str, name: &str) -> Option<&'a str> {
    let start = script.find(&format!("\n{name}() {{\n"))? + 1;
    let end = script[start..].find("\n}\n").map(|i| start + i + 3)?;
    Some(&script[start..end])
}

/// The helper script for `m`, run as `sh -c <script> sh <pid> <arg> <relaunch>`. macOS: removes
/// `Steno.app` with install.sh's own `remove_steno_app` (Sténo 1.x's app only, never while it
/// runs), then opens `Khairan.app` when `<relaunch>` is `1`. Linux: starts the program (relaunch
/// only). `None`: nothing to do.
pub(super) fn helper_script(m: &Move, relaunch: bool) -> Option<String> {
    match m {
        Move::MacApp(_) => {
            let remove = shell_function(explain::INSTALL_SCRIPT, "remove_steno_app")?;
            Some(format!("{WAIT}{WAIT_APP}{remove}remove_steno_app \"$2\"\nif [ \"$3\" = 1 ]; then /usr/bin/open \"$2/Khairan.app\"; fi\n"))
        }
        Move::Program(_) if relaunch => Some(format!("{WAIT}exec \"$2\"\n")),
        Move::Program(_) => None,
    }
}

/// The helper command for `m` (see [`helper_script`]), for process `pid`.
pub(super) fn helper_command(m: &Move, pid: u32, relaunch: bool) -> Option<std::process::Command> {
    let script = helper_script(m, relaunch)?;
    let arg = match m {
        Move::MacApp(dir) => dir,
        Move::Program(p) => p,
    };
    let mut cmd = crate::paths::command("/bin/sh");
    cmd.arg("-c").arg(script).arg("sh").arg(pid.to_string()).arg(arg).arg(if relaunch { "1" } else { "0" });
    Some(cmd)
}

/// Starts the staged move, if any, detached from this process, which is about to exit: it waits
/// for Sténo to end. `relaunch`: "Restart", Khairan starts. Returns whether the helper was started
/// (the app then only exits). Its output goes to the update log.
pub(super) fn launch(relaunch: bool) -> Result<bool> {
    let Some(m) = STAGED.lock().unwrap_or_else(|e| e.into_inner()).take() else { return Ok(false) };
    let Some(mut cmd) = helper_command(&m, std::process::id(), relaunch) else { return Ok(false) };
    let log = std::fs::OpenOptions::new().create(true).append(true).open(crate::paths::logs_dir().join("update.log"))?;
    cmd.stdin(std::process::Stdio::null()).stdout(log.try_clone()?).stderr(log);
    spawn_detached(cmd)?;
    tracing::info!("moving to Khairan once Sténo has exited: {m:?}");
    Ok(true)
}

/// Starts `cmd` in its own process group: it outlives the app and gets none of its signals.
#[cfg(unix)]
fn spawn_detached(mut cmd: std::process::Command) -> Result<()> {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0).spawn().context("lancement du passage à Khairan impossible")?;
    Ok(())
}

/// Windows stages its installer instead ([`super::windows`]).
#[cfg(not(unix))]
fn spawn_detached(_: std::process::Command) -> Result<()> {
    bail!("seuls macOS et Linux passent à Khairan ainsi")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `dir/<name>` as a macOS app bundle with the identifier `id`.
    fn bundle(dir: &Path, name: &str, id: &str) -> PathBuf {
        let contents = dir.join(name).join("Contents");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        std::fs::write(
            contents.join("Info.plist"),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>
"#
            ),
        )
        .unwrap();
        contents.join("MacOS")
    }

    #[test]
    fn nothing_is_staged_below_2_0_0() {
        let d = tempfile::tempdir().unwrap();
        let exe = bundle(d.path(), "Steno.app", "app.getsteno.steno").join("steno-app");
        bundle(d.path(), "Khairan.app", "app.khairan.app");
        let program = d.path().join("khairan-app");
        std::fs::write(&program, "").unwrap();
        for version in ["1.2.1", "1.99.99", "2.0.0-rc1", "nope"] {
            assert_eq!(planned(version, true, &exe, &program), None, "{version}");
            assert_eq!(planned(version, false, &exe, &program), None, "{version}");
        }
    }

    #[test]
    fn a_mac_moves_to_khairan_app_installed_next_to_the_running_steno_app() {
        let d = tempfile::tempdir().unwrap();
        let exe = bundle(d.path(), "Steno.app", "app.getsteno.steno").join("steno-app");
        let none = Path::new("/nowhere/khairan-app");
        assert_eq!(planned("2.0.0", true, &exe, none), None, "Khairan.app is not there");
        bundle(d.path(), "Khairan.app", "app.khairan.app");
        assert_eq!(planned("2.0.0", true, &exe, none), Some(Move::MacApp(d.path().to_path_buf())));
        assert_eq!(planned("2.3.1", true, &exe, none), Some(Move::MacApp(d.path().to_path_buf())));
        // Not run from Steno.app (the CLI, a development build): nothing to move.
        let cli = d.path().join("bin/steno");
        assert_eq!(planned("2.0.0", true, &cli, none), None);
        let other = bundle(d.path(), "Other.app", "org.example.other").join("other");
        assert_eq!(planned("2.0.0", true, &other, none), None);
    }

    #[test]
    fn linux_restarts_the_installed_khairan_app() {
        assert_eq!(linux_program(false, Path::new("/home/ada")), Path::new("/usr/bin/khairan-app"));
        assert_eq!(linux_program(true, Path::new("/home/ada")), Path::new("/home/ada/.local/lib/khairan/khairan-app"));
        let d = tempfile::tempdir().unwrap();
        let program = linux_program(true, d.path());
        let exe = d.path().join(".local/lib/steno/steno-app");
        assert_eq!(planned("2.0.0", false, &exe, &program), None, "not installed");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, "").unwrap();
        assert_eq!(planned("2.0.0", false, &exe, &program), Some(Move::Program(program.clone())));
        // Quit without restarting: nothing to start.
        assert!(helper_command(&Move::Program(program), 1, false).is_none());
    }

    /// The helper removes Steno.app with install.sh's own function: Sténo 1.x's app only, never
    /// while it runs; and opens Khairan.app on "Restart" only.
    #[test]
    fn the_mac_helper_uses_install_sh_s_removal_and_opens_khairan_on_restart_only() {
        let m = Move::MacApp(PathBuf::from("/Applications"));
        let quit = helper_script(&m, false).unwrap();
        let remove = shell_function(explain::INSTALL_SCRIPT, "remove_steno_app").unwrap();
        assert!(remove.starts_with("remove_steno_app() {\n") && remove.ends_with("\n}\n"), "{remove}");
        assert!(remove.contains("!= app.getsteno.steno") && remove.contains("pgrep -f"), "{remove}");
        assert!(quit.contains(remove) && quit.contains("remove_steno_app \"$2\"\n"), "{quit}");
        assert!(quit.contains(r#"if [ "$3" = 1 ]; then /usr/bin/open "$2/Khairan.app"; fi"#), "{quit}");
        assert_eq!(quit, helper_script(&m, true).unwrap(), "the same script, told by its argument");
        let cmd = helper_command(&m, 42, true).unwrap();
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args[0], "-c");
        assert_eq!(&args[2..], ["sh", "42", "/Applications", "1"]);
        assert_eq!(helper_command(&m, 42, false).unwrap().get_args().last().unwrap(), "0");
    }

    /// The helper waits for Sténo to exit before it starts Khairan.
    #[cfg(unix)]
    #[test]
    fn the_helper_starts_khairan_once_steno_has_exited() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let (program, started) = (d.path().join("khairan-app"), d.path().join("started"));
        std::fs::write(&program, format!("#!/bin/sh\ntouch '{}'\n", started.display())).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut steno = std::process::Command::new("sleep").arg("1").spawn().unwrap();
        let mut helper = helper_command(&Move::Program(program), steno.id(), true).unwrap().spawn().unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert!(!started.exists(), "Sténo is still running");
        steno.wait().unwrap();
        assert!(helper.wait().unwrap().success());
        assert!(started.exists());
    }

    /// Once Sténo has exited, Steno.app goes (macOS: its identifier is read with PlistBuddy),
    /// Khairan.app stays, and another app named Steno.app stays.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_mac_helper_removes_steno_1_x_s_app_once_it_has_exited() {
        for (id, removed) in [("app.getsteno.steno", true), ("org.example.steno", false)] {
            let d = tempfile::tempdir().unwrap();
            bundle(d.path(), "Steno.app", id);
            bundle(d.path(), "Khairan.app", "app.khairan.app");
            let mut steno = std::process::Command::new("true").spawn().unwrap();
            steno.wait().unwrap();
            let out = helper_command(&Move::MacApp(d.path().to_path_buf()), steno.id(), false).unwrap().output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success(), "{said}");
            assert_eq!(!d.path().join("Steno.app").exists(), removed, "{id}: {said}");
            assert!(d.path().join("Khairan.app").is_dir());
        }
    }
}
