//! The questions the other devices put to this computer, each with what became of it ([`super::questions`]). In memory alone:
//! nothing of them is written on this computer nor shown there, and they are gone once Khairan quits. A question is known by
//! its name: put again, by a phone that was asleep meanwhile, it does not start again.

use super::questions::{Answer, State};
use super::stamp::DeviceId;
use std::collections::BTreeSet;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// Questions of one device that are kept.
const OF_ONE: usize = 20;
/// How long an answer waits for the device that asked.
const KEPT: Duration = Duration::from_hours(24);

/// A question of the device `from`.
struct One {
    from: DeviceId,
    id: String,
    /// How it ended. `None`: it is being answered.
    over: Option<(State, String)>,
    /// Stops who answers it.
    stop: CancellationToken,
    /// When it came, then when it was over.
    since: Instant,
}

impl One {
    fn is(&self, from: DeviceId, id: &str) -> bool {
        self.from == from && self.id == id
    }
}

/// What a question that comes is.
pub(crate) enum Taken {
    /// To be answered, until it is stopped.
    New(CancellationToken),
    /// Here already.
    Known(Answer),
    /// One more than that device may have.
    TooMany,
}

#[derive(Default)]
struct Kept {
    all: Vec<One>,
    /// How many times whoever waited was sent away.
    sent_away: u64,
}

impl Kept {
    fn find(&mut self, from: DeviceId, id: &str) -> Option<&mut One> {
        self.all.iter_mut().find(|one| one.is(from, id))
    }

    fn answer(&mut self, from: DeviceId, id: &str) -> Answer {
        let (state, text) = match self.find(from, id) {
            Some(one) => one.over.clone().unwrap_or((State::Running, String::new())),
            None => (State::Unknown, String::new()),
        };
        Answer { id: id.into(), state, text }
    }

    /// Leaves out what `keep` does not want, and stops it.
    fn retain(&mut self, keep: impl Fn(&One) -> bool) {
        self.all.retain(|one| {
            let kept = keep(one);
            if !kept {
                one.stop.cancel();
            }
            kept
        });
    }
}

/// The questions of the other devices.
#[derive(Default)]
pub(crate) struct Answering {
    kept: Mutex<Kept>,
    /// Something was over, or whoever waits is sent away.
    changed: Condvar,
}

impl Answering {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The question `id` of `from` comes. Its oldest answers leave when there are too many.
    pub(crate) fn take(&self, from: DeviceId, id: &str) -> Taken {
        let mut kept = self.kept();
        if kept.find(from, id).is_some() {
            return Taken::Known(kept.answer(from, id));
        }
        let of_one = |one: &&One| one.from == from;
        if kept.all.iter().filter(of_one).count() >= OF_ONE {
            // Each is put after those that were there.
            let oldest = kept.all.iter().filter(of_one).filter(|one| one.over.is_some()).min_by_key(|one| one.since);
            let Some(oldest) = oldest.map(|one| one.id.clone()) else { return Taken::TooMany };
            kept.retain(|one| !one.is(from, &oldest));
        }
        let stop = CancellationToken::new();
        kept.all.push(One { from, id: id.into(), over: None, stop: stop.clone(), since: Instant::now() });
        Taken::New(stop)
    }

    /// The question `id` of `from` ended as `state`, with `text`. Nobody hears of one that was stopped.
    pub(crate) fn finish(&self, from: DeviceId, id: &str, state: State, text: String) {
        if let Some(one) = self.kept().find(from, id).filter(|one| one.over.is_none()) {
            (one.over, one.since) = (Some((state, text)), Instant::now());
        }
        self.changed.notify_all();
    }

    /// What became of the question `id` of `from`: once it is over, or after `at_most`.
    pub(crate) fn wait(&self, from: DeviceId, id: &str, at_most: Duration) -> Answer {
        let kept = self.kept();
        let before = kept.sent_away;
        let goes_on = |kept: &mut Kept| kept.sent_away == before && kept.answer(from, id).state == State::Running;
        let (mut kept, _) = self.changed.wait_timeout_while(kept, at_most, goes_on).unwrap_or_else(|e| e.into_inner());
        kept.answer(from, id)
    }

    /// `from` has the answer to its question `id`, or wants none any more: it is stopped, and forgotten.
    pub(crate) fn over(&self, from: DeviceId, id: &str) {
        self.kept().retain(|one| !one.is(from, id));
        self.changed.notify_all();
    }

    /// Only the devices of `group` ask anything.
    pub(crate) fn keep(&self, group: &BTreeSet<DeviceId>) {
        self.kept().retain(|one| group.contains(&one.from));
        self.changed.notify_all();
    }

    /// No answer waits for ever.
    pub(crate) fn forget_the_old(&self) {
        self.forget_those_of(Instant::now());
    }

    fn forget_those_of(&self, now: Instant) {
        self.kept().retain(|one| one.over.is_none() || now.saturating_duration_since(one.since) < KEPT);
    }

