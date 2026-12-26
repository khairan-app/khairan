//! The earlier texts of a note (`memo_versions`, migration 052, #1168): what a save replaced.
//!
//! A version is written in the transaction of the save, by [`keep_replaced`] only. A save reads no
//! version: at most the date and the reason of the newest one, from the row's first columns.

use super::Db;
use crate::model::{MemoVersion, MemoVersionReason, MemoVersionText};
use anyhow::{Context, Result, anyhow, bail};
use rusqlite::{Connection, OptionalExtension, params};
use std::io::{Read, Write};

/// Versions kept for a note, newest first.
pub(crate) const MAX_VERSIONS: i64 = 50;
/// Days a version is kept.
pub(crate) const VERSION_DAYS: i64 = 90;
/// Seconds between two versions of a note being typed.
const TYPING_SECS: i64 = 600;
/// Seconds between two versions kept because a save dropped a block of text.
const BLOCK_SECS: i64 = 60;
/// Bytes dropped by one save that make a block of any note: more than typing removes in a second.
const BLOCK_BYTES: usize = 500;
/// Bytes that make a block when they are at least half of the note.
const SMALL_BLOCK_BYTES: usize = 100;
/// Bytes read from a stored version at most (a body is refused over 1 MiB).
const MAX_TEXT_BYTES: u64 = 4 << 20;

/// What a save does to a note's body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BodyEdit {
    pub changed: bool,
    /// The body before was empty or only spaces.
    was_blank: bool,
    /// The save drops a passage of some size, that an undo no longer gives back once the note is closed.
    drops_block: bool,
}

impl BodyEdit {
    /// For a note that has no body yet.
    pub(super) const NEW: Self = Self { changed: true, was_blank: true, drops_block: false };

    /// What replacing `old` by `new` does. What is dropped is counted as the part of `old` between
    /// what both texts start and end with: exact for one edit, the span of the edits for several.
    fn between(old: &str, new: &str) -> Self {
        if old == new {
            return Self { changed: false, was_blank: false, drops_block: false };
        }
        let (a, b) = (old.as_bytes(), new.as_bytes());
        let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
        let dropped = a.len() - start - end;
        let drops_block = dropped >= BLOCK_BYTES || (dropped >= SMALL_BLOCK_BYTES && dropped * 2 >= a.len());
        Self { changed: true, was_blank: old.trim().is_empty(), drops_block }
    }
}

/// What the change `new` does to the stored body of `memo_id` (read in place, not copied).
pub(super) fn body_edit(t: &Connection, memo_id: i64, new: &str) -> rusqlite::Result<BodyEdit> {
    let edit = t
        .prepare_cached("SELECT body FROM memo_bodies WHERE memo_id=?1")?
        .query_row([memo_id], |r| Ok(BodyEdit::between(r.get_ref(0)?.as_str()?, new)))
        .optional()?;
    Ok(edit.unwrap_or(BodyEdit::NEW))
}

/// Keeps the text `edit` is about to replace, when the rules say so (`docs/contracts.md` §1,
/// `052`) or `always`, then trims the note's versions. Called before the body is written. `created_at`: the
/// note's, which a note just created is spaced from.
pub(super) fn keep_replaced(
    t: &Connection,
    memo_id: i64,
    edit: BodyEdit,
    reason: MemoVersionReason,
    always: bool,
    created_at: &str,
) -> Result<()> {
    if !edit.changed || edit.was_blank || !(always || due(t, memo_id, edit, reason, created_at)?) {
        return Ok(());
    }
    let (packed, chars) = t.prepare_cached("SELECT body FROM memo_bodies WHERE memo_id=?1")?.query_row([memo_id], |r| {
        let text = r.get_ref(0)?.as_str()?;
        Ok((pack(text), text.chars().count()))
    })?;
    let packed = packed?;
    let same: bool = t
        .prepare_cached("SELECT body = ?2 FROM memo_versions WHERE memo_id=?1 ORDER BY id DESC LIMIT 1")?
        .query_row(params![memo_id, packed], |r| r.get(0))
        .optional()?
        .unwrap_or(false);
    if same {
        // The newest version is this text already (an earlier version restored, then left again).
        return Ok(());
    }
    insert(t, memo_id, &packed, chars, None, reason)
}

