//! The folders of notes.

use super::apply::{Values, Work};
use super::capture::capture;
use super::objects::{self, Known};
use super::snapshot::{Snapshot, instant, is_locked, text};
use super::{ids, waits};
use crate::db::memo_folders::{MAX_FOLDER_DEPTH, depth, height, move_notes, same_name, siblings, subtree, subtree_sql};
use crate::device_sync::state::{Kind, PLACE};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// The folder `id`. It has no lock of its own: under that of its project, and once it has left it, nothing of
/// it is told.
pub(super) fn read(t: &Connection, id: &str) -> rusqlite::Result<Option<Snapshot>> {
    type Row = (Option<i64>, Option<i64>, String, i64, String, bool, Option<String>);
    let row: Option<Row> = t
        .prepare_cached(
            "SELECT f.parent_id, f.project_id, f.name, f.position, f.created_at, f.private <> 0 OR coalesce(p.confidential, 0) <> 0, f.updated_at \
             FROM memo_folders f LEFT JOIN projects p ON p.id = f.project_id WHERE f.id=?1",
        )?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
        .optional()?;
    let Some((parent, project, name, position, created, locked, updated)) = row else { return Ok(None) };
    let mut s = Snapshot::of(updated.as_ref().unwrap_or(&created), locked);
    s.set("name", text(name));
    s.set("place", place(t, project, parent)?);
    s.set("position", Value::from(position));
    s.set("created", instant(&created));
    Ok(Some(s))
}

