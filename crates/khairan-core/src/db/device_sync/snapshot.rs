//! What the tables of this device hold of an object: its values, read the same way to see what
//! changed here, to check what was just written, and to send.

use super::{devices, folders, notes, projects};
use crate::device_sync::stamp::Stamp;
use crate::device_sync::state::{Kind, Reading};
use crate::device_sync::value::Digest;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// An object as the tables hold it.
#[derive(Debug, Default)]
pub(super) struct Snapshot {
    /// The values, by path; one that is not there has none.
    pub values: BTreeMap<String, Value>,
    /// The paths of what may not leave this device: never in `values`.
    pub apart: BTreeSet<String>,
    /// It holds something the user would look for on another device: what never did is not shared.
    pub worth: bool,
    /// It is confidential.
    pub locked: bool,
    /// When it was last changed, in milliseconds.
    at: i64,
    /// When the values that have an instant of their own were given.
    instants: BTreeMap<String, i64>,
}

impl Snapshot {
    /// An object last changed at `at` (as the tables write it), `locked` when it is confidential: then
    /// nobody would look for it elsewhere.
    pub(super) fn of(at: &str, locked: bool) -> Snapshot {
        Snapshot { at: millis(at).unwrap_or(0), locked, worth: !locked, ..Default::default() }
    }

    /// Its value at `path`; `null` is none.
    pub(super) fn set(&mut self, path: impl Into<String>, value: Value) {
        if !value.is_null() {
            self.values.insert(path.into(), value);
        }
    }

    /// [`Snapshot::set`] for a value given at `at`, which the object's own last change may not count.
    pub(super) fn set_at(&mut self, path: impl Into<String>, value: Value, at: &str) {
        let path = path.into();
        if let Some(at) = millis(at) {
            self.instants.insert(path.clone(), at);
        }
        self.set(path, value);
    }

    /// The stamp of the value at `path`, given before the sync was turned on.
    pub(super) fn before(&self, path: &str) -> Stamp {
        Stamp::before(self.instants.get(path).copied().unwrap_or(self.at), 0)
    }

    /// What tells whether something changed.
    pub(super) fn reading(&self) -> Reading {
        Reading {
            values: self.values.iter().map(|(path, v)| (path.clone(), Digest::of(v))).collect(),
            apart: self.apart.clone(),
            locked: self.locked,
        }
    }
}

/// The object `id`, named `uid`, as the tables hold it; `None`: it is not there.
pub(super) fn read(t: &Connection, kind: Kind, id: &str, uid: &str) -> rusqlite::Result<Option<Snapshot>> {
    match kind {
        Kind::Device => devices::read(t, id),
        Kind::Project => projects::read(t, id, uid),
        Kind::Folder => folders::read(t, id),
        Kind::Note => notes::read(t, id, uid),
        // Meetings come later; the rest is of another version.
        Kind::Meeting | Kind::Unknown => Ok(None),
    }
}

/// Whether the object `id` is confidential, read for itself: what is sent is decided in the
/// transaction that reads it.
pub(super) fn is_locked(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<bool> {
    let sql = match kind {
        Kind::Project => "SELECT confidential <> 0 FROM projects WHERE id=?1".to_string(),
        Kind::Folder => "SELECT f.private <> 0 OR coalesce((SELECT p.confidential <> 0 FROM projects p WHERE p.id = f.project_id), 0) \
                         FROM memo_folders f WHERE f.id=?1"
            .to_string(),
        Kind::Note => format!("SELECT {} FROM memos WHERE id=?1", crate::db::links::MEMO_CONFIDENTIAL),
        Kind::Meeting => "SELECT confidential <> 0 FROM meetings WHERE id=?1".to_string(),
        Kind::Device | Kind::Unknown => return Ok(false),
    };
    Ok(t.prepare_cached(&sql)?.query_row([id], |r| r.get(0)).optional()?.unwrap_or(false))
}

/// The instant `at`, as the tables write it, in milliseconds.
fn millis(at: &str) -> Option<i64> {
    khairan_protocol::parse_rfc3339(at).map(|t| t.timestamp().as_millisecond())
}

/// An instant of the tables as devices exchange it: in UTC, to the second. `null` when it cannot be
/// read.
pub(super) fn instant(at: &str) -> Value {
    khairan_protocol::parse_rfc3339(at).map_or(Value::Null, |t| Value::String(crate::db::utc_rfc3339(t.timestamp())))
}

/// A text of the tables, none when it is empty.
pub(super) fn text(s: String) -> Value {
    if s.is_empty() { Value::Null } else { Value::String(s) }
}

/// A flag: `true`, or nothing.
pub(super) fn flag(on: bool) -> Value {
    if on { Value::Bool(true) } else { Value::Null }
}
