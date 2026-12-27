//! The notes, with their tags and attachments.

use super::apply::{Values, Work};
use super::folders::Spot;
use super::ids::{self, Part};
use super::objects::Known;
use super::snapshot::{Snapshot, flag, instant, text};
use super::{days, folders, links, mirrors, waits};
use crate::db::embeds::embedded_as;
use crate::db::links::{MEMO_CONFIDENTIAL, Seeds, confidential_labels, reindex_links, reindex_memo, spread};
use crate::db::memo_sync::give_file_back;
use crate::db::memo_versions::{body_edit, keep_replaced};
use crate::db::memos::{write_body, write_summary};
use crate::db::privacy::{Withdrawn, memo_has_text, memos_withdrawn, project_flags};
use crate::db::shares::local_text;
use crate::device_sync::state::{BODY, DAY, Kind, SECRET, TRASHED};
use crate::inbound::tags::MAX_MEETING_TAGS;
use crate::model::MemoVersionReason;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, ToSql, params};
use serde_json::{Value, json};

/// Where the tags of a note are, by their key.
pub(super) const TAGS: &str = "tags/";
/// Where its attachments are.
pub(super) const FILES: &str = "files/";

/// The note `id`, named `uid`.
pub(super) fn read(t: &Connection, id: &str, uid: &str) -> rusqlite::Result<Option<Snapshot>> {
    let found = t
        .prepare_cached(&format!(
            "SELECT updated_at, title, source, created_at, pinned_at, deleted_at, {MEMO_CONFIDENTIAL}, project_id, folder_id, \
             coalesce((SELECT b.body FROM memo_bodies b WHERE b.memo_id = memos.id), ''), day FROM memos WHERE id=?1"
        ))?
        .query_row([id], |r| {
            let updated: String = r.get(0)?;
            let mut s = Snapshot::of(&updated, r.get(6)?);
            s.set("updated", instant(&updated));
            s.set("title", text(r.get(1)?));
            s.set("source", text(r.get(2)?));
            let created: String = r.get(3)?;
            s.set_at("created", instant(&created), &created);
            if let Some(pinned) = r.get::<_, Option<String>>(4)? {
                s.set_at("pinned", instant(&pinned), &pinned);
            }
            if let Some(deleted) = r.get::<_, Option<String>>(5)? {
                s.set_at(TRASHED, instant(&deleted), &deleted);
            }
            s.set(SECRET, flag(s.locked));
            s.set(DAY, r.get::<_, Option<String>>(10)?.map_or(Value::Null, Value::String));
            Ok((s, (r.get::<_, Option<i64>>(7)?, r.get::<_, Option<i64>>(8)?), r.get::<_, String>(9)?))
        })
        .optional()?;
    let Some((mut s, (project, folder), body)) = found else { return Ok(None) };
    s.set("place", folders::place(t, project, folder)?);

    let tags = t
        .prepare_cached("SELECT tag_key, tag FROM memo_tags WHERE memo_id=?1")?
        .query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, tag) in tags {
        s.set(format!("{TAGS}{key}"), Value::String(tag));
    }

    let mut attached = false;
    type File = (i64, String, String, i64, String, String);
    let rows: Vec<File> = t
        .prepare_cached("SELECT id, name, mime, size, sha256, added_at FROM memo_files WHERE memo_id=?1 ORDER BY id")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if !rows.is_empty() {
        let mut paths = embedded_as(t, id.parse().unwrap_or(0))?;
        for (file, name, mime, size, sha256, added) in rows {
            let path = format!("{FILES}{}", ids::part_uid(t, Part::File, file, uid, &[&name, &sha256])?);
            // Sound never leaves the computer, attached to a note included.
            if crate::memo_files::is_recording(&name, &sha256) {
                s.apart.insert(path);
                continue;
            }
            attached = true;
            let mut value = json!({ "name": name, "mime": mime, "size": size, "sha256": sha256, "added": instant(&added) });
            // The paths by which the note shows it (`![](plan.png)`).
            if let Some(paths) = paths.remove(&file) {
                value["as"] = json!(paths);
            }
            s.set_at(path, value, &added);
        }
    }

    let blank = !s.values.contains_key("title") && body.trim().is_empty() && !attached;
    s.worth = !blank && !s.locked && !s.values.contains_key(TRASHED);
    s.set(BODY, Value::String(links::to_portable(t, &body)?));
    Ok(Some(s))
}

