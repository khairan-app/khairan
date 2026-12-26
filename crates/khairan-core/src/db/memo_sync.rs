//! Notes kept in step with a folder on disk (migration 047): the links (`memo_sync_links`), one
//! row per synced note (`memo_sync_files`), the notes' stable ids (`memos.uid`), and the writes
//! the sync makes to notes, each in one short transaction with the note's sync row.
//!
//! Nothing here reads or writes a file: the sync (`crate::memo_sync`) reads the database, then
//! the disk with no connection held, then writes back here.

use super::Db;
use super::links::MEMO_CONFIDENTIAL;
use super::memos::{ImportedMemo, MemoChange, MemoWrite, insert_imported_in, memo_summary_in, update_memo_in};
use super::privacy::Withdrawn;
use crate::device_sync::stamp::Stamp;
use crate::model::{MemoFolder, MemoSummary, MemoSyncFileError, MemoSyncState};
use crate::now_iso;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::collections::HashMap;

/// Most file errors kept on a link (`memo_sync_links.file_errors`).
pub(crate) const MAX_FILE_ERRORS: usize = 20;

/// A link between a project root or a note folder and a folder on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkRow {
    pub id: i64,
    pub project_id: Option<i64>,
    pub folder_id: Option<i64>,
    /// Canonical absolute path.
    pub dir: String,
    pub state: MemoSyncState,
    pub pending_deletions: i64,
    pub last_sync_at: Option<String>,
    pub last_error: Option<String>,
    pub file_errors: Vec<MemoSyncFileError>,
    /// The user has just had this device take the folder from another one, which wrote its files: until a pass of it ends.
    pub taken: bool,
}

/// What a synced note and its file held at the last sync.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct SyncRow {
    pub memo_id: i64,
    pub link_id: i64,
    /// POSIX, relative to the link's folder; `None`: no file (a confidential note withheld).
    pub rel_path: Option<String>,
    pub disk_sha256: Option<String>,
    pub disk_size: Option<i64>,
    pub disk_mtime_ns: Option<i64>,
    /// SHA-256 of the file rendered for the note at the last sync.
    pub note_sha256: Option<String>,
    pub synced_revision: i64,
    pub synced_title: String,
    /// The file had a `title:` key: it is written again.
    pub title_key: bool,
    /// Front-matter lines Khairan does not own, verbatim.
    pub extra_front_matter: String,
    /// The `steno:` addresses of the body last written.
    pub refs: Vec<String>,
    /// Set on a conflict copy.
    pub conflict_at: Option<String>,
    /// When Khairan gave the file its present name (Unix seconds); `None` for one that came from
    /// the disk (`memo_sync::renames`).
    pub named_at: Option<i64>,
}

/// A synced file as its row knows it: its path, size and modification time at the last sync.
pub(crate) type FileStat = (String, Option<i64>, Option<i64>);

/// A synced note found by its stable id ([`Db::sync_rows_by_uid`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UidRow {
    pub uid: String,
    pub memo: i64,
    pub link: i64,
    /// The revision it was synced at.
    pub synced_revision: i64,
    /// In the trash.
    pub deleted: bool,
    /// Its file, relative to its link's folder `dir`.
    pub rel_path: Option<String>,
    pub dir: String,
}

/// A note that a file of a link's folder names, and that is not in its scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stray {
    /// It is somewhere else in Khairan, in the trash or not.
    Here(i64),
    /// One of the user's devices deleted it for good.
    Gone { at: Stamp, was_secret: bool },
}

/// A note of a link's scope, as the sync reads it: never its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopeNote {
    pub id: i64,
    pub uid: Option<String>,
    pub revision: i64,
    pub title: String,
    /// Its title, else its first line: what names its file.
    pub display_title: String,
    pub folder_id: Option<i64>,
    /// Confidential: its own flag or its project's. It was, of one that is `gone`.
    pub secret: bool,
    /// In the trash.
    pub deleted: bool,
    /// Deleted for good by another device: its file alone is left. `deleted` too.
    pub gone: bool,
    pub updated_at: String,
}

const LINK_COLS: &str = "id, project_id, folder_id, dir, state, pending_deletions, last_sync_at, last_error, file_errors, \
     copies_there IS NOT NULL";

fn link_row(r: &Row<'_>) -> rusqlite::Result<LinkRow> {
    let state: String = r.get(4)?;
    let errors: String = r.get(8)?;
    Ok(LinkRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        folder_id: r.get(2)?,
        dir: r.get(3)?,
        state: MemoSyncState::parse(&state),
        pending_deletions: r.get(5)?,
        last_sync_at: r.get(6)?,
        last_error: r.get(7)?,
        file_errors: serde_json::from_str(&errors).unwrap_or_default(),
        taken: r.get(9)?,
    })
}

