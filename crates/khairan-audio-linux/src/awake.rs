//! Keeps the computer from going to sleep by itself while Khairan listens. In a meeting held in a room, nobody touches the
//! keyboard: a laptop would be suspended after its idle delay, and the recording would stop until someone wakes it. The
//! screen may go off.
//!
//! GNOME and KDE each have a tool that asks their power service to hold the suspend for as long as a command runs:
//! `gnome-session-inhibit` (GNOME's automatic suspend asks its session manager, not logind's `idle` lock) and `kde-inhibit`
//! (PowerDevil). The command is a `cat` of a pipe that only this process writes to, so it ends when [`Awake`] is dropped and
//! when this process dies, however it dies. Both desktop services also forget a request whose program is gone. Running
//! these tools rather than talking D-Bus ourselves needs no new dependency.
//!
//! The tool runs on its own: a slow or silent desktop delays nothing.

use std::io::{BufRead, BufReader, PipeWriter};
use std::os::fd::AsRawFd;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use khairan_audio_common::log;

/// What GNOME shows of the request.
const REASON: &str = "Khairan is listening to a meeting";

/// The tool of the desktop named by `XDG_CURRENT_DESKTOP`, and its arguments before the command. Only the suspend is asked
/// for: neither GNOME's `idle` nor KDE's `--screenSaver`, which would keep the screen on.
fn asker(desktop: &str) -> (&'static str, &'static [&'static str]) {
    if desktop.split(':').any(|name| name.eq_ignore_ascii_case("KDE")) {
        ("kde-inhibit", &["--power"])
    } else {
        ("gnome-session-inhibit", &["--app-id", "app.khairan.app", "--inhibit", "suspend", "--reason", REASON])
    }
}

/// Asks the desktop to stay awake, until dropped or until this process ends. `gnome-session-inhibit --list` shows it on
/// GNOME.
pub(crate) struct Awake {
    released: Arc<AtomicBool>,
    /// The `cat` that the tool runs ends once this is closed.
    _held: PipeWriter,
}

impl Awake {
    /// `None` when the tool cannot be run: Khairan listens all the same. A tool that the desktop refuses says so in the log.
    pub(crate) fn hold() -> Option<Awake> {
        let (tool, args) = asker(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default());
        Awake::ask(tool, args)
            .inspect_err(|e| log::warn(&format!("the computer may go to sleep while it listens: cannot run {tool}: {e}")))
            .ok()
            .map(|(awake, _)| awake)
    }

    /// The thread returned ends with the tool.
    fn ask(tool: &'static str, args: &[&str]) -> std::io::Result<(Awake, JoinHandle<()>)> {
        let (reader, writer) = std::io::pipe()?;
        // `cat` opens the pipe by this name, whatever the tool does with the standard input of its command.
        let pipe = format!("/proc/{}/fd/{}", std::process::id(), reader.as_raw_fd());
        let mut child = Command::new(tool)
            .args(args)
            .args(["cat", &pipe])
            .stdin(Stdio::null())
            // Standard output carries the protocol.
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let released = Arc::new(AtomicBool::new(false));
        let wanted_until = released.clone();
        let watcher = std::thread::Builder::new().name("khairan.awake".into()).spawn(move || {
            if let Some(stderr) = child.stderr.take() {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    log::warn(&format!("{tool}: {line}"));
                }
            }
            let end = child.wait();
            // Kept until here, so that nothing else takes its number while `cat` may still open it.
            drop(reader);
            if !wanted_until.load(Ordering::SeqCst) {
                let end = end.map_or_else(|e| e.to_string(), |status| status.to_string());
                log::warn(&format!("the computer may go to sleep while it listens: {tool} ended ({end})"));
            }
        })?;
        Ok((Awake { released, _held: writer }, watcher))
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // Before the pipe closes: the tool is now meant to end.
        self.released.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    /// A tool that runs the command it is given, as both desktops' tools do, without its standard input.
    const RUNS_ITS_COMMAND: &[&str] = &["-c", r#""$0" "$@" </dev/null"#];

    fn ends_within(watcher: &JoinHandle<()>, time: Duration) -> bool {
        let deadline = Instant::now() + time;
        while !watcher.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        watcher.is_finished()
    }

    #[test]
    fn each_desktop_has_its_tool_and_neither_keeps_the_screen_on() {
        assert_eq!(asker("KDE"), ("kde-inhibit", &["--power"][..]));
        for desktop in ["GNOME", "ubuntu:GNOME", ""] {
            let (tool, args) = asker(desktop);
            assert_eq!(tool, "gnome-session-inhibit", "{desktop}");
            assert!(args.windows(2).any(|w| w == ["--inhibit", "suspend"]), "{args:?}");
            assert!(!args.contains(&"idle"), "{args:?}");
        }
    }

    #[test]
    fn the_command_runs_for_as_long_as_the_request_is_held() {
        let (awake, watcher) = Awake::ask("sh", RUNS_ITS_COMMAND).unwrap();
        assert!(!ends_within(&watcher, Duration::from_millis(500)), "given back while held");
        drop(awake);
        assert!(ends_within(&watcher, Duration::from_secs(5)), "not given back");
    }

    #[test]
    fn a_tool_that_refuses_ends_on_its_own() {
        let (_awake, watcher) = Awake::ask("sh", &["-c", "echo refused >&2; exit 1"]).unwrap();
        assert!(ends_within(&watcher, Duration::from_secs(5)));
    }

    #[test]
    fn a_slow_tool_holds_nothing_up() {
        let asked = Instant::now();
        let (awake, watcher) = Awake::ask("sh", &["-c", r#"sleep 2; "$0" "$@""#]).unwrap();
        drop(awake);
        assert!(asked.elapsed() < Duration::from_secs(1));
        // Given back as soon as it starts, although the request was dropped before.
        assert!(ends_within(&watcher, Duration::from_secs(10)));
    }

    #[test]
    fn a_missing_tool_is_an_error() {
        assert!(Awake::ask("khairan-no-such-tool", &[]).is_err());
    }
}
