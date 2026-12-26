//! Rows of the files attached to notes (`memo_files`, migration 038, #1095). The files themselves
//! are in the data folder's `files/` ([`crate::memo_files`]); the rows only name them by their
//! SHA-256. What moves a file on disk runs inside the transaction that writes the row that names
//! it, or that checks no row names it any more (`BEGIN IMMEDIATE`: another process adding the same
//! content waits), so a file is never removed under a row that has just named it.

use super::Db;
use super::memos::{PUBLIC_MEMO, not_deleted_m};
use super::search::{extract_snippet, leading_snippet, snippet_terms};
use super::tags::memo_has_tag;
use crate::model::{MemoFile, SearchHit};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::collections::{HashMap, HashSet};

/// A new attachment's row.
pub(crate) struct NewMemoFile<'a> {
    pub memo_id: i64,
    pub name: &'a str,
    pub mime: &'a str,
    pub size: i64,
    pub sha256: &'a str,
    pub text: &'a str,
    pub truncated: bool,
}

/// What the core needs of a stored attachment to serve, copy or export it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredFile {
    pub file: MemoFile,
    pub sha256: String,
    /// Whether its note may be read by a third-party tool ([`PUBLIC_MEMO`]).
    pub public: bool,
}

/// Columns [`file_row`] reads, from the attachments `f`.
const FILE_COLS: &str = "f.id, f.memo_id, f.name, f.mime, f.size, f.added_at";

fn file_row(r: &Row<'_>) -> rusqlite::Result<MemoFile> {
    let mime: String = r.get(3)?;
    Ok(MemoFile {
        id: r.get(0)?,
        memo_id: r.get(1)?,
        name: r.get(2)?,
        inline: crate::memo_files::INLINE_TYPES.contains(&mime.as_str()),
        mime,
        size: r.get(4)?,
        added_at: r.get(5)?,
        embeds: Vec::new(),
    })
}

/// Whether the database `c` has the attachments table. A database opened to write is migrated
/// first; `steno mcp` opens one read-only without migrating it, which may predate migration 038.
pub(super) fn has_files(c: &Connection) -> rusqlite::Result<bool> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok(true);
    }
    c.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'memo_files')", [], |r| r.get(0))
}

/// The SHA-256 of the attachments of note `memo_id`, without repeats.
pub(super) fn shas_of_memo(c: &Connection, memo_id: i64) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare("SELECT DISTINCT sha256 FROM memo_files WHERE memo_id = ?1")?;
    let rows = st.query_map([memo_id], |r| r.get(0))?;
    rows.collect()
}

