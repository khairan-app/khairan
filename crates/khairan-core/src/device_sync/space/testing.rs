//! What the tests of the online space share: computers, each with its own database, on one folder that a drive keeps
//! the same everywhere at once, and what is in that folder once opened.

use super::record::{Limits, Record};
use super::seal::Keys;
use super::{Space, disk, folder, names, seal};
use crate::db::Db;
use crate::db::device_sync::NewSync;
use crate::db::device_sync::group::Described;
use crate::db::device_sync::testing::{Device, GROUP, killed_after, open_titles};
use crate::device_sync::exchange::LeftOut;
use crate::device_sync::identity::Group;
use crate::device_sync::memory::Dice;
use crate::device_sync::stamp::DeviceId;
use serde_json::Value;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Files of which a handful of notes takes several, whatever time that takes.
pub(super) const TINY: Limits = Limits { objects: 4, bytes: 1_200, object: 9_000, time: Duration::MAX };

thread_local! {
    static WAITED: Cell<i64> = const { Cell::new(0) };
}

/// How much later than it is this thread believes it is, in seconds.
pub(super) fn waited() -> i64 {
    WAITED.get()
}

/// That many hours go by.
pub(super) fn wait(hours: u64) {
    wait_minutes(hours * 60);
}

pub(super) fn wait_minutes(minutes: u64) {
    WAITED.set(WAITED.get() + i64::try_from(minutes * 60).unwrap());
}

/// The clock is an hour late.
pub(super) fn be_late() {
    WAITED.set(-3600);
}

/// It is now again.
pub(super) fn go_back() {
    WAITED.set(0);
}

pub(super) fn group() -> Group {
    Group { id: GROUP.into(), key: [7; 32] }
}

/// The public key of the computer number `n`, as [`Device`] makes it, and its name.
pub(super) fn key_of(n: u32) -> ([u8; 32], DeviceId) {
    let mut key = [0; 32];
    key[28..].copy_from_slice(&n.to_be_bytes());
    (key, DeviceId::of_key(&key))
}

/// A computer of the group, with the folder where its drive keeps the space.
pub(super) struct Computer {
    pub device: Device,
    pub dir: PathBuf,
    pub space: Space,
}

impl std::ops::Deref for Computer {
    type Target = Device;

    fn deref(&self) -> &Device {
        &self.device
    }
}

impl Computer {
    /// `device` turns the space on in the folder `dir`. How many files it writes does not depend on how busy it is.
    pub(super) fn on(device: Device, dir: &Path) -> Computer {
        let one = Computer { device, dir: dir.to_path_buf(), space: Space::open(dir, &group()).unwrap() };
        one.limited(Limits { time: Duration::MAX, ..Limits::USUAL })
    }

    /// The first computer of the group.
    pub(super) fn first(n: u32, dir: &Path) -> Computer {
        Computer::on(Device::first(n), dir)
    }

    /// The computer whose database is `db` joins the group by the space alone: the computer number `host` let it in, whose
    /// last file was then the number `file`.
    pub(super) fn joining(db: Db, n: u32, dir: &Path, (host, file): (u32, u64)) -> Computer {
        Computer::joined(db, n, dir, &key_of(host).0, file)
    }

    /// The same, let in by the computer whose public key is `host`.
    pub(super) fn joined(db: Db, n: u32, dir: &Path, host: &[u8; 32], file: u64) -> Computer {
        let (key, id) = key_of(n);
        let (key, host_key, name) = (seal::to_hex(&key), seal::to_hex(host), format!("Ordinateur {n}"));
        let host = Described { id: DeviceId::of_key(host), key: &host_key, name: "", kind: "computer", addresses: "[]", port: None };
        db.start_device_sync(NewSync {
            group: GROUP,
            device: id,
            key: &key,
            name: &name,
            joining: true,
            host: Some(host),
            host_file: Some(file),
        })
        .unwrap();
        Computer::on(Device::on(db), dir)
    }

    /// With files of these sizes.
    pub(super) fn limited(mut self, limits: Limits) -> Computer {
        self.space.limits = limits;
        self
    }

