//! Agent requests.

use super::Db;
use super::rows::{REQUEST_COLS, request_row};
use crate::core::RunScope;
use crate::model::*;
use crate::now_iso;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};

/// The column `name` of `requests`, or `NULL` in a database `khairan mcp` opened read-only before the app migrated it: no
/// request there has anything in it.
fn col(c: &rusqlite::Connection, name: &'static str) -> rusqlite::Result<&'static str> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok(name);
    }
    let has: bool = c.query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('requests') WHERE name = ?1)", [name], |r| r.get(0))?;
    Ok(if has { name } else { "NULL" })
}

/// What [`request_row`] reads.
pub(super) fn read_cols(c: &rusqlite::Connection) -> rusqlite::Result<String> {
    // Migration 070.
    Ok(format!("{REQUEST_COLS}, {}", col(c, "asked_about")?))
}

/// Writes `r`, a new request.
pub(super) fn insert(c: &rusqlite::Connection, r: &Request) -> rusqlite::Result<()> {
    c.execute(
        &format!("INSERT INTO requests ({REQUEST_COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)"),
        params![
            r.id,
            r.meeting_id,
            r.created_at,
            r.origin,
            r.intent,
            r.query,
            r.context_seconds,
            r.tier,
            r.status,
            r.started_at,
            r.finished_at,
            r.error,
            r.summary,
            r.answer_md,
            serde_json::to_string(&r.tools_used).unwrap_or_else(|_| "[]".into()),
            r.project_id
        ],
    )?;
    Ok(())
}

impl Db {
    // ---------------------------------------------------------------- demandes

    pub fn insert_request(&self, r: &Request) -> Result<()> {
        self.with(|c| insert(c, r))
    }

    pub fn get_request(&self, id: &str) -> Result<Option<Request>> {
        self.with(|c| c.query_row(&format!("SELECT {} FROM live_requests WHERE id=?1", read_cols(c)?), [id], request_row).optional())
    }

    /// Marks a request as running. False if it is no longer queued or running (cancelled in
    /// the meantime): the caller must not run it.
    pub(crate) fn set_request_running(&self, id: &str) -> Result<bool> {
        self.with(|c| {
            c.execute(
                "UPDATE requests SET status='running', started_at=?2 WHERE id=?1 AND status IN ('queued','running')",
                params![id, now_iso()],
            )
        })
        .map(|n| n > 0)
    }

    /// Records how a request ended. `false` when it was no longer queued or running (cancelled in
    /// the meantime): nothing changes then.
    pub(crate) fn finish_request(
        &self,
        id: &str,
        status: &str,
        summary: Option<&str>,
        answer_md: Option<&str>,
        tools_used: &[String],
        error: Option<&str>,
    ) -> Result<bool> {
        let n = self.with(|c| {
            c.execute(
                "UPDATE requests SET status=?2, finished_at=?3, summary=?4, answer_md=?5, tools_used=?6, error=?7 \
                 WHERE id=?1 AND status IN ('queued','running')",
                params![
                    id,
                    status,
                    now_iso(),
                    summary,
                    answer_md,
                    serde_json::to_string(tools_used).unwrap_or_else(|_| "[]".into()),
                    error
                ],
            )
        })?;
        Ok(n > 0)
    }

    /// Message of a request cancelled by a change of privacy or membership.
    pub(crate) fn set_cancelled_summary(&self, id: &str, summary: &str) -> Result<()> {
        self.with(|c| c.execute("UPDATE requests SET summary=?2 WHERE id=?1 AND status='cancelled'", params![id, summary]))?;
        Ok(())
    }

    /// [`Db::finish_request`] with the agent's answer, only while everything it was written from may
    /// still be read.
    pub(crate) fn finish_answered(
        &self,
        id: &str,
        scope: &RunScope,
        summary: &str,
        answer_md: &str,
        tools_used: &[String],
    ) -> Result<bool> {
        let tools = serde_json::to_string(tools_used)?;
        self.try_tx(|t| {
            super::privacy::require_readable(t, scope)?;
            // The notes' revision it may quote (checked just above): see `replayable_requests`.
            let n = t.execute(
                "UPDATE requests SET status='done', finished_at=?2, summary=?3, answer_md=?4, tools_used=?5, error=NULL, notes_rev=?6 \
                 WHERE id=?1 AND status IN ('queued','running')",
                params![id, now_iso(), summary, answer_md, tools, scope.notes_rev],
            )?;
            Ok(n > 0)
        })
    }

    /// The answer about to be written may quote what the project's meetings contributed at that
    /// source revision (see [`Db::replayable_requests`]).
    #[doc(hidden)]
    pub fn set_request_context(&self, id: &str, project_id: i64, source_rev: i64) -> Result<()> {
        self.with(|c| {
            c.execute("UPDATE requests SET context_project=?2, context_rev=?3 WHERE id=?1", params![id, project_id, source_rev])
        })?;
        Ok(())
    }

