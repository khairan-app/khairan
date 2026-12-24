//! Meetings and projects shared as `.steno` files (`crate::share`): share ids, origin of imported
//! meetings, and what an import writes.

use super::Db;
use super::meetings::new_meeting_id;
use super::projects::{NewProject, SettingsJson, insert_project};
use super::reports::{
    Slot, assign_actions, assign_decisions, held_actions, held_decisions, removed_actions, replace_refs, rewrite_action, save_report,
};
use crate::model::{ActionCheck, CheckStatus, CorrelationMode, MeetingImport, NewAction, ReportRef};
use crate::now_iso;
use crate::share::{ImportOptions, ImportOutcome, ImportStatus, Manifest, ProjectImportOutcome, SharedCheck, SharedMeeting, SharedProject};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

/// The meeting a share id already is: its row of `meeting_shares`, or of `meeting_merges` for a file
/// merged into one of the user's meetings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShareRow {
    pub meeting_id: String,
    /// When it was imported (or merged); `None` for the user's own meeting.
    pub imported_at: Option<String>,
    /// When the file it was imported from (or the newest file merged) was written.
    pub exported_at: Option<String>,
    /// Sender named by that file (informative only).
    pub imported_from: Option<String>,
    /// The file was merged into the meeting (`meeting_merges`).
    pub merged: bool,
    /// The meeting is in the trash (#1258).
    pub trashed: bool,
}

impl ShareRow {
    /// A file written at `exported_at` is a newer export of this imported (or merged) meeting (never
    /// of one of the user's own meetings).
    pub(crate) fn older_than(&self, exported_at: &str) -> bool {
        let time = |t: &str| khairan_protocol::parse_rfc3339(t).map(|t| t.timestamp());
        self.imported_at.is_some() && self.exported_at.as_deref().and_then(time) < time(exported_at)
    }
}

/// A `.steno` meeting, read and checked by `share::read`, to import ([`Db::import_shared_meeting`]).
#[derive(Debug)]
pub(crate) struct ImportedMeeting<'a> {
    pub manifest: &'a Manifest,
    pub meeting: &'a SharedMeeting,
    pub options: &'a ImportOptions,
    /// A new meeting is confidential: asked, or its title has an excluded word (it also is in a
    /// confidential project).
    pub confidential: bool,
    /// Title of a new meeting whose file gives none.
    pub fallback_title: &'a str,
    /// Correlation mode of a new meeting (the settings').
    pub correlation: CorrelationMode,
}

/// The project a `.steno` project file goes into ([`Db::import_shared_project`]).
#[derive(Debug)]
pub(crate) enum ProjectInto<'a> {
    /// A new project, made of the file's template once narrowed.
    New(NewProject<'a>),
    /// An existing project, which must not be archived.
    Existing(i64),
}

/// A `.steno` project file, read and checked by `share::read`, to import
/// ([`Db::import_shared_project`]).
#[derive(Debug)]
pub(crate) struct ImportedProject<'a> {
    pub manifest: &'a Manifest,
    pub project: &'a SharedProject,
    /// Each meeting of the file, in its order, and whether it is confidential if it is new (asked,
    /// or its title has an excluded word; it also is in a confidential project).
    pub meetings: Vec<(&'a SharedMeeting, bool)>,
    pub into: ProjectInto<'a>,
    /// A newer export of a meeting imported before replaces its content.
    pub update: bool,
    /// Title of a new meeting whose file gives none.
    pub fallback_title: &'a str,
    /// Correlation mode of a new meeting (the settings').
    pub correlation: CorrelationMode,
}

