//! What the tests of the sync's database share.

use super::NewSync;
use crate::db::Db;
use crate::db::memos::NewMemo;
use crate::device_sync::stamp::DeviceId;
use rusqlite::ToSql;

pub(super) const GROUP: &str = "00112233445566778899aabbccddeeff";

/// The device number `n` of the tests.
pub(super) fn device(n: u32) -> DeviceId {
    DeviceId::parse(&format!("{n:08x}")).unwrap()
}

/// Turns the sync of `db` on, as the device number `n`.
pub(super) fn turn_on(db: &Db, n: u32) {
    let key = format!("{n:064x}");
    db.start_device_sync(NewSync { group: GROUP, device: device(n), key: &key, name: "Ordinateur", joining: false }).unwrap();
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

/// The objects written since they were last read, as `note 3`.
pub(super) fn dirty(db: &Db) -> Vec<String> {
    db.with(|c| c.prepare("SELECT kind || ' ' || id FROM sync_dirty ORDER BY 1")?.query_map([], |r| r.get(0))?.collect()).unwrap()
}

pub(super) fn forget_dirty(db: &Db) {
    run(db, "DELETE FROM sync_dirty", &[]);
}

/// Every column of every row of the tables of the sync, to compare two moments.
pub(super) fn count(db: &Db, table: &str) -> i64 {
    db.with(|c| c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))).unwrap()
}
