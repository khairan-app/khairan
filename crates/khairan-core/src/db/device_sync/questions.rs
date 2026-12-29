//! The questions the user puts from their phone to the AI of a computer (D-023, point 10; `device_sync::questions`), in the
//! database of each of the two.
//!
//! On the phone, a question is a request of its meeting like any other, and `asked_of` names the computer that has it. No other
//! device hears of it. The computer writes nothing of it. Its meeting may be one that the computer listens to ([`elsewhere`]).
//!
//! [`elsewhere`]: super::elsewhere

use super::asks::{Computer, computers, facts};
use super::group::DeviceRow;
use super::{OFF, ids};
use crate::db::Db;
use crate::db::privacy::notes_rev;
use crate::db::requests::{insert, read_cols};
use crate::db::rows::request_row;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::inbound::device_sync::questions::fits;
use crate::model::{Intent, Request, Tier};
use crate::now_iso;
use anyhow::{Context, Error, Result, anyhow, bail};
use rusqlite::{Connection, OptionalExtension, params};

/// The level of the first version that answers questions ([`super::FORMAT_LEVEL`]).
pub(super) const LEVEL: i64 = 5;

/// `requests.asked_of` of a question that no computer has.
const NOBODY: &str = "";

/// The question `r` of this device waits for its answer, and an AI may still read its meeting, as far as is known here.
const IS_OPEN: &str = "r.asked_of IS NOT NULL AND r.status IN ('queued', 'running') AND (EXISTS (SELECT 1 FROM live_meetings m \
     LEFT JOIN projects p ON p.id = m.project_id WHERE m.id = r.meeting_id AND m.confidential = 0 AND coalesce(p.confidential, 0) = 0) \
     OR EXISTS (SELECT 1 FROM meetings_elsewhere e WHERE e.uid = r.asked_about AND NOT EXISTS (SELECT 1 FROM sync_objects o \
     JOIN projects p ON p.id = o.local_id WHERE o.kind = 'project' AND o.uid = e.project AND o.here = 1 AND p.confidential <> 0)))";

/// A question of this device that a computer is to hear of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Put {
    pub id: String,
    /// The computer that has it.
    pub of: Option<DeviceId>,
    /// `false`: its answer is here or not wanted any more, and that computer was not told.
    pub is_open: bool,
    /// The computer that has its meeting, when that one is not here: no other can say anything of it.
    pub there: Option<DeviceId>,
}

/// The questions of this device that a computer is to hear of.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Questions {
    /// Those that wait for an answer first, the oldest one first.
    pub put: Vec<Put>,
    /// The linked computers whose version answers questions, the one last in touch first.
    pub computers: Vec<DeviceId>,
    /// Why there is none.
    pub nobody: Option<String>,
}

/// Why none of `computers` can be asked anything. `None`: one can.
pub(super) fn nobody(computers: &[Computer]) -> Option<Error> {
    match computers.first() {
        None => Some(anyhow!("aucun ordinateur n'est relié à cet appareil")),
        Some(first) if !computers.iter().any(|c| c.does) => Some(anyhow!(
            "mettez à jour Khairan sur « {} » : sa version ne répond pas encore aux questions posées d'un autre appareil",
            first.name
        )),
        Some(_) => None,
    }
}

/// What the group calls the object `id`, once the other devices were told of it.
pub(super) fn told_name(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<Option<String>> {
    t.prepare_cached("SELECT uid FROM sync_objects WHERE kind=?1 AND local_id=?2 AND here=1")?
        .query_row([kind.as_str(), id], |r| r.get(0))
        .optional()
}

/// The question `id`, if it was put already.
fn kept(t: &Connection, id: &str) -> rusqlite::Result<Option<Request>> {
    t.prepare_cached(&format!("SELECT {} FROM live_requests WHERE id=?1 AND asked_of IS NOT NULL", read_cols(t)?))?
        .query_row([id], request_row)
        .optional()
}

/// A question as the user put it.
pub(super) struct Said<'a> {
    pub id: &'a str,
    /// The instant it was said at.
    pub at: &'a str,
    /// [`checked`].
    pub text: &'a str,
}

/// The question `text`, as it is put.
pub(super) fn checked(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() {
        bail!("la demande est vide");
    }
    fits(text)?;
    Ok(text)
}

