//! What the linked computers listen to, as a phone shows it while its app is open (`docs/contracts.md` §10, What a computer
//! listens to). Each computer is followed on a connection of its own, where it answers as soon as something changes: see
//! [`listening`], the other end. What it said last is kept in memory only, and stays while the phone sleeps. Once something is
//! asked about a meeting elsewhere, that one is written, and waits here with it ([`elsewhere`]).
//!
//! [`listening`]: super::listening
//! [`elsewhere`]: crate::db::device_sync::Elsewhere

use super::phone::go_away;
use super::status::since;
use super::turns::Rhythm;
use super::{CoreEngine, Service, is_unreachable};
use crate::core::{Core, DeviceKind, Inner};
use crate::db::device_sync::{Elsewhere, Shown};
use crate::db::{Db, utc_rfc3339};
use crate::device_sync::direct::{self, Peer};
use crate::device_sync::exchange::Engine;
use crate::device_sync::identity::Identity;
use crate::device_sync::listening::Listening;
use crate::device_sync::stamp::DeviceId;
use crate::inbound::device_sync::listening::MAX_ABOUT;
use crate::model::{DeviceSyncElsewhere, DeviceSyncElsewhereState, Request};
use anyhow::{Context, Result, anyhow};
use jiff::{SignedDuration, Timestamp};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::time::Instant;

/// Of the meetings that a computer listened to and is done with, only the last ones are kept in mind.
const OVER: usize = 5;
/// A computer says to the second how long ago a meeting started, and that takes a moment to come: less than this is no other start.
const SAME_START: Duration = Duration::from_secs(3);

/// The computers to follow, and where the connection with each is.
#[derive(Default)]
pub(super) struct Follows(BTreeMap<DeviceId, Follow>);

#[derive(Default)]
struct Follow {
    /// Cuts the connection. `None`: there is none.
    way: Option<Arc<AtomicBool>>,
    /// Since when the computer speaks on it.
    spoke: Option<Instant>,
    /// It spoke on the last one before, that was cut: it may be gone.
    is_lost: bool,
    /// How many connections in a row led nowhere.
    failures: usize,
    /// When to go to it again. `None`: at once.
    next: Option<Instant>,
    /// It does not say what it listens to.
    is_mute: bool,
}

/// One that is followed no longer, or followed on another connection, is cut.
impl Drop for Follow {
    fn drop(&mut self) {
        if let Some(way) = &self.way {
            way.store(true, Ordering::SeqCst);
        }
    }
}

impl Follows {
    /// The computers to follow are those of `computers` from now on: a new one is gone to at once.
    pub(super) fn keep(&mut self, computers: &BTreeSet<DeviceId>) {
        self.0.retain(|id, _| computers.contains(id));
        for id in computers {
            self.0.entry(*id).or_default();
        }
    }

    /// Each is followed on a new connection, whatever failed before: the one it has may lead nowhere by now.
    pub(super) fn at_once(&mut self) {
        self.0.values_mut().for_each(|follow| *follow = Follow::default());
    }

    /// The computer `id` answers. Whether it was to be gone to later only.
    pub(super) fn reached(&mut self, id: DeviceId) -> bool {
        let Some(follow) = self.0.get_mut(&id).filter(|follow| !follow.is_mute) else { return false };
        follow.failures = 0;
        follow.next.take().is_some()
    }

    /// Those to go to at `t`, each with what cuts its connection: it has one from then on.
    fn start(&mut self, t: Instant) -> Vec<(DeviceId, Arc<AtomicBool>)> {
        let is_due = |follow: &Follow| follow.way.is_none() && follow.next.is_none_or(|next| next <= t);
        let due = self.0.iter_mut().filter(|(_, follow)| is_due(follow));
        due.map(|(id, follow)| (*id, follow.way.insert(Arc::default()).clone())).collect()
    }

    /// When one is to be gone to again, after `t`: those that were due by then have a connection, or wait for the next round.
    pub(super) fn next(&self, t: Instant) -> Option<Instant> {
        self.0.values().filter(|follow| follow.way.is_none()).filter_map(|follow| follow.next).filter(|next| *next > t).min()
    }