pub(super) fn share_row(c: &Connection, share_id: &str) -> rusqlite::Result<Option<ShareRow>> {
    let own = c
        .query_row("SELECT meeting_id, imported_at, exported_at, imported_from FROM meeting_shares WHERE share_id=?1", [share_id], |r| {
            Ok(ShareRow {
                meeting_id: r.get(0)?,
                imported_at: r.get(1)?,
                exported_at: r.get(2)?,
                imported_from: r.get(3)?,
                merged: false,
                trashed: false,
            })
        })
        .optional()?;
    let row = match own {
        Some(row) => Some(row),
        None => c
            .query_row("SELECT meeting_id, merged_at, exported_at, merged_from FROM meeting_merges WHERE share_id=?1", [share_id], |r| {
                Ok(ShareRow {
                    meeting_id: r.get(0)?,
                    imported_at: r.get(1)?,
                    exported_at: r.get(2)?,
                    imported_from: r.get(3)?,
                    merged: true,
                    trashed: false,
                })
            })
            .optional()?,
    };
    let Some(mut row) = row else { return Ok(None) };
    row.trashed = c.query_row("SELECT NOT EXISTS (SELECT 1 FROM live_meetings WHERE id=?1)", [&row.meeting_id], |r| r.get(0))?;
    Ok(Some(row))
}

/// A time of the file (RFC 3339, checked when it was read) in the local zone, as the user's own
/// meetings store theirs; now if it cannot be read.
pub(super) fn local(t: &str) -> jiff::ZonedDateTime {
    khairan_protocol::parse_rfc3339(t)
        .map(|t| t.timestamp().to_zoned_datetime(jiff::tz::TimeZone::system()))
        .unwrap_or_else(jiff::ZonedDateTime::now)
}

/// [`local`], as text.
pub(super) fn local_text(t: &str) -> String {
    khairan_protocol::iso8601(&local(t))
}

/// The instant of an RFC 3339 time, `None` when it cannot be read (then older than any other).
fn instant(t: &str) -> Option<jiff::Timestamp> {
    khairan_protocol::parse_rfc3339(t).map(|t| t.timestamp())
}

