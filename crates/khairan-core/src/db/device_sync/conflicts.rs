//! The texts that did not stay, kept some other way: what the user typed is never lost to a merge.
//!
//! - The text of a note goes to a copy next to it when two devices wrote it without knowing of each
//!   other, and to its history when both texts were there before the devices were linked.
//! - The context of a project or of a meeting goes to one of its documents.
//! - A line of a meeting's notepad becomes another line, next to it. Two transcripts are one
//!   (`crate::device_sync::transcript`).
//!
//! What holds it is named after what it says: two devices that settle the same conflict make the same
//! copy, and one the user deleted is not made again.

use super::apply::Work;
use super::ids::{Part, derived};
use super::objects::{self, Known};
use super::{ids, links, notepad, projects, waits};
use crate::db::embeds::copy_embeds;
use crate::db::links::{MEMO_CONFIDENTIAL, Seeds, reindex_links, spread};
use crate::db::memo_files::{copy_files, with_copied_files};
use crate::db::memo_versions::keep_other;
use crate::db::memos::{write_body, write_summary};
use crate::db::privacy::{Withdrawn, memos_withdrawn};
use crate::db::shares::local_text;
use crate::device_sync::state::{CONTEXT, Kind, LINES, Lost, Side, Why};
use crate::device_sync::value::hex_prefix;
use crate::i18n::tr;
use crate::memo_sync::format::conflict_title;
use anyhow::Result;
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// A text that did not stay, with what was known of it.
#[derive(Debug)]
pub(super) struct Other {
    path: String,
    side: Side,
    why: Why,
    /// The value it was, and the text it holds.
    value: Value,
    text: String,
    /// The title its device gave to the note then.
    title: String,
    /// When its device last wrote the note.
    written: String,
    /// It was typed here under a lock, or its title was: what holds it stays confidential, whatever the
    /// others say of the lock.
    pub private: bool,
    /// Whoever deleted the object for good had seen it.
    deleted: bool,
}

impl Other {
    /// The text `lost`, found in the `values` its device gives; `None` when nothing was written in it.
    /// `private`: the paths of what was given here under a lock.
    pub(super) fn of(lost: &Lost, values: &BTreeMap<String, Value>, private: &BTreeSet<String>) -> Option<Other> {
        let said = |path: &str| values.get(path).and_then(Value::as_str).unwrap_or_default().to_string();
        let value = values.get(&lost.path).cloned().unwrap_or_default();
        let text = value.as_str().or_else(|| value.get("text")?.as_str()).unwrap_or_default().to_string();
        let private = lost.side == Side::Mine && [lost.path.as_str(), "title"].iter().any(|path| private.contains(*path));
        (!text.trim().is_empty()).then(|| Other {
            path: lost.path.clone(),
            side: lost.side,
            why: lost.why,
            value,
            text,
            title: said("title"),
            written: said("updated"),
            private,
            deleted: lost.deleted,
        })
    }

    /// Whether it is the text a note is about to lose, for its history to keep: writing the other one
    /// does that.
    pub(super) fn is_replaced_in(&self, kind: Kind) -> bool {
        kind == Kind::Note && (self.side, self.why) == (Side::Mine, Why::Before)
    }
}

/// Keeps the texts of `known`, about to be deleted, that whoever deleted it had never seen: a note in a copy
/// next to it, a project in one of its documents, which brings it back. Whether there were some.
pub(super) fn keep_unseen(w: &mut Work<'_>, known: &Known, lost: Vec<Other>) -> Result<bool> {
    let mut some = false;
    for other in lost.into_iter().filter(|other| !other.deleted) {
        // Its history goes with the note.
        keep(w, known, &Other { why: Why::Conflict, ..other })?;
        some = true;
    }
    Ok(some)
}

/// Keeps `other`, a text of `known`, which has just been written. One that whoever deleted the object had seen went with
/// it: what brought the object back takes its place.
pub(super) fn keep(w: &mut Work<'_>, known: &Known, other: &Other) -> Result<()> {
    if other.deleted {
        return Ok(());
    }
    if known.kind == Kind::Meeting {
        let Some(id) = known.here_as() else { return Ok(()) };
        return if other.path == CONTEXT {
            keep_context(w, Part::MeetingDoc, known, id, &other.text)
        } else {
            keep_line(w, known, id, other)
        };
    }
    let Some(id) = known.number().filter(|_| known.here) else { return Ok(()) };
    match (known.kind, other.why, other.side) {
        (Kind::Note, Why::Conflict, _) => copy_note(w, known, id, other),
        (Kind::Note, Why::Before, Side::Theirs) => {
            let text = links::to_local(w.t, id, &other.text)?.text;
            let written = if other.written.is_empty() { crate::now_iso() } else { local_text(&other.written) };
            keep_other(w.t, id, &text, &written)
        }
        (Kind::Project, _, _) => keep_context(w, Part::ProjectDoc, known, &id.to_string(), &other.text),
        _ => Ok(()),
    }
}

