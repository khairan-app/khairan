//! What the tables of this device hold of an object: its values, read the same way to see what
//! changed here, to check what was just written, and to send.

use super::joining::ARCHIVED;
use super::objects::Known;
use super::projects::KEEP_DAYS;
use super::{devices, folders, meetings, notes, projects};
use crate::device_sync::stamp::Stamp;
use crate::device_sync::state::{BODY, DAY, EXTRACTS, IMPORT, Kind, PROJECT, Reading, SECRET, TRASHED, typed};
use crate::device_sync::transcript::Told;
use crate::device_sync::value::Digest;
use crate::inbound::text::fitted_line;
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
    /// The values that something else took some of away, as they were before ([`Reading::whole`]).
    whole: BTreeMap<String, Digest>,
    /// It holds something the user would look for on another device: what never did is not shared.
    pub worth: bool,
    /// It is confidential.
    pub locked: bool,
    /// What it was in was deleted here, and the user did not move it since ([`Reading::fell_out`]).
    pub fell_out: bool,
    /// Of a meeting: its sentences that were exchanged, once this reading is; `None` when it may not say.
    pub told: Option<Told>,
    /// When it was last changed, in milliseconds.
    at: i64,
    /// When the values that have an instant of their own were given.
    instants: BTreeMap<String, i64>,
    /// The values that matter more than others given at the same instant, and how much.
    ranks: BTreeMap<String, u16>,
    /// The actions and the decisions that only a summary says.
    typed_by_nobody: BTreeSet<String>,
    /// Of what was imported from a file: when that was written, and when it was imported here, in milliseconds.
    file: Option<(i64, i64)>,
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

    /// The value at `path` was `whole`, before something else took some of it away.
    pub(super) fn is_left_of(&mut self, path: impl Into<String>, whole: &Value) {
        self.whole.insert(path.into(), Digest::of(whole));
    }

    /// It was imported at `imported` from a file written at `exported`.
    pub(super) fn came_from_a_file(&mut self, exported: &str, imported: &str) {
        // The first by another computer's clock: when that one was ahead, nothing is of between the two.
        self.file = millis(exported).zip(millis(imported));
    }

    /// What `withheld` selects does not leave this device.
    pub(super) fn keep_apart(&mut self, withheld: impl Fn(&str) -> bool) {
        self.apart.extend(self.values.extract_if(.., |path, _| withheld(path)).map(|(path, _)| path));
    }

    /// The value at `path` matters more than another given at the same instant, before the sync was turned
    /// on: the higher, the more.
    pub(super) fn rank(&mut self, path: impl Into<String>, rank: u16) {
        self.ranks.insert(path.into(), rank);
    }

    /// The user typed nothing of the action or the decision at `path`, that a summary says.
    pub(super) fn nobody_typed(&mut self, path: impl Into<String>) {
        self.typed_by_nobody.insert(path.into());
    }

    /// The stamp of the value at `path`, given at `s` where there was none: what a summary says there, and nobody typed, may
    /// have been said, then corrected, on a device that did not tell this one.
    pub(super) fn first_given(&self, path: &str, s: Stamp) -> Stamp {
        if self.typed_by_nobody.contains(path) { s.typed_by_nobody() } else { s }
    }

    /// The stamp of the value at `path`, given before the sync was turned on.
    pub(super) fn before(&self, path: &str) -> Stamp {
        let at = self.instants.get(path).copied().unwrap_or(self.at);
        // It was not here between the two: what seems to be of then was in the file.
        let at = self.file.filter(|(exported, imported)| (exported..=imported).contains(&&at)).map_or(at, |(exported, _)| exported);
        let s = Stamp::before(at, self.ranks.get(path).copied().unwrap_or(0));
        // Another device may still have it whole.
        if self.whole.contains_key(path) { s.follow() } else { s }
    }

    /// When the user last wrote the value at `path`, that this computer never told though it knows the object: a passage that
    /// showed nothing, until a sentence came back. Nobody typed anything then. `None`: another value, which was just given.
    pub(super) fn was_written_at(&self, path: &str) -> Option<i64> {
        self.instants.get(path).copied().filter(|_| path.starts_with(EXTRACTS))
    }

    /// The stamp of what a file says at `path`: as old as the file, wherever and whenever it is imported. `None`:
    /// nothing was imported, or whoever did said it (where it goes, whether it is confidential).
    pub(super) fn of_the_file(&self, path: &str) -> Option<Stamp> {
        let is_the_users = matches!(path, IMPORT | PROJECT | SECRET | TRASHED | ARCHIVED | KEEP_DAYS);
        self.file.filter(|_| !is_the_users).map(|_| self.before(path))
    }

    /// What tells whether something changed.
    pub(super) fn reading(&self) -> Reading {
        Reading {
            values: self.values.iter().map(|(path, v)| (path.clone(), Digest::of(v))).collect(),
            apart: self.apart.clone(),
            whole: self.whole.clone(),
            typed: self.values.iter().filter_map(|(path, v)| Some((path.clone(), typed(path, v)?))).collect(),
            day_text: self.values.get(DAY).and(self.values.get(BODY)).and_then(Value::as_str).map(String::from),
            locked: self.locked,
            fell_out: self.fell_out,
        }
    }
}

/// The object `known`, whose row is `id`, as the tables hold it; `None`: it is not there.
pub(super) fn read(t: &Connection, id: &str, known: &Known) -> rusqlite::Result<Option<Snapshot>> {
    match known.kind {
        Kind::Device => devices::read(t, id),
        Kind::Project => projects::read(t, id, &known.uid),
        Kind::Folder => folders::read(t, id),
        Kind::Note => notes::read(t, id, &known.uid),
        Kind::Meeting => meetings::read(t, id, known),
        // Of another version.
        Kind::Unknown => Ok(None),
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

/// Whether the note or the meeting `id` is there, out of the trash.
pub(super) fn is_live(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<bool> {
    let table = match kind {
        Kind::Note => "memos",
        Kind::Meeting => "meetings",
        Kind::Device | Kind::Project | Kind::Folder | Kind::Unknown => return Ok(false),
    };
    t.prepare_cached(&format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id=?1 AND deleted_at IS NULL)"))?.query_row([id], |r| r.get(0))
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

/// A short text of the tables as another device accepts it, on one line of `max` characters at most; none
/// when it is empty.
pub(super) fn line(s: Option<String>, max: usize) -> Value {
    s.and_then(|s| fitted_line(&s, max)).map_or(Value::Null, Value::String)
}

/// An object of these members, without those that have no value.
pub(super) fn object<const N: usize>(members: [(&str, Value); N]) -> Value {
    Value::Object(members.into_iter().filter(|(_, v)| !v.is_null()).map(|(key, v)| (key.to_string(), v)).collect())
}

/// A flag: `true`, or nothing.
pub(super) fn flag(on: bool) -> Value {
    if on { Value::Bool(true) } else { Value::Null }
}
