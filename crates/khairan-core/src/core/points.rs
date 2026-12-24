//! Points to raise at a planned meeting (#1098): correcting a state by hand, and carrying the
//! points not covered over to another planned meeting. Nothing here happens without a click.

use super::Core;
use crate::events::CoreEvent;
use crate::model::CarriedPoint;
use anyhow::{Context, Result, bail};

impl Core {
    /// Sets a point's state by hand (`covered`, `not_covered` or `unverified`): a summary written
    /// again keeps it. A ticked box says « covered » by itself: another state unticks it.
    pub fn set_point_state(&self, note_id: i64, state: &str) -> Result<()> {
        if !matches!(state, "covered" | "not_covered" | "unverified") {
            bail!("état de point inconnu");
        }
        let meeting_id = self.inner.db.note_meeting(note_id)?.context("cette ligne n'est pas un point à aborder")?;
        let m = self.inner.db.get_meeting(&meeting_id)?.context("réunion introuvable")?;
        let notes = self.inner.db.notes(&meeting_id)?;
        let points = crate::points::of(&notes, &m);
        let point = points.iter().find(|p| p.note.id == note_id).context("cette ligne n'est pas un point à aborder")?;
        if point.ticked && state != "covered" {
            self.inner.db.update_note(note_id, &crate::points::untick(&point.note.text))?;
            self.inner.emit(CoreEvent::Notes { meeting_id });
        }
        self.inner.db.set_user_point(note_id, state)?;
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// Carries the points of `meeting_id` not covered over to the end of the notes of the planned
    /// meeting `target_id`. A point already carried over to a meeting that still exists is left.
    ///
    /// # Errors
    ///
    /// Refused for a target that is not planned, and for the points of a confidential meeting
    /// towards a meeting that is not.
    pub fn carry_points(&self, meeting_id: &str, target_id: &str) -> Result<Vec<CarriedPoint>> {
        let from = self.inner.db.get_meeting(meeting_id)?.context("réunion introuvable")?;
        let to = self.inner.db.get_meeting(target_id)?.context("réunion introuvable")?;
        if to.status != "planned" || to.id == from.id {
            bail!("cette réunion n'est pas une réunion prévue");
        }
        if from.confidential && !to.confidential {
            bail!("les points d'une réunion confidentielle ne se reportent que vers une réunion confidentielle");
        }
        let states = self.inner.db.note_points(meeting_id)?;
        let notes = self.inner.db.notes(meeting_id)?;
        let lines: Vec<(i64, String, Vec<String>)> = crate::points::of(&notes, &from)
            .iter()
            .filter(|p| !p.ticked)
            .filter(|p| {
                states
                    .iter()
                    .find(|s| s.note_id == p.note.id)
                    .is_none_or(|s| s.state.as_deref() != Some("covered") && s.carried.as_ref().is_none_or(|c| c.started_at.is_none()))
            })
            .map(|p| {
                // Indented as written; a line that was not (an older row of several) goes under it.
                let details = p.details.iter().map(|&(_, l)| if crate::points::indent(l) == 0 { format!("  {l}") } else { l.to_string() });
                (p.note.id, format!("- [ ] {}", p.text), details.collect())
            })
            .collect();
        let carried = self.inner.db.carry_points(&to.id, &lines)?;
        if !carried.is_empty() {
            self.inner.emit(CoreEvent::Notes { meeting_id: to.id });
            self.inner.emit(CoreEvent::MeetingsChanged);
        }
        Ok(carried)
    }

    /// Takes back [`Core::carry_points`], from the « Annuler » of its message.
    pub fn undo_carry_points(&self, carried: &[CarriedPoint]) -> Result<()> {
        for meeting_id in self.inner.db.undo_carry_points(carried)? {
            self.inner.emit(CoreEvent::Notes { meeting_id });
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }
}
