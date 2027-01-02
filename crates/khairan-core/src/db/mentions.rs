//! What the meetings of a project said of the actions earlier ones left open (issue #1664), and what
//! the user answered: written by the summary job with the summary ([`replace_mentions`]), read by the
//! interface only ([`Db::add_said_done`], [`Db::add_ask_again`]). `Db::list_actions`, which the exports,
//! the `.khairan` files, `khairan mcp` and the prompts read, knows nothing of it.
//!
//! Nothing here closes an action: a meeting that says one is done only leads to a suggestion.

use super::Db;
use crate::model::{Action, ActionSaidDone, ItemSource};
use crate::now_iso;
use anyhow::Result;
use rusqlite::{Connection, Transaction, params};
use std::collections::{HashMap, HashSet};

/// How long an open action with no due date goes without a word before it is asked about, in days.
pub(crate) const ASK_AGAIN_DAYS: i64 = 30;

/// What a summary about to be saved says of an open action of an earlier meeting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewMention {
    pub action_id: i64,
    /// The action's text as it was sent: another one meanwhile is another action.
    pub text: String,
    /// Someone says it is finished; else, it is spoken of as not finished yet.
    pub done: bool,
    /// The sentences that say it.
    pub segment_ids: Vec<i64>,
}

/// The mentions of a meeting become those of the summary just written, in its transaction. One the user
/// answered stays as it is. Only an action that is still open, unchanged, and of another meeting of
/// the same project is kept, neither meeting being confidential; « done » takes at least one sentence of
/// this meeting that is neither an aside nor an echo.
pub(super) fn replace_mentions(t: &Transaction<'_>, meeting_id: &str, mentions: &[NewMention]) -> rusqlite::Result<()> {
    t.execute("DELETE FROM action_mentions WHERE meeting_id=?1 AND dismissed_at IS NULL", [meeting_id])?;
    for m in mentions {
        let added = t.execute(
            "INSERT INTO action_mentions (action_id, meeting_id, done) \
             SELECT a.id, m.id, ?3 FROM live_actions a JOIN live_meetings am ON am.id = a.meeting_id JOIN live_meetings m ON m.id = ?2 \
             WHERE a.id = ?1 AND COALESCE(a.text, '') = ?4 AND a.status = 'open' AND am.id <> m.id AND am.project_id = m.project_id \
               AND am.confidential = 0 AND m.confidential = 0 \
             ON CONFLICT (action_id, meeting_id) DO NOTHING",
            params![m.action_id, meeting_id, m.done, m.text],
        )?;
        if added == 0 {
            continue;
        }
        let id = t.last_insert_rowid();
        let mut quoted = 0;
        for segment in &m.segment_ids {
            quoted += t.execute(
                "INSERT OR IGNORE INTO action_mention_segments (mention_id, segment_id) \
                 SELECT ?1, id FROM live_segments WHERE id=?2 AND meeting_id=?3 AND private=0 AND is_echo=0",
                params![id, segment, meeting_id],
            )?;
        }
        if m.done && quoted == 0 {
            t.execute("DELETE FROM action_mentions WHERE id=?1", [id])?;
        }
    }
    Ok(())
}

/// A meeting just made confidential takes with it what it said of the others' actions, and what the
/// others said of its own.
pub(super) fn forget_mentions(t: &Transaction<'_>, meeting_id: &str) -> rusqlite::Result<()> {
    t.execute(
        "DELETE FROM action_mentions WHERE meeting_id=?1 OR action_id IN (SELECT id FROM actions WHERE meeting_id=?1)",
        [meeting_id],
    )?;
    Ok(())
}

/// The action was reworded by hand: what was said was said of something else, but it was spoken of.
pub(super) fn withdraw_said_done(t: &Transaction<'_>, action_id: i64) -> rusqlite::Result<()> {
    t.execute("UPDATE action_mentions SET done=0 WHERE action_id=?1 AND dismissed_at IS NULL", [action_id])?;
    Ok(())
}

fn ids_json(actions: &[Action]) -> String {
    serde_json::Value::from(actions.iter().map(|a| a.id).collect::<Vec<_>>()).to_string()
}

