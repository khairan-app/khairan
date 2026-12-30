//! Keeps the computer from going to sleep by itself while Khairan listens. In a meeting held in a room, nobody touches the
//! keyboard: a laptop would be suspended after its idle delay, and the recording would stop until someone wakes it. The
//! screen may go off.
//!
//! GNOME and KDE each have a tool that asks their power service to hold the suspend for as long as a command runs:
//! `gnome-session-inhibit` (GNOME's automatic suspend asks its session manager, not logind's `idle` lock) and `kde-inhibit`
//! (PowerDevil). The command is a `cat` of a pipe that only this process writes to, so it ends when [`Awake`] is dropped and
//! when this process dies, however it dies. A dropped [`Awake`] also kills its tool, which may be stuck before it ran `cat`:
//! both desktop services forget a request whose program is gone. Running these tools rather than talking D-Bus ourselves
//! needs no new dependency.
//!
//! The tool runs on its own: a slow or silent desktop delays nothing.

use std::io::{BufRead, BufReader, PipeWriter};
use std::os::fd::AsRawFd;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use khairan_audio_common::log;

/// What GNOME shows of the request.
const REASON: &str = "Khairan is listening to a meeting";

/// The tool of the desktop named by `XDG_CURRENT_DESKTOP`, and its arguments before the command. Only the suspend is asked
/// for: neither GNOME's `idle` nor KDE's `--screenSaver`, which would keep the screen on. Any desktop but KDE is asked as
/// GNOME is, without guarantee that it heeds it.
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
    tool: Arc<Mutex<Tool>>,
    /// The `cat` that the tool runs ends once this is closed.
    _held: PipeWriter,
}

/// The tool's process, shared with the thread that watches it.
struct Tool {
    child: Child,
    /// Killed by us: its end is no failure.
    released: bool,
}

fn lock(tool: &Mutex<Tool>) -> MutexGuard<'_, Tool> {
    tool.lock().unwrap_or_else(PoisonError::into_inner)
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

    /// Asks again only when `slot` holds nothing: a request whose tool is running is never traded for one that may be refused.
    /// A tool that ended (crashed, or refused under GNOME) holds nothing. `kde-inhibit` runs its command even when refused,
    /// and so counts as held until dropped.
    pub(crate) fn keep(slot: &mut Option<Awake>, ask: impl FnOnce() -> Option<Awake>) {
        if !slot.as_ref().is_some_and(Awake::held) {
            *slot = ask();
        }
    }

    fn held(&self) -> bool {
        matches!(lock(&self.tool).child.try_wait(), Ok(None))
    }

    /// The thread returned ends with the tool, with what it logged of a tool that ended on its own.
    fn ask(program: &'static str, args: &[&str]) -> std::io::Result<(Awake, JoinHandle<Option<String>>)> {
        let (reader, writer) = std::io::pipe()?;
        // `cat` opens the pipe by this name, whatever the tool does with the standard input of its command.
        let pipe = format!("/proc/{}/fd/{}", std::process::id(), reader.as_raw_fd());
        let mut child = Command::new(program)
            .args(args)
            .args(["cat", &pipe])
            .stdin(Stdio::null())
            // Standard output carries the protocol.
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let stderr = child.stderr.take();
        let tool = Arc::new(Mutex::new(Tool { child, released: false }));
        let watched = tool.clone();
        // Dropped, it kills the tool: so does a thread that cannot start.
        let awake = Awake { tool, _held: writer };
        std::thread::Builder::new().name("khairan.awake.log".into()).spawn(move || {
            // Ends once neither the tool nor its command holds it, which may be long after the tool died.
            if let Some(stderr) = stderr {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    log::warn(&format!("{program}: {line}"));
                }
            }
            // Kept until here, so that nothing else takes its number while `cat` may still open it.
            drop(reader);
        })?;
        let watcher = std::thread::Builder::new().name("khairan.awake".into()).spawn(move || {
            loop {
                let mut tool = lock(&watched);
                if let Some(end) = tool.child.try_wait().transpose() {
                    let failure = (!tool.released).then(|| {
                        let end = end.map_or_else(|e| e.to_string(), |status| status.to_string());
                        format!("the computer may go to sleep while it listens: {program} ended ({end})")
                    });
                    drop(tool);
                    if let Some(failure) = &failure {
                        log::warn(failure);
                    }
                    return failure;
                }
                drop(tool);
                std::thread::sleep(Duration::from_millis(100));
            }
        })?;
        Ok((awake, watcher))
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        let mut tool = lock(&self.tool);
        tool.released = true;
        // Waits for nothing. A tool that ended already is left as it is.
        let _ = tool.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    /// A tool that runs the command it is given, as both desktops' tools do, without its standard input.
    const RUNS_ITS_COMMAND: &[&str] = &["-c", r#""$0" "$@" </dev/null"#];

    fn ends_within<T>(watcher: &JoinHandle<T>, time: Duration) -> bool {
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
        assert_eq!(watcher.join().unwrap(), None, "a release logged as a failure");
    }

    #[test]
    fn a_tool_that_refuses_ends_on_its_own() {
        let (_awake, watcher) = Awake::ask("sh", &["-c", "echo refused >&2; exit 1"]).unwrap();
        assert!(ends_within(&watcher, Duration::from_secs(5)));
        assert!(watcher.join().unwrap().unwrap().contains("may go to sleep"));
    }

    /// The command shares the tool's error output, and may outlive it.
    #[test]
    fn a_tool_that_dies_while_its_command_runs_is_logged_at_once() {
        let (_awake, watcher) = Awake::ask("sh", &["-c", r#""$0" "$@" & sleep 0.2; exit 1"#]).unwrap();
        assert!(ends_within(&watcher, Duration::from_secs(5)), "not noticed while held");
        assert!(watcher.join().unwrap().unwrap().contains("may go to sleep"));
    }

    #[test]
    fn a_slow_tool_holds_nothing_up() {
        let asked = Instant::now();
        let _held = Awake::ask("sh", &["-c", r#"sleep 2; "$0" "$@""#]).unwrap();
        assert!(asked.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_dropped_request_ends_a_tool_that_never_starts_its_command() {
        let (awake, watcher) = Awake::ask("sh", &["-c", "exec sleep 30"]).unwrap();
        let dropped = Instant::now();
        drop(awake);
        assert!(dropped.elapsed() < Duration::from_secs(1), "the drop waited");
        assert!(ends_within(&watcher, Duration::from_secs(5)), "the tool stays");
        assert_eq!(watcher.join().unwrap(), None, "a release logged as a failure");
    }

    #[test]
    fn a_held_request_is_kept_and_a_dead_one_asked_again() {
        let (first, _watcher) = Awake::ask("sh", RUNS_ITS_COMMAND).unwrap();
        let mut slot = Some(first);
        Awake::keep(&mut slot, || panic!("a held request was replaced"));

        let (dead, watcher) = Awake::ask("sh", &["-c", "exit 1"]).unwrap();
        assert!(ends_within(&watcher, Duration::from_secs(5)));
        for mut slot in [Some(dead), None] {
            let mut asked = false;
            Awake::keep(&mut slot, || {
                asked = true;
                None
            });
            assert!(asked);
        }
    }

    #[test]
    fn a_missing_tool_is_an_error() {
        assert!(Awake::ask("khairan-no-such-tool", &[]).is_err());
    }
}
