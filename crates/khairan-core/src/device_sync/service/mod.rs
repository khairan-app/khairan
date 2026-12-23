//! What keeps the user's devices in step while Khairan is open: the way between them is opened and
//! closed here, each one is gone to when its time comes ([`turns`]), and the settings page is told where
//! things are ([`status`]) and says what is to change ([`commands`]).
//!
//! One process does it, the one that owns the heartbeat. Everything blocks, on threads of its own;
//! [`worker`] says when. Two locks:
//!
//! - `acting`, held by whoever turns something on or off: it may wait for an exchange to end, so the
//!   threads of the exchanges never take it;
//! - `now`, what is going on: held for a moment, never while the database is asked something.

mod commands;
mod status;
#[cfg(test)]
mod tests;
mod turns;
mod worker;

pub(crate) use worker::spawn;

use super::direct::{self, Address, DirectError, DirectEvent, Events, Listener, Peer, Peers, Via};
use super::engine::Stored;
use super::exchange::{Engine, LeftOut, Progress};
use super::host::{CoreHost, as_json, peer_of};
use super::identity::Identity;
use super::stamp::DeviceId;
use crate::core::Inner;
use crate::db::Db;
use crate::db::device_sync::{Mode, SLICE};
use crate::model::{DeviceSyncCodeState, DeviceSyncPause, DeviceSyncStatus};
use anyhow::{Error, Result, anyhow};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};
use std::time::Duration;
use tokio::sync::Notify;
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
type Listen = fn(Option<u16>, Arc<Identity>, Arc<dyn Engine>, Arc<dyn Peers>, Events) -> Result<Listener>;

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
    /// Whether the direct way is on.
    direct: bool,
    /// `None` when it is off, or when no port could be opened.
    listener: Option<Listener>,
}

/// What is going on.
#[derive(Default)]
struct Now {
    open: Option<Open>,
    /// Why no port could be opened.
    error: Option<String>,
    /// This computer as the others were told of it: its name, and where it is reached.
    told: Option<(String, Vec<Address>)>,
    /// The devices that can be gone to.
    peers: BTreeMap<DeviceId, Peer>,
    turns: Turns,
    /// Since when the others are at it with this one.
    visits: BTreeMap<DeviceId, Instant>,
    /// How far the reading of each device under way is, and when that was last told.
    reading: BTreeMap<DeviceId, (Progress, Instant)>,
    code: Option<DeviceSyncCodeState>,
    /// The numbering of this device the last time the others were told of something new.
    seen: u64,
}

/// The sync of a process.
pub(crate) struct Service {
    /// The data folder.
    dir: PathBuf,
    rhythm: Rhythm,
    network: Network,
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
    wake: Notify,
}

impl std::fmt::Debug for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Service").finish_non_exhaustive()
    }
}

impl Service {
    /// The sync of the data folder `dir`.
    pub(crate) fn new(dir: PathBuf) -> Service {
        Self::with(dir, Rhythm::default(), Network { listen: Listener::start, addresses: direct::local_addresses })
    }

