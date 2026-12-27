//! Notes outside meetings ("memos", issue #1081).

use super::Db;
use super::links::{INDEXED_KEY, MEMO_CONFIDENTIAL, PLAIN_LINES_KEY, Seeds, reindex_links, spread};
use super::memo_files::shas_of_memo;
use super::memo_lines::{memo_lines, memo_title_key};
use super::memo_versions::{body_edit, has_versions, keep_replaced};
use super::privacy::{Withdrawn, attach_memo, memo_has_text, memos_withdrawn, project_flags, set_memo_confidential};
use super::search::{extract_snippet, fts_query, leading_snippet, snippet_terms};
use super::tags::{TAGS_OF_MEMO, memo_has_tag, split};
use crate::inbound::links::search_text;
use crate::inbound::tags::filter_key;
use crate::model::*;
use crate::now_iso;
use anyhow::{Context, Result, anyhow, bail};
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter, types::Value};

/// Where a database keeps the bodies and the summaries of its notes. `steno mcp` opens a database
/// read-only and without migrating it ([`Db::open_read_only`]): one the app has not opened since an
/// update may be older than this version (as for `item_sources`, migration 033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MemoStore {
    /// Migration 035 and its one-time fill done: bodies in `memo_bodies`, summaries stored.
    Current,
    /// Migration 035 done, its fill not yet (`reindex_memos_once` did not finish), or its lines
    /// not yet rewritten as plain text (filled by 1.2.0): the stored summaries may be empty or
    /// marked, and are read from the bodies.
    Unfilled,
    /// Before migration 035: the body is still `memos.body`, no summary column.
    Legacy,
}

/// The [`MemoStore`] of the database `c`. A database opened to write is migrated and filled by
/// [`Db::open`] before anything reads it (and a new in-memory one has nothing to fill), so only a
/// read-only one is looked at.
pub(super) fn memo_store(c: &Connection) -> rusqlite::Result<MemoStore> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok(MemoStore::Current);
    }
    let bodies: bool =
        c.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'memo_bodies')", [], |r| r.get(0))?;
    if !bodies {
        return Ok(MemoStore::Legacy);
    }
    // Filled, and as plain text: a database 1.2.0 filled has its lines with their Markdown marks
    // until the app's next start rewrites them; its bodies are read until then.
    let filled: bool =
        c.query_row("SELECT count(*) = 2 FROM runtime WHERE key IN (?1, ?2)", [INDEXED_KEY, PLAIN_LINES_KEY], |r| r.get(0))?;
    Ok(if filled { MemoStore::Current } else { MemoStore::Unfilled })
}

/// What reads a memo's revision in the database `c`: the column, or `1` in a database opened
/// read-only before migration `037` ([`memo_store`]: `steno mcp` does not migrate), where no note
/// has been written since.
pub(super) fn revision_col(c: &Connection) -> rusqlite::Result<&'static str> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok("m.revision");
    }
    let has: bool = c.query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('memos') WHERE name = 'revision')", [], |r| r.get(0))?;
    Ok(if has { "m.revision" } else { "1" })
}

/// What reads a memo's `pinned_at` in the database `c` (#1171): the column, or `NULL` in a
/// database opened read-only before migration `044`.
pub(super) fn pinned_col(c: &Connection) -> rusqlite::Result<&'static str> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok("m.pinned_at");
    }
    let has: bool = c.query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('memos') WHERE name = 'pinned_at')", [], |r| r.get(0))?;
    Ok(if has { "m.pinned_at" } else { "NULL" })
}

/// Whether the database `c` has migration 045 (`memos.deleted_at`, #1169): always true when opened
/// to write, checked on a read-only database (`steno mcp`).
pub(super) fn has_deleted_at(c: &Connection) -> rusqlite::Result<bool> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok(true);
    }
    c.query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('memos') WHERE name = 'deleted_at')", [], |r| r.get(0))
}

/// What reads a memo's folder in the database `c` (#1221): the column, or `NULL` in a database
/// opened read-only before migration `046`.
pub(super) fn folder_col(c: &Connection) -> rusqlite::Result<&'static str> {
    Ok(if super::memo_folders::has_folders(c)? { "m.folder_id" } else { "NULL" })
}

/// What reads a note's day in the database `c` (#1178): the column, or `NULL` in a database opened
/// read-only before migration `056`.
pub(super) fn day_col(c: &Connection) -> rusqlite::Result<&'static str> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok("m.day");
    }
    let has: bool = c.query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('memos') WHERE name = 'day')", [], |r| r.get(0))?;
    Ok(if has { "m.day" } else { "NULL" })
}

/// `" AND m.deleted_at IS NULL"` when migration 045 is present, `""` on an older read-only DB.
pub(super) fn not_deleted_m(c: &Connection) -> rusqlite::Result<&'static str> {
    Ok(if has_deleted_at(c)? { " AND m.deleted_at IS NULL" } else { "" })
}

/// `" AND memos.deleted_at IS NULL"` when migration 045 is present, `""` on an older read-only DB.
pub(super) fn not_deleted_memos(c: &Connection) -> rusqlite::Result<&'static str> {
    Ok(if has_deleted_at(c)? { " AND memos.deleted_at IS NULL" } else { "" })
}

/// `SELECT` of the columns [`memo_row`] reads, tags included (one query, no lookup per memo), from
/// the memos `m` with their bodies. A memo without a body row reads as an empty body. `revision`:
/// what [`revision_col`] gives; `pinned`: what [`pinned_col`] gives (or `"NULL"` for MCP); `folder`:
/// what [`folder_col`] gives.
fn select_memos(store: MemoStore, revision: &str, pinned: &str, folder: &str) -> String {
    let (body, from) = match store {
        MemoStore::Legacy => ("m.body", "memos m"),
        MemoStore::Current | MemoStore::Unfilled => ("coalesce(b.body, '')", "memos m LEFT JOIN memo_bodies b ON b.memo_id = m.id"),
    };
    format!(
        "SELECT m.id, m.title, {body}, m.project_id, m.confidential, m.source, m.created_at, m.updated_at, {TAGS_OF_MEMO}, {revision}, {pinned}, {folder} \
         FROM {from}"
    )
}

/// The columns [`summary_row`] reads, from the memos `m`: never a body, but for a database whose
/// summaries are not stored yet ([`MemoStore`]). `revision`: what [`revision_col`] gives;
/// `pinned`: what [`pinned_col`] gives (or `"NULL"` for MCP); `deleted`: `"m.deleted_at"` for
/// trash queries or `"NULL"` for active lists; `folder`: what [`folder_col`] gives; `day`: what
/// [`day_col`] gives (or `"NULL"` for MCP).
pub(super) fn summary_cols(store: MemoStore, revision: &str, pinned: &str, deleted: &str, folder: &str, day: &str) -> String {
    let lines = match store {
        MemoStore::Current => "m.first_line, m.excerpt",
        MemoStore::Unfilled => "coalesce((SELECT body FROM memo_bodies WHERE memo_id = m.id), ''), NULL",
        MemoStore::Legacy => "m.body, NULL",
    };
    format!(
        "m.id, m.title, {lines}, m.project_id, m.confidential, m.source, m.created_at, m.updated_at, {TAGS_OF_MEMO}, {revision}, {pinned}, {deleted}, {folder}, {day}"
    )
}

/// A row of [`summary_cols`].
pub(super) fn summary_row(store: MemoStore) -> impl Fn(&Row<'_>) -> rusqlite::Result<MemoSummary> {
    move |r| {
        let (first_line, excerpt) = match store {
            MemoStore::Current => (r.get(2)?, r.get(3)?),
            MemoStore::Unfilled | MemoStore::Legacy => {
                let lines = memo_lines(&r.get::<_, String>(2)?);
                (lines.first_line, lines.excerpt)
            }
        };
        Ok(MemoSummary {
            id: r.get(0)?,
            title: r.get(1)?,
            first_line,
            excerpt,
            project_id: r.get(4)?,
            confidential: r.get(5)?,
            source: r.get(6)?,
            created_at: r.get(7)?,
            updated_at: r.get(8)?,
            tags: split(r.get(9)?),
            revision: r.get(10)?,
            pinned_at: r.get(11)?,
            deleted_at: r.get(12)?,
            folder_id: r.get(13)?,
            day: r.get(14)?,
        })
    }
}

/// The `WHERE` conditions of `f` but its paging (`after`, `offset`, `limit`) and order (`ranked`),
/// each starting with ` AND`, and their arguments: the one filter of the lists and of the count.
/// `fts_joined`: the query is a `MATCH` on a `memos_fts` joined to `m` (a ranked list), else a
/// subquery. `not_deleted`: `" AND m.deleted_at IS NULL"` when migration 045 is present, `""` on
/// an older read-only database. `None` when nothing can match (a query with no word to look for, a
/// `created_from` that is not an RFC 3339 date).
pub(super) fn memo_conditions(f: &MemoFilter, fts_joined: bool, not_deleted: &str) -> Option<(String, Vec<Value>)> {
    let mut sql = String::from(not_deleted);
    let mut args: Vec<Value> = Vec::new();
    if let Some(q) = f.query.as_deref() {
        // A query with no word to look for matches nothing, not everything.
        args.push(Value::Text(fts_query(q)?));
        if fts_joined {
            sql.push_str(&format!(" AND memos_fts MATCH ?{}", args.len()));
        } else {
            sql.push_str(&format!(" AND m.id IN (SELECT rowid FROM memos_fts WHERE memos_fts MATCH ?{})", args.len()));
        }
    }
    if let Some(p) = f.project_id {
        args.push(Value::Integer(p));
        sql.push_str(&format!(" AND m.project_id=?{}", args.len()));
    }
    if f.no_project {
        sql.push_str(" AND m.project_id IS NULL");
    }
    if let Some(folder) = f.folder_id {
        // The folder and its sub-folders: a walk of `memo_folders_parent` from the folder, then
        // the notes of each on `memos_folder`.
        args.push(Value::Integer(folder));
        sql.push_str(&format!(" AND m.folder_id IN ({})", super::memo_folders::subtree_sql(args.len())));
    }
    if let Some(key) = f.tag.as_deref().and_then(filter_key) {
        args.push(Value::Text(key));
        sql.push_str(&format!(" AND {}", memo_has_tag(args.len())));
    }
    if let Some(from) = f.created_from.as_deref() {
        // Instants, not strings: dates carry local offsets. Parsed here, not by SQLite, which
        // reads neither a lowercase `t` nor a leap second; a date that is not RFC 3339 matches
        // nothing (the core refuses it before).
        let from = khairan_protocol::parse_rfc3339(from)?;
        args.push(Value::Integer(from.timestamp().as_second()));
        sql.push_str(&format!(" AND unixepoch(m.created_at) >= ?{}", args.len()));
    }
    if f.public_only {
        sql.push_str(&format!(" AND {PUBLIC_MEMO}"));
    }
    Some((sql, args))
}

/// Pinned notes the first page of a list gives apart (`MemoPage::pinned`, #1171); those pinned
/// later stay in the list itself, in its order.
const PINNED_MAX: i64 = 200;

/// Whether the list `f` gives its pinned notes apart (`pins_first`, not a search, not
/// `public_only`), in a database that has pins (`pinned`: the column, `"NULL"` without).
fn splits_pins(f: &MemoFilter, pinned: &str) -> bool {
    f.pins_first && f.query.is_none() && !f.public_only && pinned != "NULL"
}

/// The last pinned note [`Db::list_pinned_memo_summaries`] gives apart for `f`, as
/// `(unixepoch(pinned_at), id)`, when [`PINNED_MAX`] of them or more match: the notes pinned after
/// it stay in the main list. `None` when fewer are pinned (every pinned note is given apart).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PinCutoff {
    at: i64,
    id: i64,
}

/// The statement of [`Db::list_memo_summaries`] for `f` and its arguments; `None` when nothing can
/// match. `cutoff`: the last pinned note given apart when there are [`PINNED_MAX`] or more.
#[expect(clippy::too_many_arguments, reason = "each column or condition is one a read-only older database may lack")]
fn summaries_query(
    f: &MemoFilter,
    store: MemoStore,
    revision: &str,
    pinned: &str,
    not_deleted: &str,
    folder: &str,
    day: &str,
    cutoff: Option<PinCutoff>,
) -> Option<(String, Vec<Value>)> {
    let ranked = f.ranked && f.query.is_some();
    let (mut conditions, mut args) = memo_conditions(f, ranked, not_deleted)?;
    if splits_pins(f, pinned) {
        // Unary `+` keeps SQLite walking the sort index (`memos_updated`, `memos_created`,
        // `memos_title_order`, or their project counterparts) instead of scanning a partial index.
        match cutoff {
            None => conditions.push_str(" AND +m.pinned_at IS NULL"),
            Some(PinCutoff { at, id }) => {
                // Only the pinned notes given apart leave the list: none is ever missing (#1171).
                args.push(Value::Integer(at));
                args.push(Value::Integer(id));
                let (a, i) = (args.len() - 1, args.len());
                conditions.push_str(&format!(
                    " AND (+m.pinned_at IS NULL OR unixepoch(m.pinned_at) > ?{a} OR (unixepoch(m.pinned_at) = ?{a} AND m.id > ?{i}))"
                ));
            }
        }
    }
    if f.group_day_notes && f.query.is_none() && !f.public_only && day != "NULL" {
        // The notes of the day are gathered apart (#1178), but a pinned one the pinned notes set
        // apart did not take stays here, as any pinned note. Unary `+`: as above.
        conditions.push_str(if splits_pins(f, pinned) {
            " AND (+m.day IS NULL OR +m.pinned_at IS NOT NULL)"
        } else {
            " AND +m.day IS NULL"
        });
    }
    let sort = effective_sort(f, store);
    let (from, order) = if ranked {
        ("memos_fts JOIN memos m ON m.id = memos_fts.rowid", "bm25(memos_fts), unixepoch(m.updated_at) DESC, m.id DESC")
    } else {
        ("memos m", sort_order_sql(sort))
    };
    let mut sql = format!("SELECT {} FROM {from} WHERE 1=1{conditions}", summary_cols(store, revision, pinned, "NULL", folder, day));
    push_paging(f, sort, order, &mut sql, &mut args);
    Some((sql, args))
}

/// The [`PinCutoff`] of the list `f`: the [`PINNED_MAX`]th pinned note it keeps, in pin order (the
/// `memos_pinned` index, or `memos_project_pinned`). `None` when fewer are pinned.
fn pin_cutoff(c: &Connection, f: &MemoFilter, not_deleted: &str) -> rusqlite::Result<Option<PinCutoff>> {
    let Some((conditions, mut args)) = memo_conditions(f, false, not_deleted) else { return Ok(None) };
    args.push(Value::Integer(PINNED_MAX - 1));
    c.prepare_cached(&format!(
        "SELECT unixepoch(m.pinned_at), m.id FROM memos m WHERE 1=1{conditions} AND m.pinned_at IS NOT NULL \
         ORDER BY unixepoch(m.pinned_at) ASC, m.id ASC LIMIT 1 OFFSET ?{}",
        args.len()
    ))?
    .query_row(params_from_iter(args.iter()), |r| Ok(PinCutoff { at: r.get(0)?, id: r.get(1)? }))
    .optional()
}