/// Keeps `text`, last written at `written_at`, among the earlier texts of the note: it was one of its
/// texts on another device, and did not stay. Nothing for a blank one.
pub(super) fn keep_other(t: &Connection, memo_id: i64, text: &str, written_at: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    insert(t, memo_id, &pack(text)?, text.chars().count(), Some(written_at), MemoVersionReason::Device)
}

/// Writes a version, then trims the note's. `written_at`: when the text was last written, the note's own
/// `updated_at` when it is not given.
fn insert(t: &Connection, memo_id: i64, packed: &[u8], chars: usize, written_at: Option<&str>, reason: MemoVersionReason) -> Result<()> {
    t.prepare_cached(
        "INSERT INTO memo_versions (memo_id, saved_at, written_at, reason, chars, body) \
         SELECT id, ?2, coalesce(?6, updated_at), ?3, ?4, ?5 FROM memos WHERE id=?1",
    )?
    .execute(params![memo_id, crate::now_iso(), reason.as_str(), i64::try_from(chars)?, packed, written_at])?;
    t.prepare_cached(
        "DELETE FROM memo_versions WHERE memo_id=?1 AND (unixepoch(saved_at) < unixepoch() - ?3 \
           OR id <= (SELECT id FROM memo_versions WHERE memo_id=?1 ORDER BY id DESC LIMIT 1 OFFSET ?2))",
    )?
    .execute(params![memo_id, MAX_VERSIONS, VERSION_DAYS * 86_400])?;
    Ok(())
}