    /// Whoever waits hears at once how things are: their connections are about to close.
    pub(crate) fn send_away(&self) {
        self.kept().sent_away += 1;
        self.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    const LONG: Duration = Duration::from_secs(30);

    /// A phone, and another device of the group.
    fn devices() -> (DeviceId, DeviceId) {
        (DeviceId::parse("0a1b2c3d").unwrap(), DeviceId::parse("4e5f6a7b").unwrap())
    }

    #[track_caller]
    fn taken(all: &Answering, from: DeviceId, id: &str) -> CancellationToken {
        match all.take(from, id) {
            Taken::New(stop) => stop,
            Taken::Known(answer) => panic!("known: {:?}", answer.state),
            Taken::TooMany => panic!("too many"),
        }
    }

    fn done(text: &str) -> (State, String) {
        (State::Done, text.into())
    }

    fn at_once(all: &Answering, from: DeviceId, id: &str) -> (State, String) {
        let answer = all.wait(from, id, Duration::ZERO);
        assert_eq!(answer.id, id);
        (answer.state, answer.text)
    }

    #[test]
    fn a_question_put_again_does_not_start_again() {
        let (all, (phone, other)) = (Answering::default(), devices());
        let stop = taken(&all, phone, "a");
        assert!(matches!(all.take(phone, "a"), Taken::Known(Answer { state: State::Running, .. })));
        all.finish(phone, "a", State::Done, "Lundi.".into());
        assert!(matches!(all.take(phone, "a"), Taken::Known(Answer { state: State::Done, text, .. }) if text == "Lundi."));
        // How it ended does not change.
        all.finish(phone, "a", State::Failed, String::new());
        assert_eq!(at_once(&all, phone, "a"), done("Lundi."));
        assert!(!stop.is_cancelled());
        // One device hears nothing of what another asks.
        assert_eq!(at_once(&all, other, "a").0, State::Unknown);
        taken(&all, other, "a");
        assert_eq!((at_once(&all, other, "a").0, at_once(&all, phone, "a")), (State::Running, done("Lundi.")));
    }

    #[test]
    fn whoever_waits_hears_as_soon_as_it_is_over() {
        let (all, (phone, _)) = (Answering::default(), devices());
        taken(&all, phone, "a");
        taken(&all, phone, "b");
        let start = Instant::now();
        assert_eq!(all.wait(phone, "a", Duration::from_millis(20)).state, State::Running);
        assert!(start.elapsed() >= Duration::from_millis(20));
        thread::scope(|s| {
            let waiting = s.spawn(|| all.wait(phone, "a", LONG));
            all.finish(phone, "b", State::Failed, "non".into());
            thread::sleep(Duration::from_millis(20));
            assert!(!waiting.is_finished(), "of another one");
            all.finish(phone, "a", State::Done, "Lundi.".into());
            assert!(waiting.join().unwrap().text == "Lundi.");
        });
        assert!(start.elapsed() < LONG);
    }

    #[test]
    fn what_is_not_wanted_any_more_is_stopped_and_forgotten() {
        let (all, (phone, other)) = (Answering::default(), devices());
        let (stop, elsewhere) = (taken(&all, phone, "a"), taken(&all, other, "a"));
        thread::scope(|s| {
            let waiting = s.spawn(|| all.wait(phone, "a", LONG));
            all.over(phone, "a");
            assert_eq!(waiting.join().unwrap().state, State::Unknown);
        });
        assert!(stop.is_cancelled() && !elsewhere.is_cancelled());
        all.finish(phone, "a", State::Done, "Lundi.".into());
        assert_eq!(at_once(&all, phone, "a").0, State::Unknown);
    }

    #[test]
    fn the_oldest_answers_leave_first_and_never_what_is_being_answered() {
        let (all, (phone, other)) = (Answering::default(), devices());
        for n in 0..OF_ONE {
            taken(&all, phone, &n.to_string());
        }
        assert!(matches!(all.take(phone, "more"), Taken::TooMany));
        // Not those of another device.
        taken(&all, other, "more");
        all.finish(phone, "7", State::Done, "sept".into());
        thread::sleep(Duration::from_millis(2));
        all.finish(phone, "3", State::Done, "trois".into());
        taken(&all, phone, "more");
        assert_eq!((at_once(&all, phone, "7").0, at_once(&all, phone, "3")), (State::Unknown, done("trois")));
        assert_eq!(at_once(&all, phone, "0").0, State::Running);
    }

    #[test]
    fn an_answer_waits_for_a_day_and_for_a_device_of_the_group_alone() {
        let (all, (phone, other)) = (Answering::default(), devices());
        let stop = taken(&all, phone, "long");
        taken(&all, phone, "a");
        all.finish(phone, "a", State::Done, "Lundi.".into());
        let now = Instant::now();
        all.forget_those_of(now + KEPT / 2);
        all.keep(&BTreeSet::from([phone, other]));
        assert_eq!(at_once(&all, phone, "a"), done("Lundi."));
        all.forget_those_of(now + KEPT * 2);
        assert_eq!((at_once(&all, phone, "a").0, at_once(&all, phone, "long").0), (State::Unknown, State::Running));
        assert!(!stop.is_cancelled());
        all.keep(&BTreeSet::from([other]));
        assert!(stop.is_cancelled());
        assert_eq!(at_once(&all, phone, "long").0, State::Unknown);
    }

    #[test]
    fn whoever_waits_is_sent_away_and_may_come_back() {
        let (all, (phone, _)) = (Answering::default(), devices());
        let stop = taken(&all, phone, "a");
        thread::scope(|s| {
            let waiting = s.spawn(|| all.wait(phone, "a", LONG));
            while !waiting.is_finished() {
                all.send_away();
                thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(waiting.join().unwrap().state, State::Running);
        });
        assert!(!stop.is_cancelled());
        all.finish(phone, "a", State::Done, "Lundi.".into());
        assert_eq!(at_once(&all, phone, "a"), done("Lundi."));
    }
}
