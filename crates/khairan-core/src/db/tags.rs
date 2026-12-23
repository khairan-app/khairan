//! Tags on meetings (issue #1034): free labels the user types, a filter of the lists, the search
//! and `steno mcp`. The tags given here are already cleaned (`inbound::tags`).

use super::Db;
use crate::inbound::tags::{self, MAX_MEETING_TAGS};
use crate::model::TagCount;
use crate::now_iso;
use anyhow::{Result, bail};
use rusqlite::{Connection, OptionalExtension, ToSql, params};

/// The tags of the meeting `m.id` as one text, separated by `char(31)`
/// (a tag holds no control character): a column of a query on `meetings m`, read by [`split`].
pub(super) const TAGS_OF_M: &str = "(SELECT group_concat(tag, char(31)) FROM live_meeting_tags WHERE meeting_id = m.id)";

/// [`TAGS_OF_M`] for the memo `m.id`: a column of a query on `memos m`, read by [`split`].
pub(super) const TAGS_OF_MEMO: &str = "(SELECT group_concat(tag, char(31)) FROM memo_tags WHERE memo_id = m.id)";

/// The condition "the meeting `m.id` has the tag whose key is parameter `?{n}`".
pub(super) fn has_tag(n: usize) -> String {
    format!("EXISTS (SELECT 1 FROM live_meeting_tags g WHERE g.meeting_id = m.id AND g.tag_key = ?{n})")
}

/// Tags in reading order: case, accents and punctuation aside (« à relire » before « budget »),
/// then by their key.
fn sort(tags: &mut [String]) {
    tags.sort_by_cached_key(|t| (crate::text::normalize(t), tags::key(t)));
}

/// The tags of a [`TAGS_OF_M`] or [`TAGS_OF_MEMO`] column, in reading order.
pub(super) fn split(joined: Option<String>) -> Vec<String> {
    let mut list: Vec<String> = joined.map(|s| s.split('\u{1f}').map(String::from).collect()).unwrap_or_default();
    sort(&mut list);
    list
}

/// The meeting's tags, in reading order.
pub(super) fn meeting_tags(c: &Connection, meeting_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare("SELECT tag FROM live_meeting_tags WHERE meeting_id=?1")?;
    let rows = st.query_map([meeting_id], |r| r.get(0))?;
    let mut list = rows.collect::<rusqlite::Result<Vec<String>>>()?;
    sort(&mut list);
    Ok(list)
}

