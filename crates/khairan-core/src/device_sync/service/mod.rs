//! What keeps the user's devices in step while Khairan is open: the ways between them are opened and
//! closed here, each device is gone to when its time comes ([`turns`]), the online space is used when it
//! is time ([`online`], [`passes`]), a phone sleeps and wakes ([`phone`]), and the settings page is told where
//! things are ([`status`]) and says what is to change ([`commands`]). A phone puts questions to the AI of a
//! computer ([`questions`]), that answers them ([`answers`]), and follows what it listens to ([`following`], [`listening`]).
//!
//! One process does it, the one that owns the heartbeat. Everything blocks, on threads of its own;
//! [`worker`] says when. Two locks:
//!
//! - `acting`, held by whoever turns something on or off: it may wait for an exchange to end, so the
//!   threads of the exchanges and of the space never take it;
//! - `now`, what is going on: held for a moment, never while the database or a disk is asked something.

mod ais;
#[cfg(test)]
mod ais_tests;
mod answers;
#[cfg(test)]
mod answers_tests;
mod asks;
#[cfg(test)]
mod asks_tests;
mod commands;
mod folders;
#[cfg(test)]
mod folders_tests;
mod following;
#[cfg(test)]
mod following_tests;
#[cfg(test)]
mod later_tests;
mod listening;
#[cfg(test)]
mod listening_tests;
mod online;
#[cfg(test)]
mod online_tests;
#[cfg(test)]
mod pass_tests;
mod passes;
mod phone;
#[cfg(test)]
mod phone_tests;
mod questions;
#[cfg(test)]
mod questions_tests;
mod status;
#[cfg(test)]
mod tests;
mod turns;
mod worker;
#[cfg(test)]
mod wrist_tests;

pub use commands::SpaceOfOthers;
pub(crate) use commands::is_by_the_space;
pub(crate) use worker::spawn;

use super::answers::Answering;
use super::direct::{self, Address, DirectError, DirectEvent, Events, Listener, OnShow, Peer, Peers, Via};
use super::engine::Stored;
use super::exchange::{Engine, LeftOut, Progress};
use super::host::{CoreHost, as_json, peer_of};
use super::identity::Identity;
use super::later::{Ground, Later};
use super::listening::Followers;
use super::stamp::DeviceId;
use crate::core::{DeviceKind, Inner};
use crate::db::Db;
use crate::db::device_sync::KeptFolders;
use crate::db::device_sync::group::DeviceRow;
use crate::db::device_sync::space::InSpace;
use crate::model::{AskedReport, DeviceSyncAis, DeviceSyncCodeState, DeviceSyncPause, DeviceSyncStatus};
use anyhow::{Error, Result, anyhow};
use following::{Follows, Heard};
use online::Online;
use passes::Pass;
use phone::go_away;
use questions::Questions;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::{Notify, Semaphore};
use tokio::time::Instant;
use turns::{Rhythm, Turns};
use worker::Clocks;

/// Devices gone to at once.
const AT_ONCE: usize = 4;
/// A device that has just joined may be unknown to the others for that many tries.
const UNKNOWN: usize = 3;

/// What the user turned on, in `runtime`: it is about this computer, and no team shares it.
const WAYS: &str = "device_sync";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Ways {
    direct: bool,
    /// The port of the last time: the other devices know it.
    port: Option<u16>,
    /// The folder of the online space, as the user gave it.
    #[serde(skip_serializing_if = "Option::is_none")]
    space: Option<PathBuf>,
    /// Images and files come to this phone by any network, not only by one that costs nothing.
    #[serde(skip_serializing_if = "is_off")]
    any_network: bool,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "as serde calls it")]
fn is_off(on: &bool) -> bool {
    !on
}

impl Ways {
    fn load(db: &Db) -> Result<Ways> {
        Ok(match db.get_runtime(WAYS)? {
            Some((json, _)) => serde_json::from_str(&json)?,
            None => Ways::default(),
        })
    }

    fn save(&self, db: &Db) -> Result<()> {
        db.set_runtime(WAYS, &serde_json::to_string(self)?)
    }
}

/// As [`Listener::start`].
type Listen = fn(Option<u16>, Arc<Identity>, Arc<dyn Engine>, Arc<dyn Peers>, Arc<OnShow>, Events) -> Result<Listener>;

