//! What the tests of the sync's database share.

use super::objects::Known;
use super::{Applied, NewSync};
use super::{ids, meetings, objects, sentences, snapshot};
use crate::db::Db;
use crate::db::links::MEMO_CONFIDENTIAL;
use crate::db::memos::{MemoChange, NewMemo};
use crate::device_sync::engine::{Host, Stored};
use crate::device_sync::exchange::{ANSWER_BYTES, Engine, PAGE_OBJECTS, Remote, Source, pull};
use crate::device_sync::memory::Direct;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::device_sync::value::Digest;
use crate::device_sync::wire::{Object, Page, Place, Want};
use crate::model::ProjectSettings;
use rusqlite::ToSql;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::AssertUnwindSafe;
use std::sync::{Mutex, mpsc};
use std::time::Duration;

pub(crate) const GROUP: &str = "00112233445566778899aabbccddeeff";

/// The device number `n` of the tests.
pub(crate) fn device(n: u32) -> DeviceId {
    DeviceId::parse(&format!("{n:08x}")).unwrap()
}

/// Turns the sync of `db` on, as the device number `n`.
pub(crate) fn turn_on(db: &Db, n: u32) {
    let key = format!("{n:064x}");
    db.start_device_sync(NewSync {
        group: GROUP,
        device: device(n),
        key: &key,
        name: "Ordinateur",
        joining: false,
        host: None,
        host_file: None,
    })
    .unwrap();
}

/// An empty database whose sync is on, as the device number `n`, nothing left to read.
pub(crate) fn synced(n: u32) -> Db {
    let db = Db::open_in_memory().unwrap();
    turn_on(&db, n);
    forget_dirty(&db);
    db
}

pub(crate) fn note_in(db: &Db, title: &str, body: &str, project: Option<i64>, folder: Option<i64>) -> i64 {
    db.insert_memo_in(&NewMemo { title, body, project_id: project, confidential: false, source: "typed" }, folder).unwrap().memo.id
}

pub(crate) fn note(db: &Db, title: &str, body: &str) -> i64 {
    note_in(db, title, body, None, None)
}

pub(crate) fn run(db: &Db, sql: &str, args: &[&dyn ToSql]) {
    db.with(|c| c.execute(sql, args)).unwrap();
}

/// The first column of the rows `sql` selects, as text.
pub(crate) fn texts(db: &Db, sql: &str) -> Vec<String> {
    db.with(|c| c.prepare(&format!("WITH found(x) AS ({sql}) SELECT CAST(x AS TEXT) FROM found"))?.query_map([], |r| r.get(0))?.collect())
        .unwrap()
}

/// The sentences of every meeting, each with the id of its meeting.
pub(super) fn sentences_of(db: &Db) -> Vec<(String, sentences::Row)> {
    let of = |id: String| {
        let rows = db.with(|c| sentences::rows(c, &id)).unwrap();
        rows.into_iter().map(move |r| (id.clone(), r))
    };
    column(db, "SELECT id FROM meetings").into_iter().flat_map(of).collect()
}

/// What `sql`, which selects one column, finds, as text.
pub(crate) fn column(db: &Db, sql: &str) -> Vec<String> {
    let text = |r: &rusqlite::Row<'_>| {
        Ok(match r.get_ref(0)? {
            rusqlite::types::ValueRef::Integer(n) => n.to_string(),
            v => v.as_str()?.to_owned(),
        })
    };
    db.with(|c| c.prepare(sql)?.query_map([], text)?.collect()).unwrap()
}

/// The objects written since they were last read, as `note 3`.
pub(crate) fn dirty(db: &Db) -> Vec<String> {
    db.with(|c| c.prepare("SELECT kind || ' ' || id FROM sync_dirty ORDER BY 1")?.query_map([], |r| r.get(0))?.collect()).unwrap()
}

pub(crate) fn forget_dirty(db: &Db) {
    run(db, "DELETE FROM sync_dirty", &[]);
}

/// Takes in everything written here since the last time.
pub(crate) fn capture(db: &Db) {
    while db.capture_changes(Duration::from_secs(60)).unwrap().unwrap().left {}
}

