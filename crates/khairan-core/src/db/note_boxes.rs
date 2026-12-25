//! The checkboxes written in notes (#1324), read from their bodies when asked: nothing is stored,
//! nothing is computed when a note is saved. A box is a task item as the note editor shows one
//! (`app/ui/src/lib/__tests__/note-boxes.test.ts` follows the same cases), outside code blocks.

use super::Db;
use super::memos::PUBLIC_MEMO;
use super::plain_line::plain_line;
use crate::inbound::links;
use crate::model::{LinkKind, MemoCursor, NoteBox, NoteBoxFilter, NoteBoxStatus, NoteBoxes, NoteBoxesPage};
use anyhow::Result;
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};
use std::borrow::Cow;
use std::collections::HashMap;

/// Boxes shown per note; the others are counted.
const SHOWN: usize = 20;
/// Notes of a page when `limit` is not given.
const PAGE_DEFAULT: i64 = 20;
const PAGE_MAX: i64 = 200;
/// Characters of a box's words as typed that are enough to find it in its note.
const FIND_CHARS: usize = 100;
/// Columns of a tab stop, as CommonMark.
const TAB: usize = 4;

/// A task item of a body.
struct Task<'a> {
    /// From 1.
    number: u32,
    line: &'a str,
    /// Where `line` starts in the body.
    start: usize,
    /// Where the box's character is in `line`.
    mark: usize,
    done: bool,
}

/// Each task item of `body`, in text order.
fn each_task<'a>(body: &'a str, mut read: impl FnMut(Task<'a>)) {
    // Containers are counted in spaces: a tab is read as the spaces to its stop. Lines stay the
    // same ones, and only quote marks and list markers come before a box.
    let spaced = expand_tabs(body);
    let mut lines = body.split_inclusive('\n');
    let (mut number, mut start, mut seen) = (0_u32, 0, 0);
    links::text_lines(&spaced, |line, offset, content| {
        let skipped = spaced[seen..offset].bytes().filter(|&b| b == b'\n').count();
        seen = offset;
        for _ in 0..skipped {
            start += lines.next().map_or(0, str::len);
            number += 1;
        }
        let Some(done) = task_at(line, content) else { return };
        let original = lines.clone().next().unwrap_or_default();
        let original = original.strip_suffix('\n').unwrap_or(original);
        let Some(bracket) = original.find('[') else { return };
        read(Task { number: number + 1, line: original, start, mark: bracket + 1, done });
    });
}

fn expand_tabs(body: &str) -> Cow<'_, str> {
    if !body.contains('\t') {
        return Cow::Borrowed(body);
    }
    let mut out = String::with_capacity(body.len());
    let mut column = 0;
    for c in body.chars() {
        match c {
            '\t' => {
                let width = TAB - column % TAB;
                out.extend(std::iter::repeat_n(' ', width));
                column += width;
            }
            '\n' => {
                out.push(c);
                column = 0;
            }
            _ => {
                out.push(c);
                column += 1;
            }
        }
    }
    Cow::Owned(out)
}

/// Whether the content of `line`, which starts at `content`, is a task box right after a list
/// marker, and whether it is ticked.
fn task_at(line: &str, content: usize) -> Option<bool> {
    let before = line.get(..content)?.trim_end();
    let marked =
        before.ends_with(['-', '*', '+']) || before.strip_suffix(['.', ')']).is_some_and(|b| b.ends_with(|c: char| c.is_ascii_digit()));
    let rest = line.get(content..)?;
    let done = match rest.get(..3)? {
        "[ ]" => false,
        "[x]" | "[X]" => true,
        _ => return None,
    };
    (marked && rest[3..].chars().next().is_none_or(char::is_whitespace)).then_some(done)
}

/// `body` with the box of line `number` set to `done`, when that line still is a task item whose
/// words read `text`.
pub(crate) fn ticked(body: &str, number: u32, text: &str, done: bool) -> Option<String> {
    let mut at = None;
    each_task(body, |t| {
        if t.number == number && plain_line(t.line) == text {
            at = Some((t.start + t.mark, t.done));
        }
    });
    let (at, was) = at?;
    let mut out = body.to_string();
    if was != done {
        out.replace_range(at..=at, if done { "x" } else { " " });
    }
    Some(out)
}

/// The boxes of a note's body that `status` keeps: the first [`SHOWN`] and how many more there
/// are. An item without words is left out, as is one that starts with a reference to an action
/// that still exists (#1097): that action is listed on its own.
fn boxes(c: &Connection, body: &str, status: Option<NoteBoxStatus>) -> rusqlite::Result<(Vec<NoteBox>, usize)> {
    let actions = cited_actions(c, body)?;
    let (mut shown, mut more) = (Vec::new(), 0);
    each_task(body, |t| {
        if status.is_some_and(|s| t.done != (s == NoteBoxStatus::Done)) {
            return;
        }
        let words = t.line[t.mark + 2..].trim();
        let words_at = t.start + t.mark + 2 + (t.line[t.mark + 2..].len() - t.line[t.mark + 2..].trim_start().len());
        if actions.contains_key(&words_at) {
            return;
        }
        let text = plain_line(t.line);
        if text.is_empty() {
            return;
        }
        if shown.len() == SHOWN {
            more += 1;
            return;
        }
        let find = words.char_indices().nth(FIND_CHARS).map_or(words, |(end, _)| &words[..end]).to_string();
        shown.push(NoteBox { line: t.number, text, find, done: t.done });
    });
    Ok((shown, more))
}