    /// Requests of a meeting as they may be sent to an agent again, or read by `steno mcp`: without
    /// the answers that may quote what its project withdrew since, nor those that may quote a note
    /// turned confidential or deleted since (`notes_rev`, for a run that could read notes).
    pub fn replayable_requests(&self, meeting_id: &str) -> Result<Vec<Request>> {
        // The meeting may have changed project since.
        self.replayable("meeting_id", meeting_id, "p.id = (SELECT project_id FROM live_meetings WHERE id = ?1)")
    }

    /// [`Db::replayable_requests`] about a meeting that is not here: `uid` is what the user's devices call it.
    pub(crate) fn replayable_elsewhere(&self, uid: &str) -> Result<Vec<Request>> {
        self.replayable("asked_about", uid, "1")
    }

    /// The requests whose `about` is `id`, as [`Db::replayable_requests`]. `same`: what else is to be true of the project `p`
    /// whose meetings contributed to an answer.
    fn replayable(&self, about: &str, id: &str, same: &str) -> Result<Vec<Request>> {
        let stale: Vec<String> = self.with(|c| {
            let notes_rev = super::privacy::notes_rev(c)?;
            // Migration 039.
            let answer_rev = col(c, "notes_rev")?;
            let mut st = c.prepare(&format!(
                "SELECT id FROM live_requests WHERE {about}=?1 AND ((context_project IS NOT NULL AND NOT EXISTS (SELECT 1 FROM projects p \
                   WHERE p.id = context_project AND p.source_rev = context_rev AND {same})) \
                   OR ({answer_rev} IS NOT NULL AND {answer_rev} <> ?2))"
            ))?;
            let rows = st.query_map(params![id, notes_rev], |r| r.get(0))?;
            rows.collect()
        })?;
        let mut list = self.requests_about(about, id)?;
        for r in list.iter_mut().filter(|r| stale.contains(&r.id)) {
            r.summary = None;
            r.answer_md = None;
        }
        Ok(list)
    }

    pub fn requests(&self, meeting_id: &str) -> Result<Vec<Request>> {
        self.requests_about("meeting_id", meeting_id)
    }

    /// What was asked about a meeting that is not here: `uid` is what the user's devices call it.
    pub(crate) fn requests_elsewhere(&self, uid: &str) -> Result<Vec<Request>> {
        self.requests_about("asked_about", uid)
    }

    /// The requests whose `about` is `id`, the oldest one first.
    fn requests_about(&self, about: &str, id: &str) -> Result<Vec<Request>> {
        self.with(|c| {
            let cols = read_cols(c)?;
            let mut st = c.prepare(&format!("SELECT {cols} FROM live_requests WHERE {about}=?1 ORDER BY created_at, id"))?;
            let rows = st.query_map([id], request_row)?;
            rows.collect()
        })
    }

    /// Requests of the list across meetings (menu bar, « Recherche »), latest first: no aside,
    /// nothing of a confidential meeting or asked from a confidential project. `project_id`: its
    /// questions and those of its meetings. `before`: only those after that request in the list.
    pub(crate) fn recent_requests(&self, limit: i64, project_id: Option<i64>, before: Option<&str>) -> Result<Vec<Request>> {
        self.with(|c| {
            let cols = read_cols(c)?;
            let mut st = c.prepare(&format!(
                "SELECT {cols} FROM live_requests WHERE origin <> 'hotkey' \
                 AND (meeting_id IS NULL OR meeting_id NOT IN (SELECT id FROM live_meetings WHERE confidential = 1)) \
                 AND (project_id IS NULL OR project_id NOT IN (SELECT id FROM projects WHERE confidential = 1)) \
                 AND (?2 IS NULL OR project_id = ?2 OR meeting_id IN (SELECT id FROM live_meetings WHERE project_id = ?2)) \
                 AND (?3 IS NULL OR (created_at, rowid) < (SELECT created_at, rowid FROM live_requests WHERE id = ?3)) \
                 ORDER BY created_at DESC, rowid DESC LIMIT ?1"
            ))?;
            let rows = st.query_map(params![limit, project_id, before], request_row)?;
            rows.collect()
        })
    }

    /// Dernière demande en attente ou en cours (pour « annule »).
    pub(crate) fn last_active_request(&self, meeting_id: Option<&str>) -> Result<Option<Request>> {
        self.with(|c| {
            let cols = read_cols(c)?;
            c.query_row(
                &format!(
                    "SELECT {cols} FROM live_requests WHERE status IN ('queued','running') \
                     AND (?1 IS NULL OR meeting_id=?1) AND intent <> 'cancel' \
                     ORDER BY created_at DESC, rowid DESC LIMIT 1"
                ),
                [meeting_id],
                request_row,
            )
            .optional()
        })
    }

    pub fn count_active_requests(&self) -> Result<i64> {
        self.with(|c| c.query_row("SELECT COUNT(*) FROM live_requests WHERE status IN ('queued','running')", [], |r| r.get(0)))
    }
}
