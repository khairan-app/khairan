//! The files a note's body embeds by their path (`memo_embeds`, migration 050, #1277), kept with
//! every body write, and the attachments a linked folder gave for them (`memo_sync::embeds`).

use super::Db;
use super::links::MEMO_CONFIDENTIAL;
use crate::inbound::links::{embeds, file_references};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::collections::{HashMap, HashSet};

/// The `runtime` key that says the notes written before migration 050 have their rows.
const INDEXED_KEY: &str = "memo_embeds_indexed";

/// Of one embed: the file read for it (path, size, modification time), and why it was refused.
pub(crate) type EmbedState = (Option<(String, u64, i64)>, Option<String>);

/// An embed of a note that has a file in a linked folder, and what was last read for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EmbedRow {
    pub memo_id: i64,
    /// The note's own file, relative to the linked folder.
    pub note_path: String,
    /// The path, as typed.
    pub target: String,
    pub file_id: Option<i64>,
    /// The sync made that attachment.
    pub made: bool,
    /// The file last read: its path, size and modification time.
    pub read: Option<(String, u64, i64)>,
    /// Why it was not taken (French).
    pub error: Option<String>,
}

/// What the sync read for an embed.
pub(crate) struct EmbedRead<'a> {
    /// The note's attachment, and whether the sync made it; `None`: refused.
    pub file: Option<(i64, bool)>,
    pub path: &'a str,
    pub size: u64,
    pub mtime_ns: i64,
    pub error: Option<&'a str>,
}

