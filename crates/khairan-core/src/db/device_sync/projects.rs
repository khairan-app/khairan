//! The projects: their name, context, documents and status. Their repositories, connectors and agent are
//! those of one computer.

use super::apply::{Values, Work};
use super::ids::{self, Part};
use super::objects::{self, Known};
use super::snapshot::{Snapshot, flag, instant, text};
use crate::db::privacy::{Withdrawn, conclude, project_locked};
use crate::db::shares::local_text;
use crate::device_sync::stamp::{DeviceId, Stamp};
use crate::device_sync::state::{CONTEXT, Kind, SECRET};
use crate::device_sync::value::{Digest, hex_prefix};
use crate::device_sync::wire::Object;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

/// Where the documents of a project are.
pub(super) const DOCS: &str = "docs/";

/// The project `id`, named `uid`.
pub(super) fn read(t: &Connection, id: &str, uid: &str) -> rusqlite::Result<Option<Snapshot>> {
    let found = t
        .prepare_cached(
            "SELECT coalesce(updated_at, created_at), name, context, template, language, archived <> 0, created_at, confidential <> 0, retention_days \
             FROM projects WHERE id=?1",
        )?
        .query_row([id], |r| {
            let locked: bool = r.get(7)?;
            let mut s = Snapshot::of(&r.get::<_, String>(0)?, locked);
            s.set("name", text(r.get(1)?));
            s.set(CONTEXT, text(r.get(2)?));
            s.set("template", r.get::<_, Option<String>>(3)?.map_or(Value::Null, text));
            s.set("language", r.get::<_, Option<String>>(4)?.map_or(Value::Null, text));
            s.set("archived", flag(r.get(5)?));
            let created: String = r.get(6)?;
            s.set_at("created", instant(&created), &created);
            s.set(SECRET, flag(locked));
            s.set("keep_days", r.get::<_, Option<i64>>(8)?.map_or(Value::Null, Value::from));
            Ok(s)
        })
        .optional()?;
    let Some(mut s) = found else { return Ok(None) };

    let status: Option<(String, String)> = t
        .prepare_cached("SELECT markdown, updated_at FROM project_status WHERE project_id=?1 AND trim(markdown) <> ''")?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    if let Some((markdown, updated)) = status {
        s.set_at("status", json!({ "markdown": markdown, "updated": instant(&updated) }), &updated);
    }

    type Doc = (i64, String, String, i64, String, bool, String);
    let docs: Vec<Doc> = t
        .prepare_cached("SELECT id, name, kind, size, text, truncated <> 0, added_at FROM project_files WHERE project_id=?1 ORDER BY id")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (doc, name, kind, size, content, truncated, added) in docs {
        let key = ids::part_uid(t, Part::ProjectDoc, doc, uid, &[&name, &hex_prefix(content.as_bytes(), 32)])?;
        let value = json!({ "name": name, "kind": kind, "size": size, "text": content, "truncated": truncated, "added": instant(&added) });
        s.set_at(format!("{DOCS}{key}"), value, &added);
    }
    Ok(Some(s))
}

/// The path of how many days the project keeps its transcripts. Never written later than it is received:
/// what the tables hold instead is what this computer kept ([`keep_ones_own`]).
pub(super) const KEEP_DAYS: &str = "keep_days";

