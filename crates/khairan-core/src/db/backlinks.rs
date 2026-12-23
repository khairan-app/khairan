//! The notes that cite something (« Cité dans », #1094), read from `memo_links`: a page of them,
//! and the stretch of a citing body around its reference, without reading the body into Rust.

use super::Db;
use super::links::MEMO_CONFIDENTIAL;
use super::memo_sync::in_scope_args;
use crate::memo_sync::wikilinks::NamedBy;
use crate::model::MemoCursor;
use anyhow::Result;
use rusqlite::{OptionalExtension, params_from_iter, types::Value};

/// The `kind` of a [`BacklinkRow`] whose note names the target with a wikilink. After every kind of
/// reference in the alphabet: a note with both is listed by its reference.
pub(crate) const WIKILINK: &str = "wikilink";

/// What a « Cité dans » list gathers, each scope read on the `(kind, target)` index of
/// `memo_links` (`memo_links_target`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BacklinkScope {
    /// The references of kind `kind` to one of `targets`, from any note but `except` (a note's
    /// own page: a note citing itself is not listed).
    Direct { kind: &'static str, targets: Vec<String>, except: Option<i64> },
    /// A note: the references to it, and the wikilinks that mean it in its linked folder
    /// ([`NamedBy`]), from any note but itself.
    Note { id: i64, named_by: Option<NamedBy> },
    /// A meeting: the references to it, to its actions and decisions (`<meeting>/<id>`, a range
    /// of the index, as `meetings::new_meeting_id` reads it) and to its extracts (those it holds
    /// now).
    Meeting(String),
}

impl BacklinkScope {
    /// The rows `(memo_id, ref)` of the scope, `ref` being `kind`, the unit separator and the
    /// target (neither holds a control character), and the arguments, numbered from `?1`.
    fn hits(&self) -> Result<(String, Vec<Value>)> {
        const REF: &str = "kind || char(31) || target";
        Ok(match self {
            BacklinkScope::Direct { kind, targets, except } => (
                format!(
                    "SELECT memo_id, {REF} FROM memo_links WHERE kind = ?1 AND target IN (SELECT value FROM json_each(?2)) \
                     AND memo_id IS NOT ?3"
                ),
                vec![
                    Value::Text((*kind).to_string()),
                    Value::Text(serde_json::to_string(targets)?),
                    except.map_or(Value::Null, Value::Integer),
                ],
            ),
            BacklinkScope::Note { id, named_by: None } => {
                return BacklinkScope::Direct { kind: "note", targets: vec![id.to_string()], except: Some(*id) }.hits();
            }
            BacklinkScope::Note { id, named_by: Some(by) } => (
                format!(
                    "SELECT memo_id, {REF} FROM memo_links WHERE kind = 'note' AND target = CAST(?1 AS TEXT) AND memo_id <> ?1 \
                     UNION ALL SELECT w.memo_id, '{WIKILINK}' || char(31) || w.typed FROM memo_wikilinks w JOIN memos m ON m.id = w.memo_id \
                       WHERE w.stem = ?2 AND w.target IN (SELECT value FROM json_each(?3)) AND w.memo_id <> ?1 AND {}",
                    in_scope_args("m", 4, 5)
                ),
                vec![
                    Value::Integer(*id),
                    Value::Text(by.stem.clone()),
                    Value::Text(serde_json::to_string(&by.targets)?),
                    by.project_id.map_or(Value::Null, Value::Integer),
                    by.folder_id.map_or(Value::Null, Value::Integer),
                ],
            ),
            BacklinkScope::Meeting(id) => (
                format!(
                    "SELECT memo_id, {REF} FROM memo_links WHERE kind = 'meeting' AND target = ?1 \
                     UNION ALL SELECT memo_id, {REF} FROM memo_links \
                       WHERE kind IN ('action', 'decision') AND target >= ?1 || '/' AND target < ?1 || '0' \
                     UNION ALL SELECT memo_id, {REF} FROM memo_links \
                       WHERE kind = 'extract' AND target IN (SELECT CAST(id AS TEXT) FROM live_extracts WHERE meeting_id = ?1)"
                ),
                vec![Value::Text(id.clone())],
            ),
        })
    }
}

/// A note of a « Cité dans » page, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BacklinkRow {
    pub memo_id: i64,
    pub title: String,
    pub first_line: String,
    pub created_at: String,
    pub updated_at: String,
    /// The note's flag or its project's (`links::MEMO_CONFIDENTIAL`).
    pub confidential: bool,
    /// One reference of the scope the note holds: its kind and target, or [`WIKILINK`] and the
    /// text between its brackets.
    pub kind: String,
    pub target: String,
}

/// Bytes read on each side of a reference to cut its line ([`Db::text_around`]): about a thousand
/// characters of text.
pub(crate) const AROUND_BYTES: i64 = 2_000;