/// The user of this device wrote the note `id`, which may be told, or the folder `id`, which is not private.
/// What is told says where it is: the folders around it are told too from now on, were they private. A folder
/// that nothing told is in opens nothing: it is as private as the one it is in. Whether it has just become so.
pub(super) fn settle_around(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<bool> {
    let private = t.prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_folders WHERE private <> 0)")?.query_row([], |r| r.get(0))?;
    let id: i64 = id.parse().unwrap_or(0);
    match kind {
        Kind::Note if private => {
            let folder: Option<i64> = t.prepare_cached("SELECT folder_id FROM memos WHERE id=?1")?.query_row([id], |r| r.get(0))?;
            folder.map_or(Ok(()), |folder| open(t, folder))?;
            Ok(false)
        }
        Kind::Folder if private => {
            let mut at = id;
            while !holds_something_told(t, at)? {
                let around: Option<(i64, bool)> = t
                    .prepare_cached(
                        "SELECT up.id, up.private <> 0 FROM memo_folders f JOIN memo_folders up ON up.id = f.parent_id WHERE f.id=?1",
                    )?
                    .query_row([at], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?;
                match around {
                    None => return Ok(false),
                    Some((_, true)) => {
                        t.prepare_cached("UPDATE memo_folders SET private=1 WHERE id=?1")?.execute([id])?;
                        return Ok(true);
                    }
                    Some((up, false)) => at = up,
                }
            }
            open(t, at)?;
            Ok(false)
        }
        _ => Ok(false),
    }
}

/// The folder `id` and those it is in are not private any more.
fn open(t: &Connection, id: i64) -> rusqlite::Result<()> {
    t.prepare_cached(
        "WITH RECURSIVE up(id) AS (SELECT ?1 UNION SELECT f.parent_id FROM memo_folders f JOIN up ON f.id = up.id) \
         UPDATE memo_folders SET private=0 WHERE private <> 0 AND id IN (SELECT id FROM up)",
    )?
    .execute([id])?;
    Ok(())
}

/// Whether the other devices have the folder `id`, or something in it, and hear of what is done to it.
fn holds_something_told(t: &Connection, id: i64) -> rusqlite::Result<bool> {
    let told = |kind: Kind| {
        format!(
            "EXISTS (SELECT 1 FROM sync_objects o WHERE o.kind = '{}' AND o.local_id = CAST(x.id AS TEXT) AND o.here = 1 AND o.state <> '{{}}')",
            kind.as_str()
        )
    };
    t.prepare_cached(&format!(
        "SELECT EXISTS (SELECT 1 FROM memo_folders x WHERE x.id IN ({sub}) AND x.private = 0 AND {}) \
         OR EXISTS (SELECT 1 FROM memos x WHERE x.folder_id IN ({sub}) AND x.confidential = 0 AND {})",
        told(Kind::Folder),
        told(Kind::Note),
        sub = subtree_sql(1)
    ))?
    .query_row([id], |r| r.get(0))
}

/// Where something is: in the folder `folder`, else at the root of `project`. The folder alone is named:
/// its project is its own.
pub(super) fn place(t: &Connection, project: Option<i64>, folder: Option<i64>) -> rusqlite::Result<Value> {
    let named = |kind, id: i64| ids::uid_of(t, kind, &id.to_string());
    Ok(match (folder, project) {
        (Some(f), _) => named(Kind::Folder, f)?.map_or(Value::Null, |uid| json!({ "in": uid })),
        (None, Some(p)) => named(Kind::Project, p)?.map_or(Value::Null, |uid| json!({ "project": uid })),
        (None, None) => Value::Null,
    })
}

/// Where the folder or the note `id` is.
pub(super) fn place_now(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<Value> {
    let sql = match kind {
        Kind::Folder => "SELECT project_id, parent_id FROM memo_folders WHERE id=?1",
        Kind::Note => "SELECT project_id, folder_id FROM memos WHERE id=?1",
        Kind::Device | Kind::Project | Kind::Meeting | Kind::Unknown => return Ok(Value::Null),
    };
    let (project, folder) = t.prepare_cached(sql)?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    place(t, project, folder)
}

/// Where a place received is on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Spot {
    /// In that folder, else at the root of that project (`None`: « No project »).
    Here { project: Option<i64>, folder: Option<i64> },
    /// The folder or the project it names is not here yet.
    Missing,
    /// It was deleted, and is not to come.
    Gone,
}

fn project_of(t: &Connection, folder: i64) -> rusqlite::Result<Option<i64>> {
    t.prepare_cached("SELECT project_id FROM memo_folders WHERE id=?1")?.query_row([folder], |r| r.get(0))
}

/// Finds `place` (as [`place`] gives it).
pub(super) fn find(t: &Connection, place: &Value) -> Result<Spot> {
    for (key, kind) in [("in", Kind::Folder), ("project", Kind::Project)] {
        let Some(uid) = place.get(key).and_then(Value::as_str) else { continue };
        if let Some(id) = ids::local_of(t, kind, uid)?.and_then(|id| id.parse().ok()) {
            return Ok(match kind {
                Kind::Folder => Spot::Here { project: project_of(t, id)?, folder: Some(id) },
                _ => Spot::Here { project: Some(id), folder: None },
            });
        }
        let gone = objects::by_uid(t, kind, uid)?.is_some_and(|k| k.state.is_not_to_come());
        return Ok(if gone { Spot::Gone } else { Spot::Missing });
    }
    Ok(Spot::Here { project: None, folder: None })
}

/// Whether something was received of the folder or the project that `place` names.
fn is_known(t: &Connection, place: &Value) -> Result<bool> {
    for (key, kind) in [("in", Kind::Folder), ("project", Kind::Project)] {
        if let Some(uid) = place.get(key).and_then(Value::as_str) {
            return Ok(objects::by_uid(t, kind, uid)?.is_some_and(|k| !k.state.is_blank()));
        }
    }
    Ok(false)
}

/// Whether `known`, a folder that is not here, is in a project the others say is confidential, or in a folder that is
/// under a lock here, be it through others that are not here either.
pub(super) fn waits_for_something_locked(t: &Connection, known: &Known) -> Result<bool> {
    let place_of = |k: &Known| k.state.f.get(PLACE).and_then(|f| f.v.clone()).filter(|_| k.kind == Kind::Folder);
    let (mut place, mut seen) = (place_of(known), BTreeSet::new());
    while let Some(at) = place.filter(|at| seen.insert(at.to_string())) {
        let mut around = None;
        for (key, kind) in [("in", Kind::Folder), ("project", Kind::Project)] {
            if let Some(uid) = at.get(key).and_then(Value::as_str) {
                around = objects::by_uid(t, kind, uid)?;
            }
        }
        let Some(around) = around else { return Ok(false) };
        if let Some(id) = around.here_as() {
            return Ok(is_locked(t, around.kind, id)?);
        }
        if around.state.is_secret() {
            return Ok(true);
        }
        place = place_of(&around);
    }
    Ok(false)
}

/// The folder named `uid`, which is not here, goes to `place`. When it is then in itself, through others that
/// are not here either (each was moved into the next one, on several devices): the one of them to be at the
/// root, which has the greatest name, and what it is in.
fn in_itself(t: &Connection, uid: &str, place: &Value) -> Result<Option<(String, String)>> {
    let folder = |place: &Value| place.get("in").and_then(Value::as_str).map(String::from);
    let Some(mut up) = folder(place) else { return Ok(None) };
    let (mut root, mut seen) = ((uid.to_string(), up.clone()), BTreeSet::new());
    while up != uid {
        let above = objects::by_uid(t, Kind::Folder, &up)?.filter(|k| !k.here);
        let next = above.and_then(|k| k.state.f.get(PLACE)?.v.as_ref().and_then(folder));
        let Some(next) = next.filter(|_| seen.insert(up.clone())) else { return Ok(None) };
        if up > root.0 {
            root = (up, next.clone());
        }
        up = next;
    }
    Ok(Some(root))
}

/// `known` waits for the folder or the project that `place` names.
pub(super) fn wait_for(t: &Connection, place: &Value, known: &Known) -> Result<()> {
    for (key, kind) in [("in", Kind::Folder), ("project", Kind::Project)] {
        if let Some(uid) = place.get(key).and_then(Value::as_str) {
            waits::add(t, kind.as_str(), uid, known)?;
        }
    }
    Ok(())
}

/// The folder of this device, not linked yet, that has the name and the place of the one whose values are
/// `value`.
pub(super) fn called_the_same<'v>(t: &Connection, value: &dyn Fn(&str) -> Option<&'v Value>) -> Result<Option<i64>> {
    let Some(name) = value("name").and_then(Value::as_str) else { return Ok(None) };
    let Spot::Here { project, folder } = find(t, value("place").unwrap_or(&Value::Null))? else { return Ok(None) };
    for (id, _) in siblings(t, folder, project, None)?.into_iter().filter(|(_, n)| same_name(n, name)) {
        if objects::by_local(t, Kind::Folder, &id.to_string())?.is_none_or(|k| k.state.is_blank()) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Writes `values` to the folder `known`, made now when it is not here, once the one it is in is.
pub(super) fn write(w: &mut Work<'_>, known: &mut Known, values: &Values) -> Result<()> {
    let t = w.t;
    let place = values.get(PLACE).unwrap_or(&Value::Null);
    let spot = if values.has(PLACE) { Some(find(t, place)?) } else { None };
    if spot == Some(Spot::Missing) {
        wait_for(t, place, known)?;
    }
    let id =
        match known.number().filter(|_| known.here) {
            Some(id) => id,
            None => {
                let Some(name) = values.text("name").filter(|n| !n.is_empty()) else { return Ok(()) };
                let (project, parent) = match spot {
                    Some(Spot::Missing) => match in_itself(t, &known.uid, place)? {
                        Some((root, _)) if root == known.uid => (None, None),
                        // No device read so far has it: at the root until one does.
                        None if w.all_read && !is_known(t, place)? => (None, None),
                        other => {
                            if let Some((_, inside)) = other {
                                // Another one of them waited for this one, to be at the root.
                                w.look_again(Kind::Folder, inside);
                            }
                            return Ok(());
                        }
                    },
                    Some(Spot::Here { project, folder }) => (project, folder),
                    Some(Spot::Gone) | None => (None, None),
                };
                t.prepare_cached(
                "INSERT INTO memo_folders (id, parent_id, project_id, name, position, created_at, uid) VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)",
            )?
            .execute(params![ids::number_it_had(t, Kind::Folder, &known.uid)?, parent, project, name, crate::now_iso(), known.uid])?;
                let id = t.last_insert_rowid();
                known.arrived(id.to_string());
                id
            }
        };
    w.out.folders = true;
    match spot {
        Some(Spot::Here { project, folder }) => move_to(w, known, id, project, folder)?,
        // What it was in was deleted meanwhile: at the root, until a device that had it there says where it
        // goes, if one did.
        Some(Spot::Gone) => move_to(w, known, id, None, None)?,
        Some(Spot::Missing) | None => {}
    }
    if let Some(position) = values.number("position") {
        t.prepare_cached("UPDATE memo_folders SET position=?2 WHERE id=?1 AND position IS NOT ?2")?
            .execute(params![id, position.unwrap_or(0)])?;
    }
    if let Some(Some(created)) = values.time("created") {
        t.prepare_cached("UPDATE memo_folders SET created_at=?2 WHERE id=?1 AND created_at IS NOT ?2")?.execute(params![id, created])?;
    }
    // Checked against its siblings each time: it may have moved.
    let shown: String = t.prepare_cached("SELECT name FROM memo_folders WHERE id=?1")?.query_row([id], |r| r.get(0))?;
    let name = values.text("name").filter(|n| !n.is_empty()).unwrap_or(&shown).to_string();
    give_name(w, known, id, &name)
}

/// Moves the folder `id` into `parent`, or to the root of `project`, with everything in it. Where it cannot be,
/// it is at a root, for every device.
fn move_to(w: &mut Work<'_>, known: &mut Known, id: i64, project: Option<i64>, parent: Option<i64>) -> Result<()> {
    let t = w.t;
    let now: (Option<i64>, Option<i64>) =
        t.prepare_cached("SELECT project_id, parent_id FROM memo_folders WHERE id=?1")?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    if now == (project, parent) {
        return Ok(());
    }
    let (mut project, mut parent) = (project, parent);
    let mut elsewhere = false;
    let inside_it = subtree(t, id)?;
    if let Some(p) = parent.filter(|p| inside_it.contains(p)) {
        // Each of the two was moved into the other, on two devices: on all of them, the one with the
        // greater name goes back to the root.
        let mut chain = vec![p];
        while let Some(up) = t
            .prepare_cached("SELECT parent_id FROM memo_folders WHERE id=?1")?
            .query_row([chain[chain.len() - 1]], |r| r.get::<_, Option<i64>>(0))?
            && up != id
            && !chain.contains(&up)
        {
            chain.push(up);
        }
        let mut last = (known.uid.clone(), id);
        for folder in chain {
            if let Some(uid) = ids::uid_of(t, Kind::Folder, &folder.to_string())? {
                last = last.max((uid, folder));
            }
        }
        if last.1 == id {
            (project, parent, elsewhere) = (now.0, None, true);
        } else {
            capture(t, w.counters, Kind::Folder, &last.1.to_string())?;
            t.prepare_cached("UPDATE memo_folders SET parent_id=NULL WHERE id=?1")?.execute([last.1])?;
            w.is_there_now(Kind::Folder, last.1)?;
            w.name_again(&last.0)?;
        }
    }
    let above = parent.map(|p| depth(t, p)).transpose()?.unwrap_or(0);
    if above + height(t, id)? > MAX_FOLDER_DEPTH {
        (parent, elsewhere) = (None, true);
    }
    t.prepare_cached("UPDATE memo_folders SET parent_id=?2 WHERE id=?1")?.execute(params![id, parent])?;
    if project != now.0 {
        let sub = subtree(t, id)?;
        w.out.withdrawn.push(move_notes(t, &sub, project)?);
        w.out.notes.extend(notes_in(t, &sub)?);
    }
    if elsewhere {
        w.give_place(known)?;
    }
    Ok(())
}

fn notes_in(t: &Connection, folders: &[i64]) -> Result<Vec<i64>> {
    let mut st = t.prepare_cached("SELECT id FROM memos WHERE folder_id IN (SELECT value FROM json_each(?1))")?;
    let rows = st.query_map([serde_json::to_string(folders)?], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Shows the folder `id` as `name`. Of two folders of the group called the same at the same place, the one
/// with the greater name (uid) is shown with a number, on every device, until the other one leaves it.
fn give_name(w: &mut Work<'_>, known: &Known, id: i64, name: &str) -> Result<()> {
    let t = w.t;
    let (project, parent): (Option<i64>, Option<i64>) =
        t.prepare_cached("SELECT project_id, parent_id FROM memo_folders WHERE id=?1")?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let others = siblings(t, parent, project, Some(id))?;
    let free = || -> String {
        let taken = |n: &str| others.iter().any(|(_, other)| same_name(other, n));
        (2_u32..).map(|n| format!("{name} ({n})")).find(|n| !taken(n)).unwrap_or_default()
    };
    let mut mine = name.to_string();
    if let Some((other, _)) = others.iter().find(|(_, n)| same_name(n, name)) {
        let theirs = objects::by_local(t, Kind::Folder, &other.to_string())?;
        match theirs.filter(|k| k.uid > known.uid && !k.state.is_blank()) {
            Some(k) => {
                let numbered = free();
                w.yields(Kind::Folder, &k.uid, "name", |t| rename(t, *other, &numbered))?;
            }
            None => mine = free(),
        }
    }
    Ok(rename(t, id, &mine)?)
}

fn rename(t: &Connection, id: i64, name: &str) -> rusqlite::Result<()> {
    t.prepare_cached("UPDATE memo_folders SET name=?2 WHERE id=?1 AND name IS NOT ?2")?.execute(params![id, name])?;
    Ok(())
}