    /// What cuts the connection on which `id` is followed.
    #[cfg(test)]
    pub(super) fn way(&self, id: DeviceId) -> Option<Arc<AtomicBool>> {
        self.0.get(&id)?.way.clone()
    }

    /// Whether `id` spoke on the connection it has.
    #[cfg(test)]
    pub(super) fn is_heard(&self, id: DeviceId) -> bool {
        self.0.get(&id).is_some_and(|follow| follow.spoke.is_some())
    }

    /// Where the connection that `way` cuts is, as long as `id` is followed on that one.
    fn on(&mut self, id: DeviceId, way: &Arc<AtomicBool>) -> Option<&mut Follow> {
        self.0.get_mut(&id).filter(|follow| follow.way.as_ref().is_some_and(|own| Arc::ptr_eq(own, way)))
    }
}

impl Follow {
    fn speaks(&mut self, t: Instant) {
        self.spoke.get_or_insert(t);
        (self.is_lost, self.failures) = (false, 0);
    }

    /// Its connection is over at `t`; `went`: whether the computer says what it listens to. One that `listened` to something may
    /// well be what the user is looking at. Whether it is gone: it spoke a moment ago, and nobody answers there any more.
    fn is_over(&mut self, went: &Result<bool>, listened: bool, rhythm: &Rhythm, t: Instant) -> bool {
        let spoke = self.spoke.take();
        let is_gone = self.is_lost && is_unreachable(went);
        self.way = None;
        self.is_lost |= spoke.is_some();
        self.is_mute = matches!(went, Ok(false));
        self.next = if spoke.is_some_and(|since| t - since >= rhythm.wait(0)) {
            // The connection was cut: another one will do.
            None
        } else if self.is_mute {
            Some(t + rhythm.wait(usize::MAX))
        } else {
            let failures = self.failures;
            self.failures += 1;
            Some(t + rhythm.wait(if listened { failures.min(1) } else { failures }))
        };
        is_gone
    }
}

/// What each computer said last of what it listens to.
#[derive(Clone, Default)]
pub(super) struct Heard(BTreeMap<DeviceId, Word>);

#[derive(Clone, Default)]
struct Word {
    /// When it was said. `None`: that computer was not heard since the app opened.
    at: Option<Timestamp>,
    /// The meeting it listened to then, and whether it was paused.
    listened: Option<(Elsewhere, bool)>,
    /// Those it listened to before, the last one last.
    over: Vec<Elsewhere>,
}

impl Heard {
    /// Only what the devices of `group` said is kept.
    pub(super) fn keep(&mut self, group: &BTreeSet<DeviceId>) {
        self.0.retain(|id, _| group.contains(id));
    }

    /// What was asked about before the app was closed: one that comes from then on is known to be here.
    pub(super) fn recall(&mut self, kept: Vec<Elsewhere>) {
        for meeting in kept {
            if self.all().all(|m| m.uid != meeting.uid) {
                self.0.entry(meeting.device).or_default().over.push(meeting);
            }
        }
    }

    /// The computer `from` says at `at` what it listens to.
    fn take_in(&mut self, from: DeviceId, said: Listening, at: Timestamp) {
        let (last, mut over) = self.0.remove(&from).map(|word| (word.listened, word.over)).unwrap_or_default();
        over.extend(last.map(|(meeting, _)| meeting));
        let listened = said.meeting.map(|m| {
            // The user may have it listen again to one that was over.
            let before = over.iter().position(|o| o.uid == m.uid).map(|n| over.remove(n));
            let started_at = start(before, m.seconds, at);
            (Elsewhere { uid: m.uid, device: from, title: m.title, project: m.project, app: m.app, started_at }, m.paused)
        });
        over.retain(|o| !said.gone.contains(&o.uid));
        over.drain(..over.len().saturating_sub(OVER));
        self.0.insert(from, Word { at: Some(at), listened, over });
    }