    /// The app starts again: nothing is remembered but the database.
    pub(super) fn restart(&mut self) {
        let limits = self.space.limits;
        self.space = Space::open(&self.dir, &group()).unwrap();
        self.space.limits = limits;
    }

    /// Whether a file was written.
    pub(super) fn write(&self) -> bool {
        // What is given elsewhere from now on is later.
        std::thread::sleep(Duration::from_millis(2));
        self.space.write(&self.engine).unwrap()
    }

    /// How much was read.
    pub(super) fn read(&self) -> u64 {
        let mut done = 0;
        self.space.read(&self.engine, &mut |p| done = p.done).unwrap();
        done
    }

    /// Reads, whatever could be saved of it, then does what is done every hour.
    pub(super) fn check(&self) {
        if let Err(e) = self.space.read(&self.engine, &mut |_| {}) {
            assert!(e.is::<LeftOut>(), "{e:#}");
        }
        self.space.check(&self.engine).unwrap();
    }

    /// Reads, then writes, as the app does. Whether a file was written.
    pub(super) fn pass(&self) -> bool {
        self.read();
        self.write()
    }

    /// Whether it read everything that is there.
    pub(super) fn is_all_read(&self) -> bool {
        self.space.visit(&self.engine).unwrap().is_all_read().unwrap()
    }

    /// Its own number, that its key is made from.
    pub(super) fn number(&self) -> u32 {
        (1..100).find(|n| key_of(*n).1 == self.id).unwrap()
    }

    /// The number of its last file.
    pub(super) fn last_file(&self) -> u64 {
        folder::files_of(&self.space.root, self.id).unwrap().newest().map_or(0, |part| part.written)
    }

    /// Runs `f`, killed once it has written something `n` times, and starts the app again. Whether it was: it may do
    /// less.
    pub(super) fn killed_after(&mut self, n: usize, f: impl FnOnce(&Computer)) -> bool {
        let killed = killed_after(n, self, || f(self)).is_none();
        self.restart();
        killed
    }

    /// The names of its own files.
    pub(super) fn own_files(&self) -> Vec<String> {
        let start = format!("{}/{}/", names::DEVICES, self.id);
        files(&self.dir).into_iter().filter_map(|place| place.strip_prefix(&start).map(String::from)).collect()
    }

    /// The path of the file it wrote as `name`.
    pub(super) fn own_path(&self, name: &str) -> PathBuf {
        folder::dir_of(&self.space.root, self.id).join(name)
    }
}

/// `n` computers on the folder `dir`, the others having joined the first one by the space: nothing is left to read nor to
/// write.
pub(super) fn computers(n: u32, dir: &Path) -> Vec<Computer> {
    let mut all = vec![Computer::first(1, dir)];
    all[0].write();
    for i in 2..=n {
        all.push(Computer::joining(Db::open_in_memory().unwrap(), i, dir, (1, all[0].last_file())));
        settle(&all);
    }
    all
}

/// Two computers on the folder `dir`, as [`computers`].
pub(super) fn pair(dir: &Path) -> (Computer, Computer) {
    let mut all = computers(2, dir);
    let second = all.pop().unwrap();
    (all.pop().unwrap(), second)
}

/// Every computer reads and writes until none has anything new to say.
pub(super) fn settle(all: &[Computer]) {
    for round in 0.. {
        let wrote: Vec<bool> = all.iter().map(Computer::pass).collect();
        if !wrote.contains(&true) {
            return;
        }
        assert!(round < 8, "they never agree");
    }
}

/// All of them show the same: a lock put on what another one never knew is nothing to it.
pub(super) fn agree(all: &[Computer]) {
    let known = |all: &BTreeMap<String, Value>, by: &BTreeMap<String, Value>| {
        let is_known = |(path, v): &(String, Value)| by.contains_key(path) || !path.ends_with(" secret") || *v != Value::Bool(true);
        all.clone().into_iter().filter(is_known).collect()
    };
    let here = said_by(&all[0]);
    for other in &all[1..] {
        let there = said_by(other);
        assert_eq!(differences(&known(&here, &there), &known(&there, &here)), [""; 0]);
        assert_eq!(open_titles(&all[0]), open_titles(other));
    }
}

