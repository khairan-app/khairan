#![cfg(test)]
//! The programs that the tests write themselves, then start (shell scripts). `khairan-cli` includes this file too.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes a program that can be started at once. Another process writes it: when a test starts a program of its own, its
/// child holds a copy of every file open in this process until that program runs, and Linux refuses to start a file that
/// somebody may still write to (`Text file busy`).
pub(crate) fn write(path: &Path, text: &str) {
    let mut sh = Command::new("/bin/sh").args(["-c", "cat > \"$0\" && chmod 755 \"$0\""]).arg(path).stdin(Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "{}", path.display());
}
