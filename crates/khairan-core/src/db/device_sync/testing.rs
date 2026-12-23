//! What the tests of the sync's database share.

use super::{Applied, NewSync};
use super::{ids, objects, snapshot};
use crate::db::Db;
use crate::db::memos::{MemoChange, NewMemo};
use crate::device_sync::engine::{Host, Stored};
use crate::device_sync::exchange::{ANSWER_BYTES, Engine, PAGE_OBJECTS, Remote, pull};
use crate::device_sync::memory::Direct;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::device_sync::value::Digest;
use crate::device_sync::wire::{Object, Page, Place, Want};
use crate::model::ProjectSettings;
use rusqlite::ToSql;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

pub(super) const GROUP: &str = "00112233445566778899aabbccddeeff";

/// The device number `n` of the tests.
pub(super) fn device(n: u32) -> DeviceId {
    DeviceId::parse(&format!("{n:08x}")).unwrap()
}

/// Turns the sync of `db` on, as the device number `n`.
pub(super) fn turn_on(db: &Db, n: u32) {
    let key = format!("{n:064x}");
    db.start_device_sync(NewSync { group: GROUP, device: device(n), key: &key, name: "Ordinateur", joining: false, host: None }).unwrap();
}

/// An empty database whose sync is on, as the device number `n`, nothing left to read.
pub(super) fn synced(n: u32) -> Db {
    let db = Db::open_in_memory().unwrap();
    turn_on(&db, n);
    forget_dirty(&db);
    db
}

pub(super) fn note_in(db: &Db, title: &str, body: &str, project: Option<i64>, folder: Option<i64>) -> i64 {
    db.insert_memo_in(&NewMemo { title, body, project_id: project, confidential: false, source: "typed" }, folder).unwrap().memo.id
}

pub(super) fn note(db: &Db, title: &str, body: &str) -> i64 {
    note_in(db, title, body, None, None)
}

pub(super) fn run(db: &Db, sql: &str, args: &[&dyn ToSql]) {
    db.with(|c| c.execute(sql, args)).unwrap();
}

/// The first column of the rows `sql` selects, as text.
pub(super) fn texts(db: &Db, sql: &str) -> Vec<String> {
    db.with(|c| c.prepare(&format!("SELECT CAST(x AS TEXT) FROM (SELECT ({sql}) AS x)"))?.query_map([], |r| r.get(0))?.collect()).unwrap()
}

/// What `sql`, which selects one column, finds, as text.
pub(super) fn column(db: &Db, sql: &str) -> Vec<String> {
    let text = |r: &rusqlite::Row<'_>| {
        Ok(match r.get_ref(0)? {
            rusqlite::types::ValueRef::Integer(n) => n.to_string(),
            v => v.as_str()?.to_owned(),
        })
    };
    db.with(|c| c.prepare(sql)?.query_map([], text)?.collect()).unwrap()
}

/// The objects written since they were last read, as `note 3`.
pub(super) fn dirty(db: &Db) -> Vec<String> {
    db.with(|c| c.prepare("SELECT kind || ' ' || id FROM sync_dirty ORDER BY 1")?.query_map([], |r| r.get(0))?.collect()).unwrap()
}

pub(super) fn forget_dirty(db: &Db) {
    run(db, "DELETE FROM sync_dirty", &[]);
}

/// Takes in everything written here since the last time.
pub(super) fn capture(db: &Db) {
    while db.capture_changes(Duration::from_secs(60)).unwrap().unwrap() {}
}

/// The value at `path` of the object `id` (known by the group), as it is told: `null` for none.
pub(super) fn value(db: &Db, kind: Kind, id: impl ToString, path: &str) -> Value {
    let id = id.to_string();
    let read = |c: &rusqlite::Connection| {
        let uid = objects::by_local(c, kind, &id).unwrap().unwrap().uid;
        snapshot::read(c, kind, &id, &uid)
    };
    db.with(read).unwrap().unwrap().values.remove(path).unwrap_or_default()
}

