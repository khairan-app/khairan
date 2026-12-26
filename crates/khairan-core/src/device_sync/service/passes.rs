//! When the online space is used.
//!
//! It is read every few seconds: nothing tells when the drive brings a file. What is new here is written
//! a moment after it came, and not at each change: the drive sends every file, and every device reads it.

use std::time::Duration;
use tokio::time::Instant;

/// How often. Shorter in the tests.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pace {
    /// Between two readings.
    pub read: Duration,
    /// The same while a code is on show: someone waits for an answer.
    pub look: Duration,
    /// Between something new here and the file that says it…
    pub write: Duration,
    /// …and between two such files.
    pub apart: Duration,
    /// Before this device says in its turn what the others can read in the files of another one.
    pub relay: Duration,
    /// Between two checks.
    pub check: Duration,
    /// After the first failure in a row, the second… The last one is for all those that follow.
    pub retry: [Duration; 5],
}

impl Default for Pace {
    fn default() -> Pace {
        Pace {
            read: Duration::from_secs(15),
            look: Duration::from_secs(3),
            write: Duration::from_secs(10),
            apart: Duration::from_secs(30),
            relay: Duration::from_mins(10),
            // By the time the computer is awake for: a laptop takes days to add up to one.
            check: Duration::from_hours(1),
            retry: [15, 30, 60, 120, 300].map(Duration::from_secs),
        }
    }
}

/// What is done in one go. Each of the first three does what those before it do, first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Pass {
    /// What the others wrote is read.
    Read,
    /// What is new here is written.
    Write,
    /// What is to go goes, and what is to be written again is.
    Check,
    /// Khairan quits: what is new here is written, and nothing else.
    LastWord,
    /// This computer leaves the group.
    Leave,
}

/// How a pass went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Went {
    /// To its end; whether a file was written.
    Well {
        wrote: bool,
    },
    /// The folder is not there.
    Missing,
    Wrong,
}

/// When each pass is due. One is under way at a time.
#[derive(Debug)]
pub(super) struct Passes {
    pace: Pace,
    read: Option<Instant>,
    /// For what only this device can say yet.
    write: Option<Instant>,
    /// For what the others can read elsewhere.
    relay: Option<Instant>,
    check: Option<Instant>,
    /// The one under way, and since when. What it does is due again once something comes meanwhile.
    running: Option<(Pass, Instant)>,
    /// The last one failed: nothing starts before.
    wait: Option<Instant>,
    /// Failures in a row.
    failures: usize,
    /// When the last file of this device was written.
    wrote: Option<Instant>,
    /// When the last pass that went well started: all the others had written then is here.
    heard: Option<Instant>,
    /// A code is on show.
    is_expecting: bool,
}

impl Passes {
    /// Everything is checked first.
    pub(super) fn new(pace: Pace, now: Instant) -> Passes {
        Passes {
            pace,
            read: Some(now),
            write: None,
            relay: None,
            check: Some(now),
            running: None,
            wait: None,
            failures: 0,
            wrote: None,
            heard: None,
            is_expecting: false,
        }
    }

    /// When the next one is due. `None`: not before the one under way is over.
    pub(super) fn next(&self) -> Option<Instant> {
        if self.running.is_some() {
            return None;
        }
        [self.read, self.write, self.relay, self.check].into_iter().flatten().min().max(self.wait)
    }

    /// The one whose time has come: it is under way until [`Passes::ended`].
    pub(super) fn start(&mut self, now: Instant) -> Option<Pass> {
        self.next().filter(|at| *at <= now)?;
        let is_due = |at: Option<Instant>| at.is_some_and(|at| at <= now);
        let pass = if is_due(self.check) {
            Pass::Check
        } else if is_due(self.write) || is_due(self.relay) {
            Pass::Write
        } else {
            Pass::Read
        };
        self.run(pass, now);
        Some(pass)
    }