const ROW_COLS: &str = "memo_id, link_id, rel_path, disk_sha256, disk_size, disk_mtime_ns, note_sha256, synced_revision, \
     synced_title, title_key, extra_front_matter, refs, conflict_at, named_at";

fn sync_row(r: &Row<'_>) -> rusqlite::Result<SyncRow> {
    let refs: String = r.get(11)?;
    Ok(SyncRow {
        memo_id: r.get(0)?,
        link_id: r.get(1)?,
        rel_path: r.get(2)?,
        disk_sha256: r.get(3)?,
        disk_size: r.get(4)?,
        disk_mtime_ns: r.get(5)?,
        note_sha256: r.get(6)?,
        synced_revision: r.get(7)?,
        synced_title: r.get(8)?,
        title_key: r.get(9)?,
        extra_front_matter: r.get(10)?,
        refs: serde_json::from_str(&refs).unwrap_or_default(),
        conflict_at: r.get(12)?,
        named_at: r.get(13)?,
    })
}

/// The condition "the note `memos` is in the link's scope", with the link's project as `?1` and its
/// folder as `?2` (one of them `NULL`).
fn in_scope(alias: &str) -> String {
    in_scope_args(alias, 1, 2)
}

/// [`in_scope`] with the project and the folder as the parameters `project` and `folder`.
pub(super) fn in_scope_args(alias: &str, project: usize, folder: usize) -> String {
    format!(
        "((?{project} IS NOT NULL AND {alias}.project_id = ?{project}) \
          OR (?{folder} IS NOT NULL AND {alias}.folder_id IN ({})))",
        super::memo_folders::subtree_sql(folder)
    )
}

/// A note made from a file of a linked folder, its id `uid`, and its sync row: the note's id and
/// revision.
fn insert_synced_in(t: &rusqlite::Transaction<'_>, m: &ImportedMemo<'_>, uid: &str, row: &SyncRow) -> Result<(i64, i64, Withdrawn)> {
    // Deleted by another device while its file was changed: the same note, under the number it had.
    let had = t.prepare_cached("DELETE FROM memo_sync_gone WHERE uid=?1 RETURNING memo_id")?.query_row([uid], |r| r.get(0)).optional()?;
    let (id, withdrawn) = insert_imported_in(t, m, had)?;
    t.execute("UPDATE memos SET uid=?2 WHERE id=?1", params![id, uid])?;
    let revision: i64 = t.query_row("SELECT revision FROM memos WHERE id=?1", [id], |r| r.get(0))?;
    upsert(t, &SyncRow { memo_id: id, synced_revision: revision, ..row.clone() })?;
    Ok((id, revision, withdrawn))
}

fn upsert(c: &Connection, row: &SyncRow) -> rusqlite::Result<()> {
    c.prepare_cached(&format!(
        "INSERT OR REPLACE INTO memo_sync_files ({ROW_COLS}, synced_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)"
    ))?
    .execute(params![
        row.memo_id,
        row.link_id,
        row.rel_path,
        row.disk_sha256,
        row.disk_size,
        row.disk_mtime_ns,
        row.note_sha256,
        row.synced_revision,
        row.synced_title,
        row.title_key,
        row.extra_front_matter,
        serde_json::to_string(&row.refs).unwrap_or_else(|_| "[]".into()),
        row.conflict_at,
        row.named_at,
        now_iso(),
    ])?;
    Ok(())
}

/// The note `id` is about to be deleted because another device deleted it: what is known of its file is kept
/// for the link's next pass. `was_secret`: it was confidential there, whether or not this device heard of it.
pub(super) fn keep_file_of(c: &Connection, id: i64, was_secret: bool) -> rusqlite::Result<()> {
    let read = format!("SELECT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1");
    let was_secret = was_secret || c.prepare_cached(&read)?.query_row([id], |r| r.get(0)).optional()?.unwrap_or(false);
    c.prepare_cached(&format!(
        "INSERT OR REPLACE INTO memo_sync_gone (uid, {ROW_COLS}, synced_at, secret) \
         SELECT (SELECT uid FROM memos WHERE id=?1), {ROW_COLS}, synced_at, ?2 FROM memo_sync_files WHERE memo_id=?1 AND rel_path IS NOT NULL"
    ))?
    .execute(params![id, was_secret])?;
    if was_secret {
        c.prepare_cached("UPDATE memo_sync_attachments SET secret=1 WHERE memo_id=?1")?.execute([id])?;
    }
    Ok(())
}

