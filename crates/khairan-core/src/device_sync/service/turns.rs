//! When each device of the group is exchanged with.
//!
//! A device that answers is talked to every minute, and as soon as there is something new to tell it.
//! One that does not is tried less and less often. A phone, which the others often cannot go to, comes by
//! itself, more often than that.

use super::passes::Pace;
use crate::core::DeviceKind;
use crate::device_sync::stamp::DeviceId;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use tokio::time::Instant;

/// How often things are done, and how long they wait. Shorter in the tests.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rhythm {
    /// After Khairan starts, before anything.
    pub startup: Duration,
    /// Something written here is told this long after the last change…
    pub settled: Duration,
    /// …and at the latest this long after the first (continuous typing).
    pub at_most: Duration,
    /// Between two looks at what nothing tells: what another process wrote, the network addresses.
    pub look: Duration,
    /// Longest time given at once to what was written here, when there is a lot.
    pub capture: Duration,
    /// Between two exchanges with a device that answers, when there is nothing new.
    pub regular: Duration,
    /// While images and files come to a phone, between two looks at what was written on the other device.
    pub contents: Duration,
    /// After the first failure in a row, the second… The last one is for all those that follow.
    pub retry: [Duration; 6],
    /// An exchange that lasts longer is shown as such.
    pub shown: Duration,
    /// Between two steps of the first exchange told to the interface.
    pub progress: Duration,
    /// A device not heard of for longer is out of reach.
    pub out_of_reach: Duration,
    /// To tell the other devices that this one leaves them.
    pub goodbye: Duration,
    /// To tell them what was written last, when Khairan quits.
    pub last_word: Duration,
    /// For the computer that shows a code to answer by the online space.
    pub answer: Duration,
    /// To hear from the others when this computer is back, before what may have changed meanwhile is touched.
    pub patience: Duration,
    /// A device that waits for the answer to its question hears at the latest after this that it is still to come.
    pub held: Duration,
    /// One that follows what this computer listens to hears at the latest after this that nothing changed.
    pub news: Duration,
    pub space: Pace,
}

impl Rhythm {
    /// That of a device of this kind. Many networks let a phone go to a computer and not the reverse: what is
    /// written there is only heard of when the phone goes and asks. It does so with its app open only.
    pub(super) fn of(device: DeviceKind) -> Rhythm {
        let regular = match device {
            DeviceKind::Computer => Duration::from_mins(1),
            DeviceKind::Phone => Duration::from_secs(15),
        };
        Rhythm { regular, ..Rhythm::default() }
    }

    /// How long to wait before another try, after one that came after `failures` others in a row.
    pub(super) fn wait(&self, failures: usize) -> Duration {
        self.retry[failures.min(self.retry.len() - 1)]
    }
}

impl Default for Rhythm {
    fn default() -> Rhythm {
        Rhythm {
            startup: Duration::from_secs(3),
            settled: Duration::from_secs(2),
            at_most: Duration::from_secs(10),
            look: Duration::from_secs(5),
            capture: Duration::from_secs(2),
            regular: Duration::from_mins(1),
            contents: Duration::from_secs(3),
            retry: [5, 15, 30, 60, 120, 300].map(Duration::from_secs),
            shown: Duration::from_secs(1),
            progress: Duration::from_millis(250),
            out_of_reach: Duration::from_secs(150),
            goodbye: Duration::from_secs(5),
            last_word: Duration::from_millis(500),
            answer: Duration::from_mins(2),
            patience: Duration::from_secs(30),
            held: Duration::from_secs(5),
            news: Duration::from_secs(20),
            space: Pace::default(),
        }
    }
}

/// A device that gave no answer this many times in a row is not there. Once says nothing: a phone may wake up before its
/// network does.
const GONE: usize = 2;

/// Where the exchanges with a device are.
#[derive(Debug)]
struct Turn {
    /// When to go to it next.
    next: Instant,
    /// Since when this device is at it.
    running: Option<Instant>,
    /// Something new came while it was at it: it goes again.
    again: bool,
    /// When it was last wanted: something it may not have been told came, or everything was to be tried again.
    wanted: Option<Instant>,
    /// Failures in a row.
    failures: usize,
    /// When the last exchange that went well started, whoever went: all the device had then is here.
    heard: Option<Instant>,
    /// How many times in a row this device went to it, for whatever it was, and had no answer. That it comes by itself says
    /// nothing of that: it may let nobody in.
    silent: usize,
}