/// What the row of a note held before it was written.
struct Before {
    title: String,
    created: String,
    trashed: Option<String>,
    project: Option<i64>,
    folder: Option<i64>,
    /// Its own flag.
    flag: bool,
    /// Its flag, or its project's.
    secret: bool,
    /// An agent could have quoted it, were it public.
    had_text: bool,
    day: Option<String>,
}

fn before(t: &Connection, id: i64) -> rusqlite::Result<Before> {
    let had_text = memo_has_text(t, id)?;
    t.prepare_cached(&format!(
        "SELECT title, created_at, deleted_at, project_id, folder_id, confidential <> 0, {MEMO_CONFIDENTIAL}, day FROM memos WHERE id=?1"
    ))?
    .query_row([id], |r| {
        Ok(Before {
            title: r.get(0)?,
            created: r.get(1)?,
            trashed: r.get(2)?,
            project: r.get(3)?,
            folder: r.get(4)?,
            flag: r.get(5)?,
            secret: r.get(6)?,
            had_text,
            day: r.get(7)?,
        })
    })
}

pub(super) fn body_of(t: &Connection, id: i64) -> rusqlite::Result<String> {
    Ok(t.prepare_cached("SELECT body FROM memo_bodies WHERE memo_id=?1")?.query_row([id], |r| r.get(0)).optional()?.unwrap_or_default())
}

/// Writes `values` to the note `known`, made now when it is not here and its text is known.
/// `keep`: its history keeps the text that is replaced, however lately it kept one.
///
/// The rules of `db::memos` for the user's own changes, but for what they refuse: the note may be in the
/// trash, and its project archived.
pub(super) fn write(w: &mut Work<'_>, known: &mut Known, values: &Values, keep: bool) -> Result<()> {
    let t = w.t;
    let new = !known.here;
    let id = match known.number().filter(|_| known.here) {
        Some(id) => id,
        None => {
            if !values.has(BODY) {
                return Ok(());
            }
            t.prepare_cached("INSERT INTO memos (id, title, created_at, updated_at, uid) VALUES (?1, '', ?2, ?2, ?3)")?
                .execute(params![ids::number_it_had(t, Kind::Note, &known.uid)?, crate::now_iso(), known.uid])?;
            let id = t.last_insert_rowid();
            t.prepare_cached("INSERT INTO memo_bodies (memo_id) VALUES (?1)")?.execute([id])?;
            give_file_back(t, id, &known.uid)?;
            known.arrived(id.to_string());
            id
        }
    };
    let was = before(t, id)?;

    let (mut project, mut folder) = (was.project, was.folder);
    // While the group is read for the first time, the folder a file is in is not known to be another device's.
    let stays = !new && w.counters.mode.is_first_reading() && mirrors::holds(t, id)?;
    if let Some(place) = values.get("place").filter(|_| !stays) {
        match folders::find(t, place)? {
            Spot::Here { project: p, folder: f } => (project, folder) = (p, f),
            Spot::Missing => folders::wait_for(t, place, known)?,
            // Until a device that had it there says where it goes, if one did.
            Spot::Gone => (project, folder) = (None, None),
        }
    }
    let in_secret_project = match project {
        Some(p) => project_flags(t, p)?.is_some_and(|(secret, _)| secret),
        None => false,
    };
    let secret = was.flag || values.flag(SECRET) == Some(true) || in_secret_project;

    // The attachments first: the text names them.
    let attached = write_files(w, known, id, values)?;
    let mut body = None;
    let (mut edited, mut links_changed) = (false, false);
    if let Some(text) = values.text(BODY).map(String::from).or(attached.then(|| body_of(t, id)).transpose()?) {
        let local = links::to_local(t, id, &text)?;
        for (kind, uid) in &local.waits {
            waits::add(t, kind, uid, known)?;
        }
        let edit = body_edit(t, id, &local.text)?;
        if edit.changed {
            if values.has(BODY) {
                keep_replaced(t, id, edit, MemoVersionReason::Device, keep, &was.created)?;
            }
            write_body(t, id, &local.text)?;
            links_changed = reindex_links(t, id, &local.text)?.changed;
            edited = true;
        }
        body = Some(local.text);
    }
    show_files(t, id, values)?;
    let retagged = write_tags(t, "memo_tags", "memo_id", &id, values)?;

    let title = values.text("title").unwrap_or(&was.title);
    let created = values.time("created").flatten().unwrap_or_else(|| was.created.clone());
    if new || edited || title != was.title || created != was.created {
        let body = body.map_or_else(|| body_of(t, id), Ok)?;
        write_summary(t, id, title, &body, &created)?;
    }
    let trashed = values.time(TRASHED).filter(|_| !values.stays_out).unwrap_or_else(|| was.trashed.clone());
    let mut day = match values.get(DAY) {
        Some(day) => day.as_str().map(String::from),
        None => was.day.clone(),
    };
    if trashed.is_none()
        && let Some(claimed) = day.as_deref()
        && !days::take(w, known, id, claimed, secret)?
    {
        day = None;
    }
    let (thrown_away, restored) = (trashed.is_some() && was.trashed.is_none(), trashed.is_none() && was.trashed.is_some());
    // As the user's own changes do (a pin raises none).
    let revised = edited || retagged || title != was.title || project != was.project || secret != was.flag || thrown_away || restored;
    t.prepare_cached(
        "UPDATE memos SET source=coalesce(?2, source), created_at=?3, updated_at=coalesce(?4, updated_at), \
         pinned_at=CASE WHEN ?5 THEN ?6 ELSE pinned_at END, deleted_at=?7, project_id=?8, folder_id=?9, confidential=?10, \
         revision=revision+?11, day=?12 WHERE id=?1",
    )?
    .execute(params![
        id,
        values.text("source").filter(|s| !s.is_empty()),
        created,
        values.time("updated").flatten(),
        values.has("pinned"),
        values.time("pinned").flatten(),
        trashed,
        project,
        folder,
        secret,
        i64::from(revised && !new),
        day,
    ])?;
    if thrown_away {
        for table in ["memo_rewrites", "memo_assists"] {
            t.prepare_cached(&format!("DELETE FROM {table} WHERE memo_id=?1"))?.execute([id])?;
        }
    }

    // What the change takes away from the AI.
    let became_secret = !was.secret && secret;
    let mut made = if links_changed || became_secret || restored { spread(t, &Seeds::memo(id))? } else { Vec::new() };
    if became_secret && !made.contains(&id) {
        made.push(id);
    }
    let gone = if thrown_away { vec![id] } else { Vec::new() };
    if !(made.is_empty() && gone.is_empty()) {
        let unread = if was.secret || was.trashed.is_some() || !was.had_text { vec![id] } else { Vec::new() };
        let raised = memos_withdrawn(t, &made, &gone, &unread)?;
        w.out.notes.extend(&made);
        w.out.withdrawn.push(Withdrawn::notes(made, gone, raised));
    }
    if thrown_away {
        w.out.notes_gone.insert(id);
    } else {
        w.out.notes.insert(id);
    }

    // Public again last, unless something was typed here under the lock.
    if values.flag(SECRET) == Some(false) && was.flag && !in_secret_project && !values.stays_locked {
        unlock(t, id)?;
    }
    Ok(())
}

