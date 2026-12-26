//! When the contents of attachments come to a phone. A computer takes them as soon as it has read the objects. On a
//! phone they wait for their time:
//!
//! - the texts go first, both ways: a content is asked only of a device that was told all there is here, and what that one
//!   wrote meanwhile is read every few seconds ([`Later::take`]);
//! - they come by themselves by a network that costs nothing, and as long as there is room; those the user asked for (the
//!   images of the note they opened, a file they touched) come before the others, by any network ([`Later::wants`]).
//!
//! The other devices are told nothing of it: they answer what they are asked.

use super::exchange::{Engine, PAGE_OBJECTS, Remote, also_left_out};
use super::stamp::DeviceId;
use super::wire::WantedFile;
use crate::db::Db;
use crate::model::{DeviceSyncFiles, DeviceSyncFilesWait};
use anyhow::Result;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

/// Bytes left free on the phone by the contents that come by themselves…
const SPARE: u64 = 1_000_000_000;
/// …and by those the user asked for.
const SPARE_FOR_ASKED: u64 = 200_000_000;
/// What a device turned out not to have is not asked of it again before that.
const MISSING: Duration = Duration::from_mins(5);
/// Between two looks at the network, which may change at any time, and between two words to the interface.
const LOOK: Duration = Duration::from_secs(1);
/// Between two sums of what is still to come, which read every note that waits for something.
const SUM: Duration = Duration::from_secs(5);
/// A device is gone to again at once that many times in a row, when no content comes of it.
const IN_A_ROW: usize = 3;

type IsCostly = dyn Fn() -> bool + Send + Sync;
type Room = dyn Fn() -> Option<u64> + Send + Sync;

/// What only the app can ask of the system of a phone. Asked on the threads of the sync, which it may block for a moment.
#[derive(Clone)]
pub struct Ground {
    is_costly: Arc<IsCostly>,
    room: Arc<Room>,
}

impl Ground {
    /// `is_costly`: whether what goes by the Internet may be counted to the user (mobile data, a connection another phone
    /// shares). `room`: the bytes left to the app, `None` when the system does not say.
    pub fn new(is_costly: impl Fn() -> bool + Send + Sync + 'static, room: impl Fn() -> Option<u64> + Send + Sync + 'static) -> Ground {
        Ground { is_costly: Arc::new(is_costly), room: Arc::new(room) }
    }
}

impl fmt::Debug for Ground {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Ground")
    }
}

/// What is still to come, as last summed.
#[derive(Debug, Clone, Copy)]
struct Sum {
    left: u64,
    bytes: u64,
    at: Instant,
}

#[derive(Debug, Default)]
struct State {
    /// The files the user touched, the last one first.
    touched: Vec<WantedFile>,
    /// The images of the note they opened last.
    shown: Vec<WantedFile>,
    /// What each device turned out not to have, and when.
    missing: HashMap<DeviceId, HashMap<String, Instant>>,
    /// What those that come by themselves wait for, as the last exchange found.
    waits: Option<DeviceSyncFilesWait>,
    /// The devices that have some to give once they are told what is new here.
    again: BTreeSet<DeviceId>,
    /// How many times in a row a device was gone to again for that.
    in_a_row: usize,
    sum: Option<Sum>,
    /// When the interface was last told that some came.
    told: Option<Instant>,
}

impl State {
    fn is_missing(&self, peer: DeviceId, sha256: &str) -> bool {
        self.missing.get(&peer).is_some_and(|missing| missing.contains_key(sha256))
    }
}

/// See the top of this file.
pub(crate) struct Later {
    ground: Ground,
    /// How long contents are asked for before the objects are looked at again.
    slice: Duration,
    /// Called when some came, now and then.
    came: Box<dyn Fn() + Send + Sync>,
    /// The user lets them come by any network.
    any_network: AtomicBool,
    /// The user left the app, which its system is about to freeze.
    rests: AtomicBool,
    /// Held by the exchange that asks for contents: two at once would ask for the same.
    taking: Mutex<()>,
    state: Mutex<State>,
}

impl fmt::Debug for Later {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Later").field("state", &self.state).finish_non_exhaustive()
    }
}

