//! The wikilinks a note's body holds (`memo_wikilinks`, migration 048), kept with every body write
//! next to `memo_links`, and what the resolution of their names reads (`memo_sync::wikilinks`).
//!
//! They are not references: they never carry confidentiality ([`super::links::spread`] does not
//! read them). A name typed in a file says nothing the file did not already hold, and it never
//! means a confidential note.

use super::Db;
use super::links::{MEMO_CONFIDENTIAL, REINDEX_BATCH_TIME, REINDEX_PAUSE};
use super::memo_sync::{LinkRow, in_scope_args};
use crate::inbound::links::wikilinks;
use crate::memo_sync::format::name_key;
use crate::memo_sync::wikilinks::stem_of;
use anyhow::Result;
use rusqlite::{Transaction, params};
use std::collections::{HashMap, HashSet};

/// The `runtime` key that says the notes written before migration 048 have their rows.
const INDEXED_KEY: &str = "memo_wikilinks_indexed";

/// Most notes one transaction of [`Db::index_bodies_once`] goes through; it also stops after
/// [`REINDEX_BATCH_TIME`].
const INDEX_BATCH: usize = 200;

/// Brings the rows of the note `memo_id` in line with `body`: one per distinct name, a row that did
/// not change left alone.
pub(super) fn index_wikilinks(t: &Transaction<'_>, memo_id: i64, body: &str) -> rusqlite::Result<()> {
    let mut want: HashMap<String, &str> = HashMap::new();
    for w in wikilinks(body) {
        want.entry(name_key(&w.name)).or_insert(&body[w.span.start + 2..w.span.end - 2]);
    }
    let have: HashMap<String, String> = t
        .prepare_cached("SELECT target, typed FROM memo_wikilinks WHERE memo_id=?1")?
        .query_map([memo_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for target in have.keys().filter(|k| !want.contains_key(*k)) {
        t.prepare_cached("DELETE FROM memo_wikilinks WHERE memo_id=?1 AND target=?2")?.execute(params![memo_id, target])?;
        // A rename has nothing to write any more for a name that is gone, even if it is typed again.
        t.prepare_cached("DELETE FROM memo_wikilink_renames WHERE citer_id=?1 AND target=?2")?.execute(params![memo_id, target])?;
    }
    for (target, typed) in want {
        if have.get(&target).map(String::as_str) != Some(typed) {
            t.prepare_cached("INSERT OR REPLACE INTO memo_wikilinks (memo_id, target, stem, typed) VALUES (?1,?2,?3,?4)")?
                .execute(params![memo_id, target, stem_of(&target), typed])?;
        }
    }
    Ok(())
}

impl Db {
    /// Indexes the wikilinks of the notes written before migration 048 ([`Db::index_bodies_once`]).
    pub(crate) fn index_wikilinks_once(&self) -> Result<()> {
        self.index_bodies_once(INDEXED_KEY, "[[", index_wikilinks)
    }

    /// Runs `index` over the notes whose body holds `needle`, unless the `runtime` marker `key`
    /// says it was done. Only [`Db::open`] runs it, in short write transactions; the other bodies
    /// are left out by the database. Each body is read again in its transaction, so a note saved
    /// meanwhile keeps its own rows. Stopped halfway, it starts again at the next opening.
    pub(super) fn index_bodies_once(
        &self,
        key: &str,
        needle: &str,
        index: fn(&Transaction<'_>, i64, &str) -> rusqlite::Result<()>,
    ) -> Result<()> {
        if self.get_runtime(key)?.is_some() {
            return Ok(());
        }
        let ids: Vec<i64> = self.with(|c| {
            c.prepare("SELECT memo_id FROM memo_bodies WHERE instr(body, ?1) > 0 ORDER BY memo_id")?
                .query_map([needle], |r| r.get(0))?
                .collect()
        })?;
        let mut rest = ids.as_slice();
        while !rest.is_empty() {
            let done = self.tx(|t| {
                let mut read = t.prepare_cached("SELECT body FROM memo_bodies WHERE memo_id=?1")?;
                let started = std::time::Instant::now();
                let mut done = 0;
                for &id in rest.iter().take(INDEX_BATCH) {
                    let body: Option<String> = read.query_map([id], |r| r.get(0))?.next().transpose()?;
                    if let Some(body) = body {
                        index(t, id, &body)?;
                    }
                    done += 1;
                    if started.elapsed() >= REINDEX_BATCH_TIME {
                        break;
                    }
                }
                Ok(done)
            })?;
            rest = &rest[done..];
            if !rest.is_empty() {
                // Another process waiting to write gets the lock in between (#1147).
                std::thread::sleep(REINDEX_PAUSE);
            }
        }
        self.set_runtime(key, "1")
    }

    /// The files of the link `link_id`: the note of each, and its path in the folder. Notes that
    /// may no longer be meant are still among them until the next pass ([`Db::nameable_memos`]).
    pub(crate) fn synced_paths(&self, link_id: i64) -> Result<Vec<(i64, String)>> {
        self.with(|c| {
            c.prepare_cached("SELECT memo_id, rel_path FROM memo_sync_files WHERE link_id=?1 AND rel_path IS NOT NULL")?
                .query_map([link_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
    }

    /// Those of the notes `ids` a wikilink of the link's notes may mean now: in its scope, neither
    /// confidential (their own flag or their project's) nor in the trash.
    pub(crate) fn nameable_memos(&self, link: &LinkRow, ids: &[i64]) -> Result<HashSet<i64>> {
        let json = serde_json::to_string(ids)?;
        self.with(|c| {
            c.prepare_cached(&format!(
                "SELECT id FROM memos WHERE id IN (SELECT value FROM json_each(?1)) AND deleted_at IS NULL \
                 AND NOT {MEMO_CONFIDENTIAL} AND {}",
                in_scope_args("memos", 2, 3)
            ))?
            .query_map(params![json, link.project_id, link.folder_id], |r| r.get(0))?
            .collect()
        })
    }

    /// The distinct names the notes' wikilinks give to a file named `stem` ([`stem_of`]).
    pub(crate) fn wikilink_targets(&self, stem: &str) -> Result<Vec<String>> {
        self.with(|c| {
            c.prepare_cached("SELECT DISTINCT target FROM memo_wikilinks WHERE stem=?1")?.query_map([stem], |r| r.get(0))?.collect()
        })
    }
}