    /// What every computer said was `ago` earlier.
    #[cfg(test)]
    pub(super) fn was_heard_before(&mut self, ago: SignedDuration) {
        for word in self.0.values_mut() {
            word.at = word.at.map(|at| at - ago);
        }
    }

    /// The name of the meeting that the computer `id` listens to, as far as is known.
    pub(super) fn listened(&self, id: DeviceId) -> Option<&str> {
        self.0.get(&id)?.listened.as_ref().map(|(meeting, _)| meeting.uid.as_str())
    }

    /// All the meetings that were heard of, those that a computer listens to first.
    fn all(&self) -> impl Iterator<Item = &Elsewhere> {
        let listened = self.0.values().filter_map(|word| word.listened.as_ref().map(|(meeting, _)| meeting));
        listened.chain(self.0.values().flat_map(|word| &word.over))
    }

    /// Where `meeting` is, and when its computer was last heard, for one that is away. `is_here`: it came. `holds`: whether what
    /// was said at a given time still does.
    fn state(
        &self,
        meeting: &Elsewhere,
        is_here: bool,
        holds: impl Fn(Timestamp) -> bool,
    ) -> (DeviceSyncElsewhereState, Option<Timestamp>) {
        use DeviceSyncElsewhereState::{Away, Listening, Over, Paused};
        let word = self.0.get(&meeting.device);
        let at = word.and_then(|word| word.at);
        match word.and_then(|word| word.listened.as_ref()).filter(|(m, _)| m.uid == meeting.uid) {
            Some(_) if !at.is_some_and(holds) => (Away, at),
            Some((_, true)) => (Paused, None),
            Some((_, false)) => (Listening, None),
            None if is_here || at.is_some() => (Over, None),
            None => (Away, None),
        }
    }
}

/// When a meeting that started `seconds` before `at` did, by the clock of this phone: as it was understood `before`, unless one of
/// the two clocks was moved since.
fn start(before: Option<Elsewhere>, seconds: u32, at: Timestamp) -> String {
    let started = at.checked_sub(SignedDuration::from_secs(seconds.into())).unwrap_or(at);
    let is_same = |before: &String| {
        khairan_protocol::parse_rfc3339(before).is_some_and(|t| t.timestamp().duration_since(started).unsigned_abs() < SAME_START)
    };
    before.map(|m| m.started_at).filter(is_same).unwrap_or_else(|| utc_rfc3339(started))
}

impl Core {
    /// Puts the question `text` about a meeting that a linked computer listens to, or that is over there and not here yet:
    /// `meeting` is what the group calls it ([`DeviceSyncElsewhere::meeting`]). As [`Core::device_sync_ask`], but for that computer
    /// alone, that answers from what it has.
    ///
    /// # Errors
    ///
    /// As [`Core::device_sync_ask`], and once that meeting will not come.
    pub fn device_sync_ask_elsewhere(&self, meeting: &str, text: &str) -> Result<Request> {
        let heard = self.inner.device_sync.now().heard.all().find(|m| m.uid == meeting).cloned();
        let about = match heard {
            Some(about) => about,
            // Its computer was not heard since the app opened.
            None => self.inner.db.sync_elsewhere()?.into_iter().find(|m| m.uid == meeting).context("réunion introuvable")?,
        };
        self.ask_a_computer(|db| db.sync_ask_elsewhere(&about, text))
    }

