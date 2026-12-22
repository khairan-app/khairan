//! « Cité dans » (#1094): the notes that cite a note, a meeting (its actions, decisions and
//! extracts included), a person (the spellings merged into them included), a project or an
//! extract. For the main window only: neither `steno mcp` nor `get_meeting`'s detail reads it, so
//! the titles of confidential notes never reach an agent.

use super::Core;
use super::people::name_key;
use crate::db::{AROUND_BYTES, BacklinkRow, BacklinkScope, WIKILINK, plain_line};
use crate::inbound::links::{address, checked_link, references, wikilink_text, wikilinks};
use crate::model::{Backlink, BacklinkPage, LinkKind, LinkRef, MemoCursor};
use anyhow::{Result, bail};

/// Notes of a page when `limit` is not given.
const PAGE_DEFAULT: i64 = 20;
/// Most notes of a page.
const PAGE_MAX: i64 = 100;
/// Characters of a snippet, `…` included.
const SNIPPET_CHARS: usize = 200;
/// Characters of a snippet before the reference, at most.
const BEFORE_CHARS: usize = 80;
/// Put before the reference in its line, to find it again once the line is read as plain text: a
/// private use character, which no mark of the plain text reading touches.
const MARK: char = '\u{E000}';

impl Core {
    /// A page of the notes that cite `link`, most recently changed first: `limit` of them (20 by
    /// default, between 1 and 100) after `cursor`, with the cursor of the next page and how many
    /// there are in all. Confidential notes are listed, as in the user's own lists, under their
    /// title (« Note confidentielle » without one) and without snippet.
    ///
    /// - a note: the notes citing it, never itself; for a note of a linked folder, also the notes of
    ///   that folder whose `[[Name]]` means it (`memo_sync::wikilinks`);
    /// - a meeting: the notes citing it, one of its actions or decisions, or one of its extracts;
    /// - a person: the notes citing their key or any spelling merged into them (merges as they are
    ///   now, compared as names are);
    /// - anything else (a project, an extract, an action, a decision): the notes citing it.
    ///
    /// Each note's snippet is the line that cites the target, as plain text, cut around the
    /// reference. Bodies are searched by the database, only for the notes of the page.
    ///
    /// # Errors
    ///
    /// « référence invalide » for a target that is not a valid one for its kind.
    pub fn list_backlinks(&self, link: &LinkRef, limit: Option<i64>, cursor: Option<&MemoCursor>) -> Result<BacklinkPage> {
        if !checked_link(link) {
            bail!("référence invalide");
        }
        let db = &self.inner.db;
        let target = link.target.clone();
        let scope = match link.kind {
            LinkKind::Meeting => BacklinkScope::Meeting(target),
            LinkKind::Person => BacklinkScope::Direct { kind: "person", targets: self.person_targets(&target)?, except: None },
            // A checked target is an id.
            LinkKind::Note => match target.parse() {
                Ok(id) => BacklinkScope::Note { id, named_by: self.named_by(id)? },
                Err(_) => bail!("référence invalide"),
            },
            kind => BacklinkScope::Direct { kind: kind.as_str(), targets: vec![target], except: None },
        };
        let limit = limit.unwrap_or(PAGE_DEFAULT).clamp(1, PAGE_MAX);
        // One more than the page: whether a next page exists.
        let (mut rows, total) = db.backlinks(&scope, cursor, limit + 1)?;
        let page = usize::try_from(limit)?;
        let more = rows.len() > page;
        rows.truncate(page);
        let next = rows.last().filter(|_| more).map(|r| MemoCursor { updated_at: r.updated_at.clone(), id: r.memo_id, key: None });
        let lang = self.inner.lang();
        let backlinks = rows
            .into_iter()
            .map(|r| {
                Ok(Backlink {
                    memo_id: r.memo_id,
                    title: backlink_title(&r, lang),
                    confidential: r.confidential,
                    snippet: self.snippet(&r)?,
                    updated_at: r.updated_at,
                })
            })
            .collect::<Result<_>>()?;
        Ok(BacklinkPage { backlinks, next, total })
    }

    /// The person targets the notes cite that name the person `key` (or a spelling merged into
    /// them): compared as names are, merges applied.
    fn person_targets(&self, key: &str) -> Result<Vec<String>> {
        let db = &self.inner.db;
        let merges = db.person_merges()?;
        let root = |k: String| merges.get(&k).cloned().unwrap_or(k);
        let person = root(name_key(key));
        if person.is_empty() {
            return Ok(Vec::new());
        }
        Ok(db.cited_person_targets()?.into_iter().filter(|t| root(name_key(t)) == person).collect())
    }

