//! Changes that take meetings, projects or notes away from the AI: confidentiality, deletion,
//! project membership. Each one commits the whole transition (flags, derived status, queued jobs and
//! requests) in a single transaction and returns what it withdrew, so that the core can stop the
//! runs in flight once it is committed (`Inner::settle`, `Inner::stop_runs`).

use super::Db;
use super::domain::kind_list;
use super::links::{MEMO_CONFIDENTIAL, Seeds, confidential_labels, mark_extracts_of, reindex_memo, spread};
use crate::context::{MAX_CONTEXT_CHARS, MAX_PROJECT_CHARS};
use crate::core::{RunScope, SourcesChanged};
use crate::model::JobKind;
use crate::now_iso;
use anyhow::{Context, Result, anyhow, bail};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

/// What a committed change took away from the AI.
#[must_use = "runs in flight are only stopped by `Inner::settle`"]
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Withdrawn {
    /// Meetings that are now confidential.
    pub confidential: Vec<String>,
    /// Meetings that no longer exist.
    pub deleted: Vec<String>,
    /// Meetings moved to the trash (#1258): kept, but nothing reads them any more.
    pub trashed: Vec<String>,
    /// Meetings that left a project, with that project.
    pub moved: Vec<(String, i64)>,
    /// Projects that are now confidential or no longer exist.
    pub projects: Vec<i64>,
    /// Projects that lost a readable meeting: what was derived from all of them is stale.
    pub members: Vec<i64>,
    /// Requests cancelled by the change.
    pub requests: Vec<String>,
    /// Notes made confidential by the change: by their own switch, by their project (made
    /// confidential, or one they joined or were merged into), and those that cite what became
    /// confidential (`links::spread`). Their jobs were cancelled with the change ([`memos_withdrawn`]).
    pub memos: Vec<i64>,
    /// Notes deleted by the change, with their jobs.
    pub deleted_memos: Vec<i64>,
    /// One of the notes withdrawn could have been read by an agent (public and not empty before the
    /// change): the notes' revision went up ([`memos_withdrawn`]), and the runs that could read any
    /// note stop (`RunScope::notes_rev`).
    pub notes_rev_raised: bool,
    /// Notes holding a reference the change flagged itself (to an extract of a meeting made
    /// confidential, deleted with it): the spread starts from them too.
    pub(super) citers: Vec<i64>,
}

/// A meeting deleted from the trash, with what is left to forget of its runs.
#[derive(Debug)]
pub(crate) struct TrashedRun {
    pub id: String,
    pub agent: Option<String>,
    pub session_id: Option<String>,
}

/// Result of attaching a meeting to a project or detaching it.
#[derive(Debug)]
pub(crate) struct Attached {
    /// `false` when the meeting already was where it was asked to go.
    pub changed: bool,
    pub withdrawn: Withdrawn,
}

impl Withdrawn {
    /// What a change of notes alone withdrew: the notes it made confidential and those it deleted,
    /// and whether that raised the notes' revision.
    pub(crate) fn notes(confidential: Vec<i64>, deleted: Vec<i64>, notes_rev_raised: bool) -> Withdrawn {
        Withdrawn { memos: confidential, deleted_memos: deleted, notes_rev_raised, ..Default::default() }
    }

    fn member_lost(&mut self, project_id: i64) {
        if !self.members.contains(&project_id) {
            self.members.push(project_id);
        }
    }
}

/// Why a run may not start, or its answer may not be kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    MeetingMissing,
    MeetingConfidential,
    ProjectMissing,
    ProjectConfidential,
    NoteMissing,
    NoteConfidential,
    /// What the run reads is no longer what its prompt was built from.
    SourcesChanged,
}

impl Refusal {
    pub(crate) fn into_error(self) -> anyhow::Error {
        match self {
            Refusal::MeetingMissing => anyhow!("réunion introuvable"),
            Refusal::MeetingConfidential => anyhow!("réunion confidentielle : aucun appel IA"),
            Refusal::ProjectMissing => anyhow!("projet introuvable"),
            Refusal::ProjectConfidential => anyhow!("projet confidentiel : aucun appel IA"),
            Refusal::NoteMissing => anyhow!("note introuvable"),
            Refusal::NoteConfidential => anyhow!("note confidentielle : aucun appel IA"),
            Refusal::SourcesChanged => SourcesChanged::default().into(),
        }
    }
}

/// When a run is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    /// Before anything is sent: it must have been prepared for the meeting's project of today, whose
    /// agent and sources apply.
    Start,
    /// Once it was sent: a meeting that joined its first project since took nothing away.
    Use,
}

/// Whether everything a run reads may (still) be read, `None` when it may.
fn refusal(c: &Connection, scope: &RunScope, moment: Moment) -> rusqlite::Result<Option<Refusal>> {
    let project_refusal = |id: i64| -> rusqlite::Result<Option<Refusal>> {
        Ok(match project_flags(c, id)? {
            None => Some(Refusal::ProjectMissing),
            Some((true, _)) if !scope.local => Some(Refusal::ProjectConfidential),
            Some((true, _)) => None,
            Some((false, _)) => None,
        })
    };
    if let Some(id) = &scope.meeting {
        let (project, confidential) = match live_membership(c, id)? {
            None => return Ok(Some(Refusal::MeetingMissing)),
            Some(m) => m,
        };
        // Confidential: no AI call that leaves the computer; the local AI may read it (D-001).
        if confidential && !scope.local {
            return Ok(Some(Refusal::MeetingConfidential));
        }
        if let Some(r) = project.map(project_refusal).transpose()?.flatten() {
            return Ok(Some(r));
        }
        if project != scope.project && (moment == Moment::Start || scope.project.is_some()) {
            return Ok(Some(Refusal::SourcesChanged));
        }
    }
    if let Some(p) = scope.project {
        if let Some(r) = project_refusal(p)? {
            return Ok(Some(r));
        }
        if scope.project_rev.is_some() {
            let rev: Option<i64> = c.query_row("SELECT source_rev FROM projects WHERE id=?1", [p], |r| r.get(0)).optional()?;
            if rev != scope.project_rev {
                return Ok(Some(Refusal::SourcesChanged));
            }
        }
    }
    for id in &scope.sources {
        let readable = membership(c, id)?.is_some_and(|(p, confidential)| !confidential && (scope.project.is_none() || p == scope.project));
        if !readable {
            return Ok(Some(Refusal::SourcesChanged));
        }
    }
    // Confidential note: no AI call that leaves the computer; the local AI may rewrite it on
    // request (D-016). The full rule: its flag, its project's, and what it cites (already carried
    // by its flag: `links::spread` runs with every write that could change it).
    for &id in &scope.notes {
        let secret = c
            .prepare_cached(&format!("SELECT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1 AND deleted_at IS NULL"))?
            .query_row([id], |r| r.get::<_, bool>(0))
            .optional()?;
        match secret {
            None => return Ok(Some(Refusal::NoteMissing)),
            Some(true) if !scope.local => return Ok(Some(Refusal::NoteConfidential)),
            Some(true) | Some(false) => {}
        }
    }
    // A run that could read any public note: a note withdrawn since may be in what it read.
    if let Some(rev) = scope.notes_rev
        && notes_rev(c)? != rev
    {
        return Ok(Some(Refusal::SourcesChanged));
    }
    Ok(None)
}

