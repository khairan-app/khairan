//! The finished meetings: what they are called and when they took place, who was there, their context and
//! documents, and with [`super::sentences`], [`super::notepad`] and [`super::outcomes`], all that was said,
//! typed and written.
//!
//! Local: the calendar event, the agent's session, the correlation mode, the drafts, the questions, the
//! suggestions, what a file merged into it says of itself, and the kept audio.

use super::apply::{LostTranscript, Values, Work};
use super::folders::{self, Spot};
use super::ids::{self, Part};
use super::notes::{TAGS, write_tags};
use super::objects::Known;
use super::projects::{DOCS, read_docs, write_doc};
use super::snapshot::{Snapshot, flag, instant, line, object, text};
use super::{derived, notepad, outcomes, sentences};
use crate::context::MAX_CONTEXT_CHARS;
use crate::db::domain::kind_list;
use crate::db::meetings::new_meeting_id;
use crate::db::privacy::{Withdrawn, leave_project, make_confidential, project_flags, restore_meeting, trash_meeting};
use crate::db::rows::utc_now;
use crate::db::shares::{local, local_text};
use crate::device_sync::state::{ACTIONS, CONTEXT, DECISIONS, EXTRACTS, Kind, LINES, PROJECT, SECRET, SUMMARY, TRANSCRIPT, TRASHED};
use crate::inbound::device_sync::MAX_WORD_CHARS;
use crate::model::{CorrelationMode, JobKind};
use crate::share::{MAX_NAME, MAX_PEOPLE, MAX_TITLE, MAX_URL};
use anyhow::{Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

/// Whether the meeting that the SQL expression `id` names is not finished, in SQL: it is listened to, its
/// speakers are being told apart, or its summary is being written. Nothing of it is exchanged until then.
/// A summary that only waits for its agent's quota, for days maybe, holds nothing back. The text of a meeting
/// recorded by a phone does, even when writing it failed.
pub(super) fn is_busy_sql(id: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM meetings m WHERE m.id = {id} AND (m.status = 'live' OR (m.status IN ('ended', 'processing') \
         AND EXISTS (SELECT 1 FROM jobs j WHERE j.meeting_id = m.id AND j.type IN ({}) AND (j.status = 'running' OR (j.status = 'pending' \
         AND CASE WHEN json_valid(j.payload) THEN json_extract(j.payload, '$.quota') END IS NULL) \
         OR (j.status = 'error' AND CASE WHEN json_valid(j.payload) THEN json_extract(j.payload, '$.text') END))))))",
        kind_list([JobKind::Diarize, JobKind::Report])
    )
}

/// [`is_busy_sql`] of the meeting `id`.
pub(super) fn is_busy(t: &Connection, id: &str) -> rusqlite::Result<bool> {
    t.prepare_cached(&format!("SELECT {}", is_busy_sql("?1")))?.query_row([id], |r| r.get(0))
}

/// Whether the meeting `id` did not take place yet.
pub(super) fn is_planned(t: &Connection, id: &str) -> rusqlite::Result<bool> {
    let status = t.prepare_cached("SELECT status = 'planned' FROM meetings WHERE id=?1")?.query_row([id], |r| r.get(0)).optional()?;
    Ok(status.unwrap_or(false))
}