/// How many rows the table has.
pub(super) fn count(db: &Db, table: &str) -> i64 {
    db.with(|c| c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))).unwrap()
}

/// A device of the group, with its own database.
pub(super) struct Device {
    pub id: DeviceId,
    pub engine: Stored<Here>,
}

/// What the engine needs of the core: the database, and somewhere to tell what it did.
pub(super) struct Here {
    db: Db,
    told: Mutex<Vec<Applied>>,
}

impl Host for Here {
    fn db(&self) -> &Db {
        &self.db
    }

    fn lang(&self) -> &'static str {
        "fr"
    }

    fn applied(&self, what: Applied) {
        crate::memo_files::release(&self.db, &what.released);
        self.told.lock().unwrap().push(what);
    }
}

impl std::ops::Deref for Device {
    type Target = Db;

    fn deref(&self) -> &Db {
        &self.engine.host.db
    }
}

impl Device {
    /// `db`, whose sync is turned on as the device number `n`: the first of its group, or one that joins
    /// it.
    pub(super) fn of(db: Db, n: u32, joining: bool) -> Device {
        let mut key = [0; 32];
        key[28..].copy_from_slice(&n.to_be_bytes());
        let (id, key) = (DeviceId::of_key(&key), format!("{n:064x}"));
        db.start_device_sync(NewSync { group: GROUP, device: id, key: &key, name: &format!("Ordinateur {n}"), joining, host: None })
            .unwrap();
        Device::on(db)
    }

    /// A device whose sync is on already.
    pub(super) fn on(db: Db) -> Device {
        let id = db.device_sync_state().unwrap().unwrap().device;
        Device { id, engine: Stored::new(Here { db, told: Mutex::default() }) }
    }

    pub(super) fn first(n: u32) -> Device {
        Device::of(Db::open_in_memory().unwrap(), n, false)
    }

    pub(super) fn joining(n: u32) -> Device {
        Device::of(Db::open_in_memory().unwrap(), n, true)
    }

    /// Reads what `other` has.
    pub(super) fn read(&self, other: &Device) {
        self.try_read(other).unwrap();
    }

    pub(super) fn try_read(&self, other: &Device) -> anyhow::Result<()> {
        // What is given on the other from now on is later.
        std::thread::sleep(Duration::from_millis(2));
        other.engine.met(self.id, self.engine.read_so_far(other.id)?.as_ref())?;
        pull(&self.engine, other.id, &mut Direct(&other.engine, self.id), &mut |_| {})
    }

    /// What the transactions told since the last time.
    pub(super) fn told(&self) -> Vec<Applied> {
        std::mem::take(&mut *self.engine.host.told.lock().unwrap())
    }

    /// The name of the object `id` on every device.
    pub(super) fn uid(&self, kind: Kind, id: i64) -> String {
        self.with(|c| ids::uid_of(c, kind, &id.to_string())).unwrap().unwrap()
    }

    /// The object named `uid` here.
    pub(super) fn find(&self, kind: Kind, uid: &str) -> Option<i64> {
        self.with(|c| ids::local_of(c, kind, uid)).unwrap().map(|id| id.parse().unwrap())
    }

    /// The object that is `id` on `other`.
    pub(super) fn same(&self, other: &Device, kind: Kind, id: i64) -> i64 {
        self.find(kind, &other.uid(kind, id)).unwrap()
    }

    /// Every value of the exchanged objects that are here, as this device shows it.
    pub(super) fn shown(&self) -> BTreeMap<String, Value> {
        let named = |c: &rusqlite::Connection| {
            let mut all = BTreeMap::new();
            for k in objects::select(c, "here = 1 AND state <> '{}'", []).unwrap() {
                let values = snapshot::read(c, k.kind, k.here_as().unwrap(), &k.uid)?.unwrap().values;
                all.extend(values.into_iter().map(|(path, v)| (format!("{} {} {path}", k.kind.as_str(), k.uid), v)));
            }
            Ok(all)
        };
        self.with(named).unwrap()
    }