/// `runtime` key of the notes' revision: raised each time notes turn confidential or are deleted
/// ([`memos_withdrawn`]). A run that could read any public note (Sténo's own MCP server ticked as a
/// connector, `RunScope::notes_rev`) is checked against it, and so is an answer before it is sent to
/// an agent again (`requests.notes_rev`).
const NOTES_REV_KEY: &str = "notes_rev";

/// The notes' revision ([`NOTES_REV_KEY`]); 0 before any note was withdrawn.
pub(super) fn notes_rev(c: &Connection) -> rusqlite::Result<i64> {
    let value: Option<String> =
        c.prepare_cached("SELECT value FROM runtime WHERE key=?1")?.query_row([NOTES_REV_KEY], |r| r.get(0)).optional()?;
    Ok(value.and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// [`spread`] from `seeds`, then [`memos_withdrawn`] for the notes it flagged, which it returns:
/// for a write that can only make notes confidential through what they cite (a meeting or a project
/// created confidential). The notes it flags were public.
pub(super) fn spread_withdrawing(c: &Connection, seeds: &Seeds) -> rusqlite::Result<Vec<i64>> {
    let flagged = spread(c, seeds)?;
    memos_withdrawn(c, &flagged, &[], &[])?;
    Ok(flagged)
}

/// Whether the memo has text an agent could quote: a title, or a body that is not only blank.
/// Reads the body of one note, only for a note being withdrawn.
pub(super) fn memo_has_text(c: &Connection, id: i64) -> rusqlite::Result<bool> {
    Ok(c.prepare_cached(
        "SELECT trim(title, char(32, 9, 10, 13)) <> '' \
           OR EXISTS (SELECT 1 FROM memo_bodies b WHERE b.memo_id = memos.id AND trim(b.body, char(32, 9, 10, 13)) <> '') \
         FROM memos WHERE id=?1",
    )?
    .query_row([id], |r| r.get::<_, bool>(0))
    .optional()?
    .unwrap_or(false))
}

/// What notes turning confidential (`confidential`) or deleted (`deleted`) take away, in the
/// transaction of the change: the confidential ones' queued and running jobs are cancelled and the
/// deleted ones' are removed (every kind: a confidential note is read by no AI, local included,
/// D-013 point 4). When one of them could have been read by an agent before the change, the notes'
/// revision ([`NOTES_REV_KEY`]) goes up, so that an answer that could quote any note is no longer
/// sent to an agent again, and the agent sessions of the meetings where such an answer was given
/// are forgotten (resuming one would send it again). A note could not have been read when it is in
/// `unread` (the caller knows it was confidential before the change, or empty before its deletion)
/// or, for a confidential one, has no text ([`memo_has_text`]): the editor deletes the empty notes
/// it leaves all the time, and that never makes an answer stale. Nothing when both lists are empty:
/// a note write that withdraws nothing costs nothing more. Returns whether the revision went up.
pub(super) fn memos_withdrawn(t: &Connection, confidential: &[i64], deleted: &[i64], unread: &[i64]) -> rusqlite::Result<bool> {
    if confidential.is_empty() && deleted.is_empty() {
        return Ok(false);
    }
    for &id in confidential {
        // Remote jobs for the note are cancelled; a local-AI rewrite (D-016) stays offline.
        t.prepare_cached(
            "UPDATE jobs SET status='cancelled' WHERE memo_id=?1 AND status IN ('pending','running') \
             AND NOT (type = 'rewrite_memo' AND json_extract(payload, '$.local') = 1)",
        )?
        .execute([id])?;
        // A note that turned confidential must not keep an earlier remote agent proposal (D-017),
        // nor a rewrite a remote agent wrote; one by the local AI may stay (D-016).
        t.prepare_cached("DELETE FROM memo_assists WHERE memo_id=?1")?.execute([id])?;
        t.prepare_cached("DELETE FROM memo_rewrites WHERE memo_id=?1 AND agent <> ?2")?
            .execute(params![id, crate::local_model::AGENT_ID])?;
    }
    for &id in deleted {
        t.prepare_cached("DELETE FROM jobs WHERE memo_id=?1")?.execute([id])?;
    }
    // Stops at the first note that could have been read.
    let mut readable = deleted.iter().any(|id| !unread.contains(id));
    for &id in confidential {
        if readable {
            break;
        }
        readable = !unread.contains(&id) && memo_has_text(t, id)?;
    }
    if !readable {
        return Ok(false);
    }
    t.prepare_cached(
        "INSERT INTO runtime (key, value, updated_at) VALUES (?1, '1', ?2) \
         ON CONFLICT(key) DO UPDATE SET value = CAST(value AS INTEGER) + 1, updated_at = excluded.updated_at",
    )?
    .execute(params![NOTES_REV_KEY, now_iso()])?;
    t.prepare_cached(
        "UPDATE meetings SET agent_session_id=NULL WHERE agent_session_id IS NOT NULL \
         AND (id IN (SELECT meeting_id FROM requests WHERE notes_rev IS NOT NULL) \
           OR id IN (SELECT meeting_id FROM reports WHERE correlation_notes_rev IS NOT NULL) \
           OR id IN (SELECT meeting_id FROM actions WHERE check_notes_rev IS NOT NULL))",
    )?
    .execute([])?;
    Ok(true)
}

/// Refuses a write whose content comes from a run that may no longer be used.
pub(super) fn require_readable(c: &Connection, scope: &RunScope) -> Result<()> {
    match refusal(c, scope, Moment::Use)? {
        Some(r) => Err(r.into_error()),
        None => Ok(()),
    }
}

/// Forgets what was derived from the project's meetings: its status (the row stays, empty: it is
/// written again after the next summary), and what its meetings' runs left behind.
fn drop_derived(t: &Transaction<'_>, project_id: i64) -> rusqlite::Result<()> {
    t.execute("UPDATE projects SET source_rev = source_rev + 1 WHERE id=?1", [project_id])?;
    t.execute("UPDATE project_status SET markdown='', context_proposal=NULL, inputs=NULL WHERE project_id=?1", [project_id])?;
    forget_members_runs(t, project_id)
}

/// Forgets the agent sessions and the action checks of a project's meetings: they were made with
/// what other meetings of the project said.
fn forget_members_runs(t: &Transaction<'_>, project_id: i64) -> rusqlite::Result<()> {
    t.execute("UPDATE meetings SET agent_session_id=NULL WHERE project_id=?1", [project_id])?;
    t.execute(
        "UPDATE actions SET check_status=NULL, check_evidence=NULL, check_url=NULL, checked_at=NULL, check_notes_rev=NULL \
         WHERE check_status IS NOT NULL AND meeting_id IN (SELECT id FROM meetings WHERE project_id=?1)",
        [project_id],
    )?;
    Ok(())
}

/// Whether a meeting may have contributed to what its project derived: something was said, written
/// or answered in it.
fn contributed(t: &Transaction<'_>, meeting_id: &str) -> rusqlite::Result<bool> {
    t.query_row(
        "SELECT EXISTS (SELECT 1 FROM reports WHERE meeting_id=?1) OR EXISTS (SELECT 1 FROM decisions WHERE meeting_id=?1) \
           OR EXISTS (SELECT 1 FROM actions WHERE meeting_id=?1) OR EXISTS (SELECT 1 FROM segments WHERE meeting_id=?1) \
           OR EXISTS (SELECT 1 FROM notes WHERE meeting_id=?1) \
           OR EXISTS (SELECT 1 FROM requests WHERE meeting_id=?1 AND status='done')",
        [meeting_id],
        |r| r.get(0),
    )
}

/// [`membership`] of a meeting outside the trash: what a command or a run may act on.
fn live_membership(t: &Connection, meeting_id: &str) -> rusqlite::Result<Option<(Option<i64>, bool)>> {
    t.query_row("SELECT project_id, confidential <> 0 FROM live_meetings WHERE id=?1", [meeting_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

/// Project of a meeting and whether the meeting is confidential, trashed or not (what changes a
/// whole project reaches the meetings in the trash too); `None` when it does not exist.
fn membership(t: &Connection, meeting_id: &str) -> rusqlite::Result<Option<(Option<i64>, bool)>> {
    t.query_row("SELECT project_id, confidential <> 0 FROM meetings WHERE id=?1", [meeting_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()
}

/// Whether a project is confidential, and archived; `None` when it does not exist.
pub(super) fn project_flags(t: &Connection, project_id: i64) -> rusqlite::Result<Option<(bool, bool)>> {
    t.query_row("SELECT confidential <> 0, archived <> 0 FROM projects WHERE id=?1", [project_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

/// Ids of the queued or running requests selected by `filter` on `?1`.
fn active_requests(t: &Transaction<'_>, filter: &str, value: &dyn rusqlite::ToSql) -> rusqlite::Result<Vec<String>> {
    let mut st = t.prepare(&format!("SELECT id FROM requests WHERE status IN ('queued','running') AND {filter}"))?;
    let rows = st.query_map([value], |r| r.get(0))?;
    rows.collect()
}

/// Cancels the queued or running requests selected by `filter` on `?1`, with their jobs.
fn cancel_requests(t: &Transaction<'_>, filter: &str, value: &dyn rusqlite::ToSql, w: &mut Withdrawn) -> rusqlite::Result<()> {
    for id in active_requests(t, filter, value)? {
        t.execute("UPDATE requests SET status='cancelled', finished_at=?2 WHERE id=?1", params![id, now_iso()])?;
        t.execute(
            "UPDATE jobs SET status='cancelled' WHERE type=?2 AND status IN ('pending','running') \
             AND json_extract(payload, '$.request_id')=?1",
            params![id, JobKind::Request],
        )?;
        w.requests.push(id);
    }
    Ok(())
}

/// Cancels the project's own queued or running work: jobs, and questions about its meetings.
fn cancel_project_work(t: &Transaction<'_>, project_id: i64, w: &mut Withdrawn) -> rusqlite::Result<()> {
    cancel_project_jobs(t, project_id)?;
    cancel_requests(t, "project_id=?1", &project_id, w)
}

fn cancel_project_jobs(t: &Transaction<'_>, project_id: i64) -> rusqlite::Result<usize> {
    t.execute(
        &format!(
            "UPDATE jobs SET status='cancelled' WHERE type IN ({}) AND status IN ('pending','running') \
             AND json_extract(payload, '$.project_id')=?1",
            kind_list(JobKind::ALL.into_iter().filter(|k| k.is_about_a_project()))
        ),
        [project_id],
    )
}

/// Makes a meeting confidential: its requests and AI jobs are cancelled, a summary being written
/// is dropped (the meeting does not stay "in progress"), its extracts, suggested extracts and
/// chapters are deleted, and its project forgets what it derived.
pub(super) fn make_confidential(t: &Transaction<'_>, meeting_id: &str, w: &mut Withdrawn) -> rusqlite::Result<()> {
    let Some((project, already)) = membership(t, meeting_id)? else { return Ok(()) };
    t.execute(
        "UPDATE meetings SET confidential=1, status=CASE status WHEN 'processing' THEN 'done' ELSE status END WHERE id=?1",
        [meeting_id],
    )?;
    cancel_requests(t, "meeting_id=?1", &meeting_id, w)?;
    // Its kept audio goes (D-004): the file is removed once committed (`Inner::settle`).
    t.execute("DELETE FROM meeting_audio WHERE meeting_id=?1", [meeting_id])?;
    // Its extracts go with it (issue #947): a confidential meeting has none to pass on. The notes
    // that cite one remember it was confidential.
    w.citers.extend(mark_extracts_of(t, meeting_id)?);
    t.execute("DELETE FROM extracts WHERE meeting_id=?1", [meeting_id])?;
    // So do its suggested extracts and, when it was not confidential yet, its chapters (issue
    // #1030): a confidential meeting only has those of a summary the local AI writes (D-001).
    t.execute("DELETE FROM extract_suggestions WHERE meeting_id=?1", [meeting_id])?;
    super::mentions::forget_mentions(t, meeting_id)?;
    if !already {
        t.execute("DELETE FROM chapters WHERE meeting_id=?1", [meeting_id])?;
    }
    t.execute(
        &format!(
            "UPDATE jobs SET status='cancelled' WHERE meeting_id=?1 AND type IN ({}) AND status IN ('pending','running')",
            kind_list(JobKind::ALL.into_iter().filter(|k| k.stops_with_a_confidential_meeting()))
        ),
        [meeting_id],
    )?;
    if let Some(p) = project
        && !already
        && contributed(t, meeting_id)?
    {
        w.member_lost(p);
    }
    w.confidential.push(meeting_id.to_string());
    Ok(())
}

/// A meeting stops belonging to its project, if any: it keeps nothing that its project's other
/// meetings contributed to.
pub(super) fn leave_project(t: &Transaction<'_>, meeting_id: &str, w: &mut Withdrawn) -> rusqlite::Result<()> {
    if let Some((Some(p), confidential)) = membership(t, meeting_id)? {
        if !confidential && contributed(t, meeting_id)? {
            w.member_lost(p);
        }
        t.execute("UPDATE meetings SET agent_session_id=NULL WHERE id=?1", [meeting_id])?;
        t.execute(
            "UPDATE actions SET check_status=NULL, check_evidence=NULL, check_url=NULL, checked_at=NULL, check_notes_rev=NULL \
             WHERE meeting_id=?1 AND check_status IS NOT NULL",
            [meeting_id],
        )?;
        w.moved.push((meeting_id.to_string(), p));
    }
    Ok(())
}

/// Moves a meeting to a project (`None`: out of any). A confidential project makes it confidential.
fn attach(t: &Transaction<'_>, meeting_id: &str, project_id: Option<i64>, w: &mut Withdrawn) -> Result<bool> {
    let (current, confidential) = membership(t, meeting_id)?.context("réunion introuvable")?;
    let target = match project_id {
        Some(p) => Some(project_flags(t, p)?.context("projet introuvable")?),
        None => None,
    };
    if current != project_id {
        if target.is_some_and(|(_, archived)| archived) {
            bail!("ce projet est archivé");
        }
        leave_project(t, meeting_id, w)?;
        t.execute("UPDATE meetings SET project_id=?2 WHERE id=?1", params![meeting_id, project_id])?;
    }
    if target.is_some_and(|(secret, _)| secret) && !confidential {
        make_confidential(t, meeting_id, w)?;
    }
    Ok(current != project_id)
}

/// Project of an active memo and whether the memo is confidential; `None` when it does not exist
/// or is in the trash.
fn memo_membership(t: &Connection, memo_id: i64) -> rusqlite::Result<Option<(Option<i64>, bool)>> {
    t.query_row("SELECT project_id, confidential <> 0 FROM memos WHERE id=?1 AND deleted_at IS NULL", [memo_id], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })
    .optional()
}

/// Moves a memo to a project (`None`: out of any), at its root (out of its folder, #1221). A
/// confidential project makes it confidential; leaving a project never makes it public again. Each change raises the memo's revision
/// ([`super::Db::update_memo`] counts its whole call as one).
pub(super) fn attach_memo(t: &Transaction<'_>, memo_id: i64, project_id: Option<i64>) -> Result<bool> {
    let (current, _) = memo_membership(t, memo_id)?.context("note introuvable")?;
    let target = match project_id {
        Some(p) => Some(project_flags(t, p)?.context("projet introuvable")?),
        None => None,
    };
    if current != project_id {
        if target.is_some_and(|(_, archived)| archived) {
            bail!("ce projet est archivé");
        }
        // Its folder was one of the project it leaves (#1221): at the root of the new one.
        t.execute("UPDATE memos SET project_id=?2, folder_id=NULL, revision=revision+1 WHERE id=?1", params![memo_id, project_id])?;
    }
    if target.is_some_and(|(secret, _)| secret) {
        t.execute("UPDATE memos SET confidential=1, revision=revision+1 WHERE id=?1 AND confidential=0", [memo_id])?;
    }
    Ok(current != project_id)
}

/// Most labels a refusal names, and characters of each.
const MAX_REFUSAL_LABELS: usize = 5;
const MAX_REFUSAL_LABEL_CHARS: usize = 80;

/// Makes a memo confidential, or not. A memo of a confidential project stays so, and so does a
/// memo that still cites confidential content: its references are checked against their targets
/// of now first (a meeting made public again no longer blocks; a deleted one blocks as it was last
/// seen), and the refusal names them. A memo citing itself is never blocked by it. Returns whether
/// that check changed the memo's references ([`super::links::LinkDiff::changed`]).
pub(super) fn set_memo_confidential(t: &Transaction<'_>, memo_id: i64, on: bool) -> Result<bool> {
    let (project, _) = memo_membership(t, memo_id)?.context("note introuvable")?;
    let mut links_changed = false;
    if !on {
        if let Some(p) = project
            && project_flags(t, p)?.is_none_or(|(secret, _)| secret)
        {
            bail!("le projet de cette note est confidentiel");
        }
        let body: String =
            t.query_row("SELECT body FROM memo_bodies WHERE memo_id=?1", [memo_id], |r| r.get(0)).optional()?.unwrap_or_default();
        links_changed = reindex_memo(t, memo_id, &body)?.changed;
        let (labels, unnamed) = confidential_labels(t, memo_id, &body)?;
        if !labels.is_empty() || unnamed {
            let mut named: Vec<String> = labels
                .iter()
                .take(MAX_REFUSAL_LABELS)
                .map(|l| format!("« {} »", crate::text::truncate(l, MAX_REFUSAL_LABEL_CHARS)))
                .collect();
            // More than can be named, or a reference with neither label nor title.
            if labels.len() > MAX_REFUSAL_LABELS || unnamed {
                named.push("…".into());
            }
            bail!("cette note cite du contenu confidentiel : {}", named.join(", "));
        }
    }
    t.execute("UPDATE memos SET confidential=?2, revision=revision+1 WHERE id=?1 AND confidential<>?2", params![memo_id, on])?;
    Ok(links_changed)
}

pub(super) fn delete_meeting(t: &Transaction<'_>, meeting_id: &str, w: &mut Withdrawn) -> rusqlite::Result<()> {
    leave_project(t, meeting_id, w)?;
    w.requests.extend(active_requests(t, "meeting_id=?1", &meeting_id)?);
    t.execute("DELETE FROM jobs WHERE meeting_id=?1", [meeting_id])?;
    t.execute("DELETE FROM meetings WHERE id=?1", [meeting_id])?;
    w.deleted.push(meeting_id.to_string());
    Ok(())
}

/// Whether a planned meeting holds nothing the user wrote or added: nothing to put in the trash,
/// as for a blank note. What the calendar gave (title, event, participants) is not theirs.
fn blank_planned(t: &Connection, meeting_id: &str) -> rusqlite::Result<bool> {
    t.query_row(
        "SELECT status = 'planned' \
           AND NOT EXISTS (SELECT 1 FROM notes WHERE meeting_id=?1 AND (kind <> 'text' OR trim(COALESCE(text, '')) <> '')) \
           AND NOT EXISTS (SELECT 1 FROM meeting_context WHERE meeting_id=?1 AND (trim(text) <> '' OR COALESCE(template, '') <> '')) \
           AND NOT EXISTS (SELECT 1 FROM context_files WHERE meeting_id=?1) \
           AND NOT EXISTS (SELECT 1 FROM meeting_tags WHERE meeting_id=?1) \
           AND NOT EXISTS (SELECT 1 FROM meeting_participants WHERE meeting_id=?1 AND source = 'manual') \
           AND NOT EXISTS (SELECT 1 FROM requests WHERE meeting_id=?1) \
         FROM meetings WHERE id=?1",
        [meeting_id],
        |r| r.get(0),
    )
}

/// Moves a meeting to the trash (#1258): its requests and jobs are cancelled, its project forgets
/// what it derived from it, and nothing reads it until [`restore_meeting`]. The text that was not
/// written from its recording yet stays to be (`Db::text_left`), and its recording with it. A blank planned meeting
/// is deleted at once. Returns whether it went to the trash. Refused for an unknown or already
/// trashed meeting, and for one being listened to.
pub(super) fn trash_meeting(t: &Transaction<'_>, meeting_id: &str, w: &mut Withdrawn) -> Result<bool> {
    let status: Option<String> = t.query_row("SELECT status FROM live_meetings WHERE id=?1", [meeting_id], |r| r.get(0)).optional()?;
    match status.as_deref() {
        None => bail!("réunion introuvable"),
        Some("live") => bail!("arrêtez l'écoute avant de supprimer cette réunion"),
        Some(_) => {}
    }
    if blank_planned(t, meeting_id)? {
        delete_meeting(t, meeting_id, w)?;
        return Ok(false);
    }
    if let Some((Some(p), false)) = membership(t, meeting_id)?
        && contributed(t, meeting_id)?
    {
        w.member_lost(p);
    }
    cancel_requests(t, "meeting_id=?1", &meeting_id, w)?;
    t.execute("UPDATE jobs SET status='cancelled' WHERE meeting_id=?1 AND status IN ('pending','running')", [meeting_id])?;
    // A summary being written is dropped: the meeting does not come back « in progress ».
    t.execute(
        "UPDATE meetings SET deleted_at=?2, status=CASE status WHEN 'processing' THEN 'done' ELSE status END WHERE id=?1",
        params![meeting_id, now_iso()],
    )?;
    w.trashed.push(meeting_id.to_string());
    Ok(true)
}

/// Takes a meeting out of the trash, as it was: the text that was not written from its recording is queued again.
/// `None` when it is not in it; else the notes that citing it again made confidential (`links::spread`).
pub(super) fn restore_meeting(t: &Transaction<'_>, meeting_id: &str) -> rusqlite::Result<Option<Vec<i64>>> {
    if t.execute("UPDATE meetings SET deleted_at=NULL WHERE id=?1 AND deleted_at IS NOT NULL", [meeting_id])? == 0 {
        return Ok(None);
    }
    super::jobs::write_text_again(t, meeting_id)?;
    Ok(Some(spread_withdrawing(t, &Seeds::meeting(meeting_id))?))
}

/// Which meetings of the trash a permanent deletion takes.
#[derive(Debug, Clone, Copy)]
pub(crate) enum FromTrash<'a> {
    One(&'a str),
    /// Every one (« Vider la corbeille »).
    All,
    /// Those trashed before this instant (RFC 3339): the 30 days are over.
    Before(&'a str),
}

fn member_ids(t: &Transaction<'_>, project_id: i64) -> rusqlite::Result<Vec<String>> {
    let mut st = t.prepare("SELECT id FROM meetings WHERE project_id=?1 ORDER BY unixepoch(started_at)")?;
    let rows = st.query_map([project_id], |r| r.get(0))?;
    rows.collect()
}

/// Ends a change that withdrew `w`: each project that lost a readable meeting forgets what it derived,
/// once, and what cites something the change made confidential becomes so.
pub(super) fn conclude(t: &Transaction<'_>, w: &mut Withdrawn) -> rusqlite::Result<()> {
    for p in &w.members {
        drop_derived(t, *p)?;
    }
    // What the change may have made confidential: the meetings made so, the projects made so (or gone,
    // or merged into: `members`), the notes made so, and those holding a reference it flagged itself.
    let seeds = Seeds {
        memos: w.memos.iter().chain(&w.citers).copied().collect(),
        meetings: w.confidential.clone(),
        projects: w.projects.iter().chain(&w.members).copied().collect(),
    };
    w.memos.extend(spread(t, &seeds)?);
    w.memos.sort_unstable();
    w.memos.dedup();
    // Each of them was public: made confidential by this change.
    w.notes_rev_raised = memos_withdrawn(t, &w.memos, &w.deleted_memos, &[])?;
    Ok(())
}

/// What a project whose flag was just raised takes away: its meetings and its notes become
/// confidential, and its queued and running work is cancelled. Ends with [`conclude`].
pub(super) fn project_locked(t: &Transaction<'_>, id: i64, w: &mut Withdrawn) -> rusqlite::Result<()> {
    for m in member_ids(t, id)? {
        if membership(t, &m)?.is_some_and(|(_, confidential)| !confidential) {
            make_confidential(t, &m, w)?;
        }
    }
    // Only the notes that were not yet: saving the settings again changes none.
    let mut st = t.prepare("UPDATE memos SET confidential=1, revision=revision+1 WHERE project_id=?1 AND confidential=0 RETURNING id")?;
    let made = st.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
    w.memos.extend(made);
    cancel_project_work(t, id, w)?;
    w.member_lost(id);
    w.projects.push(id);
    Ok(())
}

/// Deletes a project and its documents: see [`Db::delete_project_with`]. Ends with [`conclude`].
pub(super) fn remove_project(t: &Transaction<'_>, id: i64, delete_meetings: bool, trash: bool, w: &mut Withdrawn) -> Result<Vec<String>> {
    let (secret, _) = project_flags(t, id)?.context("projet introuvable")?;
    let live = t.query_row("SELECT EXISTS (SELECT 1 FROM meetings WHERE project_id=?1 AND status='live')", [id], |r| r.get(0))?;
    if delete_meetings && live {
        bail!("une réunion du projet est en cours");
    }
    cancel_project_work(t, id, w)?;
    let ids = {
        let mut st = t.prepare("SELECT id FROM live_meetings WHERE project_id=?1 ORDER BY unixepoch(started_at)")?;
        st.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?
    };
    forget_members_runs(t, id)?;
    for m in &ids {
        if delete_meetings && trash {
            trash_meeting(t, m, w)?;
        } else if delete_meetings {
            delete_meeting(t, m, w)?;
        } else {
            w.moved.push((m.clone(), id));
        }
    }
    // Its notes leave it (`ON DELETE SET NULL`): a change of their project, as a move is.
    // Its folders go with them to « No project » (`ON DELETE SET NULL` too, #1221), where
    // the notes keep their folder. Those of a confidential project stay on this computer, as its notes do.
    t.execute("UPDATE memos SET revision=revision+1 WHERE project_id=?1", [id])?;
    if secret {
        t.execute("UPDATE memo_folders SET private=1 WHERE project_id=?1", [id])?;
    }
    t.execute("DELETE FROM projects WHERE id=?1", [id])?;
    w.projects.push(id);
    Ok(ids)
}

impl Db {
    /// Runs a change in one transaction, at the end of which each project that lost a readable
    /// meeting forgets what it derived, once.
    fn withdraw<R>(&self, f: impl FnOnce(&Transaction<'_>, &mut Withdrawn) -> Result<R>) -> Result<(R, Withdrawn)> {
        self.try_tx(|t| {
            let mut w = Withdrawn::default();
            let r = f(t, &mut w)?;
            conclude(t, &mut w)?;
            Ok((r, w))
        })
    }

    /// The notes' revision: see `RunScope::notes_rev`.
    pub(crate) fn notes_rev(&self) -> Result<i64> {
        self.with(notes_rev)
    }

    /// Refuses to start a run whose meeting, project or note is confidential or gone, or whose
    /// prompt was not built from what may be read now.
    pub(crate) fn check_run(&self, scope: &RunScope) -> Result<()> {
        match self.with(|c| refusal(c, scope, Moment::Start))? {
            Some(r) => Err(r.into_error()),
            None => Ok(()),
        }
    }

    /// Refuses the answer of a run that read what may no longer be read.
    pub(crate) fn check_answer(&self, scope: &RunScope) -> Result<()> {
        match self.with(|c| refusal(c, scope, Moment::Use))? {
            Some(r) => Err(r.into_error()),
            None => Ok(()),
        }
    }

    /// Makes a meeting confidential, or not. A meeting of a confidential project stays so.
    pub(crate) fn change_confidentiality(&self, meeting_id: &str, on: bool) -> Result<Withdrawn> {
        let ((), withdrawn) = self.withdraw(|t, w| {
            // Nothing to change on an unknown meeting, or one in the trash.
            let Some((project, _)) = live_membership(t, meeting_id)? else { return Ok(()) };
            if on {
                make_confidential(t, meeting_id, w)?;
            } else {
                if let Some(p) = project
                    && project_flags(t, p)?.is_none_or(|(secret, _)| secret)
                {
                    bail!("le projet de cette réunion est confidentiel");
                }
                t.execute("UPDATE meetings SET confidential=0 WHERE id=?1", [meeting_id])?;
            }
            Ok(())
        })?;
        Ok(withdrawn)
    }

    /// Makes a meeting confidential, or not, in a database no core is running on (tests, tools):
    /// there is no run in flight to stop.
    pub fn set_confidential(&self, meeting_id: &str, on: bool) -> Result<()> {
        let _no_run_in_flight = self.change_confidentiality(meeting_id, on)?;
        Ok(())
    }

    /// Attaches a meeting to a project, or detaches it (`None`). Refused towards an archived
    /// project; joining a confidential one makes the meeting confidential.
    pub(crate) fn attach_meeting(&self, meeting_id: &str, project_id: Option<i64>) -> Result<Attached> {
        let (changed, withdrawn) = self.withdraw(|t, w| {
            live_membership(t, meeting_id)?.context("réunion introuvable")?;
            attach(t, meeting_id, project_id, w)
        })?;
        Ok(Attached { changed, withdrawn })
    }

    /// Files a memo in a project, or out of any (`None`). Refused towards an unknown or archived
    /// project; joining a confidential one makes the memo confidential. Returns whether it moved.
    #[cfg(test)]
    pub(crate) fn attach_memo(&self, memo_id: i64, project_id: Option<i64>) -> Result<bool> {
        self.try_tx(|t| attach_memo(t, memo_id, project_id))
    }

    /// Makes a memo confidential, or not. A memo of a confidential project stays so. Only the flag
    /// changes: the spread and what a note made confidential withdraws are [`Db::update_memo`]'s.
    #[cfg(test)]
    pub(crate) fn set_memo_confidential(&self, memo_id: i64, on: bool) -> Result<()> {
        self.try_tx(|t| set_memo_confidential(t, memo_id, on).map(|_| ()))
    }

    /// Attaches a meeting without a project to the project its calendar series is linked to, if
    /// that project is not archived. Returns the project joined.
    pub(crate) fn join_series(&self, meeting_id: &str) -> Result<Option<(i64, Withdrawn)>> {
        let (joined, withdrawn) = self.withdraw(|t, w| {
            let project: Option<i64> = t
                .query_row(
                    "SELECT p.id FROM live_meetings m JOIN live_meeting_context x ON x.meeting_id = m.id \
                     JOIN project_series s ON s.series = x.event_series JOIN projects p ON p.id = s.project_id \
                     WHERE m.id=?1 AND m.project_id IS NULL AND p.archived = 0",
                    [meeting_id],
                    |r| r.get(0),
                )
                .optional()?;
            if project.is_some() {
                attach(t, meeting_id, project, w)?;
            }
            Ok(project)
        })?;
        Ok(joined.map(|project| (project, withdrawn)))
    }

    /// A planned meeting starts: `live` status, actual start, call app, and the project asked for
    /// when there is one. `confidential`, or a confidential project, makes it confidential.
    pub(crate) fn activate_planned(
        &self,
        meeting_id: &str,
        started_at: &str,
        call_app: Option<&str>,
        project_id: Option<i64>,
        confidential: bool,
    ) -> Result<Withdrawn> {
        self.planned_becomes("live", meeting_id, started_at, call_app, project_id, confidential)
    }

    /// A planned meeting was held in front of a watch: what it recorded is still to come.
    pub(crate) fn planned_was_held(&self, meeting_id: &str, started_at: &str, call_app: &str) -> Result<Withdrawn> {
        self.planned_becomes("ended", meeting_id, started_at, Some(call_app), None, false)
    }

    fn planned_becomes(
        &self,
        status: &str,
        meeting_id: &str,
        started_at: &str,
        call_app: Option<&str>,
        project_id: Option<i64>,
        confidential: bool,
    ) -> Result<Withdrawn> {
        let ((), withdrawn) = self.withdraw(|t, w| {
            // Still planned while it changes project: an empty one takes nothing away.
            let current = live_membership(t, meeting_id)?.context("réunion introuvable")?.0;
            // Confidential before it joins a project, which never read it.
            if confidential {
                make_confidential(t, meeting_id, w)?;
            }
            attach(t, meeting_id, project_id.or(current), w)?;
            t.execute(
                "UPDATE meetings SET status=?4, started_at=?2, call_app=COALESCE(?3, call_app) WHERE id=?1 AND status='planned'",
                params![meeting_id, started_at, call_app, status],
            )?;
            Ok(())
        })?;
        Ok(withdrawn)
    }

    /// Deletes a meeting, refused while it is being listened to: listening never stops on its
    /// own, and the live session would go on recording a meeting that no longer exists.
    pub(crate) fn delete_meeting(&self, meeting_id: &str) -> Result<Withdrawn> {
        let ((), withdrawn) = self.withdraw(|t, w| {
            let status: Option<String> = t.query_row("SELECT status FROM meetings WHERE id=?1", [meeting_id], |r| r.get(0)).optional()?;
            if status.as_deref() == Some("live") {
                bail!("arrêtez l'écoute avant de supprimer cette réunion");
            }
            Ok(delete_meeting(t, meeting_id, w)?)
        })?;
        Ok(withdrawn)
    }

    /// [`trash_meeting`] on its own.
    pub(crate) fn trash_meeting(&self, meeting_id: &str) -> Result<(bool, Withdrawn)> {
        self.withdraw(|t, w| trash_meeting(t, meeting_id, w))
    }

    /// [`trash_meeting`] on each of these meetings, in one transaction: those `wanted` accepts.
    pub(crate) fn trash_meetings(&self, ids: &[String]) -> Result<Withdrawn> {
        let ((), withdrawn) = self.withdraw(|t, w| {
            for id in ids {
                trash_meeting(t, id, w)?;
            }
            Ok(())
        })?;
        Ok(withdrawn)
    }

    /// Takes these meetings out of the trash, in one transaction. Returns those that were in it,
    /// in the order given, and the notes made confidential.
    pub(crate) fn restore_meetings(&self, ids: &[String]) -> Result<(Vec<String>, Vec<i64>)> {
        self.tx(|t| {
            let (mut restored, mut flagged) = (Vec::new(), Vec::new());
            for id in ids {
                if let Some(memos) = restore_meeting(t, id)? {
                    restored.push(id.clone());
                    flagged.extend(memos);
                }
            }
            Ok((restored, flagged))
        })
    }

    /// Deletes for good the meetings `which` of the trash, as [`Db::delete_meeting`] does. Returns
    /// each one with its agent and its session, for the caller to forget them.
    pub(crate) fn delete_trashed_meetings(&self, which: FromTrash<'_>) -> Result<(Vec<TrashedRun>, Withdrawn)> {
        self.withdraw(|t, w| {
            let (filter, value) = match which {
                FromTrash::One(id) => ("id = ?1", id),
                FromTrash::All => ("?1 = ''", ""),
                FromTrash::Before(cutoff) => ("unixepoch(deleted_at) <= unixepoch(?1)", cutoff),
            };
            let runs = {
                let mut st = t.prepare(&format!(
                    "SELECT id, agent_provider, agent_session_id FROM meetings WHERE deleted_at IS NOT NULL AND {filter}"
                ))?;
                let rows = st.query_map([value], |r| Ok(TrashedRun { id: r.get(0)?, agent: r.get(1)?, session_id: r.get(2)? }))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for run in &runs {
                delete_meeting(t, &run.id, w)?;
            }
            Ok(runs)
        })
    }

    /// Per-project settings (see [`crate::model::ProjectSettings`]). A confidential project makes
    /// its meetings confidential, and cancels its queued and running work.
    pub(crate) fn set_project_settings(&self, id: i64, s: &crate::model::ProjectSettings) -> Result<Withdrawn> {
        let json = super::projects::SettingsJson::new(s)?;
        let ((), withdrawn) = self.withdraw(|t, w| {
            let n = t.execute(
                "UPDATE projects SET repo_ids=?2, connectors=?3, correlation=?4, confidential=?5, retention_days=?6, agent=?7, \
                 updated_at=?8 WHERE id=?1",
                params![id, json.repo_ids, json.connectors, s.correlation, s.confidential, s.retention_days, json.agent, now_iso()],
            )?;
            if n == 0 {
                bail!("projet introuvable");
            }
            if s.confidential {
                project_locked(t, id, w)?;
            }
            Ok(())
        })?;
        Ok(withdrawn)
    }

    /// Deletes a project and its documents. Its meetings are detached, or deleted with
    /// `delete_meetings` (refused while one of them is live); its queued and running work is
    /// cancelled first, so that losing its project never widens a question to every meeting.
    /// Returns the ids of its meetings.
    #[cfg(test)]
    pub(crate) fn delete_project(&self, id: i64, delete_meetings: bool) -> Result<(Vec<String>, Withdrawn)> {
        self.delete_project_with(id, delete_meetings, false)
    }

    /// [`Db::delete_project`]; with `trash`, the meetings it would delete go to the trash. Those
    /// already there stay, and come back without a project.
    pub(crate) fn delete_project_with(&self, id: i64, delete_meetings: bool, trash: bool) -> Result<(Vec<String>, Withdrawn)> {
        self.withdraw(|t, w| remove_project(t, id, delete_meetings, trash, w))
    }

    /// Merges `from` into `into`: its meetings, documents, history questions and calendar series
    /// move, its base context is added after `into`'s, then it is deleted. Every check comes
    /// before the first change. Returns the ids of the meetings that moved.
    pub(crate) fn merge_projects(&self, from: i64, into: i64) -> Result<(Vec<String>, Withdrawn)> {
        self.withdraw(|t, w| {
            let (src_secret, _) = project_flags(t, from)?.context("projet introuvable")?;
            let (dst_secret, dst_archived) = project_flags(t, into)?.context("projet introuvable")?;
            if dst_archived {
                bail!("ce projet est archivé");
            }
            if src_secret && !dst_secret {
                bail!("un projet confidentiel ne peut pas être fusionné dans un projet qui ne l'est pas");
            }
            let context = |id: i64| t.query_row("SELECT context FROM projects WHERE id=?1", [id], |r| r.get::<_, String>(0));
            let (a, b) = (context(into)?, context(from)?);
            let (a, b) = (a.trim(), b.trim());
            let merged = match (a.is_empty(), b.is_empty() || a == b) {
                (_, true) => None,
                (true, false) => Some(b.to_string()),
                (false, false) => Some(format!("{a}\n\n{b}")),
            };
            if merged.as_ref().is_some_and(|m| m.chars().count() > MAX_CONTEXT_CHARS) {
                bail!("le contexte fusionné dépasserait {MAX_CONTEXT_CHARS} caractères");
            }
            let doc_chars = |id: i64| {
                t.query_row("SELECT COALESCE(SUM(length(text)), 0) FROM project_files WHERE project_id=?1", [id], |r| r.get::<_, i64>(0))
            };
            let (dst_docs, src_docs) = (doc_chars(into)?, doc_chars(from)?);
            if src_docs > 0 && usize::try_from(dst_docs.saturating_add(src_docs)).is_ok_and(|n| n > MAX_PROJECT_CHARS) {
                bail!("les documents fusionnés dépasseraient {MAX_PROJECT_CHARS} caractères");
            }

            let ids = member_ids(t, from)?;
            cancel_project_jobs(t, from)?;
            if dst_secret {
                cancel_requests(t, "project_id=?1", &from, w)?;
            }
            for m in &ids {
                attach(t, m, Some(into), w)?;
            }
            // `into` is not archived (checked above); a confidential one makes the notes so.
            if dst_secret {
                let mut st = t.prepare("SELECT id FROM memos WHERE project_id=?1 AND confidential=0")?;
                let made = st.query_map([from], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
                w.memos.extend(made);
            }
            t.execute(
                "UPDATE memos SET project_id=?2, confidential=MAX(confidential, ?3), revision=revision+1 WHERE project_id=?1",
                params![from, into, dst_secret],
            )?;
            // Its folders follow its notes (#1221): at the root of `into`, and so do theirs.
            t.execute(
                "UPDATE memo_folders SET project_id=?2, updated_at=CASE WHEN parent_id IS NULL THEN ?3 ELSE updated_at END WHERE project_id=?1",
                params![from, into, now_iso()],
            )?;
            t.execute("UPDATE projects SET context=COALESCE(?2, context), updated_at=?3 WHERE id=?1", params![into, merged, now_iso()])?;
            for table in ["project_files", "requests", "project_series", "note_templates"] {
                t.execute(&format!("UPDATE {table} SET project_id=?2 WHERE project_id=?1"), params![from, into])?;
            }
            t.execute("DELETE FROM projects WHERE id=?1", [from])?;
            w.member_lost(into);
            w.projects.push(from);
            Ok(ids)
        })
    }
}