fn due(t: &Connection, memo_id: i64, edit: BodyEdit, reason: MemoVersionReason, created_at: &str) -> Result<bool> {
    if matches!(reason, MemoVersionReason::Ai | MemoVersionReason::Restore | MemoVersionReason::Conflict) {
        return Ok(true);
    }
    let newest: Option<(i64, String)> = t
        .prepare_cached("SELECT unixepoch() - unixepoch(saved_at), reason FROM memo_versions WHERE memo_id=?1 ORDER BY id DESC LIMIT 1")?
        .query_row([memo_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let from_elsewhere = matches!(reason, MemoVersionReason::Sync | MemoVersionReason::Device);
    // A negative age: the clock was set back since. Never a reason to wait for it to catch up.
    let past = |age: i64, wait: i64| !(0..wait).contains(&age);
    let Some((age, last)) = newest else {
        if edit.drops_block || from_elsewhere {
            return Ok(true);
        }
        let age: Option<i64> = t.prepare_cached("SELECT unixepoch() - unixepoch(?1)")?.query_row([created_at], |r| r.get(0))?;
        return Ok(age.is_none_or(|age| past(age, TYPING_SECS)));
    };
    // What was typed here before a file, or another device, replaces it: kept once, then spaced like typing (a
    // file may be saved every few seconds by the other application).
    let first = from_elsewhere && last != reason.as_str();
    Ok(first || past(age, TYPING_SECS) || (edit.drops_block && past(age, BLOCK_SECS)))
}

fn pack(text: &str) -> std::io::Result<Vec<u8>> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(text.as_bytes())?;
    z.finish()
}

pub(super) fn unpack(packed: &[u8]) -> std::io::Result<String> {
    let mut text = String::new();
    flate2::read::ZlibDecoder::new(packed).take(MAX_TEXT_BYTES).read_to_string(&mut text)?;
    Ok(text)
}

/// Whether `text` is an earlier text of the note `memo_id`, as far as its versions go back.
pub(super) fn had_text(t: &Connection, memo_id: i64, text: &str) -> Result<bool> {
    let mut st = t.prepare_cached("SELECT body FROM memo_versions WHERE memo_id=?1 AND chars=?2")?;
    let mut rows = st.query(params![memo_id, i64::try_from(text.chars().count())?])?;
    while let Some(r) = rows.next()? {
        if unpack(r.get_ref(0)?.as_blob()?).context("version illisible")? == text {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the note has versions: a blank one is then not deleted outright.
pub(super) fn has_versions(t: &Connection, memo_id: i64) -> rusqlite::Result<bool> {
    t.prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_versions WHERE memo_id=?1)")?.query_row([memo_id], |r| r.get(0))
}

const COLUMNS: &str = "v.id, v.saved_at, v.written_at, v.reason, v.chars";

fn version_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoVersion> {
    Ok(MemoVersion {
        id: r.get(0)?,
        saved_at: r.get(1)?,
        written_at: r.get(2)?,
        reason: MemoVersionReason::parse(&r.get::<_, String>(3)?).unwrap_or_default(),
        chars: r.get(4)?,
    })
}

/// Whether `memo_id` is a note outside the trash.
fn is_live(c: &Connection, memo_id: i64) -> rusqlite::Result<bool> {
    c.prepare_cached("SELECT EXISTS (SELECT 1 FROM memos WHERE id=?1 AND deleted_at IS NULL)")?.query_row([memo_id], |r| r.get(0))
}

impl Db {
    /// Whether `text` is an earlier text of the note `memo_id`, in the trash or not, as far as its versions go back.
    pub(crate) fn memo_had_text(&self, memo_id: i64, text: &str) -> Result<bool> {
        self.with(|c| Ok(had_text(c, memo_id, text)))?
    }

    /// The versions of the note `memo_id`, newest first, without their text (never read).
    pub(crate) fn memo_versions(&self, memo_id: i64) -> Result<Vec<MemoVersion>> {
        self.with(|c| {
            if !is_live(c, memo_id)? {
                return Ok(None);
            }
            let mut st = c.prepare_cached(&format!("SELECT {COLUMNS} FROM memo_versions v WHERE v.memo_id=?1 ORDER BY v.id DESC"))?;
            let rows = st.query_map([memo_id], version_row)?;
            Ok(Some(rows.collect::<rusqlite::Result<_>>()?))
        })?
        .ok_or_else(|| anyhow!("note introuvable"))
    }

    /// The version `id` of the note `memo_id`, with its text.
    pub(crate) fn memo_version(&self, memo_id: i64, id: i64) -> Result<MemoVersionText> {
        let found = self.with(|c| {
            if !is_live(c, memo_id)? {
                return Ok(None);
            }
            let version = c
                .prepare_cached(&format!("SELECT {COLUMNS}, v.body FROM memo_versions v WHERE v.memo_id=?1 AND v.id=?2"))?
                .query_row([memo_id, id], |r| Ok((version_row(r)?, r.get::<_, Vec<u8>>(5)?)))
                .optional()?;
            Ok(Some(version))
        })?;
        let (version, packed) = found.ok_or_else(|| anyhow!("note introuvable"))?.ok_or_else(|| anyhow!("version introuvable"))?;
        let body = self.text_since(memo_id, &unpack(&packed).context("version illisible")?)?;
        Ok(MemoVersionText { version, body })
    }

    /// Deletes every version of the note `memo_id`; its text stays. Returns how many.
    pub(crate) fn delete_memo_versions(&self, memo_id: i64) -> Result<usize> {
        self.try_tx(|t| {
            if !is_live(t, memo_id)? {
                bail!("note introuvable");
            }
            Ok(t.execute("DELETE FROM memo_versions WHERE memo_id=?1", [memo_id])?)
        })
    }

    /// Deletes the versions past their age, of every note (trashed ones included).
    pub(crate) fn purge_expired_memo_versions(&self) -> Result<usize> {
        self.with(|c| c.execute("DELETE FROM memo_versions WHERE unixepoch(saved_at) < unixepoch() - ?1", [VERSION_DAYS * 86_400]))
    }
}
