//! The notes taken in meetings, one row per meeting whose notepad holds text, for the « Notes »
//! list (#1297). Reads only: what is typed during an aside is left out, as in the general search,
//! and no text is given for a confidential meeting.

use super::Db;
use super::memo_lines::memo_lines;
use super::search::fts_query;
use crate::model::{MeetingNoteCursor, MeetingNoteSummary, MeetingNotesPage, MemoFilter, MemoSort};
use crate::text::{normalize, truncate};
use anyhow::Result;
use rusqlite::params;
use std::cmp::Reverse;
use std::collections::HashMap;

/// A line that counts: typed outside an aside, and not blank.
const WRITTEN: &str = "private = 0 AND trim(coalesce(text, ''), ' ' || char(9, 10, 13)) <> ''";
/// Characters of a line read to find its first words: a notepad is never read whole.
const LINE_READ: usize = 2000;

/// A meeting's place in the order chosen: an instant (most recent first) or its title.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Recent(Reverse<(i64, String)>),
    Title(String, String),
}

fn instant(date: &str) -> i64 {
    khairan_protocol::parse_rfc3339(date).map_or(0, |d| d.timestamp().as_second())
}

/// What a cursor holds of a row, and where that puts it.
fn place(sort: MemoSort, key: &str, id: &str) -> Place {
    match sort {
        MemoSort::Updated | MemoSort::Created => Place::Recent(Reverse((instant(key), id.to_string()))),
        MemoSort::Title => Place::Title(key.to_string(), id.to_string()),
    }
}

fn sort_key(sort: MemoSort, m: &MeetingNoteSummary) -> String {
    match sort {
        MemoSort::Updated => m.updated_at.clone(),
        MemoSort::Created => m.started_at.clone(),
        // As a note's `title_key`, so that the two lists can be merged by title.
        MemoSort::Title => normalize(&truncate(m.title.as_deref().unwrap_or_default().trim(), crate::core::MAX_TITLE_CHARS)),
    }
}

/// Whether the title's words hold the query's `word` as the index would a note's title: from the
/// start of a word, the last one as a prefix (`sous-sol` is two words that follow each other).
fn title_holds(title: &[&str], word: &str) -> bool {
    let parts: Vec<&str> = word.split_whitespace().collect();
    let Some((last, before)) = parts.split_last() else { return false };
    title.windows(parts.len()).any(|w| w.split_last().is_some_and(|(end, start)| start == before && end.starts_with(last)))
}

impl Db {
    /// The meetings with notes that `f` keeps (`query`, `project_id`, `no_project`, `sort`), after
    /// `after`, `limit` at most. A search gives the best matches first, without a next page: the
    /// meetings holding every word in their title or their lines, not all on one line. Folders
    /// and tags are about notes outside meetings only: nothing then.
    pub(crate) fn meeting_notes_page(&self, f: &MemoFilter, after: Option<&MeetingNoteCursor>, limit: usize) -> Result<MeetingNotesPage> {
        let empty = MeetingNotesPage { meetings: Vec::new(), next: None, total: 0 };
        if f.folder_id.is_some() || f.tag.is_some() {
            return Ok(empty);
        }
        let query = match &f.query {
            None => None,
            Some(q) => match fts_query(q) {
                Some(q) => Some(q),
                None => return Ok(empty),
            },
        };
        let mut rows = self.meeting_note_rows(f)?;
        let total;
        let next;
        if let Some(q) = query {
            rows = self.search_meeting_notes(&q, rows)?;
            total = rows.len();
            next = None;
            rows.truncate(limit);
        } else {
            let sort = f.sort.unwrap_or_default();
            total = rows.len();
            let mut placed: Vec<(Place, MeetingNoteSummary)> =
                rows.into_iter().map(|m| (place(sort, &sort_key(sort, &m), &m.meeting_id), m)).collect();
            if let Some(after) = after {
                let last = place(sort, &after.key, &after.id);
                placed.retain(|(p, _)| *p > last);
            }
            placed.sort_by(|a, b| a.0.cmp(&b.0));
            let more = placed.len() > limit;
            placed.truncate(limit);
            rows = placed.into_iter().map(|(_, m)| m).collect();
            next = more.then(|| rows.last().map(|m| MeetingNoteCursor { key: sort_key(sort, m), id: m.meeting_id.clone() })).flatten();
        }
        self.fill_first_lines(&mut rows)?;
        Ok(MeetingNotesPage { meetings: rows, next, total: i64::try_from(total)? })
    }

