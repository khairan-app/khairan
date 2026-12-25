//! People (issue #1035): the names the meetings already hold (calendar guests, named speakers,
//! action owners), read for a person's page, and the spellings the user merged by hand
//! (`person_merges`). The keys given here are already normalized (`core::people`).

use super::Db;
use super::privacy::notes_rev;
use super::reports::action_check_notes_rev_col;
use super::rows::{MEETING_COLS, action_row_at, meeting_row};
use crate::model::{Action, Decision, Meeting};
use crate::now_iso;
use anyhow::Result;
use rusqlite::params;
use std::collections::HashMap;

/// What a name was in a meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Role {
    /// A calendar guest or a participant typed by the user.
    Guest,
    /// A speaker the user or the summary named.
    Speaker,
    /// The owner of one of its actions.
    Owner,
}

impl Role {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Role::Guest => "guest",
            Role::Speaker => "speaker",
            Role::Owner => "owner",
        }
    }
}

/// A name found in a meeting that took place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NameSeen {
    pub meeting_id: String,
    pub name: String,
    pub role: Role,
    /// The action a [`Role::Owner`] name owns.
    pub action_id: Option<i64>,
}

/// The names of the meetings that took place (planned ones left out), most recent meeting first.
/// A speaker counts once named; an action owner is read as its speaker's name when it is a speaker
/// label of its meeting, and left out when that label has no name.
const NAMES_SEEN: &str = "\
    SELECT m.id, p.name, 0, NULL, unixepoch(m.started_at) AS t FROM live_meeting_participants p JOIN live_meetings m ON m.id = p.meeting_id \
      WHERE m.status <> 'planned' AND (?1 IS NULL OR m.id = ?1) \
    UNION ALL \
    SELECT m.id, s.display_name, 1, NULL, unixepoch(m.started_at) FROM live_speakers s JOIN live_meetings m ON m.id = s.meeting_id \
      WHERE m.status <> 'planned' AND (?1 IS NULL OR m.id = ?1) AND COALESCE(s.display_name, '') <> '' \
    UNION ALL \
    SELECT m.id, COALESCE(NULLIF(s.display_name, ''), a.owner), 2, a.id, unixepoch(m.started_at) FROM live_actions a \
      JOIN live_meetings m ON m.id = a.meeting_id \
      LEFT JOIN live_speakers s ON s.meeting_id = a.meeting_id AND s.label = a.owner \
      WHERE m.status <> 'planned' AND (?1 IS NULL OR m.id = ?1) AND COALESCE(a.owner, '') <> '' \
        AND (COALESCE(s.display_name, '') <> '' \
             OR NOT EXISTS (SELECT 1 FROM live_segments g WHERE g.meeting_id = a.meeting_id AND g.speaker = a.owner)) \
    ORDER BY t DESC, 1, 3, 4";

/// Counts, on the connection that runs it, the writes that can change what [`NAMES_SEEN`] or
/// `person_merges` read (#1147): a name added, renamed or removed (calendar guests, speakers, action
/// owners), a meeting deleted, planned or moved in time, a merge, and a sentence only when its
/// speaker label is the owner of an action of its meeting (it decides whether that owner counts).
/// TEMP objects: nothing is written to the database file and no migration is needed; they live as
/// long as the connection. A note saved, a sentence of most meetings, a title changed: none counts.
/// A commit by another process is seen by `data_version` ([`Db::people_generation`]).
pub(super) fn track_people(c: &rusqlite::Connection) -> rusqlite::Result<()> {
    const BUMP: &str = "BEGIN UPDATE steno_people_writes SET n = n + 1; END";
    let owner_of =
        |row: &str| format!("EXISTS (SELECT 1 FROM actions a WHERE a.meeting_id = {row}.meeting_id AND a.owner = {row}.speaker)");
    let mut sql = String::from(
        "CREATE TEMP TABLE IF NOT EXISTS steno_people_writes (n INTEGER NOT NULL);\n\
         INSERT INTO steno_people_writes (n) SELECT 0 WHERE NOT EXISTS (SELECT 1 FROM steno_people_writes);\n",
    );
    let triggers = [
        ("participants_i", "AFTER INSERT ON meeting_participants".to_string()),
        ("participants_u", "AFTER UPDATE ON meeting_participants".into()),
        ("participants_d", "AFTER DELETE ON meeting_participants".into()),
        ("speakers_i", "AFTER INSERT ON speakers".into()),
        ("speakers_u", "AFTER UPDATE ON speakers".into()),
        ("speakers_d", "AFTER DELETE ON speakers".into()),
        ("actions_i", "AFTER INSERT ON actions".into()),
        ("actions_u", "AFTER UPDATE OF owner, meeting_id ON actions".into()),
        ("actions_d", "AFTER DELETE ON actions".into()),
        ("meetings_u", "AFTER UPDATE OF id, status, started_at, deleted_at ON meetings".into()),
        ("meetings_d", "AFTER DELETE ON meetings".into()),
        ("merges_i", "AFTER INSERT ON person_merges".into()),
        ("merges_u", "AFTER UPDATE ON person_merges".into()),
        ("merges_d", "AFTER DELETE ON person_merges".into()),
        ("segments_i", format!("AFTER INSERT ON segments WHEN {}", owner_of("NEW"))),
        ("segments_u", format!("AFTER UPDATE OF speaker, meeting_id ON segments WHEN {} OR {}", owner_of("OLD"), owner_of("NEW"))),
        ("segments_d", format!("AFTER DELETE ON segments WHEN {}", owner_of("OLD"))),
    ];
    for (name, when) in triggers {
        sql.push_str(&format!("CREATE TEMP TRIGGER IF NOT EXISTS steno_people_{name} {when} {BUMP};\n"));
    }
    c.execute_batch(&sql)
}

