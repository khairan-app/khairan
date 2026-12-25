//! The note of the day (#1178): the note that has `memos.day`, the line added to it and the few
//! lines the home screen shows of it. Everything else about that note is any note's (`memos.rs`).

use std::collections::VecDeque;

use super::Db;
use super::links::MEMO_CONFIDENTIAL;
use super::memos::{
    MemoChange, MemoWrite, day_col, folder_col, memo_conditions, memo_store, memo_summary_in, not_deleted_m, pinned_col, revision_col,
    summary_cols, summary_row, update_memo_in,
};
use super::plain_line::plain_line;
use super::privacy::project_flags;
use crate::core::{DayNoteRefusal, MEMO_MAX_BODY_BYTES};
use crate::model::{DayNote, DayNoteAround, DayNoteLine, DayNotePage, MemoFilter, MemoSummary};
use anyhow::{Context, Result};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

/// Lines the home screen shows.
const CARD_LINES: usize = 3;
/// Characters of a shown line.
const CARD_LINE_CHARS: usize = 200;

fn live_day_note(c: &Connection, day: &str) -> rusqlite::Result<Option<i64>> {
    c.prepare_cached("SELECT id FROM memos WHERE day=?1 AND deleted_at IS NULL")?.query_row([day], |r| r.get(0)).optional()
}

/// What the home screen shows of the note `id`: no text at all when the note or its project is
/// confidential.
fn card_in(c: &Connection, day: &str, id: i64) -> rusqlite::Result<DayNote> {
    let confidential: bool =
        c.prepare_cached(&format!("SELECT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1"))?.query_row([id], |r| r.get(0))?;
    let (lines, line_count) = if confidential {
        (Vec::new(), 0)
    } else {
        // Read in place: a note of 1 MiB is not copied.
        c.prepare_cached("SELECT body FROM memo_bodies WHERE memo_id=?1")?
            .query_row([id], |r| Ok(last_lines(r.get_ref(0)?.as_str()?)))
            .optional()?
            .unwrap_or_default()
    };
    Ok(DayNote { id, day: day.to_string(), confidential, lines, line_count })
}

/// The time and the text of a line written by [`Db::add_day_note_line`]: `- **09:10** text`.
fn timed(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("- **")?;
    let time = rest.get(..5)?;
    let b = time.as_bytes();
    let digits = [0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit());
    if !digits || b[2] != b':' || time[..2] > *"23" || time[3..] > *"59" {
        return None;
    }
    let text = rest[5..].strip_prefix("**")?;
    (text.is_empty() || text.starts_with(' ')).then_some((time, text))
}

/// Adds the plain text of `raw` to `text`, up to [`CARD_LINE_CHARS`].
fn push_plain(text: &mut String, raw: &str) {
    let have = text.chars().count();
    if have >= CARD_LINE_CHARS {
        return;
    }
    let plain = plain_line(raw);
    if plain.is_empty() {
        return;
    }
    if have > 0 {
        text.push(' ');
    }
    text.extend(plain.chars().take(CARD_LINE_CHARS - have));
}

/// The last lines of `body` that have something to read, oldest first, and how many it has in all.
/// An indented line belongs to the timed line above it.
fn last_lines(body: &str) -> (Vec<DayNoteLine>, i64) {
    let mut last: VecDeque<DayNoteLine> = VecDeque::with_capacity(CARD_LINES + 1);
    let mut count = 0;
    let mut in_item = false;
    for raw in body.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        if in_item && (raw.starts_with("  ") || raw.starts_with('\t')) {
            if let Some(item) = last.back_mut() {
                push_plain(&mut item.text, raw);
            }
            continue;
        }
        let (time, rest) = timed(raw).map_or((None, raw), |(time, text)| (Some(time.to_string()), text));
        in_item = time.is_some();
        let mut text = String::new();
        push_plain(&mut text, rest);
        if text.is_empty() {
            in_item = false;
            continue;
        }
        count += 1;
        last.push_back(DayNoteLine { time, text });
        if last.len() > CARD_LINES {
            last.pop_front();
        }
    }
    (last.into(), count)
}