/// Keeps the question `said` about the meeting `meeting`, for a computer linked to the device `me`.
pub(super) fn ask(t: &Connection, me: &str, meeting: &str, said: &Said<'_>) -> Result<Request> {
    let about = facts(t, meeting)?.context("réunion introuvable")?;
    if about.confidential {
        bail!("réunion confidentielle : aucun appel IA");
    }
    if let Some(why) = nobody(&computers(t, me, LEVEL, None)?) {
        return Err(why);
    }
    keep(t, said, Some(meeting), None)
}

/// Keeps the question `said`, that no computer has yet, about the meeting `here` or one the group names `elsewhere`.
pub(super) fn keep(t: &Connection, said: &Said<'_>, here: Option<&str>, elsewhere: Option<&str>) -> Result<Request> {
    let r = Request {
        id: said.id.into(),
        meeting_id: here.map(Into::into),
        created_at: said.at.into(),
        origin: "text".into(),
        intent: Intent::Search.as_str().into(),
        query: said.text.into(),
        context_seconds: None,
        tier: Tier::Search.as_str().into(),
        status: "queued".into(),
        started_at: None,
        finished_at: None,
        error: None,
        summary: None,
        answer_md: None,
        tools_used: vec![],
        project_id: None,
        asked_about: elsewhere.map(Into::into),
    };
    insert(t, &r)?;
    t.execute("UPDATE requests SET asked_of=?2, asked_about=?3 WHERE id=?1", params![r.id, NOBODY, r.asked_about])?;
    Ok(r)
}

impl DeviceRow {
    /// It is a computer whose version answers questions, as far as is known.
    pub(crate) fn answers(&self) -> bool {
        self.kind != "phone" && self.level.is_none_or(|level| level >= LEVEL)
    }
}

/// This device leaves its group: nobody answers what it asked any more.
pub(super) fn leave(c: &Connection) -> rusqlite::Result<()> {
    c.execute(
        "UPDATE requests SET status='cancelled', finished_at=?1 WHERE asked_of IS NOT NULL AND status IN ('queued', 'running')",
        [now_iso()],
    )?;
    c.execute("UPDATE requests SET asked_of=?1 WHERE asked_of <> ?1", [NOBODY])?;
    Ok(())
}

impl Db {
    /// The meeting and the project the group names so. `None` for one that is not here; one in the trash is.
    pub(crate) fn sync_asked_about(&self, meeting: Option<&str>, project: Option<&str>) -> Result<(Option<String>, Option<i64>)> {
        self.with(|c| {
            let local = |kind, uid: Option<&str>| uid.map_or(Ok(None), |uid| ids::local_of(c, kind, uid));
            Ok((local(Kind::Meeting, meeting)?, local(Kind::Project, project)?.and_then(|id| id.parse().ok())))
        })
    }

    /// What the group calls the meeting and the project. `None` for one the other devices were not told of.
    pub(crate) fn sync_told_names(&self, meeting: &str, project: Option<i64>) -> Result<(Option<String>, Option<String>)> {
        self.with(|c| {
            let project = project.map_or(Ok(None), |id| told_name(c, Kind::Project, &id.to_string()))?;
            Ok((told_name(c, Kind::Meeting, meeting)?, project))
        })
    }

    /// Keeps the question `text` about the meeting `meeting`, that the user puts to the AI of a linked computer.
    pub(crate) fn sync_ask(&self, meeting: &str, text: &str) -> Result<Request> {
        self.sync_ask_once(&uuid::Uuid::new_v4().to_string(), &now_iso(), meeting, text)
    }

    /// [`Db::sync_ask`] for a question that has its name already, `id`, and was said at the instant `at`. It may be put twice: the
    /// one that is kept is then the answer.
    pub(crate) fn sync_ask_once(&self, id: &str, at: &str, meeting: &str, text: &str) -> Result<Request> {
        let text = checked(text)?;
        self.with_sync(|t, counters| match kept(t, id)? {
            Some(kept) => Ok(kept),
            None => ask(t, &counters.device.to_string(), meeting, &Said { id, at, text }),
        })?
        .context(OFF)
    }