/// The lists' default order: the instant each note last changed, most recent first, then the highest
/// id. An instant, not the text of `updated_at`: it carries the local offset of when it was
/// written, and those strings do not sort across a clock change or a time zone (#1151). The
/// expression of the `memos_updated` and `memos_project_updated` indexes (migration `036`).
const RECENT_FIRST: &str = "unixepoch(m.updated_at) DESC, m.id DESC";
const CREATED_FIRST: &str = "unixepoch(m.created_at) DESC, m.id DESC";
const TITLE_ASC: &str = "m.title_key ASC, m.id ASC";

fn effective_sort(f: &MemoFilter, store: MemoStore) -> MemoSort {
    match f.sort.unwrap_or_default() {
        MemoSort::Title if store == MemoStore::Legacy => MemoSort::Updated,
        s => s,
    }
}

fn sort_order_sql(sort: MemoSort) -> &'static str {
    match sort {
        MemoSort::Updated => RECENT_FIRST,
        MemoSort::Created => CREATED_FIRST,
        MemoSort::Title => TITLE_ASC,
    }
}

/// Adds to `sql` the paging of `f` after its conditions: `after` (the notes after that one in the
/// chosen `sort` order), then `LIMIT` (none when unset) and `OFFSET`.
/// `order`: the `ORDER BY` to put between them.
fn push_paging(f: &MemoFilter, sort: MemoSort, order: &str, sql: &mut String, args: &mut Vec<Value>) {
    if let Some(after) = &f.after {
        match sort {
            MemoSort::Updated => {
                args.push(Value::Text(after.updated_at.clone()));
                args.push(Value::Integer(after.id));
                let (at, id) = (args.len() - 1, args.len());
                // `unixepoch(updated_at) <= ?` bounds the walk of the `memos_updated` index
                // (`memos_project_updated` for one project); the rest breaks ties.
                sql.push_str(&format!(
                    " AND unixepoch(m.updated_at) <= unixepoch(?{at}) AND (unixepoch(m.updated_at) < unixepoch(?{at}) OR m.id < ?{id})"
                ));
            }
            MemoSort::Created => {
                args.push(Value::Text(after.key.clone().unwrap_or_else(|| after.updated_at.clone())));
                args.push(Value::Integer(after.id));
                let (at, id) = (args.len() - 1, args.len());
                sql.push_str(&format!(
                    " AND unixepoch(m.created_at) <= unixepoch(?{at}) AND (unixepoch(m.created_at) < unixepoch(?{at}) OR m.id < ?{id})"
                ));
            }
            MemoSort::Title => {
                args.push(Value::Text(after.key.clone().unwrap_or_default()));
                args.push(Value::Integer(after.id));
                let (key, id) = (args.len() - 1, args.len());
                sql.push_str(&format!(" AND m.title_key >= ?{key} AND (m.title_key > ?{key} OR m.id > ?{id})"));
            }
        }
    }
    args.push(Value::Integer(f.limit.unwrap_or(-1)));
    sql.push_str(&format!(" ORDER BY {order} LIMIT ?{}", args.len()));
    args.push(Value::Integer(f.offset.unwrap_or(0)));
    sql.push_str(&format!(" OFFSET ?{}", args.len()));
}

/// The condition "the memo `m` may be read by a third-party tool (`steno mcp`)": not confidential,
/// and filed in no project or in an existing project that is not confidential (a memo's flag
/// already follows its project: this is a second lock). The one rule of [`Db::public_memo`] and of
/// [`MemoFilter::public_only`]. The unary `+` keeps SQLite off the `memos_confidential_project`
/// index: almost every note is public, so a list walks `memos_updated` in its order and stops at
/// the page instead of sorting every public note (`steno mcp` pages, #1111).
pub(super) const PUBLIC_MEMO: &str =
    "+m.confidential=0 AND (m.project_id IS NULL OR EXISTS (SELECT 1 FROM projects p WHERE p.id = m.project_id AND p.confidential=0))";

fn memo_row(r: &Row<'_>) -> rusqlite::Result<Memo> {
    Ok(Memo {
        id: r.get(0)?,
        title: r.get(1)?,
        body: r.get(2)?,
        project_id: r.get(3)?,
        confidential: r.get(4)?,
        source: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        tags: split(r.get(8)?),
        revision: r.get(9)?,
        rewrite: None,
        rewrite_pending: false,
        assist: None,
        assist_pending: false,
        pinned_at: r.get(10)?,
        folder_id: r.get(11)?,
    })
}

/// Whether the database has migration 040 (`memo_rewrites`): always true when opened to write,
/// checked on a read-only database (`steno mcp`).
fn has_memo_rewrites(c: &Connection) -> rusqlite::Result<bool> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok(true);
    }
    c.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'memo_rewrites')", [], |r| r.get(0))
}

fn load_memo_rewrite(c: &Connection, memo_id: i64) -> rusqlite::Result<Option<MemoRewrite>> {
    c.prepare_cached("SELECT body, base_revision, agent, created_at FROM memo_rewrites WHERE memo_id=?1")?
        .query_row([memo_id], |r| Ok(MemoRewrite { body: r.get(0)?, base_revision: r.get(1)?, agent: r.get(2)?, created_at: r.get(3)? }))
        .optional()
}

fn memo_rewrite_pending(c: &Connection, memo_id: i64) -> rusqlite::Result<bool> {
    c.prepare_cached("SELECT EXISTS (SELECT 1 FROM jobs WHERE memo_id=?1 AND type=?2 AND status IN ('pending','running'))")?
        .query_row(rusqlite::params![memo_id, JobKind::RewriteMemo], |r| r.get(0))
}

/// What dismissing a note's waiting AI proposal did.
#[derive(Debug, Default)]
pub(crate) struct Dismissed {
    /// A proposal or a job was removed.
    pub changed: bool,
    /// The jobs that were running: their runs are to be stopped.
    pub running: Vec<i64>,
}

/// Deletes the waiting proposal of `memo_id` from `table` (`memo_rewrites` or `memo_assists`) and
/// cancels its pending and running `kind` jobs.
fn dismiss_proposal(t: &rusqlite::Transaction<'_>, memo_id: i64, table: &str, kind: JobKind) -> Result<Dismissed> {
    let exists: bool = t.query_row("SELECT EXISTS (SELECT 1 FROM memos WHERE id=?1 AND deleted_at IS NULL)", [memo_id], |r| r.get(0))?;
    if !exists {
        bail!("note introuvable");
    }
    let deleted = t.execute(&format!("DELETE FROM {table} WHERE memo_id=?1"), [memo_id])?;
    let running = t
        .prepare_cached("SELECT id FROM jobs WHERE memo_id=?1 AND type=?2 AND status='running'")?
        .query_map(rusqlite::params![memo_id, kind], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    let cancelled = t.execute(
        "UPDATE jobs SET status='cancelled' WHERE memo_id=?1 AND type=?2 AND status IN ('pending','running')",
        rusqlite::params![memo_id, kind],
    )?;
    Ok(Dismissed { changed: deleted > 0 || cancelled > 0, running })
}

/// Refuses to save what `job` wrote unless this run of it is still running: the user dismissed its
/// proposal or asked for a new one meanwhile (the row was cancelled), or another run took it over.
pub(super) fn require_running(t: &rusqlite::Transaction<'_>, job: &Job) -> Result<()> {
    let running: bool = t
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM jobs WHERE id=?1 AND claim IS ?2 AND status='running')")?
        .query_row(rusqlite::params![job.id, job.claim], |r| r.get(0))?;
    if !running {
        return Err(crate::agents::AgentError::Cancelled.into());
    }
    Ok(())
}

/// [`Db::update_memo`] inside the caller's transaction.
pub(super) fn update_memo_in(t: &rusqlite::Transaction<'_>, id: i64, change: &MemoChange<'_>) -> Result<(MemoSummary, MemoWrite)> {
    let summary = format!(
        "SELECT {} FROM memos m WHERE m.id=?1",
        summary_cols(MemoStore::Current, "m.revision", "m.pinned_at", "NULL", "m.folder_id", "m.day")
    );
    let before = narrow(t, id)?.context("note introuvable")?;
    if change.base_revision.is_some_and(|base| base != before.revision) {
        return Err(crate::core::MemoConflict.into());
    }
    // The body first: a note may drop its last confidential reference and go public in the
    // same call. Neither the body nor the title is rewritten with the same value: the
    // full-text index would be updated for nothing.
    let mut body_changed = false;
    let mut links_changed = false;
    let mut refs_changed = false;
    let mut lines = None;
    if let Some(body) = change.body {
        let edit = body_edit(t, id, body)?;
        body_changed = edit.changed;
        if body_changed {
            // A change the user did not make to this note loses nothing they wrote.
            if !change.keep_date {
                keep_replaced(t, id, edit, change.replacing, change.always_kept, &before.created_at)?;
            }
            write_body(t, id, body)?;
            links_changed = reindex_links(t, id, body)?.changed;
            refs_changed = links_changed;
            lines = Some(memo_lines(body));
        }
    }
    // The summary columns follow the title and the body.
    let title = change.title.unwrap_or(&before.title);
    match &lines {
        Some(lines) => {
            let title_key = memo_title_key(title, &lines.first_line, &before.created_at);
            // An edit past the first lines leaves the summary as it is: not rewritten.
            t.prepare_cached(
                "UPDATE memos SET title=?2, first_line=?3, excerpt=?4, title_key=?5 \
                     WHERE id=?1 AND NOT (title=?2 AND first_line=?3 AND excerpt=?4 AND title_key=?5)",
            )?
            .execute(rusqlite::params![id, title, lines.first_line, lines.excerpt, title_key])?;
        }
        None if title != before.title => {
            let title_key = memo_title_key(title, &before.first_line, &before.created_at);
            t.prepare_cached("UPDATE memos SET title=?2, title_key=?3 WHERE id=?1")?.execute(rusqlite::params![id, title, title_key])?;
        }
        None => {}
    }
    // A folder takes the note to its project: the project rules (confidentiality included)
    // apply as for any project change, then the note goes into the folder.
    let folder_project = match change.folder_id {
        Some(Some(f)) => {
            let p = super::memo_folders::folder_project(t, f)?;
            if change.project_id.is_some_and(|wanted| wanted != p) {
                bail!("ce dossier n'est pas dans ce projet");
            }
            Some(p)
        }
        _ => None,
    };
    if let Some(project) = folder_project.or(change.project_id) {
        attach_memo(t, id, project)?;
    }
    if let Some(folder) = change.folder_id {
        t.prepare_cached("UPDATE memos SET folder_id=?2 WHERE id=?1 AND folder_id IS NOT ?2")?.execute(rusqlite::params![id, folder])?;
    }
    if let Some(on) = change.confidential {
        links_changed |= set_memo_confidential(t, id, on)?;
    }
    let moved = narrow(t, id)?.context("note introuvable")?;
    // Flags only go up, and every other change of what the spread reads (a meeting, a
    // project) runs it in its own transaction: without a new reference and without this
    // note becoming confidential, it would flag nothing.
    let became_secret = (!before.confidential && moved.confidential) || (!before.secret && moved.secret);
    let flagged = if links_changed || became_secret { spread(t, &Seeds::memo(id))? } else { Vec::new() };
    let after = if flagged.contains(&id) { narrow(t, id)?.context("note introuvable")? } else { moved };
    let changed =
        body_changed || (&before.title, before.project_id, before.confidential) != (&after.title, after.project_id, after.confidential);
    let folder_moved = before.folder_id != after.folder_id;
    if changed {
        // One step for the whole call, whatever the project move, the confidential switch or
        // the spread raised on the way: a client that knows `before.revision` and gets this
        // one back knows no other write came in between.
        t.prepare_cached("UPDATE memos SET updated_at=CASE WHEN ?4 THEN updated_at ELSE ?2 END, revision=?3 WHERE id=?1")?
            .execute(rusqlite::params![id, now_iso(), before.revision + 1, change.keep_date])?;
    }
    let summary = t.prepare_cached(&summary)?.query_row([id], summary_row(MemoStore::Current))?;
    // What turned confidential: the notes the spread flagged, and this one when its switch or
    // its project made it so (the spread only flags a note through what it cites).
    let flagged_others = flagged.iter().any(|&f| f != id);
    let mut made = flagged;
    if became_secret && !made.contains(&id) {
        made.push(id);
    }
    // This note could not have been read by an agent if it was confidential already (its
    // project's flag included), or had no text before the change (it may have just got some).
    let unread = if made.contains(&id)
        && (before.secret || (before.title.trim().is_empty() && before.first_line.is_empty() && !memo_has_text(t, id)?))
    {
        vec![id]
    } else {
        Vec::new()
    };
    let raised = memos_withdrawn(t, &made, &[], &unread)?;
    Ok((
        summary,
        MemoWrite {
            changed,
            moved: folder_moved,
            body_changed,
            flagged_others,
            links_changed: refs_changed,
            withdrawn: Withdrawn::notes(made, Vec::new(), raised),
        },
    ))
}