/// Makes the note `id` public again, unless it still cites something confidential.
fn unlock(t: &rusqlite::Transaction<'_>, id: i64) -> Result<()> {
    let body = body_of(t, id)?;
    reindex_memo(t, id, &body)?;
    let (labels, unnamed) = confidential_labels(t, id, &body)?;
    if labels.is_empty() && !unnamed {
        t.prepare_cached("UPDATE memos SET confidential=0, revision=revision+1 WHERE id=?1 AND confidential<>0")?.execute([id])?;
    }
    Ok(())
}

/// Writes the tags of `values` to `table`, for the note or the meeting `id` (`whose` names its column), as
/// far as it may have as many. Whether that changed some.
pub(super) fn write_tags(t: &Connection, table: &str, whose: &str, id: &dyn ToSql, values: &Values) -> rusqlite::Result<bool> {
    let mut changed = 0;
    let (gone, given): (Vec<_>, Vec<_>) = values.members(TAGS).partition(|(_, tag)| tag.is_null());
    for (key, _) in gone {
        changed += t.prepare_cached(&format!("DELETE FROM {table} WHERE {whose}=?1 AND tag_key=?2"))?.execute(params![id, key])?;
    }
    for (key, tag) in given {
        changed += t
            .prepare_cached(&format!(
                "INSERT INTO {table} ({whose}, tag, tag_key) SELECT ?1, ?2, ?3 \
                 WHERE (SELECT count(*) FROM {table} WHERE {whose}=?1 AND tag_key<>?3) < ?4 \
                 ON CONFLICT({whose}, tag_key) DO UPDATE SET tag=excluded.tag WHERE tag<>excluded.tag"
            ))?
            .execute(params![id, tag.as_str().unwrap_or_default(), key, i64::try_from(MAX_MEETING_TAGS).unwrap_or(i64::MAX)])?;
    }
    Ok(changed > 0)
}