    /// The snippet of a citing note: empty for a confidential note, and when the reference is
    /// not found as written (`](steno:…)`) in its body.
    fn snippet(&self, r: &BacklinkRow) -> Result<String> {
        if r.confidential {
            return Ok(String::new());
        }
        if r.kind == WIKILINK {
            let needle = format!("[[{}]]", r.target);
            let Some((text, at)) = self.inner.db.text_around(r.memo_id, &needle)? else { return Ok(String::new()) };
            return Ok(snippet_with(&text, at, needle.len(), wikilinks_as_text));
        }
        let Some(kind) = LinkKind::ALL.into_iter().find(|k| k.as_str() == r.kind) else { return Ok(String::new()) };
        let needle = format!("]({})", address(&LinkRef { kind, target: r.target.clone() }));
        let Some((text, at)) = self.inner.db.text_around(r.memo_id, &needle)? else { return Ok(String::new()) };
        Ok(snippet_of(&text, at, needle.len()))
    }
}

/// A citing note's title, as the lists name it (`memoListLabel`): its title, else its first line,
/// else « Note du <date> »; « Note confidentielle » for a confidential note without title.
fn backlink_title(r: &BacklinkRow, lang: &str) -> String {
    if r.confidential && r.title.trim().is_empty() {
        return crate::i18n::tr(lang, "Note confidentielle", "Confidential note");
    }
    crate::export::memo_stored_title(&r.title, &r.first_line).unwrap_or_else(|| crate::export::dated_note_title(&r.created_at, lang))
}

/// The line of `text` holding the reference whose destination (`](…)`, `needle_len` bytes) starts
/// at the byte `at`, as plain text (references read as their labels): at most
/// [`BEFORE_CHARS`] before the reference and [`SNIPPET_CHARS`] in all, `…` where it is cut.
pub(crate) fn snippet_of(text: &str, at: usize, needle_len: usize) -> String {
    snippet_with(text, at, needle_len, str::to_string)
}

/// `line` with each wikilink replaced by what it shows.
fn wikilinks_as_text(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut last = 0;
    for w in wikilinks(line) {
        out.push_str(&line[last..w.span.start]);
        out.push_str(wikilink_text(&line[w.span.start + 2..w.span.end - 2]));
        last = w.span.end;
    }
    out.push_str(&line[last..]);
    out
}

/// [`snippet_of`], both sides of the reference read by `read` first.
fn snippet_with(text: &str, at: usize, needle_len: usize, read: impl Fn(&str) -> String) -> String {
    let at_byte = if text.is_char_boundary(at) { at } else { text.len() };
    let line_start = text[..at_byte].rfind('\n').map_or(0, |i| i + 1);
    let line_end = text[at_byte..].find('\n').map_or(text.len(), |i| at_byte + i);
    // The window starts inside the line (it may have left out up to 3 bytes of a cut character):
    // its beginning is not shown.
    let cut_start = line_start == 0 && i64::try_from(at).unwrap_or(i64::MAX) + 3 >= AROUND_BYTES;
    let line = &text[line_start..line_end];
    let dest = at_byte - line_start;
    // The reference whose destination is the one found; else (in code, or around a reference the
    // scanner reads instead) the line is cut at the destination.
    let start = references(line).into_iter().find(|r| r.span.end == dest + needle_len).map_or(dest, |r| r.span.start);
    let plain = plain_line(&format!("{}{MARK}{}", read(&line[..start]), read(&line[start..])));
    let Some((before, after)) = plain.split_once(MARK) else {
        return crate::text::truncate(&plain.replace(MARK, ""), SNIPPET_CHARS);
    };
    let mut head: String = before.to_string();
    let mut cut = cut_start;
    let count = head.chars().count();
    if count > BEFORE_CHARS {
        let tail: String = head.chars().skip(count - BEFORE_CHARS).collect();
        // From the next word: never half of one.
        head = match tail.split_once(' ') {
            Some((_, rest)) if !rest.trim().is_empty() => rest.to_string(),
            _ => tail,
        };
        cut = true;
    }
    let head = if cut { format!("…{}", head.trim_start()) } else { head };
    let room = SNIPPET_CHARS.saturating_sub(head.chars().count()).max(1);
    let tail = crate::text::truncate(after, room);
    // `truncate` trims: keep the space between the two parts.
    let joint = if before.ends_with(char::is_whitespace) || after.starts_with(char::is_whitespace) { " " } else { "" };
    format!("{}{joint}{tail}", head.trim_end()).trim().to_string()
}
