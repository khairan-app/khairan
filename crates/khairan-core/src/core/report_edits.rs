//! A summary edited by hand (issue #1026), and an earlier one made the current one again. The text
//! is what everything reads afterwards: exports, the copy for chat and mail, the vault export,
//! `.steno` files, `steno mcp`, a correlation, the project status. No agent writes it and nothing
//! leaves the computer, confidential meetings included. The decisions and actions the summary was
//! written with stay as they are.

use super::Core;
use crate::events::CoreEvent;
use crate::inbound::text::{Max, checked_block};
use crate::model::*;
use anyhow::{Context, Result, bail};

/// The longest summary written by hand: the bound a `.steno` file's summary has.
const MAX_EDITED_REPORT_BYTES: usize = 2 * 1024 * 1024;

impl Core {
    /// Saves the text of a meeting's summary as the user wrote it: a new version, marked `edited`,
    /// next to the ones regeneration keeps (the same text as the current one adds nothing).
    /// Refused while the meeting is being listened to, for a text left empty, and when the meeting
    /// has no summary yet.
    pub fn edit_report(&self, meeting_id: &str, markdown: &str) -> Result<Report> {
        let markdown = checked_block("compte rendu", markdown, Max::Bytes(MAX_EDITED_REPORT_BYTES))?;
        if markdown.trim().is_empty() {
            bail!("le compte rendu est vide");
        }
        let meeting = self.meeting_not_live(meeting_id)?;
        let report = self.inner.db.edit_report(meeting_id, &markdown)?.context("pas encore de compte rendu à modifier")?;
        self.report_changed(&meeting, &report);
        Ok(report)
    }

    /// Makes an earlier version of a meeting's summary the current one again: a copy of it, added
    /// as the newest version, so the history keeps every version. Refused while the meeting is
    /// being listened to.
    pub fn restore_report_version(&self, meeting_id: &str, version: i64) -> Result<Report> {
        let meeting = self.meeting_not_live(meeting_id)?;
        let report = self.inner.db.restore_report_version(meeting_id, version)?.context("version introuvable")?;
        self.report_changed(&meeting, &report);
        Ok(report)
    }

    /// The meeting, unless it is being listened to (its summary is written once the listening ends).
    fn meeting_not_live(&self, id: &str) -> Result<Meeting> {
        let meeting = self.inner.db.get_meeting(id)?.context("réunion introuvable")?;
        if meeting.status == "live" {
            bail!("réunion en cours d'écoute : modifiez le compte rendu une fois l'écoute arrêtée");
        }
        Ok(meeting)
    }

    /// What a new current text of the summary sets going: the event the open page reloads on, the
    /// automatic exports (their files hold the text) and the project's status, written from its
    /// summaries as after a new one. A job that cannot be queued is logged: the text is saved.
    fn report_changed(&self, meeting: &Meeting, report: &Report) {
        self.inner.emit(CoreEvent::Report { meeting_id: meeting.id.clone(), version: report.version });
        self.inner.queue_auto_exports(std::slice::from_ref(&meeting.id));
        if let Some(pid) = meeting.project_id
            && let Err(e) = crate::project_status::after_report(&self.inner, pid)
        {
            tracing::error!(meeting = %meeting.id, "project status not queued after a summary edit: {e:#}");
        }
    }
}