/// Gives the note `copy` the attachments of the note `src`, in the order they were added: each one is a
/// new row, added at `now`, that names the same stored content. Returns the copies' ids by the
/// original ones.
pub(super) fn copy_files(t: &Connection, src: i64, copy: i64, now: &str) -> rusqlite::Result<HashMap<i64, i64>> {
    let old: Vec<i64> = t
        .prepare_cached("SELECT id FROM memo_files WHERE memo_id=?1 ORDER BY id")?
        .query_map([src], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut ids = HashMap::new();
    let mut insert = t.prepare_cached(
        "INSERT INTO memo_files (memo_id, name, mime, size, sha256, text, truncated, added_at) \
         SELECT ?1, name, mime, size, sha256, text, truncated, ?3 FROM memo_files WHERE id=?2",
    )?;
    for file in old {
        insert.execute(params![copy, file, now])?;
        ids.insert(file, t.last_insert_rowid());
    }
    Ok(ids)
}

/// `body`, the text of a note whose attachments were copied (`copies`, by original id): its
/// `steno:file/<id>` references mean the copies.
pub(super) fn with_copied_files(body: String, copies: &HashMap<i64, i64>) -> String {
    if copies.is_empty() {
        return body;
    }
    crate::inbound::links::rewrite_file_references(&body, |r| match copies.get(&r.link) {
        Some(new) => format!("{}[{}](steno:file/{new})", if r.embed { "!" } else { "" }, &body[r.label_span.clone()]),
        None => body[r.span.clone()].to_string(),
    })
}

impl Db {
    /// Writes the row of a new attachment of note `memo_id`, in one transaction with `place`, which
    /// puts its file in `files/` first: the file is never there without its row for another
    /// process's cleanup to remove, nor the row without its file. Returns the attachment.
    ///
    /// # Errors
    ///
    /// « note introuvable » for an unknown note (nothing placed), and what `place` returns.
    pub(crate) fn insert_memo_file(&self, f: &NewMemoFile<'_>, place: impl FnOnce() -> Result<()>) -> Result<MemoFile> {
        self.try_tx(|t| {
            let known: bool =
                t.query_row("SELECT EXISTS (SELECT 1 FROM memos WHERE id = ?1 AND deleted_at IS NULL)", [f.memo_id], |r| r.get(0))?;
            if !known {
                anyhow::bail!("note introuvable");
            }
            place()?;
            t.execute(
                "INSERT INTO memo_files (memo_id, name, mime, size, sha256, text, truncated, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![f.memo_id, f.name, f.mime, f.size, f.sha256, f.text, f.truncated, crate::now_iso()],
            )?;
            let id = t.last_insert_rowid();
            Ok(t.query_row(&format!("SELECT {FILE_COLS} FROM memo_files f WHERE f.id = ?1"), [id], file_row)?)
        })
    }

    /// The attachments of note `memo_id`, in the order they were added, with the paths by which it
    /// embeds them ([`MemoFile::embeds`], empty everywhere else). Empty for an unknown note,
    /// and in a database older than the attachments (`steno mcp`).
    pub fn memo_files(&self, memo_id: i64) -> Result<Vec<MemoFile>> {
        self.with(|c| {
            if !has_files(c)? {
                return Ok(Vec::new());
            }
            let not_deleted = not_deleted_m(c)?;
            let mut st = c.prepare_cached(&format!(
                "SELECT {FILE_COLS} FROM memo_files f JOIN memos m ON m.id = f.memo_id WHERE f.memo_id = ?1{not_deleted} ORDER BY f.id"
            ))?;
            let mut files = st.query_map([memo_id], file_row)?.collect::<rusqlite::Result<Vec<MemoFile>>>()?;
            let mut embeds = super::embeds::embedded_as(c, memo_id)?;
            for f in &mut files {
                f.embeds = embeds.remove(&f.id).unwrap_or_default();
            }
            Ok(files)
        })
    }

    /// The attachment `id`, with its content's SHA-256 and whether its note is public. `None` for an
    /// unknown id (or a database older than the attachments).
    pub(crate) fn stored_memo_file(&self, id: i64) -> Result<Option<StoredFile>> {
        self.with(|c| {
            if !has_files(c)? {
                return Ok(None);
            }
            let not_deleted = not_deleted_m(c)?;
            c.query_row(
                &format!(
                    "SELECT {FILE_COLS}, f.sha256, ({PUBLIC_MEMO}) FROM memo_files f JOIN memos m ON m.id = f.memo_id WHERE f.id = ?1{not_deleted}"
                ),
                [id],
                |r| Ok(StoredFile { file: file_row(r)?, sha256: r.get(6)?, public: r.get(7)? }),
            )
            .optional()
        })
    }

    /// The attachments of note `memo_id` among `ids`, by id, with their content's SHA-256: the owner
    /// check of `steno:file/<id>` references. An id that is unknown or names another note's file is
    /// not in the map (it reads as missing).
    pub(crate) fn owned_memo_files(&self, memo_id: i64, ids: &[i64]) -> Result<HashMap<i64, (MemoFile, String)>> {
        self.memo_files_among(memo_id, ids, false)
    }

    /// As [`Self::owned_memo_files`], of a note that may be in the trash.
    pub(crate) fn owned_memo_files_or_trashed(&self, memo_id: i64, ids: &[i64]) -> Result<HashMap<i64, (MemoFile, String)>> {
        self.memo_files_among(memo_id, ids, true)
    }

    fn memo_files_among(&self, memo_id: i64, ids: &[i64], may_be_trashed: bool) -> Result<HashMap<i64, (MemoFile, String)>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        self.with(|c| {
            if !has_files(c)? {
                return Ok(HashMap::new());
            }
            let not_deleted = if may_be_trashed { "" } else { not_deleted_m(c)? };
            let mut st = c.prepare_cached(&format!(
                "SELECT {FILE_COLS}, f.sha256 FROM memo_files f JOIN memos m ON m.id = f.memo_id WHERE f.id = ?1 AND f.memo_id = ?2{not_deleted}"
            ))?;
            let mut out = HashMap::new();
            for id in ids {
                if let Some(found) = st.query_row(params![id, memo_id], |r| Ok((file_row(r)?, r.get::<_, String>(6)?))).optional()? {
                    out.insert(*id, found);
                }
            }
            Ok(out)
        })
    }

    /// Deletes the attachment `id`. Returns its note and its content's SHA-256, `None` for an
    /// unknown id. The file stays on disk until [`Db::release_memo_files`].
    pub(crate) fn delete_memo_file(&self, id: i64) -> Result<Option<(i64, String)>> {
        self.tx(|t| {
            t.query_row("DELETE FROM memo_files WHERE id = ?1 RETURNING memo_id, sha256", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()
        })
    }

    /// For each of `shas` that no attachment names any more, calls `remove` (which deletes its file),
    /// in one transaction: an attachment of the same content added meanwhile by another process
    /// waits, and then finds the file gone and writes it again.
    pub(crate) fn release_memo_files(&self, shas: &[String], mut remove: impl FnMut(&str)) -> Result<()> {
        if shas.is_empty() {
            return Ok(());
        }
        self.tx(|t| {
            let mut st = t.prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_files WHERE sha256 = ?1)")?;
            for sha in shas {
                if !st.query_row([sha], |r| r.get::<_, bool>(0))? {
                    remove(sha);
                }
            }
            Ok(())
        })
    }

    /// Runs `sweep` with the SHA-256 every attachment names, in one transaction (`BEGIN IMMEDIATE`):
    /// no attachment is added or deleted meanwhile, so a file `sweep` finds unnamed has no row.
    pub(crate) fn with_named_memo_files<R>(&self, sweep: impl FnOnce(&HashSet<String>) -> Result<R>) -> Result<R> {
        self.try_tx(|t| {
            let named: HashSet<String> = {
                let mut st = t.prepare("SELECT DISTINCT sha256 FROM memo_files")?;
                let rows = st.query_map([], |r| r.get(0))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            sweep(&named)
        })
    }

    /// The attachments whose name or text the full-text query `q` (already built by `fts_query`)
    /// matches, best first, as `memo_file` hits under their note (`memo_id`, `file_id`,
    /// `file_name`; `meeting_id` empty). Confidential notes included: only the user's own search
    /// calls this (`search_filtered`), never `list_memo_summaries { query }`, an agent or the MCP
    /// server. `project_id` and `tag` filter by the note.
    pub(crate) fn search_memo_files(
        &self,
        q: &str,
        raw_query: &str,
        limit: i64,
        project_id: Option<i64>,
        tag: Option<&str>,
    ) -> Result<Vec<SearchHit>> {
        let terms = snippet_terms(raw_query);
        self.with(|c| {
            let not_deleted = not_deleted_m(c)?;
            let mut st = c.prepare(&format!(
                "SELECT m.id, m.title, m.updated_at, f.id, f.name \
                 FROM memo_files_fts JOIN memo_files f ON f.id = memo_files_fts.rowid JOIN memos m ON m.id = f.memo_id \
                 WHERE memo_files_fts MATCH ?1{not_deleted} AND (?3 IS NULL OR m.project_id = ?3) AND (?4 IS NULL OR {}) \
                 ORDER BY memo_files_fts.rank LIMIT ?2",
                memo_has_tag(4)
            ))?;
            let rows: Vec<(i64, String, String, i64, String)> = st
                .query_map(params![q, limit, project_id, tag], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut text_st = c.prepare_cached("SELECT text FROM memo_files WHERE id = ?1")?;
            let mut hits = Vec::with_capacity(rows.len());
            for (memo_id, title, updated_at, file_id, file_name) in rows {
                let snippet = text_st
                    .query_row([file_id], |r| {
                        let body = r.get_ref(0)?.as_str().unwrap_or("");
                        Ok(extract_snippet(body, &terms, 16).or_else(|| extract_snippet(&file_name, &terms, 16)).unwrap_or_else(|| {
                            let head = leading_snippet(body, 16);
                            if head.is_empty() { leading_snippet(&file_name, 16) } else { head }
                        }))
                    })
                    .optional()?
                    .unwrap_or_else(|| extract_snippet(&file_name, &terms, 16).unwrap_or_else(|| leading_snippet(&file_name, 16)));
                hits.push(SearchHit {
                    meeting_id: String::new(),
                    title: if title.is_empty() { None } else { Some(title) },
                    started_at: updated_at,
                    kind: "memo_file".into(),
                    snippet,
                    ts: None,
                    segment_id: None,
                    extract_id: None,
                    memo_id: Some(memo_id),
                    file_id: Some(file_id),
                    file_name: Some(file_name),
                });
            }
            Ok(hits)
        })
    }
}