/// How far a reading is, and when the interface was last told.
type Reading = (Progress, Instant);

/// The network, as this computer has it. The tests have one of their own, that does not leave it.
#[derive(Debug, Clone, Copy)]
struct Network {
    listen: Listen,
    addresses: fn() -> Vec<Address>,
}

/// Where this computer stands, as it is stored.
enum Standing {
    /// Nothing is turned on.
    Off,
    Paused(DeviceSyncPause),
    On(Identity),
}

type CoreEngine = Stored<Arc<CoreHost>>;

/// The sync, on.
struct Open {
    identity: Arc<Identity>,
    engine: Arc<CoreEngine>,
    /// The code this computer shows.
    code: Arc<OnShow>,
    /// Whether the direct way is on.
    direct: bool,
    /// `None` when it is off, or when no port could be opened.
    listener: Option<Listener>,
    /// Set when all this closes: a question waits for its answer no longer.
    cut: Arc<AtomicBool>,
}

/// What is going on.
#[derive(Default)]
struct Now {
    open: Option<Open>,
    /// Why no port could be opened.
    error: Option<String>,
    /// This computer as the others were told of it: its name, and where it is reached.
    told: Option<(String, Vec<Address>)>,
    /// Which of its AIs read what is asked of it: likewise.
    ais: Option<DeviceSyncAis>,
    /// The devices that can be gone to.
    peers: BTreeMap<DeviceId, Peer>,
    turns: Turns,
    questions: Questions,
    follows: Follows,
    /// What the computers said of what they listen to. It stays while this phone sleeps.
    heard: Heard,
    /// Since when the others are at it with this one.
    visits: BTreeMap<DeviceId, Instant>,
    /// How far the reading of each device under way is.
    reading: BTreeMap<DeviceId, Reading>,
    /// The online space, when the user picked one.
    online: Option<Online>,
    code: Option<DeviceSyncCodeState>,
    /// This device, the last time the others were told of something new.
    seen: Option<InSpace>,
    /// What this device asks of the computers, as the interface was last told.
    asked: Vec<AskedReport>,
    /// Which of the folders linked here wait, or are kept by another device: likewise.
    kept: KeptFolders,
    /// Since when this computer is back: Khairan opened then, the sync was turned on, or the computer woke up. `None` when it
    /// has nobody to wait for: its sync is off, or paused, or it had heard from the others when it quit.
    back: Option<Instant>,
}

/// Whether `done` says that nobody answered, at any address.
fn is_unreachable<T>(done: &Result<T>) -> bool {
    done.as_ref().is_err_and(|e| DirectError::find(e) == Some(DirectError::Unreachable))
}

impl Now {
    /// Every device is tried again, and the online space, whatever failed before.
    fn at_once(&mut self) {
        let t = Instant::now();
        self.turns.everyone(t);
        self.questions.at_once();
        self.follows.at_once();
        if let Some(online) = &mut self.online {
            online.at_once(t);
        }
    }

    /// This device went to `peer`, as `done` tells. `is_awaited`: by the user.
    fn went<T>(&mut self, peer: DeviceId, done: &Result<T>, is_awaited: bool) {
        if is_unreachable(done) {
            self.turns.gave_no_answer(peer, is_awaited);
        } else {
            self.turns.answered(peer);
        }
    }

    /// The computer `id`, gone to for a question or for what it listens to, answers: it does for all the rest. Whether some of that
    /// waited for it.
    fn reached(&mut self, id: DeviceId) -> bool {
        self.questions.reached(id);
        let (is_followed, was_gone) = (self.follows.reached(id), self.turns.answered(id));
        let failed = self.turns.failures(id) > 0;
        if failed {
            self.turns.again(id, Instant::now());
        }
        is_followed || was_gone || failed
    }

