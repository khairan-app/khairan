//! Corrections made by hand to the decisions and actions (issue #1290): the edits, the removed
//! actions, and the summary read with its lists as corrected. A summary written again keeps them
//! (`db::reports`).

use super::Db;
use crate::now_iso;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

/// The columns an action keeps while removed, besides its id and sources.
const KEPT: &str = "meeting_id, owner, text, due, status, merged_from, source, due_restated, summary_text, summary_owner, \
                    owner_edited, due_edited_at, kept_at";

/// A value once corrected: `(value now, the summary's own when they differ)`.
fn corrected<T: PartialEq>(was: T, summary: Option<T>, new: T) -> (T, Option<T>) {
    let original = summary.unwrap_or(was);
    let differs = original != new;
    (new, differs.then_some(original))
}

impl Db {
    /// The meeting of an action (`table`: `actions`, `removed_actions`) or a decision.
    pub(crate) fn item_meeting(&self, table: &'static str, id: i64) -> Result<Option<String>> {
        self.with(|c| c.query_row(&format!("SELECT meeting_id FROM live_{table} WHERE id=?1"), [id], |r| r.get(0)).optional())
    }

    /// Changes what is given of an action (`Some(None)`: cleared). Only what differs from the row is
    /// marked as corrected; another text drops the agent's check. `false`: nothing changed.
    pub(crate) fn update_action(
        &self,
        id: i64,
        text: Option<&str>,
        owner: Option<Option<&str>>,
        due: Option<Option<&str>>,
    ) -> Result<bool> {
        self.tx(|t| {
            let (text0, owner0, due0, summary_text, summary_owner, owner_edited, due_edited_at) = t.query_row(
                "SELECT COALESCE(text, ''), owner, due, summary_text, summary_owner, owner_edited, due_edited_at FROM live_actions WHERE id=?1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, bool>(5)?,
                        r.get::<_, Option<String>>(6)?,
                    ))
                },
            )?;
            let new_text = text.map_or_else(|| text0.clone(), String::from);
            let new_owner = owner.map_or_else(|| owner0.clone(), |o| o.map(String::from));
            let new_due = due.map_or_else(|| due0.clone(), |d| d.map(String::from));
            let (text_changed, owner_changed, due_changed) = (new_text != text0, new_owner != owner0, new_due != due0);
            if !(text_changed || owner_changed || due_changed) {
                return Ok(false);
            }
            let summary_text = if text_changed { corrected(text0, summary_text, new_text.clone()).1 } else { summary_text };
            let (owner_edited, summary_owner) = if owner_changed {
                let (_, original) = corrected(owner0, owner_edited.then_some(summary_owner), new_owner.clone());
                (original.is_some(), original.flatten())
            } else {
                (owner_edited, summary_owner)
            };
            let due_edited_at = if due_changed { Some(now_iso()) } else { due_edited_at };
            t.execute(
                "UPDATE actions SET text=?2, owner=?3, due=?4, summary_text=?5, summary_owner=?6, owner_edited=?7, due_edited_at=?8 \
                 WHERE id=?1",
                params![id, new_text, new_owner, new_due, summary_text, summary_owner, owner_edited, due_edited_at],
            )?;
            if text_changed {
                t.execute(
                    "UPDATE actions SET check_status=NULL, check_evidence=NULL, check_url=NULL, checked_at=NULL, check_notes_rev=NULL \
                     WHERE id=?1",
                    [id],
                )?;
                super::mentions::withdraw_said_done(t, id)?;
            }
            Ok(true)
        })
    }

    /// Changes a decision's text, also where an earlier decision it replaced quotes it. `false`:
    /// nothing changed.
    pub(crate) fn update_decision(&self, id: i64, text: &str) -> Result<bool> {
        self.tx(|t| {
            let (meeting, text0, summary): (String, String, Option<String>) =
                t.query_row("SELECT meeting_id, COALESCE(text, ''), summary_text FROM live_decisions WHERE id=?1", [id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?;
            if text == text0 {
                return Ok(false);
            }
            let original = summary.clone().unwrap_or_else(|| text0.clone());
            let summary = corrected(text0.clone(), summary, text.to_string()).1;
            t.execute("UPDATE decisions SET text=?2, summary_text=?3 WHERE id=?1", params![id, text, summary])?;
            t.execute(
                "UPDATE decisions SET replaced_by=?2 WHERE replaced_in=?1 AND replaced_by IN (?3, ?4)",
                params![meeting, text, text0, original],
            )?;
            Ok(true)
        })
    }

    /// Moves an action out of `actions`, so that nothing reads it any more.
    pub(crate) fn remove_action(&self, id: i64) -> Result<()> {
        self.tx(|t| remove_action(t, id, &now_iso()))
    }

    /// Puts a removed action back under its id, with its sources (the agent's check is not kept).
    pub(crate) fn restore_action(&self, id: i64) -> Result<()> {
        self.tx(|t| restore_action(t, id))
    }

    /// `markdown`, a summary of the meeting, as it is read outside the summary editor: once a
    /// decision or an action was corrected or removed by hand, its « Décisions » or « Actions »
    /// section is written from the rows. Unchanged without corrections.
    pub(crate) fn corrected_summary(&self, meeting_id: &str, markdown: String) -> Result<String> {
        self.with(|c| corrected_summary(c, meeting_id, markdown))
    }
}

/// [`Db::remove_action`], removed at `at`.
pub(super) fn remove_action(t: &Connection, id: i64, at: &str) -> rusqlite::Result<()> {
    t.execute(
        &format!(
            "INSERT INTO removed_actions (id, {KEPT}, segments, removed_at) \
             SELECT id, {KEPT}, (SELECT json_group_array(segment_id) FROM action_sources WHERE action_id = a.id), ?2 \
             FROM live_actions a WHERE id=?1"
        ),
        params![id, at],
    )?;
    t.execute("DELETE FROM actions WHERE id=?1", [id])?;
    Ok(())
}

/// [`Db::restore_action`].
pub(super) fn restore_action(t: &Connection, id: i64) -> rusqlite::Result<()> {
    t.execute(&format!("INSERT INTO actions (id, {KEPT}) SELECT id, {KEPT} FROM live_removed_actions WHERE id=?1"), [id])?;
    t.execute(
        "INSERT INTO action_sources (action_id, segment_id) SELECT r.id, s.id FROM live_removed_actions r, json_each(r.segments) j \
         JOIN live_segments s ON s.id = j.value WHERE r.id=?1",
        [id],
    )?;
    t.execute("DELETE FROM removed_actions WHERE id=?1", [id])?;
    Ok(())
}

/// [`Db::corrected_summary`] on an open connection.
pub(super) fn corrected_summary(c: &Connection, meeting_id: &str, mut markdown: String) -> rusqlite::Result<String> {
    // `khairan mcp` opens a database without migrating it.
    let migrated: bool =
        c.query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('actions') WHERE name = 'summary_text')", [], |r| r.get(0))?;
    if !migrated {
        return Ok(markdown);
    }
    let any = |sql: &str| c.query_row(sql, [meeting_id], |r| r.get::<_, bool>(0));
    if any("SELECT EXISTS (SELECT 1 FROM live_decisions WHERE meeting_id=?1 AND summary_text IS NOT NULL)")? {
        markdown = with_section(markdown, "Décisions", &decision_lines(c, meeting_id)?);
    }
    if any("SELECT EXISTS (SELECT 1 FROM live_actions WHERE meeting_id=?1 \
                        AND (summary_text IS NOT NULL OR owner_edited <> 0 OR due_edited_at IS NOT NULL)) \
             OR EXISTS (SELECT 1 FROM live_removed_actions WHERE meeting_id=?1)")?
    {
        markdown = with_section(markdown, "Actions", &action_lines(c, meeting_id)?);
    }
    Ok(markdown)
}

