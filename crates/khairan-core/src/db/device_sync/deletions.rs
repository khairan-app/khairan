//! What the other devices deleted, once all one of them had was read: it goes, unless that is a lot. The
//! user is then asked first: a device emptied by mistake does not empty the others.

use super::apply::{Applied, Work};
use super::capture::capture;
use super::notes::body_of;
use super::objects::{Counters, Mode};
use super::{OFF, derived, files, ids, meetings, notepad, snapshot, waits};
use crate::db::Db;
use crate::db::embeds::copy_embeds;
use crate::db::links::{MEMO_CONFIDENTIAL, reindex_links};
use crate::db::memo_files::{copy_files, shas_of_memo, with_copied_files};
use crate::db::memo_folders::depth;
use crate::db::memo_sync::keep_file_of;
use crate::db::memos::write_body;
use crate::db::privacy::{TrashedRun, Withdrawn, conclude, delete_meeting, memo_has_text, memos_withdrawn, remove_project, trash_meeting};
use crate::device_sync::exchange::{LeftOut, also_left_out};
use crate::device_sync::stamp::Stamp;
use crate::device_sync::state::{Kind, TRASHED};
use crate::device_sync::value::Digest;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

/// Deletions that go without a question, however few things there are.
const FEW: i64 = 20;
/// Past them, the part of what there is that may go without one: a fifth.
const PART: i64 = 5;

/// Deletions made on other devices that wait for the user's answer: what the user would see go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Held {
    pub notes: i64,
    pub meetings: i64,
    pub projects: i64,
    pub folders: i64,
}

/// One of the things [`Held`] counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeldItem {
    pub kind: Kind,
    /// Its id here.
    pub id: String,
    /// A note without a title gives its first line, unless it is confidential; empty when it has none.
    pub title: String,
    /// When a note was last written, or a meeting held. `None`: a project, a folder.
    pub at: Option<String>,
    pub confidential: bool,
}

/// `what` of the things that are to go, one row each. Not what is in the trash, nor a meeting that is not finished, which waits.
fn held_sql(what: &str) -> String {
    format!(
        "SELECT {what} FROM (SELECT o.kind AS kind, o.local_id AS id, m.updated_at AS at, m.confidential <> 0 AS secret, \
                CASE WHEN m.title <> '' OR m.confidential THEN m.title ELSE coalesce(m.first_line, '') END AS title \
           FROM sync_objects o JOIN memos m ON m.id = CAST(o.local_id AS INTEGER) \
          WHERE o.dying=1 AND o.here=1 AND o.kind='note' AND m.deleted_at IS NULL \
         UNION ALL SELECT o.kind, m.id, m.started_at, m.confidential <> 0, coalesce(m.title, '') \
           FROM sync_objects o JOIN live_meetings m ON m.id = o.local_id \
          WHERE o.dying=1 AND o.here=1 AND o.kind='meeting' AND NOT {} \
         UNION ALL SELECT o.kind, o.local_id, NULL, p.confidential <> 0, p.name \
           FROM sync_objects o JOIN projects p ON p.id = CAST(o.local_id AS INTEGER) WHERE o.dying=1 AND o.here=1 AND o.kind='project' \
         UNION ALL SELECT o.kind, o.local_id, NULL, 0, f.name \
           FROM sync_objects o JOIN memo_folders f ON f.id = CAST(o.local_id AS INTEGER) WHERE o.dying=1 AND o.here=1 AND o.kind='folder')",
        meetings::is_busy_sql("o.local_id")
    )
}

impl Held {
    fn read(t: &Connection) -> rusqlite::Result<Held> {
        t.prepare_cached(&held_sql(
            "coalesce(sum(kind='note'), 0), coalesce(sum(kind='meeting'), 0), coalesce(sum(kind='project'), 0), coalesce(sum(kind='folder'), 0)",
        ))?
        .query_row([], |r| Ok(Held { notes: r.get(0)?, meetings: r.get(1)?, projects: r.get(2)?, folders: r.get(3)? }))
    }

    fn is_empty(self) -> bool {
        self == Held::default()
    }

