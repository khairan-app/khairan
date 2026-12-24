//! The note of the day (#1178): the note that has `memos.day`, the line added to it and the few
//! lines the home screen shows of it. Everything else about that note is any note's (`memos.rs`).

use std::collections::VecDeque;

use super::Db;
use super::links::MEMO_CONFIDENTIAL;
use super::memos::{MemoChange, MemoWrite, memo_summary_in, update_memo_in};
use super::plain_line::plain_line;
use super::privacy::project_flags;
use crate::core::{DayNoteRefusal, MEMO_MAX_BODY_BYTES};
use crate::model::{DayNote, DayNoteLine, MemoSummary};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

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

impl Db {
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