    /// Every value of the exchanged objects that are here, as the group knows it.
    pub(super) fn all(&self) -> BTreeMap<String, Value> {
        let known: Vec<objects::Known> = self.with(|c| Ok(objects::select(c, "here = 1 AND state <> '{}'", []).unwrap())).unwrap();
        let mut all = BTreeMap::new();
        for k in known {
            let id = k.local_id.clone().unwrap();
            let mut here = self.with(|c| snapshot::read(c, k.kind, &id, &k.uid)).unwrap().unwrap().values;
            for (path, f) in &k.state.f {
                let value = if f.l.is_some() { f.v.clone() } else { here.remove(path) };
                if let Some(value) = value.filter(|_| !f.x && !f.p) {
                    all.insert(format!("{} {} {path}", k.kind.as_str(), k.uid), value);
                }
            }
        }
        all
    }

    /// How far its numbering goes.
    pub(super) fn seq(&self) -> u64 {
        self.sync_place().unwrap().next
    }
}

/// Each of the two reads the other, twice: what the first reading made it change is told by the
/// second.
pub(super) fn sync(a: &Device, b: &Device) {
    for _ in 0..2 {
        b.read(a);
        a.read(b);
    }
}

/// A group of two, whose devices have read each other.
pub(super) fn pair() -> (Device, Device) {
    let (a, b) = (Device::first(1), Device::joining(2));
    sync(&a, &b);
    (a, b)
}

/// The title and the text of the note `id`.
pub(super) fn text_of(db: &Db, id: i64) -> (String, String) {
    let memo = db.with(|c| {
        c.query_row("SELECT m.title, b.body FROM memos m JOIN memo_bodies b ON b.memo_id = m.id WHERE m.id=?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
    });
    memo.unwrap()
}

type Asked = Box<dyn FnOnce(&Device) + Send>;

/// A device on a thread of its own: its data folder, where the attachments are, is its own too.
pub(super) struct Apart {
    ask: mpsc::Sender<Asked>,
}

impl Apart {
    pub(super) fn new(make: impl FnOnce() -> Device + Send + 'static) -> Apart {
        let (ask, asked) = mpsc::channel::<Asked>();
        std::thread::spawn(move || {
            let device = make();
            for f in asked {
                f(&device);
            }
        });
        Apart { ask }
    }

    /// Runs `f` on the device.
    pub(super) fn run<R: Send + 'static>(&self, f: impl FnOnce(&Device) -> R + Send + 'static) -> R {
        let (answer, answered) = mpsc::channel();
        self.ask.send(Box::new(move |d| answer.send(f(d)).unwrap())).unwrap();
        answered.recv().expect("the device's thread failed")
    }

    /// `to` reads what this device has.
    pub(super) fn read_by(&self, to: &Device) {
        std::thread::sleep(Duration::from_millis(2));
        let (from, reader) = (self.run(|d| d.id), to.id);
        let read = to.engine.read_so_far(from).unwrap();
        self.run(move |d| d.engine.met(reader, read.as_ref()).unwrap());
        pull(&to.engine, from, &mut Asking(self, reader), &mut |_| {}).unwrap();
    }
}

/// An [`Apart`], asked from another thread, and the device that asks.
struct Asking<'a>(&'a Apart, DeviceId);

impl Remote for Asking<'_> {
    fn changes(&mut self, since: Option<&Place>) -> anyhow::Result<Page> {
        let (reader, since) = (self.1, since.cloned());
        self.0.run(move |d| d.engine.changes(reader, since.as_ref(), PAGE_OBJECTS))
    }

    fn values(&mut self, wants: &[Want]) -> anyhow::Result<Vec<Object>> {
        let wants = wants.to_vec();
        self.0.run(move |d| d.engine.values(&wants, ANSWER_BYTES))
    }

    fn file(&mut self, sha256: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let sha256 = sha256.to_string();
        self.0.run(move |d| d.engine.file(&sha256))
    }
}