/// What `one` says to the others: of what is locked, that it is.
pub(super) fn said_by(one: &Device) -> BTreeMap<String, Value> {
    let mut all = one.all();
    let is_lock = |(path, v): (&String, &Value)| (*v == Value::Bool(true)).then(|| path.strip_suffix(" secret").map(String::from))?;
    let locked: Vec<String> = all.iter().filter_map(is_lock).collect();
    all.retain(|path, _| path.ends_with(" secret") || !locked.iter().any(|object| path.starts_with(object)));
    all
}

/// What differs between `one` and `other`, each as [`said_by`] gives it.
pub(super) fn differences(one: &BTreeMap<String, Value>, other: &BTreeMap<String, Value>) -> Vec<String> {
    let paths: BTreeSet<&String> = one.keys().chain(other.keys()).filter(|path| one.get(*path) != other.get(*path)).collect();
    paths.into_iter().map(|path| format!("{path}: {:?} / {:?}", one.get(path), other.get(path))).collect()
}

/// A text of about `size` bytes that deflates little.
pub(super) fn text_of_size(size: usize) -> String {
    let mut dice = Dice(7);
    (0..size / 17).map(|_| format!("{:016x} ", dice.below(u64::MAX))).collect()
}

/// The database at `path`, a copy, is taken for the one it was made from.
pub(super) fn unmark(path: &Path) {
    rusqlite::Connection::open(path).unwrap().execute("UPDATE sync_state SET file=''", []).unwrap();
}

/// The places of all the files of the space in `dir`, in their order.
pub(super) fn files(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, place: &str, all: &mut Vec<String>) {
        for entry in disk::list(dir).unwrap() {
            let place = if place.is_empty() { entry.name.clone() } else { format!("{place}/{}", entry.name) };
            if entry.is_dir {
                walk(&dir.join(&entry.name), &place, all);
            } else {
                all.push(place);
            }
        }
    }
    let mut all = Vec::new();
    walk(&dir.join("Khairan"), "", &mut all);
    all
}

/// The bytes at `place` of the space in `dir`.
pub(super) fn bytes(dir: &Path, place: &str) -> Vec<u8> {
    std::fs::read(disk::within(&dir.join("Khairan"), place)).unwrap()
}

/// The places of the sealed files of `folder`: not those an app that was killed was writing, nor the copies a drive made.
fn sealed(dir: &Path, folder: &str) -> Vec<String> {
    let is_sealed = |place: &String| place.starts_with(folder) && place.ends_with(names::SEALED) && !place.contains(" (");
    files(dir).into_iter().filter(is_sealed).collect()
}

/// What each file of the devices says, by its place.
pub(super) fn records(dir: &Path) -> BTreeMap<String, Record> {
    let keys = Keys::of(&group()).unwrap();
    let open = |place: String| {
        let plain = keys.open_record(&place, &bytes(dir, &place)).unwrap_or_else(|| panic!("{place} does not open"));
        let record = Record::from_bytes(&plain).unwrap();
        (place, record)
    };
    sealed(dir, "devices/").into_iter().map(open).collect()
}

/// The contents of the attachments that are there, by their place.
pub(super) fn contents(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let keys = Keys::of(&group()).unwrap();
    let open = |place: String| {
        let content = keys.open_content(&place, &bytes(dir, &place)).unwrap_or_else(|| panic!("{place} does not open"));
        (place, content)
    };
    sealed(dir, "files/").into_iter().map(open).collect()
}

/// Everything the files of the devices say, as one text.
pub(super) fn said(dir: &Path) -> String {
    records(dir).values().map(|record| serde_json::to_string(record).unwrap()).collect()
}

/// How many objects could not be saved.
pub(super) fn left_out(read: anyhow::Result<()>) -> usize {
    read.unwrap_err().downcast::<LeftOut>().unwrap().0
}