/// `markdown` with the body of its section replaced by `lines` (a dash when there are none left);
/// unchanged when it has no such section.
fn with_section(markdown: String, heading: &str, lines: &str) -> String {
    let body = if lines.is_empty() { "—" } else { lines };
    crate::report::replace_section_body(&markdown, heading, body).unwrap_or(markdown)
}

fn decision_lines(c: &Connection, meeting_id: &str) -> rusqlite::Result<String> {
    let mut st = c.prepare("SELECT text FROM live_decisions WHERE meeting_id=?1 AND COALESCE(text, '') <> '' ORDER BY id")?;
    let rows = st.query_map([meeting_id], |r| r.get::<_, String>(0))?;
    rows.map(|t| t.map(|t| format!("- {}\n", t.trim()))).collect()
}

fn action_lines(c: &Connection, meeting_id: &str) -> rusqlite::Result<String> {
    let mut st = c.prepare(
        "SELECT a.status, COALESCE(NULLIF(s.display_name, ''), a.owner), COALESCE(a.text, ''), a.due FROM live_actions a \
         LEFT JOIN live_speakers s ON s.meeting_id = a.meeting_id AND s.label = a.owner WHERE a.meeting_id=?1 ORDER BY a.id",
    )?;
    let rows = st.query_map([meeting_id], |r| {
        let done = r.get::<_, Option<String>>(0)?.as_deref() == Some("done");
        let owner = r.get::<_, Option<String>>(1)?.filter(|o| !o.trim().is_empty());
        let due = r.get::<_, Option<String>>(3)?.filter(|d| !d.trim().is_empty());
        let owner = owner.map(|o| format!("**{}** — ", o.trim())).unwrap_or_default();
        let due = due.map(|d| format!(" — {d}")).unwrap_or_default();
        Ok(format!("- [{}] {owner}{}{due}\n", if done { "x" } else { " " }, r.get::<_, String>(2)?.trim()))
    })?;
    rows.collect()
}