/// The meeting `id`, as `known` names it. One in the trash is a meeting like another here.
pub(super) fn read(t: &Connection, id: &str, known: &Known) -> rusqlite::Result<Option<Snapshot>> {
    let found = t
        .prepare_cached(
            "SELECT started_at, ended_at, title, title_source, status = 'planned', confidential <> 0, call_app, project_id, deleted_at \
             FROM meetings WHERE id=?1",
        )?
        .query_row([id], |r| {
            let (started, ended): (String, Option<String>) = (r.get(0)?, r.get(1)?);
            let mut s = Snapshot::of(ended.as_deref().unwrap_or(&started), r.get(5)?);
            let start = instant(&started);
            if !start.is_null() {
                s.set("when", object([("start", start), ("end", ended.map_or(Value::Null, |end| instant(&end)))]));
            }
            let (title, source): (Value, Option<String>) = (line(r.get(2)?, MAX_TITLE), r.get(3)?);
            let typed = !title.is_null() && source.as_deref() == Some("user");
            s.rank("title", if typed { 2 } else { u16::from(source.as_deref() == Some("calendar")) });
            if !title.is_null() {
                s.set("title", object([("text", title), ("source", line(source, MAX_WORD_CHARS))]));
            }
            s.set("app", line(r.get(6)?, MAX_NAME));
            if let Some(deleted) = r.get::<_, Option<String>>(8)? {
                s.set_at(TRASHED, instant(&deleted), &deleted);
            }
            s.set(SECRET, flag(s.locked));
            Ok((s, r.get::<_, bool>(4)?, typed, r.get::<_, Option<i64>>(7)?))
        })
        .optional()?;
    let Some((mut s, planned, typed, project)) = found else { return Ok(None) };
    read_project(t, project, &mut s)?;
    read_people(t, id, &mut s)?;

    let context = t
        .prepare_cached("SELECT text, template, updated_at FROM meeting_context WHERE meeting_id=?1")?
        .query_row([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?)))
        .optional()?;
    if let Some((context, template, updated)) = context {
        let updated = updated.unwrap_or_default();
        s.set_at(CONTEXT, text(sentences::cut(context, MAX_CONTEXT_CHARS)), &updated);
        s.set_at("template", line(template, MAX_WORD_CHARS), &updated);
    }
    read_docs(t, Part::MeetingDoc, id, &known.uid, &mut s)?;
    let tags = t
        .prepare_cached("SELECT tag_key, tag FROM meeting_tags WHERE meeting_id=?1")?
        .query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, tag) in tags {
        s.set(format!("{TAGS}{key}"), Value::String(tag));
    }
    read_origins(t, id, &mut s)?;

    let seqs = sentences::read(t, id, known, &mut s)?;
    notepad::read(t, id, &known.uid, &mut s)?;
    outcomes::read(t, id, known, &seqs, &mut s)?;
    if known.state.f.get(TRANSCRIPT).is_some_and(|f| f.x) {
        // The retention of this computer deleted what was said: what is said here since stays here, or it
        // would take the place of what the others still have.
        s.keep_apart(|path| known.kind.quotes_the_transcript(path));
        s.told = None;
    }

    let holds = |s: &Snapshot| {
        let kept = [TRANSCRIPT, SUMMARY, CONTEXT, LINES, DOCS, ACTIONS, DECISIONS, EXTRACTS];
        s.values.keys().any(|path| kept.iter().any(|p| path.starts_with(p)))
    };
    s.worth = !s.locked && !planned && !s.values.contains_key(TRASHED) && (typed || holds(&s));
    Ok(Some(s))
}

/// What the meeting `id`, which the group names `uid`, says of projects by their name: the one it is in, and
/// those the lines of its notepad cite.
pub(super) fn read_names(t: &Connection, id: &str, uid: &str) -> rusqlite::Result<Snapshot> {
    let (project, locked) = t
        .prepare_cached("SELECT project_id, confidential <> 0 FROM meetings WHERE id=?1")?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut s = Snapshot::of("", locked);
    read_project(t, project, &mut s)?;
    notepad::read(t, id, uid, &mut s)?;
    Ok(s)
}

fn read_project(t: &Connection, project: Option<i64>, s: &mut Snapshot) -> rusqlite::Result<()> {
    if let Some(project) = project {
        s.set(PROJECT, ids::uid_of(t, Kind::Project, &project.to_string())?.map_or(Value::Null, Value::String));
    }
    Ok(())
}

fn read_people(t: &Connection, id: &str, s: &mut Snapshot) -> rusqlite::Result<()> {
    let people = t
        .prepare_cached("SELECT name, email, source FROM meeting_participants WHERE meeting_id=?1 ORDER BY id")?
        .query_map([id], |r| Ok([line(r.get(0)?, MAX_NAME), line(r.get(1)?, MAX_URL), line(r.get(2)?, MAX_WORD_CHARS)]))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let people: Vec<_> = people.into_iter().filter(|[name, ..]| !name.is_null()).take(MAX_PEOPLE).collect();
    if !people.is_empty() {
        s.rank("people", u16::from(people.iter().any(|[.., source]| source == "manual")));
        s.set(
            "people",
            people.into_iter().map(|[name, email, source]| object([("name", name), ("email", email), ("source", source)])).collect(),
        );
    }
    Ok(())
}