impl Turn {
    /// At once, or once over when it is under way; the waits start over.
    fn retry(&mut self, now: Instant) {
        self.wanted = Some(now);
        if self.running.is_some() {
            self.again = true;
        } else {
            self.next = now;
        }
        self.failures = 0;
    }
}

/// The devices to go to.
#[derive(Debug, Default)]
pub(super) struct Turns {
    rhythm: Rhythm,
    /// How many are gone to at once.
    most: usize,
    all: BTreeMap<DeviceId, Turn>,
}

impl Turns {
    pub(super) fn new(rhythm: Rhythm) -> Turns {
        Turns { rhythm, ..Turns::default() }
    }

    /// No more than `most` are gone to at once from now on.
    pub(super) fn at_most(&mut self, most: usize) {
        self.most = most;
    }

    fn free(&self) -> usize {
        self.most.saturating_sub(self.under_way().count())
    }

    /// The devices that can be gone to are `now` those of `devices`: a new one is gone to at once.
    pub(super) fn keep(&mut self, devices: &BTreeSet<DeviceId>, now: Instant) {
        self.all.retain(|id, _| devices.contains(id));
        for id in devices {
            let new = Turn { next: now, running: None, again: false, wanted: None, failures: 0, heard: None, silent: 0 };
            self.all.entry(*id).or_insert(new);
        }
    }

    /// The devices whose time has come. Each is under way until [`Turns::ended`].
    pub(super) fn start(&mut self, now: Instant) -> Vec<DeviceId> {
        let mut due: Vec<(Instant, DeviceId)> =
            self.all.iter().filter(|(_, t)| t.running.is_none() && t.next <= now).map(|(id, t)| (t.next, *id)).collect();
        due.sort_unstable();
        due.truncate(self.free());
        for (_, id) in &due {
            if let Some(turn) = self.all.get_mut(id) {
                turn.running = Some(now);
            }
        }
        due.into_iter().map(|(_, id)| id).collect()
    }

    /// When the next one is to be gone to. `None`: not before something happens.
    pub(super) fn next(&self) -> Option<Instant> {
        if self.free() == 0 { None } else { self.all.values().filter(|t| t.running.is_none()).map(|t| t.next).min() }
    }

    /// Whether one is to be gone to `now`.
    pub(super) fn is_due(&self, now: Instant) -> bool {
        self.next().is_some_and(|at| at <= now)
    }