/// For each of the open actions `ids` (JSON), what the latest meeting that speaks of it says, when that
/// is « done », with no answer yet and a sentence left to quote. Both meetings are in the same project
/// and neither is confidential, as they are now.
fn said_done(c: &Connection, ids: &str) -> rusqlite::Result<HashMap<i64, ActionSaidDone>> {
    let mut st = c.prepare_cached(
        "WITH said AS ( \
           SELECT x.id, x.action_id, x.done, x.dismissed_at, m.id AS meeting, m.title, m.started_at, \
                  ROW_NUMBER() OVER (PARTITION BY x.action_id ORDER BY unixepoch(m.started_at) DESC, x.id DESC) AS latest \
           FROM live_action_mentions x JOIN live_actions a ON a.id = x.action_id JOIN live_meetings am ON am.id = a.meeting_id \
           JOIN live_meetings m ON m.id = x.meeting_id \
           WHERE x.action_id IN (SELECT value FROM json_each(?1)) AND a.status = 'open' AND am.project_id = m.project_id \
             AND am.confidential = 0 AND m.confidential = 0) \
         SELECT said.action_id, said.meeting, said.title, said.started_at, s.id, s.t0, s.t1, s.text \
         FROM said JOIN action_mention_segments q ON q.mention_id = said.id JOIN live_segments s ON s.id = q.segment_id \
         WHERE said.latest = 1 AND said.done <> 0 AND said.dismissed_at IS NULL AND s.private = 0 AND s.is_echo = 0 \
         ORDER BY said.action_id, COALESCE(s.t0, 0), s.seq",
    )?;
    let mut found: HashMap<i64, ActionSaidDone> = HashMap::new();
    let mut rows = st.query([ids])?;
    while let Some(r) = rows.next()? {
        let said = match found.entry(r.get(0)?) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(ActionSaidDone {
                meeting_id: r.get(1)?,
                meeting_title: r.get(2)?,
                meeting_started_at: r.get(3)?,
                quote: String::new(),
                source: ItemSource { segment_ids: vec![], t0: None, t1: None },
            }),
        };
        let (t0, t1) = (r.get::<_, Option<f64>>(5)?, r.get::<_, Option<f64>>(6)?);
        said.source.segment_ids.push(r.get(4)?);
        said.source.t0 = [said.source.t0, t0].into_iter().flatten().reduce(f64::min);
        said.source.t1 = [said.source.t1, t1.or(t0)].into_iter().flatten().reduce(f64::max);
        if !said.quote.is_empty() {
            said.quote.push(' ');
        }
        said.quote.push_str(r.get::<_, Option<String>>(7)?.unwrap_or_default().trim());
    }
    Ok(found)
}

/// Those of the actions `ids` (JSON) to ask about again: open, with no due date, and not a word of them
/// for [`ASK_AGAIN_DAYS`] days. A word is their own meeting, another one that speaks of them, the user
/// keeping them or changing their date.
fn to_ask_again(c: &Connection, ids: &str) -> rusqlite::Result<HashSet<i64>> {
    let mut st = c.prepare_cached(
        "SELECT a.id FROM live_actions a JOIN live_meetings am ON am.id = a.meeting_id \
         WHERE a.id IN (SELECT value FROM json_each(?1)) AND a.status = 'open' AND trim(COALESCE(a.due, ''), ' —–-') = '' \
           AND MAX(unixepoch(am.started_at), COALESCE(unixepoch(a.kept_at), 0), COALESCE(unixepoch(a.due_edited_at), 0), \
                   COALESCE((SELECT MAX(unixepoch(m.started_at)) FROM live_action_mentions x JOIN live_meetings m ON m.id = x.meeting_id \
                             WHERE x.action_id = a.id), 0)) < unixepoch('now') - ?2 * 86400",
    )?;
    let rows = st.query_map(params![ids, ASK_AGAIN_DAYS], |r| r.get(0))?;
    rows.collect()
}

impl Db {
    /// Gives each action what a later meeting said of it, when it says that it is done ([`said_done`]).
    pub(crate) fn add_said_done(&self, actions: &mut [Action]) -> Result<()> {
        let mut said = self.with(|c| said_done(c, &ids_json(actions)))?;
        for a in actions {
            a.said_done = said.remove(&a.id);
        }
        Ok(())
    }

    /// Marks the actions to ask about again ([`to_ask_again`]), but those already suggested as done.
    pub(crate) fn add_ask_again(&self, actions: &mut [Action]) -> Result<()> {
        let asked = self.with(|c| to_ask_again(c, &ids_json(actions)))?;
        for a in actions {
            a.ask_again = a.said_done.is_none() && asked.contains(&a.id);
        }
        Ok(())
    }

    /// The user leaves open an action said to be done: no meeting held so far suggests it again, a check
    /// of the agent that says the same goes with it, and it counts as kept. `false`: no such action.
    pub(crate) fn leave_action_open(&self, id: i64) -> Result<bool> {
        self.tx(|t| {
            let now = now_iso();
            if t.execute("UPDATE actions SET kept_at=?2 WHERE id=?1 AND EXISTS (SELECT 1 FROM live_actions WHERE id=?1)", params![id, now])?
                == 0
            {
                return Ok(false);
            }
            t.execute("UPDATE action_mentions SET dismissed_at=?2 WHERE action_id=?1 AND dismissed_at IS NULL", params![id, now])?;
            t.execute(
                "UPDATE actions SET check_status=NULL, check_evidence=NULL, check_url=NULL, checked_at=NULL, check_notes_rev=NULL \
                 WHERE id=?1 AND check_status='done'",
                [id],
            )?;
            Ok(true)
        })
    }

    /// The user says that an action is still to be done. `false`: no such action.
    pub(crate) fn keep_action(&self, id: i64) -> Result<bool> {
        let n = self.with(|c| {
            c.execute(
                "UPDATE actions SET kept_at=?2 WHERE id=?1 AND EXISTS (SELECT 1 FROM live_actions WHERE id=?1)",
                params![id, now_iso()],
            )
        })?;
        Ok(n > 0)
    }
}
