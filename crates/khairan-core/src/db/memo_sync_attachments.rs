//! The copies a linked folder holds of files attached in Khairan (`memo_sync_attachments`, migration
//! 051, #1277). Written by the sync only (`memo_sync::attachments`).

use super::Db;
use super::links::MEMO_CONFIDENTIAL;
use anyhow::Result;
use rusqlite::params;

/// Why a copy is there, or is not to be there any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyState {
    /// Its note is in the folder and has the attachment.
    Live,
    /// Its note is in the trash, or has no file for now: it may come back.
    Away,
    /// The attachment or its note was deleted, or the note left the link.
    Stale,
    /// Its note is confidential, or was when another device deleted it for good.
    Secret,
}

/// The copy of an attachment in a linked folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CopyRow {
    pub memo_id: i64,
    pub file_id: i64,
    /// Relative to the linked folder.
    pub path: String,
    pub sha256: String,
    pub size: u64,
    pub mtime_ns: i64,
    /// Khairan wrote it (else it was there already).
    pub written: bool,
    /// The sync made the attachment, from a change of the copy.
    pub made: bool,
    /// Why its new content was not taken (French).
    pub error: Option<String>,
    /// Read, never recorded.
    pub state: CopyState,
}

impl Db {
    /// The copies the folder of the link `link_id` holds.
    pub(crate) fn attachment_copies(&self, link_id: i64) -> Result<Vec<CopyRow>> {
        self.copies_where(link_id, None)
    }

    /// [`Db::attachment_copies`], of the notes `memos` only.
    pub(crate) fn attachment_copies_of(&self, link_id: i64, memos: &[i64]) -> Result<Vec<CopyRow>> {
        self.copies_where(link_id, Some(memos))
    }

    fn copies_where(&self, link_id: i64, memos: Option<&[i64]>) -> Result<Vec<CopyRow>> {
        let (only, json) = match memos {
            Some(ids) => (" AND w.memo_id IN (SELECT value FROM json_each(?2))", serde_json::to_string(ids)?),
            None => (" AND ?2 = ''", String::new()),
        };
        self.with(|c| {
            c.prepare_cached(&format!(
                "SELECT w.memo_id, w.file_id, w.path, w.sha256, w.size, w.mtime_ns, w.written, w.made, w.error, \
                   CASE WHEN w.secret = 1 OR (memos.id IS NOT NULL AND {MEMO_CONFIDENTIAL}) THEN 3 \
                     WHEN f.id IS NULL OR s.memo_id IS NULL OR memos.id IS NULL THEN 2 \
                     WHEN memos.deleted_at IS NOT NULL OR s.rel_path IS NULL THEN 1 ELSE 0 END \
                 FROM memo_sync_attachments w LEFT JOIN memos ON memos.id = w.memo_id \
                 LEFT JOIN memo_files f ON f.id = w.file_id AND f.memo_id = w.memo_id \
                 LEFT JOIN memo_sync_files s ON s.memo_id = w.memo_id AND s.link_id = w.link_id \
                 WHERE w.link_id=?1{only} ORDER BY w.memo_id, w.file_id"
            ))?
            .query_map(params![link_id, json], |r| {
                Ok(CopyRow {
                    memo_id: r.get(0)?,
                    file_id: r.get(1)?,
                    path: r.get(2)?,
                    sha256: r.get(3)?,
                    size: u64::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
                    mtime_ns: r.get(5)?,
                    written: r.get(6)?,
                    made: r.get(7)?,
                    error: r.get(8)?,
                    state: match r.get::<_, i64>(9)? {
                        0 => CopyState::Live,
                        1 => CopyState::Away,
                        2 => CopyState::Stale,
                        _ => CopyState::Secret,
                    },
                })
            })?
            .collect()
        })
    }

    /// Records the copy `row` in the link `link_id`.
    pub(crate) fn put_attachment_copy(&self, link_id: i64, row: &CopyRow) -> Result<()> {
        let size = i64::try_from(row.size)?;
        self.with(|c| {
            c.prepare_cached(
                "INSERT OR REPLACE INTO memo_sync_attachments (link_id, memo_id, file_id, path, sha256, size, mtime_ns, written, made, error) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            )?
            .execute(params![
                link_id,
                row.memo_id,
                row.file_id,
                row.path,
                row.sha256,
                size,
                row.mtime_ns,
                row.written,
                row.made,
                row.error
            ])?;
            Ok(())
        })
    }

    /// Forgets the copy of the attachment `file_id` of note `memo_id`.
    pub(crate) fn forget_attachment_copy(&self, link_id: i64, memo_id: i64, file_id: i64) -> Result<()> {
        self.with(|c| {
            c.prepare_cached("DELETE FROM memo_sync_attachments WHERE link_id=?1 AND memo_id=?2 AND file_id=?3")?
                .execute(params![link_id, memo_id, file_id])?;
            Ok(())
        })
    }
}
