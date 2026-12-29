//! The wikilinks left behind by the notes Khairan renamed (`memo_wikilink_renames`, migration 049),
//! until `memo_sync::renames` writes them with the new name or the user says to leave them. A row
//! goes with the name it is about: `index_wikilinks` drops it when the citing note no longer holds
//! that name.

use super::Db;
use super::links::MEMO_CONFIDENTIAL;
use super::memo_sync::{LinkRow, in_scope_args};
use crate::memo_sync::wikilinks::stem_of;
use crate::now_iso;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use std::time::Duration;

/// A wikilink to write again: the note `citer` names the note `memo` by its old name `target`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LeftBehind {
    pub memo: i64,
    pub citer: i64,
    pub target: String,
}

impl Db {
    /// The files of the notes `moved` of `link` are renamed: what was already waiting for one of
    /// them waits again for its title to settle. Each of `meant` is a note and a name that meant it
    /// until then: the notes of the link that hold such a name are kept. A name already waiting for
    /// another note stays that note's, which had it first, as long as a link may mean it.
    pub(crate) fn record_wikilink_renames(&self, link: &LinkRow, moved: &[i64], meant: &[(i64, String)]) -> Result<()> {
        self.tx(|t| {
            let now = now_iso();
            for memo in moved {
                t.prepare_cached("UPDATE memo_wikilink_renames SET renamed_at=?3, asked=0 WHERE memo_id=?1 AND link_id=?2")?
                    .execute(params![memo, link.id, now])?;
            }
            for (memo, target) in meant {
                // A row of another link: the citing note left that link since. The note a row is
                // about may be gone too (in the trash, confidential, elsewhere).
                t.prepare_cached(&format!(
                    "INSERT INTO memo_wikilink_renames (memo_id, citer_id, target, link_id, renamed_at) \
                     SELECT ?1, w.memo_id, w.target, ?2, ?3 FROM memo_wikilinks w JOIN memos c ON c.id = w.memo_id \
                     WHERE w.stem=?4 AND w.target=?5 AND c.deleted_at IS NULL AND {} \
                     ON CONFLICT(citer_id, target) DO UPDATE SET memo_id=excluded.memo_id, link_id=excluded.link_id, \
                     renamed_at=excluded.renamed_at, asked=0 WHERE link_id <> excluded.link_id \
                     OR NOT EXISTS (SELECT 1 FROM memos WHERE id = memo_wikilink_renames.memo_id AND deleted_at IS NULL \
                     AND NOT {MEMO_CONFIDENTIAL} AND {})",
                    in_scope_args("c", 6, 7),
                    in_scope_args("memos", 6, 7)
                ))?
                .execute(params![memo, link.id, now, stem_of(target), target, link.project_id, link.folder_id])?;
            }
            Ok(())
        })
    }