/// What the users write, and where it is.
pub(super) const TABLES: [(Kind, &str); 3] = [(Kind::Project, "projects"), (Kind::Folder, "memo_folders"), (Kind::Note, "memos")];

/// What the tables of `d` hold and the sync does not know, once everything was taken in.
pub(super) fn unnoticed(d: &Db) -> Vec<String> {
    let look = |c: &rusqlite::Connection| {
        let mut out = Vec::new();
        for (kind, table) in TABLES {
            let mut st = c.prepare(&format!("SELECT CAST(id AS TEXT) FROM {table}"))?;
            for id in st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()? {
                let name = format!("{} {id}", kind.as_str());
                let now = snapshot::read(c, kind, &id, &ids::uid_of(c, kind, &id)?.unwrap())?.unwrap();
                let Some(known) = objects::by_local(c, kind, &id).unwrap().filter(|k| !k.state.is_blank()) else {
                    out.extend(now.worth.then(|| format!("{name}: never told")));
                    continue;
                };
                if known.state.is_dead() {
                    continue;
                }
                let (now, known) = (now.reading(), known.state.f);
                for path in now.values.keys().chain(known.keys()).collect::<BTreeSet<_>>() {
                    let f = known.get(path);
                    let here = now.values.get(path).cloned().unwrap_or_else(Digest::none);
                    let told = f.map_or_else(Digest::none, |f| f.l.clone().unwrap_or_else(|| f.h.clone()));
                    if here != told && !now.apart.contains(path) && f.is_none_or(|f| !f.x) {
                        out.push(format!("{name} {path}"));
                    }
                }
            }
        }
        Ok(out)
    };
    d.with(look).unwrap()
}

/// What a test does with a result it does not look at.
pub(super) fn ignore<T>(_: T) {}

/// The user of `db` writes `body` in the note `id`.
pub(super) fn write(db: &Db, id: i64, body: &str) {
    ignore(db.update_memo(id, &MemoChange { body: Some(body), ..Default::default() }).unwrap());
}

/// The user makes the note `id` confidential, or public.
pub(super) fn lock(db: &Db, id: i64, on: bool) {
    ignore(db.update_memo(id, &MemoChange { confidential: Some(on), ..Default::default() }).unwrap());
}

pub(super) fn lock_project(db: &Db, id: i64, on: bool) {
    ignore(db.set_project_settings(id, &ProjectSettings { confidential: on, ..Default::default() }).unwrap());
}

pub(super) fn is_secret(db: &Db, id: i64) -> bool {
    db.memo_summary(id).unwrap().unwrap().confidential
}

/// Deletes the note `id` for good.
pub(super) fn erase(db: &Db, id: i64) {
    ignore(db.trash_memo(id).unwrap());
    ignore(db.permanently_delete_memo(id).unwrap());
}

/// A new project, with its context.
pub(super) fn project(db: &Db, name: &str, context: &str) -> i64 {
    let id = db.insert_project(name).unwrap();
    db.update_project(id, name, Some(context), None, None).unwrap();
    id
}

/// The folder `id`: its name, and the one it is in.
pub(super) fn folder(db: &Db, id: i64) -> (String, Option<i64>) {
    let f = db.memo_folder(id).unwrap().unwrap();
    (f.name, f.parent_id)
}

/// The titles of the notes out of the trash.
pub(super) fn titles(db: &Db) -> Vec<String> {
    column(db, "SELECT title FROM memos WHERE deleted_at IS NULL ORDER BY title, id")
}

/// The ids of all the notes, the last ones first.
pub(super) fn notes(db: &Db) -> Vec<i64> {
    column(db, "SELECT id FROM memos ORDER BY id DESC").iter().map(|id| id.parse().unwrap()).collect()
}