/// The note named `uid` is here again, as `id`: the file it had, if another device's deletion left one, is its
/// own again, and is to be written.
pub(super) fn give_file_back(c: &Connection, id: i64, uid: &str) -> rusqlite::Result<()> {
    let cols = ROW_COLS.trim_start_matches("memo_id, ");
    let none_synced = cols.replace("synced_revision", "0");
    let given = c
        .prepare_cached(&format!(
            "INSERT OR REPLACE INTO memo_sync_files (memo_id, {cols}, synced_at) \
             SELECT ?1, {none_synced}, synced_at FROM memo_sync_gone WHERE uid=?2"
        ))?
        .execute(params![id, uid])?;
    if given > 0 {
        c.prepare_cached("DELETE FROM memo_sync_gone WHERE uid=?1")?.execute([uid])?;
    }
    Ok(())
}

/// [`Db::sync_scope_taken`].
pub(super) fn scope_taken(c: &Connection, project: Option<i64>, folder: Option<i64>) -> rusqlite::Result<bool> {
    if let Some(f) = folder {
        return c
            .prepare_cached(
                "WITH RECURSIVE up(id) AS ( \
                   SELECT ?1 UNION ALL SELECT f.parent_id FROM memo_folders f JOIN up ON f.id = up.id WHERE f.parent_id IS NOT NULL), \
                 down(id) AS (SELECT ?1 UNION ALL SELECT f.id FROM memo_folders f JOIN down ON f.parent_id = down.id) \
                 SELECT EXISTS (SELECT 1 FROM memo_sync_links l WHERE l.folder_id IN (SELECT id FROM up) \
                   OR l.folder_id IN (SELECT id FROM down) \
                   OR l.project_id = (SELECT project_id FROM memo_folders WHERE id = ?1))",
            )?
            .query_row([f], |r| r.get(0));
    }
    c.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM memo_sync_links l LEFT JOIN memo_folders f ON f.id = l.folder_id \
         WHERE l.project_id = ?1 OR f.project_id = ?1)",
    )?
    .query_row([project], |r| r.get(0))
}