    fn with(dir: PathBuf, rhythm: Rhythm, network: Network) -> Service {
        Service {
            dir,
            rhythm,
            network,
            acting: Mutex::default(),
            now: Mutex::new(Now { turns: Turns::new(rhythm), ..Now::default() }),
            ended: Condvar::new(),
            shown: Mutex::default(),
            quiet: AtomicUsize::new(0),
            look_again: AtomicBool::new(true),
            wake: Notify::new(),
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

    /// The devices of the group changed, or which process is the one that syncs.
    pub(crate) fn group_changed(&self) {
        self.look_again.store(true, Ordering::SeqCst);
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
        let Standing::On(identity) = self.standing(&inner.db)? else {
            self.close();
            return Ok(());
        };
        let ways = Ways::load(&inner.db)?;
        let group = |i: &Identity| i.group().map(|g| g.id.clone());
        let same = |o: &Open| (o.identity.id(), group(&o.identity), o.direct) == (identity.id(), group(&identity), ways.direct);
        if !self.now().open.as_ref().is_some_and(same) {
            self.close();
            self.open(inner, identity, ways)?;
        }
        self.meet_the_group(&inner.db)
    }

    /// Opens the way to the other devices.
    fn open(&self, inner: &Arc<Inner>, identity: Identity, mut ways: Ways) -> Result<()> {
        let Some(group) = identity.group().cloned() else { return Ok(()) };
        let seen = inner.db.sync_place()?.next;
        let (identity, direct) = (Arc::new(identity), ways.direct);
        let host = Arc::new(CoreHost::new(inner.db.clone(), Arc::downgrade(inner), group));
        let engine = Arc::new(Stored::new(host.clone()));
        let events: Events = {
            let (inner, engine) = (Arc::downgrade(inner), Arc::downgrade(&engine));
            Arc::new(move |event| {
                if let (Some(inner), Some(engine)) = (inner.upgrade(), engine.upgrade()) {
                    inner.device_sync.heard(&inner, &engine, event);
                }
            })
        };
        let listener = direct.then(|| (self.network.listen)(ways.port, identity.clone(), engine.clone(), host, events)).transpose();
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
        let mut now = self.now();
        now.open = Some(Open { identity, engine, direct, listener });
        (now.error, now.seen) = (error, seen);
        Ok(())
    }

    /// Closes what is open, and waits for what it was asking of the database.
    fn close(&self) {
        let now = std::mem::replace(&mut *self.now(), Now { turns: Turns::new(self.rhythm), ..Now::default() });
        if let Some(open) = now.open {
            open.engine.shut();
            // Without the lock: its threads may want it to end.
            drop(open);
        }
    }

    /// Reads again who is in the group, and where.
    fn meet_the_group(&self, db: &Db) -> Result<()> {
        let rows = db.sync_devices()?;
        let mut now = self.now();
        let Some((me, direct)) = now.open.as_ref().map(|o| (o.identity.id(), o.direct)) else { return Ok(()) };
        let peers: BTreeMap<DeviceId, Peer> =
            rows.iter().filter(|d| direct && d.id != me && !d.removed).filter_map(|d| Some((d.id, peer_of(d)?))).collect();
        let t = Instant::now();
        now.turns.keep(&peers.keys().copied().collect(), t);
        for (id, peer) in &peers {
            if now.peers.get(id).is_some_and(|before| before != peer) {
                now.turns.again(*id, t);
            }
        }
        now.peers = peers;
        // What the others hold of this computer is its own to say.
        let row = rows.iter().find(|d| d.id == me);
        let port = now.open.as_ref().and_then(|o| o.listener.as_ref()).map(Listener::port);
        let said = |(name, addresses): &(String, Vec<Address>)| {
            row.is_some_and(|d| d.name == *name && d.port == port && as_json(addresses).is_ok_and(|a| a == d.addresses))
        };
        now.told = now.told.take().filter(said);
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
        let name = status::own_name(inner.lang());
        let changed = inner.db.sync_describe(&name, listens, &as_json(&addresses)?)?;
        let mut now = self.now();
        now.told = Some((name, addresses));
        // On another network, those that did not answer may do so.
        now.turns.everyone(Instant::now());
        Ok(changed)
    }

    /// Takes in what was written here, for `most` at most, and has the others told of it. Whether some
    /// is left.
    fn capture(&self, inner: &Inner, most: Duration) -> Result<bool> {
        if !self.is_open() {
            return Ok(false);
        }
        let start = Instant::now();
        let mut left = true;
        while left && start.elapsed() < most {
            left = inner.db.capture_changes(SLICE)?.unwrap_or(false);
        }
        self.tell_the_news(inner, None)?;
        Ok(left)
    }

    /// Has the others told when there is something new here; `from`: an exchange with it has just ended.
    fn tell_the_news(&self, inner: &Inner, from: Option<DeviceId>) -> Result<()> {
        let place = inner.db.sync_place()?.next;
        let mut now = self.now();
        if now.open.is_some() && place > now.seen {
            now.seen = place;
            // It has what came from it, unless something of another one is among the rest.
            let alone = now.visits.is_empty() && now.turns.under_way().next().is_none();
            now.turns.news(from.filter(|_| alone), Instant::now());
        }
        Ok(())
    }

    /// Goes to the devices whose time has come.
    fn go(&self, inner: &Arc<Inner>) -> Result<()> {
        let Some(state) = inner.db.device_sync_state()? else { return Ok(()) };
        let mut now = self.now();
        // The group is read from one device first: the others have the same things.
        now.turns.at_most(if state.mode == Mode::Joining { 1 } else { AT_ONCE });
        let Some((identity, engine)) = now.open.as_ref().map(|o| (o.identity.clone(), o.engine.clone())) else { return Ok(()) };
        for id in now.turns.start(Instant::now()) {
            let Some(peer) = now.peers.get(&id).cloned() else {
                now.turns.ended(id, false, Instant::now());
                continue;
            };
            let (inner, identity, engine) = (inner.clone(), identity.clone(), engine.clone());
            let gone = std::thread::Builder::new().name("khairan.sync".into()).spawn(move || {
                let service = &inner.device_sync;
                let asked: Arc<dyn Engine> = engine.clone();
                let exchange = || direct::exchange(&identity, &peer, &asked, &mut |p| service.reading(&inner, &engine, id, p));
                let done = catch_unwind(AssertUnwindSafe(exchange)).unwrap_or_else(|_panic| Err(anyhow!("échange interrompu")));
                service.over(&inner, &engine, id, done, true);
            });
            if let Err(e) = gone {
                tracing::warn!("device sync: no thread for an exchange: {e}");
                now.turns.ended(id, false, Instant::now());
            }
        }
        Ok(())
    }

    /// Whether `engine` is still the one of the group this computer is in.
    fn is_current(&self, engine: &Arc<CoreEngine>) -> bool {
        self.now().open.as_ref().is_some_and(|open| Arc::ptr_eq(&open.engine, engine))
    }

    /// `peer` is being read.
    fn reading(&self, inner: &Inner, engine: &Arc<CoreEngine>, peer: DeviceId, p: Progress) {
        if !self.is_current(engine) {
            return;
        }
        let t = Instant::now();
        {
            let mut now = self.now();
            let told = now.reading.get(&peer).map(|(_, told)| *told).filter(|told| t - *told < self.rhythm.progress);
            now.reading.insert(peer, (p, told.unwrap_or(t)));
            if told.is_some() {
                return;
            }
        }
        self.publish(inner);
    }

    /// Something happened on a connection another device opened.
    fn heard(&self, inner: &Inner, engine: &Arc<CoreEngine>, event: DirectEvent) {
        let code = match event {
            DirectEvent::Exchanged { peer, via } => return self.over(inner, engine, peer, Ok(via), false),
            DirectEvent::Failed { peer, error } => return self.over(inner, engine, peer, Err(error), false),
            DirectEvent::Joined { peer } => DeviceSyncCodeState::Used { device: peer.to_string() },
            DirectEvent::CodeGone => DeviceSyncCodeState::Over,
        };
        if self.is_current(engine) {
            self.now().code = Some(code);
            self.group_changed();
            self.publish(inner);
        }
    }

    /// The exchange with `peer` is over; `went`: this computer had gone to it.
    fn over(&self, inner: &Inner, engine: &Arc<CoreEngine>, peer: DeviceId, done: Result<Via>, went: bool) {
        // Of a group this computer has left meanwhile.
        if !self.is_current(engine) {
            return;
        }
        engine.host.tell_the_rest();
        {
            let (mut now, t) = (self.now(), Instant::now());
            if went {
                now.reading.remove(&peer);
                now.turns.ended(peer, done.is_ok(), t);
            } else {
                let since = now.visits.remove(&peer);
                if done.is_ok() {
                    now.turns.came(peer, since, t);
                }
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
            None if e.chain().any(|cause| cause.is::<LeftOut>()) => e.to_string(),
            None if e.chain().any(|cause| cause.is::<rusqlite::Error>()) => "Khairan n'a pas pu lire ou écrire ses données.".into(),
            // A connection cut short, most often.
            None => return Ok(()),
        };
        tracing::warn!("device sync: the exchange with {peer} failed: {e:#}");
        inner.db.sync_exchanged(peer, Err(&why))
    }

    /// Tells what was written last to the devices that answer, for `most` at most: this one is about to
    /// close, or to leave them. `acting` is held.
    fn farewell(&self, inner: &Arc<Inner>, most: Duration) {
        let until = Instant::now() + most;
        let mut told = self.capture(inner, most).map(|_left| ());
        loop {
            // One that is at it already, whoever went, is gone to again for what came since.
            told = told.and_then(|()| self.go(inner));
            if let Err(e) = &told {
                tracing::warn!("device sync: what was written last is not told: {e:#}");
                return;
            }
            let (now, left) = (self.now(), until.saturating_duration_since(Instant::now()));
            if left.is_zero() || (now.visits.is_empty() && now.turns.under_way().next().is_none()) {
                return;
            }
            drop(self.ended.wait_timeout(now, left));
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
    fn round(&self, inner: &Arc<Inner>, written: bool, clocks: &mut Clocks) -> Option<Instant> {
        if clocks.slept() {
            // The computer may be somewhere else, and so may the others.
            self.now().turns.everyone(Instant::now());
        }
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
        shown.chain(now.turns.next()).chain([t + self.rhythm.look]).min()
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
            self.close();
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
        drop(acting);
        let left = if written || moved { self.capture(inner, self.rhythm.capture)? } else { false };
        self.go(inner)?;
        let host = self.now().open.as_ref().map(|o| o.engine.host.clone());
        if let Some(host) = host {
            host.tell_the_rest();
        }
        Ok(left)
    }
}