    /// `pass` is under way.
    pub(super) fn run(&mut self, pass: Pass, now: Instant) {
        self.read = None;
        if pass >= Pass::Write {
            (self.write, self.relay) = (None, None);
        }
        if pass == Pass::Check {
            self.check = None;
        }
        self.wait = None;
        self.running = Some((pass, now));
    }

    /// Since when one is under way.
    pub(super) fn under_way(&self) -> Option<Instant> {
        self.running.map(|(_, since)| since)
    }

    /// Whether what the others wrote was read since `since`.
    pub(super) fn has_heard(&self, since: Instant) -> bool {
        self.heard.is_some_and(|at| at >= since)
    }

    /// The one under way is over.
    pub(super) fn ended(&mut self, went: Went, now: Instant) {
        let Some((pass, since)) = self.running.take() else { return };
        let Pace { read, look, apart, check, retry, .. } = self.pace;
        self.read.get_or_insert(now + if self.is_expecting { look } else { read });
        if let Went::Well { wrote } = went {
            self.failures = 0;
            if pass <= Pass::Check {
                self.heard = Some(since);
            }
            if pass == Pass::Check {
                self.check.get_or_insert(now + check);
            }
            if wrote {
                self.wrote = Some(now);
                self.write = self.write.map(|at| at.max(now + apart));
            }
            return;
        }
        // All it had to do is still to be done.
        if pass >= Pass::Write {
            self.write = Some(now);
        }
        // Whatever comes back may not be what it was.
        if pass == Pass::Check || went == Went::Missing {
            self.check = Some(now);
        }
        let wait = if went == Went::Missing { read } else { retry[self.failures.min(retry.len() - 1)] };
        self.failures += 1;
        self.wait = Some(now + wait);
    }

    /// Something new is here; `is_there`: the others can read it in the space already.
    pub(super) fn news(&mut self, is_there: bool, now: Instant) {
        if is_there {
            self.relay.get_or_insert(now + self.pace.relay);
        } else {
            let at = now + self.pace.write;
            self.write.get_or_insert(self.wrote.map_or(at, |wrote| at.max(wrote + self.pace.apart)));
        }
    }

    /// Whether this device has something to say that the others cannot read in the space.
    pub(super) fn has_news(&self) -> bool {
        self.write.is_some()
    }

    /// The user asks, or the computer wakes up: nothing waits for its time any more.
    pub(super) fn at_once(&mut self, now: Instant) {
        self.read = Some(now);
        if self.write.is_some() || self.relay.is_some() {
            self.write = Some(now);
        }
        self.wait = None;
    }