    /// Who is in the group, and where, as `rows` says.
    fn meet(&mut self, rows: &[DeviceRow]) {
        let Some((me, direct)) = self.open.as_ref().map(|o| (o.identity.id(), o.direct)) else { return };
        let peers: BTreeMap<DeviceId, Peer> =
            rows.iter().filter(|d| direct && d.id != me && !d.removed).filter_map(|d| Some((d.id, peer_of(d)?))).collect();
        let t = Instant::now();
        self.turns.keep(&peers.keys().copied().collect(), t);
        for (id, peer) in &peers {
            if self.peers.get(id).is_some_and(|before| before != peer) {
                self.turns.again(*id, t);
            }
        }
        self.follows.keep(&rows.iter().filter(|d| peers.contains_key(&d.id) && d.answers()).map(|d| d.id).collect());
        self.heard.keep(&rows.iter().filter(|d| !d.removed).map(|d| d.id).collect());
        self.peers = peers;
        // What the others hold of this computer is its own to say.
        let row = rows.iter().find(|d| d.id == me);
        let port = self.open.as_ref().and_then(|o| o.listener.as_ref()).map(Listener::port);
        let said = |(name, addresses): &(String, Vec<Address>)| {
            row.is_some_and(|d| d.name == *name && d.port == port && as_json(addresses).is_ok_and(|a| a == d.addresses))
        };
        self.told = self.told.take().filter(said);
        self.ais = self.ais.take().filter(|ais| row.and_then(DeviceRow::ais).as_ref() == Some(ais));
    }

    /// Whether all that the others had to say at `since` is here, by one way or the other.
    fn has_heard_everyone(&self, since: Instant) -> bool {
        let is_read = self.online.as_ref().is_none_or(|online| online.passes.has_heard(since));
        let writes_there = |id: &DeviceId| self.online.as_ref().is_some_and(|online| online.there.contains(id));
        self.open.is_some() && is_read && self.turns.unheard(since).all(|id| writes_there(&id))
    }
}

/// What the user reads of `e`, when it lasts until someone does something about it.
fn reason(e: &Error) -> Option<String> {
    if e.chain().any(|cause| cause.is::<LeftOut>()) {
        return Some(e.to_string());
    }
    e.chain().any(|cause| cause.is::<rusqlite::Error>()).then(|| "Khairan n'a pas pu lire ou écrire ses données.".into())
}

/// The sync of a process.
pub(crate) struct Service {
    /// The data folder.
    dir: PathBuf,
    rhythm: Rhythm,
    network: Network,
    /// Held for as long as this computer asks another one to let it in: once at a time.
    joining: Mutex<()>,
    acting: Mutex<()>,
    now: Mutex<Now>,
    /// Told each time an exchange ends.
    ended: Condvar,
    /// The state the interface has.
    shown: Mutex<Option<DeviceSyncStatus>>,
    /// A command is at it: it tells the state itself, once over.
    quiet: AtomicUsize,
    /// What is stored changed: what is open may not be what is to be.
    look_again: AtomicBool,
    clocks: Mutex<Clocks>,
    /// The app is frozen, or is about to be: nothing is opened. Never so on a computer.
    asleep: AtomicBool,
    /// The threads that went to other devices and are not back.
    gone: AtomicUsize,
    /// What the system calls this phone, as the app said.
    name: Mutex<Option<String>>,
    /// How long the first connection of all is tried again: [`Core::device_sync_waits_for_an_answer`].
    question: Mutex<Duration>,
    /// When images and files come, on a phone.
    later: Option<Arc<Later>>,
    /// Held while a question is put, until the interface has it: it leaves after that.
    putting: Mutex<()>,
    /// The questions of the other devices, on a computer.
    answering: Answering,
    /// Those that follow what it listens to.
    followers: Followers,
    /// Those answered at once.
    at_once: Semaphore,
    /// Where they are answered.
    runtime: OnceLock<Handle>,
    wake: Arc<Notify>,
}

impl std::fmt::Debug for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Service").finish_non_exhaustive()
    }
}

impl Service {
    /// The sync of the data folder `dir`, on a device of this kind; `ground`: see [`crate::core::CoreOptions::ground`].
    pub(crate) fn new(dir: PathBuf, device: DeviceKind, ground: Option<Ground>) -> Service {
        Self::with(dir, Rhythm::of(device), Network { listen: Listener::start, addresses: direct::local_addresses }, ground)
    }

