//! The note of the day is one on every device (`docs/contracts.md` §10): only one live note has a day, and two texts of
//! it written apart are put together ([`crate::day_text`]).

use super::apply::{Met, Values, Work};
use super::capture;
use super::ids;
use super::objects::{self, Counters, Known};
use crate::day_text::{self, Text};
use crate::db::links::MEMO_CONFIDENTIAL;
use crate::device_sync::state::{Absorbed, BODY, DAY, Field, Kind, Side};
use crate::device_sync::value::Digest;
use crate::device_sync::wire::Object;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Transaction};
use serde_json::Value;
use std::collections::BTreeMap;

/// Names the notes of a day written here and not read yet: one that arrives for the same day is then found to be the
/// same, instead of taking their name.
pub(super) fn name_the_unnamed(t: &Transaction<'_>) -> rusqlite::Result<()> {
    let unnamed = t
        .prepare_cached("SELECT id FROM memos WHERE day IS NOT NULL AND deleted_at IS NULL AND uid IS NULL")?
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for id in unnamed {
        ids::uid_of(t, Kind::Note, &id.to_string())?;
    }
    Ok(())
}

/// What orders the claims of one day: a confidential note before any other, so that what is typed under a lock stays
/// there, then the name, the same on every device.
fn rank<'a>(t: &Connection, row: i64, uid: &'a str) -> rusqlite::Result<(bool, &'a str)> {
    let secret: bool = t.prepare_cached(&format!("SELECT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1"))?.query_row([row], |r| r.get(0))?;
    Ok((!secret, uid))
}

/// The row of the note of `day` out of the trash, but `besides`.
fn holder(t: &Connection, day: &str, besides: i64) -> rusqlite::Result<Option<i64>> {
    t.prepare_cached("SELECT id FROM memos WHERE day=?1 AND deleted_at IS NULL AND id<>?2")?
        .query_row((day, besides), |r| r.get(0))
        .optional()
}

/// The live notes that gave their day up on this device, each with its row, its name and that day.
pub(super) fn set_aside_claims(t: &Connection) -> rusqlite::Result<Vec<(i64, String, String)>> {
    t.prepare_cached(
        "SELECT m.id, o.uid, o.day FROM (SELECT uid, local_id, coalesce(state ->> '$.f.day.v', own ->> '$.f.day.v') AS day \
         FROM sync_objects WHERE kind='note' AND here=1 AND (pending=1 OR own IS NOT NULL)) o \
         JOIN memos m ON m.id = CAST(o.local_id AS INTEGER) WHERE o.day IS NOT NULL AND m.day IS NULL AND m.deleted_at IS NULL",
    )?
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
    .collect()
}

/// The note `row` gives its day up. Its claim is kept, for this device alone: nobody hears of it. `false`: it is not read
/// yet, and keeps it for now.
fn set_aside(t: &Connection, counters: &mut Counters, row: i64) -> Result<bool> {
    let id = row.to_string();
    // What was written in it is read first. While the group is read for the first time, what it does not know waits.
    if !counters.mode.is_first_reading() {
        capture::capture(t, counters, Kind::Note, &id)?;
    }
    let day: Option<String> = t.prepare_cached("SELECT day FROM memos WHERE id=?1")?.query_row([row], |r| r.get(0))?;
    let known = objects::by_local(t, Kind::Note, &id)?;
    if counters.mode.is_first_reading() && known.as_ref().is_none_or(|k| k.state.is_unread() && !k.is_apart()) {
        return Ok(false);
    }
    t.prepare_cached("UPDATE memos SET day=NULL WHERE id=?1")?.execute([row])?;
    if let (Some(mut known), Some(day)) = (known, day) {
        known.claim_day(&day);
        known.save(t, counters, false)?;
    }
    Ok(true)
}

/// Gives each day to the note that comes first of those that claim it, as they are now: whatever changed, here or
/// elsewhere, and in whatever order. The rows of those that changed.
pub(super) fn choose(t: &Connection, counters: &mut Counters) -> Result<Vec<i64>> {
    let mut changed = Vec::new();
    if counters.mode.is_first_reading() {
        return Ok(changed);
    }
    let mut days: BTreeMap<String, Vec<(i64, String)>> = BTreeMap::new();
    for (row, uid, day) in set_aside_claims(t)? {
        days.entry(day).or_default().push((row, uid));
    }
    for (day, claims) in days {
        let has_it = holder(t, &day, 0)?;
        let mut first: Option<(i64, (bool, &str))> = None;
        for (row, uid) in &claims {
            let at = rank(t, *row, uid)?;
            if first.is_none_or(|(_, best)| at < best) {
                first = Some((*row, at));
            }
        }
        let Some((row, at)) = first else { continue };
        if let Some(has_it) = has_it {
            let name = ids::uid_of(t, Kind::Note, &has_it.to_string())?.unwrap_or_default();
            if at >= rank(t, has_it, &name)? || !set_aside(t, counters, has_it)? {
                continue;
            }
            changed.push(has_it);
        }
        t.prepare_cached("UPDATE memos SET day=?2 WHERE id=?1")?.execute((row, &day))?;
        if let Some(mut known) = objects::by_local(t, Kind::Note, &row.to_string())? {
            known.holds_its_day();
            known.save(t, counters, false)?;
        }
        changed.push(row);
    }
    Ok(changed)
}