impl Db {
    /// Links `dir` to a project root or a note folder (exactly one of them), state `syncing`.
    ///
    /// # Errors
    ///
    /// Both or neither of `project` and `folder` (the table's `CHECK`), a folder already linked,
    /// a project or a note folder already linked.
    pub(crate) fn insert_sync_link(&self, dir: &str, project: Option<i64>, folder: Option<i64>) -> Result<i64> {
        self.with(|c| {
            c.execute(
                "INSERT INTO memo_sync_links (project_id, folder_id, dir, state, created_at) VALUES (?1, ?2, ?3, 'syncing', ?4)",
                params![project, folder, dir, now_iso()],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    /// Drops a link and its rows; the notes stay. Whether it existed.
    pub(crate) fn delete_sync_link(&self, id: i64) -> Result<bool> {
        self.with(|c| Ok(c.execute("DELETE FROM memo_sync_links WHERE id=?1", [id])? > 0))
    }

    /// Every link, oldest first.
    pub(crate) fn sync_links(&self) -> Result<Vec<LinkRow>> {
        self.with(|c| {
            let mut st = c.prepare_cached(&format!("SELECT {LINK_COLS} FROM memo_sync_links ORDER BY id"))?;
            let rows = st.query_map([], link_row)?;
            rows.collect()
        })
    }

    /// The link `id`, if it exists.
    pub(crate) fn sync_link(&self, id: i64) -> Result<Option<LinkRow>> {
        self.with(|c| {
            c.prepare_cached(&format!("SELECT {LINK_COLS} FROM memo_sync_links WHERE id=?1"))?.query_row([id], link_row).optional()
        })
    }

    /// Sets a link's state, its count of files waiting for the user, its error and the file errors
    /// of its last pass (at most [`MAX_FILE_ERRORS`]).
    pub(crate) fn set_sync_link_state(
        &self,
        id: i64,
        state: MemoSyncState,
        pending_deletions: i64,
        last_error: Option<&str>,
        file_errors: &[MemoSyncFileError],
    ) -> Result<()> {
        let errors = &file_errors[..file_errors.len().min(MAX_FILE_ERRORS)];
        let errors = serde_json::to_string(errors)?;
        self.with(|c| {
            c.prepare_cached("UPDATE memo_sync_links SET state=?2, pending_deletions=?3, last_error=?4, file_errors=?5 WHERE id=?1")?
                .execute(params![id, state.as_str(), pending_deletions, last_error, errors])?;
            Ok(())
        })
    }

    /// Records that a pass of the link ended at `at`: it knows all the copies that are there.
    pub(crate) fn mark_link_synced(&self, id: i64, at: &str) -> Result<()> {
        self.with(|c| {
            c.prepare_cached("UPDATE memo_sync_links SET last_sync_at=?2, copies_there=NULL WHERE id=?1")?.execute(params![id, at])?;
            Ok(())
        })
    }

    /// The link's scope in one read: its notes (trashed ones included, and those another device deleted whose
    /// file is left), its rows (notes that left the scope included) and its folders (for a folder link: that
    /// folder and its sub-folders).
    pub(crate) fn sync_scope(&self, link: &LinkRow) -> Result<(Vec<ScopeNote>, Vec<SyncRow>, Vec<MemoFolder>)> {
        self.scope_where(link, None)
    }

    /// [`Db::sync_scope`], with the notes and the rows of `memos` only (every folder).
    pub(crate) fn sync_scope_of(&self, link: &LinkRow, memos: &[i64]) -> Result<(Vec<ScopeNote>, Vec<SyncRow>, Vec<MemoFolder>)> {
        self.scope_where(link, Some(memos))
    }

    fn scope_where(&self, link: &LinkRow, memos: Option<&[i64]>) -> Result<(Vec<ScopeNote>, Vec<SyncRow>, Vec<MemoFolder>)> {
        // Each condition takes its parameter, so that the statements are bound alike with or without it.
        let (note_is, gone_is, json) = match memos {
            Some(ids) => {
                ("id IN (SELECT value FROM json_each(?4))", "memo_id IN (SELECT value FROM json_each(?2))", serde_json::to_string(ids)?)
            }
            None => ("?4 = ''", "?2 = ''", String::new()),
        };
        self.with(|c| {
            let args = params![link.project_id, link.folder_id];
            let notes = {
                let mut st = c.prepare_cached(&format!(
                    "SELECT id, uid, revision, title, CASE WHEN trim(title) <> '' THEN title ELSE first_line END, \
                     folder_id, {MEMO_CONFIDENTIAL}, deleted_at IS NOT NULL, updated_at, 0 FROM memos WHERE {} AND {note_is} \
                     UNION ALL SELECT memo_id, uid, synced_revision, synced_title, synced_title, NULL, secret, 1, synced_at, 1 \
                     FROM memo_sync_gone WHERE link_id=?3 AND {} ORDER BY 1",
                    in_scope("memos"),
                    gone_is.replace("?2", "?4")
                ))?;
                let rows = st.query_map(params![link.project_id, link.folder_id, link.id, json], |r| {
                    Ok(ScopeNote {
                        id: r.get(0)?,
                        uid: r.get(1)?,
                        revision: r.get(2)?,
                        title: r.get(3)?,
                        display_title: r.get(4)?,
                        folder_id: r.get(5)?,
                        secret: r.get(6)?,
                        deleted: r.get(7)?,
                        updated_at: r.get(8)?,
                        gone: r.get(9)?,
                    })
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let rows = {
                let mut st = c.prepare_cached(&format!(
                    "SELECT {ROW_COLS} FROM memo_sync_files WHERE +link_id=?1 AND {gone_is} \
                     UNION ALL SELECT {ROW_COLS} FROM memo_sync_gone WHERE +link_id=?1 AND {gone_is} ORDER BY 1"
                ))?;
                let rows = st.query_map(params![link.id, json], sync_row)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let folders = {
                let mut st = c.prepare_cached(&format!(
                    "SELECT id, parent_id, project_id, name, position, created_at FROM memo_folders f \
                     WHERE (?1 IS NOT NULL AND f.project_id = ?1) OR (?2 IS NOT NULL AND f.id IN ({})) ORDER BY position, id",
                    super::memo_folders::subtree_sql(2)
                ))?;
                let rows = st.query_map(args, |r| {
                    Ok(MemoFolder {
                        id: r.get(0)?,
                        parent_id: r.get(1)?,
                        project_id: r.get(2)?,
                        name: r.get(3)?,
                        position: r.get(4)?,
                        created_at: r.get(5)?,
                        notes: 0,
                        total: 0,
                    })
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            Ok((notes, rows, folders))
        })
    }

    /// The paths the link's rows have directly in the folder `dir` of the disk (`""`: its root).
    pub(crate) fn sync_paths_in(&self, link_id: i64, dir: &str) -> Result<Vec<String>> {
        // Everything under `dir/` sorts between it and `dir0` (`0` follows `/`), which the index on the paths finds.
        let (from, to) = if dir.is_empty() { (String::new(), char::MAX.to_string()) } else { (format!("{dir}/"), format!("{dir}0")) };
        self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT rel_path FROM memo_sync_files WHERE link_id=?1 AND rel_path >= ?2 AND rel_path < ?3 \
                 AND instr(substr(rel_path, length(?2) + 1), '/') = 0 \
                 UNION ALL SELECT rel_path FROM memo_sync_gone WHERE link_id=?1 AND rel_path >= ?2 AND rel_path < ?3 \
                 AND instr(substr(rel_path, length(?2) + 1), '/') = 0",
            )?;
            let rows = st.query_map(params![link_id, from, to], |r| r.get(0))?;
            rows.collect()
        })
    }

    /// A few of the paths the link's rows have.
    pub(crate) fn sync_some_paths(&self, link_id: i64) -> Result<Vec<String>> {
        self.with(|c| {
            let mut st = c.prepare_cached("SELECT rel_path FROM memo_sync_files WHERE link_id=?1 AND rel_path IS NOT NULL LIMIT 8")?;
            let rows = st.query_map([link_id], |r| r.get(0))?;
            rows.collect()
        })
    }

    /// The synced notes holding one of `uids`, with where their file is.
    pub(crate) fn sync_rows_by_uid(&self, uids: &[String]) -> Result<Vec<UidRow>> {
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        let json = serde_json::to_string(uids)?;
        self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT m.uid, s.memo_id, s.link_id, s.synced_revision, m.deleted_at IS NOT NULL, s.rel_path, l.dir FROM memos m \
                 JOIN memo_sync_files s ON s.memo_id = m.id JOIN memo_sync_links l ON l.id = s.link_id \
                 WHERE m.uid IN (SELECT value FROM json_each(?1))",
            )?;
            let rows = st.query_map([json], |r| {
                Ok(UidRow {
                    uid: r.get(0)?,
                    memo: r.get(1)?,
                    link: r.get(2)?,
                    synced_revision: r.get(3)?,
                    deleted: r.get(4)?,
                    rel_path: r.get(5)?,
                    dir: r.get(6)?,
                })
            })?;
            rows.collect()
        })
    }

    /// The sync row of the note `memo_id`, whichever link it belongs to, with that link's folder.
    pub(crate) fn sync_row(&self, memo_id: i64) -> Result<Option<(SyncRow, String)>> {
        self.with(|c| {
            c.prepare_cached(&format!(
                "SELECT {}, l.dir FROM memo_sync_files s JOIN memo_sync_links l ON l.id = s.link_id WHERE s.memo_id=?1",
                ROW_COLS.split(", ").map(|col| format!("s.{}", col.trim())).collect::<Vec<_>>().join(", ")
            ))?
            .query_row([memo_id], |r| Ok((sync_row(r)?, r.get("dir")?)))
            .optional()
        })
    }

    /// Whether the link's project (a folder link: its folder's) is confidential.
    pub(crate) fn sync_link_secret(&self, link: &LinkRow) -> Result<bool> {
        self.with(|c| {
            c.prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM projects p WHERE p.confidential <> 0 AND p.id = \
                 COALESCE(?1, (SELECT f.project_id FROM memo_folders f WHERE f.id = ?2)))",
            )?
            .query_row(params![link.project_id, link.folder_id], |r| r.get(0))
        })
    }

    /// The project of the link's notes (a folder link: its folder's; `None`: « No project »).
    pub(crate) fn sync_link_project(&self, link: &LinkRow) -> Result<Option<i64>> {
        if link.project_id.is_some() {
            return Ok(link.project_id);
        }
        self.with(|c| {
            Ok(c.prepare_cached("SELECT project_id FROM memo_folders WHERE id=?1")?
                .query_row([link.folder_id], |r| r.get::<_, Option<i64>>(0))
                .optional()?
                .flatten())
        })
    }

    /// Whether the live note `id` may be written to a linked folder: not confidential, in no
    /// project or a public one (the rule of [`Db::public_memo`]), without reading its body.
    pub(crate) fn memo_writable(&self, id: i64) -> Result<bool> {
        self.with(|c| {
            c.prepare_cached(&format!(
                "SELECT EXISTS (SELECT 1 FROM memos m WHERE m.id=?1 AND m.deleted_at IS NULL AND {})",
                super::memos::PUBLIC_MEMO
            ))?
            .query_row([id], |r| r.get(0))
        })
    }

    /// Whether the note `id` is confidential, in the trash or not, or was when another device deleted it for good.
    pub(crate) fn is_memo_secret(&self, id: i64) -> Result<bool> {
        let secret = format!(
            "SELECT EXISTS (SELECT 1 FROM memos WHERE id=?1 AND {MEMO_CONFIDENTIAL}) \
             OR EXISTS (SELECT 1 FROM memo_sync_gone WHERE memo_id=?1 AND secret=1)"
        );
        self.with(|c| c.prepare_cached(&secret)?.query_row([id], |r| r.get(0)))
    }

    /// The same of the note that a file calls `uid`, whether or not it ever was here.
    pub(crate) fn is_uid_secret(&self, uid: &str) -> Result<bool> {
        let here = format!(
            "SELECT EXISTS (SELECT 1 FROM memos WHERE uid=?1 AND {MEMO_CONFIDENTIAL}) \
             OR EXISTS (SELECT 1 FROM memo_sync_gone WHERE uid=?1 AND secret=1)"
        );
        if self.with(|c| c.prepare_cached(&here)?.query_row([uid], |r| r.get(0)))? {
            return Ok(true);
        }
        Ok(matches!(self.sync_strays(&[uid.to_string()])?.get(uid), Some(Stray::Gone { was_secret: true, .. })))
    }

    /// Whether a note holds the stable id `uid`.
    pub(crate) fn uid_taken(&self, uid: &str) -> Result<bool> {
        self.with(|c| c.prepare_cached("SELECT EXISTS (SELECT 1 FROM memos WHERE uid=?1)")?.query_row([uid], |r| r.get(0)))
    }

    /// Conflict copies of the link still out of the trash.
    pub(crate) fn sync_conflicts(&self, link_id: i64) -> Result<i64> {
        self.with(|c| {
            c.prepare_cached(
                "SELECT count(*) FROM memo_sync_files s JOIN memos m ON m.id = s.memo_id \
                 WHERE s.link_id=?1 AND s.conflict_at IS NOT NULL AND m.deleted_at IS NULL",
            )?
            .query_row([link_id], |r| r.get(0))
        })
    }

    /// The link's files written, and the notes of its scope withheld because they are
    /// confidential (out of the trash).
    pub(crate) fn sync_link_counts(&self, link: &LinkRow) -> Result<(i64, i64)> {
        self.with(|c| {
            let files: i64 = c
                .prepare_cached("SELECT count(*) FROM memo_sync_files WHERE link_id=?1 AND rel_path IS NOT NULL")?
                .query_row([link.id], |r| r.get(0))?;
            let withheld: i64 = c
                .prepare_cached(&format!(
                    "SELECT count(*) FROM memos WHERE {} AND deleted_at IS NULL AND {MEMO_CONFIDENTIAL}",
                    in_scope("memos")
                ))?
                .query_row(params![link.project_id, link.folder_id], |r| r.get(0))?;
            Ok((files, withheld))
        })
    }

    /// What the link's rows know of its files: each file's path, size and modification time at
    /// the last sync (the live detection compares the folder with them, `memo_sync::poll`).
    pub(crate) fn sync_file_stats(&self, link_id: i64) -> Result<Vec<FileStat>> {
        self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT rel_path, disk_size, disk_mtime_ns FROM memo_sync_files WHERE link_id=?1 AND rel_path IS NOT NULL",
            )?;
            let rows = st.query_map([link_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect()
        })
    }

    /// Whether the connection is free (no read nor write holds it): a pass must never hold it
    /// while it reads or writes files.
    #[cfg(test)]
    pub(crate) fn connection_free(&self) -> bool {
        self.conn.try_lock().is_ok()
    }

    /// The link whose scope holds the note `memo_id` (its project's, or that of a folder above it:
    /// links never nest); `None` when it is in no linked folder.
    pub(crate) fn sync_link_of_memo(&self, memo_id: i64) -> Result<Option<LinkRow>> {
        self.with(|c| {
            c.prepare_cached(&format!(
                "WITH RECURSIVE up(id) AS ( \
                   SELECT folder_id FROM memos WHERE id=?1 AND folder_id IS NOT NULL \
                   UNION ALL SELECT f.parent_id FROM memo_folders f JOIN up ON f.id = up.id WHERE f.parent_id IS NOT NULL) \
                 SELECT {LINK_COLS} FROM memo_sync_links \
                 WHERE folder_id IN (SELECT id FROM up) OR project_id = (SELECT project_id FROM memos WHERE id=?1) LIMIT 1"
            ))?
            .query_row([memo_id], link_row)
            .optional()
        })
    }

    /// The links each of the notes `ids` belongs to: the one whose scope holds it (its project's,
    /// or the nearest linked folder above it) and the one that holds its file, when it moved out.
    pub(crate) fn sync_links_of_memos(&self, ids: &[i64]) -> Result<HashMap<i64, Vec<i64>>> {
        let mut by_link: HashMap<i64, Vec<i64>> = HashMap::new();
        self.with(|c| {
            let mut st = c.prepare_cached(
                "WITH RECURSIVE up(id) AS ( \
                   SELECT folder_id FROM memos WHERE id=?1 AND folder_id IS NOT NULL \
                   UNION ALL SELECT f.parent_id FROM memo_folders f JOIN up ON f.id = up.id WHERE f.parent_id IS NOT NULL) \
                 SELECT l.id FROM memo_sync_links l \
                 WHERE l.folder_id IN (SELECT id FROM up) \
                    OR l.project_id = (SELECT project_id FROM memos WHERE id=?1) \
                 UNION SELECT link_id FROM memo_sync_files WHERE memo_id=?1 \
                 UNION SELECT link_id FROM memo_sync_gone WHERE memo_id=?1",
            )?;
            for &id in ids {
                let links = st.query_map([id], |r| r.get::<_, i64>(0))?;
                for link in links {
                    by_link.entry(link?).or_default().push(id);
                }
            }
            Ok(())
        })?;
        Ok(by_link)
    }

    /// Whether linking the project root `project` or the note folder `folder` would nest two
    /// links: the project or a folder of it is linked; for a folder, its project, a folder above
    /// it or one of its sub-folders is.
    pub(crate) fn sync_scope_taken(&self, project: Option<i64>, folder: Option<i64>) -> Result<bool> {
        self.with(|c| scope_taken(c, project, folder))
    }

    /// Whether moving the folder `id` under `parent`, or to the root of `project`, would nest two
    /// links: it or one of its sub-folders is linked, and so is where it goes (the parent, a folder
    /// above it, or their project).
    pub(crate) fn folder_move_nests_links(&self, id: i64, parent: Option<i64>, project: Option<i64>) -> Result<bool> {
        self.with(|c| {
            let carries: bool = c
                .prepare_cached(&format!(
                    "SELECT EXISTS (SELECT 1 FROM memo_sync_links WHERE folder_id IN ({}))",
                    super::memo_folders::subtree_sql(1)
                ))?
                .query_row([id], |r| r.get(0))?;
            if !carries {
                return Ok(false);
            }
            match parent {
                Some(p) => c
                    .prepare_cached(
                        "WITH RECURSIVE up(id) AS ( \
                           SELECT ?1 UNION ALL SELECT f.parent_id FROM memo_folders f JOIN up ON f.id = up.id WHERE f.parent_id IS NOT NULL) \
                         SELECT EXISTS (SELECT 1 FROM memo_sync_links l WHERE l.folder_id IN (SELECT id FROM up) \
                           OR l.project_id = (SELECT project_id FROM memo_folders WHERE id = ?1))",
                    )?
                    .query_row([p], |r| r.get(0)),
                None => c
                    .prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_sync_links WHERE project_id = ?1)")?
                    .query_row([project], |r| r.get(0)),
            }
        })
    }

    /// The note `id`'s stable id, its name on the user's other devices too: the one it has, else a new UUID given to it
    /// now.
    ///
    /// # Errors
    ///
    /// « note introuvable » for an unknown note.
    pub(crate) fn ensure_memo_uid(&self, id: i64) -> Result<String> {
        self.try_tx(|t| super::device_sync::note_name(t, id)?.context("note introuvable"))
    }

    /// Writes a note's sync row (replacing its earlier one).
    pub(crate) fn upsert_sync_row(&self, row: &SyncRow) -> Result<()> {
        self.with(|c| upsert(c, row))
    }

    /// Writes several notes' sync rows in one transaction.
    pub(crate) fn upsert_sync_rows(&self, rows: &[SyncRow]) -> Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        self.tx(|t| rows.iter().try_for_each(|r| upsert(t, r)))
    }