    fn with(dir: PathBuf, rhythm: Rhythm, network: Network, ground: Option<Ground>) -> Service {
        let wake = Arc::new(Notify::new());
        // The interface hears of those that came at the next round.
        let came = wake.clone();
        let later = ground.map(|ground| Arc::new(Later::new(ground, rhythm.contents, move || came.notify_one())));
        Service {
            dir,
            rhythm,
            network,
            joining: Mutex::default(),
            acting: Mutex::default(),
            // Whether the sync is on is not known yet.
            now: Mutex::new(Now { turns: Turns::new(rhythm), back: Some(Instant::now()), ..Now::default() }),
            ended: Condvar::new(),
            shown: Mutex::default(),
            quiet: AtomicUsize::new(0),
            look_again: AtomicBool::new(true),
            clocks: Mutex::new(Clocks::new()),
            asleep: AtomicBool::new(false),
            gone: AtomicUsize::new(0),
            name: Mutex::default(),
            question: Mutex::default(),
            later,
            putting: Mutex::default(),
            answering: Answering::default(),
            followers: Followers::default(),
            at_once: Semaphore::new(answers::AT_ONCE),
            runtime: OnceLock::new(),
            wake,
        }
    }

    fn act(&self) -> MutexGuard<'_, ()> {
        self.acting.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_open(&self) -> bool {
        self.now().open.is_some()
    }

    /// This process is about to be the one that syncs: it is back, as far as the others go.
    pub(crate) fn takes_over(&self) {
        self.now().back = Some(Instant::now());
    }