/// The value at `path` of the object `id` (known by the group), as it is told: `null` for none.
pub(crate) fn value(db: &Db, kind: Kind, id: impl ToString, path: &str) -> Value {
    let id = id.to_string();
    let read = |c: &rusqlite::Connection| snapshot::read(c, &id, &objects::by_local(c, kind, &id).unwrap().unwrap());
    db.with(read).unwrap().unwrap().values.remove(path).unwrap_or_default()
}

/// How many rows the table has.
pub(crate) fn count(db: &Db, table: &str) -> i64 {
    db.with(|c| c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))).unwrap()
}

/// A device of the group, with its own database.
pub(crate) struct Device {
    pub id: DeviceId,
    pub engine: Stored<Here>,
}

/// What the engine needs of the core: the database, and somewhere to tell what it did.
pub(crate) struct Here {
    db: Db,
    told: Mutex<Vec<Applied>>,
}

impl Host for Here {
    fn db(&self) -> &Db {
        may_be_killed(0);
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

/// What [`Device::all`] adds to the path of a value that waits.
pub(crate) const NOT_HERE: &str = " is not written here";

impl Device {
    /// `db`, whose sync is turned on as the device number `n`: the first of its group, or one that joins
    /// it.
    pub(crate) fn of(db: Db, n: u32, joining: bool) -> Device {
        let mut key = [0; 32];
        key[28..].copy_from_slice(&n.to_be_bytes());
        let (id, key) = (DeviceId::of_key(&key), format!("{n:064x}"));
        db.start_device_sync(NewSync {
            group: GROUP,
            device: id,
            key: &key,
            name: &format!("Ordinateur {n}"),
            joining,
            host: None,
            host_file: None,
        })
        .unwrap();
        Device::on(db)
    }

    /// A device whose sync is on already.
    pub(crate) fn on(db: Db) -> Device {
        let id = db.device_sync_state().unwrap().unwrap().device;
        Device { id, engine: Stored::new(Here { db, told: Mutex::default() }) }
    }

    pub(crate) fn first(n: u32) -> Device {
        Device::of(Db::open_in_memory().unwrap(), n, false)
    }

    pub(crate) fn joining(n: u32) -> Device {
        Device::of(Db::open_in_memory().unwrap(), n, true)
    }

    /// Reads what `other` has.
    pub(crate) fn read(&self, other: &Device) {
        self.try_read(other).unwrap();
    }

    pub(crate) fn try_read(&self, other: &Device) -> anyhow::Result<()> {
        // What is given on the other from now on is later.
        std::thread::sleep(Duration::from_millis(2));
        other.engine.met(self.id, self.engine.read_so_far(Source::Direct(other.id))?.as_ref())?;
        pull(&self.engine, Source::Direct(other.id), &mut Direct(&other.engine, self.id), &mut |_| {})
    }

    /// What the transactions told since the last time.
    pub(crate) fn told(&self) -> Vec<Applied> {
        std::mem::take(&mut *self.engine.host.told.lock().unwrap())
    }

    /// Whether it has not read the whole group yet.
    pub(crate) fn is_new(&self) -> bool {
        self.device_sync_state().unwrap().unwrap().mode.is_first_reading()
    }

    /// The name of the object `id` on every device.
    pub(crate) fn uid(&self, kind: Kind, id: impl ToString) -> String {
        self.with(|c| ids::uid_of(c, kind, &id.to_string())).unwrap().unwrap()
    }

    /// The id of the object named `uid` here.
    pub(crate) fn local(&self, kind: Kind, uid: &str) -> Option<String> {
        self.with(|c| ids::local_of(c, kind, uid)).unwrap()
    }

    /// The object named `uid` here, whose id is a number.
    pub(crate) fn find(&self, kind: Kind, uid: &str) -> Option<i64> {
        self.local(kind, uid).map(|id| id.parse().unwrap())
    }

    /// The object that is `id` on `other`.
    pub(crate) fn same(&self, other: &Device, kind: Kind, id: i64) -> i64 {
        self.find(kind, &other.uid(kind, id)).unwrap()
    }

    /// Every value of the exchanged objects that are here, as this device shows it.
    pub(crate) fn shown(&self) -> BTreeMap<String, Value> {
        let named = |c: &rusqlite::Connection| {
            let mut all = BTreeMap::new();
            for k in objects::select(c, "here = 1 AND state <> '{}'", []).unwrap() {
                for (path, value) in snapshot::read(c, k.here_as().unwrap(), &k)?.unwrap().values {
                    let told = k.state.f.get(&path).map(|f| as_told(c, &value, &f.h)).transpose()?.flatten();
                    all.insert(format!("{} {} {path}", k.kind.as_str(), k.uid), told.unwrap_or(value));
                }
            }
            Ok(all)
        };
        self.with(named).unwrap()
    }

    /// Every value of the exchanged objects that are here, as the group knows it.
    pub(crate) fn all(&self) -> BTreeMap<String, Value> {
        let known: Vec<Known> = self.with(|c| Ok(objects::select(c, "here = 1 AND state <> '{}'", []).unwrap())).unwrap();
        let mut all = BTreeMap::new();
        for k in known {
            let id = k.local_id.clone().unwrap();
            let mut here = self.with(|c| snapshot::read(c, &id, &k)).unwrap().unwrap().values;
            for (path, f) in &k.state.f {
                if f.l.is_some() && !f.x && path != super::projects::KEEP_DAYS {
                    all.insert(format!("{} {} {path}{NOT_HERE}", k.kind.as_str(), k.uid), Value::Bool(true));
                }
                let value = if f.l.is_some() { f.v.clone() } else { here.remove(path) };
                if let Some(value) = value.filter(|_| !f.x && !f.p) {
                    let told = self.with(|c| as_told(c, &value, &f.h)).unwrap();
                    let value = told.unwrap_or(value);
                    all.insert(format!("{} {} {path}", k.kind.as_str(), k.uid), value);
                }
            }
        }
        all
    }

    /// The paths of the values this device knows and its tables do not hold: they wait for something.
    pub(crate) fn waiting(&self) -> Vec<String> {
        self.all().keys().filter_map(|path| path.strip_suffix(NOT_HERE)).map(String::from).collect()
    }

    /// How far its numbering goes.
    pub(crate) fn seq(&self) -> u64 {
        self.sync_place().unwrap().next
    }
}

/// Each of the two reads the other, twice: what the first reading made it change is told by the
/// second. All they hold is then known to the sync, and all it says they hold is there.
#[track_caller]
pub(crate) fn sync(a: &Device, b: &Device) {
    for _ in 0..2 {
        b.read(a);
        a.read(b);
    }
    for d in [a, b] {
        capture(d);
        assert_eq!(unnoticed(d), [""; 0]);
    }
}

/// A group of two, whose devices have read each other.
pub(crate) fn pair() -> (Device, Device) {
    let (a, b) = (Device::first(1), Device::joining(2));
    sync(&a, &b);
    (a, b)
}

/// The title and the text of the note `id`.
pub(crate) fn text_of(db: &Db, id: i64) -> (String, String) {
    let memo = db.with(|c| {
        c.query_row("SELECT m.title, b.body FROM memos m JOIN memo_bodies b ON b.memo_id = m.id WHERE m.id=?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
    });
    memo.unwrap()
}

type Asked<T> = Box<dyn FnOnce(&mut T) + Send>;

/// A device, or a computer that has one, on a thread of its own: its data folder, where the attachments are, is its
/// own too.
pub(crate) struct Apart<T = Device> {
    ask: mpsc::Sender<Asked<T>>,
}

impl<T: 'static> Apart<T> {
    pub(crate) fn new(make: impl FnOnce() -> T + Send + 'static) -> Apart<T> {
        let (ask, asked) = mpsc::channel::<Asked<T>>();
        std::thread::spawn(move || {
            let mut one = make();
            for f in asked {
                f(&mut one);
            }
        });
        Apart { ask }
    }

    /// Runs `f` on it.
    pub(crate) fn run<R: Send + 'static>(&self, f: impl FnOnce(&mut T) -> R + Send + 'static) -> R {
        let (answer, answered) = mpsc::channel();
        self.ask.send(Box::new(move |one| answer.send(f(one)).unwrap())).unwrap();
        answered.recv().expect("the device's thread failed")
    }
}

impl Apart {
    /// `to` reads what this device has.
    pub(crate) fn read_by(&self, to: &Device) {
        std::thread::sleep(Duration::from_millis(2));
        let (from, reader) = (self.run(|d| d.id), to.id);
        let read = to.engine.read_so_far(Source::Direct(from)).unwrap();
        self.run(move |d| d.engine.met(reader, read.as_ref()).unwrap());
        pull(&to.engine, Source::Direct(from), &mut Asking(self, reader), &mut |_| {}).unwrap();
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
pub(crate) const TABLES: [(Kind, &str); 4] =
    [(Kind::Project, "projects"), (Kind::Folder, "memo_folders"), (Kind::Note, "memos"), (Kind::Meeting, "meetings")];

/// What is known of the row `id`, by the name it has everywhere.
fn known_as(c: &rusqlite::Connection, kind: Kind, id: &str) -> rusqlite::Result<Known> {
    let uid = ids::uid_of(c, kind, id)?.unwrap();
    Ok(objects::by_uid(c, kind, &uid).unwrap().unwrap_or_else(|| Known::new(kind, uid)))
}

/// Whether some of the same thing had come, not all of it: the two meet at the end of the next exchange.
fn is_unmet(known: &Known) -> bool {
    !known.here && !known.state.is_blank() && !known.state.is_dead()
}

/// What `d` holds, and had received some of, when the two have not met.
pub(crate) fn unmet(d: &Db) -> Vec<String> {
    let look = |c: &rusqlite::Connection| {
        let mut out = Vec::new();
        for (kind, table) in TABLES {
            let mut st = c.prepare(&format!("SELECT CAST(id AS TEXT) FROM {table}"))?;
            for id in st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()? {
                out.extend(is_unmet(&known_as(c, kind, &id)?).then(|| format!("{} {id}", kind.as_str())));
            }
        }
        Ok(out)
    };
    d.with(look).unwrap()
}

/// `value`, that a text reads as here, as the group knows it by `told`: a meeting that was deleted elsewhere and stays here
/// alone goes by another name, that a text which links to it gives when it is next told.
fn as_told(c: &rusqlite::Connection, value: &Value, told: &Digest) -> rusqlite::Result<Option<Value>> {
    let mut names = c.prepare(
        "SELECT n.uid, o.uid FROM sync_objects n JOIN sync_objects o ON o.local_id = n.local_id AND o.id < n.id \
         WHERE n.kind='meeting' AND n.here=1 AND o.kind='meeting' AND o.here=0",
    )?;
    let names = names.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(String, String)>>>()?;
    let text = names.iter().fold(value.to_string(), |text, (now, then)| text.replace(now, then));
    let value = serde_json::from_str(&text).unwrap();
    Ok((Digest::of(&value) == *told).then_some(value))
}

/// What the tables of `d` hold and the sync does not know, once everything was taken in.
pub(crate) fn unnoticed(d: &Db) -> Vec<String> {
    let look = |c: &rusqlite::Connection| {
        let mut out = Vec::new();
        for (kind, table) in TABLES {
            let mut st = c.prepare(&format!("SELECT CAST(id AS TEXT) FROM {table}"))?;
            for id in st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()? {
                if kind == Kind::Meeting && meetings::is_busy(c, &id)? {
                    continue;
                }
                let name = format!("{} {id}", kind.as_str());
                let known = known_as(c, kind, &id)?;
                if is_unmet(&known) {
                    continue;
                }
                // With what is known of it for this device alone, as a reading does.
                let mut read_as = known.clone();
                read_as.bring_out();
                let now = snapshot::read(c, &id, &read_as)?.unwrap();
                if known.state.is_blank() && now.worth {
                    out.push(format!("{name}: never told"));
                    continue;
                }
                // What came of it while it was listened to, before it was ever told, is merged first: at the next exchange.
                let waits = known.state.is_unread() && !known.state.q.is_empty();
                if waits || known.state.is_dead() {
                    continue;
                }
                // What nobody is to hear of is known too, for this device alone.
                let Some(state) = known.read_as() else {
                    out.push(format!("{name}: never read"));
                    continue;
                };
                let values = now.values.clone();
                let is_told = |path: &String, told: &Digest| {
                    values.get(path).map_or(Ok(false), |value| Ok::<_, rusqlite::Error>(as_told(c, value, told)?.is_some()))
                };
                let now = now.reading();
                for path in now.values.keys().chain(state.f.keys()).collect::<BTreeSet<_>>() {
                    let f = state.f.get(path);
                    let here = now.values.get(path).cloned().unwrap_or_else(Digest::none);
                    let told = f.map_or_else(Digest::none, |f| f.l.clone().unwrap_or_else(|| f.h.clone()));
                    if here != told && !now.apart.contains(path) && f.is_none_or(|f| !f.x) && !is_told(path, &told)? {
                        out.push(format!("{name} {path}"));
                    }
                }
            }
        }
        Ok(out)
    };
    d.with(look).unwrap()
}

/// A computer that is to be killed.
struct Doomed {
    db: Db,
    /// After how many more changes, in its database or on the disk.
    left: usize,
    /// How many it made on the disk, and in all when it was last looked at.
    files: u64,
    seen: u64,
}

thread_local! {
    /// The one of this thread.
    static DOOMED: RefCell<Option<Doomed>> = const { RefCell::new(None) };
}

/// What stops it.
struct Killed;

/// Somewhere a computer may be killed: before it uses its database, or makes `files` changes on the disk. It is
/// when enough was written until now.
pub(crate) fn may_be_killed(files: u64) {
    let dies = DOOMED.with_borrow_mut(|doomed| {
        let Some(it) = doomed else { return false };
        let made = it.files + it.db.with(|c| Ok(c.total_changes())).unwrap();
        it.left -= usize::from(std::mem::replace(&mut it.seen, made) != made);
        it.files += files;
        it.left == 0
    });
    if dies {
        // Not a panic a test is to hear of.
        std::panic::resume_unwind(Box::new(Killed));
    }
}

/// Runs `f`, the computer whose database is `db` being killed once it has written something `n` times. `None`: it
/// was; it may do less.
pub(crate) fn killed_after<R>(n: usize, db: &Db, f: impl FnOnce() -> R) -> Option<R> {
    let seen = db.with(|c| Ok(c.total_changes())).unwrap();
    DOOMED.set(Some(Doomed { db: db.clone(), left: n, files: 0, seen }));
    let done = std::panic::catch_unwind(AssertUnwindSafe(f));
    DOOMED.set(None);
    match done {
        Ok(done) => Some(done),
        Err(e) if e.is::<Killed>() => None,
        Err(e) => std::panic::resume_unwind(e),
    }
}

/// What a test does with a result it does not look at.
pub(crate) fn ignore<T>(_: T) {}

/// The user of `db` writes `body` in the note `id`.
pub(crate) fn write(db: &Db, id: i64, body: &str) {
    ignore(db.update_memo(id, &MemoChange { body: Some(body), ..Default::default() }).unwrap());
}

/// The user makes the note `id` confidential, or public.
pub(crate) fn lock(db: &Db, id: i64, on: bool) {
    ignore(db.update_memo(id, &MemoChange { confidential: Some(on), ..Default::default() }).unwrap());
}

pub(crate) fn lock_project(db: &Db, id: i64, on: bool) {
    ignore(db.set_project_settings(id, &ProjectSettings { confidential: on, ..Default::default() }).unwrap());
}

pub(crate) fn is_secret(db: &Db, id: i64) -> bool {
    db.memo_summary(id).unwrap().unwrap().confidential
}

/// Deletes the note `id` for good.
pub(crate) fn erase(db: &Db, id: i64) {
    ignore(db.trash_memo(id).unwrap());
    ignore(db.permanently_delete_memo(id).unwrap());
}

/// A new project, with its context.
pub(crate) fn project(db: &Db, name: &str, context: &str) -> i64 {
    let id = db.insert_project(name).unwrap();
    db.update_project(id, name, Some(context), None, None).unwrap();
    id
}

/// The folder `id`: its name, and the one it is in.
pub(crate) fn folder(db: &Db, id: i64) -> (String, Option<i64>) {
    let f = db.memo_folder(id).unwrap().unwrap();
    (f.name, f.parent_id)
}

/// The titles of the notes out of the trash.
pub(crate) fn titles(db: &Db) -> Vec<String> {
    column(db, "SELECT title FROM memos WHERE deleted_at IS NULL ORDER BY title, id")
}

/// The same, but those of the notes that are confidential.
pub(crate) fn open_titles(db: &Db) -> Vec<String> {
    column(db, &format!("SELECT title FROM memos WHERE deleted_at IS NULL AND NOT {MEMO_CONFIDENTIAL} ORDER BY title, id"))
}

/// The ids of all the notes, the last ones first.
pub(crate) fn notes(db: &Db) -> Vec<i64> {
    column(db, "SELECT id FROM memos ORDER BY id DESC").iter().map(|id| id.parse().unwrap()).collect()
}

/// Whether what `d` had said until now says too much once `act` is done; what it says from then on does not.
pub(super) fn takes_back(d: &Device, act: &dyn Fn()) -> bool {
    capture(d);
    let end = d.seq();
    act();
    capture(d);
    assert!(!d.space_says_too_much(d.seq()).unwrap());
    d.space_says_too_much(end).unwrap()
}

/// Whether the statements `write` mark the object `id` as written. Nothing of them stays.
fn marks(db: &Db, kind: Kind, id: &str, write: &str) -> bool {
    let marked = db.with(|c| {
        c.execute_batch(&format!("BEGIN; PRAGMA defer_foreign_keys=ON; DELETE FROM sync_dirty; {write};"))?;
        let one = "SELECT EXISTS (SELECT 1 FROM sync_dirty WHERE kind=?1 AND id=?2)";
        let marked = c.query_row(one, [kind.as_str(), id], |r| r.get(0));
        c.execute_batch("ROLLBACK")?;
        marked
    });
    assert!(marked.is_ok(), "{write}: {marked:?}");
    marked.unwrap()
}

/// The tables with a column `owner`, the one that says which object a row is of.
pub(super) fn tables_of(db: &Db, owner: &str) -> BTreeSet<String> {
    let all = "SELECT t.name FROM sqlite_schema t JOIN pragma_table_info(t.name) c WHERE t.type='table' AND c.name=";
    column(db, &format!("{all}'{owner}'")).into_iter().collect()
}

/// Of the tables `told`, each with the columns that stay on this computer: the other columns whose change does not mark the
/// object `id`, and those that stay whose change does. `owner`: the column that says of which object a row is.
pub(super) fn columns_marked_wrong(db: &Db, kind: Kind, id: &str, owner: &str, told: &[(&str, &[&str])]) -> Vec<String> {
    let mut wrong = Vec::new();
    for (table, stay) in told {
        for name in column(db, &format!("SELECT name FROM pragma_table_info('{table}') WHERE name NOT IN ('id', '{owner}')")) {
            let other = format!("CASE typeof({name}) WHEN 'text' THEN {name} || 'x' ELSE coalesce({name}, 0) + 1 END");
            if marks(db, kind, id, &format!("UPDATE {table} SET {name} = {other}")) == stay.contains(&name.as_str()) {
                wrong.push(format!("{table}.{name}"));
            }
        }
    }
    wrong
}

/// Which of the `tables` get or lose a row of the object `id` without marking it.
pub(super) fn rows_not_marked(db: &Db, kind: Kind, id: &str, tables: &[&str]) -> Vec<String> {
    let mut wrong = Vec::new();
    for table in tables {
        let copy = format!("CREATE TEMP TABLE was AS SELECT * FROM {table}; DELETE FROM {table}");
        if !marks(db, kind, id, &copy) {
            wrong.push(format!("{table}: a row deleted"));
        }
        if !marks(db, kind, id, &format!("{copy}; DELETE FROM sync_dirty; INSERT INTO {table} SELECT * FROM was")) {
            wrong.push(format!("{table}: a new row"));
        }
    }
    wrong
}