/// Whether the last block of `body` is a list: its last line is an item, or continues one.
fn ends_in_a_list(body: &str) -> bool {
    for line in body.lines().rev() {
        if line.trim().is_empty() {
            continue;
        }
        let s = line.trim_start();
        let digits = s.bytes().take_while(u8::is_ascii_digit).count();
        let item = ["- ", "* ", "+ "].iter().any(|m| s.starts_with(m))
            || (digits > 0 && (s[digits..].starts_with(". ") || s[digits..].starts_with(") ")));
        if item {
            return true;
        }
        if !line.starts_with("  ") && !line.starts_with('\t') {
            return false;
        }
    }
    false
}

/// `body` with `item` at its end: in the list it ends with, else after a blank line.
fn with_item(body: &str, item: &str) -> String {
    // Without the blank lines it ends with.
    let mut end = body.len();
    while let Some(start) = body[..end].rfind('\n') {
        if !body[start..end].trim().is_empty() {
            break;
        }
        end = start;
    }
    let kept = &body[..end];
    if kept.trim().is_empty() {
        return item.to_string();
    }
    let sep = if ends_in_a_list(kept) { "\n" } else { "\n\n" };
    format!("{kept}{sep}{item}")
}

/// The notes of the day `f` keeps: the `FROM … WHERE` of their page and of their count, on
/// `memos_day`, and its arguments. With `pins_first`, the pinned ones are left out: the list shows
/// them with the pinned notes. `None` when nothing can match.
fn days_of(f: &MemoFilter, not_deleted: &str) -> Option<(String, Vec<Value>)> {
    let (conditions, args) = memo_conditions(f, false, not_deleted)?;
    let pins = if f.pins_first { " AND m.pinned_at IS NULL" } else { "" };
    Some((format!("FROM memos m INDEXED BY memos_day WHERE m.day IS NOT NULL{conditions}{pins}"), args))
}

/// The statement of a page of [`Db::day_note_page`] after `from` ([`days_of`]).
fn day_page_sql(cols: &str, from: &str, args: &mut Vec<Value>, before: Option<&str>, limit: i64) -> String {
    let mut sql = format!("SELECT {cols} {from}");
    if let Some(before) = before {
        args.push(Value::Text(before.to_string()));
        sql.push_str(&format!(" AND m.day < ?{}", args.len()));
    }
    args.push(Value::Integer(limit));
    sql.push_str(&format!(" ORDER BY m.day DESC LIMIT ?{}", args.len()));
    sql
}

impl Db {
    /// The `limit` latest notes of the day `f` keeps before the day `before`, and how many it keeps
    /// in all. `f`'s order and paging are not used.
    pub(crate) fn day_note_page(&self, f: &MemoFilter, before: Option<&str>, limit: i64) -> Result<DayNotePage> {
        self.with(|c| {
            let Some((from, mut args)) = days_of(f, not_deleted_m(c)?) else {
                return Ok(DayNotePage { memos: Vec::new(), next: None, total: 0 });
            };
            let total: i64 =
                c.prepare_cached(&format!("SELECT COUNT(*) {from}"))?.query_row(params_from_iter(args.iter()), |r| r.get(0))?;
            let store = memo_store(c)?;
            let cols = summary_cols(store, revision_col(c)?, pinned_col(c)?, "NULL", folder_col(c)?, day_col(c)?);
            // One more than the page: whether a next page exists.
            let sql = day_page_sql(&cols, &from, &mut args, before, limit + 1);
            let mut st = c.prepare_cached(&sql)?;
            let mut memos =
                st.query_map(params_from_iter(args.iter()), summary_row(store))?.collect::<rusqlite::Result<Vec<MemoSummary>>>()?;
            let more = memos.len() > usize::try_from(limit).unwrap_or(usize::MAX);
            memos.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
            let next = memos.last().filter(|_| more).and_then(|m| m.day.clone());
            Ok(DayNotePage { memos, next, total })
        })
    }