    /// Whether the user is to be asked.
    fn is_a_lot(self, t: &Connection, mode: Mode) -> rusqlite::Result<bool> {
        if mode != Mode::Steady {
            // Nothing the user had here goes when the computer joins a group, or was put back to an older
            // copy, without their word.
            return Ok(!self.is_empty());
        }
        let (notes, meetings): (i64, i64) = t
            .prepare_cached("SELECT (SELECT count(*) FROM memos WHERE deleted_at IS NULL), (SELECT count(*) FROM live_meetings)")?
            .query_row([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let is_a_lot = |gone: i64, all: i64| gone > FEW && gone.saturating_mul(PART) > all;
        Ok(is_a_lot(self.notes, notes) || is_a_lot(self.meetings, meetings))
    }
}

impl Db {
    /// Everything another device had was applied: what waited is tried again, and what that device
    /// deleted goes, or waits for the user's answer. The first reading of the group is over.
    pub(crate) fn sync_finish(&self, lang: &str, done: &mut dyn FnMut(Applied)) -> Result<()> {
        self.with_sync(|t, counters| {
            if counters.mode == Mode::Joining {
                t.execute("UPDATE sync_state SET mode=?1", [Mode::Matching.as_str()])?;
            }
            Ok(())
        })?
        .context(OFF)?;
        let mut left_out = 0;
        let late = self.with(waits::late)?;
        also_left_out(&mut left_out, self.sync_each(&late, lang, done, |w, wait| w.write_again(wait)))?;
        let waiting = self.sync_named("pending = 1 AND dying = 0")?;
        let tried = self.sync_each(&waiting, lang, done, |w, (kind, uid)| {
            w.all_read = true;
            if files::waits_for_contents_alone(w.t, *kind, uid)? { Ok(()) } else { w.retry(*kind, uid) }
        });
        also_left_out(&mut left_out, tried)?;
        also_left_out(&mut left_out, self.sync_meet_folders(lang, done))?;
        let days = self.with_sync(|t, counters| super::days::choose(t, counters))?.context(OFF)?;
        if !days.is_empty() {
            done(Applied { notes: days.into_iter().collect(), ..Applied::default() });
        }
        let ask = self
            .with_sync(|t, counters| {
                let held = Held::read(t)?;
                let ask = !held.is_empty() && (counters.held || held.is_a_lot(t, counters.mode)?);
                if ask != counters.held || counters.mode != Mode::Steady {
                    t.execute("UPDATE sync_state SET held=?1, mode=''", [ask])?;
                }
                Ok(ask)
            })?
            .context(OFF)?;
        if !ask {
            also_left_out(&mut left_out, self.sync_delete(lang, done))?;
        }
        if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) }
    }

    /// What arrived for the meetings that were not finished here meets them now that they are: the others may have nothing
    /// more to say for days, and no exchange would try it again ([`Db::sync_finish`]).
    pub(crate) fn sync_meet_finished(&self, lang: &str, done: &mut dyn FnMut(Applied)) -> Result<()> {
        // Marked by what ended them. The first time the group is read, that is once all of it is.
        let finished = format!(
            "SELECT o.uid FROM sync_dirty d JOIN sync_objects o ON o.kind = d.kind AND o.local_id = d.id AND o.here = 1 \
             WHERE d.kind = 'meeting' AND o.pending = 1 AND o.dying = 0 AND json_type(o.state, '$.q') IS NOT NULL AND NOT {} \
             AND (SELECT mode FROM sync_state) NOT IN ('{}', '{}')",
            meetings::is_busy_sql("d.id"),
            Mode::Joining.as_str(),
            Mode::Matching.as_str(),
        );
        let finished: Vec<String> = self.with(|c| c.prepare_cached(&finished)?.query_map([], |r| r.get(0))?.collect())?;
        self.sync_each(&finished, lang, done, |w, uid| w.retry(Kind::Meeting, uid))
    }

    /// The deletions that wait for the user's answer.
    pub(crate) fn sync_held(&self) -> Result<Option<Held>> {
        let held = self.with_sync(|t, counters: &mut Counters| Ok(if counters.held { Some(Held::read(t)?) } else { None }))?;
        Ok(held.flatten())
    }