/// Two names are the same one: case and spaces aside.
fn plain(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The project of this device, public, not archived and not linked yet, that is called as the one
/// received; none when several are.
pub(super) fn called_the_same(t: &Connection, theirs: &Object) -> Result<Option<i64>> {
    let value = |path: &str| theirs.f.get(path).map(|f| &f.v);
    let Some(name) = value("name").and_then(Value::as_str).map(plain) else { return Ok(None) };
    if [SECRET, "archived"].iter().any(|path| value(path) == Some(&Value::Bool(true))) {
        return Ok(None);
    }
    let same: Vec<i64> = t
        .prepare_cached("SELECT id, name FROM projects WHERE confidential=0 AND archived=0 ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|(_, n)| plain(n) == name)
        .map(|(id, _)| id)
        .collect();
    let [id] = same[..] else { return Ok(None) };
    Ok(objects::by_local(t, Kind::Project, &id.to_string())?.is_none_or(|k| k.state.is_blank()).then_some(id))
}

/// The first time the group is read, each computer keeps its own retention, whatever the group says:
/// joining deletes no transcript, on this computer or on the others. Called before `theirs` is merged
/// into a project that is here.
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

/// Writes `values` to the project `known`, made now when it is not here and its name is known.
pub(super) fn write(w: &mut Work<'_>, known: &mut Known, values: &Values) -> Result<()> {
    let t = w.t;
    let id = match known.number().filter(|_| known.here) {
        Some(id) => id,
        None => {
            let Some(name) = values.text("name").filter(|n| !n.is_empty()) else { return Ok(()) };
            t.prepare_cached("INSERT INTO projects (id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)")?.execute(params![
                ids::number_it_had(t, Kind::Project, &known.uid)?,
                name,
                crate::now_iso()
            ])?;
            let id = t.last_insert_rowid();
            ids::keep_name(t, Kind::Project, &id.to_string(), &known.uid)?;
            known.arrived(id.to_string());
            id
        }
    };
    w.out.projects = true;
    // Locked before anything is written to it.
    if values.flag(SECRET) == Some(true)
        && t.prepare_cached("UPDATE projects SET confidential=1 WHERE id=?1 AND confidential=0")?.execute([id])? > 0
    {
        let mut withdrawn = Withdrawn::default();
        project_locked(t, id, &mut withdrawn)?;
        conclude(t, &mut withdrawn)?;
        w.out.notes.extend(&withdrawn.memos);
        w.out.withdrawn.push(withdrawn);
    }
    let optional = |path: &str| values.text(path).map(|s| Some(s).filter(|s| !s.is_empty()));
    t.prepare_cached(
        "UPDATE projects SET name=coalesce(?2, name), context=coalesce(?3, context), \
         template=CASE WHEN ?4 THEN ?5 ELSE template END, language=CASE WHEN ?6 THEN ?7 ELSE language END, \
         archived=coalesce(?8, archived), created_at=coalesce(?9, created_at), \
         retention_days=CASE WHEN ?10 THEN ?11 ELSE retention_days END, updated_at=?12 WHERE id=?1",
    )?
    .execute(params![
        id,
        values.text("name").filter(|n| !n.is_empty()),
        values.text(CONTEXT),
        values.has("template"),
        optional("template").flatten(),
        values.has("language"),
        optional("language").flatten(),
        values.flag("archived"),
        values.time("created").flatten(),
        values.has(KEEP_DAYS),
        values.number(KEEP_DAYS).flatten(),
        crate::now_iso(),
    ])?;
    if let Some(status) = values.get("status") {
        write_status(t, id, status)?;
    }
    for (key, doc) in values.members(DOCS) {
        write_doc(t, id, &known.uid, key, doc)?;
    }
    // Public again last, unless something was typed here under the lock.
    if values.flag(SECRET) == Some(false) && !values.stays_locked && !holds_private_folder(t, id)? {
        t.prepare_cached("UPDATE projects SET confidential=0 WHERE id=?1 AND confidential<>0")?.execute([id])?;
    }
    Ok(())
}

/// Whether a folder of the project was made or changed here under its lock: only the user of this device
/// makes that public.
fn holds_private_folder(t: &Connection, project: i64) -> Result<bool> {
    let folders: Vec<String> = t
        .prepare_cached("SELECT CAST(id AS TEXT) FROM memo_folders WHERE project_id=?1")?
        .query_map([project], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in folders {
        // One the group does not know was made under it.
        if objects::by_local(t, Kind::Folder, &id)?.is_none_or(|k| k.state.is_blank() || k.state.has_private()) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn write_status(t: &Connection, project: i64, status: &Value) -> Result<()> {
    let markdown = status.get("markdown").and_then(Value::as_str).unwrap_or_default();
    if markdown.trim().is_empty() {
        t.prepare_cached("UPDATE project_status SET markdown='', inputs=NULL WHERE project_id=?1")?.execute([project])?;
        return Ok(());
    }
    let updated = status.get("updated").and_then(Value::as_str).map_or_else(crate::now_iso, local_text);
    // What it was written from is not known here: written again after the next summary.
    t.prepare_cached(
        "INSERT INTO project_status (project_id, markdown, updated_at) VALUES (?1, ?2, ?3) \
         ON CONFLICT(project_id) DO UPDATE SET markdown=excluded.markdown, updated_at=excluded.updated_at, inputs=NULL",
    )?
    .execute(params![project, markdown, updated])?;
    Ok(())
}

/// Writes the document named `uid` of the project; `null` takes it away.
pub(super) fn write_doc(t: &Connection, project: i64, owner: &str, uid: &str, doc: &Value) -> Result<()> {
    let here: Option<i64> = match ids::part_local(t, Part::ProjectDoc, uid)? {
        Some(id) => t
            .prepare_cached("SELECT id FROM project_files WHERE id=?1 AND project_id=?2")?
            .query_row([id, project], |r| r.get(0))
            .optional()?,
        None => None,
    };
    let text = |key: &str| doc.get(key).and_then(Value::as_str);
    let Some(name) = text("name") else {
        if let Some(id) = here {
            t.prepare_cached("DELETE FROM project_files WHERE id=?1")?.execute([id])?;
        }
        return Ok(());
    };
    let (kind, size) = (text("kind").unwrap_or_default(), doc.get("size").and_then(Value::as_i64).unwrap_or(0));
    let truncated = doc.get("truncated").and_then(Value::as_bool).unwrap_or(false);
    let added = text("added").map_or_else(crate::now_iso, local_text);
    let content = text("text").unwrap_or_default();
    if let Some(id) = here {
        t.prepare_cached("UPDATE project_files SET name=?2, kind=?3, size=?4, text=?5, truncated=?6, added_at=?7 WHERE id=?1")?
            .execute(params![id, name, kind, size, content, truncated, added])?;
        return Ok(());
    }
    t.prepare_cached(
        "INSERT INTO project_files (project_id, name, kind, size, text, truncated, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?
    .execute(params![project, name, kind, size, content, truncated, added])?;
    Ok(ids::name_part(t, Part::ProjectDoc, t.last_insert_rowid(), owner, uid)?)
}