impl Later {
    pub(crate) fn new(ground: Ground, slice: Duration, came: impl Fn() + Send + Sync + 'static) -> Later {
        Later {
            ground,
            slice,
            came: Box::new(came),
            any_network: AtomicBool::new(false),
            rests: AtomicBool::new(false),
            taking: Mutex::default(),
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether they come by any network from now on, or only by one that costs nothing.
    pub(super) fn come_by_any_network(&self, any: bool) {
        self.any_network.store(any, Ordering::SeqCst);
    }

    #[cfg(test)]
    pub(super) fn comes_by_any_network(&self) -> bool {
        self.any_network.load(Ordering::SeqCst)
    }

    /// Whether the user left the app: nothing more is asked for until they are back.
    pub(super) fn rest(&self, rests: bool) {
        self.rests.store(rests, Ordering::SeqCst);
    }

    /// The user wants these at once: the file they `touched`, or the images of the note they have just opened, which take the
    /// place of those of the one before.
    pub(super) fn wants(&self, files: Vec<WantedFile>, touched: bool) {
        let mut state = self.state();
        let is_one = |sha256: &str| files.iter().any(|f| f.sha256 == sha256);
        // Asked again of every device: one of them may have it since.
        state.missing.values_mut().for_each(|missing| missing.retain(|sha256, _| !is_one(sha256)));
        if touched {
            state.touched.retain(|f| !is_one(&f.sha256));
            state.touched.splice(0..0, files);
        } else {
            state.shown = files;
        }
    }

    /// Asks `remote`, which is `peer`, for contents, for a while. Whether to go on once what `peer` wrote meanwhile is read; when
    /// not, nothing more comes of this exchange. What could not be saved is counted in `left_out`.
    pub(super) fn take(&self, engine: &dyn Engine, peer: DeviceId, remote: &mut dyn Remote, left_out: &mut usize) -> Result<bool> {
        let _taking = match self.taking.try_lock() {
            Ok(one) => one,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return Ok(false),
        };
        let end = Instant::now() + self.slice;
        if let Some(missing) = self.state().missing.get_mut(&peer) {
            missing.retain(|_, at| at.elapsed() < MISSING);
        }
        let mut around = Around { ground: &self.ground, is_near: remote.is_near(), costly: None, room: None };
        let mut list: Option<VecDeque<WantedFile>> = None;
        let mut has_asked = false;
        while !self.rests.load(Ordering::SeqCst) {
            let wanted = self.wanted_of(peer);
            let spare = if wanted.is_some() { SPARE_FOR_ASKED } else { SPARE };
            let file = match wanted {
                Some(file) => file,
                None if !self.any_network.load(Ordering::SeqCst) && around.is_costly() => {
                    self.state().waits = Some(DeviceSyncFilesWait::Network);
                    break;
                }
                None => {
                    let list = match &mut list {
                        Some(list) => list,
                        None => list.insert(self.list(engine, peer, remote)?),
                    };
                    let Some(file) = list.pop_front() else {
                        self.state().waits = None;
                        break;
                    };
                    file
                }
            };
            if !around.has_room_for(&file, spare) {
                self.state().waits = Some(DeviceSyncFilesWait::Room);
                break;
            }
            if !engine.is_told(peer)? {
                self.state().again.insert(peer);
                return Ok(false);
            }
            has_asked = true;
            let mut refused = 0;
            let content = remote.file(&file.sha256)?;
            if let Some(content) = &content {
                also_left_out(&mut refused, engine.store_file(&file.sha256, content))?;
                *left_out += refused;
            }
            if content.is_some() && refused == 0 {
                around.takes(&file);
                self.has(&file);
            } else {
                self.state().missing.entry(peer).or_default().insert(file.sha256.clone(), Instant::now());
            }
            if let Some(list) = &mut list {
                // It may have been asked for on its own.
                list.retain(|f| f.sha256 != file.sha256);
            }
            if Instant::now() >= end {
                return Ok(true);
            }
        }
        Ok(has_asked && !self.rests.load(Ordering::SeqCst))
    }

    /// What the user asked for, that `peer` may have.
    fn wanted_of(&self, peer: DeviceId) -> Option<WantedFile> {
        let state = self.state();
        state.touched.iter().chain(&state.shown).find(|f| !state.is_missing(peer, &f.sha256)).cloned()
    }

    /// What `peer`, which answers by `remote`, may have of the rest.
    fn list(&self, engine: &dyn Engine, peer: DeviceId, remote: &dyn Remote) -> Result<VecDeque<WantedFile>> {
        let missing = self.state().missing.get(&peer).map_or(0, HashMap::len);
        let files = engine.wanted_files(PAGE_OBJECTS + missing)?;
        let state = self.state();
        Ok(files.into_iter().filter(|f| !state.is_missing(peer, &f.sha256) && remote.may_have(&f.sha256)).collect())
    }

    /// `file` came.
    fn has(&self, file: &WantedFile) {
        let tells = {
            let mut state = self.state();
            state.in_a_row = 0;
            state.touched.retain(|f| f.sha256 != file.sha256);
            state.shown.retain(|f| f.sha256 != file.sha256);
            if let Some(sum) = &mut state.sum {
                sum.left = sum.left.saturating_sub(1);
                sum.bytes = sum.bytes.saturating_sub(file.size);
            }
            let tells = state.told.is_none_or(|at| at.elapsed() >= LOOK);
            if tells {
                state.told = Some(Instant::now());
            }
            tells
        };
        if tells {
            (self.came)();
        }
    }

    /// The exchange with `peer` went well. Whether to go to it again at once: it has heard what was new here, and has
    /// contents to give. Not for ever, when none comes.
    pub(super) fn goes_on_with(&self, peer: DeviceId) -> bool {
        let mut state = self.state();
        state.in_a_row = if state.again.remove(&peer) { state.in_a_row + 1 } else { 0 };
        (1..=IN_A_ROW).contains(&state.in_a_row)
    }

    /// What is still to come here, as `db` says; `any_network`: as the user set it.
    pub(super) fn files(&self, db: &Db, any_network: bool) -> Result<DeviceSyncFiles> {
        let mut left = db.sync_wanted_count()?;
        let known = self.state().sum.filter(|sum| sum.left == left || (sum.bytes > 0 && sum.at.elapsed() < SUM));
        let bytes = match known {
            _ if left == 0 => 0,
            Some(sum) => sum.bytes,
            None => {
                let files = db.sync_wanted_files(usize::MAX)?;
                left = u64::try_from(files.len())?;
                let bytes = files.iter().map(|f| f.size).sum();
                self.state().sum = Some(Sum { left, bytes, at: Instant::now() });
                bytes
            }
        };
        let waits = self.state().waits.filter(|waits| *waits != DeviceSyncFilesWait::Network || !any_network);
        Ok(DeviceSyncFiles { left, bytes, waits, any_network })
    }
}

/// Where the phone is, for as long as [`Later::take`] lasts.
struct Around<'a> {
    ground: &'a Ground,
    /// What the other device says stays on the local network.
    is_near: bool,
    costly: Option<(bool, Instant)>,
    /// As it was, but for what came since. `Some(None)`: the system does not say.
    room: Option<Option<u64>>,
}

impl Around<'_> {
    fn is_costly(&mut self) -> bool {
        if self.is_near {
            return false;
        }
        match self.costly.filter(|(_, at)| at.elapsed() < LOOK) {
            Some((costly, _)) => costly,
            None => self.costly.insert(((self.ground.is_costly)(), Instant::now())).0,
        }
    }

