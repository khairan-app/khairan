//! The first time a device reads its group: what is on both sides is put together, and nothing of either
//! goes without a word.
//!
//! - An object two devices have under one name (a copied database, a group left then joined again) holds what
//!   either says. Of two values the last written stays, the group's when nothing says when. A note is in the
//!   trash when it was there on both; one the group threw away since is asked about (`Work::write`).
//! - Once the whole group is read ([`Mode::Matching`]), a project or a folder called the same at the same
//!   place is the same one. Not before: it may be there under its own name, called something else since.
//! - Each computer keeps its own retention.
//!
//! [`Mode::Matching`]: super::objects::Mode::Matching

use super::apply::Values;
use super::objects::Known;
use super::projects::KEEP_DAYS;
use super::{folders, projects};
use crate::device_sync::stamp::{DeviceId, STEP, Seen, Stamp};
use crate::device_sync::state::{Kind, SECRET, TRASHED};
use crate::device_sync::value::Digest;
use crate::device_sync::wire::Object;
use anyhow::Result;
use rusqlite::Connection;
use serde_json::Value;
use std::collections::BTreeMap;

/// The path that says a project is archived.
pub(super) const ARCHIVED: &str = "archived";

/// Whether nothing in the tables says when the value at `path` was given.
fn is_undated(kind: Kind, path: &str) -> bool {
    matches!((kind, path), (Kind::Note, "place") | (Kind::Folder, "position") | (Kind::Project, ARCHIVED))
}

/// `known` is an object of this device from before the link, just taken in, and `theirs` the same one on
/// another: readies it for their merge. `values`: what is to be written to it. What its user gave it since the link is
/// a change like any other. The texts from before the link, with the stamp of each, as they were.
pub(super) fn meet_the_group(known: &mut Known, theirs: &Object, values: &mut Values) -> BTreeMap<String, Stamp> {
    let is_before = |s: Stamp| s.device == DeviceId::BEFORE;
    let texts = known.state.f.iter().filter(|(_, f)| is_before(f.s) && f.b.is_some());
    let texts = texts.map(|(path, f)| (path.clone(), f.s)).collect();
    for (path, f) in known.state.f.iter_mut().filter(|(_, f)| is_before(f.s)) {
        let as_old = theirs.f.get(path).map(|t| t.s).filter(|t| t.is_as_old_as(f.s));
        if is_undated(known.kind, path) {
            f.s.clock = 0;
        } else if let Some(theirs) = as_old {
            f.s.clock = theirs.clock.saturating_sub(STEP);
        }
        if f.b.is_some() {
            f.b = Some(Seen::of([f.s]));
        }
    }
    if theirs.f.is_empty() {
        // Deleted there.
        return texts;
    }
    let there = |path: &str| theirs.f.get(path).map(|f| &f.v).filter(|v| !v.is_null());
    // What is not said of a confidential project is not known.
    let locked = there(SECRET).is_some();
    for path in [TRASHED, ARCHIVED].into_iter().filter(|path| there(path).is_none() && (*path == TRASHED || !locked)) {
        if known.state.f.get(path).is_some_and(|f| is_before(f.s)) && known.state.f.remove(path).is_some_and(|f| !f.h.is_none()) {
            values.insert(path, Value::Null);
        }
    }
    texts
}

/// The project or the folder of this device, not linked yet, that is called as the one whose values are
/// `value`, at the same place.
pub(super) fn called_the_same<'v>(t: &Connection, kind: Kind, value: &dyn Fn(&str) -> Option<&'v Value>) -> Result<Option<i64>> {
    match kind {
        Kind::Project => projects::called_the_same(t, value),
        Kind::Folder => folders::called_the_same(t, value),
        Kind::Device | Kind::Note | Kind::Meeting | Kind::Unknown => Ok(None),
    }
}

/// Each computer keeps its own retention, whatever the group says: joining deletes no transcript, on this
/// computer or on the others. Called before `theirs` is merged into a project that is here.
pub(super) fn keep_ones_own(known: &mut Known, theirs: &Object) {
    if known.kind != Kind::Project || !known.here {
        return;
    }
    let mine = known.state.f.get(KEEP_DAYS);
    let held = mine.and_then(|f| f.l.clone());
    let here = match (&held, mine) {
        (Some(here), _) => here.clone(),
        (None, None) => Digest::none(),
        (None, Some(f)) if f.s.device == DeviceId::BEFORE => f.h.clone(),
        // Chosen since the sync is on.
        (None, Some(_)) => return,
    };
    let (s, given) = match theirs.f.get(KEEP_DAYS) {
        Some(f) => (f.s, f.v.clone()),
        None if held.is_some() => return,
        None => (Stamp::before(0, 0), Value::Null),
    };
    known.state.hold(KEEP_DAYS, s, &given, here);
}