    /// What was asked about the meeting that the group calls `meeting`, the oldest first, wherever that one is.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn device_sync_asked_elsewhere(&self, meeting: &str) -> Result<Vec<Request>> {
        let db = &self.inner.db;
        let mut asked = db.requests_elsewhere(meeting)?;
        // Read last: it goes from there to here.
        if asked.is_empty()
            && let (Some(here), _) = db.sync_asked_about(Some(meeting), None)?
        {
            asked = db.requests(&here)?;
        }
        Ok(asked.into_iter().map(|r| self.inner.localized_request(r)).collect())
    }

    /// The questions put about the meetings that only a computer has, each with what the group calls that meeting. Those about one of
    /// a project that is confidential here are left out.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn device_sync_questions_elsewhere(&self) -> Result<BTreeMap<String, String>> {
        let db = &self.inner.db;
        let mut all = BTreeMap::new();
        for Shown { meeting, here, .. } in db.sync_shown_elsewhere(Vec::new())? {
            if here.is_none() {
                all.extend(db.requests_elsewhere(&meeting.uid)?.into_iter().map(|asked| (asked.id, meeting.uid.clone())));
            }
        }
        Ok(all)
    }

    /// What the group calls the meeting `meeting` of this device ([`DeviceSyncElsewhere::meeting`]). `None`: no other device was told of
    /// it, and none sent it.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn device_sync_name_of(&self, meeting: &str) -> Result<Option<String>> {
        Ok(self.inner.db.sync_told_names(meeting, None)?.0)
    }
}

impl Service {
    /// Goes to the computers that are to be followed and are not. On a phone only: a computer shows nothing of it.
    pub(super) fn go_follow(&self, inner: &Arc<Inner>) {
        if inner.device != DeviceKind::Phone {
            return;
        }
        for way in self.ways(inner) {
            let gone = way.clone();
            if !go_away(inner, move || gone.go()) {
                self.is_followed_no_more(&way, &Err(anyhow!("échange interrompu")));
            }
        }
    }

    /// A connection to each of the computers to go to now.
    fn ways(&self, inner: &Arc<Inner>) -> Vec<Arc<Way>> {
        let mut now = self.now();
        let Some((identity, engine)) = now.open.as_ref().map(|open| (open.identity.clone(), open.engine.clone())) else {
            return Vec::new();
        };
        let due = now.follows.start(Instant::now());
        let way = |(id, cut)| {
            let peer = now.peers.get(&id)?.clone();
            Some(Arc::new(Way { inner: inner.clone(), identity: identity.clone(), engine: engine.clone(), cut, peer }))
        };
        due.into_iter().filter_map(way).collect()
    }

    /// `way` is over; `went`: whether its computer says what it listens to.
    fn is_followed_no_more(&self, way: &Way, went: &Result<bool>) {
        let id = way.peer.id;
        let Some(mut now) = self.current(&way.engine) else { return };
        let listened = now.heard.listened(id).is_some();
        let Some(follow) = now.follows.on(id, &way.cut) else { return };
        if follow.is_over(went, listened, &self.rhythm, Instant::now()) {
            now.turns.gave_no_answer(id, true);
        }
        drop(now);
        self.wake.notify_one();
    }

    /// The meetings elsewhere, as this phone shows them.
    pub(super) fn elsewhere(&self, db: &Db) -> Result<Vec<DeviceSyncElsewhere>> {
        let (heard, there) = {
            let now = self.now();
            // While it sleeps, and until it is back, this phone knows nothing more.
            let is_there = |id: &DeviceId| now.open.is_none() || (now.peers.contains_key(id) && !now.turns.is_silent(*id));
            (now.heard.clone(), now.heard.0.keys().copied().filter(is_there).collect::<BTreeSet<_>>())
        };
        let shown = |Shown { meeting, project, asked, here }| {
            let holds = |at| there.contains(&meeting.device) && since(at) < self.rhythm.out_of_reach;
            let (state, heard_at) = heard.state(&meeting, here.is_some(), holds);
            DeviceSyncElsewhere {
                meeting: meeting.uid,
                device: meeting.device.to_string(),
                title: meeting.title,
                project_id: project,
                call_app: meeting.app,
                started_at: meeting.started_at,
                state,
                heard_at: heard_at.map(utc_rfc3339),
                asked,
                here,
            }
        };
        Ok(in_order(db.sync_shown_elsewhere(heard.all().cloned().collect())?.into_iter().map(shown).collect()))
    }
}

