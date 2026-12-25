//! What a recording does not say by itself, written next to it as it happens: the time of day each part of it started
//! at (nothing is recorded during a pause), and its asides. The text may be written long after, by another start of
//! the app.

use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::{Result, Write};
use std::path::{Path, PathBuf};

const FILE: &str = "journal.jsonl";

/// A second or so of sound may still be on its way when the user ends an aside: what they said before is part of it.
const STILL_ASIDE: f64 = 0.6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Line {
    /// The second of the recording.
    at: f64,
    /// The microphone was opened, at this time of day (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opened: Option<String>,
    /// An aside began, or ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aside: Option<bool>,
}

#[derive(Debug)]
pub(crate) struct Journal {
    path: PathBuf,
    lines: Vec<Line>,
}

impl Journal {
    /// The journal of the recording kept in `dir`. A line cut by the end of the app is left out.
    pub(crate) fn open(dir: &Path) -> Journal {
        let path = dir.join(FILE);
        let text = std::fs::read(&path).unwrap_or_default();
        let lines = String::from_utf8_lossy(&text).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        Journal { path, lines }
    }

    /// There is no journal in `dir` any more.
    #[cfg(feature = "models")]
    pub(crate) fn forget(dir: &Path) -> Result<()> {
        match std::fs::remove_file(dir.join(FILE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn add(&mut self, line: Line) -> Result<()> {
        // Before the line too: the one before may have been cut.
        let text = format!("\n{}\n", serde_json::to_string(&line)?);
        self.lines.push(line);
        let mut file = OpenOptions::new().create(true).append(true).open(&self.path)?;
        file.write_all(text.as_bytes())?;
        file.sync_data()
    }

    pub(crate) fn opened(&mut self, at: f64, now: &jiff::ZonedDateTime) -> Result<()> {
        self.add(Line { at, opened: Some(khairan_protocol::iso8601(now)), aside: None })
    }

    pub(crate) fn aside(&mut self, at: f64, on: bool) -> Result<()> {
        if self.in_aside() == on {
            return Ok(());
        }
        self.add(Line { at: if on { at } else { at + STILL_ASIDE }, opened: None, aside: Some(on) })
    }

    fn in_aside(&self) -> bool {
        self.lines.iter().rev().find_map(|l| l.aside).unwrap_or(false)
    }

    /// The time of day of the second `t`.
    pub(crate) fn clock(&self, t: f64) -> Option<String> {
        let opened = |l: &Line| Some((l.at, khairan_protocol::parse_rfc3339(l.opened.as_deref()?)?));
        let (at, day) = self.lines.iter().filter_map(opened).take_while(|(at, _)| *at <= t).last()?;
        let since = jiff::SignedDuration::try_from_secs_f64((t - at).max(0.0)).ok()?;
        Some(khairan_protocol::iso8601(&day.checked_add(since).ok()?))
    }

    /// Whether something said from `t0` to `t1` was, even in part, an aside.
    pub(crate) fn is_aside(&self, t0: f64, t1: f64) -> bool {
        let mut since = None;
        for (at, on) in self.lines.iter().filter_map(|l| Some((l.at, l.aside?))) {
            if on {
                since = Some(at);
            } else if since.take().is_some_and(|from| t1 > from && t0 < at) {
                return true;
            }
        }
        since.is_some_and(|from| t1 > from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> jiff::ZonedDateTime {
        khairan_protocol::parse_rfc3339(text).unwrap()
    }

    #[test]
    fn a_sentence_is_at_its_time_of_day_whatever_the_pauses() {
        let dir = tempfile::tempdir().unwrap();
        let mut journal = Journal::open(dir.path());
        assert_eq!(journal.clock(1.0), None);
        journal.opened(0.0, &at("2026-12-24T14:30:00+01:00")).unwrap();
        // An hour's pause after ten minutes, over a change of the clock.
        journal.opened(600.0, &at("2026-12-24T15:40:00+02:00")).unwrap();
        for journal in [journal, Journal::open(dir.path())] {
            assert_eq!(journal.clock(599.9).unwrap(), "2026-12-24T14:39:59+01:00");
            assert_eq!(journal.clock(605.0).unwrap(), "2026-12-24T15:40:05+02:00");
        }
    }

    #[test]
    fn what_was_said_in_an_aside_is_known_long_after() {
        let dir = tempfile::tempdir().unwrap();
        let mut journal = Journal::open(dir.path());
        journal.aside(5.0, false).unwrap();
        journal.aside(10.0, true).unwrap();
        journal.aside(11.0, true).unwrap();
        journal.aside(20.0, false).unwrap();
        journal.aside(30.0, true).unwrap();
        // The app was killed while writing a line.
        OpenOptions::new().append(true).open(dir.path().join(FILE)).unwrap().write_all(b"{\"at\":3").unwrap();
        let mut again = Journal::open(dir.path());
        for journal in [&journal, &again] {
            assert!(!journal.is_aside(5.0, 9.9));
            assert!(journal.is_aside(9.0, 10.5), "the sentence it cuts");
            assert!(journal.is_aside(20.3, 22.0), "said just before the user ended it");
            assert!(!journal.is_aside(21.0, 29.0));
            assert!(journal.is_aside(40.0, 41.0), "never ended");
        }
        again.aside(50.0, false).unwrap();
        assert!(!Journal::open(dir.path()).is_aside(60.0, 61.0));
    }
}