/// An attachment, as its value says it.
pub(super) struct Attachment<'a> {
    pub name: &'a str,
    pub mime: &'a str,
    pub size: i64,
    pub sha256: &'a str,
    pub added: String,
    /// The paths by which the note shows it.
    pub shown_as: Vec<&'a str>,
}

impl Attachment<'_> {
    /// `None`: it was taken away.
    pub(super) fn of(value: &Value) -> Option<Attachment<'_>> {
        let text = |key: &str| value.get(key).and_then(Value::as_str);
        Some(Attachment {
            name: text("name")?,
            mime: text("mime").unwrap_or("application/octet-stream"),
            size: value.get("size").and_then(Value::as_i64).unwrap_or(0),
            sha256: text("sha256")?,
            added: text("added").map_or_else(crate::now_iso, local_text),
            shown_as: value.get("as").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect(),
        })
    }
}

/// The attachment of the note `id` named `uid`, and what its content is.
fn file_here(t: &Connection, id: i64, uid: &str) -> rusqlite::Result<Option<(i64, String)>> {
    let Some(file) = ids::part_local(t, Part::File, uid)? else { return Ok(None) };
    t.prepare_cached("SELECT id, sha256 FROM memo_files WHERE id=?1 AND memo_id=?2")?
        .query_row([file, id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

/// Writes the attachments of `values` whose content is here; the note waits for the others. Whether one
/// was added.
fn write_files(w: &mut Work<'_>, known: &Known, id: i64, values: &Values) -> Result<bool> {
    let t = w.t;
    let mut added = false;
    for (uid, value) in values.members(FILES) {
        let f = Attachment::of(value);
        if let Some((file, sha256)) = file_here(t, id, uid)? {
            if let Some(f) = f.as_ref().filter(|f| f.sha256 == sha256) {
                t.prepare_cached("UPDATE memo_files SET name=?2, mime=?3, added_at=?4 WHERE id=?1")?
                    .execute(params![file, f.name, f.mime, f.added])?;
                continue;
            }
            t.prepare_cached("DELETE FROM memo_files WHERE id=?1")?.execute([file])?;
            w.out.released.push(sha256);
        }
        let Some(f) = f else { continue };
        // What it says was read when that content came, or was first added.
        let come = w.content.as_ref().filter(|c| c.sha256 == f.sha256).and_then(|c| c.texts.get(f.name).cloned());
        let read: Option<(String, bool)> = match come {
            Some(read) => Some(read),
            None => t
                .prepare_cached("SELECT text, truncated FROM memo_files WHERE sha256=?1 ORDER BY name=?2 DESC, id LIMIT 1")?
                .query_row([f.sha256, f.name], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?,
        };
        match read.filter(|_| crate::memo_files::is_stored(f.sha256)) {
            Some((text, truncated)) => {
                add_file(t, known, id, uid, &f, &text, truncated)?;
                added = true;
            }
            None => waits::add(t, waits::CONTENT, f.sha256, known)?,
        }
    }
    Ok(added)
}

/// Adds the attachment `f`, named `uid`, to the note `id`; its content is stored, and says `text`.
fn add_file(t: &Connection, note: &Known, id: i64, uid: &str, f: &Attachment<'_>, text: &str, truncated: bool) -> Result<()> {
    t.prepare_cached(
        "INSERT INTO memo_files (memo_id, name, mime, size, sha256, text, truncated, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?
    .execute(params![id, f.name, f.mime, f.size, f.sha256, text, truncated, f.added])?;
    Ok(ids::name_part(t, Part::File, t.last_insert_rowid(), &note.uid, uid)?)
}

/// The text of the note `id` shows the attachments of `values` by the paths they say. One it still shows
/// by a path they do not say stays shown.
fn show_files(t: &Connection, id: i64, values: &Values) -> rusqlite::Result<()> {
    for (uid, value) in values.members(FILES) {
        let Some(f) = Attachment::of(value).filter(|f| !f.shown_as.is_empty()) else { continue };
        let Some((file, _)) = file_here(t, id, uid)? else { continue };
        for path in f.shown_as {
            t.prepare_cached("UPDATE memo_embeds SET file_id=?3, made=0 WHERE memo_id=?1 AND target=?2 AND file_id IS NOT ?3")?
                .execute(params![id, path, file])?;
        }
    }
    Ok(())
}