    /// Whether `spare` bytes would be left once `file` is there.
    fn has_room_for(&mut self, file: &WantedFile, spare: u64) -> bool {
        let room = *self.room.get_or_insert_with(|| (self.ground.room)());
        room.is_none_or(|room| room >= spare.saturating_add(file.size))
    }

    fn takes(&mut self, file: &WantedFile) {
        self.room = self.room.map(|room| room.map(|room| room.saturating_sub(file.size)));
    }
}

#[cfg(test)]
mod tests {
    use super::super::exchange::{LeftOut, Source, pull};
    use super::super::memory::{Direct, Memory};
    use super::super::state::Kind;
    use super::super::wire::{Object, Page, Place, Want};
    use super::*;
    use serde_json::json;
    use std::sync::atomic::AtomicUsize;

    /// Where a phone is.
    #[derive(Default)]
    struct There {
        costly: AtomicBool,
        room: Mutex<Option<u64>>,
        /// How many times the interface was told that some came.
        told: AtomicUsize,
    }

    impl There {
        fn costs(&self, costly: bool) {
            self.costly.store(costly, Ordering::SeqCst);
        }

        fn has_room(&self, bytes: Option<u64>) {
            *self.room.lock().unwrap() = bytes;
        }
    }

    fn phone_that_looks_every(slice: Duration) -> (Memory, Arc<There>) {
        let there = Arc::new(There::default());
        let [a, b, c] = [0; 3].map(|_| there.clone());
        let ground = Ground::new(move || a.costly.load(Ordering::SeqCst), move || *b.room.lock().unwrap());
        let told = move || {
            c.told.fetch_add(1, Ordering::SeqCst);
        };
        (Memory::phone(2, Later::new(ground, slice, told)), there)
    }