/// Before the note `row` comes out of the trash: when another one has its day, it comes out without, and claims it.
pub(in crate::db) fn leave_the_trash(t: &Connection, row: i64) -> Result<()> {
    let day: Option<Option<String>> =
        t.prepare_cached("SELECT day FROM memos WHERE id=?1 AND deleted_at IS NOT NULL")?.query_row([row], |r| r.get(0)).optional()?;
    let Some(day) = day.flatten() else { return Ok(()) };
    if holder(t, &day, row)?.is_none() {
        return Ok(());
    }
    if let Some(mut counters) = Counters::load(t)?
        && set_aside(t, &mut counters, row)?
    {
        counters.save(t)?;
        return Ok(());
    }
    t.prepare_cached("UPDATE memos SET day=NULL WHERE id=?1")?.execute([row])?;
    Ok(())
}

/// Whether the note `known`, row `id`, `secret` or not, may be written as the note of `day`: the one that has it gives it
/// up when this one comes first.
pub(super) fn take(w: &mut Work<'_>, known: &Known, id: i64, day: &str, secret: bool) -> Result<bool> {
    let Some(has_it) = holder(w.t, day, id)? else { return Ok(true) };
    let Some(uid) = ids::uid_of(w.t, Kind::Note, &has_it.to_string())? else { return Ok(false) };
    if (!secret, known.uid.as_str()) >= rank(w.t, has_it, &uid)? || !set_aside(w.t, w.counters, has_it)? {
        return Ok(false);
    }
    w.out.notes.insert(has_it);
    Ok(true)
}

/// Before the note `known` is written: the day it has is claimed again, so that losing it to another is not said as a
/// change of the user's.
pub(super) fn keep_claim(t: &Transaction<'_>, known: &Known, values: &mut Values) -> rusqlite::Result<()> {
    if known.kind != Kind::Note || values.is_empty() || values.has(DAY) {
        return Ok(());
    }
    let Some(id) = known.here_as() else { return Ok(()) };
    let day: Option<Option<String>> = t.prepare_cached("SELECT day FROM memos WHERE id=?1")?.query_row([id], |r| r.get(0)).optional()?;
    if let Some(day) = day.flatten() {
        values.insert(DAY, Value::String(day));
    }
    Ok(())
}

/// The text of a note of the day of which neither version was written from the other: the two are put together, when
/// they can be, instead of one going to a copy. `before` are the fields as they were, `mine` the values here.
pub(super) fn put_together(
    counters: &mut Counters,
    met: &mut Met,
    o: &Object,
    before: &BTreeMap<String, Field>,
    mine: &BTreeMap<String, Value>,
    done: &mut Absorbed,
) -> Result<()> {
    if met.known.kind != Kind::Note || !met.known.state.f.get(DAY).is_some_and(|f| !f.h.is_none()) {
        return Ok(());
    }
    let Some(at) = done.lost.iter().position(|lost| lost.path == BODY) else { return Ok(()) };
    let lost = &done.lost[at];
    if met.known.state.went(BODY, lost.s) {
        return Ok(());
    }
    let (Some(was), Some(theirs)) = (before.get(BODY), o.f.get(BODY)) else { return Ok(()) };
    let text = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or_default().to_string();
    let (here, there) = (text(mine.get(BODY)), text(Some(&theirs.v)));
    let (known_here, mut known_there) = (was.known(), theirs.b.clone().unwrap_or_default());
    known_there.add(theirs.s);
    let merged = day_text::merge(
        &Text { text: &here, a: was.a.as_ref(), b: &known_here },
        &Text { text: &there, a: theirs.a.as_ref(), b: &known_there },
    );
    let Some(merged) = merged else { return Ok(()) };
    let stays = if lost.side == Side::Mine { &there } else { &here };
    let is_the_later = merged.text == *stays;
    done.lost.remove(at);
    if is_the_later {
        return Ok(());
    }
    done.taken.retain(|path| path != BODY);
    // Never `follow`: whoever knew only the later of the two would pass for knowing this one.
    let s = counters.stamp();
    let value = Value::String(merged.text);
    if let Some(f) = met.known.state.f.get_mut(BODY) {
        let mut known = f.known();
        known.add(s);
        (f.s, f.h, f.a, f.e) = (s, Digest::of(&value), merged.a, value.as_str().and_then(day_text::kept));
        (f.b, f.p, f.l, f.v) = (Some(known), was.p, None, None);
    }
    met.values.insert(BODY, value);
    met.news = true;
    Ok(())
}