/// The spelling a tag already has on a public meeting, else a public memo, so that one tag reads
/// the same everywhere. Never a confidential one's: its case would show elsewhere (a confidential
/// meeting or note keeps the spelling typed on it, and gives it to nothing).
fn spelling(c: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    let public_meeting =
        "m.confidential=0 AND (m.project_id IS NULL OR EXISTS (SELECT 1 FROM projects p WHERE p.id = m.project_id AND p.confidential=0))";
    let queries = [
        format!(
            "SELECT t.tag FROM live_meeting_tags t JOIN live_meetings m ON m.id = t.meeting_id WHERE t.tag_key=?1 AND {public_meeting} LIMIT 1"
        ),
        format!(
            "SELECT t.tag FROM memo_tags t JOIN memos m ON m.id = t.memo_id WHERE t.tag_key=?1 AND m.deleted_at IS NULL AND {} LIMIT 1",
            super::memos::PUBLIC_MEMO
        ),
    ];
    for sql in &queries {
        let found: Option<String> = c.query_row(sql, [key], |r| r.get(0)).optional()?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// Where the tags of one kind of owner live: the table and its column naming the owner.
struct TagTable {
    table: &'static str,
    owner: &'static str,
    /// The owner is a memo, not a meeting (the message of « trop d'étiquettes »).
    memo: bool,
}

const MEETING_TAGS: TagTable = TagTable { table: "meeting_tags", owner: "meeting_id", memo: false };
const MEMO_TAGS: TagTable = TagTable { table: "memo_tags", owner: "memo_id", memo: true };

/// Adds `tags` (cleaned) to the owner, those it has (whatever their case) left as they are. A
/// tag already used elsewhere (meeting or memo) takes the spelling it has there, so that one tag
/// reads the same everywhere. Past [`MAX_MEETING_TAGS`] tags on the owner: with `strict` (the
/// user's own action) the whole change is refused, otherwise (a `.steno` file) the rest is left
/// out. Returns whether a tag was added.
fn add_tags_to(c: &Connection, t: &TagTable, id: &dyn ToSql, tags: &[String], strict: bool) -> Result<bool> {
    let TagTable { table, owner, memo } = t;
    let count: i64 = c.query_row(&format!("SELECT COUNT(*) FROM {table} WHERE {owner}=?1"), [id], |r| r.get(0))?;
    let mut count = usize::try_from(count)?;
    let mut added = false;
    for tag in tags {
        let key = tags::key(tag);
        let has: bool =
            c.query_row(&format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE {owner}=?1 AND tag_key=?2)"), params![id, key], |r| r.get(0))?;
        if has {
            continue;
        }
        if count >= MAX_MEETING_TAGS {
            if strict {
                if *memo {
                    bail!("trop d'étiquettes sur une note (plus de {MAX_MEETING_TAGS})");
                }
                bail!("trop d'étiquettes sur une réunion (plus de {MAX_MEETING_TAGS})");
            }
            break;
        }
        let spelled = spelling(c, &key)?;
        c.execute(
            &format!("INSERT INTO {table} ({owner}, tag, tag_key) VALUES (?1,?2,?3)"),
            params![id, spelled.as_deref().unwrap_or(tag), key],
        )?;
        count += 1;
        added = true;
    }
    Ok(added)
}

/// [`add_tags_to`] for a meeting.
pub(super) fn add_tags(c: &Connection, meeting_id: &str, tags: &[String], strict: bool) -> Result<bool> {
    add_tags_to(c, &MEETING_TAGS, &meeting_id, tags, strict)
}

/// [`add_tags_to`] for a memo.
pub(super) fn add_memo_tags(c: &Connection, memo_id: i64, tags: &[String], strict: bool) -> Result<bool> {
    add_tags_to(c, &MEMO_TAGS, &memo_id, tags, strict)
}

/// The memo's tags, in reading order.
pub(super) fn memo_tags(c: &Connection, memo_id: i64) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare("SELECT tag FROM memo_tags WHERE memo_id=?1")?;
    let rows = st.query_map([memo_id], |r| r.get(0))?;
    let mut list = rows.collect::<rusqlite::Result<Vec<String>>>()?;
    sort(&mut list);
    Ok(list)
}

/// The condition "the memo `m.id` has the tag whose key is parameter `?{n}`".
pub(super) fn memo_has_tag(n: usize) -> String {
    format!("EXISTS (SELECT 1 FROM memo_tags g WHERE g.memo_id = m.id AND g.tag_key = ?{n})")
}

/// Removes the tags whose key is one of `keys` from the meeting. Returns whether one was removed.
fn remove_tags(c: &Connection, meeting_id: &str, keys: &[String]) -> Result<bool> {
    let mut removed = false;
    for key in keys {
        removed |= c.execute("DELETE FROM meeting_tags WHERE meeting_id=?1 AND tag_key=?2", params![meeting_id, key])? > 0;
    }
    Ok(removed)
}

impl Db {
    /// The meeting's tags, in reading order (case, accents and punctuation aside).
    pub fn meeting_tags(&self, meeting_id: &str) -> Result<Vec<String>> {
        self.with(|c| meeting_tags(c, meeting_id))
    }

    /// Gives the meeting exactly these tags (cleaned, without repeats), and returns them as saved
    /// (a tag already used elsewhere takes its spelling there).
    ///
    /// # Errors
    ///
    /// Refused for an unknown meeting and past [`MAX_MEETING_TAGS`] tags.
    pub(crate) fn set_meeting_tags(&self, meeting_id: &str, tags: &[String]) -> Result<Vec<String>> {
        self.try_tx(|t| {
            if t.query_row("SELECT 1 FROM live_meetings WHERE id=?1", [meeting_id], |_| Ok(())).optional()?.is_none() {
                bail!("réunion introuvable");
            }
            t.execute("DELETE FROM meeting_tags WHERE meeting_id=?1", [meeting_id])?;
            add_tags(t, meeting_id, tags, true)?;
            Ok(meeting_tags(t, meeting_id)?)
        })
    }

    /// Gives the memo exactly these tags (cleaned, without repeats), and returns them as saved
    /// (a tag already used elsewhere takes its spelling there).
    ///
    /// # Errors
    ///
    /// Refused for an unknown memo (« note introuvable ») and past [`MAX_MEETING_TAGS`] tags. Moves the
    /// memo's `updated_at` and raises its revision.
    pub(crate) fn set_memo_tags(&self, memo_id: i64, tags: &[String]) -> Result<Vec<String>> {
        self.try_tx(|t| {
            if t.query_row("SELECT 1 FROM memos WHERE id=?1 AND deleted_at IS NULL", [memo_id], |_| Ok(())).optional()?.is_none() {
                bail!("note introuvable");
            }
            t.execute("DELETE FROM memo_tags WHERE memo_id=?1", [memo_id])?;
            add_tags_to(t, &MEMO_TAGS, &memo_id, tags, true)?;
            t.execute("UPDATE memos SET updated_at=?2, revision=revision+1 WHERE id=?1", params![memo_id, now_iso()])?;
            Ok(memo_tags(t, memo_id)?)
        })
    }

    /// Adds `add` to each meeting of `ids` and removes `remove` from it (tags cleaned; a tag in
    /// both is removed). Unknown meetings are left out. Returns the meetings whose tags changed.
    ///
    /// # Errors
    ///
    /// Refused as a whole, nothing changed, when a meeting would have more than
    /// [`MAX_MEETING_TAGS`] tags.
    pub(crate) fn tag_meetings(&self, ids: &[String], add: &[String], remove: &[String]) -> Result<Vec<String>> {
        let keys: Vec<String> = remove.iter().map(|t| tags::key(t)).collect();
        let add: Vec<String> = add.iter().filter(|t| !keys.contains(&tags::key(t))).cloned().collect();
        self.try_tx(|t| {
            let mut changed = vec![];
            for id in ids {
                if t.query_row("SELECT 1 FROM live_meetings WHERE id=?1", [id], |_| Ok(())).optional()?.is_none() {
                    continue;
                }
                let removed = remove_tags(t, id, &keys)?;
                if add_tags(t, id, &add, true)? || removed {
                    changed.push(id.clone());
                }
            }
            Ok(changed)
        })
    }

    /// The tags used on meetings and memos, each with its numbers of meetings and of memos, in
    /// reading order. `include_confidential`: the user's own lists; `false` counts only what is
    /// not confidential, and leaves out a tag only confidential items have.
    pub fn list_tags(&self, include_confidential: bool) -> Result<Vec<TagCount>> {
        self.with(|c| {
            let not_deleted = super::memos::not_deleted_m(c)?;
            let mut st = c.prepare(&format!(
                "SELECT MIN(tag), SUM(is_meeting), SUM(1 - is_meeting) FROM ( \
                   SELECT g.tag_key, g.tag, 1 AS is_meeting FROM live_meeting_tags g JOIN live_meetings m ON m.id = g.meeting_id \
                     WHERE (?1 OR m.confidential = 0) \
                   UNION ALL \
                   SELECT g.tag_key, g.tag, 0 FROM memo_tags g JOIN memos m ON m.id = g.memo_id \
                     WHERE (?1 OR m.confidential = 0){not_deleted}) \
                 GROUP BY tag_key"
            ))?;
            let rows = st.query_map([include_confidential], |r| Ok(TagCount { tag: r.get(0)?, meetings: r.get(1)?, memos: r.get(2)? }))?;
            let mut list = rows.collect::<rusqlite::Result<Vec<TagCount>>>()?;
            list.sort_by_cached_key(|t| (crate::text::normalize(&t.tag), tags::key(&t.tag)));
            Ok(list)
        })
    }
}