/// Brings the rows of the note `memo_id` in line with `body`: one per distinct path, the others
/// removed (the attachment they meant stays the note's).
pub(super) fn index_embeds(t: &Transaction<'_>, memo_id: i64, body: &str) -> rusqlite::Result<()> {
    let want: HashSet<String> = embeds(body).into_iter().map(|e| e.target).collect();
    let have: HashSet<String> = t
        .prepare_cached("SELECT target FROM memo_embeds WHERE memo_id=?1")?
        .query_map([memo_id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for gone in have.difference(&want) {
        t.prepare_cached("DELETE FROM memo_embeds WHERE memo_id=?1 AND target=?2")?.execute(params![memo_id, gone])?;
    }
    for new in want.difference(&have) {
        t.prepare_cached("INSERT INTO memo_embeds (memo_id, target) VALUES (?1, ?2)")?.execute(params![memo_id, new])?;
    }
    Ok(())
}

/// The embeds of the note `copy`, a copy of `src` whose attachments are `files` (old id -> the
/// copy's), mean the same files as in `src`.
pub(super) fn copy_embeds(t: &Transaction<'_>, src: i64, copy: i64, files: &HashMap<i64, i64>) -> rusqlite::Result<()> {
    for (old, new) in files {
        t.prepare_cached(
            "UPDATE memo_embeds SET file_id=?4, made=s.made FROM memo_embeds s \
             WHERE memo_embeds.memo_id=?2 AND s.memo_id=?1 AND s.target=memo_embeds.target AND s.file_id=?3",
        )?
        .execute(params![src, copy, old, new])?;
    }
    Ok(())
}

/// The paths by which note `memo_id` embeds its attachments, by attachment. Empty in a database
/// older than migration 050 (`khairan mcp` opens it read-only, without migrating it).
pub(super) fn embedded_as(c: &Connection, memo_id: i64) -> rusqlite::Result<HashMap<i64, Vec<String>>> {
    let known = !c.is_readonly(rusqlite::MAIN_DB)?
        || c.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'memo_embeds')", [], |r| r.get(0))?;
    let mut out: HashMap<i64, Vec<String>> = HashMap::new();
    if known {
        let mut st =
            c.prepare_cached("SELECT file_id, target FROM memo_embeds WHERE memo_id=?1 AND file_id IS NOT NULL ORDER BY target")?;
        for row in st.query_map([memo_id], |r| Ok((r.get(0)?, r.get(1)?)))? {
            let (file, target) = row?;
            out.entry(file).or_default().push(target);
        }
    }
    Ok(out)
}

impl Db {
    /// Indexes the embeds of the notes written before migration 050 ([`Db::index_bodies_once`]).
    pub(crate) fn index_embeds_once(&self) -> Result<()> {
        self.index_bodies_once(INDEXED_KEY, "![", index_embeds)
    }

    /// The embeds of the notes that have a file in the link `link_id`, in a stable order. Not those
    /// of a confidential note nor of one in the trash, whose file is about to go.
    pub(crate) fn link_embeds(&self, link_id: i64) -> Result<Vec<EmbedRow>> {
        self.with(|c| {
            // From the embeds, far fewer than the notes.
            c.prepare_cached(&format!(
                "SELECT e.memo_id, f.rel_path, e.target, e.file_id, e.made, e.path, e.size, e.mtime_ns, e.error \
                 FROM memo_embeds e CROSS JOIN memo_sync_files f ON f.memo_id = e.memo_id CROSS JOIN memos ON memos.id = e.memo_id \
                 WHERE f.link_id=?1 AND f.rel_path IS NOT NULL AND memos.deleted_at IS NULL AND NOT {MEMO_CONFIDENTIAL} \
                 ORDER BY e.memo_id, e.target"
            ))?
            .query_map([link_id], |r| {
                let read: (Option<String>, Option<i64>, Option<i64>) = (r.get(5)?, r.get(6)?, r.get(7)?);
                Ok(EmbedRow {
                    memo_id: r.get(0)?,
                    note_path: r.get(1)?,
                    target: r.get(2)?,
                    file_id: r.get(3)?,
                    made: r.get(4)?,
                    read: match read {
                        (Some(p), Some(s), Some(m)) => u64::try_from(s).ok().map(|s| (p, s, m)),
                        _ => None,
                    },
                    error: r.get(8)?,
                })
            })?
            .collect()
        })
    }

    /// The state of each embed of note `memo_id`.
    pub(crate) fn memo_embed_reads(&self, memo_id: i64) -> Result<Vec<EmbedState>> {
        self.with(|c| {
            c.prepare_cached("SELECT path, size, mtime_ns, error FROM memo_embeds WHERE memo_id=?1")?
                .query_map([memo_id], |r| {
                    let read: (Option<String>, Option<i64>, Option<i64>) = (r.get(0)?, r.get(1)?, r.get(2)?);
                    let read = match read {
                        (Some(p), Some(s), Some(m)) => u64::try_from(s).ok().map(|s| (p, s, m)),
                        _ => None,
                    };
                    Ok((read, r.get(3)?))
                })?
                .collect()
        })
    }

    /// The attachment of note `memo_id` whose content is `sha256`, the first one.
    pub(crate) fn memo_file_of_content(&self, memo_id: i64, sha256: &str) -> Result<Option<i64>> {
        self.with(|c| {
            c.prepare_cached("SELECT id FROM memo_files WHERE memo_id=?1 AND sha256=?2 ORDER BY id LIMIT 1")?
                .query_row(params![memo_id, sha256], |r| r.get(0))
                .optional()
        })
    }

    /// The attachments of note `memo_id` whose content is `sha256`: the id, the size and the name of each.
    pub(crate) fn memo_files_of_content(&self, memo_id: i64, sha256: &str) -> Result<Vec<(i64, i64, String)>> {
        self.with(|c| {
            c.prepare_cached("SELECT id, size, name FROM memo_files WHERE memo_id=?1 AND sha256=?2 ORDER BY id")?
                .query_map(params![memo_id, sha256], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect()
        })
    }

    /// Whether the sync made the attachment `id` for an embed of its note.
    pub(crate) fn made_by_sync(&self, id: i64) -> Result<bool> {
        self.with(|c| {
            c.prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_embeds WHERE file_id=?1 AND made=1)")?.query_row([id], |r| r.get(0))
        })
    }

    /// Records what was read for the embed `target` of note `memo_id`. `false`: the note does not
    /// embed it any more.
    pub(crate) fn set_embed(&self, memo_id: i64, target: &str, read: &EmbedRead<'_>) -> Result<bool> {
        let size = i64::try_from(read.size)?;
        self.with(|c| {
            let n = c
                .prepare_cached(
                    "UPDATE memo_embeds SET file_id=?3, made=?4, path=?5, size=?6, mtime_ns=?7, error=?8 WHERE memo_id=?1 AND target=?2",
                )?
                .execute(params![
                    memo_id,
                    target,
                    read.file.map(|(id, _)| id),
                    read.file.is_some_and(|(_, made)| made),
                    read.path,
                    size,
                    read.mtime_ns,
                    read.error
                ])?;
            Ok(n > 0)
        })
    }

    /// Deletes the attachment `id`, made by the sync, unless its note still means it: by another
    /// embed, or by a `steno:file/<id>` in its body. Returns its content's SHA-256 when it was
    /// deleted (the file stays until [`Db::release_memo_files`]).
    pub(crate) fn delete_replaced_file(&self, id: i64) -> Result<Option<String>> {
        self.tx(|t| {
            if t.query_row("SELECT EXISTS (SELECT 1 FROM memo_embeds WHERE file_id=?1)", [id], |r| r.get(0))? {
                return Ok(None);
            }
            let body: Option<String> = t
                .query_row("SELECT b.body FROM memo_files f JOIN memo_bodies b ON b.memo_id = f.memo_id WHERE f.id=?1", [id], |r| r.get(0))
                .optional()?;
            if body.is_some_and(|b| file_references(&b).iter().any(|r| r.link == id)) {
                return Ok(None);
            }
            t.query_row("DELETE FROM memo_files WHERE id=?1 RETURNING sha256", [id], |r| r.get(0)).optional()
        })
    }
}
