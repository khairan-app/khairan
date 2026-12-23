//! What the objects of this device wait for (`sync_waits`): a project or a folder that is not here yet,
//! what a link of a text names, the content of an attachment.

use super::objects::Known;
use crate::device_sync::state::Kind;
use rusqlite::{Connection, params};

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

/// The objects that waited for the `for_kind` named `for_uid`: they do not any more.
pub(super) fn take(t: &Connection, for_kind: &str, for_uid: &str) -> rusqlite::Result<Vec<(Kind, String)>> {
    t.prepare_cached("DELETE FROM sync_waits WHERE for_kind=?1 AND for_uid=?2 RETURNING kind, uid")?
        .query_map([for_kind, for_uid], |r| Ok((Kind::parse(r.get_ref(0)?.as_str()?), r.get(1)?)))?
        .collect()
}

/// The object `kind` named `uid` is gone: it waits for nothing.
pub(super) fn forget(t: &Connection, kind: Kind, uid: &str) -> rusqlite::Result<()> {
    t.prepare_cached("DELETE FROM sync_waits WHERE kind=?1 AND uid=?2")?.execute(params![kind.as_str(), uid])?;
    Ok(())
}
