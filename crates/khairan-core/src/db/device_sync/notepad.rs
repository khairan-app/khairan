//! The lines of a meeting's notepad.

use super::apply::Values;
use super::ids::{self, Part, nth_part_uid};
use super::objects::Known;
use super::sentences::{cut, milliseconds, seconds};
use super::snapshot::{Snapshot, instant, line, object};
use super::{links, waits};
use crate::db::links::cites_confidential;
use crate::db::shares::local_text;
use crate::device_sync::state::LINES;
use crate::inbound::device_sync::{MAX_LINE_CHARS, MAX_WORD_CHARS};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// A line as its table holds it.
struct Line {
    row: i64,
    ts: String,
    text: String,
    source: Option<String>,
    at: Option<f64>,
    is_mark: bool,
}

impl Line {
    /// Nothing is written in it.
    fn is_blank(&self) -> bool {
        !self.is_mark && self.text.trim().is_empty()
    }

    /// What the group is told of it.
    fn told(self, t: &Connection) -> rusqlite::Result<Value> {
        Ok(object([
            ("ts", instant(&self.ts)),
            ("at", milliseconds(self.at).map_or(Value::Null, Value::from)),
            ("kind", Value::from(if self.is_mark { "mark" } else { "text" })),
            ("source", line(self.source, MAX_WORD_CHARS)),
            ("text", Value::String(cut(links::to_portable(t, &self.text)?, MAX_LINE_CHARS))),
        ]))
    }
}

/// The lines of the notepad of the meeting `id`, but the private ones: these never leave.
fn lines_of(t: &Connection, id: &str) -> rusqlite::Result<Vec<Line>> {
    t.prepare_cached(
        "SELECT id, coalesce(ts, ''), coalesce(text, ''), source, at_s, kind = 'mark' FROM notes \
         WHERE meeting_id=?1 AND private = 0 ORDER BY id",
    )?
    .query_map([id], |r| Ok(Line { row: r.get(0)?, ts: r.get(1)?, text: r.get(2)?, source: r.get(3)?, at: r.get(4)?, is_mark: r.get(5)? }))?
    .collect()
}

/// Adds to `s` the lines of the notepad of the meeting `id`, which the group names `uid`. One that cites something
/// confidential does not leave either. But in a confidential meeting all are read: nothing of it leaves, and what
/// is typed there keeps it so ([`crate::device_sync::state::ObjectState::has_private`]).
pub(super) fn read(t: &Connection, id: &str, uid: &str, s: &mut Snapshot) -> rusqlite::Result<()> {
    for line in lines_of(t, id)? {
        if !s.locked && cites_confidential(t, &line.text)? {
            // Without a name, it was never told: another device's of the same second is another line.
            s.apart.extend(ids::known_part(t, Part::Line, line.row)?.map(|(uid, _)| format!("{LINES}{uid}")));
            continue;
        }
        let when = instant(&line.ts);
        let path = format!("{LINES}{}", ids::part_uid(t, Part::Line, line.row, uid, &[when.as_str().unwrap_or_default()])?);
        if !line.is_blank() {
            let ts = line.ts.clone();
            s.set_at(path, line.told(t)?, &ts);
        }
    }
    Ok(())
}

/// The lines of the notepad of the meeting `id` that have a name in the group and stay here for what they cite, as they would
/// be told.
pub(super) fn held_back(t: &Connection, id: &str) -> rusqlite::Result<BTreeMap<String, Value>> {
    let mut held = BTreeMap::new();
    for line in lines_of(t, id)? {
        if cites_confidential(t, &line.text)?
            && let Some((uid, _)) = ids::known_part(t, Part::Line, line.row)?
        {
            held.insert(format!("{LINES}{uid}"), line.told(t)?);
        }
    }
    Ok(held)
}