    /// The devices of the group changed, or which process is the one that syncs.
    pub(crate) fn group_changed(&self) {
        self.look_again.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// Whether what the others did while this computer was away may still be to come: it has not heard from each of them
    /// since it is back. Not for long: some may be away in their turn.
    pub(crate) fn is_catching_up(&self) -> bool {
        self.look_at_the_clock();
        let now = self.now();
        now.back.is_some_and(|back| back.elapsed() < self.rhythm.patience && !now.has_heard_everyone(back))
    }

    /// The computer may have slept: it may be somewhere else since, and so may the others.
    fn look_at_the_clock(&self) {
        if self.clocks.lock().unwrap_or_else(|e| e.into_inner()).slept() {
            let mut now = self.now();
            now.at_once();
            now.back = now.back.map(|_| Instant::now());
            self.wake.notify_one();
        }
    }

    /// Something the other devices are to hear of at once was written.
    pub(crate) fn look_now(&self) {
        self.wake.notify_one();
    }

    /// The device `id` has just come to this one.
    pub(super) fn visited(&self, id: DeviceId) {
        self.now().visits.insert(id, Instant::now());
        self.wake.notify_one();
    }

    fn standing(&self, db: &Db) -> Result<Standing> {
        let Some(state) = db.device_sync_state()? else { return Ok(Standing::Off) };
        let identity = Identity::load(&self.dir).unwrap_or_else(|e| {
            tracing::error!("device sync: {e:#}");
            None
        });
        let same = |i: &Identity| !i.is_foreign() && i.id() == state.device && i.group().is_some_and(|g| g.id == state.group);
        let Some(identity) = identity.filter(same) else { return Ok(Standing::Paused(DeviceSyncPause::Copied)) };
        let removed = db.sync_devices()?.iter().any(|d| d.id == state.device && d.removed);
        Ok(if removed { Standing::Paused(DeviceSyncPause::Removed) } else { Standing::On(identity) })
    }

    /// Opens or closes what is to be, as it is stored. `acting` is held.
    fn settle(&self, inner: &Arc<Inner>) -> Result<()> {
        if self.is_asleep() {
            self.close(None);
            self.look_again.store(true, Ordering::SeqCst);
            return Ok(());
        }
        let Standing::On(identity) = self.standing(&inner.db)? else {
            self.close(None);
            self.now().heard = Heard::default();
            self.answers_to(&[]);
            return Ok(());
        };
        let ways = Ways::load(&inner.db)?;
        let group = |i: &Identity| i.group().map(|g| g.id.clone());
        let is_open = {
            let now = self.now();
            let is_same = |o: &Open| (o.identity.id(), group(&o.identity), o.direct) == (identity.id(), group(&identity), ways.direct);
            now.open.as_ref().is_some_and(is_same) && now.online.as_ref().map(|online| &online.dir) == ways.space.as_ref()
        };
        if is_open {
            return self.meet_the_group(&inner.db);
        }
        self.close(Some(Instant::now()));
        self.open(inner, identity, ways)
    }

    /// Opens the ways to the other devices, all known at once: with nobody to hear from, this one would not wait for them.
    fn open(&self, inner: &Arc<Inner>, identity: Identity, mut ways: Ways) -> Result<()> {
        let Some(group) = identity.group().cloned() else { return Ok(()) };
        let seen = inner.db.space_state()?;
        let (identity, direct) = (Arc::new(identity), ways.direct);
        let host = Arc::new(CoreHost::new(inner.db.clone(), Arc::downgrade(inner), group));
        if let Some(later) = &self.later {
            later.come_by_any_network(ways.any_network);
        }
        let (engine, code) = (Arc::new(Stored::new(host.clone()).with_later(self.later.clone())), Arc::new(OnShow::default()));
        let events: Events = {
            let (inner, engine) = (Arc::downgrade(inner), Arc::downgrade(&engine));
            Arc::new(move |event| {
                if let (Some(inner), Some(engine)) = (inner.upgrade(), engine.upgrade()) {
                    inner.device_sync.heard(&inner, &engine, event);
                }
            })
        };
        let listen = || (self.network.listen)(ways.port, identity.clone(), engine.clone(), host, code.clone(), events);
        let listener = direct.then(listen).transpose();
        let (listener, error) = match listener {
            Ok(listener) => (listener, None),
            Err(e) => {
                tracing::error!("device sync: {e:#}");
                (None, Some(e.to_string()))
            }
        };
        let port = listener.as_ref().map(Listener::port);
        if port.is_some() && port != ways.port {
            ways.port = port;
            ways.save(&inner.db)?;
        }
        let (rows, elsewhere) = (inner.db.sync_devices()?, inner.db.sync_elsewhere()?);
        self.answers_to(&rows);
        let mut now = self.now();
        now.heard.recall(elsewhere);
        now.open = Some(Open { identity, engine, code, direct, listener, cut: Arc::default() });
        now.online = ways.space.map(|dir| Online::new(dir, self.rhythm.space));
        (now.error, now.seen, now.back) = (error, Some(seen), Some(Instant::now()));
        now.meet(&rows);
        Ok(())
    }

    /// Closes what is open, and waits for what it was asking of the database. `back`: see [`Now::back`], from then on.
    fn close(&self, back: Option<Instant>) {
        let Now { open, follows, .. } = {
            let mut now = self.now();
            let heard = std::mem::take(&mut now.heard);
            std::mem::replace(&mut *now, Now { turns: Turns::new(self.rhythm), heard, back, ..Now::default() })
        };
        // Nothing is followed any more.
        drop(follows);
        if let Some(open) = open {
            open.cut.store(true, Ordering::SeqCst);
            open.engine.shut();
            self.answering.send_away();
            self.followers.send_away();
            // Without the lock: its threads may want it to end.
            drop(open);
        }
    }

    /// Reads again who is in the group, and where.
    fn meet_the_group(&self, db: &Db) -> Result<()> {
        let rows = db.sync_devices()?;
        self.answers_to(&rows);
        self.now().meet(&rows);
        Ok(())
    }

    /// Writes where this computer is reached, for the others, when it is not what they were told.
    /// Whether it was not.
    fn describe(&self, inner: &Inner) -> Result<bool> {
        let (listens, told) = {
            let now = self.now();
            let Some(open) = &now.open else { return Ok(false) };
            (open.listener.as_ref().map(Listener::port), now.told.as_ref().map(|(_, addresses)| addresses.clone()))
        };
        let addresses = if listens.is_some() { (self.network.addresses)() } else { Vec::new() };
        if told.as_ref() == Some(&addresses) {
            return Ok(false);
        }
        let name = self.own_name(inner);
        let changed = inner.db.sync_describe(&name, listens, &as_json(&addresses)?)?;
        let mut now = self.now();
        now.told = Some((name, addresses));
        // On another network, those that did not answer may do so.
        now.turns.everyone(Instant::now());
        now.questions.at_once();
        now.follows.at_once();
        Ok(changed)
    }

    /// Takes in what was written here, for `most` at most, and has the others told of it. Whether some
    /// is left.
    fn capture(&self, inner: &Inner, most: Duration) -> Result<bool> {
        let Some(engine) = self.now().open.as_ref().map(|open| open.engine.clone()) else { return Ok(false) };
        let left = match engine.take_in(most) {
            // Closed meanwhile.
            Err(_) if !self.is_current(&engine) => return Ok(false),
            left => left?,
        };
        self.tell_the_news(inner, None)?;
        Ok(left)
    }

    /// Has the others told when there is something new here; `from`: a device that may just have brought it.
    fn tell_the_news(&self, inner: &Inner, from: Option<DeviceId>) -> Result<()> {
        let own = inner.db.space_state()?;
        let (mut now, t) = (self.now(), Instant::now());
        let Some(engine) = now.open.as_ref().map(|open| open.engine.clone()) else { return Ok(()) };
        // All it has is told again once it is numbered again, and for the first time once it knows the group.
        let is_whole = |seen: &InSpace| seen.at.epoch != own.at.epoch || (seen.is_joining && !own.is_joining);
        // Of this computer's own.
        let is_own = engine.had_news() || now.seen.as_ref().is_none_or(is_whole);
        if !is_own && now.seen.as_ref() == Some(&own) {
            return Ok(());
        }
        now.seen = Some(own);
        let devices: BTreeSet<DeviceId> = now.visits.keys().copied().chain(now.turns.at_it()).chain(from).collect();
        let by_space = now.online.as_ref().is_some_and(|online| online.passes.under_way().is_some());
        // A device has what came from it, unless something of another one is among the rest.
        let alone = !is_own && !by_space && devices.len() == 1;
        now.turns.news(devices.first().copied().filter(|_| alone), t);
        if let Some(online) = &mut now.online {
            // What the space brought is there already, and so is what a device that writes there says.
            let is_there = !is_own && (by_space || !devices.is_empty()) && devices.is_subset(&online.there);
            online.passes.news(is_there, t);
        }
        Ok(())
    }

    /// Goes to the devices whose time has come.
    fn go(&self, inner: &Arc<Inner>) -> Result<()> {
        let Some(state) = inner.db.device_sync_state()? else { return Ok(()) };
        let (identity, engine, peers) = {
            let mut now = self.now();
            // The group is read from one device first: the others have the same things.
            now.turns.at_most(if state.mode.is_first_reading() { 1 } else { AT_ONCE });
            let Some((identity, engine)) = now.open.as_ref().map(|o| (o.identity.clone(), o.engine.clone())) else { return Ok(()) };
            let due = now.turns.start(Instant::now());
            (identity, engine, due.into_iter().map(|id| (id, now.peers.get(&id).cloned())).collect::<Vec<_>>())
        };
        for (id, peer) in peers {
            let is_gone = peer.is_some_and(|peer| {
                let (i, identity, engine) = (inner.clone(), identity.clone(), engine.clone());
                go_away(inner, move || {
                    let service = &i.device_sync;
                    let asked: Arc<dyn Engine> = engine.clone();
                    let exchange = || direct::exchange(&identity, &peer, &asked, &mut |p| service.reading(&i, &engine, id, p));
                    let done = catch_unwind(AssertUnwindSafe(exchange)).unwrap_or_else(|_panic| Err(anyhow!("échange interrompu")));
                    service.over(&i, &engine, id, done, true);
                })
            });
            if !is_gone && let Some(mut now) = self.current(&engine) {
                now.turns.ended(id, false, Instant::now());
            }
        }
        Ok(())
    }

    /// What is going on, while `engine` is still the one of the group this computer is in.
    fn current(&self, engine: &Arc<CoreEngine>) -> Option<MutexGuard<'_, Now>> {
        Some(self.now()).filter(|now| now.open.as_ref().is_some_and(|open| Arc::ptr_eq(&open.engine, engine)))
    }