/// Makes a copy of the note `id` next to it, with its attachments and `other` as its text.
fn copy_note(w: &mut Work<'_>, note: &Known, id: i64, other: &Other) -> Result<()> {
    let t = w.t;
    let uid = derived(&["conflict", &note.uid, &hex_prefix(other.text.as_bytes(), 32)]);
    // Made already, here or by the other device, and maybe deleted since.
    if objects::by_uid(t, Kind::Note, &uid)?.is_some() || ids::local_of(t, Kind::Note, &uid)?.is_some() {
        return Ok(());
    }
    let now = crate::now_iso();
    let named: String = if other.title.trim().is_empty() {
        t.prepare_cached("SELECT CASE WHEN trim(title) <> '' THEN title ELSE first_line END FROM memos WHERE id=?1")?
            .query_row([id], |r| r.get(0))?
    } else {
        other.title.clone()
    };
    let title = conflict_title(&named, &jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H-%M").to_string(), w.lang);
    t.prepare_cached(
        "INSERT INTO memos (title, project_id, folder_id, confidential, source, created_at, updated_at, uid) \
         SELECT '', project_id, folder_id, max(confidential, ?4), source, ?2, ?2, ?3 FROM memos WHERE id=?1",
    )?
    .execute(params![id, now, uid, other.private])?;
    let copy = t.last_insert_rowid();
    let files = copy_files(t, id, copy, &now)?;
    let local = links::to_local(t, id, &other.text)?;
    let body = with_copied_files(local.text, &files);
    write_body(t, copy, &body)?;
    write_summary(t, copy, &title, &body, &now)?;
    for (kind, target) in &local.waits {
        waits::add(t, kind, target, &Known::new(Kind::Note, uid.clone()))?;
    }
    let cites_hidden = reindex_links(t, copy, &body)?.any_confidential;
    copy_embeds(t, id, copy, &files)?;
    let secret: bool = t.prepare_cached(&format!("SELECT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1"))?.query_row([copy], |r| r.get(0))?;
    if cites_hidden || secret {
        let others: Vec<i64> = spread(t, &Seeds::memo(copy))?.into_iter().filter(|&f| f != copy).collect();
        let raised = memos_withdrawn(t, &others, &[], &[])?;
        w.out.notes.extend(&others);
        w.out.withdrawn.push(Withdrawn::notes(others, Vec::new(), raised));
    }
    w.out.notes.insert(copy);
    Ok(())
}

/// Adds `other`, a line of the meeting `id`, to its notepad.
fn keep_line(w: &mut Work<'_>, meeting: &Known, id: &str, other: &Other) -> Result<()> {
    let uid = derived(&["conflict", &meeting.uid, &other.path, &hex_prefix(other.text.as_bytes(), 32)]);
    // Made already, here or by the other device, and maybe deleted since.
    if meeting.state.f.contains_key(&format!("{LINES}{uid}")) || ids::part_local(w.t, Part::Line, &uid)?.is_some() {
        return Ok(());
    }
    w.out.meetings.insert(id.to_string());
    Ok(notepad::add(w.t, meeting, id, &uid, &other.value)?)
}

/// Adds `text`, a context of the project or the meeting `id`, to its documents (`part`).
fn keep_context(w: &mut Work<'_>, part: Part, owner: &Known, id: &str, text: &str) -> Result<()> {
    let uid = derived(&["context", &owner.uid, &hex_prefix(text.as_bytes(), 32)]);
    if owner.state.f.contains_key(&format!("{}{uid}", projects::DOCS)) {
        return Ok(());
    }
    let day = jiff::ZonedDateTime::now().strftime("%Y-%m-%d").to_string();
    let name = tr(w.lang, "Contexte remplacé le {day}.md", "Context replaced on {day}.md").replace("{day}", &day);
    projects::write_doc(w.t, part, id, &owner.uid, &uid, &json!({ "name": name, "kind": "md", "size": text.len(), "text": text }))
}
