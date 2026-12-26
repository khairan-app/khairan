//! The app's log, `khairan.log`: what goes wrong is written there, and a phone has no folder its user could look into. It
//! holds numbers and errors, never what the notes and the meetings say.

use anyhow::{Result, bail};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Longest panic message written to the log, in bytes.
const PANIC_MESSAGE_MAX: usize = 2000;

/// As much of the log as is given: months of a phone's, and any mail takes it.
const GIVEN: u64 = 2 * 1024 * 1024;

/// Message of a panic as given to `panic!` or `expect`: on one line, of bounded length.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    let text = payload.downcast_ref::<&str>().copied().or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    let text = text.unwrap_or("(no message)");
    text[..text.floor_char_boundary(PANIC_MESSAGE_MAX)].escape_debug().to_string()
}

/// Logs every panic (thread, location, message, call stack) before the previous hook runs. An app started from a phone's
/// screen, from Finder or from a desktop entry has no terminal: `khairan.log` is the only trace left. Nothing else of the
/// program's state is written.
pub fn write_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info.location().map_or_else(|| "unknown location".to_string(), ToString::to_string);
        let thread = std::thread::current();
        tracing::error!(
            thread = thread.name().unwrap_or("unnamed"),
            %location,
            "panic: {}\n{}",
            panic_message(info.payload()),
            std::backtrace::Backtrace::force_capture()
        );
        previous(info);
    }));
}

/// The end of a log file, in whole lines: `room` bytes of it at most. Nothing when there is no such file.
fn end_of(path: &Path, room: u64) -> std::io::Result<Vec<u8>> {
    let mut file = match File::open(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        file => file?,
    };
    let skipped = file.metadata()?.len().saturating_sub(room);
    file.seek(SeekFrom::Start(skipped))?;
    let mut lines = Vec::new();
    file.take(room).read_to_end(&mut lines)?;
    if skipped > 0 {
        let whole = lines.iter().position(|b| *b == b'\n').map_or(lines.len(), |end| end + 1);
        lines.drain(..whole);
    }
    Ok(lines)
}

/// A private copy of the end of the log, for the share sheet of a phone, removed like those of the attached files. When the
/// log has just been started over ([`crate::paths::rotate_log`]), the end of the one before comes first.
///
/// # Errors
///
/// « le journal est vide », and a read or a write that fails.
pub fn copy_to_share() -> Result<PathBuf> {
    let logs = crate::paths::logs_dir();
    let now = end_of(&logs.join("khairan.log"), GIVEN)?;
    let before = end_of(&logs.join("khairan.log.1"), GIVEN.saturating_sub(now.len() as u64))?;
    if now.is_empty() && before.is_empty() {
        bail!("le journal est vide");
    }
    let (copy, mut to) = crate::memo_files::private_copy("khairan-log.txt")?;
    to.write_all(&before)?;
    to.write_all(&now)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_message_is_one_bounded_line() {
        let message = |payload: Box<dyn std::any::Any + Send>| panic_message(payload.as_ref());
        assert_eq!(message(Box::new("index out of bounds")), "index out of bounds");
        assert_eq!(
            message(Box::new(String::from("boom\n2026-11-30 INFO forged line\x1b[2J"))),
            "boom\\n2026-11-30 INFO forged line\\u{1b}[2J"
        );
        assert_eq!(message(Box::new(42_u8)), "(no message)");
        // Cut at a character boundary: a byte-index cut inside `é` would panic in the hook.
        let long = format!("x{}", "é".repeat(PANIC_MESSAGE_MAX));
        assert_eq!(message(Box::new(long)).chars().count(), 1 + (PANIC_MESSAGE_MAX - 1) / 2);
    }

    #[test]
    fn the_log_is_given_by_its_end_in_whole_lines() {
        let logs = crate::paths::logs_dir();
        std::fs::create_dir_all(&logs).unwrap();
        assert_eq!(copy_to_share().unwrap_err().to_string(), "le journal est vide");

        std::fs::write(logs.join("khairan.log"), "one\ntwo\n").unwrap();
        let copy = copy_to_share().unwrap();
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "one\ntwo\n");
        assert_eq!(copy.file_name().unwrap(), "khairan-log.txt");
        assert!(copy.starts_with(crate::paths::opened_files_dir()));

        // The one before it was moved away a moment ago.
        let line = format!("{}é\n", "x".repeat(97));
        std::fs::write(logs.join("khairan.log.1"), line.repeat(30_000)).unwrap();
        let given = std::fs::read_to_string(copy_to_share().unwrap()).unwrap();
        assert!(given.len() as u64 <= GIVEN && given.len() as u64 > GIVEN - 200, "{}", given.len());
        assert!(given.starts_with("xxx") && given.ends_with("é\none\ntwo\n"));
        assert!(given.lines().rev().skip(2).all(|l| l.len() == line.len() - 1));

        std::fs::write(logs.join("khairan.log"), "now\n".repeat(1_000_000)).unwrap();
        let given = std::fs::read_to_string(copy_to_share().unwrap()).unwrap();
        assert!(given.len() as u64 <= GIVEN && !given.contains('x') && given.lines().all(|l| l == "now"));

        crate::memo_files::remove_own_opened_copies();
        assert!(!copy.exists());
    }
}