    /// The notes renamed at least `settled` ago whose wikilinks wait to be written, by link. A note
    /// renamed again since waits longer. All of them when `settled` is nothing: the clock of SQLite may be a moment behind the
    /// one that dated them.
    pub(crate) fn settled_renames(&self, settled: Duration) -> Result<Vec<(i64, Vec<i64>)>> {
        let secs = i64::try_from(settled.as_secs()).unwrap_or(i64::MAX);
        let rows: Vec<(i64, i64)> = self.with(|c| {
            c.prepare_cached(
                "SELECT link_id, memo_id FROM memo_wikilink_renames WHERE asked=0 GROUP BY link_id, memo_id \
                 HAVING ?1 = 0 OR max(unixepoch(renamed_at)) <= unixepoch('now') - ?1 ORDER BY link_id, memo_id",
            )?
            .query_map([secs], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
        })?;
        let mut by_link: Vec<(i64, Vec<i64>)> = Vec::new();
        for (link, memo) in rows {
            match by_link.last_mut() {
                Some((l, memos)) if *l == link => memos.push(memo),
                _ => by_link.push((link, vec![memo])),
            }
        }
        Ok(by_link)
    }

    /// The notes of `link` renamed whose wikilinks wait for the user's choice.
    pub(crate) fn asked_renames(&self, link_id: i64) -> Result<Vec<i64>> {
        self.with(|c| {
            c.prepare_cached("SELECT DISTINCT memo_id FROM memo_wikilink_renames WHERE link_id=?1 AND asked=1")?
                .query_map([link_id], |r| r.get(0))?
                .collect()
        })
    }

    /// The wikilinks of `link` still naming one of the notes `memos` by an old name, the last
    /// renamed note first.
    pub(crate) fn wikilinks_left_behind(&self, link: &LinkRow, memos: &[i64]) -> Result<Vec<LeftBehind>> {
        let json = serde_json::to_string(memos)?;
        self.with(|c| {
            c.prepare_cached(&format!(
                "SELECT r.memo_id, r.citer_id, r.target FROM memo_wikilink_renames r JOIN memos c ON c.id = r.citer_id \
                 WHERE r.memo_id IN (SELECT value FROM json_each(?1)) AND r.link_id=?2 AND c.deleted_at IS NULL AND {} \
                 ORDER BY unixepoch(r.renamed_at) DESC, r.memo_id DESC, r.citer_id",
                in_scope_args("c", 3, 4)
            ))?
            .query_map(params![json, link.id, link.project_id, link.folder_id], |r| {
                Ok(LeftBehind { memo: r.get(0)?, citer: r.get(1)?, target: r.get(2)? })
            })?
            .collect()
        })
    }

    /// The wikilinks of `link` left behind by the notes `memos` wait for the user's choice.
    pub(crate) fn ask_wikilink_renames(&self, link_id: i64, memos: &[i64]) -> Result<()> {
        let json = serde_json::to_string(memos)?;
        self.with(|c| {
            c.prepare_cached("UPDATE memo_wikilink_renames SET asked=1 WHERE memo_id IN (SELECT value FROM json_each(?1)) AND link_id=?2")?
                .execute(params![json, link_id])?;
            Ok(())
        })
    }

    /// The wikilinks of `link` left behind by the notes `memos` are written, or are to stay as they
    /// are, but in the citing notes `later`.
    pub(crate) fn forget_wikilink_renames(&self, link_id: i64, memos: &[i64], later: &[i64]) -> Result<()> {
        let (memos, later) = (serde_json::to_string(memos)?, serde_json::to_string(later)?);
        self.with(|c| {
            c.prepare_cached(
                "DELETE FROM memo_wikilink_renames WHERE memo_id IN (SELECT value FROM json_each(?1)) AND link_id=?3 \
                 AND citer_id NOT IN (SELECT value FROM json_each(?2))",
            )?
            .execute(params![memos, later, link_id])?;
            Ok(())
        })
    }

    /// Those of the notes `ids` saved less than `since` ago: someone may be typing in them. A date
    /// still to come (a file's, or a clock put back) says nothing of the kind, but for the next second: the clock of SQLite may
    /// be a moment behind the one that dated them. None when `since` is nothing.
    pub(crate) fn memos_saved_within(&self, ids: &[i64], since: Duration) -> Result<Vec<i64>> {
        let json = serde_json::to_string(ids)?;
        let secs = i64::try_from(since.as_secs()).unwrap_or(i64::MAX);
        self.with(|c| {
            c.prepare_cached(
                "SELECT id FROM memos WHERE ?2 > 0 AND id IN (SELECT value FROM json_each(?1)) \
                 AND unixepoch(updated_at) > unixepoch('now') - ?2 AND unixepoch(updated_at) <= unixepoch('now') + 1",
            )?
            .query_map(params![json, secs], |r| r.get(0))?
            .collect()
        })
    }

    /// Whether a wikilink of `link` may still mean the note `id`, and what the lists call it.
    pub(crate) fn nameable_title(&self, link: &LinkRow, id: i64) -> Result<Option<String>> {
        self.with(|c| {
            c.prepare_cached(&format!(
                "SELECT CASE WHEN trim(title) <> '' THEN title ELSE first_line END FROM memos WHERE id=?1 AND deleted_at IS NULL \
                 AND NOT {MEMO_CONFIDENTIAL} AND {}",
                in_scope_args("memos", 2, 3)
            ))?
            .query_row(params![id, link.project_id, link.folder_id], |r| r.get(0))
            .optional()
        })
    }
}