    /// Since when each of those under way is.
    pub(super) fn under_way(&self) -> impl Iterator<Item = Instant> + '_ {
        self.all.values().filter_map(|t| t.running)
    }

    /// Those under way.
    pub(super) fn at_it(&self) -> impl Iterator<Item = DeviceId> + '_ {
        self.all.iter().filter(|(_, t)| t.running.is_some()).map(|(id, _)| *id)
    }

    /// How many times in a row `id` failed.
    pub(super) fn failures(&self, id: DeviceId) -> usize {
        self.all.get(&id).map_or(0, |t| t.failures)
    }

    /// `id`, that this device went to, answered. Whether it was held to be gone.
    pub(super) fn answered(&mut self, id: DeviceId) -> bool {
        self.all.get_mut(&id).is_some_and(|turn| std::mem::take(&mut turn.silent) >= GONE)
    }

    /// `id`, that this device went to, gave no answer. `is_awaited`: by the user, who is told at once.
    pub(super) fn gave_no_answer(&mut self, id: DeviceId, is_awaited: bool) {
        if let Some(turn) = self.all.get_mut(&id) {
            turn.silent = if is_awaited { GONE } else { turn.silent + 1 };
        }
    }

    /// Whether `id` is held to be gone: nothing can be asked of it for now.
    pub(super) fn is_silent(&self, id: DeviceId) -> bool {
        self.all.get(&id).is_some_and(|turn| turn.silent >= GONE)
    }

    /// Whether `id` is held to be there at `now`: nothing says yet that it is, or that it is gone, or all went well with it
    /// lately, and nothing failed since.
    pub(super) fn is_held_to_be_there(&self, id: DeviceId, now: Instant) -> bool {
        let lately = |at: Instant| now.duration_since(at) < self.rhythm.out_of_reach;
        let is_there = |turn: &Turn| turn.heard.is_none_or(|at| turn.failures == 0 && lately(at));
        self.all.get(&id).is_some_and(|turn| turn.silent == 0 && is_there(turn))
    }

    /// The devices whose word is older than `since`, or that never said one.
    pub(super) fn unheard(&self, since: Instant) -> impl Iterator<Item = DeviceId> + '_ {
        self.all.iter().filter(move |(_, t)| t.heard.is_none_or(|at| at < since)).map(|(id, _)| *id)
    }

    /// Since when `id` is under way.
    pub(super) fn running(&self, id: DeviceId) -> Option<Instant> {
        self.all.get(&id)?.running
    }

    /// There is something new to tell, that `from` has already. A device that does not answer is not
    /// gone to any sooner.
    pub(super) fn news(&mut self, from: Option<DeviceId>, now: Instant) {
        for (_, turn) in self.all.iter_mut().filter(|(id, _)| Some(**id) != from) {
            turn.wanted = Some(now);
            if turn.running.is_some() {
                turn.again = true;
            } else if turn.failures == 0 {
                turn.next = turn.next.min(now);
            }
        }
    }

    /// Everything is tried again, whatever failed before: the network changed, or the user asks.
    pub(super) fn everyone(&mut self, now: Instant) {
        self.all.values_mut().for_each(|turn| turn.retry(now));
    }

    /// There is no later: a device that failed, and was not told all, is gone to at once, whatever its wait. One held to be gone
    /// is not. Each goes into `tried`, whose devices are left to their wait.
    pub(super) fn once_more(&mut self, tried: &mut BTreeSet<DeviceId>, now: Instant) {
        for (id, turn) in &mut self.all {
            let failed = turn.running.is_none() && turn.failures > 0 && turn.silent < GONE;
            if failed && turn.wanted.is_some() && tried.insert(*id) {
                turn.next = now;
            }
        }
    }

    /// `id` is somewhere else.
    pub(super) fn again(&mut self, id: DeviceId, now: Instant) {
        if let Some(turn) = self.all.get_mut(&id) {
            turn.retry(now);
        }
    }

    /// `id`, with which an exchange went well, has more to give: it is gone to at once.
    pub(super) fn soon(&mut self, id: DeviceId, now: Instant) {
        if let Some(turn) = self.all.get_mut(&id).filter(|turn| turn.running.is_none()) {
            turn.next = now;
        }
    }

    /// The exchange with `id` started by this device is over.
    pub(super) fn ended(&mut self, id: DeviceId, well: bool, now: Instant) {
        let rhythm = self.rhythm;
        let Some(turn) = self.all.get_mut(&id) else { return };
        let since = turn.running.take();
        let again = std::mem::take(&mut turn.again);
        if well {
            turn.heard = turn.heard.max(since);
            turn.failures = 0;
            turn.wanted = turn.wanted.filter(|_| again);
            turn.next = if again { now } else { now + rhythm.regular };
        } else {
            turn.next = now + rhythm.wait(turn.failures);
            turn.failures += 1;
        }
    }

    /// `id` came by itself, at `since` when that is known, and all went well: it answers, and has what was
    /// there when it came. There is no more to do with it for a while, unless it was wanted since.
    pub(super) fn came(&mut self, id: DeviceId, since: Option<Instant>, now: Instant) {
        let regular = self.rhythm.regular;
        let Some(turn) = self.all.get_mut(&id) else { return };
        turn.heard = turn.heard.max(since);
        if turn.running.is_none() {
            turn.wanted = turn.wanted.filter(|at| since.is_none_or(|since| *at >= since));
            turn.next = if turn.wanted.is_some() { now } else { now + regular };
            turn.failures = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(n: u32) -> DeviceId {
        DeviceId::parse(&format!("{n:08x}")).unwrap()
    }

    fn after(start: Instant, s: u64) -> Instant {
        start + Duration::from_secs(s)
    }

    /// The turns of the devices numbered `ids`, each gone to once with success at `now`.
    fn reached(ids: &[u32], now: Instant) -> Turns {
        let mut turns = Turns { most: 9, ..Turns::default() };
        turns.keep(&ids.iter().map(|n| device(*n)).collect(), now);
        for id in turns.start(now) {
            turns.ended(id, true, now);
        }
        turns
    }

    #[test]
    fn a_device_that_answers_is_gone_to_every_minute() {
        let t = Instant::now();
        let mut turns = Turns { most: 9, ..Turns::default() };
        assert_eq!((turns.next(), turns.start(t)), (None, vec![]));
        turns.keep(&[device(1)].into(), t);
        assert_eq!(turns.next(), Some(t));
        assert_eq!(turns.start(t), [device(1)]);
        assert_eq!((turns.next(), turns.start(after(t, 600)), turns.running(device(1))), (None, vec![], Some(t)));
        turns.ended(device(1), true, after(t, 2));
        assert_eq!((turns.next(), turns.running(device(1))), (Some(after(t, 62)), None));
        assert_eq!(turns.start(after(t, 61)), []);
        assert_eq!(turns.start(after(t, 62)), [device(1)]);
    }

    #[test]
    fn a_device_is_due_from_its_time_on_while_one_more_can_be_gone_to() {
        let t = Instant::now();
        let mut turns = reached(&[1, 2], t);
        assert_eq!((turns.is_due(after(t, 59)), turns.is_due(after(t, 60))), (false, true));
        turns.news(None, after(t, 5));
        assert!(turns.is_due(after(t, 5)));
        assert_eq!(turns.start(after(t, 5)), [device(1), device(2)]);
        assert!(!turns.is_due(after(t, 600)), "both are under way");
        // Something new came while it was at it: it is due at the very moment it ends.
        turns.news(None, after(t, 6));
        turns.ended(device(1), true, after(t, 7));
        assert!(turns.is_due(after(t, 7)));
        turns.at_most(1);
        assert!(!turns.is_due(after(t, 7)), "as many as may be are under way");
    }

    #[test]
    fn before_there_is_no_later_a_device_that_failed_is_gone_to_once_more() {
        let t = Instant::now();
        let mut turns = reached(&[1, 2, 3, 4], t);
        turns.news(None, after(t, 1));
        let mut tried = BTreeSet::new();
        turns.once_more(&mut tried, after(t, 1));
        assert_eq!(tried, [].into(), "none of them has failed");
        // The first one does: the second was told all, the third is held to be gone, and all goes well with the fourth.
        turns.all.get_mut(&device(2)).unwrap().wanted = None;
        assert_eq!(turns.start(after(t, 60)).len(), 4);
        for id in [1, 2, 3] {
            turns.gave_no_answer(device(id), id == 3);
            turns.ended(device(id), false, after(t, 60));
        }
        turns.ended(device(4), true, after(t, 60));
        assert_eq!(turns.start(after(t, 61)), []);

        turns.once_more(&mut tried, after(t, 61));
        assert_eq!(tried, [device(1)].into());
        assert_eq!(turns.start(after(t, 61)), [device(1)]);
        turns.ended(device(1), false, after(t, 62));
        turns.once_more(&mut tried, after(t, 62));
        assert_eq!(turns.start(after(t, 62)), [], "it had its last chance");
    }

    #[test]
    fn a_device_that_does_not_answer_is_tried_less_and_less_often() {
        let t = Instant::now();
        let mut turns = reached(&[1], t);
        let mut at = after(t, 60);
        let mut waits = Vec::new();
        for _ in 0..8 {
            assert_eq!(turns.start(at), [device(1)]);
            turns.ended(device(1), false, at);
            let next = turns.next().unwrap();
            waits.push((next - at).as_secs());
            at = next;
        }
        assert_eq!(waits, [5, 15, 30, 60, 120, 300, 300, 300]);
        // Something new does not wake it up.
        turns.news(None, at - Duration::from_secs(10));
        assert_eq!(turns.next(), Some(at));
        // It answers again.
        assert_eq!(turns.start(at), [device(1)]);
        turns.ended(device(1), true, at);
        assert_eq!(turns.next(), Some(after(at, 60)));
        turns.start(after(at, 60));
        turns.ended(device(1), false, after(at, 60));
        assert_eq!(turns.next(), Some(after(at, 65)), "from the shortest wait again");
    }

    #[test]
    fn a_device_is_gone_once_it_gave_no_answer_twice_in_a_row() {
        let t = Instant::now();
        let (id, mut turns) = (device(1), reached(&[1], t));
        turns.gave_no_answer(id, false);
        assert!(!turns.is_silent(id));
        assert!(!turns.answered(id), "nobody was told that it was gone");
        turns.gave_no_answer(id, false);
        assert!(!turns.is_silent(id), "it answered in between");
        // It lets nobody in, and comes by itself.
        turns.came(id, Some(t), t);
        turns.gave_no_answer(id, false);
        assert!(turns.is_silent(id));
        turns.came(id, Some(t), t);
        assert!(turns.is_silent(id));
        assert_eq!((turns.answered(id), turns.is_silent(id)), (true, false));
        // Once is enough for the user who waits.
        turns.gave_no_answer(id, true);
        assert!(turns.is_silent(id));
        // One that was taken out of the group meanwhile.
        turns.gave_no_answer(device(2), true);
        assert!(!turns.is_silent(device(2)) && !turns.answered(device(2)));
    }

    #[test]
    fn a_device_is_held_to_be_there_until_something_says_that_it_is_not() {
        let t = Instant::now();
        let (id, mut turns) = (device(1), Turns { most: 9, ..Turns::default() });
        assert!(!turns.is_held_to_be_there(id, t), "it is not of the group");
        turns.keep(&[id].into(), t);
        assert!(turns.is_held_to_be_there(id, after(t, 999)), "nobody went to it");
        turns.start(after(t, 1000));
        turns.ended(id, true, after(t, 1001));
        assert!(turns.is_held_to_be_there(id, after(t, 1149)));
        assert!(!turns.is_held_to_be_there(id, after(t, 1150)), "not heard of for two minutes and a half");
        // It answers, and something fails.
        turns.start(after(t, 1061));
        turns.ended(id, false, after(t, 1062));
        assert!(!turns.is_held_to_be_there(id, after(t, 1063)));
        turns.came(id, Some(after(t, 1064)), after(t, 1065));
        assert!(turns.is_held_to_be_there(id, after(t, 1066)));
        // It gave no answer to something else than an exchange.
        turns.gave_no_answer(id, false);
        assert!(!turns.is_held_to_be_there(id, after(t, 1067)));
        // Nor to the first try.
        turns.keep(&[device(2)].into(), t);
        turns.gave_no_answer(device(2), false);
        assert!(!turns.is_held_to_be_there(device(2), t));
    }

    #[test]
    fn something_new_goes_at_once_to_those_that_do_not_have_it() {
        let t = Instant::now();
        let mut turns = reached(&[1, 2, 3], t);
        turns.news(Some(device(2)), after(t, 5));
        assert_eq!(turns.start(after(t, 5)), [device(1), device(3)]);
        // While they are told, something else: again, once over.
        turns.news(None, after(t, 6));
        assert_eq!(turns.start(after(t, 6)), [device(2)]);
        turns.ended(device(1), true, after(t, 7));
        turns.ended(device(2), true, after(t, 7));
        turns.ended(device(3), false, after(t, 7));
        assert_eq!(turns.start(after(t, 7)), [device(1)]);
        // It failed: it waits for its time all the same, and hears of it then.
        assert_eq!(turns.start(after(t, 12)), [device(3)]);
    }

    #[test]
    fn a_change_of_network_tries_everyone_again() {
        let t = Instant::now();
        let mut turns = reached(&[1, 2], t);
        for _ in 0..5 {
            let at = turns.next().unwrap();
            turns.start(at);
            turns.ended(device(1), false, at);
            turns.ended(device(2), true, at);
        }
        let at = after(t, 1_000);
        turns.at_most(1);
        turns.start(at);
        turns.at_most(9);
        turns.everyone(at);
        let running = [1, 2].into_iter().find(|n| turns.running(device(*n)).is_some()).unwrap();
        assert_eq!(turns.start(at), [device(3 - running)]);
        // The one under way goes again, whatever it was before.
        turns.ended(device(running), true, at);
        assert_eq!(turns.next(), Some(at));
        turns.ended(device(3 - running), false, at);
        turns.start(at);
        turns.ended(device(running), true, at);
        assert_eq!(turns.next(), Some(after(at, 5)), "the waits start over");
    }

    #[test]
    fn a_device_that_came_by_itself_is_left_alone_for_a_while() {
        let t = Instant::now();
        let mut turns = reached(&[1], t);
        turns.came(device(1), Some(after(t, 49)), after(t, 50));
        assert_eq!(turns.next(), Some(after(t, 110)));
        // It answers again, before its wait was over.
        turns.start(after(t, 110));
        turns.ended(device(1), false, after(t, 110));
        turns.came(device(1), Some(after(t, 110)), after(t, 111));
        assert_eq!(turns.next(), Some(after(t, 171)));
        // It comes while it is being gone to: that one goes on.
        turns.start(after(t, 171));
        turns.came(device(1), Some(after(t, 171)), after(t, 172));
        assert_eq!(turns.running(device(1)), Some(after(t, 171)));
        // One that cannot be gone to changes nothing.
        turns.came(device(9), Some(after(t, 171)), after(t, 172));
        assert_eq!(turns.start(after(t, 999)), []);
    }

    /// The computer wakes up, or the user asks: a device that was here already may not have said all that it had to since.
    #[test]
    fn a_device_that_came_before_everyone_was_to_be_tried_again_is_gone_to_all_the_same() {
        let t = Instant::now();
        let mut turns = reached(&[1], t);
        for since in [Some(after(t, 5)), None] {
            turns.everyone(after(t, 6));
            turns.came(device(1), since, after(t, 7));
            assert_eq!(turns.next(), Some(after(t, 7)));
        }
        // It came since: there is nothing more to hear from it.
        turns.came(device(1), Some(after(t, 8)), after(t, 9));
        assert_eq!(turns.next(), Some(after(t, 69)));
        // Nor once it was gone to, if it answered.
        for (well, next) in [(true, 73), (false, 13)] {
            turns.everyone(after(t, 10));
            assert_eq!(turns.start(after(t, 11)), [device(1)]);
            turns.ended(device(1), well, after(t, 12));
            turns.came(device(1), Some(after(t, 5)), after(t, 13));
            assert_eq!(turns.next(), Some(after(t, next)));
        }
    }

    #[test]
    fn what_is_written_while_a_device_is_here_is_told_after() {
        let t = Instant::now();
        let mut turns = reached(&[1], t);
        // It had read this one already, or was about to.
        turns.news(None, after(t, 5));
        turns.came(device(1), Some(after(t, 4)), after(t, 6));
        assert_eq!(turns.start(after(t, 6)), [device(1)]);
        turns.ended(device(1), true, after(t, 7));
        turns.came(device(1), Some(after(t, 8)), after(t, 9));
        assert_eq!(turns.next(), Some(after(t, 69)), "it was told");
        // What was there when it came, it has read.
        turns.news(None, after(t, 10));
        turns.came(device(1), Some(after(t, 11)), after(t, 12));
        assert_eq!(turns.next(), Some(after(t, 72)));
        // Whether it did not answer before, or nobody knows when it came.
        for since in [Some(after(t, 80)), None] {
            turns.start(after(t, 80));
            turns.ended(device(1), false, after(t, 80));
            turns.news(None, after(t, 81));
            turns.came(device(1), since, after(t, 82));
            assert_eq!(turns.next(), Some(after(t, 82)));
            turns.came(device(1), Some(after(t, 82)), after(t, 83));
        }
    }

    #[test]
    fn a_device_that_has_more_to_give_is_gone_to_at_once() {
        let t = Instant::now();
        let mut turns = reached(&[1, 2], t);
        turns.soon(device(2), after(t, 1));
        turns.soon(device(9), after(t, 1));
        assert_eq!(turns.start(after(t, 1)), [device(2)]);
        // It is there already.
        turns.soon(device(2), after(t, 2));
        turns.ended(device(2), true, after(t, 3));
        assert_eq!(turns.next(), Some(after(t, 60)));
        // It came, and has nothing to be told.
        turns.came(device(1), Some(after(t, 4)), after(t, 5));
        turns.soon(device(1), after(t, 5));
        assert_eq!(turns.start(after(t, 5)), [device(1)]);
    }

    /// What it said in an exchange that started before may be older.
    #[test]
    fn a_device_is_heard_from_once_an_exchange_started_since_went_well() {
        let t = Instant::now();
        let mut turns = reached(&[1, 2], t);
        let unheard = |turns: &Turns, s: u64| turns.unheard(after(t, s)).collect::<Vec<_>>();
        assert_eq!((unheard(&turns, 0), unheard(&turns, 1)), (vec![], vec![device(1), device(2)]));
        turns.start(after(t, 60));
        assert_eq!(unheard(&turns, 60), [device(1), device(2)], "not before it is over");
        turns.ended(device(1), true, after(t, 65));
        turns.ended(device(2), false, after(t, 65));
        assert_eq!((unheard(&turns, 60), unheard(&turns, 61)), (vec![device(2)], vec![device(1), device(2)]));
        // It comes by itself, even while it is gone to.
        turns.start(after(t, 70));
        turns.came(device(2), Some(after(t, 71)), after(t, 72));
        assert_eq!(unheard(&turns, 71), [device(1)]);
        // Nobody knows when it came, or it came long ago.
        turns.came(device(2), None, after(t, 80));
        turns.came(device(2), Some(after(t, 50)), after(t, 80));
        assert_eq!((unheard(&turns, 71), unheard(&turns, 72)), (vec![device(1)], vec![device(1), device(2)]));
        turns.keep(&[device(2), device(3)].into(), after(t, 90));
        assert_eq!(unheard(&turns, 0), [device(3)], "one that joined never said a word");
    }

    #[test]
    fn a_device_taken_out_of_the_group_is_not_gone_to_any_more() {
        let t = Instant::now();
        let mut turns = reached(&[1, 2], t);
        assert_eq!(turns.start(after(t, 60)), [device(1), device(2)]);
        turns.keep(&[device(2)].into(), after(t, 61));
        for id in [1, 2] {
            turns.ended(device(id), true, after(t, 62));
        }
        assert_eq!(turns.start(after(t, 600)), [device(2)]);
    }

    #[test]
    fn no_more_than_so_many_go_at_once() {
        let t = Instant::now();
        let mut turns = Turns { most: 2, ..Turns::default() };
        turns.keep(&(1..=5).map(device).collect(), t);
        assert_eq!(turns.start(t).len(), 2);
        assert_eq!((turns.start(t).len(), turns.next()), (0, None), "nothing to wait for but the end of one");
        turns.ended(device(1), true, t);
        assert_eq!(turns.next(), Some(t));
        // Those that wait the longest first.
        turns.news(None, after(t, 1));
        turns.at_most(3);
        assert_eq!(turns.start(after(t, 1)), [device(3), device(4)]);
    }

    #[test]
    fn a_device_that_moved_is_gone_to_where_it_is_now() {
        let t = Instant::now();
        let mut turns = reached(&[1, 2], t);
        for _ in 0..4 {
            let at = turns.next().unwrap();
            turns.start(at);
            turns.ended(device(1), false, at);
            turns.ended(device(2), true, at);
        }
        assert_eq!((turns.failures(device(1)), turns.failures(device(2)), turns.failures(device(9))), (4, 0, 0));
        let next = turns.next().unwrap();
        let at = next - Duration::from_secs(1);
        turns.again(device(1), at);
        turns.again(device(9), at);
        assert_eq!(turns.start(at), [device(1)]);
        turns.ended(device(1), false, at);
        assert_eq!(turns.failures(device(1)), 1, "the waits start over");
    }
}