    /// Drops a note's sync row, or what is kept of it once another device deleted the note.
    pub(crate) fn delete_sync_row(&self, memo_id: i64) -> Result<()> {
        self.with(|c| {
            c.execute("DELETE FROM memo_sync_files WHERE memo_id=?1", [memo_id])?;
            c.execute("DELETE FROM memo_sync_gone WHERE memo_id=?1", [memo_id])?;
            Ok(())
        })
    }

    /// The live notes of the link's scope an import (#1096) made from one of `rel_paths` (the path
    /// the import saw, relative to the folder it read): path, note, SHA-256 of the file then, and
    /// when it was imported. Only notes without a sync row.
    pub(crate) fn memos_by_origin_path(&self, link: &LinkRow, rel_paths: &[String]) -> Result<Vec<(String, i64, String, String)>> {
        if rel_paths.is_empty() {
            return Ok(Vec::new());
        }
        let json = serde_json::to_string(rel_paths)?;
        self.with(|c| {
            let mut st = c.prepare_cached(&format!(
                "SELECT o.source_path, o.memo_id, o.content_sha256, o.imported_at FROM memo_origins o JOIN memos m ON m.id = o.memo_id \
                 WHERE o.source_path IN (SELECT value FROM json_each(?3)) AND m.deleted_at IS NULL AND {} \
                 AND NOT EXISTS (SELECT 1 FROM memo_sync_files s WHERE s.memo_id = m.id) ORDER BY o.memo_id",
                in_scope("m")
            ))?;
            let rows =
                st.query_map(params![link.project_id, link.folder_id, json], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            rows.collect()
        })
    }

    /// Inserts notes read from a linked folder, each with its stable id `uid`, its `memo_origins`
    /// row and its sync row (`row.memo_id` is the new note's), in one transaction: all of them or
    /// none (a pass inserts the files of a folder being linked by batches). Returns each new
    /// note's id and revision, in order.
    ///
    /// # Errors
    ///
    /// Those of [`Db::insert_imported_memo`], and a `uid` another note holds (then nothing is
    /// written).
    pub(crate) fn insert_synced_memos(&self, items: &[(ImportedMemo<'_>, &str, &SyncRow)]) -> Result<Vec<(i64, i64, Withdrawn)>> {
        self.try_tx(|t| items.iter().map(|(m, uid, row)| insert_synced_in(t, m, uid, row)).collect())
    }

    /// Applies a file's version to its note: title and body (`None` keeps them) and tags (`None`
    /// keeps them), made on `base_revision`, with the note's sync row (its `synced_revision` the
    /// note's new revision), in one transaction. A change of tags alone raises the revision too.
    ///
    /// # Errors
    ///
    /// Those of [`Db::update_memo`], [`crate::core::MemoConflict`] when the note changed since
    /// `base_revision` (nothing written).
    pub(crate) fn apply_synced_edit(
        &self,
        id: i64,
        title: Option<&str>,
        body: Option<&str>,
        tags: Option<&[String]>,
        base_revision: i64,
        row: &SyncRow,
    ) -> Result<(MemoSummary, MemoWrite)> {
        self.try_tx(|t| {
            // What was typed here since the file was last as the note is, before the note was thrown away: nothing else has it.
            let is_as_the_file_was: bool = t
                .prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_sync_files WHERE memo_id=?1 AND synced_revision=?2)")?
                .query_row([id, base_revision], |r| r.get(0))?;
            let change = MemoChange {
                title,
                body,
                base_revision: Some(base_revision),
                replacing: crate::model::MemoVersionReason::Sync,
                always_kept: !is_as_the_file_was,
                ..Default::default()
            };
            let (_, mut write) = update_memo_in(t, id, &change)?;
            if let Some(tags) = tags {
                let keys = |list: &[String]| {
                    let mut k: Vec<String> = list.iter().map(|t| crate::inbound::tags::key(t)).collect();
                    k.sort();
                    k
                };
                let before = super::tags::memo_tags(t, id)?;
                if keys(&before) != keys(tags) {
                    t.execute("DELETE FROM memo_tags WHERE memo_id=?1", [id])?;
                    super::tags::add_memo_tags(t, id, tags, false)?;
                    if !write.changed {
                        t.execute("UPDATE memos SET updated_at=?2, revision=revision+1 WHERE id=?1", params![id, now_iso()])?;
                        write.changed = true;
                    }
                }
            }
            let summary = memo_summary_in(t, id)?;
            upsert(t, &SyncRow { memo_id: id, synced_revision: summary.revision, ..row.clone() })?;
            Ok((summary, write))
        })
    }
}
