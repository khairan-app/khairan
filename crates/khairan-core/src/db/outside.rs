//! What the widgets of a phone read and tick ([`crate::outside`]): nothing confidential.

use super::Db;
use crate::outside::ToDo;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use std::collections::{BTreeMap, HashMap, HashSet};

/// An action `a` of a meeting that is confidential neither by itself nor by its project.
const PUBLIC_ACTION: &str = "EXISTS (SELECT 1 FROM live_meetings m LEFT JOIN projects p ON p.id = m.project_id \
     WHERE m.id = a.meeting_id AND m.confidential = 0 AND COALESCE(p.confidential, 0) = 0)";
/// The meeting `?1` is neither confidential, by itself or by its project, nor in the trash.
const PUBLIC_MEETING: &str = "EXISTS (SELECT 1 FROM live_meetings m LEFT JOIN projects p ON p.id = m.project_id \
     WHERE m.id = ?1 AND m.confidential = 0 AND COALESCE(p.confidential, 0) = 0)";
/// The due date of `a`, when it is one and not words (« vendredi »).
const DUE_DAY: &str = "CASE WHEN a.due GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]*' THEN substr(a.due, 1, 10) END";

impl Db {
    /// The first `most` open actions, by due date and then as the app lists them, how many there are, and how many are due
    /// each day up to `last` (`YYYY-MM-DD`).
    pub(crate) fn public_open_actions(&self, most: usize, last: &str) -> Result<(Vec<ToDo>, i64, BTreeMap<String, i64>)> {
        self.with(|c| {
            let mut first = c.prepare_cached(&format!(
                "SELECT a.id, COALESCE(a.text, ''), a.due FROM live_actions a JOIN live_meetings held ON held.id = a.meeting_id \
                 WHERE a.status = 'open' AND {PUBLIC_ACTION} \
                 ORDER BY {DUE_DAY} IS NULL, {DUE_DAY}, a.due IS NULL, unixepoch(held.started_at) DESC, a.id LIMIT ?1"
            ))?;
            let actions = first
                .query_map([i64::try_from(most).unwrap_or(i64::MAX)], |r| {
                    let (text, due): (String, Option<String>) = (r.get(1)?, r.get(2)?);
                    Ok(ToDo::new(r.get(0)?, &text, due.as_deref()))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let open = c
                .prepare_cached(&format!("SELECT COUNT(*) FROM live_actions a WHERE a.status = 'open' AND {PUBLIC_ACTION}"))?
                .query_row([], |r| r.get(0))?;
            let mut days = c.prepare_cached(&format!(
                "SELECT {DUE_DAY} AS day, COUNT(*) FROM live_actions a WHERE a.status = 'open' AND day <= ?1 AND {PUBLIC_ACTION} GROUP BY day"
            ))?;
            let due = days.query_map([last], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            Ok((actions, open, due))
        })
    }

    /// Whether the action was there, to be seen, and not so already.
    pub(crate) fn tick_public_action(&self, id: i64, done: bool) -> Result<bool> {
        let (from, to) = if done { ("open", "done") } else { ("done", "open") };
        let changed = self.with(|c| {
            c.execute(
                &format!(
                    "UPDATE actions AS a SET status = ?3 WHERE a.id = ?1 AND a.status = ?2 \
                     AND EXISTS (SELECT 1 FROM live_actions WHERE id = ?1) AND {PUBLIC_ACTION}"
                ),
                params![id, from, to],
            )
        })?;
        Ok(changed > 0)
    }

    /// The event of the calendar each meeting since `since` was made from: the meeting, the event.
    pub(crate) fn events_of_meetings(&self, since: jiff::Timestamp) -> Result<HashMap<String, String>> {
        self.with(|c| {
            c.prepare_cached(
                "SELECT x.meeting_id, x.event_id FROM live_meeting_context x JOIN live_meetings m ON m.id = x.meeting_id \
                 WHERE x.event_id IS NOT NULL AND unixepoch(m.started_at) >= ?1",
            )?
            .query_map([since.as_second()], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
        })
    }

    /// The last meeting since `since` (seconds since 1970) that has a report and may be seen outside the app, with the name of its
    /// project.
    pub(crate) fn last_public_report(&self, since: i64) -> Result<Option<(String, Option<String>)>> {
        self.with(|c| {
            c.prepare_cached(
                "SELECT m.id, p.name FROM live_reports r JOIN live_meetings m ON m.id = r.meeting_id \
                 LEFT JOIN projects p ON p.id = m.project_id \
                 WHERE m.confidential = 0 AND COALESCE(p.confidential, 0) = 0 AND unixepoch(m.started_at) >= ?1 \
                 ORDER BY unixepoch(m.started_at) DESC, m.id DESC LIMIT 1",
            )?
            .query_row([since], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
        })
    }

    /// The first open actions of a meeting, unless it is confidential.
    pub(crate) fn public_actions_of(&self, meeting_id: &str) -> Result<Vec<ToDo>> {
        const MOST: i64 = 8;
        self.with(|c| {
            c.prepare_cached(&format!(
                "SELECT a.id, COALESCE(a.text, ''), a.due FROM live_actions a \
                 WHERE a.meeting_id = ?1 AND a.status = 'open' AND {PUBLIC_ACTION} ORDER BY a.id LIMIT ?2"
            ))?
            .query_map(params![meeting_id, MOST], |r| {
                let (text, due): (String, Option<String>) = (r.get(1)?, r.get(2)?);
                Ok(ToDo::new(r.get(0)?, &text, due.as_deref()))
            })?
            .collect()
        })
    }

    /// Whether something of this meeting may be seen outside the app.
    pub(crate) fn is_public_meeting(&self, id: &str) -> Result<bool> {
        self.with(|c| c.prepare_cached(&format!("SELECT {PUBLIC_MEETING}"))?.query_row([id], |r| r.get(0)))
    }

    pub(crate) fn confidential_project_ids(&self) -> Result<HashSet<i64>> {
        self.with(|c| c.prepare_cached("SELECT id FROM projects WHERE confidential <> 0")?.query_map([], |r| r.get(0))?.collect())
    }
}