    /// Every meeting with notes that the project filter keeps, without its first line.
    fn meeting_note_rows(&self, f: &MemoFilter) -> Result<Vec<MeetingNoteSummary>> {
        self.with(|c| {
            // `ts` comes from the row `max` picked: the last line written.
            let mut st = c.prepare_cached(&format!(
                "SELECT m.id, m.title, m.started_at, m.project_id, \
                   m.confidential <> 0 OR EXISTS (SELECT 1 FROM projects p WHERE p.id = m.project_id AND p.confidential <> 0), n.ts \
                 FROM (SELECT meeting_id, coalesce(ts, '') AS ts, max(unixepoch(ts)) FROM live_notes WHERE {WRITTEN} GROUP BY meeting_id) n \
                 JOIN live_meetings m ON m.id = n.meeting_id \
                 WHERE (?1 IS NULL OR m.project_id = ?1) AND (NOT ?2 OR m.project_id IS NULL)"
            ))?;
            let rows = st.query_map(params![f.project_id, f.no_project], |r| {
                Ok(MeetingNoteSummary {
                    meeting_id: r.get(0)?,
                    title: r.get(1)?,
                    started_at: r.get(2)?,
                    project_id: r.get(3)?,
                    confidential: r.get(4)?,
                    first_line: String::new(),
                    updated_at: r.get(5)?,
                })
            })?;
            rows.collect()
        })
    }

    /// The rows holding every word of `query` (from `fts_query`), in their title or their lines,
    /// best first: the most words in the title, then the best lines, then the latest line.
    fn search_meeting_notes(&self, query: &str, rows: Vec<MeetingNoteSummary>) -> Result<Vec<MeetingNoteSummary>> {
        // `fts_query` gives one quoted prefix per word, separated by spaces.
        let words = query.split(' ').map(|word| Ok((normalize(word), self.meeting_note_ranks(word)?))).collect::<Result<Vec<_>>>()?;
        let mut found: Vec<_> = rows
            .into_iter()
            .filter_map(|m| {
                let title = normalize(m.title.as_deref().unwrap_or_default());
                let title: Vec<&str> = title.split_whitespace().collect();
                let (mut in_title, mut in_lines) = (0, 0);
                for (word, lines) in &words {
                    let titled = title_holds(&title, word);
                    in_title += usize::from(titled);
                    match lines.get(&m.meeting_id) {
                        Some(rank) => in_lines += rank,
                        None if !titled => return None,
                        None => {}
                    }
                }
                Some(((Reverse(in_title), in_lines, Reverse(instant(&m.updated_at))), m))
            })
            .collect();
        found.sort_by_key(|(key, _)| *key);
        Ok(found.into_iter().map(|(_, m)| m).collect())
    }

    /// The meetings with a line matching `query`, each with the place of its best line.
    fn meeting_note_ranks(&self, query: &str) -> Result<HashMap<String, usize>> {
        self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT n.meeting_id FROM notes_fts JOIN live_notes n ON n.id = notes_fts.rowid \
                 WHERE notes_fts MATCH ?1 AND n.private = 0 ORDER BY notes_fts.rank",
            )?;
            let mut ranks = HashMap::new();
            for id in st.query_map([query], |r| r.get::<_, String>(0))? {
                let next = ranks.len();
                ranks.entry(id?).or_insert(next);
            }
            Ok(ranks)
        })
    }

    /// The first line of each row's notepad as plain text, cut; none for a confidential meeting.
    fn fill_first_lines(&self, rows: &mut [MeetingNoteSummary]) -> Result<()> {
        self.with(|c| {
            let mut st = c.prepare_cached(&format!(
                "SELECT substr(text, 1, {LINE_READ}) FROM live_notes WHERE meeting_id = ?1 AND {WRITTEN} ORDER BY unixepoch(ts), id"
            ))?;
            for m in rows.iter_mut().filter(|m| !m.confidential) {
                let mut lines = st.query([&m.meeting_id])?;
                // A line that is only a mark (a rule, a fence) has no text to show: the next one.
                while let Some(line) = lines.next()? {
                    m.first_line = memo_lines(&line.get::<_, String>(0)?).first_line;
                    if !m.first_line.is_empty() {
                        break;
                    }
                }
            }
            Ok(())
        })
    }
}