    /// The note of the day `id` and the notes of the nearest days on each side; `None` when `id`
    /// is not a note of the day outside the trash.
    pub(crate) fn day_note_around(&self, id: i64) -> Result<Option<DayNoteAround>> {
        let Some(memo) = self.memo_summary(id)? else { return Ok(None) };
        let Some(day) = memo.day.clone() else { return Ok(None) };
        self.with(|c| {
            let neighbour = |op: &str, order: &str| {
                c.prepare_cached(&format!(
                    "SELECT id FROM memos INDEXED BY memos_day WHERE day IS NOT NULL AND deleted_at IS NULL \
                     AND day {op} ?1 ORDER BY day {order} LIMIT 1"
                ))?
                .query_row([&day], |r| r.get(0))
                .optional()
            };
            Ok(Some(DayNoteAround { previous: neighbour("<", "DESC")?, next: neighbour(">", "ASC")?, memo }))
        })
    }

    /// What the home screen shows of the note of `day`; `None` when the day has none.
    pub(crate) fn day_note(&self, day: &str) -> Result<Option<DayNote>> {
        self.with(|c| live_day_note(c, day)?.map(|id| card_in(c, day, id)).transpose())
    }

    /// Adds `item` (one list item) at the end of the note of `day`, creating it under `title` when
    /// the day has none, all or nothing. An edit like a save's: revision, history, references,
    /// confidentiality. Refused, the note as it was, when its project is archived or it would be
    /// over its maximum size.
    pub(crate) fn add_day_note_line(&self, day: &str, title: &str, item: &str) -> Result<(MemoSummary, MemoWrite, DayNote)> {
        let now = crate::now_iso();
        self.try_tx(|t| {
            let (id, body) = if let Some(id) = live_day_note(t, day)? {
                let (project, body): (Option<i64>, String) = t
                    .prepare_cached(
                        "SELECT m.project_id, coalesce(b.body, '') FROM memos m \
                         LEFT JOIN memo_bodies b ON b.memo_id = m.id WHERE m.id=?1",
                    )?
                    .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
                if let Some(project) = project {
                    let (_, archived) = project_flags(t, project)?.context("projet introuvable")?;
                    if archived {
                        return Err(DayNoteRefusal::Archived.into());
                    }
                }
                (id, with_item(&body, item))
            } else {
                // The day's earlier note, in the trash, comes back an ordinary one.
                t.execute("UPDATE memos SET day=NULL WHERE day=?1 AND deleted_at IS NOT NULL", [day])?;
                t.execute(
                    "INSERT INTO memos (title, source, created_at, updated_at, day, first_line, excerpt, title_key, revision) \
                     VALUES (?1, 'typed', ?2, ?2, ?3, '', '', '', 0)",
                    params![title, now, day],
                )?;
                (t.last_insert_rowid(), item.to_string())
            };
            if body.len() > MEMO_MAX_BODY_BYTES {
                return Err(DayNoteRefusal::Full.into());
            }
            let (_, write) = update_memo_in(t, id, &MemoChange { body: Some(&body), ..Default::default() })?;
            Ok((memo_summary_in(t, id)?, write, card_in(t, day, id)?))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of the notes of the day, its count and each neighbour read `memos_day` in order:
    /// no scan of the other notes and no sort, whatever the filter (#1178).
    #[test]
    fn the_notes_of_the_day_walk_their_index() {
        let db = Db::open_in_memory().unwrap();
        for f in [
            MemoFilter::default(),
            MemoFilter { pins_first: true, ..Default::default() },
            MemoFilter { project_id: Some(1), ..Default::default() },
            MemoFilter { tag: Some("suivi".into()), ..Default::default() },
        ] {
            let (from, mut args) = days_of(&f, " AND m.deleted_at IS NULL").unwrap();
            let count = (format!("SELECT COUNT(*) {from}"), args.clone());
            let page = (day_page_sql("m.id", &from, &mut args, Some("2026-12-15"), 6), args);
            for (sql, args) in [count, page] {
                let plan: Vec<String> = db
                    .with(|c| {
                        let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
                        let rows = st.query_map(params_from_iter(args.iter()), |r| r.get(3))?;
                        rows.collect()
                    })
                    .unwrap();
                assert!(plan.first().is_some_and(|p| p.contains("memos_day")), "{f:?}: {plan:?}");
                assert!(!plan.iter().any(|p| p.contains("TEMP B-TREE") && !p.contains("LIST SUBQUERY")), "{f:?}: {plan:?}");
            }
        }
    }
}
