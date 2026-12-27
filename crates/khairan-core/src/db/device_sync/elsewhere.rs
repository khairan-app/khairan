//! A meeting that a computer listens to, followed from the user's phone (`device_sync::listening`), in the database of each of
//! the two.
//!
//! The computer: what may be said of it, and whether it will come to the phone. The phone: what the user asked about it, that
//! waits here for the meeting. It is kept once something was asked, and the rest is only shown (`service/following.rs`).

use super::asks::{computers, facts};
use super::questions::{self, Said, checked, keep, nobody, told_name};
use super::{OFF, ids};
use crate::db::Db;
use crate::device_sync::listening::{Listened, Listening};
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::model::Request;
use crate::now_iso;
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;

/// A meeting that a linked computer listens to, or that is over there and not here yet, as this phone knows it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Elsewhere {
    /// What the group calls it.
    pub uid: String,
    /// The computer.
    pub device: DeviceId,
    pub title: String,
    /// What the group calls its project.
    pub project: Option<String>,
    /// The app of the call.
    pub app: Option<String>,
    /// By the clock of this phone.
    pub started_at: String,
}

/// A meeting elsewhere, as this phone shows it.
pub(crate) struct Shown {
    pub meeting: Elsewhere,
    /// Its project here.
    pub project: Option<i64>,
    /// How many questions wait here for it.
    pub asked: u32,
    /// Its id here, once it came.
    pub here: Option<String>,
}

/// One that did not come after that long never will: its computer is not used any more.
const KEPT_DAYS: u32 = 30;

/// Whether the meeting the group names `uid` may still come to the other devices.
fn may_come(c: &Connection, uid: &str) -> rusqlite::Result<bool> {
    let Some(id) = ids::local_of(c, Kind::Meeting, uid)? else { return Ok(false) };
    if facts(c, &id)?.is_none_or(|about| about.confidential) {
        return Ok(false);
    }
    // It was read for this computer alone, and nothing was written in it since: it is over, with nothing to tell.
    let is_alone = "SELECT EXISTS (SELECT 1 FROM sync_objects WHERE kind='meeting' AND uid=?1 AND here=1 AND own IS NOT NULL) \
                    AND NOT EXISTS (SELECT 1 FROM sync_dirty WHERE kind='meeting' AND id=?2)";
    let is_alone: bool = c.prepare_cached(is_alone)?.query_row([uid, &id], |r| r.get(0))?;
    Ok(!is_alone)
}

/// The meeting the group names `uid` is here now, as `id`: what was asked about it is its own.
pub(super) fn arrived(t: &Connection, uid: &str, id: &str) -> rusqlite::Result<()> {
    t.prepare_cached("UPDATE requests SET meeting_id=?2, asked_about=NULL WHERE asked_about=?1")?.execute([uid, id])?;
    t.prepare_cached("DELETE FROM meetings_elsewhere WHERE uid=?1")?.execute([uid])?;
    Ok(())
}