    fn is_current(&self, engine: &Arc<CoreEngine>) -> bool {
        self.current(engine).is_some()
    }

    /// The computer `id`, that this phone went to for something else than an exchange, answers.
    fn reaches(&self, engine: &Arc<CoreEngine>, id: DeviceId) {
        if self.current(engine).is_some_and(|mut now| now.reached(id)) {
            self.wake.notify_one();
        }
    }

    /// `peer` is being read.
    fn reading(&self, inner: &Inner, engine: &Arc<CoreEngine>, peer: DeviceId, p: Progress) {
        let tell = {
            let Some(mut now) = self.current(engine) else { return };
            let mut reading = now.reading.remove(&peer);
            let tell = self.note(&mut reading, p);
            now.reading.extend(reading.map(|reading| (peer, reading)));
            tell
        };
        if tell {
            self.publish(inner);
        }
    }

    /// A reading is at `p`. Whether the interface is to be told: not at each step.
    fn note(&self, reading: &mut Option<Reading>, p: Progress) -> bool {
        let t = Instant::now();
        let told = reading.map(|(_, told)| told).filter(|told| t - *told < self.rhythm.progress);
        *reading = Some((p, told.unwrap_or(t)));
        told.is_none()
    }

    /// Something happened on a connection another device opened.
    fn heard(&self, inner: &Inner, engine: &Arc<CoreEngine>, event: DirectEvent) {
        let code = match event {
            DirectEvent::Exchanged { peer, via } => return self.over(inner, engine, peer, Ok(via), false),
            DirectEvent::Failed { peer, error } => return self.over(inner, engine, peer, Err(error), false),
            DirectEvent::Joined { peer } => DeviceSyncCodeState::Used { device: peer.to_string() },
            DirectEvent::CodeGone => DeviceSyncCodeState::Over,
        };
        {
            let Some(mut now) = self.current(engine) else { return };
            now.code = Some(code);
            if let Some(online) = &mut now.online {
                online.hide_code();
            }
        }
        self.group_changed();
        self.publish(inner);
    }