    /// The questions of this device that a computer is to hear of. `None`: there is none, as on every computer.
    pub(crate) fn sync_questions(&self) -> Result<Option<Questions>> {
        self.with(|c| {
            // One that was given up is forgotten there after a day.
            let to_tell = format!(
                "SELECT r.id, r.asked_of, {IS_OPEN} AS is_open, e.device FROM requests r \
                 LEFT JOIN meetings_elsewhere e ON e.uid = r.asked_about WHERE r.asked_of IS NOT NULL \
                 AND ({IS_OPEN} OR (r.asked_of <> ?1 AND unixepoch(coalesce(r.finished_at, r.created_at)) > unixepoch('now', '-1 day'))) \
                 ORDER BY is_open DESC, r.created_at, r.rowid"
            );
            let put: Vec<Put> = c
                .prepare_cached(&to_tell)?
                .query_map([NOBODY], |r| {
                    let there: Option<String> = r.get(3)?;
                    let there = there.as_deref().and_then(DeviceId::parse);
                    Ok(Put { id: r.get(0)?, of: DeviceId::parse(&r.get::<_, String>(1)?), is_open: r.get(2)?, there })
                })?
                .collect::<rusqlite::Result<_>>()?;
            if put.is_empty() {
                return Ok(None);
            }
            let me = "SELECT device FROM sync_state";
            let Some(me) = c.prepare_cached(me)?.query_row([], |r| r.get::<_, String>(0)).optional()? else { return Ok(None) };
            let computers = computers(c, &me, LEVEL, None)?;
            let nobody = nobody(&computers).map(|why| why.to_string());
            let answering = computers.iter().filter(|c| c.does).filter_map(|c| DeviceId::parse(&c.id));
            Ok(Some(Questions { put, computers: answering.collect(), nobody }))
        })
    }

    /// Whether a question of this device still waits for a computer to take it.
    pub(crate) fn sync_question_waits(&self) -> Result<bool> {
        self.with(|c| {
            c.prepare_cached(&format!("SELECT EXISTS (SELECT 1 FROM live_requests r WHERE r.status='queued' AND {IS_OPEN})"))?
                .query_row([], |r| r.get(0))
        })
    }

    /// Whether the question `id` of this device waits for its answer, and an AI may still read its meeting.
    pub(crate) fn sync_question_is_open(&self, id: &str) -> Result<bool> {
        self.with(|c| {
            c.prepare_cached(&format!("SELECT EXISTS (SELECT 1 FROM requests r WHERE r.id=?1 AND {IS_OPEN})"))?
                .query_row([id], |r| r.get(0))
        })
    }

    /// The question `id` is about to go to the computer `to`, with what was read of its meeting when the notes' revision was
    /// `read` ([`Db::notes_rev`]). `false`: it may not, or something it quotes was withdrawn since.
    ///
    /// Its answer may quote anything that computer has: it goes to an AI again, with a later question, only while nothing was
    /// withdrawn since (`Db::replayable_requests`).
    pub(crate) fn sync_question_goes(&self, id: &str, to: DeviceId, read: i64) -> Result<bool> {
        self.try_tx(|t| {
            if notes_rev(t)? != read {
                return Ok(false);
            }
            let goes = format!(
                "UPDATE requests AS r SET asked_of=?2, notes_rev=?3, (context_project, context_rev) = \
                 (SELECT p.id, p.source_rev FROM projects p WHERE p.id = coalesce( \
                 (SELECT m.project_id FROM live_meetings m WHERE m.id = r.meeting_id), \
                 (SELECT o.local_id FROM meetings_elsewhere e JOIN sync_objects o ON o.kind = 'project' AND o.uid = e.project \
                 WHERE e.uid = r.asked_about AND o.here = 1))) \
                 WHERE r.id=?1 AND {IS_OPEN}"
            );
            Ok(t.prepare_cached(&goes)?.execute(params![id, to.to_string(), read])? > 0)
        })
    }

    /// The computer `to` was told that the answer to the question `id` is here, or not wanted any more.
    pub(crate) fn sync_question_told(&self, id: &str, to: DeviceId) -> Result<()> {
        let told = format!("UPDATE requests AS r SET asked_of=?3 WHERE r.id=?1 AND r.asked_of=?2 AND NOT ({IS_OPEN})");
        self.with(|c| c.prepare_cached(&told)?.execute([id, &to.to_string(), NOBODY]))?;
        Ok(())
    }
}
