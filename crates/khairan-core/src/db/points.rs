//! The state of the points to raise (#1098), kept on their lines of the notepad.

use super::Db;
use crate::model::{CarriedPoint, CarriedTo, NOTE_TEXT, NotePoint};
use crate::now_iso;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};

impl Db {
    /// What is kept about the points of a meeting, in one read: the lines that have a state or
    /// were carried over.
    pub fn note_points(&self, meeting_id: &str) -> Result<Vec<NotePoint>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT n.id, n.point_state, n.point_by, n.point_at_s, n.carried_to, m.title, m.started_at, \
                 (SELECT s.id FROM live_segments s WHERE s.meeting_id = n.meeting_id AND s.private = 0 AND s.is_echo = 0 \
                    AND s.t0 >= n.point_at_s - 0.001 ORDER BY s.t0, s.seq LIMIT 1) \
                 FROM live_notes n LEFT JOIN live_meetings m ON m.id = n.carried_to \
                 WHERE n.meeting_id=?1 AND (n.point_by IS NOT NULL OR n.carried_to IS NOT NULL) ORDER BY unixepoch(n.ts), n.id",
            )?;
            let rows = st.query_map([meeting_id], |r| {
                let to: Option<String> = r.get(4)?;
                Ok(NotePoint {
                    note_id: r.get(0)?,
                    state: r.get(1)?,
                    by: r.get(2)?,
                    at_s: r.get(3)?,
                    segment_id: r.get(7)?,
                    carried: match to {
                        Some(meeting_id) => Some(CarriedTo { meeting_id, title: r.get(5)?, started_at: r.get(6)? }),
                        None => None,
                    },
                })
            })?;
            rows.collect()
        })
    }

    /// What a new summary says of each line it was asked about (`None`: nothing, « Non vérifié »).
    /// A state the user set by hand stays.
    pub(crate) fn set_summary_points(&self, points: &[(i64, Option<&str>, Option<f64>)]) -> Result<()> {
        self.tx(|t| {
            let mut st = t.prepare(
                "UPDATE notes SET point_state=?2, point_by=?3, point_at_s=?4 \
                 WHERE id=?1 AND point_by IS NOT 'user' AND EXISTS (SELECT 1 FROM live_notes WHERE id=?1)",
            )?;
            for &(id, state, at_s) in points {
                st.execute(params![id, state, state.map(|_| "summary"), at_s])?;
            }
            Ok(())
        })
    }

    /// The state the user gives a point by hand; the passage a summary found is kept.
    pub(crate) fn set_user_point(&self, note_id: i64, state: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE notes SET point_state=?2, point_by='user' WHERE id=?1 AND EXISTS (SELECT 1 FROM live_notes WHERE id=?1)",
                params![note_id, state],
            )
        })?;
        Ok(())
    }

    /// Adds each `(line, text, details)` at the end of the notepad of the meeting `target`, its
    /// details after it, and records on the line where it went.
    pub(crate) fn carry_points(&self, target: &str, lines: &[(i64, String, Vec<String>)]) -> Result<Vec<CarriedPoint>> {
        let ts = now_iso();
        self.try_tx(|t| {
            let mut out = vec![];
            let mut insert =
                t.prepare("INSERT INTO notes (meeting_id, ts, text, source, at_s, kind, private) VALUES (?1,?2,?3,'user',NULL,?4,0)")?;
            for (note_id, text, details) in lines {
                let copy_id = insert.insert(params![target, ts, text, NOTE_TEXT])?;
                let detail_ids =
                    details.iter().map(|d| insert.insert(params![target, ts, d, NOTE_TEXT])).collect::<rusqlite::Result<_>>()?;
                out.push(CarriedPoint { note_id: *note_id, copy_id, detail_ids });
                t.execute("UPDATE notes SET carried_to=?2 WHERE id=?1", params![note_id, target])?;
            }
            Ok(out)
        })
    }

    /// Takes back [`Db::carry_points`]: removes the added lines, only from the meeting each point
    /// says it went to. Returns those meetings.
    pub(crate) fn undo_carry_points(&self, carried: &[CarriedPoint]) -> Result<Vec<String>> {
        self.try_tx(|t| {
            let mut targets = vec![];
            for p in carried {
                let to: Option<String> =
                    t.query_row("SELECT carried_to FROM live_notes WHERE id=?1", [p.note_id], |r| r.get(0)).optional()?.flatten();
                let Some(to) = to else { continue };
                for id in std::iter::once(&p.copy_id).chain(&p.detail_ids) {
                    t.execute(
                        "DELETE FROM notes WHERE id=?1 AND meeting_id=?2 AND EXISTS (SELECT 1 FROM live_notes WHERE id=?1)",
                        params![id, to],
                    )?;
                }
                t.execute("UPDATE notes SET carried_to=NULL WHERE id=?1", [p.note_id])?;
                if !targets.contains(&to) {
                    targets.push(to);
                }
            }
            Ok(targets)
        })
    }
}