    fn phone() -> (Memory, Arc<There>) {
        phone_that_looks_every(Duration::from_hours(1))
    }

    /// The size of an image.
    const SIZE: u64 = 5;

    /// A computer that has three notes, each with an image. Returns what names their contents.
    fn computer() -> (Memory, [String; 3]) {
        let a = Memory::new(1);
        let named = ["1", "2", "3"].map(|name| a.attach(name, "files/x", format!("img-{name}").as_bytes()));
        (a, named)
    }

    /// The computer, as the phone talks with it.
    struct Far<'a> {
        on: Direct<'a>,
        is_near: bool,
        /// The contents asked of it so far.
        asked: Vec<String>,
        /// Done as each of them is asked for.
        meanwhile: &'a dyn Fn(),
    }

    impl Remote for Far<'_> {
        fn changes(&mut self, since: Option<&Place>) -> Result<Page> {
            self.on.changes(since)
        }
        fn values(&mut self, wants: &[Want]) -> Result<Vec<Object>> {
            self.on.values(wants)
        }
        fn is_near(&self) -> bool {
            self.is_near
        }
        fn file(&mut self, sha256: &str) -> Result<Option<Vec<u8>>> {
            self.asked.push(sha256.into());
            (self.meanwhile)();
            self.on.file(sha256)
        }
    }

    fn far<'a>(phone: &Memory, a: &'a Memory, is_near: bool, meanwhile: &'a dyn Fn()) -> Far<'a> {
        Far { on: Direct(a, phone.id()), is_near, asked: Vec::new(), meanwhile }
    }

    /// The phone goes to `a`, and reads it. Returns the contents it asked for.
    fn reads(phone: &Memory, a: &Memory, is_near: bool, meanwhile: &dyn Fn()) -> Result<Vec<String>> {
        let mut far = far(phone, a, is_near, meanwhile);
        pull(phone, Source::Direct(a.id()), &mut far, &mut |_| {})?;
        Ok(far.asked)
    }

    /// The other half of an exchange: `a` reads the phone.
    fn is_read(phone: &Memory, a: &Memory) {
        pull(a, Source::Direct(phone.id()), &mut Direct(phone, a.id()), &mut |_| {}).unwrap();
    }

    /// One exchange, from somewhere else than home. Returns the contents asked for.
    fn exchange(phone: &Memory, a: &Memory) -> Vec<String> {
        let asked = reads(phone, a, false, &|| {}).unwrap();
        is_read(phone, a);
        asked
    }

    /// Not `state().waits`, whose lock would last as long as the line it is in.
    fn waits(phone: &Memory) -> Option<DeviceSyncFilesWait> {
        phone.later().unwrap().state().waits
    }

    fn left(phone: &Memory) -> usize {
        phone.wanted_files(99).unwrap().len()
    }

    fn file(named: &str) -> WantedFile {
        WantedFile { sha256: named.into(), size: SIZE }
    }

    #[test]
    fn the_texts_come_and_go_before_any_content() {
        let ((a, _), (phone, there)) = (computer(), phone());
        let later = phone.later().unwrap();
        phone.write(Kind::Note, "ici", "title", json!("Écrite ici"));
        assert!(exchange(&phone, &a).is_empty());
        // Each has the notes of the other, and it is gone to again for what they show.
        assert_eq!((phone.count(), a.count(), left(&phone)), (4, 4, 3));
        assert!(later.goes_on_with(a.id()));
        assert_eq!(exchange(&phone, &a).len(), 3);
        assert_eq!((left(&phone), later.goes_on_with(a.id())), (0, false));
        assert_eq!(there.told.load(Ordering::SeqCst), 1, "not at each of them");
        assert!(exchange(&phone, &a).is_empty());
    }

    #[test]
    fn a_network_that_costs_only_brings_what_is_asked_for() {
        let ((a, [un, deux, trois]), (phone, there)) = (computer(), phone());
        let later = phone.later().unwrap();
        there.costs(true);
        for _ in 0..3 {
            assert!(exchange(&phone, &a).is_empty());
        }
        assert_eq!((waits(&phone), later.goes_on_with(a.id())), (Some(DeviceSyncFilesWait::Network), false));
        // The one touched last first, then those of the note that is open: not those of the one before.
        later.wants(vec![file(&un)], false);
        later.wants(vec![file(&deux)], false);
        later.wants(vec![file(&trois)], true);
        assert_eq!(exchange(&phone, &a), [trois.clone(), deux.clone()]);
        assert_eq!((left(&phone), waits(&phone)), (1, Some(DeviceSyncFilesWait::Network)));
        assert!(exchange(&phone, &a).is_empty());

        // By the local network, or once the user lets them come by any.
        for near in [true, false] {
            phone.forget_file(&un);
            later.come_by_any_network(!near);
            assert_eq!(reads(&phone, &a, near, &|| {}).unwrap(), [un.as_str()]);
            assert_eq!(waits(&phone), None);
        }
        phone.forget_file(&un);
        later.come_by_any_network(false);
        assert!(exchange(&phone, &a).is_empty());
        there.costs(false);
        assert_eq!(exchange(&phone, &a), [un]);
    }

    #[test]
    fn room_is_left_on_the_phone() {
        let ((a, [un, ..]), (phone, there)) = (computer(), phone());
        let later = phone.later().unwrap();
        there.has_room(Some(SPARE + SIZE - 1));
        exchange(&phone, &a);
        assert!(!later.goes_on_with(a.id()), "nothing would come of it");
        assert!(exchange(&phone, &a).is_empty());
        assert_eq!(waits(&phone), Some(DeviceSyncFilesWait::Room));
        // Less of it is left for what the user asks for.
        later.wants(vec![file(&un)], false);
        assert_eq!(exchange(&phone, &a), [un.as_str()]);
        phone.forget_file(&un);
        there.has_room(Some(SPARE_FOR_ASKED + SIZE - 1));
        later.wants(vec![file(&un)], false);
        assert!(exchange(&phone, &a).is_empty());
        assert_eq!(waits(&phone), Some(DeviceSyncFilesWait::Room));
        // What comes takes some, before the system is asked again.
        there.has_room(Some(SPARE + 2 * SIZE));
        let mut far = far(&phone, &a, false, &|| {});
        assert!(later.take(&phone, a.id(), &mut far, &mut 0).unwrap());
        assert_eq!((far.asked.len(), left(&phone)), (2, 1));
        // A system that does not say how much there is stops nothing.
        there.has_room(None);
        exchange(&phone, &a);
        assert_eq!((left(&phone), waits(&phone)), (0, None));
    }

    #[test]
    fn what_a_device_does_not_have_is_asked_of_another_and_not_of_it_again() {
        let ((a, [un, deux, _]), (phone, _)) = (computer(), phone());
        let later = phone.later().unwrap();
        a.forget_file(&un);
        exchange(&phone, &a);
        assert_eq!((exchange(&phone, &a).len(), left(&phone)), (3, 1));
        assert!(exchange(&phone, &a).is_empty());
        // The user may know better.
        later.wants(vec![file(&un)], true);
        assert_eq!(exchange(&phone, &a), [un.as_str()]);
        assert!(exchange(&phone, &a).is_empty());
        let c = Memory::new(3);
        c.add_file(b"img-1");
        exchange(&phone, &c);
        assert_eq!(exchange(&phone, &c), [un]);
        assert_eq!(left(&phone), 0);

        // Nor is one that came damaged.
        phone.forget_file(&deux);
        let damaged = Memory::new(4);
        damaged.forge(&deux, b"autre chose");
        exchange(&phone, &damaged);
        let e = reads(&phone, &damaged, false, &|| {}).unwrap_err();
        assert_eq!(e.downcast_ref::<LeftOut>(), Some(&LeftOut(1)));
        assert!(reads(&phone, &damaged, false, &|| {}).unwrap().is_empty());
        assert_eq!(left(&phone), 1);
    }

    #[test]
    fn what_is_written_there_comes_between_two_contents() {
        let (a, _) = computer();
        let (phone, _) = phone_that_looks_every(Duration::ZERO);
        exchange(&phone, &a);
        let asked = reads(&phone, &a, false, &|| a.write(Kind::Note, "quatre", "title", json!("Écrite là-bas"))).unwrap();
        // It is told that this phone has it before anything else is asked of it.
        assert_eq!((phone.count(), asked.len()), (4, 1));
        assert!(phone.later().unwrap().goes_on_with(a.id()));
        is_read(&phone, &a);
        assert_eq!((exchange(&phone, &a).len(), left(&phone)), (2, 0));
    }

    #[test]
    fn what_is_written_here_goes_before_the_next_content() {
        let ((a, _), (phone, _)) = (computer(), phone());
        exchange(&phone, &a);
        let asked = reads(&phone, &a, false, &|| phone.write(Kind::Note, "ici", "title", json!("Écrite ici"))).unwrap();
        assert_eq!(asked.len(), 1);
        is_read(&phone, &a);
        assert_eq!(a.count(), 4);
        assert!(phone.later().unwrap().goes_on_with(a.id()));
        assert_eq!((exchange(&phone, &a).len(), left(&phone)), (2, 0));
    }

    #[test]
    fn nothing_is_asked_for_twice_at_once_nor_once_the_user_left() {
        let ((a, _), (phone, _)) = (computer(), phone());
        let later = phone.later().unwrap();
        exchange(&phone, &a);
        {
            let _other = later.taking.lock().unwrap();
            assert!(exchange(&phone, &a).is_empty());
        }
        assert_eq!(reads(&phone, &a, false, &|| later.rest(true)).unwrap().len(), 1);
        assert!(exchange(&phone, &a).is_empty());
        later.rest(false);
        assert_eq!((exchange(&phone, &a).len(), left(&phone)), (2, 0));
    }

    #[test]
    fn a_device_is_not_gone_to_again_for_ever_when_nothing_comes_of_it() {
        let ((a, _), (phone, _)) = (computer(), phone());
        let later = phone.later().unwrap();
        let goes_on = || {
            later.state().again.insert(a.id());
            later.goes_on_with(a.id())
        };
        assert_eq!([0; 5].map(|_| goes_on()), [true, true, true, false, false]);
        // An exchange that did not need it, or a content that came.
        assert!(!later.goes_on_with(a.id()) && goes_on());
        assert_eq!([0; 3].map(|_| goes_on()), [true, true, false]);
        later.has(&file("un"));
        assert!(goes_on());
    }

    /// A phone may wait for thousands of them: each exchange only looks at the next ones.
    #[test]
    fn a_great_many_all_come() {
        let (a, (phone, _)) = (Memory::new(1), phone());
        for i in 0..PAGE_OBJECTS * 2 + 7 {
            a.attach(&format!("n{i}"), "files/x", format!("image {i}").as_bytes());
        }
        exchange(&phone, &a);
        assert_eq!((exchange(&phone, &a).len(), left(&phone)), (PAGE_OBJECTS * 2 + 7, 0));
    }

    /// By hand, in release, as `db::device_sync::perf_tests`: a phone on mobile data that has read five thousand notes with an
    /// image each, what it does while it waits for them, then their coming.
    #[test]
    #[ignore = "by hand, in release"]
    fn thousands_of_images_keep_nobody_waiting() {
        use crate::db::device_sync::files_tests::{PNG, attach};
        use crate::db::device_sync::perf_tests::{NOTES, timed, write_thousands};
        use crate::db::device_sync::testing::{Apart, Device};

        let a = Apart::new(|| {
            let a = Device::first(1);
            write_thousands(&a);
            for i in 1..=i64::try_from(NOTES).unwrap() {
                attach(&a, i, "plan.png", &[PNG, &i.to_be_bytes()].concat());
            }
            a
        });
        let there = Arc::new(There::default());
        there.costs(true);
        let here = there.clone();
        let ground = Ground::new(move || here.costly.load(Ordering::SeqCst), || Some(64 * SPARE));
        let later = Arc::new(Later::new(ground, Duration::from_secs(3), || {}));
        let Device { id, engine } = Device::joining(2);
        let b = Device { id, engine: engine.with_later(Some(later.clone())) };
        let left = || usize::try_from(later.files(&b, false).unwrap().left).unwrap();

        timed("the first exchange, without the images", &b, || a.read_by(&b));
        let peer = a.run(|a| a.id);
        timed("the computer reads it", &b, || {
            let mut place = None;
            while let Page { epoch, next, left: 1.., .. } = b.engine.changes(peer, place.as_ref(), PAGE_OBJECTS).unwrap() {
                place = Some(Place { epoch, next });
            }
        });
        timed("nothing new, on mobile data", &b, || a.read_by(&b));
        assert_eq!(timed("how many are left, for the first time", &b, left).0, NOTES);
        timed("then each time the page is told", &b, left);
        there.costs(false);
        let (_, waited) = timed("they all come", &b, || a.read_by(&b));
        assert_eq!(left(), 0);
        assert!(waited < Duration::from_millis(300), "the interface waited {waited:.1?}");
    }
}
