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

    fn add(&mut self, lines: Vec<Line>) -> Result<()> {
        // Before each line too: the one before may have been cut.
        let text = lines.iter().map(|line| Ok(format!("\n{}\n", serde_json::to_string(line)?))).collect::<Result<String>>()?;
        self.lines.extend(lines);
        let mut file = OpenOptions::new().create(true).append(true).open(&self.path)?;
        file.write_all(text.as_bytes())?;
        file.sync_data()
    }

    /// The microphone was opened. That ends an aside for whoever reads the journal (the app was killed in it): one that goes on
    /// after a pause is said again.
    pub(crate) fn opened(&mut self, at: f64, now: &jiff::ZonedDateTime) -> Result<()> {
        let mut lines = vec![Line { at, opened: Some(khairan_protocol::iso8601(now)), aside: None }];
        if self.in_aside() {
            lines.push(Line { at, opened: None, aside: Some(true) });
        }
        self.add(lines)
    }

    pub(crate) fn aside(&mut self, at: f64, on: bool) -> Result<()> {
        if self.in_aside() == on {
            return Ok(());
        }
        self.add(vec![Line { at: if on { at } else { at + STILL_ASIDE }, opened: None, aside: Some(on) }])
    }

    fn in_aside(&self) -> bool {
        self.asides().last().is_some_and(|[_, to]| to.is_infinite())
    }

    /// The asides, as `[start, end]` in seconds of the recording. One with no end lasts until the next part of the recording
    /// starts, or for ever.
    fn asides(&self) -> Vec<[f64; 2]> {
        let (mut spans, mut since) = (vec![], None);
        for line in &self.lines {
            if line.aside == Some(true) {
                since.get_or_insert(line.at);
            } else if (line.aside == Some(false) || line.opened.is_some())
                && let Some(from) = since.take()
            {
                spans.push([from, line.at.max(from)]);
            }
        }
        spans.extend(since.map(|from| [from, f64::INFINITY]));
        spans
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
        self.asides().iter().any(|[from, to]| t1 > *from && t0 < *to)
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

    #[test]
    fn an_aside_goes_on_after_a_pause() {
        let dir = tempfile::tempdir().unwrap();
        let mut journal = Journal::open(dir.path());
        journal.opened(0.0, &at("2026-12-24T14:30:00+01:00")).unwrap();
        journal.aside(10.0, true).unwrap();
        journal.opened(15.0, &at("2026-12-24T14:40:00+01:00")).unwrap();
        journal.aside(20.0, false).unwrap();
        journal.opened(30.0, &at("2026-12-24T14:50:00+01:00")).unwrap();
        for journal in [&journal, &Journal::open(dir.path())] {
            assert!(!journal.is_aside(0.0, 10.0));
            assert!(journal.is_aside(12.0, 13.0) && journal.is_aside(16.0, 17.0));
            assert!(!journal.is_aside(21.0, 40.0));
        }
        let lines = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        let what = lines.lines().filter(|l| !l.is_empty()).map(|l| if l.contains("opened") { "opened" } else { l }).collect::<Vec<_>>();
        assert_eq!(
            what,
            ["opened", r#"{"at":10.0,"aside":true}"#, "opened", r#"{"at":15.0,"aside":true}"#, r#"{"at":20.6,"aside":false}"#, "opened"]
        );
    }

    /// The computer reads the same file (`live::recording::tests` in the core).
    #[test]
    fn the_journal_reads_as_on_a_computer() {
        #[derive(Deserialize)]
        struct Example {
            journal: Vec<String>,
            asides: Vec<[Option<f64>; 2]>,
        }
        let example: Example = serde_json::from_str(include_str!("../../../fixtures/recording-journal.json")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), example.journal.join("\n")).unwrap();
        let read = Journal::open(dir.path()).asides();
        assert_eq!(read.iter().map(|[from, to]| [Some(*from), to.is_finite().then_some(*to)]).collect::<Vec<_>>(), example.asides);
    }
}