/// [`Db::insert_imported_memo`] inside the caller's transaction (also used by the folder sync,
/// which records the note's sync row in the same transaction). `id`: the number it takes, if not the next.
pub(super) fn insert_imported_in(t: &rusqlite::Transaction<'_>, m: &ImportedMemo<'_>, id: Option<i64>) -> Result<(i64, Withdrawn)> {
    let imported_at = now_iso();
    if let Some(f) = m.folder_id {
        super::memo_folders::check_folder_in(t, f, m.project_id)?;
    }
    let in_secret_project = match m.project_id {
        Some(p) => {
            let (secret, archived) = project_flags(t, p)?.context("projet introuvable")?;
            if archived {
                bail!("ce projet est archivé");
            }
            secret
        }
        None => false,
    };
    let confidential = m.confidential || in_secret_project;
    let lines = memo_lines(m.body);
    let title_key = memo_title_key(m.title, &lines.first_line, m.created_at);
    t.execute(
        "INSERT INTO memos (title, project_id, confidential, source, created_at, updated_at, first_line, excerpt, title_key, folder_id, id) \
         VALUES (?1,?2,?3,'imported',?4,?5,?6,?7,?8,?9,?10)",
        rusqlite::params![
            m.title,
            m.project_id,
            confidential,
            m.created_at,
            m.updated_at,
            lines.first_line,
            lines.excerpt,
            title_key,
            m.folder_id,
            id
        ],
    )?;
    let id = t.last_insert_rowid();
    t.execute(
        "INSERT INTO memo_bodies (memo_id, body, search_body) VALUES (?1,?2,?3)",
        rusqlite::params![id, m.body, search_text(m.body)],
    )?;
    if !m.tags.is_empty() {
        super::tags::add_memo_tags(t, id, m.tags, false)?;
    }
    t.execute(
        "INSERT INTO memo_origins (memo_id, source_path, content_sha256, imported_at) VALUES (?1,?2,?3,?4)",
        rusqlite::params![id, m.source_path, m.content_sha256, imported_at],
    )?;
    let links = reindex_links(t, id, m.body)?;
    // Avoid a full graph spread on every imported note (O(N^2) on large confidential
    // vaults): only spread when this note cites something confidential or an existing note
    // already cited this newly-assigned id.
    let cited_ahead = confidential
        && t.prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_links WHERE kind='note' AND target=?1)")?
            .query_row([id.to_string()], |r| r.get::<_, bool>(0))?;
    let flagged = if links.any_confidential || cited_ahead { spread(t, &Seeds::memo(id))? } else { Vec::new() };
    let others: Vec<i64> = flagged.into_iter().filter(|&f| f != id).collect();
    let raised = memos_withdrawn(t, &others, &[], &[])?;
    Ok((id, Withdrawn::notes(others, Vec::new(), raised)))
}

/// Whether the database has migration 043 (`memo_assists`): always true when opened to write,
/// checked on a read-only database (`steno mcp`).
fn has_memo_assists(c: &Connection) -> rusqlite::Result<bool> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok(true);
    }
    c.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'memo_assists')", [], |r| r.get(0))
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredAssistPayload {
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    links: Vec<AssistLinkSuggestion>,
    #[serde(default)]
    actions: Vec<AssistActionItem>,
}

fn load_memo_assist(c: &Connection, memo_id: i64) -> rusqlite::Result<Option<MemoAssist>> {
    c.prepare_cached(
        "SELECT action, selection, original, payload_json, base_revision, agent, created_at FROM memo_assists WHERE memo_id=?1",
    )?
    .query_row([memo_id], |r| {
        let action: String = r.get(0)?;
        let selection: Option<String> = r.get(1)?;
        let original: String = r.get(2)?;
        let payload_json: String = r.get(3)?;
        let base_revision: i64 = r.get(4)?;
        let agent: String = r.get(5)?;
        let created_at: String = r.get(6)?;
        let Some(action) = MemoAssistAction::parse(&action) else { return Ok(None) };
        let payload: StoredAssistPayload =
            serde_json::from_str(&payload_json).unwrap_or(StoredAssistPayload { text: None, links: Vec::new(), actions: Vec::new() });
        Ok(Some(MemoAssist {
            action,
            selection,
            original,
            text: payload.text,
            links: payload.links,
            actions: payload.actions,
            base_revision,
            agent,
            created_at,
        }))
    })
    .optional()
    .map(Option::flatten)
}

fn memo_assist_pending(c: &Connection, memo_id: i64) -> rusqlite::Result<bool> {
    c.prepare_cached("SELECT EXISTS (SELECT 1 FROM jobs WHERE memo_id=?1 AND type=?2 AND status IN ('pending','running'))")?
        .query_row(rusqlite::params![memo_id, JobKind::AssistMemo], |r| r.get(0))
}

/// Safe public candidate sent to the agent for the ✨ « Link » action (#1101).
/// Carries ONLY explicit non-confidential titles/names, kinds and optional dates — NEVER note
/// bodies, untitled notes' first lines, transcript text, or people known only from confidential
/// meetings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SafeAssistCandidate {
    pub kind: LinkKind,
    pub target: String,
    pub title: String,
    pub date: Option<String>,
    pub project_id: Option<i64>,
}

/// A memo to insert ([`Db::insert_memo_flagging`]).
#[derive(Debug, Clone)]
pub(crate) struct NewMemo<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub project_id: Option<i64>,
    pub confidential: bool,
    pub source: &'a str,
}

/// A memo imported from an external file, folder or archive ([`Db::insert_imported_memo`], #1096).
/// Dates are already normalized to RFC 3339 and tags already cleaned and bounded.
#[derive(Debug, Clone)]
pub(crate) struct ImportedMemo<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub project_id: Option<i64>,
    pub confidential: bool,
    pub created_at: &'a str,
    pub updated_at: &'a str,
    pub tags: &'a [String],
    pub source_path: &'a str,
    pub content_sha256: &'a str,
    /// The folder matching its path in the import (#1221), one of `project_id`'s.
    pub folder_id: Option<i64>,
}

/// What [`Db::update_memo`] changes; `None` leaves a field as it is.
#[derive(Debug, Clone, Default)]
pub(crate) struct MemoChange<'a> {
    pub title: Option<&'a str>,
    pub body: Option<&'a str>,
    /// `Some(None)`: out of any project. A note whose project changes leaves its folder, unless
    /// `folder_id` puts it in one of the new project's.
    pub project_id: Option<Option<i64>>,
    /// `Some(Some(folder))`: into that folder, and into its project (#1221); `Some(None)`: out of any
    /// folder, at the root of the note's project.
    pub folder_id: Option<Option<i64>>,
    pub confidential: Option<bool>,
    /// The revision the change was made on: refused, nothing changed, when the note's is another
    /// ([`crate::core::MemoConflict`]). `None` changes the note whatever its revision.
    pub base_revision: Option<i64>,
    /// The note keeps its `updated_at` (its revision is raised all the same): a change the user did
    /// not make to that note, which stays at its place in the lists.
    pub keep_date: bool,
    /// What replaces the body: decides whether the text replaced is kept as a version (#1168).
    /// Never with `keep_date`.
    pub replacing: MemoVersionReason,
    /// The text replaced is kept, however lately another one was.
    pub always_kept: bool,
}

/// What [`Db::update_memo`] did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MemoWrite {
    /// The note's title, body, project or flag changed (its `updated_at` moved).
    pub changed: bool,
    /// The note's folder changed (#1221). Alone, it moves neither `updated_at` nor `revision`: a
    /// place in the tree is not the note's content.
    pub moved: bool,
    /// The body changed.
    pub body_changed: bool,
    /// Other notes were made confidential because they cite this one (`links::spread`).
    pub flagged_others: bool,
    /// The note's references changed (`memo_links`: one added, removed, or flagged): what cites
    /// what may have changed (`MemosChanged::links_changed`).
    pub links_changed: bool,
    /// The notes the change made confidential, this one included (its switch, its project, what
    /// it cites): their jobs were cancelled with it, and the core stops their runs
    /// (`Inner::stop_runs`).
    pub withdrawn: Withdrawn,
}

/// What [`Db::insert_memo_flagging`] did.
#[derive(Debug)]
pub(crate) struct MemoInserted {
    pub memo: Memo,
    /// The note cites something (it has `memo_links` rows).
    pub cites: bool,
    /// Other notes made confidential because they already cited its id (`links::spread`): their
    /// jobs were cancelled with it, and the core stops their runs (`Inner::stop_runs`).
    pub withdrawn: Withdrawn,
}

/// What [`Db::trash_memos`] did, each list in the order given.
#[derive(Debug, Default)]
pub(crate) struct MemosTrashed {
    /// Moved to the trash.
    pub trashed: Vec<i64>,
    /// Blank notes deleted outright (nothing to restore).
    pub removed: Vec<i64>,
    /// Unknown, or already in the trash: left alone.
    pub missing: Vec<i64>,
    /// What the deletion withdrew, for the core to stop the notes' runs.
    pub withdrawn: Withdrawn,
}

/// What [`Db::move_memos`] did, each list in the order given.
#[derive(Debug, Default)]
pub(crate) struct MemosMoved {
    /// Now at the destination (those already there included).
    pub moved: Vec<i64>,
    /// Unknown, or in the trash: left alone.
    pub missing: Vec<i64>,
    /// At least one note changed place or project.
    pub changed: bool,
    /// Other notes were made confidential because they cite a moved one (`links::spread`).
    pub flagged_others: bool,
    /// The notes the moves made confidential, for the core to stop their runs.
    pub withdrawn: Withdrawn,
}

/// What [`Db::delete_memo_with_files`] removed.
#[derive(Debug)]
pub(crate) struct MemoDeleted {
    /// SHA-256 of the deleted note's attachments, still on disk until [`Db::release_memo_files`].
    pub files: Vec<String>,
    /// What the deletion withdrew, for the core to stop the note's runs.
    pub withdrawn: Withdrawn,
}

/// What [`Db::update_memo`] reads of a memo before and after the change: never its body.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Narrow {
    title: String,
    project_id: Option<i64>,
    confidential: bool,
    /// The note's flag or its project's (`links::MEMO_CONFIDENTIAL`).
    secret: bool,
    first_line: String,
    created_at: String,
    revision: i64,
    folder_id: Option<i64>,
}

fn narrow(t: &Connection, id: i64) -> rusqlite::Result<Option<Narrow>> {
    t.prepare_cached(&format!(
        "SELECT title, project_id, confidential <> 0, {MEMO_CONFIDENTIAL}, first_line, created_at, revision, folder_id \
         FROM memos WHERE id=?1 AND deleted_at IS NULL"
    ))?
    .query_row([id], |r| {
        Ok(Narrow {
            title: r.get(0)?,
            project_id: r.get(1)?,
            confidential: r.get(2)?,
            secret: r.get(3)?,
            first_line: r.get(4)?,
            created_at: r.get(5)?,
            revision: r.get(6)?,
            folder_id: r.get(7)?,
        })
    })
    .optional()
}

/// Writes a body that differs from the memo's, and its `search_body` only when that differs too
/// (an edit of a reference's address only leaves the full-text index alone). A memo without a body
/// row (never written by the core) gets one.
pub(super) fn write_body(t: &Connection, id: i64, body: &str) -> rusqlite::Result<()> {
    let search = search_text(body);
    let both = t
        .prepare_cached("UPDATE memo_bodies SET body=?2, search_body=?3 WHERE memo_id=?1 AND search_body <> ?3")?
        .execute(rusqlite::params![id, body, search])?;
    if both == 0 && t.prepare_cached("UPDATE memo_bodies SET body=?2 WHERE memo_id=?1")?.execute(rusqlite::params![id, body])? == 0 {
        t.prepare_cached("INSERT INTO memo_bodies (memo_id, body, search_body) VALUES (?1, ?2, ?3)")?
            .execute(rusqlite::params![id, body, search])?;
    }
    Ok(())
}

/// Writes the title of the memo `id` and its summary columns (`first_line`, `excerpt`,
/// `title_key`) for `title` and `body`; nothing when none of them changes (the full-text index is
/// not touched for a title written again either).
pub(super) fn write_summary(t: &Connection, id: i64, title: &str, body: &str, created_at: &str) -> rusqlite::Result<()> {
    let lines = memo_lines(body);
    let title_key = memo_title_key(title, &lines.first_line, created_at);
    t.prepare_cached(
        "UPDATE memos SET title=?2, first_line=?3, excerpt=?4, title_key=?5 \
         WHERE id=?1 AND NOT (title=?2 AND first_line=?3 AND excerpt=?4 AND title_key=?5)",
    )?
    .execute(rusqlite::params![id, title, lines.first_line, lines.excerpt, title_key])?;
    Ok(())
}

/// The summary of the live memo `id` inside the caller's transaction (a database opened to write).
pub(super) fn memo_summary_in(c: &Connection, id: i64) -> rusqlite::Result<MemoSummary> {
    c.prepare_cached(&format!(
        "SELECT {} FROM memos m WHERE m.id=?1 AND m.deleted_at IS NULL",
        summary_cols(MemoStore::Current, "m.revision", "m.pinned_at", "NULL", "m.folder_id", "m.day")
    ))?
    .query_row([id], summary_row(MemoStore::Current))
}

impl Db {
    /// [`Db::insert_memo_flagging`] without the flag, for the tests.
    #[cfg(test)]
    pub(crate) fn insert_memo(&self, m: &NewMemo<'_>) -> Result<Memo> {
        Ok(self.insert_memo_flagging(m)?.memo)
    }

    /// Inserts a memo. Refused for an unknown or archived project, as for a meeting; a memo filed
    /// in a confidential project is confidential from the start. Returns it, whether it cites
    /// anything, and the other notes it made confidential: notes that already cited its id (typed
    /// ahead), when it is confidential (their jobs were cancelled with it; the new note was never
    /// public).
    pub(crate) fn insert_memo_flagging(&self, m: &NewMemo<'_>) -> Result<MemoInserted> {
        self.insert_memo_in(m, None)
    }

    /// [`Db::insert_memo_flagging`] into `folder` (#1221), which must be one of `m.project_id`'s
    /// (« ce dossier n'est pas dans ce projet » otherwise).
    pub(crate) fn insert_memo_in(&self, m: &NewMemo<'_>, folder: Option<i64>) -> Result<MemoInserted> {
        self.insert_memo_once(m, folder, None)
    }