/// Whether the project `id`, which an import puts meetings in, is confidential; refused when it does
/// not exist or is archived.
pub(super) fn open_project(t: &Transaction<'_>, id: i64) -> Result<bool> {
    let (confidential, archived): (bool, bool) = t
        .query_row("SELECT confidential <> 0, archived <> 0 FROM projects WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .context("projet introuvable")?;
    if archived {
        bail!("ce projet est archivé");
    }
    Ok(confidential)
}

/// A new meeting with the file's content: done, titled by the user, in the chosen project (which
/// must exist and not be archived), confidential if asked or if that project is. Its id is made
/// as for a meeting listened to, from the local time of its start. Returns its id, and whether
/// creating it confidential made notes confidential.
fn create(t: &Transaction<'_>, m: &ImportedMeeting<'_>) -> Result<(String, Vec<i64>)> {
    let project_confidential = match m.options.project_id {
        Some(p) => open_project(t, p)?,
        None => false,
    };
    let s = m.meeting;
    let start = local(&s.started_at);
    let title = if s.title.is_empty() { m.fallback_title } else { s.title.as_str() };
    let id = new_meeting_id(t, &start, Some(title))?;
    if !crate::paths::valid_meeting_id(&id) {
        bail!("identifiant de réunion invalide");
    }
    let confidential = m.confidential || project_confidential;
    t.execute(
        "INSERT INTO meetings (id, title, title_source, started_at, ended_at, status, confidential, correlation, call_app, project_id) \
         VALUES (?1,?2,'user',?3,?4,'done',?5,?6,?7,?8)",
        params![
            id,
            title,
            khairan_protocol::iso8601(&start),
            s.ended_at.as_deref().map(local_text),
            confidential as i64,
            m.correlation,
            s.call_app,
            m.options.project_id
        ],
    )?;
    write_content(t, &id, m)?;
    t.execute(
        "INSERT INTO meeting_shares (meeting_id, share_id, imported_from, imported_at, exported_at) VALUES (?1,?2,?3,?4,?5)",
        params![id, s.share_id, m.manifest.sender, now_iso(), m.manifest.exported_at],
    )?;
    // `new_meeting_id` gives no id a note cites, so this flags nothing today; it keeps the rule that
    // every write runs the spread (`links::spread`).
    let flagged = if confidential { super::privacy::spread_withdrawing(t, &super::links::Seeds::meeting(&id))? } else { Vec::new() };
    Ok((id, flagged))
}

/// The check an imported action keeps: the file's (its time in the local zone), unless the
/// meeting's own check of the same action is more recent. A file without a check leaves the
/// meeting's.
pub(super) fn kept_check(file: Option<&SharedCheck>, local: Option<&ActionCheck>) -> Option<ActionCheck> {
    // The file's status was checked on reading (`share::checked_check`): one this version does not
    // know is not kept.
    let file = file.and_then(|f| CheckStatus::parse(&f.status).map(|status| (f, status)));
    match (file, local) {
        (Some((f, _)), Some(l)) if instant(&l.checked_at) > instant(&f.checked_at) => Some(l.clone()),
        (Some((f, status)), _) => Some(ActionCheck {
            status,
            evidence: f.evidence.clone().unwrap_or_default(),
            url: f.url.clone(),
            checked_at: local_text(&f.checked_at),
            stale: false,
        }),
        (None, l) => l.cloned(),
    }
}

/// Writes the file's content into `meeting_id`: its transcript when the file has one (sentences of
/// the call, none private, none an echo), the speakers' names it gives, its participants, its
/// summary as a new version with its references (replacing the meeting's), its decisions and its
/// actions with their checks. An action stays done when the meeting already had it done (same
/// text), as when a summary is written again, and keeps its own check when it is more recent than
/// the file's.
fn write_content(t: &Transaction<'_>, meeting_id: &str, m: &ImportedMeeting<'_>) -> Result<()> {
    let s = m.meeting;
    // Ids of the file's sentences once written, in its order (the chapters point to them).
    let mut written: Vec<i64> = vec![];
    if m.manifest.transcript {
        // The user's hand corrections (#1025): a sentence the newer file still gives as it was
        // transcribed (same time, same text) keeps the user's text; one the sender changed takes
        // the sender's.
        let corrected: Vec<(String, String, String)> = {
            let mut st =
                t.prepare("SELECT ts, original_text, text FROM live_segments WHERE meeting_id=?1 AND original_text IS NOT NULL")?;
            let rows = st.query_map([meeting_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        t.execute("DELETE FROM segments WHERE meeting_id=?1", [meeting_id])?;
        let mut insert = t.prepare(
            "INSERT INTO segments (meeting_id, seq, ts, t0, t1, channel, speaker, text, private, is_echo, original_text) \
             VALUES (?1,?2,?3,?4,?5,'them',?6,?7,0,0,?8)",
        )?;
        for (seq, seg) in (1_i64..).zip(&s.segments) {
            let ts = local_text(&seg.ts);
            let fix = corrected.iter().find(|(at, original, _)| *at == ts && *original == seg.text);
            let (text, original) = match fix {
                Some((_, original, text)) => (text.as_str(), Some(original.as_str())),
                None => (seg.text.as_str(), None),
            };
            insert.execute(params![meeting_id, seq, ts, seg.t0, seg.t1, seg.speaker, text, original])?;
            written.push(t.last_insert_rowid());
        }
        // New sentence ids: the meeting's extracts find their passage again by its time range.
        super::extracts::remap_extracts(t, meeting_id)?;
        // The sender's notes replace those a previous import of the file brought; the user's own
        // notes stay.
        t.execute("DELETE FROM notes WHERE meeting_id=?1 AND source='shared'", [meeting_id])?;
        let mut insert =
            t.prepare("INSERT INTO notes (meeting_id, ts, text, source, at_s, kind, private) VALUES (?1,?2,?3,'shared',?4,?5,0)")?;
        for n in &s.notes {
            insert.execute(params![meeting_id, local_text(&n.ts), n.text, n.at_s, n.kind])?;
        }
    }
    for sp in &s.speakers {
        t.execute(
            "INSERT INTO speakers (meeting_id, label, display_name) VALUES (?1,?2,?3) \
             ON CONFLICT(meeting_id, label) DO UPDATE SET display_name=excluded.display_name",
            params![meeting_id, sp.label, sp.display_name],
        )?;
    }
    t.execute("DELETE FROM meeting_participants WHERE meeting_id=?1", [meeting_id])?;
    for p in &s.participants {
        t.execute(
            "INSERT INTO meeting_participants (meeting_id, name, email, source) VALUES (?1,?2,NULL,'manual')",
            params![meeting_id, p.name],
        )?;
    }
    // The sender's tags are added; the recipient's own stay.
    super::tags::add_tags(t, meeting_id, &s.tags, false)?;
    if let Some(summary) = &s.summary {
        save_report(t, meeting_id, &summary.markdown, summary.provider.as_deref(), summary.model.as_deref(), false)?;
    }
    // The chapters belong to the summary (issue #1030): a summary from the file brings the file's,
    // on its transcript, and none to a confidential meeting (D-001). Suggested extracts never travel.
    if s.summary.is_some() {
        let confidential: bool = t.query_row("SELECT confidential <> 0 FROM live_meetings WHERE id=?1", [meeting_id], |r| r.get(0))?;
        let chapters: Vec<super::NewChapter> = if confidential {
            vec![]
        } else {
            s.chapters
                .iter()
                .filter_map(|c| written.get(c.segment).map(|id| super::NewChapter { segment_id: *id, title: c.title.clone() }))
                .collect()
        };
        super::chapters::replace_outline(t, meeting_id, &chapters, &[])?;
    }
    let refs: Vec<ReportRef> = s
        .refs
        .iter()
        .map(|r| ReportRef {
            id: 0,
            kind: r.kind.clone().unwrap_or_default(),
            reference: r.reference.clone().unwrap_or_default(),
            title: r.title.clone(),
            url: Some(r.url.clone()),
            verified: r.verified,
            note: r.note.clone(),
        })
        .collect();
    replace_refs(t, meeting_id, &refs)?;
    let done: Vec<String> = {
        let mut st = t.prepare("SELECT COALESCE(text, '') FROM live_actions WHERE meeting_id=?1 AND status='done'")?;
        let rows = st.query_map([meeting_id], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let checks: Vec<(String, ActionCheck, Option<i64>)> = {
        let mut st = t.prepare(
            "SELECT COALESCE(text, ''), check_status, COALESCE(check_evidence, ''), check_url, COALESCE(checked_at, ''), check_notes_rev \
             FROM live_actions WHERE meeting_id=?1 AND check_status IS NOT NULL",
        )?;
        let rows = st.query_map([meeting_id], |r| {
            Ok((
                r.get(0)?,
                ActionCheck { status: r.get(1)?, evidence: r.get(2)?, url: r.get(3)?, checked_at: r.get(4)?, stale: false },
                r.get(5)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    // What the recipient corrected or removed stays theirs, as when a summary is written again
    // (#1290): the file takes the corrected rows it matches, and replaces the others.
    let held = held_actions(t, meeting_id)?;
    let corrected: Vec<_> = held.iter().filter(|h| h.corrected).collect();
    let actions: Vec<NewAction> =
        s.actions.iter().map(|a| NewAction { owner: a.owner.clone(), text: a.text.clone(), due: a.due.clone() }).collect();
    let slots = assign_actions(&corrected, &removed_actions(t, meeting_id)?, &actions.iter().collect::<Vec<_>>());
    let held = held_decisions(t, meeting_id)?;
    let corrected_decisions: Vec<_> = held.iter().filter(|h| h.corrected()).collect();
    let decisions: Vec<&str> = s.decisions.iter().map(|d| d.text.as_str()).collect();
    let decision_rows = assign_decisions(&corrected_decisions, &decisions);
    t.execute("DELETE FROM decisions WHERE meeting_id=?1 AND summary_text IS NULL", [meeting_id])?;
    t.execute(
        "DELETE FROM actions WHERE meeting_id=?1 AND summary_text IS NULL AND owner_edited=0 AND due_edited_at IS NULL",
        [meeting_id],
    )?;
    let now = now_iso();
    for (d, _) in s.decisions.iter().zip(decision_rows).filter(|(_, row)| row.is_none()) {
        t.execute("INSERT INTO decisions (meeting_id, text, created_at) VALUES (?1,?2,?3)", params![meeting_id, d.text, now])?;
    }
    for ((a, new), slot) in s.actions.iter().zip(&actions).zip(slots) {
        match slot {
            Slot::Removed => continue,
            Slot::Row(id) => {
                rewrite_action(t, id, new)?;
                if a.status == "done" {
                    t.execute("UPDATE actions SET status='done' WHERE id=?1", [id])?;
                }
                continue;
            }
            Slot::New => {}
        }
        let status = if a.status == "done" || done.contains(&a.text) { "done" } else { "open" };
        let local = checks.iter().filter(|(text, _, _)| *text == a.text).max_by_key(|(_, c, _)| instant(&c.checked_at));
        let check = kept_check(a.check.as_ref(), local.map(|(_, c, _)| c));
        let check_notes_rev = match (&check, local) {
            (Some(kept), Some((_, lc, rev))) if kept == lc => *rev,
            _ => None,
        };
        let check = check.as_ref();
        t.execute(
            "INSERT INTO actions (meeting_id, owner, text, due, status, check_status, check_evidence, check_url, checked_at, check_notes_rev) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                meeting_id,
                a.owner,
                a.text,
                a.due,
                status,
                check.map(|c| &c.status),
                check.map(|c| &c.evidence),
                check.and_then(|c| c.url.as_ref()),
                check.map(|c| &c.checked_at),
                check_notes_rev
            ],
        )?;
    }
    Ok(())
}

impl Db {
    /// Meeting that has this share id (the user's own or an imported one), with its origin.
    pub(crate) fn share_row(&self, share_id: &str) -> Result<Option<ShareRow>> {
        self.with(|c| share_row(c, share_id))
    }

    /// Share id of a meeting, given (a random UUID) the first time it is exported; an imported
    /// meeting keeps the one of the file it came from.
    pub(crate) fn meeting_share_id(&self, meeting_id: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.tx(|t| {
            t.execute(
                "INSERT INTO meeting_shares (meeting_id, share_id) VALUES (?1,?2) ON CONFLICT(meeting_id) DO NOTHING",
                params![meeting_id, id],
            )?;
            t.query_row("SELECT share_id FROM live_meeting_shares WHERE meeting_id=?1", [meeting_id], |r| r.get(0))
        })
    }

    /// Where a meeting came from, when it was imported.
    pub(crate) fn meeting_import(&self, meeting_id: &str) -> Result<Option<MeetingImport>> {
        self.with(|c| {
            c.query_row(
                "SELECT imported_from, imported_at, COALESCE(exported_at, '') FROM live_meeting_shares \
                 WHERE meeting_id=?1 AND imported_at IS NOT NULL",
                [meeting_id],
                |r| Ok(MeetingImport { from: r.get(0)?, imported_at: r.get(1)?, exported_at: r.get(2)? }),
            )
            .optional()
        })
    }

    /// Imports a shared meeting, in one transaction. A share id already known (the user's own
    /// meeting, or one imported before) writes nothing, unless the file is a newer export of an
    /// imported meeting and `update` is asked: its content is then replaced (the recipient's
    /// title, project and confidentiality stay). Otherwise a new meeting is created. Also returns
    /// the notes creating it confidential made confidential (`links::spread`).
    ///
    /// # Errors
    ///
    /// Fails, writing nothing, when the chosen project does not exist or is archived.
    pub(crate) fn import_shared_meeting(&self, m: &ImportedMeeting<'_>) -> Result<(ImportOutcome, Vec<i64>)> {
        let (outcome, flagged) = self.try_tx(|t| import_meeting(t, m))?;
        self.read_what_was_imported(None, &created([&outcome]));
        Ok((outcome, flagged))
    }

    /// Project that has this share id (the user's own, or one a file of that project made or
    /// filled first).
    pub(crate) fn project_by_share_id(&self, share_id: &str) -> Result<Option<i64>> {
        self.with(|c| c.query_row("SELECT project_id FROM project_shares WHERE share_id=?1", [share_id], |r| r.get(0)).optional())
    }

    /// Share id of a project, given (a random UUID) the first time it is exported; a project that
    /// came from a file keeps the one of that file.
    pub(crate) fn project_share_id(&self, project_id: i64) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.tx(|t| {
            t.execute(
                "INSERT INTO project_shares (project_id, share_id) VALUES (?1,?2) ON CONFLICT(project_id) DO NOTHING",
                params![project_id, id],
            )?;
            t.query_row("SELECT share_id FROM project_shares WHERE project_id=?1", [project_id], |r| r.get(0))
        })
    }

    /// Imports a shared project, in one transaction: the project is created (or the existing one
    /// checked: it must exist and not be archived), then each meeting is imported into it as
    /// [`Db::import_shared_meeting`] does (a share id already known writes nothing, or updates a
    /// newer export of an imported meeting when asked; the project of such a meeting stays the
    /// recipient's). The project takes the file's share id when neither has one yet, so that a later
    /// file of the same project is recognised; otherwise the share ids stay as they are.
    ///
    /// # Errors
    ///
    /// Fails, writing nothing, when the existing project does not exist or is archived.
    ///
    /// Also returns the notes creating the project or a meeting confidential made confidential
    /// (`links::spread`).
    pub(crate) fn import_shared_project(&self, p: &ImportedProject<'_>) -> Result<(ProjectImportOutcome, Vec<i64>)> {
        let (outcome, flagged) = self.try_tx(|t| {
            let (project_id, project_created, mut flagged) = match &p.into {
                ProjectInto::New(n) => {
                    let (id, flagged) = insert_project(t, n, &SettingsJson::new(n.settings)?)?;
                    (id, true, flagged)
                }
                ProjectInto::Existing(id) => {
                    open_project(t, *id)?;
                    (*id, false, Vec::new())
                }
            };
            // A project that already has a share id, or a share id another project already has:
            // nothing changes.
            t.execute(
                "INSERT INTO project_shares (project_id, share_id, imported_from, imported_at, exported_at) VALUES (?1,?2,?3,?4,?5) \
                 ON CONFLICT DO NOTHING",
                params![project_id, p.project.share_id, p.manifest.sender, now_iso(), p.manifest.exported_at],
            )?;
            let mut meetings = vec![];
            for &(meeting, confidential) in &p.meetings {
                let options = ImportOptions { project_id: Some(project_id), confidential, update: p.update };
                let (outcome, made_confidential) = import_meeting(
                    t,
                    &ImportedMeeting {
                        manifest: p.manifest,
                        meeting,
                        options: &options,
                        confidential,
                        fallback_title: p.fallback_title,
                        correlation: p.correlation,
                    },
                )?;
                flagged.extend(made_confidential);
                meetings.push(outcome);
            }
            Ok((ProjectImportOutcome { project_id, project_created, meetings }, flagged))
        })?;
        self.read_what_was_imported(outcome.project_created.then_some(outcome.project_id), &created(&outcome.meetings));
        Ok((outcome, flagged))
    }
}

/// The meetings that an import made.
fn created<'a>(outcomes: impl IntoIterator<Item = &'a ImportOutcome>) -> Vec<&'a str> {
    outcomes.into_iter().filter(|o| o.status == ImportStatus::Created).map(|o| o.meeting_id.as_str()).collect()
}

/// [`Db::import_shared_meeting`] within a transaction. A newer export of a file merged into one of
/// the user's meetings, or of a meeting that took in a merged file, is merged again (its new content
/// added: `crate::share::merge`) rather than replacing anything. Also returns the notes a meeting
/// created confidential made confidential (an update keeps the meeting's confidentiality).
fn import_meeting(t: &Transaction<'_>, m: &ImportedMeeting<'_>) -> Result<(ImportOutcome, Vec<i64>)> {
    if let Some(row) = share_row(t, &m.meeting.share_id)? {
        // Importing the file of a meeting in the trash brings it back (#1258): never a second copy.
        let restored = super::privacy::restore_meeting(t, &row.meeting_id)?.unwrap_or_default();
        if !(m.options.update && row.older_than(&m.manifest.exported_at)) {
            return Ok((ImportOutcome { meeting_id: row.meeting_id, status: ImportStatus::Existing }, restored));
        }
        if row.merged {
            super::merges::merge_file(t, &row.meeting_id, m.manifest, m.meeting)?;
            return Ok((ImportOutcome { meeting_id: row.meeting_id, status: ImportStatus::Updated }, restored));
        }
        if super::merges::has_merges(t, &row.meeting_id)? {
            // Its own file, newer: its labels are those of the meeting already.
            super::merges::merge_content(t, &row.meeting_id, m.manifest.transcript, m.meeting, &m.meeting.share_id, None)?;
        } else {
            write_content(t, &row.meeting_id, m)?;
        }
        t.execute(
            "UPDATE meeting_shares SET imported_from=?2, exported_at=?3 WHERE meeting_id=?1",
            params![row.meeting_id, m.manifest.sender, m.manifest.exported_at],
        )?;
        return Ok((ImportOutcome { meeting_id: row.meeting_id, status: ImportStatus::Updated }, restored));
    }
    let (meeting_id, flagged) = create(t, m)?;
    Ok((ImportOutcome { meeting_id, status: ImportStatus::Created }, flagged))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::memos::NewMemo;
    use crate::model::ProjectTemplate;

    /// Importing into an existing project a confidential meeting whose id a note already cites in
    /// an action address gives it another id (`new_meeting_id`): the note keeps citing nothing, stays
    /// public, and no note is said to have become confidential (`flagged`).
    #[test]
    fn a_project_import_into_an_existing_project_never_takes_a_cited_id() {
        let db = Db::open_in_memory().unwrap();
        let project_id = db.insert_project("Cygne").unwrap();
        let started_at = "2026-03-12T09:30:00Z";
        let start = khairan_protocol::parse_rfc3339(started_at).unwrap().timestamp().to_zoned_datetime(jiff::tz::TimeZone::system());
        let meeting_id = db.new_meeting_id(&start, Some("Comité Cygne")).unwrap();
        let body = format!("Voir [la relance](steno:action/{meeting_id}/1)");
        let citer =
            db.insert_memo(&NewMemo { title: "Suivi", body: &body, project_id: None, confidential: false, source: "typed" }).unwrap();
        assert!(!citer.confidential);

        let manifest: Manifest = serde_json::from_value(serde_json::json!({
            "format": crate::share::FORMAT, "version": 1, "kind": crate::share::KIND_PROJECT,
            "exported_at": "2026-03-12T12:00:00Z", "meetings": ["a3f1c2d4-0000-4000-8000-000000000001"],
        }))
        .unwrap();
        let meeting: SharedMeeting = serde_json::from_value(serde_json::json!({
            "share_id": "a3f1c2d4-0000-4000-8000-000000000001", "title": "Comité Cygne", "started_at": started_at,
            "actions": [{ "text": "Relancer le fournisseur" }],
        }))
        .unwrap();
        let project = SharedProject { share_id: "a3f1c2d4-0000-4000-8000-0000000000aa".into(), template: ProjectTemplate::default() };
        let (outcome, flagged) = db
            .import_shared_project(&ImportedProject {
                manifest: &manifest,
                project: &project,
                meetings: vec![(&meeting, true)],
                into: ProjectInto::Existing(project_id),
                update: false,
                fallback_title: "Réunion importée",
                correlation: CorrelationMode::default(),
            })
            .unwrap();
        assert!(!outcome.project_created);
        assert_eq!(outcome.meetings[0].meeting_id, format!("{meeting_id}-2"));
        assert_eq!(outcome.meetings[0].status, ImportStatus::Created);
        assert!(flagged.is_empty());
        assert!(!db.memo(citer.id).unwrap().unwrap().confidential);
    }
}