impl Db {
    /// Moves whenever what the people are read from may have changed: a write [`track_people`]
    /// counts on this connection, or a commit by another process (`data_version`). On a connection
    /// that does not count them (read-only), any write through it moves it (`total_changes`).
    pub(crate) fn people_generation(&self) -> Result<(u64, i64)> {
        self.with(|c| {
            let version: i64 = c.query_row("PRAGMA data_version", [], |r| r.get(0))?;
            let writes = match c.prepare_cached("SELECT n FROM temp.steno_people_writes") {
                Ok(mut st) => st.query_row([], |r| r.get::<_, i64>(0)).map(|n| n.unsigned_abs())?,
                Err(_) => c.total_changes(),
            };
            Ok((writes, version))
        })
    }

    /// The names seen in the meetings that took place, or in the meeting `meeting_id` only, most
    /// recent meeting first.
    pub(crate) fn names_seen(&self, meeting_id: Option<&str>) -> Result<Vec<NameSeen>> {
        self.with(|c| {
            let mut st = c.prepare(NAMES_SEEN)?;
            let rows = st.query_map(params![meeting_id], |r| {
                Ok(NameSeen {
                    meeting_id: r.get(0)?,
                    name: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    role: match r.get::<_, i64>(2)? {
                        0 => Role::Guest,
                        1 => Role::Speaker,
                        _ => Role::Owner,
                    },
                    action_id: r.get(3)?,
                })
            })?;
            rows.collect()
        })
    }

    /// The spellings merged by hand: a name key → the key of the person it belongs to.
    pub(crate) fn person_merges(&self) -> Result<HashMap<String, String>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT name_key, person_key FROM person_merges")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        })
    }

    /// Merges the person `other` into the person `keep` (both keys of people not merged into
    /// anyone): `other` and the spellings merged into it now belong to `keep`.
    pub(crate) fn merge_people(&self, keep: &str, other: &str) -> Result<()> {
        self.tx(|t| {
            t.execute("UPDATE person_merges SET person_key = ?1 WHERE person_key = ?2", params![keep, other])?;
            // `keep` was its own person: it never stays merged into someone else.
            t.execute("DELETE FROM person_merges WHERE name_key = ?1", [keep])?;
            t.execute(
                "INSERT INTO person_merges (name_key, person_key, merged_at) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(name_key) DO UPDATE SET person_key = excluded.person_key, merged_at = excluded.merged_at",
                params![other, keep, now_iso()],
            )?;
            Ok(())
        })
    }

    /// The spelling `name_key` is its own person again. `false` when it was not merged.
    pub(crate) fn separate_person(&self, name_key: &str) -> Result<bool> {
        let n = self.with(|c| c.execute("DELETE FROM person_merges WHERE name_key = ?1", [name_key]))?;
        Ok(n > 0)
    }

    /// The meetings `ids`, most recent first.
    pub(crate) fn meetings_by_ids(&self, ids: &[String]) -> Result<Vec<Meeting>> {
        let ids = serde_json::to_string(ids)?;
        self.with(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {MEETING_COLS} FROM live_meetings WHERE id IN (SELECT value FROM json_each(?1)) \
                 ORDER BY unixepoch(started_at) DESC, id"
            ))?;
            let rows = st.query_map([&ids], meeting_row)?;
            rows.collect()
        })
    }

    /// The open actions among `ids`, with their meeting, most recent meeting first.
    pub(crate) fn open_actions_by_ids(&self, ids: &[i64]) -> Result<Vec<Action>> {
        let ids = serde_json::to_string(ids)?;
        self.with(|c| {
            let rev = notes_rev(c)?;
            let col = action_check_notes_rev_col(c, "a.")?;
            let mut st = c.prepare(&format!(
                "SELECT a.id, a.meeting_id, a.owner, a.text, a.due, a.status, a.check_status, a.check_evidence, a.check_url, a.checked_at, \
                 m.title, m.started_at, s.display_name, {col} \
                 FROM live_actions a JOIN live_meetings m ON m.id = a.meeting_id \
                 LEFT JOIN live_speakers s ON s.meeting_id = a.meeting_id AND s.label = a.owner \
                 WHERE a.id IN (SELECT value FROM json_each(?1)) AND COALESCE(a.status, 'open') = 'open' \
                 ORDER BY unixepoch(m.started_at) DESC, a.id"
            ))?;
            let rows = st.query_map([&ids], |r| {
                let mut a = action_row_at(r, rev, 13)?;
                a.meeting_title = r.get(10)?;
                a.meeting_started_at = r.get(11)?;
                a.owner_display_name = r.get(12)?;
                Ok(a)
            })?;
            rows.collect()
        })
    }

    /// The decisions of the meetings `ids`, most recent meeting first.
    pub(crate) fn decisions_of_meetings(&self, ids: &[String]) -> Result<Vec<Decision>> {
        let ids = serde_json::to_string(ids)?;
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT d.id, d.meeting_id, d.text, m.started_at, d.replaced_in, d.replaced_by, m.title FROM live_decisions d \
                 JOIN live_meetings m ON m.id = d.meeting_id \
                 WHERE m.id IN (SELECT value FROM json_each(?1)) AND COALESCE(d.text, '') <> '' \
                 ORDER BY unixepoch(m.started_at) DESC, d.id",
            )?;
            let rows = st.query_map([&ids], |r| {
                Ok(Decision {
                    id: r.get(0)?,
                    meeting_id: r.get(1)?,
                    text: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    created_at: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    replaced_in: r.get(4)?,
                    replaced_by: r.get::<_, Option<String>>(4)?.and(r.get(5)?),
                    meeting_title: r.get(6)?,
                    source: None,
                })
            })?;
            rows.collect()
        })
    }
}
