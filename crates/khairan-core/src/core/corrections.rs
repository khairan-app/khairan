//! A decision or an action corrected by hand (issue #1290). No agent is called and nothing leaves
//! the computer, confidential meetings included. A summary written again keeps the corrections
//! (`db::reports`).

use super::Core;
use crate::events::CoreEvent;
use crate::inbound::text::checked_line;
use crate::model::Meeting;
use anyhow::{Context, Result, bail};

/// The longest text of an action or a decision, and the longest owner: the bounds a `.khairan`
/// file has.
const MAX_ITEM_CHARS: usize = 5_000;
const MAX_OWNER_CHARS: usize = 200;

fn item_text(field: &str, s: &str) -> Result<String> {
    let text = checked_line(field, s, MAX_ITEM_CHARS)?;
    if text.is_empty() {
        bail!("le texte est vide");
    }
    Ok(text)
}

/// A due date set by hand: `AAAA-MM-JJ`, or nothing to clear it.
fn checked_due(s: &str) -> Result<Option<String>> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    if s.len() != 10 || s.parse::<jiff::civil::Date>().is_err() {
        bail!("échéance attendue sous la forme AAAA-MM-JJ");
    }
    Ok(Some(s.to_string()))
}

impl Core {
    /// Changes what is given of an action: its text, its owner, its due date (`AAAA-MM-JJ`); an
    /// empty owner or due date clears it. Refused while its meeting is being listened to.
    pub fn update_action(&self, id: i64, text: Option<&str>, owner: Option<&str>, due: Option<&str>) -> Result<()> {
        let text = text.map(|t| item_text("action", t)).transpose()?;
        let owner = owner.map(|o| checked_line("responsable", o, MAX_OWNER_CHARS)).transpose()?;
        let due = due.map(checked_due).transpose()?;
        let meeting = self.meeting_to_correct("actions", id, "action introuvable")?;
        let owner = owner.as_ref().map(|o| Some(o.as_str()).filter(|o| !o.is_empty()));
        if self.inner.db.update_action(id, text.as_deref(), owner, due.as_ref().map(Option::as_deref))? {
            self.items_changed(&meeting)?;
        }
        Ok(())
    }

    /// Changes a decision's text. Refused while its meeting is being listened to.
    pub fn update_decision(&self, id: i64, text: &str) -> Result<()> {
        let text = item_text("décision", text)?;
        let meeting = self.meeting_to_correct("decisions", id, "décision introuvable")?;
        if self.inner.db.update_decision(id, &text)? {
            self.items_changed(&meeting)?;
        }
        Ok(())
    }

    /// Removes an action that was never agreed: nothing shows it any more, and a summary written
    /// again does not bring it back. Refused while its meeting is being listened to.
    pub fn remove_action(&self, id: i64) -> Result<()> {
        let meeting = self.meeting_to_correct("actions", id, "action introuvable")?;
        self.inner.db.remove_action(id)?;
        self.items_changed(&meeting)
    }

    /// Brings back an action removed by [`Core::remove_action`].
    pub fn restore_action(&self, id: i64) -> Result<()> {
        let meeting = self.meeting_to_correct("removed_actions", id, "action introuvable")?;
        self.inner.db.restore_action(id)?;
        self.items_changed(&meeting)
    }

    fn meeting_to_correct(&self, table: &'static str, id: i64, missing: &'static str) -> Result<Meeting> {
        let meeting = self.inner.db.item_meeting(table, id)?.context(missing)?;
        let meeting = self.inner.db.get_meeting(&meeting)?.context("réunion introuvable")?;
        if meeting.status == "live" {
            bail!("réunion en cours d'écoute : corrigez les actions et les décisions une fois l'écoute arrêtée");
        }
        Ok(meeting)
    }

    /// What a correction sets going, as a summary edited by hand does: the events the screens
    /// reload on and the automatic export. The project status is not queued: these edits call no AI.
    fn items_changed(&self, meeting: &Meeting) -> Result<()> {
        if let Some(report) = self.inner.db.get_report(&meeting.id)? {
            self.inner.emit(CoreEvent::Report { meeting_id: meeting.id.clone(), version: report.version });
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        self.inner.queue_auto_exports(std::slice::from_ref(&meeting.id));
        Ok(())
    }
}
