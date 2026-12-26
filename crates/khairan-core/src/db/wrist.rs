//! A meeting whose sound is still on a watch, whole or in part: its text is queued already, and starts once the sound is here.
//! Everything that waits for that text waits with it: the other devices, the summary, the list.

use super::*;
use crate::model::{JobKind, NOTE_MARK};
use crate::now_iso;
use anyhow::Result;
use rusqlite::params;

/// The text does not start before somebody says so.
const NOT_YET: &str = "9999-12-31T00:00:00Z";

const WAITS: &str = "type=?2 AND meeting_id=?1 AND status='pending' AND not_before=?3";

impl Db {
    /// The sound of this meeting is not all here. Returns whether that is new, or whether its end moved.
    pub(crate) fn waits_for_a_watch(&self, meeting_id: &str, ended_at: &str) -> Result<bool> {
        self.tx(|t| {
            let moved = t.execute(
                "UPDATE meetings SET ended_at=?2 WHERE id=?1 AND status='ended' AND ended_at IS NOT ?2",
                params![meeting_id, ended_at],
            )?;
            let new = t.execute(
                "INSERT INTO jobs (type, meeting_id, payload, status, attempts, created_at, not_before) \
                 SELECT ?1, ?2, json_object('text', json('true')), 'pending', 0, ?3, ?4 \
                 WHERE NOT EXISTS (SELECT 1 FROM jobs WHERE type=?1 AND meeting_id=?2 AND status IN ('pending','running'))",
                params![JobKind::Diarize, meeting_id, now_iso(), NOT_YET],
            )?;
            Ok(moved + new > 0)
        })
    }

    /// The sound is here: the text may start. `marks`: the seconds, their time of day, and whether they are in an aside.
    /// Done twice, it does no more than once. `cut_at_s`: the watch was stopped there, and not by its user.
    pub(crate) fn sound_of_a_watch_is_here(
        &self,
        meeting_id: &str,
        ended_at: &str,
        marks: &[(f64, String, bool)],
        cut_at_s: Option<f64>,
    ) -> Result<()> {
        self.tx(|t| {
            t.execute(&format!("DELETE FROM jobs WHERE {WAITS}"), params![meeting_id, JobKind::Diarize, NOT_YET])?;
            t.execute("UPDATE meetings SET ended_at=?2 WHERE id=?1", params![meeting_id, ended_at])?;
            for (at, ts, private) in marks {
                t.execute(
                    "INSERT INTO notes (meeting_id, ts, text, source, at_s, kind, private) SELECT ?1, ?2, '', 'user', ?3, ?4, ?5 \
                     WHERE NOT EXISTS (SELECT 1 FROM notes WHERE meeting_id=?1 AND kind=?4 AND at_s=?3)",
                    params![meeting_id, ts, at, NOTE_MARK, private],
                )?;
            }
            Ok(())
        })?;
        self.enqueue_text(meeting_id, cut_at_s, false)
    }

    /// The watch was stopped before it had anything of this meeting.
    pub(crate) fn nothing_on_the_watch(&self, meeting_id: &str) -> Result<()> {
        self.with(|c| c.execute(&format!("DELETE FROM jobs WHERE {WAITS}"), params![meeting_id, JobKind::Diarize, NOT_YET]))?;
        self.settle_without_summary(meeting_id)?;
        Ok(())
    }
}