    /// The exchange with `peer` is over; `went`: this computer had gone to it.
    fn over(&self, inner: &Inner, engine: &Arc<CoreEngine>, peer: DeviceId, done: Result<Via>, went: bool) {
        // Of a group this computer has left meanwhile.
        if !self.is_current(engine) {
            return;
        }
        engine.host.tell_the_rest();
        let goes_on = self.later.as_ref().is_some_and(|later| later.goes_on_with(peer)) && done.is_ok();
        {
            let (mut now, t) = (self.now(), Instant::now());
            if went {
                now.reading.remove(&peer);
                now.turns.ended(peer, done.is_ok(), t);
                now.went(peer, &done, false);
            } else {
                let since = now.visits.remove(&peer);
                if done.is_ok() {
                    now.turns.came(peer, since, t);
                }
            }
            if goes_on {
                now.turns.soon(peer, t);
            }
            if done.is_ok() {
                now.questions.reached(peer);
                now.follows.reached(peer);
            }
        }
        let kept = match &done {
            Ok(via) => inner.db.sync_exchanged(peer, Ok(via.as_str())),
            Err(e) => self.failed(inner, peer, e),
        };
        if let Err(e) = kept.and_then(|()| self.tell_the_news(inner, Some(peer))) {
            tracing::warn!("device sync: what the exchange with {peer} changed is not told: {e:#}");
        }
        self.ended.notify_all();
        self.wake.notify_one();
        self.publish(inner);
    }

    /// Keeps why the exchange with `peer` failed, when that lasts until someone does something about it.
    fn failed(&self, inner: &Inner, peer: DeviceId, e: &Error) -> Result<()> {
        tracing::debug!("device sync: the exchange with {peer} did not go to its end: {e:#}");
        let why = match DirectError::find(e) {
            // It is written already, with who took it out and when.
            Some(DirectError::Removed) => {
                self.group_changed();
                return Ok(());
            }
            // When it was last in step says enough.
            Some(DirectError::Unreachable | DirectError::Busy) => return Ok(()),
            // One that has just heard of the group hears of this computer in a moment.
            Some(DirectError::NotInGroup) if self.now().turns.failures(peer) < UNKNOWN => return Ok(()),
            Some(why) => why.to_string(),
            None => match reason(e) {
                Some(why) => why,
                // A connection cut short, most often.
                None => return Ok(()),
            },
        };
        tracing::warn!("device sync: the exchange with {peer} failed: {e:#}");
        inner.db.sync_exchanged(peer, Err(&why))
    }