    /// The same, one by one: the last first, then the folders and the projects by name.
    pub(crate) fn sync_held_items(&self) -> Result<Vec<HeldItem>> {
        let items = self.with_sync(|t, counters: &mut Counters| {
            if !counters.held {
                return Ok(Vec::new());
            }
            Ok(t.prepare_cached(&(held_sql("kind, id, title, at, secret") + " ORDER BY datetime(at) DESC, kind, title"))?
                .query_map([], |r| {
                    Ok(HeldItem {
                        kind: Kind::parse(r.get_ref(0)?.as_str()?),
                        id: r.get(1)?,
                        title: r.get(2)?,
                        at: r.get(3)?,
                        confidential: r.get(4)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?)
        })?;
        Ok(items.unwrap_or_default())
    }

    /// The user's answer: what the other devices deleted goes here too, or is given to them again.
    pub(crate) fn sync_answer(&self, delete: bool, lang: &str, done: &mut dyn FnMut(Applied)) -> Result<()> {
        if delete {
            self.sync_delete(lang, done)?;
        } else {
            let dying = self.sync_named("dying = 1")?;
            self.sync_each(&dying, lang, done, |w, (kind, uid)| {
                let mut met = w.meet(*kind, uid, None)?;
                if let Some(id) = met.known.here_as().filter(|_| met.known.dying).map(String::from) {
                    if met.known.state.is_dead() {
                        met.known.state.give_again(*kind, |over| w.counters.stamp_after(over));
                    }
                    if snapshot::is_live(w.t, *kind, &id)? {
                        // Nor is it in the trash, where it may have gone first.
                        let s = w.counters.stamp();
                        met.known.state.set_here(*kind, [(TRASHED.to_string(), Digest::none())], s, false);
                    }
                    met.news = true;
                }
                w.write(met)
            })?;
        }
        self.with_sync(|t, _| Ok(t.execute("UPDATE sync_state SET held=0", [])?))?.context(OFF)?;
        Ok(())
    }

    /// The objects `filter` selects, those that may hold others first.
    fn sync_named(&self, filter: &str) -> Result<Vec<(Kind, String)>> {
        let mut named: Vec<(Kind, String)> = self.with(|c| {
            c.prepare(&format!("SELECT kind, uid FROM sync_objects WHERE {filter} ORDER BY id"))?
                .query_map([], |r| Ok((Kind::parse(r.get_ref(0)?.as_str()?), r.get(1)?)))?
                .collect()
        })?;
        named.sort_by_key(|(kind, _)| *kind);
        Ok(named)
    }

    /// Deletes what the other devices deleted: what is in a folder or a project before it.
    fn sync_delete(&self, lang: &str, done: &mut dyn FnMut(Applied)) -> Result<()> {
        let mut dying = self.sync_named("dying = 1")?;
        let mut depths = Vec::with_capacity(dying.len());
        self.with(|c| {
            for (kind, uid) in &dying {
                let folder = if *kind == Kind::Folder { ids::local_of(c, *kind, uid)? } else { None };
                depths.push(folder.and_then(|id| id.parse().ok()).map(|id| depth(c, id)).transpose()?.unwrap_or(0));
            }
            Ok(())
        })?;
        let mut order: Vec<usize> = (0..dying.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse((dying[i].0, depths[i])));
        let dying: Vec<(Kind, String)> =
            order.into_iter().map(|i| std::mem::replace(&mut dying[i], (Kind::Unknown, String::new()))).collect();
        self.sync_each(&dying, lang, done, |w, (kind, uid)| delete(w, *kind, uid))
    }
}

/// Deletes the object named `uid`, or throws it away when the others only did that, unless something was
/// written in it meanwhile, or it is not finished.
fn delete(w: &mut Work<'_>, kind: Kind, uid: &str) -> Result<()> {
    let mut met = w.meet(kind, uid, None)?;
    met.agreed = true;
    if met.busy || !met.known.state.is_dead() {
        return w.write(met);
    }
    if let Some(id) = met.known.here_as().map(String::from) {
        let number = |id: &str| id.parse().context("identifiant illisible");
        let at = met.known.state.d.as_ref().and_then(|d| d.by.latest());
        w.with_what_follows(at, |w| match kind {
            Kind::Note => delete_note(w, number(&id)?, met.known.state.was_secret()),
            Kind::Folder => delete_folder(w, number(&id)?),
            Kind::Project => delete_project(w, number(&id)?),
            Kind::Meeting if notepad::holds_a_line_back(w.t, &id)? => keep_meeting(w, &id, at),
            Kind::Meeting => forget_meeting(w, &id, at),
            Kind::Device | Kind::Unknown => Ok(()),
        })?;
        if matches!(kind, Kind::Device | Kind::Unknown) {
            return Ok(());
        }
        met.known.left();
    }
    w.write(met)
}

/// Deletes the meeting `id`, which was deleted elsewhere `at`.
fn forget_meeting(w: &mut Work<'_>, id: &str, at: Option<Stamp>) -> Result<()> {
    let run =
        w.t.prepare_cached("SELECT id, agent_provider, agent_session_id FROM meetings WHERE id=?1")?
            .query_row([id], |r| Ok(TrashedRun { id: r.get(0)?, agent: r.get(1)?, session_id: r.get(2)? }))?;
    let mut withdrawn = Withdrawn::default();
    delete_meeting(w.t, id, &mut withdrawn)?;
    derived::withdraw(w, id, withdrawn, at)?;
    w.out.meetings.remove(id);
    w.out.meetings_gone.push(run);
    Ok(())
}

/// The meeting `id` was deleted elsewhere `at`, by someone who never heard of a line that is here alone: it
/// stays in the trash of this computer, under another name. The others hear of it if its user restores it.
///
/// Even one that was there already is read again, under that name.
fn keep_meeting(w: &mut Work<'_>, id: &str, at: Option<Stamp>) -> Result<()> {
    if snapshot::is_live(w.t, Kind::Meeting, id)? {
        let mut withdrawn = Withdrawn::default();
        trash_meeting(w.t, id, &mut withdrawn)?;
        derived::withdraw(w, id, withdrawn, at)?;
    }
    w.t.prepare_cached("UPDATE meeting_shares SET share_id=?2 WHERE meeting_id=?1")?.execute([id, &uuid::Uuid::new_v4().to_string()])?;
    // For the others, the decisions it had replaced stand again.
    w.t.prepare_cached("UPDATE decisions SET replaced_in=NULL, replaced_by=NULL, replaced_at=NULL WHERE replaced_in=?1")?.execute([id])?;
    w.t.prepare_cached("UPDATE meetings SET deleted_at=deleted_at WHERE id=?1")?.execute([id])?;
    w.out.meetings.insert(id.to_string());
    Ok(())
}

/// `was_secret`: see [`ObjectState::was_secret`].
fn delete_note(w: &mut Work<'_>, id: i64, was_secret: bool) -> Result<()> {
    let t = w.t;
    let readable: bool = t
        .prepare_cached(&format!("SELECT deleted_at IS NULL AND NOT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1"))?
        .query_row([id], |r| r.get(0))
        .optional()?
        .unwrap_or(false);
    let unread = if readable && memo_has_text(t, id)? { Vec::new() } else { vec![id] };
    keep_recordings(t, id)?;
    keep_file_of(t, id, was_secret)?;
    w.out.released.extend(shas_of_memo(t, id)?);
    t.prepare_cached("DELETE FROM memos WHERE id=?1")?.execute([id])?;
    let raised = memos_withdrawn(t, &[], &[id], &unread)?;
    w.out.withdrawn.push(Withdrawn::notes(Vec::new(), vec![id], raised));
    w.out.notes.remove(&id);
    w.out.notes_gone.insert(id);
    Ok(())
}

/// The note `id` is about to go. A recording attached to it never left this computer, and whoever deleted
/// the note never heard of it: a copy of the note keeps it in the trash. The links to the note go on naming
/// the one that is gone.
fn keep_recordings(t: &Transaction<'_>, id: i64) -> Result<()> {
    let files: Vec<(String, String)> = t
        .prepare_cached("SELECT name, sha256 FROM memo_files WHERE memo_id=?1")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if !files.iter().any(|(name, sha256)| crate::memo_files::is_recording(name, sha256)) {
        return Ok(());
    }
    let now = crate::now_iso();
    t.prepare_cached(&format!(
        "INSERT INTO memos (title, first_line, excerpt, title_key, project_id, folder_id, confidential, source, created_at, updated_at, deleted_at) \
         SELECT title, first_line, excerpt, title_key, project_id, folder_id, {MEMO_CONFIDENTIAL}, source, created_at, updated_at, \
         coalesce(deleted_at, ?2) FROM memos WHERE id=?1"
    ))?
    .execute(params![id, now])?;
    let copy = t.last_insert_rowid();
    let copied = copy_files(t, id, copy, &now)?;
    let body = with_copied_files(body_of(t, id)?, &copied);
    write_body(t, copy, &body)?;
    reindex_links(t, copy, &body)?;
    copy_embeds(t, id, copy, &copied)?;
    t.prepare_cached("INSERT INTO memo_tags (memo_id, tag, tag_key) SELECT ?2, tag, tag_key FROM memo_tags WHERE memo_id=?1")?
        .execute([id, copy])?;
    Ok(())
}

/// Deletes the folder `id`. What was put in it here meanwhile goes to the root of its project.
fn delete_folder(w: &mut Work<'_>, id: i64) -> Result<()> {
    let t = w.t;
    let inside = inside(w, "parent_id=?1", "folder_id=?1", id)?;
    t.prepare_cached("UPDATE memo_folders SET parent_id=NULL WHERE parent_id=?1")?.execute([id])?;
    t.prepare_cached("DELETE FROM memo_folders WHERE id=?1")?.execute([id])?;
    w.out.folders = true;
    come_out(w, &inside)
}

/// Deletes the project `id`. What was put in it here meanwhile, and its meetings, are in no project.
fn delete_project(w: &mut Work<'_>, id: i64) -> Result<()> {
    let t = w.t;
    let inside = inside(w, "project_id=?1 AND parent_id IS NULL", "project_id=?1 AND folder_id IS NULL", id)?;
    let notes: Vec<i64> =
        t.prepare_cached("SELECT id FROM memos WHERE project_id=?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut withdrawn = Withdrawn::default();
    remove_project(t, id, false, false, &mut withdrawn)?;
    conclude(t, &mut withdrawn)?;
    w.out.notes.extend(notes);
    w.out.withdrawn.push(withdrawn);
    (w.out.projects, w.out.folders) = (true, true);
    come_out(w, &inside)
}

/// The folders and the notes these filters select by `id`: what is right in a folder or a project about to go.
/// What the user did of them until now is taken in, before they come out of it.
fn inside(w: &mut Work<'_>, folders: &str, notes: &str, id: i64) -> Result<Vec<(Kind, i64)>> {
    let mut all = Vec::new();
    for (kind, table, filter) in [(Kind::Folder, "memo_folders", folders), (Kind::Note, "memos", notes)] {
        let found: Vec<i64> =
            w.t.prepare_cached(&format!("SELECT id FROM {table} WHERE {filter} ORDER BY id"))?
                .query_map([id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
        all.extend(found.into_iter().map(|id| (kind, id)));
    }
    for (kind, id) in &all {
        capture(w.t, w.counters, *kind, &id.to_string())?;
    }
    Ok(all)
}

/// What it was in is gone: each of these is somewhere else, for every device.
fn come_out(w: &mut Work<'_>, inside: &[(Kind, i64)]) -> Result<()> {
    for (kind, id) in inside {
        w.is_there_now(*kind, *id)?;
        match kind {
            Kind::Folder => {
                if let Some(uid) = ids::uid_of(w.t, *kind, &id.to_string())? {
                    w.name_again(&uid)?;
                }
            }
            _ => {
                w.out.notes.insert(*id);
            }
        }
    }
    Ok(())
}