/// What goes on comes first, then what is not known to, then what is over; and of these, the last one that started.
fn in_order(mut all: Vec<DeviceSyncElsewhere>) -> Vec<DeviceSyncElsewhere> {
    let place = |state| match state {
        DeviceSyncElsewhereState::Listening | DeviceSyncElsewhereState::Paused => 0,
        DeviceSyncElsewhereState::Away => 1,
        DeviceSyncElsewhereState::Over => 2,
    };
    all.sort_by_key(|m| (place(m.state), Reverse(m.started_at.clone())));
    all
}

/// A connection on which a computer is followed.
struct Way {
    inner: Arc<Inner>,
    identity: Arc<Identity>,
    engine: Arc<CoreEngine>,
    cut: Arc<AtomicBool>,
    peer: Peer,
}

impl Way {
    fn go(&self) {
        let went = catch_unwind(AssertUnwindSafe(|| self.follow())).unwrap_or_else(|_panic| Err(anyhow!("échange interrompu")));
        if let Err(e) = &went {
            tracing::debug!("device sync: what {} listens to is followed no longer: {e:#}", self.peer.id);
        }
        self.inner.device_sync.is_followed_no_more(self, &went);
    }

    /// Until the connection is cut, or another one takes its place. Whether that computer says what it listens to.
    fn follow(&self) -> Result<bool> {
        let engine: Arc<dyn Engine> = self.engine.clone();
        let following = direct::follow(&self.identity, &self.peer, &engine, self.cut.clone())?;
        self.inner.device_sync.reaches(&self.engine, self.peer.id);
        let Some(mut following) = following else { return Ok(false) };
        while self.takes_in(following.next(self.about()?)?)? {}
        Ok(true)
    }

    /// The meetings of that computer that are shown here: it says which of them will not come.
    fn about(&self) -> Result<Vec<String>> {
        let of = |m: &&Elsewhere| m.device == self.peer.id;
        let mut about: BTreeSet<String> = self.inner.device_sync.now().heard.all().filter(of).map(|m| m.uid.clone()).collect();
        about.extend(self.inner.db.sync_elsewhere()?.iter().filter(of).map(|m| m.uid.clone()));
        Ok(about.into_iter().take(MAX_ABOUT).collect())
    }

