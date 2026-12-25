//! The transcript sentences a decision or an action comes from (`decision_sources`,
//! `action_sources`, migration 033). Written here for the summary job (`Db::save_summary`), read with
//! the item.

use crate::model::ItemSource;
use rusqlite::{Connection, Transaction, params};
use std::collections::HashMap;

/// The table of one kind of item.
#[derive(Clone, Copy)]
pub(super) enum SourceTable {
    Decisions,
    Actions,
}

impl SourceTable {
    /// Table and the column that holds the item's id.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            SourceTable::Decisions => ("decision_sources", "decision_id"),
            SourceTable::Actions => ("action_sources", "action_id"),
        }
    }
}

/// The sources of the items `ids`. An item with no sentence left (an aside, an echo, deleted) is
/// absent. Empty when the table does not exist: `steno mcp` opens a database without migrating it.
pub(super) fn item_sources(c: &Connection, table: SourceTable, ids: &[i64]) -> rusqlite::Result<HashMap<i64, ItemSource>> {
    let (name, column) = table.names();
    let mut sources = HashMap::new();
    if ids.is_empty()
        || !c.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)", [name], |r| r.get(0))?
    {
        return Ok(sources);
    }
    let ids = serde_json::to_string(ids).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    let mut st = c.prepare_cached(&format!(
        "SELECT x.{column}, s.id, s.t0, s.t1 FROM {name} x JOIN live_segments s ON s.id = x.segment_id \
         WHERE x.{column} IN (SELECT value FROM json_each(?1)) AND s.private = 0 AND s.is_echo = 0 \
         ORDER BY x.{column}, COALESCE(s.t0, 0), s.seq"
    ))?;
    let rows =
        st.query_map([&ids], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<f64>>(2)?, r.get::<_, Option<f64>>(3)?)))?;
    for row in rows {
        let (item, segment_id, t0, t1) = row?;
        let source = sources.entry(item).or_insert_with(|| ItemSource { segment_ids: Vec::new(), t0: None, t1: None });
        source.segment_ids.push(segment_id);
        // Same rule as the span of a chapter's sentences: earliest start, latest end (else start).
        source.t0 = [source.t0, t0.filter(|t| t.is_finite())].into_iter().flatten().reduce(f64::min);
        source.t1 = [source.t1, t1.or(t0).filter(|t| t.is_finite())].into_iter().flatten().reduce(f64::max);
    }
    Ok(sources)
}

/// Replaces the sources of the row `row_id` by `segment_ids` (empty: none). A sentence of another
/// meeting, an aside or an echo is left out: same barrier as `chapters::replace_outline`.
pub(super) fn replace_item_sources(
    t: &Transaction<'_>,
    meeting_id: &str,
    table: SourceTable,
    row_id: i64,
    segment_ids: &[i64],
) -> rusqlite::Result<()> {
    let (name, column) = table.names();
    t.prepare_cached(&format!("DELETE FROM {name} WHERE {column}=?1"))?.execute([row_id])?;
    let mut insert = t.prepare_cached(&format!(
        "INSERT OR IGNORE INTO {name} ({column}, segment_id) \
         SELECT ?1, id FROM live_segments WHERE id=?2 AND meeting_id=?3 AND private=0 AND is_echo=0"
    ))?;
    for segment_id in segment_ids {
        insert.execute(params![row_id, segment_id, meeting_id])?;
    }
    Ok(())
}

/// Gives each action the user noted while listening, and that has no source, the sentences around
/// the moment of its note: the window `create_extract` uses for a marked moment. The action and its
/// note are matched by their text (the one noted, when the action was corrected), as migration 020 does (`requests.rs` writes both with the same
/// words); the first note of the meeting with a moment (not an aside) is the one. An action typed
/// after the meeting, or noted in an aside, gets none; so does one the summary already sourced.
pub(super) fn fill_user_action_sources(t: &Transaction<'_>, meeting_id: &str) -> rusqlite::Result<()> {
    use crate::core::{MARK_AFTER_S, MARK_BEFORE_S};
    let pending: Vec<(i64, f64)> = {
        let mut st = t.prepare(
            "SELECT a.id, (SELECT n.at_s FROM live_notes n WHERE n.meeting_id = a.meeting_id AND n.text = COALESCE(a.summary_text, a.text) \
                           AND n.at_s IS NOT NULL AND n.private = 0 ORDER BY n.id LIMIT 1) \
             FROM live_actions a WHERE a.meeting_id = ?1 AND a.source = 'user' \
               AND NOT EXISTS (SELECT 1 FROM action_sources x WHERE x.action_id = a.id) ORDER BY a.id",
        )?;
        let rows = st.query_map([meeting_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<f64>>(1)?)))?;
        rows.filter_map(|r| match r {
            Ok((id, Some(at_s))) if at_s.is_finite() => Some(Ok((id, at_s))),
            Ok(_) => None,
            Err(e) => Some(Err(e)),
        })
        .collect::<rusqlite::Result<_>>()?
    };
    for (action, at_s) in pending {
        let ids: Vec<i64> = {
            let mut st = t.prepare_cached(
                "SELECT id FROM live_segments WHERE meeting_id = ?1 AND private = 0 AND is_echo = 0 AND t0 IS NOT NULL \
                   AND COALESCE(t1, t0) >= ?2 AND t0 <= ?3 ORDER BY t0, seq",
            )?;
            let rows = st.query_map(params![meeting_id, at_s - MARK_BEFORE_S, at_s + MARK_AFTER_S], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        replace_item_sources(t, meeting_id, SourceTable::Actions, action, &ids)?;
    }
    Ok(())
}
