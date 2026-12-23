//! What the objects of this device wait for (`sync_waits`): a project or a folder that is not here yet,
//! what a link of a text names, the content of an attachment.

use super::objects::Known;
use crate::device_sync::state::Kind;
use rusqlite::{Connection, Row, params};

/// The kind of what is waited for when it is the content of an attachment, named by its SHA-256.
pub(super) const CONTENT: &str = "content";

/// `known` waits for the `for_kind` named `for_uid`.
pub(super) fn add(t: &Connection, for_kind: &str, for_uid: &str, known: &Known) -> rusqlite::Result<()> {
    t.prepare_cached("INSERT INTO sync_waits (for_kind, for_uid, kind, uid) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING")?.execute([
        for_kind,
        for_uid,
        known.kind.as_str(),
        &known.uid,
    ])?;
    Ok(())
}

/// An object that waits for something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Wait {
    for_kind: String,
    for_uid: String,
    pub kind: Kind,
    pub uid: String,
}

fn wait_row(r: &Row<'_>) -> rusqlite::Result<Wait> {
    Ok(Wait { for_kind: r.get(0)?, for_uid: r.get(1)?, kind: Kind::parse(r.get_ref(2)?.as_str()?), uid: r.get(3)? })
}

/// What waits for the `for_kind` named `for_uid`.
pub(super) fn of(t: &Connection, for_kind: &str, for_uid: &str) -> rusqlite::Result<Vec<Wait>> {
    t.prepare_cached("SELECT for_kind, for_uid, kind, uid FROM sync_waits WHERE for_kind=?1 AND for_uid=?2")?
        .query_map([for_kind, for_uid], wait_row)?
        .collect()
}

/// What waits for an object that is here: it could not be written again when that one came, or the
/// application stopped before.
pub(super) fn late(t: &Connection) -> rusqlite::Result<Vec<Wait>> {
    t.prepare_cached(
        "SELECT w.for_kind, w.for_uid, w.kind, w.uid FROM sync_waits w \
         JOIN sync_objects o ON o.kind = w.for_kind AND o.uid = w.for_uid WHERE o.here = 1",
    )?
    .query_map([], wait_row)?
    .collect()
}

/// `wait` is over: what was waited for is here.
pub(super) fn over(t: &Connection, wait: &Wait) -> rusqlite::Result<()> {
    t.prepare_cached("DELETE FROM sync_waits WHERE for_kind=?1 AND for_uid=?2 AND kind=?3 AND uid=?4")?.execute([
        &wait.for_kind,
        &wait.for_uid,
        wait.kind.as_str(),
        &wait.uid,
    ])?;
    Ok(())
}

/// Nothing is to wait for the `for_kind` named `for_uid`.
pub(super) fn nothing_for(t: &Connection, for_kind: &str, for_uid: &str) -> rusqlite::Result<()> {
    t.prepare_cached("DELETE FROM sync_waits WHERE for_kind=?1 AND for_uid=?2")?.execute([for_kind, for_uid])?;
    Ok(())
}

/// The object `kind` named `uid` is gone: it waits for nothing.
pub(super) fn forget(t: &Connection, kind: Kind, uid: &str) -> rusqlite::Result<()> {
    t.prepare_cached("DELETE FROM sync_waits WHERE kind=?1 AND uid=?2")?.execute(params![kind.as_str(), uid])?;
    Ok(())
}