/// `meeting`, as it is shown here. `None`: it is confidential here, or its project is, or the user threw it away since it came.
fn shown(c: &Connection, meeting: Elsewhere) -> rusqlite::Result<Option<Shown>> {
    if let Some(id) = ids::local_of(c, Kind::Meeting, &meeting.uid)? {
        if facts(c, &id)?.is_none_or(|about| about.confidential) {
            return Ok(None);
        }
        let project = c.prepare_cached("SELECT project_id FROM live_meetings WHERE id=?1")?.query_row([&id], |r| r.get(0))?;
        return Ok(Some(Shown { meeting, project, asked: 0, here: Some(id) }));
    }
    let project = meeting.project.as_deref().map_or(Ok(None), |uid| ids::local_of(c, Kind::Project, uid))?;
    let project: Option<(i64, bool)> = c
        .prepare_cached("SELECT id, confidential <> 0 FROM projects WHERE id=?1")?
        .query_row([project], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    if project.is_some_and(|(_, confidential)| confidential) {
        return Ok(None);
    }
    let asked = "SELECT count(*) FROM live_requests WHERE asked_about=?1 AND status <> 'cancelled'";
    let asked = c.prepare_cached(asked)?.query_row([&meeting.uid], |r| r.get(0))?;
    Ok(Some(Shown { meeting, project: project.map(|(id, _)| id), asked, here: None }))
}

/// What a phone may hear of the meeting `id`, that this computer listens to, and what the group calls it, once it has a name there.
/// `None`: it is confidential, or in the trash.
fn listened(c: &Connection, id: &str) -> rusqlite::Result<Option<(Listened, Option<String>)>> {
    let listened = "SELECT coalesce(m.title, ''), m.call_app, m.project_id, coalesce(max(unixepoch('now') - unixepoch(m.started_at), 0), 0) \
         FROM live_meetings m LEFT JOIN projects p ON p.id = m.project_id \
         WHERE m.id = ?1 AND m.confidential = 0 AND coalesce(p.confidential, 0) = 0";
    let row = c
        .prepare_cached(listened)?
        .query_row([id], |r| {
            let said = Listened { title: r.get(0)?, app: r.get(1)?, seconds: r.get(3)?, ..Listened::default() };
            Ok((said, r.get::<_, Option<i64>>(2)?))
        })
        .optional()?;
    let Some((said, project)) = row else { return Ok(None) };
    let project = project.map_or(Ok(None), |project| told_name(c, Kind::Project, &project.to_string()))?;
    let uid = told_name(c, Kind::Meeting, id)?.map_or_else(|| ids::kept_name(c, Kind::Meeting, id), |uid| Ok(Some(uid)))?;
    Ok(Some((Listened { project, ..said }, uid)))
}

/// Of the meetings that the group names so, those that will not come to the other devices: deleted, in the trash, confidential, or
/// over with nothing in them that anyone would look for.
fn will_not_come(c: &Connection, about: &BTreeSet<String>) -> rusqlite::Result<Vec<String>> {
    let mut gone = Vec::new();
    for uid in about {
        if !may_come(c, uid)? {
            gone.push(uid.clone());
        }
    }
    Ok(gone)
}

impl Db {
    /// What a phone may hear of the meeting `id`, that this computer listens to, whose pauses are not known here, and which of the
    /// meetings `about` will not come to it. Both are read at once: one that turns confidential between the two would be said to be
    /// listened to, and gone.
    pub(crate) fn sync_listening(&self, id: Option<&str>, about: &BTreeSet<String>) -> Result<Listening> {
        let read = || self.with(|c| Ok((id.map_or(Ok(None), |id| listened(c, id))?, will_not_come(c, about)?)));
        let (mut said, mut gone) = read()?;
        if let (Some(id), Some((_, None))) = (id, &said) {
            // It has the same one once it is over.
            self.with_sync(|t, _| Ok(ids::uid_of(t, Kind::Meeting, id)?))?;
            (said, gone) = read()?;
        }
        Ok(Listening { meeting: said.and_then(|(said, uid)| Some(Listened { uid: uid?, ..said })), gone })
    }

    /// Keeps the question `text` that the user puts to the AI of a computer about `about`, a meeting of that one.
    pub(crate) fn sync_ask_elsewhere(&self, about: &Elsewhere, text: &str) -> Result<Request> {
        let (id, at) = (uuid::Uuid::new_v4().to_string(), now_iso());
        let said = Said { id: &id, at: &at, text: checked(text)? };
        self.with_sync(|t, counters| {
            let (me, device) = (counters.device.to_string(), about.device.to_string());
            if let Some(id) = ids::local_of(t, Kind::Meeting, &about.uid)? {
                // It came a moment ago.
                return questions::ask(t, &me, &id, &said);
            }
            let project = about.project.as_deref().map_or(Ok(None), |uid| ids::local_of(t, Kind::Project, uid))?;
            let is_locked = "SELECT EXISTS (SELECT 1 FROM projects WHERE id=?1 AND confidential <> 0)";
            if t.prepare_cached(is_locked)?.query_row([project], |r| r.get(0))? {
                bail!("projet confidentiel : aucun appel IA");
            }
            let there: Vec<_> = computers(t, &me, questions::LEVEL, None)?.into_iter().filter(|c| c.id == device).collect();
            if there.is_empty() {
                bail!("réunion introuvable");
            }
            if let Some(why) = nobody(&there) {
                return Err(why);
            }
            t.prepare_cached(
                "INSERT INTO meetings_elsewhere (uid, device, title, project, call_app, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
                 ON CONFLICT(uid) DO UPDATE SET device=excluded.device, title=excluded.title, project=excluded.project, \
                 call_app=excluded.call_app",
            )?
            .execute(params![about.uid, device, about.title, about.project, about.app, about.started_at])?;
            keep(t, &said, None, Some(&about.uid))
        })?
        .context(OFF)
    }

    /// The meetings elsewhere that something was asked about, the one that started first, first.
    pub(crate) fn sync_elsewhere(&self) -> Result<Vec<Elsewhere>> {
        let kept = "SELECT uid, device, title, project, call_app, started_at FROM meetings_elsewhere ORDER BY unixepoch(started_at), uid";
        let rows: Vec<(String, Elsewhere)> = self.with(|c| {
            c.prepare_cached(kept)?
                .query_map([], |r| {
                    let (uid, title, started_at) = (r.get(0)?, r.get(2)?, r.get(5)?);
                    let row = Elsewhere { uid, device: DeviceId::BEFORE, title, project: r.get(3)?, app: r.get(4)?, started_at };
                    Ok((r.get(1)?, row))
                })?
                .collect()
        })?;
        rows.into_iter()
            .map(|(id, row)| Ok(Elsewhere { device: DeviceId::parse(&id).context("identifiant d'appareil illisible")?, ..row }))
            .collect()
    }

    /// The meetings elsewhere, as this phone shows them, each once: those `heard` of, as their computers tell, and those that
    /// something was asked about.
    pub(crate) fn sync_shown_elsewhere(&self, heard: Vec<Elsewhere>) -> Result<Vec<Shown>> {
        let mut all: Vec<Elsewhere> = Vec::new();
        for meeting in heard.into_iter().chain(self.sync_elsewhere()?) {
            if all.iter().all(|m| m.uid != meeting.uid) {
                all.push(meeting);
            }
        }
        if all.is_empty() {
            return Ok(Vec::new());
        }
        self.with(|c| all.into_iter().filter_map(|meeting| shown(c, meeting).transpose()).collect())
    }

    /// What the computer `from` says it listens to, and of the meetings that were asked about here. Those that will not come are
    /// forgotten, with what was asked. Whether anything changed here.
    pub(crate) fn sync_heard(&self, from: DeviceId, said: &Listening) -> Result<bool> {
        if self.sync_elsewhere()?.is_empty() {
            return Ok(false);
        }
        let from = from.to_string();
        self.tx(|t| {
            let mut changed = 0;
            for uid in &said.gone {
                changed += t.prepare_cached("DELETE FROM meetings_elsewhere WHERE uid=?1 AND device=?2")?.execute([uid, &from])?;
            }
            if let Some(m) = &said.meeting {
                let now = "UPDATE meetings_elsewhere SET title=?3, project=?4, call_app=?5 \
                           WHERE uid=?1 AND device=?2 AND (title, project, call_app) IS NOT (?3, ?4, ?5)";
                changed += t.prepare_cached(now)?.execute(params![m.uid, from, m.title, m.project, m.app])?;
            }
            Ok(changed > 0)
        })
    }

    /// Gives the meetings elsewhere that are here by now what was asked about them, and forgets those that cannot come: their
    /// computer left the group, or never came back. Whether anything changed.
    pub(crate) fn sync_settle_elsewhere(&self) -> Result<bool> {
        let kept = self.sync_elsewhere()?;
        if kept.is_empty() {
            return Ok(false);
        }
        self.tx(|t| {
            let mut changed = false;
            for m in kept {
                // The exchanges do it as they bring it (`meetings::make`). A file may bring it too.
                if let Some(id) = ids::local_of(t, Kind::Meeting, &m.uid)? {
                    arrived(t, &m.uid, &id)?;
                    changed = true;
                }
            }
            let lost = "DELETE FROM meetings_elsewhere WHERE device NOT IN (SELECT id FROM sync_devices WHERE removed_at IS NULL) \
                        OR unixepoch(started_at) < unixepoch('now', '-' || ?1 || ' days')";
            Ok(t.prepare_cached(lost)?.execute([KEPT_DAYS])? > 0 || changed)
        })
    }
}