/// The file the meeting was imported from: what tells that the same one is imported again.
fn read_origins(t: &Connection, id: &str, s: &mut Snapshot) -> rusqlite::Result<()> {
    let recording = t
        .prepare_cached("SELECT kind, name, external_id, imported_at FROM meeting_origins WHERE meeting_id=?1")?
        .query_row([id], |r| {
            Ok([line(r.get(0)?, MAX_WORD_CHARS), line(r.get(1)?, MAX_TITLE), line(r.get(2)?, MAX_TITLE), instant(&r.get::<_, String>(3)?)])
        })
        .optional()?;
    if let Some([kind, name, file, at]) = recording
        && ![&kind, &name, &at].iter().any(|v| v.is_null())
    {
        s.set("origin", object([("kind", kind), ("name", name), ("id", file), ("at", at)]));
    }
    let shared = t
        .prepare_cached(
            "SELECT imported_from, imported_at, exported_at FROM meeting_shares WHERE meeting_id=?1 AND imported_at IS NOT NULL",
        )?
        .query_row([id], |r| {
            Ok([
                line(r.get(0)?, MAX_NAME),
                instant(&r.get::<_, String>(1)?),
                r.get::<_, Option<String>>(2)?.map_or(Value::Null, |at| instant(&at)),
            ])
        })
        .optional()?;
    if let Some([from, at, exported]) = shared
        && !at.is_null()
    {
        s.set("import", object([("from", from), ("at", at), ("exported", exported)]));
    }
    Ok(())
}

/// What the row of a meeting held before it was written to.
struct Was {
    status: String,
    confidential: bool,
    trashed: Option<String>,
    project: Option<i64>,
}

fn was(t: &Connection, id: &str) -> rusqlite::Result<Was> {
    t.prepare_cached("SELECT status, confidential <> 0, deleted_at, project_id FROM meetings WHERE id=?1")?
        .query_row([id], |r| Ok(Was { status: r.get(0)?, confidential: r.get(1)?, trashed: r.get(2)?, project: r.get(3)? }))
}

fn word<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a str> {
    value?.get(key)?.as_str()
}

/// An instant of `value`, as the tables write it.
fn time(value: Option<&Value>, key: &str) -> Option<String> {
    word(value, key).map(local_text)
}

/// Makes the row of the meeting `known`, once it is known when it started. Finished, whatever comes with
/// it: nothing starts here.
fn make(t: &Connection, known: &mut Known, values: &Values) -> Result<Option<String>> {
    let Some(start) = word(values.get("when"), "start") else { return Ok(None) };
    let start = local(start);
    // The one it had here, when it is gone: what named it leads to it again.
    let id = match ids::gone_id(t, Kind::Meeting, &known.uid)? {
        Some(id) => id,
        None => new_meeting_id(t, &start, word(values.get("title"), "text"))?,
    };
    if !crate::paths::valid_meeting_id(&id) {
        bail!("identifiant de réunion invalide");
    }
    t.prepare_cached("INSERT INTO meetings (id, started_at, status, correlation) VALUES (?1, ?2, 'done', ?3)")?.execute(params![
        id,
        khairan_protocol::iso8601(&start),
        CorrelationMode::OnDemand
    ])?;
    ids::keep_name(t, Kind::Meeting, &id, &known.uid)?;
    known.arrived(id.clone());
    Ok(Some(id))
}