    /// The note made from `origin` ([`Db::insert_memo_once`]), and whether it is not in the trash.
    pub(crate) fn memo_of_share(&self, origin: &str) -> Result<Option<(i64, bool)>> {
        self.with(|c| {
            c.prepare_cached(
                "SELECT m.id, m.deleted_at IS NULL FROM memo_origins o JOIN memos m ON m.id = o.memo_id \
                 WHERE o.source_path=?1 ORDER BY o.memo_id LIMIT 1",
            )?
            .query_row([origin], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
        })
    }

    /// [`Db::insert_memo_in`], recording in the same transaction what the note is made from.
    pub(crate) fn insert_memo_once(&self, m: &NewMemo<'_>, folder: Option<i64>, origin: Option<&str>) -> Result<MemoInserted> {
        let now = now_iso();
        let (id, others, cites, raised) = self.try_tx(|t| {
            if let Some(f) = folder {
                super::memo_folders::check_folder_in(t, f, m.project_id)?;
            }
            let in_secret_project = match m.project_id {
                Some(p) => {
                    let (secret, archived) = project_flags(t, p)?.context("projet introuvable")?;
                    if archived {
                        bail!("ce projet est archivé");
                    }
                    secret
                }
                None => false,
            };
            let confidential = m.confidential || in_secret_project;
            let lines = memo_lines(m.body);
            let title_key = memo_title_key(m.title, &lines.first_line, &now);
            t.execute(
                "INSERT INTO memos (title, project_id, confidential, source, created_at, updated_at, first_line, excerpt, title_key, folder_id) \
                 VALUES (?1,?2,?3,?4,?5,?5,?6,?7,?8,?9)",
                rusqlite::params![m.title, m.project_id, confidential, m.source, now, lines.first_line, lines.excerpt, title_key, folder],
            )?;
            let id = t.last_insert_rowid();
            t.execute(
                "INSERT INTO memo_bodies (memo_id, body, search_body) VALUES (?1,?2,?3)",
                rusqlite::params![id, m.body, search_text(m.body)],
            )?;
            if let Some(origin) = origin {
                t.execute(
                    "INSERT INTO memo_origins (memo_id, source_path, content_sha256, imported_at) VALUES (?1,?2,'',?3)",
                    rusqlite::params![id, origin, now],
                )?;
            }
            let links = reindex_links(t, id, m.body)?;
            // A note that cites confidential content becomes confidential, and a confidential one
            // flags the notes that already cited its id (typed ahead). A public note citing nothing
            // confidential changes no flag.
            let flagged = if links.any_confidential || confidential { spread(t, &Seeds::memo(id))? } else { Vec::new() };
            let others: Vec<i64> = flagged.into_iter().filter(|&f| f != id).collect();
            let raised = memos_withdrawn(t, &others, &[], &[])?;
            Ok((id, others, links.changed, raised))
        })?;
        Ok(MemoInserted {
            memo: self.memo(id)?.ok_or_else(|| anyhow!("note introuvable"))?,
            cites,
            withdrawn: Withdrawn::notes(others, Vec::new(), raised),
        })
    }

    /// Copies the live memo `src` into a new unpinned memo titled `title` (#1171), all or nothing:
    /// its body, tags, project and confidentiality, and its attachments. Each attachment gets a new
    /// row naming the same stored content (files are kept by SHA-256), and the body's
    /// `steno:file/<id>` references to them are rewritten to the copy's ids: a reference only
    /// resolves for its own note, and the file stays on disk while either note names it. Refused,
    /// nothing written, for an unknown or trashed note and a note of an archived project. Returns
    /// what [`Db::insert_memo_flagging`] returns.
    pub(crate) fn duplicate_memo(&self, src: i64, title: &str, tags: &[String]) -> Result<MemoInserted> {
        let now = now_iso();
        let (id, others, cites, raised) = self.try_tx(|t| {
            let found: Option<(Option<i64>, bool, String, Option<i64>)> = t
                .query_row(
                    "SELECT m.project_id, m.confidential <> 0, COALESCE(b.body, ''), m.folder_id FROM memos m \
                     LEFT JOIN memo_bodies b ON b.memo_id = m.id WHERE m.id=?1 AND m.deleted_at IS NULL",
                    [src],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            // The copy goes in the same folder (#1221).
            let Some((project_id, flag, body, folder_id)) = found else { bail!("note introuvable") };
            let in_secret_project = match project_id {
                Some(p) => {
                    let (secret, archived) = project_flags(t, p)?.context("projet introuvable")?;
                    if archived {
                        bail!("ce projet est archivé");
                    }
                    secret
                }
                None => false,
            };
            let confidential = flag || in_secret_project;
            t.execute(
                "INSERT INTO memos (title, project_id, confidential, source, created_at, updated_at, first_line, excerpt, title_key, folder_id) \
                 VALUES (?1,?2,?3,'typed',?4,?4,'','','',?5)",
                rusqlite::params![title, project_id, confidential, now, folder_id],
            )?;
            let id = t.last_insert_rowid();
            let ids = super::memo_files::copy_files(t, src, id, &now)?;
            let body = super::memo_files::with_copied_files(body, &ids);
            t.execute(
                "INSERT INTO memo_bodies (memo_id, body, search_body) VALUES (?1,?2,?3)",
                rusqlite::params![id, body, search_text(&body)],
            )?;
            write_summary(t, id, title, &body, &now)?;
            if !tags.is_empty() {
                super::tags::add_memo_tags(t, id, tags, false)?;
            }
            let links = reindex_links(t, id, &body)?;
            super::embeds::copy_embeds(t, src, id, &ids)?;
            let flagged = if links.any_confidential || confidential { spread(t, &Seeds::memo(id))? } else { Vec::new() };
            let others: Vec<i64> = flagged.into_iter().filter(|&f| f != id).collect();
            let raised = memos_withdrawn(t, &others, &[], &[])?;
            Ok((id, others, links.changed, raised))
        })?;
        Ok(MemoInserted {
            memo: self.memo(id)?.ok_or_else(|| anyhow!("note introuvable"))?,
            cites,
            withdrawn: Withdrawn::notes(others, Vec::new(), raised),
        })
    }

    /// The id of the live memo already imported from `(source_path, content_sha256)`, if any
    /// (#1096). A trashed note does not count (#1169): importing its file again makes a new note,
    /// and the trashed one keeps its origin, so restoring it gives it back as it was.
    pub(crate) fn memo_by_origin(&self, source_path: &str, content_sha256: &str) -> Result<Option<i64>> {
        self.with(|c| {
            c.prepare_cached(
                "SELECT o.memo_id FROM memo_origins o JOIN memos m ON m.id = o.memo_id \
                 WHERE o.source_path=?1 AND o.content_sha256=?2 AND m.deleted_at IS NULL ORDER BY o.memo_id LIMIT 1",
            )?
            .query_row(rusqlite::params![source_path, content_sha256], |r| r.get(0))
            .optional()
        })
    }

    /// Inserts an imported memo in one transaction, preserving its exact RFC 3339 `created_at` and
    /// `updated_at`, setting its cleaned tags, and recording its `memo_origins` row (#1096).
    /// Returns the created memo id and any withdrawn notes (when a pre-existing note had already
    /// typed a `steno:note/<id>` link to this new id and the imported memo is confidential).
    pub(crate) fn insert_imported_memo(&self, m: &ImportedMemo<'_>) -> Result<(i64, Withdrawn)> {
        self.try_tx(|t| insert_imported_in(t, m, None))
    }

    /// Rewrites an imported memo's body after pass-2 link and attachment resolution, updating its
    /// summary columns, full-text index and `memo_links` WITHOUT changing `updated_at` (#1096).
    pub(crate) fn rewrite_imported_memo_body(&self, memo_id: i64, title: &str, body: &str, created_at: &str) -> Result<Withdrawn> {
        self.try_tx(|t| {
            write_body(t, memo_id, body)?;
            write_summary(t, memo_id, title, body, created_at)?;
            let links = reindex_links(t, memo_id, body)?;
            if links.any_confidential {
                let flagged = spread(t, &Seeds::memo(memo_id))?;
                let others: Vec<i64> = flagged.into_iter().filter(|&f| f != memo_id).collect();
                let raised = memos_withdrawn(t, &others, &[], &[])?;
                return Ok(Withdrawn::notes(others, Vec::new(), raised));
            }
            Ok(Withdrawn::default())
        })
    }

    pub fn memo(&self, id: i64) -> Result<Option<Memo>> {
        self.with(|c| {
            let not_deleted = not_deleted_m(c)?;
            let Some(mut m) = c
                .query_row(
                    &format!(
                        "{} WHERE m.id=?1{not_deleted}",
                        select_memos(memo_store(c)?, revision_col(c)?, pinned_col(c)?, folder_col(c)?)
                    ),
                    [id],
                    memo_row,
                )
                .optional()?
            else {
                return Ok(None);
            };
            if has_memo_rewrites(c)? {
                m.rewrite = load_memo_rewrite(c, id)?;
                m.rewrite_pending = memo_rewrite_pending(c, id)?;
            }
            if has_memo_assists(c)? {
                m.assist = load_memo_assist(c, id)?;
                m.assist_pending = memo_assist_pending(c, id)?;
            }
            Ok(Some(m))
        })
    }

    /// Saves a waiting AI rewrite proposal for `memo_id` (#1084), replacing any older proposal,
    /// only if `scope` is still readable (dropped atomically if the note turned confidential during
    /// a remote run or was deleted) and `job`, the run that wrote it, is still running: a proposal
    /// the user dismissed, or replaced by a newer request, while it was being written is dropped.
    pub(crate) fn save_memo_rewrite(
        &self,
        memo_id: i64,
        job: &Job,
        scope: &crate::core::RunScope,
        body: &str,
        base_revision: i64,
        agent: &str,
    ) -> Result<()> {
        self.try_tx(|t| {
            require_running(t, job)?;
            super::privacy::require_readable(t, scope)?;
            t.execute(
                "INSERT INTO memo_rewrites (memo_id, body, base_revision, agent, created_at) VALUES (?1,?2,?3,?4,?5) \
                 ON CONFLICT(memo_id) DO UPDATE SET body=excluded.body, base_revision=excluded.base_revision, \
                 agent=excluded.agent, created_at=excluded.created_at",
                rusqlite::params![memo_id, body, base_revision, agent, now_iso()],
            )?;
            Ok(())
        })
    }

    /// Removes the waiting rewrite proposal of `memo_id` and cancels any pending or running
    /// `rewrite_memo` job for it. The core stops the runs of the jobs it returns as running
    /// ([`Dismissed::running`]); their answer could no longer be saved anyway ([`Db::save_memo_rewrite`]).
    pub(crate) fn dismiss_memo_rewrite(&self, memo_id: i64) -> Result<Dismissed> {
        self.try_tx(|t| dismiss_proposal(t, memo_id, "memo_rewrites", JobKind::RewriteMemo))
    }

    /// Applies the waiting rewrite proposal of `memo_id` to the note's body and removes the
    /// proposal, in one transaction. Refuses with [`crate::core::MemoConflict`], nothing changed,
    /// when the note was edited since the proposal was written (its `base_revision` is no longer
    /// the note's revision: the proposal would overwrite those edits), or when `base_revision` is
    /// given and differs from the note's revision (#1152).
    pub(crate) fn accept_memo_rewrite(&self, memo_id: i64, base_revision: Option<i64>) -> Result<(MemoSummary, MemoWrite)> {
        self.try_tx(|t| {
            let proposed = load_memo_rewrite(t, memo_id)?.context("aucune reformulation en attente")?;
            if base_revision.is_some_and(|base| base != proposed.base_revision) {
                return Err(crate::core::MemoConflict.into());
            }
            let change = MemoChange {
                body: Some(&proposed.body),
                base_revision: Some(proposed.base_revision),
                replacing: MemoVersionReason::Ai,
                ..Default::default()
            };
            let res = update_memo_in(t, memo_id, &change)?;
            t.execute("DELETE FROM memo_rewrites WHERE memo_id=?1", [memo_id])?;
            Ok(res)
        })
    }

    /// Saves a waiting ✨ agent proposal for `memo_id` (#1101, D-017), replacing any older proposal,
    /// only if `scope` is still readable (dropped atomically if the note turned confidential or
    /// was deleted while the agent ran) and `job`, the run that wrote it, is still running (see
    /// [`Db::save_memo_rewrite`]).
    pub(crate) fn save_memo_assist(&self, memo_id: i64, job: &Job, scope: &crate::core::RunScope, assist: &MemoAssist) -> Result<()> {
        let payload_json = serde_json::to_string(&StoredAssistPayload {
            text: assist.text.clone(),
            links: assist.links.clone(),
            actions: assist.actions.clone(),
        })?;
        self.try_tx(|t| {
            require_running(t, job)?;
            super::privacy::require_readable(t, scope)?;
            t.execute(
                "INSERT INTO memo_assists (memo_id, action, selection, original, payload_json, base_revision, agent, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8) \
                 ON CONFLICT(memo_id) DO UPDATE SET action=excluded.action, selection=excluded.selection, \
                 original=excluded.original, payload_json=excluded.payload_json, base_revision=excluded.base_revision, \
                 agent=excluded.agent, created_at=excluded.created_at",
                rusqlite::params![
                    memo_id,
                    assist.action.as_str(),
                    assist.selection,
                    assist.original,
                    payload_json,
                    assist.base_revision,
                    assist.agent,
                    assist.created_at,
                ],
            )?;
            Ok(())
        })
    }

    /// Removes the waiting ✨ assist proposal of `memo_id` and cancels any pending or running
    /// `assist_memo` job for it (see [`Db::dismiss_memo_rewrite`]).
    pub(crate) fn dismiss_memo_assist(&self, memo_id: i64) -> Result<Dismissed> {
        self.try_tx(|t| dismiss_proposal(t, memo_id, "memo_assists", JobKind::AssistMemo))
    }

    /// Safe public link candidates for the ✨ « Link » action (#1101):
    /// - Non-confidential meetings with an explicit non-empty title only.
    /// - Public notes (excluding `exclude_memo_id`) with an explicit non-empty title only (NEVER
    ///   `first_line` / body text!).
    /// - Non-confidential, non-archived projects.
    /// - People appearing in at least one public meeting (NEVER people known solely from
    ///   confidential meetings, and never generic speaker labels like « Moi » / « Eux-1 »).
    pub(crate) fn safe_assist_link_candidates(&self, exclude_memo_id: i64) -> Result<Vec<SafeAssistCandidate>> {
        self.with(|c| {
            let mut out = Vec::new();

            // 1. Public meetings with explicit titles.
            let mut st = c.prepare(
                "SELECT m.id, m.title, m.started_at, m.project_id \
                 FROM live_meetings m LEFT JOIN projects p ON p.id = m.project_id \
                 WHERE m.confidential = 0 AND (m.project_id IS NULL OR p.confidential = 0) \
                   AND m.title IS NOT NULL AND TRIM(m.title) <> '' \
                 ORDER BY unixepoch(m.started_at) DESC LIMIT 200",
            )?;
            for row in st.query_map([], |r| {
                let started: String = r.get(2)?;
                Ok(SafeAssistCandidate {
                    kind: LinkKind::Meeting,
                    target: r.get(0)?,
                    title: r.get(1)?,
                    date: started.get(..10).map(str::to_owned),
                    project_id: r.get(3)?,
                })
            })? {
                out.push(row?);
            }

            // 2. Public notes with explicit non-empty titles ONLY (never `first_line`).
            let mut st = c.prepare(&format!(
                "SELECT m.id, m.title, m.updated_at, m.project_id FROM memos m \
                 WHERE m.id <> ?1 AND m.deleted_at IS NULL AND {PUBLIC_MEMO} AND TRIM(m.title) <> '' \
                 ORDER BY unixepoch(m.updated_at) DESC LIMIT 200"
            ))?;
            for row in st.query_map([exclude_memo_id], |r| {
                let id: i64 = r.get(0)?;
                let updated: String = r.get(2)?;
                Ok(SafeAssistCandidate {
                    kind: LinkKind::Note,
                    target: id.to_string(),
                    title: r.get(1)?,
                    date: updated.get(..10).map(str::to_owned),
                    project_id: r.get(3)?,
                })
            })? {
                out.push(row?);
            }

            // 3. Non-confidential, non-archived projects.
            let mut st = c.prepare(
                "SELECT id, name FROM projects WHERE confidential = 0 AND archived = 0 AND TRIM(name) <> '' \
                 ORDER BY name COLLATE NOCASE LIMIT 100",
            )?;
            for row in st.query_map([], |r| {
                let id: i64 = r.get(0)?;
                Ok(SafeAssistCandidate {
                    kind: LinkKind::Project,
                    target: id.to_string(),
                    title: r.get(1)?,
                    date: None,
                    project_id: Some(id),
                })
            })? {
                out.push(row?);
            }

            // 4. People appearing in at least one PUBLIC meeting only.
            let public_meeting = "m.status <> 'planned' AND m.confidential = 0 \
                 AND (m.project_id IS NULL OR EXISTS (SELECT 1 FROM projects p WHERE p.id = m.project_id AND p.confidential = 0))";
            let mut st = c.prepare(&format!(
                "SELECT name FROM ( \
                   SELECT p.name AS name, unixepoch(m.started_at) AS t FROM live_meeting_participants p \
                     JOIN live_meetings m ON m.id = p.meeting_id WHERE {public_meeting} \
                   UNION ALL \
                   SELECT s.display_name AS name, unixepoch(m.started_at) AS t FROM live_speakers s \
                     JOIN live_meetings m ON m.id = s.meeting_id WHERE {public_meeting} AND COALESCE(s.display_name, '') <> '' \
                   UNION ALL \
                   SELECT COALESCE(NULLIF(s.display_name, ''), a.owner) AS name, unixepoch(m.started_at) AS t FROM live_actions a \
                     JOIN live_meetings m ON m.id = a.meeting_id \
                     LEFT JOIN live_speakers s ON s.meeting_id = a.meeting_id AND s.label = a.owner \
                     WHERE {public_meeting} AND COALESCE(a.owner, '') <> '' \
                 ) ORDER BY t DESC LIMIT 400"
            ))?;
            let mut seen_people = std::collections::HashSet::new();
            for row in st.query_map([], |r| r.get::<_, String>(0))? {
                let raw = row?;
                let name = raw.trim();
                if name.is_empty()
                    || matches!(name, "Moi" | "Eux" | "Salle")
                    || name.strip_prefix("Eux-").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
                {
                    continue;
                }
                let key = crate::text::normalize(name);
                if key.is_empty() || !seen_people.insert(key.clone()) {
                    continue;
                }
                out.push(SafeAssistCandidate { kind: LinkKind::Person, target: key, title: name.to_owned(), date: None, project_id: None });
                if seen_people.len() >= 100 {
                    break;
                }
            }

            Ok(out)
        })
    }

    /// The note `id`, when it is in the trash.
    pub(crate) fn trashed_memo(&self, id: i64) -> Result<Option<Memo>> {
        self.with(|c| {
            let select = select_memos(MemoStore::Current, "m.revision", "NULL", "m.folder_id");
            c.prepare_cached(&format!("{select} WHERE m.id=?1 AND m.deleted_at IS NOT NULL"))?.query_row([id], memo_row).optional()
        })
    }

    /// The memo, if a third-party tool may read it: not confidential, and filed in no project or in
    /// one that is not confidential (the rule of [`MemoFilter::public_only`]). `None` for an
    /// unknown id as for a confidential memo, so that its existence is never revealed.
    pub fn public_memo(&self, id: i64) -> Result<Option<Memo>> {
        self.with(|c| {
            // Pins are local presentation only (#1171): never populated for `steno mcp`.
            let not_deleted = not_deleted_m(c)?;
            c.query_row(
                &format!(
                    "{} WHERE m.id=?1{not_deleted} AND {PUBLIC_MEMO}",
                    select_memos(memo_store(c)?, revision_col(c)?, "NULL", folder_col(c)?)
                ),
                [id],
                memo_row,
            )
            .optional()
        })
    }

    /// Pins or unpins note `id` (#1171). Local presentation only: does not change `updated_at`,
    /// `revision` or `notes_rev`. Returns whether the pin state changed.
    pub(crate) fn set_memo_pinned(&self, id: i64, pinned: bool) -> Result<bool> {
        self.try_tx(|t| {
            let current: Option<Option<String>> =
                t.query_row("SELECT pinned_at FROM memos WHERE id=?1 AND deleted_at IS NULL", [id], |r| r.get(0)).optional()?;
            let Some(current) = current else {
                bail!("note introuvable");
            };
            if pinned && current.is_some() || !pinned && current.is_none() {
                return Ok(false);
            }
            let val = if pinned { Some(now_iso()) } else { None };
            t.execute("UPDATE memos SET pinned_at=?2 WHERE id=?1", rusqlite::params![id, val])?;
            Ok(true)
        })
    }

    /// Reads the stored `title_key` of note `id`, used to build a keyset cursor for
    /// [`MemoSort::Title`] (#1171).
    pub(crate) fn memo_title_key(&self, id: i64) -> Result<String> {
        self.with(|c| {
            if memo_store(c)? == MemoStore::Legacy {
                return Ok(String::new());
            }
            Ok(c.prepare_cached("SELECT title_key FROM memos WHERE id=?1")?.query_row([id], |r| r.get(0)).optional()?.unwrap_or_default())
        })
    }

    /// Pinned notes matching `f` (in the order they were pinned: oldest pin first), without
    /// reading note bodies (#1171). Walks `memos_pinned` or `memos_project_pinned`.
    pub(crate) fn list_pinned_memo_summaries(&self, f: &MemoFilter) -> Result<Vec<MemoSummary>> {
        if f.public_only {
            return Ok(Vec::new());
        }
        self.with(|c| {
            let not_deleted = not_deleted_m(c)?;
            let Some((conditions, mut args)) = memo_conditions(f, false, not_deleted) else { return Ok(Vec::new()) };
            let pinned = pinned_col(c)?;
            if pinned == "NULL" {
                return Ok(Vec::new());
            }
            let store = memo_store(c)?;
            args.push(Value::Integer(PINNED_MAX));
            let sql = format!(
                "SELECT {} FROM memos m WHERE 1=1{conditions} AND m.pinned_at IS NOT NULL \
                 ORDER BY unixepoch(m.pinned_at) ASC, m.id ASC LIMIT ?{}",
                summary_cols(store, revision_col(c)?, pinned, "NULL", folder_col(c)?, day_col(c)?),
                args.len()
            );
            let mut st = c.prepare_cached(&sql)?;
            let rows = st.query_map(params_from_iter(args.iter()), summary_row(store))?;
            rows.collect::<rusqlite::Result<Vec<MemoSummary>>>()
        })
    }

    /// Changes a memo, all or nothing: the title and the body (`None` keeps them), the project
    /// (`Some(None)`: out of any; rules of `attach_memo`) and confidentiality (rules of
    /// `set_memo_confidential`). `updated_at` moves and `revision` goes up by one when something
    /// changed. Returns the memo's summary and what changed. Fails with « note introuvable » for an
    /// unknown id, and with [`crate::core::MemoConflict`], nothing changed, when
    /// `change.base_revision` is not the memo's revision.
    ///
    /// Does only the work the change needs: the body is compared in place (never copied), and written,
    /// summarized and reindexed only when it differs; the confidentiality spread runs only when the
    /// references changed or the note became confidential (`links::spread`).
    pub(crate) fn update_memo(&self, id: i64, change: &MemoChange<'_>) -> Result<(MemoSummary, MemoWrite)> {
        self.try_tx(|t| update_memo_in(t, id, change))
    }

    /// Moves an active memo to the 30-day trash (#1169, D-018), or permanently deletes it at once
    /// if it is already blank (no title, no body text, no attachments, no version: an empty note left by the
    /// editor leaves nothing in the trash). Cancels its jobs, drops waiting AI proposals, and
    /// raises `notes_rev` if it was public and non-empty. Returns `None` if `id` does not exist or
    /// is already in the trash.
    pub(crate) fn trash_memo(&self, id: i64) -> Result<Option<(Withdrawn, bool)>> {
        self.tx(|t| {
            let readable = t
                .prepare_cached(&format!("SELECT NOT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1 AND deleted_at IS NULL"))?
                .query_row([id], |r| r.get::<_, bool>(0))
                .optional()?;
            let Some(public) = readable else { return Ok(None) };
            let has_text = memo_has_text(t, id)?;
            let has_files: bool =
                t.prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_files WHERE memo_id=?1)")?.query_row([id], |r| r.get(0))?;
            let unread = if public && has_text { Vec::new() } else { vec![id] };
            // Emptied, but its earlier texts can still be read again (#1168).
            let has_history = !has_text && has_versions(t, id)?;
            let hard_deleted = if !has_text && !has_files && !has_history {
                t.execute("DELETE FROM memos WHERE id=?1", [id])?;
                true
            } else {
                t.execute("UPDATE memos SET deleted_at=?2, revision=revision+1 WHERE id=?1", rusqlite::params![id, now_iso()])?;
                t.execute("DELETE FROM memo_rewrites WHERE memo_id=?1", [id])?;
                t.execute("DELETE FROM memo_assists WHERE memo_id=?1", [id])?;
                false
            };
            let raised = memos_withdrawn(t, &[], &[id], &unread)?;
            Ok(Some((Withdrawn::notes(Vec::new(), vec![id], raised), hard_deleted)))
        })
    }

    /// [`Db::trash_memo`] for several notes at once (#1242), in one transaction: each active note
    /// of `ids` goes to the 30-day trash, or is deleted outright when blank, with the same rules
    /// (jobs removed, waiting AI proposals dropped, `notes_rev` raised once when one of them was
    /// public and non-empty). Unknown and already-trashed ids are left out (`missing`). The
    /// notes' state is read in one query, not one per note; a titled note's body is never read.
    pub(crate) fn trash_memos(&self, ids: &[i64]) -> Result<MemosTrashed> {
        if ids.is_empty() {
            return Ok(MemosTrashed::default());
        }
        let ids_json = serde_json::to_string(ids)?;
        let now = now_iso();
        self.try_tx(|t| {
            // id → (public, has text, has attachments or earlier versions). `CASE` stops at a title: only an
            // untitled note's body is looked at, as `memo_has_text` does.
            let found: std::collections::HashMap<i64, (bool, bool, bool)> = {
                let mut st = t.prepare_cached(&format!(
                    "SELECT id, NOT {MEMO_CONFIDENTIAL}, \
                       CASE WHEN trim(title, char(32, 9, 10, 13)) <> '' THEN 1 \
                         ELSE EXISTS (SELECT 1 FROM memo_bodies b WHERE b.memo_id = memos.id AND trim(b.body, char(32, 9, 10, 13)) <> '') END, \
                       EXISTS (SELECT 1 FROM memo_files f WHERE f.memo_id = memos.id) \
                         OR EXISTS (SELECT 1 FROM memo_versions v WHERE v.memo_id = memos.id) \
                     FROM memos WHERE id IN (SELECT value FROM json_each(?1)) AND deleted_at IS NULL"
                ))?;
                let rows = st.query_map([&ids_json], |r| Ok((r.get::<_, i64>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let mut out = MemosTrashed::default();
            let mut unread = Vec::new();
            for &id in ids {
                let Some(&(public, has_text, has_files)) = found.get(&id) else {
                    out.missing.push(id);
                    continue;
                };
                if !(public && has_text) {
                    unread.push(id);
                }
                if !has_text && !has_files { out.removed.push(id) } else { out.trashed.push(id) }
            }
            if !out.removed.is_empty() {
                t.prepare_cached("DELETE FROM memos WHERE id IN (SELECT value FROM json_each(?1))")?
                    .execute([serde_json::to_string(&out.removed)?])?;
            }
            if !out.trashed.is_empty() {
                let trashed = serde_json::to_string(&out.trashed)?;
                t.prepare_cached("UPDATE memos SET deleted_at=?2, revision=revision+1 WHERE id IN (SELECT value FROM json_each(?1))")?
                    .execute(rusqlite::params![trashed, now])?;
                t.prepare_cached("DELETE FROM memo_rewrites WHERE memo_id IN (SELECT value FROM json_each(?1))")?.execute([&trashed])?;
                t.prepare_cached("DELETE FROM memo_assists WHERE memo_id IN (SELECT value FROM json_each(?1))")?.execute([&trashed])?;
            }
            let gone: Vec<i64> = out.trashed.iter().chain(&out.removed).copied().collect();
            let raised = memos_withdrawn(t, &[], &gone, &unread)?;
            out.withdrawn = Withdrawn::notes(Vec::new(), gone, raised);
            Ok(out)
        })
    }

    /// [`Db::update_memo`] with the same place `change` (a folder, or a project's root) for several
    /// notes at once (#1242), all or nothing, in one transaction: a refused destination (unknown or
    /// archived project, unknown folder) moves none. Unknown and trashed ids are left out
    /// (`missing`). Returns the ids found, those missing, whether one of them moved, whether other
    /// notes were flagged, and what the moves withdrew.
    pub(crate) fn move_memos(&self, ids: &[i64], change: &MemoChange<'_>) -> Result<MemosMoved> {
        self.try_tx(|t| {
            let mut out = MemosMoved::default();
            let mut made = Vec::new();
            let mut raised = false;
            for &id in ids {
                if narrow(t, id)?.is_none() {
                    out.missing.push(id);
                    continue;
                }
                let (_, write) = update_memo_in(t, id, change)?;
                out.moved.push(id);
                out.changed |= write.changed || write.moved;
                out.flagged_others |= write.flagged_others;
                raised |= write.withdrawn.notes_rev_raised;
                for m in write.withdrawn.memos {
                    if !made.contains(&m) {
                        made.push(m);
                    }
                }
            }
            out.withdrawn = Withdrawn::notes(made, Vec::new(), raised);
            Ok(out)
        })
    }

    /// Restores a trashed memo (#1169), giving it back with its text, tags, project,
    /// confidentiality, links, pin and attachments intact. Runs `links::spread` so confidentiality
    /// invariants stay airtight. Returns `None` if `id` does not exist or is not in the trash.
    pub(crate) fn restore_memo(&self, id: i64) -> Result<Option<Withdrawn>> {
        self.try_tx(|t| {
            // Another note may have its day, begun on another device.
            crate::db::device_sync::leave_the_trash(t, id)?;
            let updated =
                t.execute("UPDATE memos SET deleted_at=NULL, revision=revision+1 WHERE id=?1 AND deleted_at IS NOT NULL", [id])?;
            if updated == 0 {
                return Ok(None);
            }
            // Its folder is gone (deleted with its notes, #1221) or, against every write's rule, in
            // another project: back at its project's root.
            t.execute(
                "UPDATE memos SET folder_id=NULL WHERE id=?1 AND folder_id IS NOT NULL \
                 AND NOT EXISTS (SELECT 1 FROM memo_folders f WHERE f.id = memos.folder_id AND f.project_id IS memos.project_id)",
                [id],
            )?;
            let flagged = spread(t, &Seeds::memo(id))?;
            let raised = memos_withdrawn(t, &flagged, &[], &[])?;
            Ok(Some(Withdrawn::notes(flagged, Vec::new(), raised)))
        })
    }

    /// Permanently deletes a trashed memo (`deleted_at IS NOT NULL`), its tags, attachments' rows
    /// and jobs (#1169). Returns the SHA-256 of its attachments (their files stay on disk until
    /// [`Db::release_memo_files`]) and what the deletion withdrew, `None` when not found in trash.
    pub(crate) fn permanently_delete_memo(&self, id: i64) -> Result<Option<MemoDeleted>> {
        self.tx(|t| {
            let exists: bool = t
                .prepare_cached("SELECT EXISTS (SELECT 1 FROM memos WHERE id=?1 AND deleted_at IS NOT NULL)")?
                .query_row([id], |r| r.get(0))?;
            if !exists {
                return Ok(None);
            }
            let shas = shas_of_memo(t, id)?;
            t.execute("DELETE FROM memos WHERE id=?1 AND deleted_at IS NOT NULL", [id])?;
            // Already withdrawn on trash, pass unread so `notes_rev` is not bumped twice.
            let raised = memos_withdrawn(t, &[], &[id], &[id])?;
            Ok(Some(MemoDeleted { files: shas, withdrawn: Withdrawn::notes(Vec::new(), vec![id], raised) }))
        })
    }

    /// Permanently deletes every memo in the trash (`deleted_at IS NOT NULL`, #1169). Returns how
    /// many were deleted and the distinct SHA-256 of their attachments to release on disk.
    pub(crate) fn empty_memo_trash(&self) -> Result<(usize, Vec<String>)> {
        self.tx(|t| {
            let shas: Vec<String> = {
                let mut st = t.prepare(
                    "SELECT DISTINCT f.sha256 FROM memo_files f JOIN memos m ON m.id = f.memo_id WHERE m.deleted_at IS NOT NULL",
                )?;
                let rows = st.query_map([], |r| r.get(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let n = t.execute("DELETE FROM memos WHERE deleted_at IS NOT NULL", [])?;
            Ok((n, shas))
        })
    }

    /// Permanently deletes every trashed memo whose `deleted_at` is at or before `before` (30-day
    /// expiry sweep in maintenance, #1169). Walks `memos_deleted`. Returns `(count, shas)`.
    pub(crate) fn purge_expired_trashed_memos(&self, before: &str) -> Result<(usize, Vec<String>)> {
        self.tx(|t| {
            let shas: Vec<String> = {
                let mut st = t.prepare(
                    "SELECT DISTINCT f.sha256 FROM memo_files f JOIN memos m ON m.id = f.memo_id \
                     WHERE m.deleted_at IS NOT NULL AND unixepoch(m.deleted_at) <= unixepoch(?1)",
                )?;
                let rows = st.query_map([before], |r| r.get(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let n = t.execute("DELETE FROM memos WHERE deleted_at IS NOT NULL AND unixepoch(deleted_at) <= unixepoch(?1)", [before])?;
            Ok((n, shas))
        })
    }

    /// Lists trashed notes, most recently deleted first (`memos_deleted` index, #1169), plus the
    /// total count of notes in the trash.
    pub(crate) fn list_trashed_memos(&self, limit: i64, offset: i64) -> Result<(Vec<MemoSummary>, i64)> {
        self.with(|c| {
            let store = memo_store(c)?;
            let total: i64 = c.prepare_cached("SELECT COUNT(*) FROM memos WHERE deleted_at IS NOT NULL")?.query_row([], |r| r.get(0))?;
            let sql = format!(
                "SELECT {} FROM memos m WHERE m.deleted_at IS NOT NULL \
                 ORDER BY unixepoch(m.deleted_at) DESC, m.id DESC LIMIT ?1 OFFSET ?2",
                summary_cols(store, revision_col(c)?, pinned_col(c)?, "m.deleted_at", folder_col(c)?, day_col(c)?)
            );
            let mut st = c.prepare_cached(&sql)?;
            let rows = st.query_map(rusqlite::params![limit, offset], summary_row(store))?;
            Ok((rows.collect::<rusqlite::Result<Vec<MemoSummary>>>()?, total))
        })
    }

    /// Deletes a memo immediately (used by tests that check hard-deletion directly).
    #[cfg(test)]
    pub(crate) fn delete_memo_with_files(&self, id: i64) -> Result<Option<MemoDeleted>> {
        self.tx(|t| {
            let readable = t
                .prepare_cached(&format!("SELECT NOT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1"))?
                .query_row([id], |r| r.get::<_, bool>(0))
                .optional()?;
            let Some(public) = readable else { return Ok(None) };
            let unread = if public && memo_has_text(t, id)? { Vec::new() } else { vec![id] };
            let shas = shas_of_memo(t, id)?;
            t.execute("DELETE FROM memos WHERE id=?1", [id])?;
            let raised = memos_withdrawn(t, &[], &[id], &unread)?;
            Ok(Some(MemoDeleted { files: shas, withdrawn: Withdrawn::notes(Vec::new(), vec![id], raised) }))
        })
    }

    /// Deletes a memo (its tags, attachments' rows and jobs go with it; their files stay on disk
    /// until the next cleanup: the core deletes notes with [`Db::delete_memo_with_files`]). `None`
    /// when it did not exist.
    #[cfg(test)]
    pub(crate) fn delete_memo(&self, id: i64) -> Result<Option<Withdrawn>> {
        Ok(self.delete_memo_with_files(id)?.map(|d| d.withdrawn))
    }

    /// The notes the full-text query `q` (already built by `fts_query`) matches, best first, as
    /// `memo` hits (`meeting_id` empty, `memo_id` set). Confidential notes included: only the
    /// user's own search calls this (`search_filtered`), never what the agent or the MCP server
    /// reads. `tag`: the key of the tag the notes must have.
    ///
    /// Ranks first without calling FTS5 `snippet()` (which re-tokenizes the entire 200 KB–1 MiB
    /// body of every large note, #1186), then builds a 16-word extract in Rust around the first
    /// matching word of each kept note only.
    pub(crate) fn search_memos(
        &self,
        q: &str,
        raw_query: &str,
        limit: i64,
        project_id: Option<i64>,
        tag: Option<&str>,
    ) -> Result<Vec<SearchHit>> {
        let terms = snippet_terms(raw_query);
        self.with(|c| {
            let store = memo_store(c)?;
            let not_deleted = not_deleted_m(c)?;
            let mut st = c.prepare(&format!(
                "SELECT m.id, m.title, m.updated_at \
                 FROM memos_fts JOIN memos m ON m.id = memos_fts.rowid \
                 WHERE memos_fts MATCH ?1{not_deleted} AND (?3 IS NULL OR m.project_id = ?3) AND (?4 IS NULL OR {}) \
                 ORDER BY memos_fts.rank LIMIT ?2",
                memo_has_tag(4)
            ))?;
            let rows: Vec<(i64, String, String)> = st
                .query_map(rusqlite::params![q, limit, project_id, tag], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            let body_sql = match store {
                MemoStore::Legacy => "SELECT body FROM memos WHERE id = ?1",
                MemoStore::Current | MemoStore::Unfilled => "SELECT search_body FROM memo_bodies WHERE memo_id = ?1",
            };
            let mut body_st = c.prepare_cached(body_sql)?;
            let mut hits = Vec::with_capacity(rows.len());
            for (id, title, updated_at) in rows {
                // Zero-copy read of the stored `search_body`: `extract_snippet` stops at the first
                // matching word instead of tokenizing the whole note.
                let snippet = body_st
                    .query_row([id], |r| {
                        let body = r.get_ref(0)?.as_str().unwrap_or("");
                        Ok(extract_snippet(body, &terms, 16).or_else(|| extract_snippet(&title, &terms, 16)).unwrap_or_else(|| {
                            let head = leading_snippet(body, 16);
                            if head.is_empty() { leading_snippet(&title, 16) } else { head }
                        }))
                    })
                    .optional()?
                    .unwrap_or_else(|| extract_snippet(&title, &terms, 16).unwrap_or_else(|| leading_snippet(&title, 16)));
                hits.push(SearchHit {
                    meeting_id: String::new(),
                    title: if title.is_empty() { None } else { Some(title) },
                    started_at: updated_at,
                    kind: "memo".into(),
                    snippet,
                    ts: None,
                    segment_id: None,
                    extract_id: None,
                    memo_id: Some(id),
                    file_id: None,
                    file_name: None,
                });
            }
            Ok(hits)
        })
    }

    /// Memos, most recently updated first (the instant of `updated_at`, then `id`), with their tags (one query).
    pub fn list_memos(&self, f: &MemoFilter) -> Result<Vec<Memo>> {
        self.with(|c| {
            let not_deleted = not_deleted_m(c)?;
            let Some((conditions, mut args)) = memo_conditions(f, false, not_deleted) else { return Ok(Vec::new()) };
            let store = memo_store(c)?;
            let pinned = if f.public_only { "NULL" } else { pinned_col(c)? };
            let sort = effective_sort(f, store);
            let mut sql = format!("{} WHERE 1=1{conditions}", select_memos(store, revision_col(c)?, pinned, folder_col(c)?));
            push_paging(f, sort, sort_order_sql(sort), &mut sql, &mut args);
            let mut st = c.prepare(&sql)?;
            let rows = st.query_map(params_from_iter(args.iter()), memo_row)?;
            rows.collect::<rusqlite::Result<Vec<Memo>>>()
        })
    }

    /// The summaries of the memos `f` keeps (one query, no body read): ordered by `f.sort`
    /// (`updated` by default, or `created` / `title`), or best match first when `f.ranked` and
    /// `f.query`. `after`, `offset` and `limit` (unlimited when unset) applied as given.
    pub fn list_memo_summaries(&self, f: &MemoFilter) -> Result<Vec<MemoSummary>> {
        self.with(|c| {
            let store = memo_store(c)?;
            let pinned = if f.public_only { "NULL" } else { pinned_col(c)? };
            let day = if f.public_only { "NULL" } else { day_col(c)? };
            let not_deleted = not_deleted_m(c)?;
            let cutoff = if splits_pins(f, pinned) { pin_cutoff(c, f, not_deleted)? } else { None };
            let Some((sql, args)) = summaries_query(f, store, revision_col(c)?, pinned, not_deleted, folder_col(c)?, day, cutoff) else {
                return Ok(Vec::new());
            };
            let mut st = c.prepare_cached(&sql)?;
            let rows = st.query_map(params_from_iter(args.iter()), summary_row(store))?;
            rows.collect::<rusqlite::Result<Vec<MemoSummary>>>()
        })
    }

    /// A ranked search: the `limit` notes `f` keeps that best match `f.query` (bm25, then most
    /// recently changed first), and how many notes `f` keeps in all, as [`Db::count_memos`] counts
    /// them. One `MATCH` gives both: the matches are ranked by id with their count before the
    /// `LIMIT`, and only the summaries of the notes kept are read. `after` and `offset` are not
    /// used. Nothing, and a total of 0, without a query or with a query that has no word. The score
    /// is the `rank` column, `bm25` by default (the function itself is refused next to a window).
    pub fn ranked_memo_summaries(&self, f: &MemoFilter, limit: i64) -> Result<(Vec<MemoSummary>, i64)> {
        if f.query.is_none() {
            return Ok((Vec::new(), 0));
        }
        self.with(|c| {
            let Some((conditions, mut args)) = memo_conditions(f, true, not_deleted_m(c)?) else { return Ok((Vec::new(), 0)) };
            args.push(Value::Integer(limit));
            let limit_arg = args.len();
            let store = memo_store(c)?;
            let pinned = if f.public_only { "NULL" } else { pinned_col(c)? };
            let day = if f.public_only { "NULL" } else { day_col(c)? };
            let sql = format!(
                "WITH hits AS (\
                   SELECT m.id AS id, memos_fts.rank AS score, unixepoch(m.updated_at) AS at, count(*) OVER () AS total \
                   FROM memos_fts JOIN memos m ON m.id = memos_fts.rowid WHERE 1=1{conditions} \
                   ORDER BY score, at DESC, m.id DESC LIMIT ?{limit_arg}) \
                 SELECT {}, h.total FROM hits h JOIN memos m ON m.id = h.id \
                 ORDER BY h.score, h.at DESC, h.id DESC",
                summary_cols(store, revision_col(c)?, pinned, "NULL", folder_col(c)?, day)
            );
            let mut st = c.prepare_cached(&sql)?;
            let read = summary_row(store);
            let mut total = 0;
            let rows = st.query_map(params_from_iter(args.iter()), |r| {
                total = r.get(15)?;
                read(r)
            })?;
            let memos = rows.collect::<rusqlite::Result<Vec<MemoSummary>>>()?;
            Ok((memos, total))
        })
    }

    /// How many memos `f` keeps, all pages together: its `after`, `offset`, `limit` and `ranked`
    /// are ignored.
    pub fn count_memos(&self, f: &MemoFilter) -> Result<i64> {
        self.with(|c| {
            let Some((conditions, args)) = memo_conditions(f, false, not_deleted_m(c)?) else { return Ok(0) };
            c.prepare_cached(&format!("SELECT COUNT(*) FROM memos m WHERE 1=1{conditions}"))?
                .query_row(params_from_iter(args.iter()), |r| r.get(0))
        })
    }

    /// The summary of a memo, without its body.
    pub fn memo_summary(&self, id: i64) -> Result<Option<MemoSummary>> {
        self.with(|c| {
            let store = memo_store(c)?;
            let not_deleted = not_deleted_m(c)?;
            c.prepare_cached(&format!(
                "SELECT {} FROM memos m WHERE m.id=?1{not_deleted}",
                summary_cols(store, revision_col(c)?, pinned_col(c)?, "NULL", folder_col(c)?, day_col(c)?)
            ))?
            .query_row([id], summary_row(store))
            .optional()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::segments::NewSegment;
    use super::*;

    fn new<'a>(title: &'a str, body: &'a str) -> NewMemo<'a> {
        NewMemo { title, body, project_id: None, confidential: false, source: "typed" }
    }

    fn set_updated(db: &Db, id: i64, at: &str) {
        db.with(|c| c.execute("UPDATE memos SET updated_at=?2 WHERE id=?1", rusqlite::params![id, at])).unwrap();
    }

    /// A project's list walks `memos_project_updated` in the list's order and stops at the page:
    /// no scan of the notes and no sort, on the first page and after a cursor (#1111).
    #[test]
    fn a_project_list_walks_its_index() {
        let db = Db::open_in_memory().unwrap();
        let after = MemoCursor { updated_at: "2026-03-12T12:00:00Z".into(), id: 7, key: None };
        for f in [
            MemoFilter { project_id: Some(1), limit: Some(51), ..Default::default() },
            MemoFilter { project_id: Some(1), limit: Some(51), after: Some(after), ..Default::default() },
        ] {
            let (sql, args) = summaries_query(
                &f,
                MemoStore::Current,
                "m.revision",
                "m.pinned_at",
                " AND m.deleted_at IS NULL",
                "m.folder_id",
                "m.day",
                None,
            )
            .unwrap();
            let plan: Vec<String> = db
                .with(|c| {
                    let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
                    let rows = st.query_map(params_from_iter(args.iter()), |r| r.get(3))?;
                    rows.collect()
                })
                .unwrap();
            let main = plan.first().cloned().unwrap_or_default();
            assert!(main.starts_with("SEARCH m USING INDEX memos_project_updated (project_id=?"), "{plan:?}");
            assert!(!plan.iter().any(|p| p.starts_with("SCAN m") || p.contains("TEMP B-TREE")), "{plan:?}");
        }
    }

    /// Every sort order (`created`, `title`, globally and per project, with `pins_first`) walks
    /// its dedicated index without a temp B-tree sort (#1171, #1111).
    #[test]
    fn sort_orders_and_pins_walk_their_indexes() {
        let db = Db::open_in_memory().unwrap();
        let cases = [
            (MemoFilter { sort: Some(MemoSort::Created), pins_first: true, limit: Some(51), ..Default::default() }, "memos_created"),
            (
                MemoFilter {
                    project_id: Some(1),
                    sort: Some(MemoSort::Created),
                    pins_first: true,
                    limit: Some(51),
                    after: Some(MemoCursor { updated_at: "2026-03-12T12:00:00Z".into(), id: 7, key: Some("2026-03-12T12:00:00Z".into()) }),
                    ..Default::default()
                },
                "memos_project_created",
            ),
            (MemoFilter { sort: Some(MemoSort::Title), pins_first: true, limit: Some(51), ..Default::default() }, "memos_title_order"),
            (
                MemoFilter {
                    project_id: Some(1),
                    sort: Some(MemoSort::Title),
                    pins_first: true,
                    limit: Some(51),
                    after: Some(MemoCursor { updated_at: "2026-03-12T12:00:00Z".into(), id: 7, key: Some("budget".into()) }),
                    ..Default::default()
                },
                "memos_project_title",
            ),
        ];
        // With more than 200 pinned notes too (a cutoff keeps the later ones in the list).
        let cutoffs = [None, Some(PinCutoff { at: 1_790_000_000, id: 7 })];
        for ((f, expected_index), cutoff) in cases.into_iter().flat_map(|c| cutoffs.map(|cut| (c.clone(), cut))) {
            let (sql, args) = summaries_query(
                &f,
                MemoStore::Current,
                "m.revision",
                "m.pinned_at",
                " AND m.deleted_at IS NULL",
                "m.folder_id",
                "m.day",
                cutoff,
            )
            .unwrap();
            let plan: Vec<String> = db
                .with(|c| {
                    let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
                    let rows = st.query_map(params_from_iter(args.iter()), |r| r.get(3))?;
                    rows.collect()
                })
                .unwrap();
            let main = plan.first().cloned().unwrap_or_default();
            assert!(main.contains(expected_index), "expected {expected_index} in {plan:?}");
            assert!(!plan.iter().any(|p| p.contains("TEMP B-TREE")), "unexpected sort in {plan:?}");
        }
    }

    /// The « Notes » list leaves the notes of the day out (#1178) and still walks its sort index,
    /// never `memos_day` and never a sort; their group walks `memos_day`.
    #[test]
    fn the_grouped_list_walks_its_sort_index() {
        let db = Db::open_in_memory().unwrap();
        let cutoffs = [None, Some(PinCutoff { at: 1_790_000_000, id: 7 })];
        for (sort, index) in
            [(MemoSort::Updated, "memos_updated"), (MemoSort::Created, "memos_created"), (MemoSort::Title, "memos_title_order")]
        {
            let f = MemoFilter { sort: Some(sort), pins_first: true, group_day_notes: true, limit: Some(51), ..Default::default() };
            for cutoff in cutoffs {
                let (sql, args) = summaries_query(
                    &f,
                    MemoStore::Current,
                    "m.revision",
                    "m.pinned_at",
                    " AND m.deleted_at IS NULL",
                    "m.folder_id",
                    "m.day",
                    cutoff,
                )
                .unwrap();
                let plan: Vec<String> = db
                    .with(|c| {
                        let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
                        let rows = st.query_map(params_from_iter(args.iter()), |r| r.get(3))?;
                        rows.collect()
                    })
                    .unwrap();
                let main = plan.first().cloned().unwrap_or_default();
                assert!(main.contains(index), "expected {index} in {plan:?}");
                assert!(!plan.iter().any(|p| p.contains("TEMP B-TREE") || p.contains("memos_day")), "{plan:?}");
            }
        }
    }

    /// Counting the notes created since a date reads a range of `memos_created`
    /// (`unixepoch(created_at)`), not every note (#1111).
    #[test]
    fn a_created_from_count_reads_a_range_of_its_index() {
        let db = Db::open_in_memory().unwrap();
        let f = MemoFilter { created_from: Some("2026-12-16T23:00:00+01:00".into()), ..Default::default() };
        let (conditions, args) = memo_conditions(&f, false, " AND m.deleted_at IS NULL").unwrap();
        let plan: Vec<String> = db
            .with(|c| {
                let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN SELECT COUNT(*) FROM memos m WHERE 1=1{conditions}"))?;
                let rows = st.query_map(params_from_iter(args.iter()), |r| r.get(3))?;
                rows.collect()
            })
            .unwrap();
        assert_eq!(plan, ["SEARCH m USING COVERING INDEX memos_created (<expr>>?)"]);
    }

    /// Listing the trash and purging 30-day expired trashed notes both walk `memos_deleted`
    /// without a temp B-tree sort (#1169).
    #[test]
    fn trash_list_and_expiry_walk_memos_deleted() {
        let db = Db::open_in_memory().unwrap();
        let list_plan: Vec<String> = db
            .with(|c| {
                let mut st = c.prepare(
                    "EXPLAIN QUERY PLAN SELECT id FROM memos m WHERE m.deleted_at IS NOT NULL ORDER BY unixepoch(m.deleted_at) DESC, m.id DESC LIMIT 50",
                )?;
                let rows = st.query_map([], |r| r.get(3))?;
                rows.collect()
            })
            .unwrap();
        assert!(list_plan.iter().any(|p| p.contains("memos_deleted")), "{list_plan:?}");
        assert!(!list_plan.iter().any(|p| p.contains("TEMP B-TREE")), "{list_plan:?}");

        let purge_plan: Vec<String> = db
            .with(|c| {
                let mut st = c.prepare(
                    "EXPLAIN QUERY PLAN SELECT id FROM memos WHERE deleted_at IS NOT NULL AND unixepoch(deleted_at) <= unixepoch('2026-01-01T00:00:00Z')",
                )?;
                let rows = st.query_map([], |r| r.get(3))?;
                rows.collect()
            })
            .unwrap();
        assert!(purge_plan.iter().any(|p| p.contains("memos_deleted")), "{purge_plan:?}");
    }

    #[test]
    fn insert_read_update_delete() {
        let db = Db::open_in_memory().unwrap();
        let m = db.insert_memo(&new("Idée Hublot", "Trois écrans")).unwrap();
        let read = db.memo(m.id).unwrap().unwrap();
        assert_eq!((read.title.as_str(), read.body.as_str(), read.source.as_str()), ("Idée Hublot", "Trois écrans", "typed"));
        assert_eq!(read.created_at, read.updated_at);
        assert!(read.tags.is_empty() && !read.confidential && read.project_id.is_none());

        let (up, write) = db.update_memo(m.id, &MemoChange { body: Some("Quatre écrans"), ..Default::default() }).unwrap();
        assert!(write.changed);
        assert_eq!((up.title.as_str(), up.first_line.as_str()), ("Idée Hublot", "Quatre écrans"));
        assert_eq!(db.memo(m.id).unwrap().unwrap().body, "Quatre écrans");
        assert!(up.updated_at >= m.updated_at && up.created_at == m.created_at);
        assert!(db.update_memo(m.id + 100, &MemoChange { title: Some("x"), ..Default::default() }).is_err());

        assert!(db.delete_memo(m.id).unwrap().is_some());
        assert!(db.delete_memo(m.id).unwrap().is_none());
        assert!(db.memo(m.id).unwrap().is_none());
    }

    #[test]
    fn an_update_that_changes_nothing_writes_nothing() {
        let db = Db::open_in_memory().unwrap();
        let pid = db.insert_project("Nova").unwrap();
        let m = db.insert_memo(&new("Idée Hublot", "Trois écrans")).unwrap();
        let writes = || db.with(|c| Ok(c.total_changes())).unwrap();
        let before = writes();
        let (same, write) = db.update_memo(m.id, &MemoChange::default()).unwrap();
        assert!(!write.changed);
        assert_eq!((same.title.as_str(), same.updated_at.as_str()), ("Idée Hublot", m.updated_at.as_str()));
        // Not a row written, the full-text index included (its triggers count too).
        assert_eq!(writes(), before);
        // The same title and body again: no change either.
        let (_, write) =
            db.update_memo(m.id, &MemoChange { title: Some("Idée Hublot"), body: Some("Trois écrans"), ..Default::default() }).unwrap();
        assert!(!write.changed);
        // A project alone is a change, and leaves the title and the body alone.
        let (moved, write) = db.update_memo(m.id, &MemoChange { project_id: Some(Some(pid)), ..Default::default() }).unwrap();
        assert!(write.changed && !write.body_changed);
        assert_eq!((moved.title.as_str(), moved.first_line.as_str(), moved.project_id), ("Idée Hublot", "Trois écrans", Some(pid)));
        assert_eq!(db.memo(m.id).unwrap().unwrap().body, "Trois écrans");
    }

    /// A body edit rewrites only what differs: an edit past the summary leaves `first_line`,
    /// `excerpt` and `title_key` unwritten, and an edit of an address only leaves `search_body`
    /// (and so the full-text index) unwritten.
    #[test]
    fn a_body_edit_rewrites_only_what_differs() {
        let db = Db::open_in_memory().unwrap();
        let long = format!("{}\nDeuxième ligne", "x".repeat(300));
        let m = db.insert_memo(&new("Idée", &long)).unwrap();
        db.with(|c| {
            c.execute_batch(
                "CREATE TEMP TABLE log (what TEXT); \
                 CREATE TEMP TRIGGER log_summary AFTER UPDATE OF first_line, excerpt, title_key ON main.memos \
                   BEGIN INSERT INTO log VALUES ('summary'); END; \
                 CREATE TEMP TRIGGER log_search AFTER UPDATE OF search_body ON main.memo_bodies \
                   BEGIN INSERT INTO log VALUES ('search'); END;",
            )
        })
        .unwrap();
        let log = || -> Vec<String> { db.with(|c| c.prepare("SELECT what FROM log")?.query_map([], |r| r.get(0))?.collect()).unwrap() };
        let (_, write) =
            db.update_memo(m.id, &MemoChange { body: Some(&format!("{long}\nTroisième ligne")), ..Default::default() }).unwrap();
        assert!(write.body_changed);
        assert_eq!(log(), ["search"], "the summary is the same: not rewritten");
        db.with(|c| c.execute("DELETE FROM log", [])).unwrap();
        db.update_memo(m.id, &MemoChange { body: Some("[Point](steno:meeting/m1)"), ..Default::default() }).unwrap();
        db.with(|c| c.execute("DELETE FROM log", [])).unwrap();
        let (_, write) = db.update_memo(m.id, &MemoChange { body: Some("[Point](steno:meeting/m2)"), ..Default::default() }).unwrap();
        assert!(write.body_changed);
        assert!(log().is_empty(), "same text, other address: {:?}", log());
        assert_eq!(db.memo(m.id).unwrap().unwrap().body, "[Point](steno:meeting/m2)");
    }

    #[test]
    fn update_memo_reports_what_changed() {
        let db = Db::open_in_memory().unwrap();
        let m = db.insert_memo(&new("Idée Hublot", "Trois écrans")).unwrap();
        let (up, write) = db.update_memo(m.id, &MemoChange { body: Some("Quatre écrans"), ..Default::default() }).unwrap();
        assert!(write.changed && write.body_changed && !write.flagged_others);
        assert_eq!((up.id, up.first_line.as_str()), (m.id, "Quatre écrans"));
        let (up, write) = db.update_memo(m.id, &MemoChange { title: Some("Idée Porte"), ..Default::default() }).unwrap();
        assert!(write.changed && !write.body_changed);
        assert_eq!(up.title, "Idée Porte");
        // The same body again: nothing changed, not a row written.
        let writes = || db.with(|c| Ok(c.total_changes())).unwrap();
        let before = writes();
        let (same, write) = db.update_memo(m.id, &MemoChange { body: Some("Quatre écrans"), ..Default::default() }).unwrap();
        assert!(!write.changed && !write.body_changed && !write.flagged_others);
        assert_eq!(writes(), before);
        assert_eq!(same.updated_at, up.updated_at);
    }

    /// The full-text index reads through `memo_search` (migration 035): it follows a title change,
    /// a body change and a deletion, and stays in line with its content.
    #[test]
    fn the_index_follows_titles_bodies_and_deletions() {
        let db = Db::open_in_memory().unwrap();
        let a = db.insert_memo(&new("Idée Hublot", "Trois écrans")).unwrap();
        let b = db.insert_memo(&new("", "Budget serré\nRelire")).unwrap();
        let ids = |q: &str| {
            db.list_memos(&MemoFilter { query: Some(q.into()), ..Default::default() })
                .unwrap()
                .into_iter()
                .map(|m| m.id)
                .collect::<Vec<_>>()
        };
        let check = || db.with(|c| c.execute("INSERT INTO memos_fts(memos_fts, rank) VALUES ('integrity-check', 1)", [])).unwrap();
        check();
        db.update_memo(a.id, &MemoChange { title: Some("Idée Fenêtre"), ..Default::default() }).unwrap();
        assert!(ids("hublot").is_empty());
        assert_eq!(ids("fenetre"), [a.id]);
        check();
        db.update_memo(a.id, &MemoChange { title: Some("Idée Porte"), body: Some("Deux salles"), ..Default::default() }).unwrap();
        assert!(ids("ecrans").is_empty() && ids("fenetre").is_empty());
        assert_eq!(ids("porte salles"), [a.id]);
        check();
        assert!(db.delete_memo(b.id).unwrap().is_some());
        assert!(ids("budget").is_empty());
        check();
        let gone: i64 = db.with(|c| c.query_row("SELECT COUNT(*) FROM memo_bodies WHERE memo_id=?1", [b.id], |r| r.get(0))).unwrap();
        assert_eq!(gone, 0, "the body goes with its memo");
    }

    /// The summary columns follow the title and the body (migration 035).
    #[test]
    fn summaries_follow_the_title_and_the_body() {
        let db = Db::open_in_memory().unwrap();
        let m = db.insert_memo(&new("", "\nPoint budget\nRelire le planning\nfin")).unwrap();
        let summary = || -> (String, String, String) {
            db.with(|c| {
                c.query_row("SELECT first_line, excerpt, title_key FROM memos WHERE id=?1", [m.id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
            })
            .unwrap()
        };
        let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(summary(), s("Point budget", "Relire le planning", "point budget"));
        db.update_memo(m.id, &MemoChange { title: Some("Comité Cygne"), ..Default::default() }).unwrap();
        assert_eq!(summary(), s("Point budget", "Relire le planning", "comite cygne"));
        db.update_memo(m.id, &MemoChange { title: Some(""), body: Some("Seule ligne"), ..Default::default() }).unwrap();
        assert_eq!(summary(), s("Seule ligne", "", "seule ligne"));
    }

    #[test]
    fn public_memo_and_public_only_share_one_rule() {
        let db = Db::open_in_memory().unwrap();
        let pid = db.insert_project("Nova").unwrap();
        let open = db.insert_memo(&new("Libre", "x")).unwrap();
        let filed = db.insert_memo(&NewMemo { project_id: Some(pid), ..new("Rangée", "x") }).unwrap();
        let secret = db.insert_memo(&NewMemo { confidential: true, ..new("Secrète", "x") }).unwrap();
        let public_ids = || {
            db.list_memos(&MemoFilter { public_only: true, ..Default::default() }).unwrap().into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        let readable = |id: i64| db.public_memo(id).unwrap().is_some();
        assert!(readable(open.id) && readable(filed.id) && !readable(secret.id) && !readable(999));
        let mut ids = public_ids();
        ids.sort_unstable();
        assert_eq!(ids, [open.id, filed.id]);
        // Second lock: a memo still flagged public in a project made confidential behind the core's
        // back is neither read nor listed.
        db.with(|c| c.execute("UPDATE projects SET confidential=1 WHERE id=?1", [pid])).unwrap();
        assert!(!db.memo(filed.id).unwrap().unwrap().confidential);
        assert!(!readable(filed.id));
        assert_eq!(public_ids(), [open.id]);
    }

    #[test]
    fn retention_never_deletes_memos() {
        let db = Db::open_in_memory().unwrap();
        let pid = db.insert_project("Nova").unwrap();
        let m = db.insert_memo(&new("Vieille idée", "Rien ne l'efface")).unwrap();
        db.insert_meeting(&Meeting {
            id: "old".into(),
            title: Some("Daily".into()),
            title_source: None,
            started_at: "2020-01-01T09:00:00+01:00".into(),
            ended_at: None,
            status: "done".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id: Some(pid),
        })
        .unwrap();
        db.insert_segment(&NewSegment {
            meeting_id: "old".into(),
            ts: now_iso(),
            t0: Some(1.0),
            t1: Some(2.0),
            channel: "me".into(),
            speaker: "Moi".into(),
            text: "Bonjour".into(),
            private: false,
            is_echo: false,
        })
        .unwrap();
        db.with(|c| c.execute("UPDATE memos SET created_at='2020-01-01T10:00:00Z', updated_at='2020-01-01T10:00:00Z'", [])).unwrap();
        assert_eq!(db.purge_transcripts_before("2026-12-01T00:00:00Z").unwrap(), 1);
        db.purge_project_transcripts_before(pid, "2026-12-01T00:00:00Z").unwrap();
        assert!(db.segments("old", true, true).unwrap().is_empty());
        assert!(db.memo(m.id).unwrap().is_some());
    }

    /// Keyset pages (`after`) give every note exactly once, in the order of the whole list, even
    /// when several notes share one `updated_at` (fast edits, an import).
    #[test]
    fn keyset_pages_cover_every_note_once() {
        let db = Db::open_in_memory().unwrap();
        for n in 0..25 {
            let m = db.insert_memo(&new(&format!("Note {n}"), "x")).unwrap();
            let at = if n % 2 == 0 && n < 20 { "2026-12-10T09:00:00Z".to_string() } else { format!("2026-12-01T{n:02}:00:00Z") };
            set_updated(&db, m.id, &at);
        }
        let same: i64 =
            db.with(|c| c.query_row("SELECT COUNT(*) FROM memos WHERE updated_at='2026-12-10T09:00:00Z'", [], |r| r.get(0))).unwrap();
        assert_eq!(same, 10);
        let whole: Vec<i64> = db.list_memos(&MemoFilter::default()).unwrap().into_iter().map(|m| m.id).collect();
        let mut paged = Vec::new();
        let mut after = None;
        loop {
            let page = db.list_memo_summaries(&MemoFilter { limit: Some(7), after: after.clone(), ..Default::default() }).unwrap();
            let Some(last) = page.last() else { break };
            after = Some(MemoCursor { updated_at: last.updated_at.clone(), id: last.id, key: None });
            paged.extend(page.iter().map(|m| m.id));
        }
        assert_eq!(paged, whole);
        let mut unique = paged.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 25, "no repeats");
    }

    /// The lists order by the instant a note last changed: its date carries the local offset of
    /// when it was written, so the strings do not sort across a clock change or a time zone, and
    /// the pages, the ranked search and the whole list agree (#1151).
    #[test]
    fn lists_order_by_instant_across_offsets() {
        let db = Db::open_in_memory().unwrap();
        // Same title and body: the ranked search scores them alike and orders them by date.
        let ids: Vec<i64> = (0..4).map(|_| db.insert_memo(&new("Atelier", "atelier Cygne")).unwrap().id).collect();
        // Clocks go back: 02:50+02:00 is 00:50 UTC, and 02:10+01:00, twenty minutes later, 01:10 UTC.
        set_updated(&db, ids[0], "2026-10-25T02:50:00+02:00");
        set_updated(&db, ids[1], "2026-10-25T02:10:00+01:00");
        // Travel: 09:00-05:00 is 14:00 UTC, after 10:00+01:00 (09:00 UTC).
        set_updated(&db, ids[2], "2026-11-03T09:00:00-05:00");
        set_updated(&db, ids[3], "2026-11-03T10:00:00+01:00");
        let newest_first = vec![ids[2], ids[3], ids[1], ids[0]];

        let listed: Vec<i64> = db.list_memos(&MemoFilter::default()).unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(listed, newest_first);
        let summaries: Vec<i64> = db.list_memo_summaries(&MemoFilter::default()).unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(summaries, newest_first);

        let mut paged = Vec::new();
        let mut after = None;
        loop {
            let page = db.list_memo_summaries(&MemoFilter { limit: Some(1), after: after.clone(), ..Default::default() }).unwrap();
            let Some(last) = page.last() else { break };
            after = Some(MemoCursor { updated_at: last.updated_at.clone(), id: last.id, key: None });
            paged.extend(page.iter().map(|m| m.id));
        }
        assert_eq!(paged, newest_first);

        let f = MemoFilter { query: Some("atelier".into()), ranked: true, ..Default::default() };
        let ranked: Vec<i64> = db.list_memo_summaries(&f).unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(ranked, newest_first);
        let (hits, total) = db.ranked_memo_summaries(&f, 10).unwrap();
        assert_eq!(hits.into_iter().map(|m| m.id).collect::<Vec<_>>(), newest_first);
        assert_eq!(total, 4);
    }

    /// The whole list, and the list `steno mcp` reads, walk `memos_updated` in the list's order and
    /// stop at the page: no sort of every note, on the first page and after a cursor (#1111, #1151).
    #[test]
    fn the_whole_list_walks_its_index() {
        let db = Db::open_in_memory().unwrap();
        let after = MemoCursor { updated_at: "2026-03-12T12:00:00+01:00".into(), id: 7, key: None };
        for public_only in [false, true] {
            for after in [None, Some(after.clone())] {
                let f = MemoFilter { limit: Some(51), after, public_only, ..Default::default() };
                let (sql, args) = summaries_query(
                    &f,
                    MemoStore::Current,
                    "m.revision",
                    "m.pinned_at",
                    " AND m.deleted_at IS NULL",
                    "m.folder_id",
                    "m.day",
                    None,
                )
                .unwrap();
                let plan: Vec<String> = db
                    .with(|c| {
                        let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
                        let rows = st.query_map(params_from_iter(args.iter()), |r| r.get(3))?;
                        rows.collect()
                    })
                    .unwrap();
                let main = plan.first().cloned().unwrap_or_default();
                assert!(main.contains(" m USING INDEX memos_updated"), "{plan:?}");
                assert!(!plan.iter().any(|p| p.contains("TEMP B-TREE")), "{plan:?}");
            }
        }
    }

    /// `created_from` compares instants: dates carry local offsets, so their strings do not sort.
    #[test]
    fn created_from_compares_instants_not_strings() {
        let db = Db::open_in_memory().unwrap();
        let kept = db.insert_memo(&new("Après minuit", "x")).unwrap();
        let left = db.insert_memo(&new("Avant minuit", "x")).unwrap();
        let created = |id: i64, at: &str| {
            db.with(|c| c.execute("UPDATE memos SET created_at=?2 WHERE id=?1", rusqlite::params![id, at])).unwrap();
        };
        created(kept.id, "2026-12-17T00:30:00+01:00");
        created(left.id, "2026-12-16T23:59:00+01:00");
        let f = MemoFilter { created_from: Some("2026-12-16T23:00:00Z".into()), ..Default::default() };
        let ids: Vec<i64> = db.list_memo_summaries(&f).unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, [kept.id]);
        assert_eq!(db.count_memos(&f).unwrap(), 1);
    }

    /// Every spelling RFC 3339 allows filters as the same instant (a lowercase `t`, a space, a leap
    /// second), in the three lists alike; a date that is not RFC 3339 keeps nothing.
    #[test]
    fn created_from_reads_every_rfc3339_spelling() {
        let db = Db::open_in_memory().unwrap();
        let kept = db.insert_memo(&new("Après minuit", "x")).unwrap();
        let left = db.insert_memo(&new("Avant minuit", "x")).unwrap();
        let created = |id: i64, at: &str| {
            db.with(|c| c.execute("UPDATE memos SET created_at=?2 WHERE id=?1", rusqlite::params![id, at])).unwrap();
        };
        created(kept.id, "2026-12-17T00:30:00+01:00");
        created(left.id, "2026-12-16T23:59:00+01:00");
        let filter = |from: &str| MemoFilter { created_from: Some(from.into()), ..Default::default() };
        for from in ["2026-12-16t23:00:00Z", "2026-12-16 23:00:00Z", "2026-12-16t23:00:00z", "2026-12-16T22:59:60Z"] {
            let f = filter(from);
            let summaries: Vec<i64> = db.list_memo_summaries(&f).unwrap().into_iter().map(|m| m.id).collect();
            let memos: Vec<i64> = db.list_memos(&f).unwrap().into_iter().map(|m| m.id).collect();
            assert_eq!(
                (summaries.as_slice(), memos.as_slice(), db.count_memos(&f).unwrap()),
                ([kept.id].as_slice(), [kept.id].as_slice(), 1),
                "{from}"
            );
        }
        for from in ["hier", "2026-12-16", "2026-12-16T23:00:00"] {
            let f = filter(from);
            assert!(db.list_memo_summaries(&f).unwrap().is_empty(), "{from}");
            assert!(db.list_memos(&f).unwrap().is_empty(), "{from}");
            assert_eq!(db.count_memos(&f).unwrap(), 0, "{from}");
        }
    }

    /// A summary is the note without its body: stored lines, tags, flags.
    #[test]
    fn a_summary_is_the_note_without_its_body() {
        let db = Db::open_in_memory().unwrap();
        let m = db.insert_memo(&new("Comité", "\nPoint budget\nRelire\nfin")).unwrap();
        db.set_memo_tags(m.id, &["Cygne".to_string()]).unwrap();
        // As it is now: its tags moved its date.
        let m = db.memo(m.id).unwrap().unwrap();
        let s = db.memo_summary(m.id).unwrap().unwrap();
        assert_eq!((s.title.as_str(), s.first_line.as_str(), s.excerpt.as_str()), ("Comité", "Point budget", "Relire"));
        assert_eq!((s.tags.as_slice(), s.source.as_str(), s.confidential), (["Cygne".to_string()].as_slice(), "typed", false));
        assert_eq!((s.created_at.as_str(), s.updated_at.as_str()), (m.created_at.as_str(), m.updated_at.as_str()));
        assert!(db.memo_summary(m.id + 1).unwrap().is_none());
        assert_eq!(db.list_memo_summaries(&MemoFilter::default()).unwrap(), [s]);
    }

    #[test]
    fn list_orders_by_update_and_filters() {
        let db = Db::open_in_memory().unwrap();
        let pid = db.insert_project("Nova").unwrap();
        let a = db.insert_memo(&new("Premier", "Trois écrans")).unwrap();
        let b = db.insert_memo(&NewMemo { project_id: Some(pid), ..new("Deuxième", "Budget") }).unwrap();
        let c = db.insert_memo(&NewMemo { confidential: true, ..new("Troisième", "Salaires") }).unwrap();
        set_updated(&db, a.id, "2026-12-01T10:00:00Z");
        set_updated(&db, b.id, "2026-12-02T10:00:00Z");
        set_updated(&db, c.id, "2026-12-03T10:00:00Z");
        let ids = |f: &MemoFilter| db.list_memos(f).unwrap().into_iter().map(|m| m.id).collect::<Vec<_>>();

        assert_eq!(ids(&MemoFilter::default()), [c.id, b.id, a.id]);
        assert_eq!(ids(&MemoFilter { project_id: Some(pid), ..Default::default() }), [b.id]);
        assert_eq!(ids(&MemoFilter { no_project: true, ..Default::default() }), [c.id, a.id]);
        assert_eq!(ids(&MemoFilter { limit: Some(1), offset: Some(1), ..Default::default() }), [b.id]);
        assert_eq!(ids(&MemoFilter { query: Some("ecrans".into()), ..Default::default() }), [a.id]);
        assert_eq!(ids(&MemoFilter { query: Some("troisieme".into()), ..Default::default() }), [c.id]);
        assert!(ids(&MemoFilter { query: Some("\"-*:(".into()), ..Default::default() }).is_empty());
        assert_eq!(ids(&MemoFilter { public_only: true, ..Default::default() }), [b.id, a.id]);

        // The index follows an update.
        db.update_memo(a.id, &MemoChange { body: Some("Deux fenêtres"), ..Default::default() }).unwrap();
        assert!(ids(&MemoFilter { query: Some("ecrans".into()), ..Default::default() }).is_empty());
        assert_eq!(ids(&MemoFilter { query: Some("fenetres".into()), ..Default::default() }), [a.id]);
    }
}