    /// Tells what was written last to the devices that answer, and in the space by the pass `last`, for
    /// `most` at most: this one is about to close, or to leave them. `acting` is held.
    fn farewell(&self, inner: &Arc<Inner>, most: Duration, last: Pass) {
        let (until, mut last) = (Instant::now() + most, Some(last));
        let falls_asleep = self.is_asleep();
        let mut tried = BTreeSet::new();
        loop {
            // What is written meanwhile goes too: a page saves what was being typed as it is hidden.
            let taken_in = self.capture(inner, until.saturating_duration_since(Instant::now()));
            // One that is at it already, whoever went, is gone to again for what came since.
            if let Err(e) = taken_in.and_then(|_left| self.go(inner)).and_then(|()| self.go_ask(inner)) {
                tracing::warn!("device sync: what was written last is not told: {e:#}");
                return;
            }
            let (mut now, t) = (self.now(), Instant::now());
            let left = until.saturating_duration_since(t);
            if falls_asleep && !self.is_asleep() {
                // The user is back.
                return;
            }
            now.turns.once_more(&mut tried, t);
            // An exchange may have ended since the devices were gone to above: with something new to tell, one is due again.
            let is_due = now.turns.is_due(t);
            // What a computer has is answered without this device.
            let is_online = Self::last_pass(inner, &mut now, &mut last) || now.questions.are_leaving();
            if left.is_zero() || (!is_due && !is_online && now.visits.is_empty() && now.turns.under_way().next().is_none()) {
                return;
            }
            if !is_due {
                drop(self.ended.wait_timeout(now, left));
            }
        }
    }

    /// Tells the interface where the sync is, when that changed.
    fn publish(&self, inner: &Inner) {
        if self.quiet.load(Ordering::SeqCst) > 0 || self.is_silent() {
            return;
        }
        if let Err(e) = self.state(inner) {
            tracing::warn!("device sync: its state is not told: {e:#}");
        }
    }

    /// One round: what is to be done now is. `written`: so is what was written here. When the next one
    /// is due; `None`: not before something happens.
    fn round(&self, inner: &Arc<Inner>, written: bool) -> Option<Instant> {
        let start = Instant::now();
        self.look_at_the_clock();
        let more = self.keep_up(inner, written).unwrap_or_else(|e| {
            tracing::warn!("device sync: {e:#}");
            false
        });
        self.publish(inner);
        let (now, t) = (self.now(), Instant::now());
        now.open.as_ref()?;
        if more {
            return Some(t);
        }
        // An exchange that lasts is shown.
        let shown = now.turns.under_way().chain(now.visits.values().copied()).map(|since| since + self.rhythm.shown).filter(|at| *at > t);
        let online = now.online.as_ref().and_then(|online| online.passes.next());
        shown.chain(now.turns.next()).chain(now.follows.next(start)).chain(online).chain([t + self.rhythm.look]).min()
    }

    /// Whether some of what was written here is left to take in.
    fn keep_up(&self, inner: &Arc<Inner>, written: bool) -> Result<bool> {
        let acting = match self.acting.try_lock() {
            Ok(acting) => acting,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            // A command is at it: it wakes the loop once over.
            Err(TryLockError::WouldBlock) => return Ok(false),
        };
        if !inner.owns_heartbeat.load(Ordering::SeqCst) {
            // Another process syncs, or none yet: this one hears when that changes.
            self.close(Some(Instant::now()));
            self.look_again.store(true, Ordering::SeqCst);
            return Ok(false);
        }
        if self.look_again.swap(false, Ordering::SeqCst)
            && let Err(e) = self.settle(inner)
        {
            self.look_again.store(true, Ordering::SeqCst);
            return Err(e);
        }
        let moved = self.describe(inner)?;
        let named = self.say_the_ais(inner)?;
        let asked = self.settle_asks(inner)?;
        let kept = self.settle_folders(inner)?;
        drop(acting);
        let left = if written || moved || named || asked || kept { self.capture(inner, self.rhythm.capture)? } else { false };
        self.go(inner)?;
        self.go_ask(inner)?;
        self.go_follow(inner);
        self.answering.forget_the_old();
        self.go_online(inner);
        let host = self.now().open.as_ref().map(|o| o.engine.host.clone());
        if let Some(host) = host {
            host.tell_the_rest();
        }
        Ok(left)
    }
}