/// Writes `values` to the meeting `known`, made now when it is not here. `others`: the transcripts that did
/// not stay.
///
/// Whatever arrives, it is a finished meeting: nothing is queued, exported or announced. What takes it away
/// from the AI comes first, while it is where it was and before what is new in it.
pub(super) fn write(w: &mut Work<'_>, known: &mut Known, values: &mut Values, others: &[LostTranscript]) -> Result<()> {
    let t = w.t;
    let was_here = known.here;
    let id = match known.here_as() {
        Some(id) => id.to_string(),
        None => match make(t, known, values)? {
            Some(id) => id,
            None => return Ok(()),
        },
    };
    w.out.meetings.insert(id.clone());
    let was = was(t, &id)?;
    // It took place elsewhere, or was summarized there while this device waited for its agent's quota.
    if was.status == "planned" || (was.status != "done" && values.get(SUMMARY).is_some_and(|summary| !summary.is_null())) {
        t.prepare_cached("UPDATE meetings SET status='done' WHERE id=?1")?.execute([&id])?;
        t.prepare_cached("UPDATE jobs SET status='cancelled' WHERE meeting_id=?1 AND type=?2 AND status='pending'")?
            .execute(params![id, JobKind::Report])?;
    }

    let mut project = was.project;
    if let Some(uid) = values.get(PROJECT) {
        let place = json!({ "project": uid });
        match folders::find(t, &place)? {
            Spot::Here { project: p, .. } => project = p,
            Spot::Missing => folders::wait_for(t, &place, known)?,
            // It stays where it is, until a device says where it goes.
            Spot::Gone => {}
        }
    }
    let in_secret_project = match project {
        Some(p) => project_flags(t, p)?.is_some_and(|(secret, _)| secret),
        None => false,
    };
    let mut withdrawn = Withdrawn::default();
    let mut public = !was.confidential;
    if public && (values.flag(SECRET) == Some(true) || in_secret_project) {
        make_confidential(t, &id, &mut withdrawn)?;
        public = false;
    }
    let trashed = match values.get(TRASHED).filter(|_| !values.stays_out) {
        Some(at) if was.trashed.as_deref().is_none_or(|t| instant(t) != *at) => values.time(TRASHED).flatten(),
        _ => was.trashed.clone(),
    };
    if trashed.is_some() && was.trashed.is_none() {
        trash_meeting(t, &id, &mut withdrawn)?;
    } else if trashed.is_none()
        && was.trashed.is_some()
        && let Some(notes) = restore_meeting(t, &id)?.filter(|notes| !notes.is_empty())
    {
        w.out.notes.extend(&notes);
        w.out.withdrawn.push(Withdrawn::notes(notes, Vec::new(), true));
    }
    if project != was.project {
        leave_project(t, &id, &mut withdrawn)?;
        t.prepare_cached("UPDATE meetings SET project_id=?2 WHERE id=?1")?.execute(params![id, project])?;
    }
    let given = [SECRET, TRASHED, PROJECT].iter().filter(|path| values.has(path)).filter_map(|path| known.state.f.get(*path));
    derived::withdraw(w, &id, withdrawn, given.map(|f| f.s).max())?;

    // The rest is written as to any other meeting: one of the trash comes out of it meanwhile.
    if trashed.is_some() {
        t.prepare_cached("UPDATE meetings SET deleted_at=NULL WHERE id=?1")?.execute([&id])?;
    }
    write_head(t, &id, values)?;
    write_context(t, known, &id, values)?;
    write_origins(t, &id, values)?;
    if sentences::write(t, known, &id, values, others)? && was_here {
        w.out.transcripts.insert(id.clone());
    }
    sentences::write_speakers(t, &id, values)?;
    notepad::write(t, known, &id, values)?;
    outcomes::write(w, known, &id, values)?;
    // Public again last, unless something was typed here under the lock.
    if !public && values.flag(SECRET) == Some(false) && !values.stays_locked && !in_secret_project {
        t.prepare_cached("UPDATE meetings SET confidential=0 WHERE id=?1")?.execute([&id])?;
        public = true;
    }
    if public {
        outcomes::write_extracts(w, known, &id, values)?;
    }
    if trashed.is_some() {
        t.prepare_cached("UPDATE meetings SET deleted_at=?2 WHERE id=?1")?.execute(params![id, trashed])?;
    }
    Ok(())
}