/// Whether the meeting `id` has a line that never left this computer.
pub(super) fn holds_a_line_back(t: &Connection, id: &str) -> rusqlite::Result<bool> {
    let lines: Vec<(String, bool)> = t
        .prepare_cached(
            "SELECT n.text, n.private <> 0 FROM notes n JOIN meetings m ON m.id = n.meeting_id \
             WHERE n.meeting_id=?1 AND trim(coalesce(n.text, '')) <> '' AND (n.private <> 0 OR m.confidential = 0)",
        )?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (text, is_private) in lines {
        if is_private || cites_confidential(t, &text)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A line of the notepad: its row, when it was written, and at which second of the recording.
struct Typed {
    row: i64,
    ts: Option<String>,
    at: Option<f64>,
}

/// The line named `uid` of the meeting `id`.
fn row_of(t: &Connection, id: &str, uid: &str) -> rusqlite::Result<Option<Typed>> {
    let Some(row) = ids::part_local(t, Part::Line, uid)? else { return Ok(None) };
    t.prepare_cached("SELECT ts, at_s FROM notes WHERE id=?1 AND meeting_id=?2")?
        .query_row(params![row, id], |r| Ok(Typed { row, ts: r.get(0)?, at: r.get(1)? }))
        .optional()
}

/// Writes the lines of `values` in the notepad of the meeting `known`, whose row is `id`.
pub(super) fn write(t: &Connection, known: &Known, id: &str, values: &Values) -> rusqlite::Result<()> {
    let mut new = Vec::new();
    for (uid, line) in values.members(LINES) {
        let Some(Typed { row, ts, at }) = row_of(t, id, uid)? else {
            if !line.is_null() {
                new.push((uid, line));
            }
            continue;
        };
        if line.is_null() {
            t.prepare_cached("DELETE FROM notes WHERE id=?1")?.execute([row])?;
            continue;
        }
        let when = ts.as_deref().map_or(Value::Null, instant);
        let place = line.get("at").and_then(Value::as_i64);
        t.prepare_cached("UPDATE notes SET ts=?2, at_s=?3, kind=?4, source=?5, text=?6 WHERE id=?1")?.execute(params![
            row,
            // Told to the second, and to the millisecond: more precise here, it stays as it is.
            if line.get("ts").unwrap_or(&Value::Null) == &when { ts } else { said_at(line) },
            if milliseconds(at) == place { at } else { seconds(place) },
            word(line, "kind"),
            word(line, "source"),
            localized(t, known, line)?,
        ])?;
    }
    in_the_order_typed(&known.uid, &mut new);
    for (uid, line) in new {
        add(t, known, id, uid, line)?;
    }
    Ok(())
}

fn word<'a>(line: &'a Value, key: &str) -> Option<&'a str> {
    line.get(key).and_then(Value::as_str)
}

fn said_at(line: &Value) -> Option<String> {
    word(line, "ts").map(local_text)
}

/// The text of `line` with the address of what is here; the meeting waits for the rest.
fn localized(t: &Connection, known: &Known, line: &Value) -> rusqlite::Result<String> {
    let local = links::to_local(t, 0, word(line, "text").unwrap_or_default())?;
    for (kind, uid) in &local.waits {
        waits::add(t, kind, uid, known)?;
    }
    Ok(local.text)
}

/// Adds `line`, named `uid`, to the notepad of the meeting `known`, whose row is `id`.
pub(super) fn add(t: &Connection, known: &Known, id: &str, uid: &str, line: &Value) -> rusqlite::Result<()> {
    t.prepare_cached("INSERT INTO notes (meeting_id, ts, at_s, kind, source, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?.execute(params![
        id,
        said_at(line),
        seconds(line.get("at").and_then(Value::as_i64)),
        word(line, "kind"),
        word(line, "source"),
        localized(t, known, line)?,
    ])?;
    ids::name_part(t, Part::Line, t.last_insert_rowid(), &known.uid, uid)
}

/// Sorts the lines received of the meeting named `owner` as they were typed. Those of one second (all of
/// them, in a recording imported with its notes) are named after their rank.
fn in_the_order_typed(owner: &str, lines: &mut [(&str, &Value)]) {
    let mut alike: HashMap<&str, usize> = HashMap::new();
    for (_, line) in lines.iter() {
        *alike.entry(word(line, "ts").unwrap_or_default()).or_default() += 1;
    }
    let mut ranks: HashMap<String, usize> = HashMap::new();
    for (ts, n) in alike.into_iter().filter(|(_, n)| *n > 1) {
        // Some of that second may be gone, or here already.
        let named = (0_u32..).take(4 * n + 16).map(|rank| nth_part_uid(Part::Line, owner, rank, &[ts]));
        ranks.extend(named.enumerate().map(|(rank, uid)| (uid, rank)));
    }
    lines.sort_by_cached_key(|(uid, line)| {
        (word(line, "ts").unwrap_or_default().to_string(), ranks.get(*uid).copied().unwrap_or(usize::MAX), (*uid).to_string())
    });
}

/// Reads again the lines of the meeting `known`, whose row is `id`, that name something that was not here:
/// what has arrived gets its address, the meeting waits for the rest. Whether one changed.
pub(super) fn relink(t: &Connection, known: &Known, id: &str) -> rusqlite::Result<bool> {
    let lines: Vec<(i64, String)> = t
        .prepare_cached("SELECT id, text FROM notes WHERE meeting_id=?1 AND text LIKE '%/~%'")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = false;
    for (row, text) in lines {
        let local = links::to_local(t, 0, &text)?;
        for (kind, uid) in &local.waits {
            waits::add(t, kind, uid, known)?;
        }
        if local.text != text {
            t.prepare_cached("UPDATE notes SET text=?2 WHERE id=?1")?.execute(params![row, local.text])?;
            changed = true;
        }
    }
    Ok(changed)
}