/// Where each reference of `body` to an action that exists starts.
fn cited_actions(c: &Connection, body: &str) -> rusqlite::Result<HashMap<usize, i64>> {
    let mut found = HashMap::new();
    // Most bodies cite none: no scan for them.
    if !body.contains("steno:action/") {
        return Ok(found);
    }
    let mut exists = c.prepare_cached("SELECT EXISTS (SELECT 1 FROM live_actions WHERE meeting_id=?1 AND id=?2)")?;
    for r in links::references(body) {
        if r.embed || r.link.kind != LinkKind::Action {
            continue;
        }
        let Some((meeting, id)) = r.link.target.rsplit_once('/') else { continue };
        let Ok(id) = id.parse::<i64>() else { continue };
        if exists.query_row(rusqlite::params![meeting, id], |row| row.get::<_, bool>(0))? {
            found.insert(r.span.start, id);
        }
    }
    Ok(found)
}

/// The notes `{filter}` further narrows, their body last: SQLite reads them one at a time, and
/// [`may_hold`] leaves out most without reading their lines.
fn candidates(project: Option<i64>, args: &mut Vec<Value>) -> String {
    let mut sql = "SELECT m.id, m.title, m.first_line, m.created_at, m.updated_at, m.revision, b.body \
         FROM memos m CROSS JOIN memo_bodies b ON b.memo_id = m.id WHERE m.deleted_at IS NULL"
        .to_string();
    if let Some(p) = project {
        args.push(Value::Integer(p));
        sql.push_str(&format!(" AND m.project_id=?{}", args.len()));
    }
    sql
}

/// Whether `body` holds the characters of a box `status` keeps: much faster than reading it, and
/// than one `instr` per mark in SQL.
fn may_hold(body: &str, status: Option<NoteBoxStatus>) -> bool {
    body.match_indices('[').any(|(at, _)| match body.as_bytes().get(at + 1..at + 3) {
        Some([b' ', b']']) => status != Some(NoteBoxStatus::Done),
        Some([b'x' | b'X', b']']) => status != Some(NoteBoxStatus::Open),
        _ => false,
    })
}

impl Db {
    /// A page of the public notes that hold a checkbox `filter` keeps, most recently changed
    /// first, and on the first page whether confidential ones hold some too.
    pub(crate) fn list_note_boxes(&self, filter: &NoteBoxFilter) -> Result<NoteBoxesPage> {
        let limit = usize::try_from(filter.limit.unwrap_or(PAGE_DEFAULT).clamp(1, PAGE_MAX)).unwrap_or(1);
        self.with(|c| {
            let mut args = Vec::new();
            let mut sql = candidates(filter.project_id, &mut args);
            sql.push_str(&format!(" AND {PUBLIC_MEMO}"));
            if let Some(after) = &filter.after {
                args.push(Value::Text(after.updated_at.clone()));
                args.push(Value::Integer(after.id));
                let (at, id) = (args.len() - 1, args.len());
                sql.push_str(&format!(
                    " AND unixepoch(m.updated_at) <= unixepoch(?{at}) AND (unixepoch(m.updated_at) < unixepoch(?{at}) OR m.id < ?{id})"
                ));
            }
            sql.push_str(" ORDER BY unixepoch(m.updated_at) DESC, m.id DESC");
            let mut notes: Vec<NoteBoxes> = Vec::new();
            let (mut next, mut last) = (None, None);
            let mut statement = c.prepare_cached(&sql)?;
            let mut rows = statement.query(params_from_iter(args.iter()))?;
            while let Some(row) = rows.next()? {
                let body = row.get_ref(6)?.as_str()?;
                if !may_hold(body, filter.status) {
                    continue;
                }
                let (shown, more) = boxes(c, body, filter.status)?;
                if shown.is_empty() {
                    continue;
                }
                if notes.len() == limit {
                    next = last;
                    break;
                }
                let id = row.get(0)?;
                let updated_at: String = row.get(4)?;
                last = Some(MemoCursor { updated_at: updated_at.clone(), id, key: None });
                notes.push(NoteBoxes {
                    id,
                    title: row.get(1)?,
                    first_line: row.get(2)?,
                    created_at: row.get(3)?,
                    updated_at,
                    revision: row.get(5)?,
                    boxes: shown,
                    more,
                });
            }
            let confidential_left_out = filter.after.is_none() && confidential_boxes(c, filter)?;
            Ok(NoteBoxesPage { notes, next, confidential_left_out })
        })
    }
}

/// Whether a confidential note holds a box `filter` keeps.
fn confidential_boxes(c: &Connection, filter: &NoteBoxFilter) -> rusqlite::Result<bool> {
    let mut args = Vec::new();
    let mut sql = candidates(filter.project_id, &mut args);
    sql.push_str(&format!(" AND NOT ({PUBLIC_MEMO})"));
    let mut statement = c.prepare_cached(&sql)?;
    let mut rows = statement.query(params_from_iter(args.iter()))?;
    while let Some(row) = rows.next()? {
        let body = row.get_ref(6)?.as_str()?;
        if may_hold(body, filter.status) && !boxes(c, body, filter.status)?.0.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}