    /// The computer says something. Whether it is still followed on this connection.
    fn takes_in(&self, said: Listening) -> Result<bool> {
        let (inner, service, id) = (&self.inner, &self.inner.device_sync, self.peer.id);
        inner.db.sync_heard(id, &said)?;
        {
            let Some(mut now) = service.current(&self.engine) else { return Ok(false) };
            let Some(follow) = now.follows.on(id, &self.cut) else { return Ok(false) };
            follow.speaks(Instant::now());
            now.heard.take_in(id, said, Timestamp::now());
        }
        service.publish(inner);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Now;
    use super::super::answers_tests;
    use super::super::tests::{Computer, LONG, RHYTHM, until};
    use super::*;
    use crate::device_sync::direct::DirectError;
    use crate::device_sync::listening::Listened;

    fn device(n: u32) -> DeviceId {
        DeviceId::parse(&format!("{n:08x}")).unwrap()
    }

    /// The only one followed, that is `n`, and what cuts its connection.
    fn followed(follows: &mut Follows, n: u32, t: Instant) -> Option<Arc<AtomicBool>> {
        let mut due = follows.start(t);
        assert!(due.len() <= 1 && due.iter().all(|(id, _)| *id == device(n)));
        due.pop().map(|(_, way)| way)
    }

    fn is_cut(way: &Arc<AtomicBool>) -> bool {
        way.load(Ordering::SeqCst)
    }

    fn unreachable() -> Result<bool> {
        Err(DirectError::Unreachable.into())
    }

    #[test]
    fn a_computer_is_followed_on_one_connection_at_a_time() {
        let (mut follows, t) = (Follows::default(), Instant::now());
        assert!(followed(&mut follows, 1, t).is_none());
        follows.keep(&[device(1)].into());
        let first = followed(&mut follows, 1, t).unwrap();
        follows.keep(&[device(1)].into());
        assert!(followed(&mut follows, 1, t).is_none() && !is_cut(&first));
        assert!(follows.on(device(1), &first).is_some());

        // Somewhere else: another one takes its place.
        follows.at_once();
        assert!(is_cut(&first) && follows.on(device(1), &first).is_none());
        let second = followed(&mut follows, 1, t).unwrap();
        assert!(!is_cut(&second) && follows.on(device(1), &second).is_some());

        // Out of the group, or its version changed.
        follows.keep(&BTreeSet::new());
        assert!(is_cut(&second));
        follows.keep(&[device(1)].into());
        let third = followed(&mut follows, 1, t).unwrap();
        drop(follows);
        assert!(is_cut(&third));
    }

    /// How long this phone waits after each of seven tries in a row that end as `go` says.
    fn waits(follows: &mut Follows, listened: bool, go: impl Fn() -> Result<bool>) -> Vec<u64> {
        let (rhythm, mut t) = (Rhythm::default(), Instant::now());
        let mut waits = Vec::new();
        for _ in 0..7 {
            let way = followed(follows, 1, t).unwrap();
            assert!(!follows.on(device(1), &way).unwrap().is_over(&go(), listened, &rhythm, t), "it never spoke");
            let next = follows.0[&device(1)].next.unwrap();
            assert!(followed(follows, 1, next - Duration::from_millis(1)).is_none());
            waits.push((next - t).as_secs());
            t = next;
        }
        waits
    }

    #[test]
    fn one_that_does_not_answer_is_gone_to_less_and_less_often() {
        let mut follows = Follows::default();
        follows.keep(&[device(1)].into());
        assert_eq!(waits(&mut follows, false, unreachable), [5, 15, 30, 60, 120, 300, 300]);
        // It answers something else: at once, then from the start.
        assert!(follows.reached(device(1)) && !follows.reached(device(1)) && !follows.reached(device(2)));
        // The user may be looking at what it listens to.
        assert_eq!(waits(&mut follows, true, || Err(anyhow!("la connexion a été coupée"))), [5, 15, 15, 15, 15, 15, 15]);
        follows.at_once();
        // One that does not say what it listens to does not say it any sooner because it is there.
        assert_eq!(waits(&mut follows, true, || Ok(false)), [300; 7]);
        assert!(!follows.reached(device(1)) && followed(&mut follows, 1, Instant::now()).is_none());
        follows.at_once();
        assert!(followed(&mut follows, 1, Instant::now()).is_some());
    }

    #[test]
    fn one_that_spoke_a_moment_ago_and_answers_no_more_is_gone() {
        let (mut follows, rhythm, start) = (Follows::default(), Rhythm::default(), Instant::now());
        follows.keep(&[device(1)].into());
        let mut over = |t: Instant, spoke: Option<Instant>, went: Result<bool>| {
            let way = followed(&mut follows, 1, t).unwrap();
            let follow = follows.on(device(1), &way).unwrap();
            if let Some(at) = spoke {
                follow.speaks(at);
                follow.speaks(t);
            }
            let is_gone = follow.is_over(&went, true, &rhythm, t);
            (is_gone, follow.next.map(|next| (next - t).as_secs()))
        };
        let after = |s: u64| start + Duration::from_secs(s);
        // It spoke for a minute: gone to again at once, and only then is it known to be gone.
        assert_eq!(over(after(60), Some(start), Err(anyhow!("la connexion a été coupée"))), (false, None));
        assert_eq!(over(after(60), None, unreachable()), (true, Some(5)));
        assert_eq!(over(after(65), None, unreachable()), (true, Some(15)));
        // Somebody answers there, and hangs up.
        assert_eq!(over(after(80), None, Err(anyhow!("la connexion a été coupée"))), (false, Some(15)));
        // One that hangs up as soon as it spoke is not gone to without end.
        assert_eq!(over(after(95), Some(after(95)), Err(anyhow!("la connexion a été coupée"))), (false, Some(5)));
        assert_eq!(over(after(100), Some(after(99)), Err(anyhow!("la connexion a été coupée"))), (false, Some(5)));
    }

    #[test]
    fn one_that_answers_a_question_is_followed_at_once_and_all_are_anew_when_the_phone_is_back() {
        let (mut now, t) = (Now::default(), Instant::now());
        now.follows.keep(&[device(1)].into());
        let way = followed(&mut now.follows, 1, t).unwrap();
        assert!(!now.follows.on(device(1), &way).unwrap().is_over(&unreachable(), false, &Rhythm::default(), t));
        assert!(followed(&mut now.follows, 1, t).is_none() && now.reached(device(1)));
        let way = followed(&mut now.follows, 1, t).unwrap();
        assert!(!now.reached(device(1)) && !is_cut(&way));
        // It slept: that connection may lead nowhere by now.
        now.at_once();
        assert!(is_cut(&way) && followed(&mut now.follows, 1, t).is_some());
    }

    /// One that hung up as soon as it had spoken, say: the user may be looking at what it listened to.
    #[test]
    fn the_phone_does_not_wait_for_its_next_round_to_go_to_one_again() {
        let (computer, phone, _agent) = answers_tests::linked_to(Computer::phone_with(Rhythm { look: LONG, ..RHYTHM }));
        let (inner, id, next) = (&phone.core.inner, answers_tests::device(&computer), Instant::now() + LONG / 2);
        until("the next round is then", || {
            {
                let mut now = inner.device_sync.now();
                now.follows.at_once();
                now.follows.0.get_mut(&id).unwrap().next = Some(next);
            }
            // As long as they exchange, one that goes well sends the phone there at once.
            inner.device_sync.round(inner, false) == Some(next)
        });
    }

    fn at(clock: &str) -> Timestamp {
        format!("2026-12-01T{clock}Z").parse().unwrap()
    }

    /// The computer listens to the meeting `uid` for `seconds` by then.
    fn listens(uid: &str, seconds: u32) -> Listening {
        let meeting = Listened { uid: uid.into(), title: format!("Point {uid}"), seconds, ..Listened::default() };
        Listening { meeting: Some(meeting), gone: Vec::new() }
    }

    /// The meetings heard of, and where each is.
    fn all(heard: &Heard, is_there: bool) -> Vec<(&str, DeviceSyncElsewhereState)> {
        heard.all().map(|m| (m.uid.as_str(), heard.state(m, false, |_| is_there).0)).collect()
    }

    #[test]
    fn a_meeting_is_over_once_its_computer_listens_to_it_no_longer() {
        use DeviceSyncElsewhereState::{Away, Listening as Listens, Over, Paused};
        let (mut heard, mac) = (Heard::default(), device(1));
        heard.take_in(mac, Listening::default(), at("09:00:00"));
        assert!(all(&heard, true).is_empty() && heard.listened(mac).is_none());
        heard.take_in(mac, listens("a", 10), at("09:00:10"));
        assert_eq!((all(&heard, true), heard.listened(mac)), (vec![("a", Listens)], Some("a")));
        // Whether it goes on is not known, and since when is.
        assert_eq!(all(&heard, false), [("a", Away)]);
        let a = heard.all().next().unwrap().clone();
        assert_eq!((heard.state(&a, false, |_| false).1, heard.state(&a, false, |_| true).1), (Some(at("09:00:10")), None));

        let mut paused = listens("a", 20);
        paused.meeting.as_mut().unwrap().paused = true;
        heard.take_in(mac, paused, at("09:00:20"));
        assert_eq!(all(&heard, true), [("a", Paused)]);

        heard.take_in(mac, listens("b", 0), at("09:01:00"));
        heard.take_in(device(2), listens("c", 0), at("09:01:00"));
        assert_eq!(all(&heard, true), [("b", Listens), ("c", Listens), ("a", Over)]);
        heard.take_in(mac, Listening::default(), at("09:02:00"));
        assert_eq!(all(&heard, false), [("c", Away), ("a", Over), ("b", Over)]);
        // Listened to again.
        heard.take_in(mac, listens("a", 240), at("09:04:00"));
        assert_eq!(all(&heard, true), [("a", Listens), ("c", Listens), ("b", Over)]);
        // Neither will come: they are not spoken of any more.
        heard.take_in(mac, Listening { meeting: None, gone: vec!["a".into(), "b".into()] }, at("09:05:00"));
        assert_eq!(all(&heard, true), [("c", Listens)]);
        heard.keep(&[mac].into());
        assert!(all(&heard, true).is_empty());
    }

    #[test]
    fn what_goes_on_comes_first_and_the_last_one_that_started_before_the_others() {
        use DeviceSyncElsewhereState::{Away, Listening as Listens, Over, Paused};
        let shown = [("a", Over, 50), ("b", Away, 40), ("c", Listens, 10), ("d", Paused, 20), ("e", Over, 55), ("f", Away, 45)];
        let shown = shown.map(|(meeting, state, minute)| DeviceSyncElsewhere {
            meeting: meeting.into(),
            device: device(1).to_string(),
            title: String::new(),
            project_id: None,
            call_app: None,
            started_at: utc_rfc3339(at(&format!("09:{minute}:00"))),
            state,
            heard_at: None,
            asked: 0,
            here: None,
        });
        let order: String = in_order(shown.into()).into_iter().map(|m| m.meeting).collect();
        assert_eq!(order, "dcfbea");
    }

    /// The app was closed since: what was asked is written here, and nothing else is.
    #[test]
    fn a_meeting_that_was_asked_about_is_away_until_its_computer_speaks_or_it_comes() {
        use DeviceSyncElsewhereState::{Away, Listening as Listens, Over};
        let mut heard = Heard::default();
        heard.take_in(device(1), listens("a", 10), at("09:00:10"));
        let a = heard.all().next().unwrap().clone();
        let mut heard = Heard::default();
        heard.recall(vec![a.clone(), a.clone()]);
        assert_eq!(all(&heard, true), [("a", Away)]);
        assert_eq!((heard.state(&a, false, |_| true).1, heard.state(&a, true, |_| true).0), (None, Over));
        // Not known to be there any more, and listened to again.
        heard.take_in(device(1), listens("a", 70), at("09:01:10"));
        heard.recall(vec![a.clone()]);
        assert_eq!(all(&heard, true), [("a", Listens)]);
        assert_eq!((heard.state(&a, true, |_| true).0, heard.state(&a, true, |_| false).0), (Listens, Away));
        let mut heard = Heard::default();
        heard.recall(vec![a.clone()]);
        heard.take_in(device(1), Listening::default(), at("09:01:10"));
        assert_eq!(all(&heard, true), [("a", Over)]);
        // One that is not in mind any more, and is still written.
        assert_eq!(Heard::default().state(&a, false, |_| true), (Away, None));
    }

    #[test]
    fn only_the_last_meetings_that_are_over_are_kept_in_mind() {
        let mut heard = Heard::default();
        for uid in ["a", "b", "c", "d", "e", "f", "g"] {
            heard.take_in(device(1), listens(uid, 0), at("09:00:00"));
        }
        assert_eq!(heard.all().map(|m| m.uid.as_str()).collect::<Vec<_>>(), ["g", "b", "c", "d", "e", "f"]);
    }

    #[test]
    fn a_meeting_started_when_it_was_first_said_to_unless_a_clock_was_moved() {
        let mut heard = Heard::default();
        let mut started = |seconds: u32, clock: &str| {
            heard.take_in(device(1), listens("a", seconds), at(clock));
            heard.all().next().unwrap().started_at.clone()
        };
        assert_eq!(started(600, "09:10:00.9"), "2026-12-01T09:00:00Z");
        // It counts whole seconds, and what it says takes a moment to come.
        assert_eq!(started(618, "09:10:20.7"), "2026-12-01T09:00:00Z");
        assert_eq!(started(640, "09:10:40"), "2026-12-01T09:00:00Z");
        assert_eq!(started(660, "10:11:00"), "2026-12-01T10:00:00Z");
        assert_eq!(started(1_000, "10:11:20"), "2026-12-01T09:54:40Z");
    }
}