    /// A code is on show, or none is any more.
    pub(super) fn expect_someone(&mut self, is_expecting: bool, now: Instant) {
        self.is_expecting = is_expecting;
        if is_expecting {
            self.read = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WELL: Went = Went::Well { wrote: false };
    const WROTE: Went = Went::Well { wrote: true };

    /// The passes from `start` on, and the time so many seconds later.
    fn new() -> (Passes, impl Fn(u64) -> Instant) {
        let start = Instant::now();
        (Passes::new(Pace::default(), start), move |s| start + Duration::from_secs(s))
    }

    /// The same once everything was checked, at the start.
    fn checked() -> (Passes, impl Fn(u64) -> Instant) {
        let (mut passes, at) = new();
        assert_eq!(passes.start(at(0)), Some(Pass::Check));
        passes.ended(WELL, at(0));
        (passes, at)
    }

    /// The next one: when it starts, and which it is. It takes no time.
    fn next(passes: &mut Passes, went: Went) -> (Instant, Pass) {
        let at = passes.next().unwrap();
        assert_eq!(passes.start(at - Duration::from_millis(1)), None);
        let pass = passes.start(at).unwrap();
        passes.ended(went, at);
        (at, pass)
    }

    #[test]
    fn all_is_checked_first_and_every_hour_and_read_every_few_seconds() {
        let (mut passes, at) = new();
        assert_eq!((passes.next(), passes.start(at(0))), (Some(at(0)), Some(Pass::Check)));
        // One at a time, however long it takes.
        assert_eq!((passes.next(), passes.start(at(9_000)), passes.under_way()), (None, None, Some(at(0))));
        passes.ended(WELL, at(40));
        assert_eq!((passes.next(), passes.under_way()), (Some(at(55)), None));
        assert_eq!(next(&mut passes, WELL), (at(55), Pass::Read));
        assert_eq!(next(&mut passes, WELL), (at(70), Pass::Read));
        let hour = 3600;
        assert_eq!(passes.start(at(39 + hour)), Some(Pass::Read));
        passes.ended(WELL, at(39 + hour));
        assert_eq!(passes.start(at(40 + hour)), Some(Pass::Check));
        passes.ended(WELL, at(50 + hour));
        assert_eq!(next(&mut passes, WELL), (at(65 + hour), Pass::Read));
    }

    #[test]
    fn what_is_new_is_written_a_moment_later_and_not_too_often() {
        let (mut passes, at) = checked();
        assert!(!passes.has_news());
        passes.news(false, at(1));
        assert!(passes.has_news());
        // The user goes on: the first change does not wait for the last one.
        passes.news(false, at(9));
        assert_eq!(next(&mut passes, WROTE), (at(11), Pass::Write));
        assert!(!passes.has_news());
        passes.news(false, at(12));
        assert_eq!(next(&mut passes, WELL), (at(26), Pass::Read));
        assert_eq!(next(&mut passes, WROTE), (at(41), Pass::Write));
        // Long after a file, a moment is enough.
        passes.news(false, at(100));
        assert_eq!(next(&mut passes, WELL), (at(56), Pass::Read));
        assert_eq!(passes.start(at(110)), Some(Pass::Write));
    }

    #[test]
    fn what_the_others_can_read_is_said_again_much_later() {
        let (mut passes, at) = checked();
        passes.news(true, at(1));
        passes.news(true, at(300));
        // Nothing they wait for.
        assert!(!passes.has_news());
        assert_eq!((passes.start(at(600)), passes.start(at(600))), (Some(Pass::Read), None));
        passes.ended(WELL, at(600));
        assert_eq!(passes.start(at(601)), Some(Pass::Write));
        passes.ended(WROTE, at(601));
        // Something of this device's own takes the rest with it.
        passes.news(true, at(700));
        passes.news(false, at(701));
        assert_eq!(passes.start(at(711)), Some(Pass::Write));
        passes.ended(WROTE, at(711));
        assert_eq!(passes.start(at(1_400)), Some(Pass::Read));
    }

    #[test]
    fn what_comes_during_a_pass_is_for_the_next_one() {
        let (mut passes, at) = checked();
        passes.news(false, at(0));
        assert_eq!(passes.start(at(10)), Some(Pass::Write));
        passes.news(false, at(11));
        passes.ended(WROTE, at(12));
        assert!(passes.has_news());
        assert_eq!(next(&mut passes, WELL), (at(27), Pass::Read));
        assert_eq!(next(&mut passes, WROTE), (at(42), Pass::Write));
        // The user asks while it is under way: what it had read already may have changed.
        assert_eq!(passes.start(at(57)), Some(Pass::Read));
        passes.at_once(at(58));
        passes.ended(WELL, at(59));
        assert_eq!(passes.start(at(59)), Some(Pass::Read));
    }

    #[test]
    fn what_failed_is_tried_again_less_and_less_often_and_nothing_is_lost() {
        let (mut passes, at) = checked();
        passes.news(false, at(0));
        assert_eq!(passes.start(at(10)), Some(Pass::Write));
        passes.ended(Went::Wrong, at(10));
        assert!(passes.has_news());
        let mut from = at(10);
        let mut waits = Vec::new();
        for _ in 0..6 {
            // Something else does not make it any sooner.
            passes.news(false, from);
            let (when, pass) = next(&mut passes, Went::Wrong);
            waits.push(((when - from).as_secs(), pass));
            from = when;
        }
        assert_eq!(waits, [15, 30, 60, 120, 300, 300].map(|s| (s, Pass::Write)));
        let (last, _) = next(&mut passes, WROTE);
        assert!(!passes.has_news());
        assert_eq!(next(&mut passes, Went::Wrong).0, last + Duration::from_secs(15));
        assert_eq!(next(&mut passes, WELL).0, last + Duration::from_secs(30), "from the shortest wait again");
        // A check that failed is a check to do.
        let (mut passes, at) = new();
        passes.start(at(0));
        passes.ended(Went::Wrong, at(0));
        assert_eq!(next(&mut passes, WELL), (at(15), Pass::Check));
        assert_eq!(next(&mut passes, WELL), (at(30), Pass::Read));
    }

    #[test]
    fn what_the_others_wrote_is_read_by_a_pass_that_goes_well_unless_khairan_quits() {
        let (mut passes, at) = new();
        for went in [Went::Missing, Went::Wrong] {
            passes.at_once(at(0));
            passes.start(at(0));
            passes.ended(went, at(1));
            assert!(!passes.has_heard(at(0)));
        }
        for (n, pass) in [Pass::Read, Pass::Write, Pass::Check].into_iter().enumerate() {
            let start = 10 * (n as u64 + 1);
            passes.run(pass, at(start));
            assert!(!passes.has_heard(at(start)), "not before it is over");
            passes.ended(WROTE, at(start + 5));
            assert!(passes.has_heard(at(start)) && !passes.has_heard(at(start + 1)), "{pass:?}: a file may have come since");
        }
        for pass in [Pass::LastWord, Pass::Leave] {
            passes.run(pass, at(50));
            passes.ended(WROTE, at(55));
            assert!(passes.has_heard(at(30)) && !passes.has_heard(at(31)), "{pass:?}");
        }
    }

    #[test]
    fn a_folder_that_went_is_looked_for_every_few_seconds_and_checked_once_back() {
        let (mut passes, at) = checked();
        assert_eq!(passes.start(at(15)), Some(Pass::Read));
        passes.ended(Went::Missing, at(15));
        for n in 2..20 {
            assert_eq!(next(&mut passes, Went::Missing), (at(15 * n), Pass::Check));
        }
        assert_eq!(next(&mut passes, WELL), (at(300), Pass::Check));
        assert_eq!(next(&mut passes, WELL), (at(315), Pass::Read));
    }

    #[test]
    fn the_space_is_looked_at_more_often_while_a_code_is_on_show() {
        let (mut passes, at) = checked();
        passes.expect_someone(true, at(4));
        for n in [4, 7, 10] {
            assert_eq!(next(&mut passes, WELL), (at(n), Pass::Read));
        }
        passes.expect_someone(false, at(11));
        assert_eq!(next(&mut passes, WELL), (at(13), Pass::Read));
        assert_eq!(next(&mut passes, WELL), (at(28), Pass::Read));
    }

    #[test]
    fn nothing_waits_when_the_user_asks() {
        let (mut passes, at) = checked();
        passes.at_once(at(1));
        assert_eq!(next(&mut passes, WELL), (at(1), Pass::Read));
        for is_there in [false, true] {
            let (mut passes, at) = checked();
            passes.news(is_there, at(1));
            passes.at_once(at(2));
            assert_eq!(next(&mut passes, WROTE), (at(2), Pass::Write));
            assert_eq!(next(&mut passes, WELL), (at(17), Pass::Read));
        }
        // Even after a failure.
        assert_eq!(passes.start(at(16)), Some(Pass::Read));
        passes.ended(Went::Wrong, at(16));
        passes.at_once(at(17));
        assert_eq!(next(&mut passes, WELL), (at(17), Pass::Read));
    }
}