impl Db {
    /// The notes citing what `scope` gathers, most recently changed first, `limit` of them after
    /// `after`, and how many there are in all. Reads no body: titles and first lines are stored.
    pub(crate) fn backlinks(&self, scope: &BacklinkScope, after: Option<&MemoCursor>, limit: i64) -> Result<(Vec<BacklinkRow>, i64)> {
        let (hits, mut args) = scope.hits()?;
        let total_sql = format!(
            "WITH hits(memo_id, ref) AS ({hits}) \
             SELECT count(DISTINCT hits.memo_id) FROM hits JOIN memos ON memos.id = hits.memo_id WHERE memos.deleted_at IS NULL"
        );
        let total_args = args.clone();
        let mut sql = format!(
            "WITH hits(memo_id, ref) AS ({hits}), cited AS (SELECT memo_id, min(ref) AS ref FROM hits GROUP BY memo_id) \
             SELECT memos.id, memos.title, memos.first_line, memos.created_at, memos.updated_at, {MEMO_CONFIDENTIAL}, cited.ref \
             FROM cited JOIN memos ON memos.id = cited.memo_id WHERE memos.deleted_at IS NULL"
        );
        if let Some(after) = after {
            args.push(Value::Text(after.updated_at.clone()));
            args.push(Value::Integer(after.id));
            let (at, id) = (args.len() - 1, args.len());
            sql.push_str(&format!(
                " AND unixepoch(memos.updated_at) <= unixepoch(?{at}) \
                  AND (unixepoch(memos.updated_at) < unixepoch(?{at}) OR memos.id < ?{id})"
            ));
        }
        args.push(Value::Integer(limit));
        sql.push_str(&format!(" ORDER BY unixepoch(memos.updated_at) DESC, memos.id DESC LIMIT ?{}", args.len()));
        self.with(|c| {
            let total: i64 = c.prepare(&total_sql)?.query_row(params_from_iter(total_args), |r| r.get(0))?;
            let mut st = c.prepare(&sql)?;
            let rows = st.query_map(params_from_iter(args), |r| {
                let cited: String = r.get(6)?;
                let (kind, target) = cited.split_once('\u{1f}').unwrap_or((cited.as_str(), ""));
                Ok(BacklinkRow {
                    memo_id: r.get(0)?,
                    title: r.get(1)?,
                    first_line: r.get(2)?,
                    created_at: r.get(3)?,
                    updated_at: r.get(4)?,
                    confidential: r.get(5)?,
                    kind: kind.to_string(),
                    target: target.to_string(),
                })
            })?;
            Ok((rows.collect::<rusqlite::Result<Vec<_>>>()?, total))
        })
    }

    /// The person targets the notes cite, without repeats (as typed: the core compares them as
    /// names, merges applied). Read on the index only.
    pub(crate) fn cited_person_targets(&self) -> Result<Vec<String>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT DISTINCT l.target FROM memo_links l JOIN memos m ON m.id = l.memo_id \
                 WHERE l.kind = 'person' AND m.deleted_at IS NULL",
            )?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect()
        })
    }

    /// The body of the note `memo_id` around the first `needle` it holds: at most
    /// [`AROUND_BYTES`] bytes on each side of it (whole characters), and the byte where the needle
    /// starts in that text. Found and cut by SQLite (`instr` and `substr` on the bytes, which need
    /// no walk over the characters): a 1 MiB body is never read into Rust. `None` when the body
    /// does not hold it.
    pub(crate) fn text_around(&self, memo_id: i64, needle: &str) -> Result<Option<(String, usize)>> {
        let found: Option<(Vec<u8>, i64)> = self.with(|c| {
            c.prepare_cached(
                "SELECT substr(b, max(1, p - ?3), min(p - 1, ?3) + ?4 + ?3), p - max(1, p - ?3) \
                 FROM (SELECT CAST(body AS BLOB) AS b, instr(CAST(body AS BLOB), CAST(?2 AS BLOB)) AS p \
                       FROM memo_bodies WHERE memo_id = ?1) WHERE p > 0",
            )?
            .query_row(rusqlite::params![memo_id, needle, AROUND_BYTES, i64::try_from(needle.len()).unwrap_or(i64::MAX)], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
        })?;
        let Some((bytes, at)) = found else { return Ok(None) };
        let at = usize::try_from(at)?;
        // The window may cut a character at either end: those bytes are left out.
        let lead = bytes.iter().take(3).take_while(|b| (0x80..0xC0).contains(*b)).count().min(at);
        let rest = &bytes[lead..];
        let valid = match std::str::from_utf8(rest) {
            Ok(text) => text,
            Err(e) => std::str::from_utf8(&rest[..e.valid_up_to()])?,
        };
        Ok(Some((valid.to_string(), at - lead)))
    }
}