/// What it is called, when and where it took place, and who was there.
fn write_head(t: &Connection, id: &str, values: &Values) -> rusqlite::Result<()> {
    let (title, when) = (values.get("title"), values.get("when").filter(|when| !when.is_null()));
    t.prepare_cached(
        "UPDATE meetings SET title=CASE WHEN ?2 THEN ?3 ELSE title END, title_source=CASE WHEN ?2 THEN ?4 ELSE title_source END, \
         started_at=coalesce(?5, started_at), ended_at=CASE WHEN ?6 THEN ?7 ELSE ended_at END, \
         call_app=CASE WHEN ?8 THEN ?9 ELSE call_app END WHERE id=?1",
    )?
    .execute(params![
        id,
        title.is_some(),
        word(title, "text"),
        word(title, "source"),
        time(when, "start"),
        when.is_some(),
        time(when, "end"),
        values.has("app"),
        values.get("app").and_then(Value::as_str),
    ])?;
    if let Some(people) = values.get("people") {
        t.prepare_cached("DELETE FROM meeting_participants WHERE meeting_id=?1")?.execute([id])?;
        for person in people.as_array().into_iter().flatten().map(Some) {
            t.prepare_cached(
                "INSERT INTO meeting_participants (meeting_id, name, email, source) VALUES (?1, ?2, ?3, coalesce(?4, 'manual'))",
            )?
            .execute(params![id, word(person, "name").unwrap_or_default(), word(person, "email"), word(person, "source")])?;
        }
    }
    Ok(())
}

/// What the user gave the meeting to be understood by: its context, its template, its documents and tags.
fn write_context(t: &Connection, known: &Known, id: &str, values: &Values) -> Result<()> {
    let (context, template) = (values.text(CONTEXT), values.get("template").map(Value::as_str));
    if context.is_some() || template.is_some() {
        let written = [context, template.flatten()].iter().flatten().any(|text| !text.is_empty());
        t.prepare_cached(
            "INSERT INTO meeting_context (meeting_id, text, template, updated_at) SELECT ?1, coalesce(?2, ''), ?4, ?5 \
             WHERE ?6 OR EXISTS (SELECT 1 FROM meeting_context WHERE meeting_id=?1) \
             ON CONFLICT(meeting_id) DO UPDATE SET text=coalesce(?2, text), template=CASE WHEN ?3 THEN ?4 ELSE template END, updated_at=?5",
        )?
        .execute(params![id, context, template.is_some(), template.flatten(), utc_now(), written])?;
    }
    let mut docs: Vec<(&str, &Value)> = values.members(DOCS).collect();
    docs.sort_by_key(|(uid, doc)| (word(Some(doc), "added"), *uid));
    for (uid, doc) in docs {
        write_doc(t, Part::MeetingDoc, id, &known.uid, uid, doc)?;
    }
    write_tags(t, "meeting_tags", "meeting_id", &id, values)?;
    Ok(())
}

/// The file it was imported from. A recording imported here on its own stays that meeting's: it is not given
/// to another.
fn write_origins(t: &Connection, id: &str, values: &Values) -> rusqlite::Result<()> {
    if let origin @ Some(_) = values.get("origin") {
        t.prepare_cached("DELETE FROM meeting_origins WHERE meeting_id=?1")?.execute([id])?;
        t.prepare_cached(
            "INSERT INTO meeting_origins (meeting_id, kind, name, external_id, imported_at) SELECT ?1, ?2, ?3, ?4, ?5 WHERE ?2 IS NOT NULL \
             AND NOT EXISTS (SELECT 1 FROM meeting_origins WHERE kind=?2 AND external_id=?4)",
        )?
        .execute(params![id, word(origin, "kind"), word(origin, "name"), word(origin, "id"), time(origin, "at")])?;
    }
    if let import @ Some(_) = values.get("import") {
        let exported: Option<String> = t
            .prepare_cached("SELECT exported_at FROM meeting_shares WHERE meeting_id=?1")?
            .query_row([id], |r| r.get(0))
            .optional()?
            .flatten();
        let exported = match word(import, "exported") {
            // To the second only: the very same file is not a newer one.
            Some(at) if exported.as_deref().is_none_or(|here| instant(here) != at) => Some(at.replace('Z', ".999Z")),
            Some(_) => exported,
            None => None,
        };
        t.prepare_cached("UPDATE meeting_shares SET imported_from=?2, imported_at=?3, exported_at=?4 WHERE meeting_id=?1")?
            .execute(params![id, word(import, "from"), time(import, "at"), exported])?;
    }
    Ok(())
}
