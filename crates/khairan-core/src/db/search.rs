//! Full-text search.

use super::Db;
use super::corrections::corrected_summary;
use super::privacy::notes_rev;
use super::reports::report_notes_rev_col;
use crate::model::*;
use anyhow::Result;
use rusqlite::params;
use unicode_normalization::UnicodeNormalization;

/// Whether `text` matches the normalized FTS query `q` produced by [`fts_query`] (AND) or
/// [`fts_query_any`] (OR): used when a stale correlation section is stripped from a report before
/// answering an agent or `steno mcp` (#1191).
pub(super) fn fts_matches_text(text: &str, fts_q: &str) -> bool {
    let norm = crate::text::normalize(text);
    let any_mode = fts_q.contains(" OR ");
    let tokens: Vec<String> = fts_q
        .split_whitespace()
        .filter(|&w| w != "OR")
        .map(|w| crate::text::normalize(w.trim_matches(|c| c == '"' || c == '*')))
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return false;
    }
    if any_mode { tokens.iter().any(|t| norm.contains(t.as_str())) } else { tokens.iter().all(|t| norm.contains(t.as_str())) }
}

/// Extracts normalized search terms from a raw user query for [`extract_snippet`], matching
/// FTS5 `unicode61 remove_diacritics 2` word splitting (alphanumeric runs, diacritics stripped).
pub(super) fn snippet_terms(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    for word in input.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        buf.clear();
        fold_word_into(word, &mut buf);
        if !buf.is_empty() && !out.iter().any(|t| t == &buf) {
            out.push(buf.clone());
        }
    }
    out
}

/// Whether each of `terms` (see [`snippet_terms`]) is how a word of `text` starts.
fn holds_every_term(text: &str, terms: &[String]) -> bool {
    let mut scratch = String::new();
    let mut starts_a_word =
        |term| text.split(|c: char| !c.is_alphanumeric()).any(|word| word_matches_terms(word, std::slice::from_ref(term), &mut scratch));
    !terms.is_empty() && terms.iter().all(&mut starts_a_word)
}

/// Folds one alphanumeric word into `out`: lowercase, diacritics removed, `œ`/`æ` expanded.
fn fold_word_into(word: &str, out: &mut String) {
    for c in word.nfd() {
        if unicode_normalization::char::is_combining_mark(c) {
            continue;
        }
        match c {
            'œ' | 'Œ' => out.push_str("oe"),
            'æ' | 'Æ' => out.push_str("ae"),
            _ => {
                for l in c.to_lowercase() {
                    out.push(l);
                }
            }
        }
    }
}

fn word_matches_terms(word: &str, terms: &[String], scratch: &mut String) -> bool {
    if word.is_ascii() {
        let bytes = word.as_bytes();
        return terms.iter().any(|t| {
            let tb = t.as_bytes();
            t.is_ascii() && bytes.len() >= tb.len() && bytes[..tb.len()].eq_ignore_ascii_case(tb)
        });
    }
    scratch.clear();
    fold_word_into(word, scratch);
    terms.iter().any(|t| scratch.starts_with(t.as_str()))
}

/// Builds a compact single-line extract of up to `max_tokens` words around the **first** word
/// matching any prefix in `terms`, stopping as soon as the window is complete so large notes
/// (200 KB–1 MiB) never need to be tokenized in full (#1186). Returns `None` if no term matches.
pub(super) fn extract_snippet(text: &str, terms: &[String], max_tokens: usize) -> Option<String> {
    const CONTEXT_BEFORE: usize = 4;
    if text.is_empty() || terms.is_empty() || max_tokens == 0 {
        return None;
    }
    // Circular buffer of the last `CONTEXT_BEFORE` word-start byte offsets (zero heap allocation).
    let mut prev_starts = [0usize; CONTEXT_BEFORE];
    let mut seen_words = 0usize;
    let mut scratch = String::new();
    let mut iter = text.char_indices().peekable();

    let mut match_end = None;
    let mut win_start = 0usize;
    let mut tokens_in_win = 0usize;

    while let Some(&(ws, c)) = iter.peek() {
        if !c.is_alphanumeric() {
            iter.next();
            continue;
        }
        let mut we = ws + c.len_utf8();
        iter.next();
        while let Some(&(idx, ch)) = iter.peek() {
            if !ch.is_alphanumeric() {
                break;
            }
            we = idx + ch.len_utf8();
            iter.next();
        }
        if word_matches_terms(&text[ws..we], terms, &mut scratch) {
            let before = seen_words.min(CONTEXT_BEFORE);
            win_start = if before == 0 { ws } else { prev_starts[(seen_words - before) % CONTEXT_BEFORE] };
            tokens_in_win = before + 1;
            match_end = Some(we);
            break;
        }
        prev_starts[seen_words % CONTEXT_BEFORE] = ws;
        seen_words += 1;
    }

    let mut win_end = match_end?;
    while tokens_in_win < max_tokens {
        // Advance to next alphanumeric word.
        while let Some(&(_, c)) = iter.peek() {
            if c.is_alphanumeric() {
                break;
            }
            iter.next();
        }
        let Some(&(ws, c)) = iter.peek() else { break };
        let mut we = ws + c.len_utf8();
        iter.next();
        while let Some(&(idx, ch)) = iter.peek() {
            if !ch.is_alphanumeric() {
                break;
            }
            we = idx + ch.len_utf8();
            iter.next();
        }
        win_end = we;
        tokens_in_win += 1;
    }

    Some(format_snippet_window(text, win_start, win_end))
}

/// Fallback extract of the first `max_tokens` words when the match came from a non-alphanumeric
/// boundary or another field.
pub(super) fn leading_snippet(text: &str, max_tokens: usize) -> String {
    if text.is_empty() || max_tokens == 0 {
        return String::new();
    }
    let mut iter = text.char_indices().peekable();
    let mut win_start = None;
    let mut win_end = 0usize;
    let mut count = 0usize;
    while count < max_tokens {
        while let Some(&(_, c)) = iter.peek() {
            if c.is_alphanumeric() {
                break;
            }
            iter.next();
        }
        let Some(&(ws, c)) = iter.peek() else { break };
        if win_start.is_none() {
            win_start = Some(ws);
        }
        let mut we = ws + c.len_utf8();
        iter.next();
        while let Some(&(idx, ch)) = iter.peek() {
            if !ch.is_alphanumeric() {
                break;
            }
            we = idx + ch.len_utf8();
            iter.next();
        }
        win_end = we;
        count += 1;
    }
    match win_start {
        Some(start) => format_snippet_window(text, start, win_end),
        None => String::new(),
    }
}

fn format_snippet_window(text: &str, start: usize, end: usize) -> String {
    let lead_ellipsis = text[..start].chars().any(|c| !c.is_whitespace());
    let trail_ellipsis = text[end..].chars().any(|c| !c.is_whitespace());
    let slice = &text[start..end];
    let mut out = String::with_capacity(slice.len() + 6);
    if lead_ellipsis {
        out.push('…');
    }
    let mut in_ws = false;
    for c in slice.chars() {
        if c.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(c);
            in_ws = false;
        }
    }
    if trail_ellipsis {
        out.push('…');
    }
    out
}

/// Transforme une saisie libre en requête FTS5 sûre (préfixes, ET implicite).
pub(super) fn fts_query(input: &str) -> Option<String> {
    let toks: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        // "-" and "_" are separators for unicode61: a token made only of them is an empty
        // phrase, and `""*` is an FTS5 syntax error.
        .filter(|t| t.chars().any(char::is_alphanumeric))
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    if toks.is_empty() { None } else { Some(toks.join(" ")) }
}

/// Whether `input` holds a word a full-text search can look for (at least one letter or digit).
/// An empty or punctuation-only query has none, and must not be read as "no text filter".
pub fn has_search_terms(input: &str) -> bool {
    fts_query(input).is_some()
}

/// Requête FTS5 « au moins un des mots significatifs » (questions en langage naturel).
pub(super) fn fts_query_any(input: &str) -> Option<String> {
    const STOP: &[&str] = &[
        "les", "des", "une", "est", "que", "qui", "quoi", "quel", "quelle", "quels", "quelles", "pour", "sur", "dans", "avec", "par",
        "pas", "plus", "aux", "ont", "fait", "faire", "été", "etait", "decide", "décidé", "dit", "comment", "pourquoi", "quand", "où",
        "nous", "vous", "ils", "elle", "cette", "ces", "son", "ses", "leur", "the", "and",
    ];
    let toks: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .filter(|t| t.chars().count() >= 3 && t.chars().any(char::is_alphanumeric) && !STOP.contains(&t.to_lowercase().as_str()))
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    if toks.is_empty() { None } else { Some(toks.join(" OR ")) }
}

/// How many of the meetings found by their title come before what was said: those of a weekly meeting all have the same one.
const TITLES_FIRST: usize = 5;

impl Db {
    // ---------------------------------------------------------------- recherche

    /// Full-text search in transcripts and meeting notes (asides excluded) and summaries, plus the
    /// meetings by their title (`title` hits: the latest come first, the others after the extracts), the
    /// user's extracts (`extract` hits), notes outside meetings (`memo` hits) and the files attached
    /// to them (`memo_file` hits, last), for the user
    /// themselves: confidential meetings and confidential notes included. For the user's own
    /// interface only, never for an agent or `steno mcp` (they use [`Db::search_public`] and
    /// [`Db::search_relevant`], which never return notes outside meetings).
    pub fn search(&self, query: &str, limit: i64) -> Result<Vec<SearchHit>> {
        self.search_in(query, limit, None)
    }

    /// [`Db::search`] limited to one project's meetings, extracts and notes outside meetings
    /// (`None`: all of them). Same reader: the user's own interface only.
    pub fn search_in(&self, query: &str, limit: i64, project_id: Option<i64>) -> Result<Vec<SearchHit>> {
        self.search_filtered(query, limit, project_id, None)
    }

    /// [`Db::search_in`] also limited to the meetings with the tag `tag` (their extracts with them)
    /// and to the notes outside meetings with it (compared without case; `None` or empty: all of
    /// them): the project and the tag filter the `memo` hits too. Returns confidential notes outside meetings: for the user's own
    /// interface only, never for an agent or `steno mcp`.
    pub fn search_filtered(&self, query: &str, limit: i64, project_id: Option<i64>, tag: Option<&str>) -> Result<Vec<SearchHit>> {
        let Some(q) = fts_query(query) else { return Ok(vec![]) };
        let tag = tag.and_then(crate::inbound::tags::filter_key);
        let mut hits = self.search_titles(query, limit, project_id, tag.as_deref())?;
        let others = hits.split_off(hits.len().min(TITLES_FIRST));
        hits.extend(self.search_fts(&q, limit, true, project_id, tag.as_deref())?);
        hits.extend(self.search_extracts(query, limit, project_id, tag.as_deref())?);
        hits.extend(others);
        // The user's own notes outside meetings, confidential ones included: this is the only
        // search that reads them.
        hits.extend(self.search_memos(&q, query, limit, project_id, tag.as_deref())?);
        // The text and names of the files attached to them, from their own index: hits under their
        // note, never mixed into the notes' index that `list_memo_summaries { query }` reads.
        hits.extend(self.search_memo_files(&q, query, limit, project_id, tag.as_deref())?);
        Ok(hits)
    }

    /// The meetings whose title holds every word of `query`, the latest first. The titles are in no index: there are only as many
    /// as there are meetings.
    fn search_titles(&self, query: &str, limit: i64, project_id: Option<i64>, tag: Option<&str>) -> Result<Vec<SearchHit>> {
        let (terms, limit) = (snippet_terms(query), usize::try_from(limit)?);
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT m.id, m.title, m.started_at FROM live_meetings m \
                 WHERE m.title IS NOT NULL AND (?1 IS NULL OR m.project_id = ?1) \
                   AND (?2 IS NULL OR EXISTS (SELECT 1 FROM live_meeting_tags g WHERE g.meeting_id = m.id AND g.tag_key = ?2)) \
                 ORDER BY unixepoch(m.started_at) DESC, m.id DESC",
            )?;
            let mut rows = st.query(params![project_id, tag])?;
            let mut out = Vec::new();
            while out.len() < limit
                && let Some(r) = rows.next()?
            {
                let title: String = r.get(1)?;
                if holds_every_term(&title, &terms) {
                    out.push(SearchHit {
                        meeting_id: r.get(0)?,
                        snippet: title.clone(),
                        title: Some(title),
                        started_at: r.get(2)?,
                        kind: "title".into(),
                        ts: None,
                        segment_id: None,
                        extract_id: None,
                        memo_id: None,
                        file_id: None,
                        file_name: None,
                    });
                }
            }
            Ok(out)
        })
    }

    /// Full-text search without confidential meetings (MCP server, third-party tools).
    pub fn search_public(&self, query: &str, limit: i64) -> Result<Vec<SearchHit>> {
        self.search_public_in(query, limit, None)
    }

    /// [`Db::search_public`] limited to one project's meetings (`None`: all of them).
    pub fn search_public_in(&self, query: &str, limit: i64, project_id: Option<i64>) -> Result<Vec<SearchHit>> {
        self.search_public_filtered(query, limit, project_id, None)
    }

    /// [`Db::search_public_in`] also limited to the meetings with the tag `tag` (compared without
    /// case; `None` or empty: all of them).
    pub fn search_public_filtered(&self, query: &str, limit: i64, project_id: Option<i64>, tag: Option<&str>) -> Result<Vec<SearchHit>> {
        let Some(q) = fts_query(query) else { return Ok(vec![]) };
        let tag = tag.and_then(crate::inbound::tags::filter_key);
        self.search_fts(&q, limit, false, project_id, tag.as_deref())
    }

    /// "At least one word" search for natural-language questions. The excerpts go to the AI
    /// agent: never a confidential meeting.
    pub fn search_relevant(&self, question: &str, limit: i64) -> Result<Vec<SearchHit>> {
        self.search_relevant_in(question, limit, RequestScope::AllMeetings)
    }

    /// [`Db::search_relevant`] in the meetings the request may draw from.
    pub fn search_relevant_in(&self, question: &str, limit: i64, scope: RequestScope) -> Result<Vec<SearchHit>> {
        let Some(q) = fts_query_any(question) else { return Ok(vec![]) };
        self.search_fts(&q, limit, false, scope.project_id(), None)
    }

    /// `tag`: the key of the tag the meetings must have (`None`: any meeting).
    fn search_fts(
        &self,
        q: &str,
        limit: i64,
        include_confidential: bool,
        project_id: Option<i64>,
        tag: Option<&str>,
    ) -> Result<Vec<SearchHit>> {
        self.with(|c| {
            let mut out = vec![];
            let mut st = c.prepare(
                "SELECT s.meeting_id, m.title, m.started_at, snippet(segments_fts, 0, '', '', '…', 16), s.ts, s.id \
                 FROM segments_fts JOIN live_segments s ON s.id = segments_fts.rowid JOIN live_meetings m ON m.id = s.meeting_id \
                 WHERE segments_fts MATCH ?1 AND s.private = 0 AND s.is_echo = 0 AND (?3 OR m.confidential = 0) \
                   AND (?4 IS NULL OR m.project_id = ?4) AND (?5 IS NULL OR EXISTS (SELECT 1 FROM live_meeting_tags g WHERE g.meeting_id = m.id AND g.tag_key = ?5)) \
                 ORDER BY bm25(segments_fts) LIMIT ?2",
            )?;
            let rows = st.query_map(params![q, limit, include_confidential, project_id, tag], |r| {
                Ok(SearchHit {
                    meeting_id: r.get(0)?,
                    title: r.get(1)?,
                    started_at: r.get(2)?,
                    kind: "segment".into(),
                    snippet: r.get(3)?,
                    ts: r.get(4)?,
                    segment_id: Some(r.get(5)?),
                    extract_id: None,
                    memo_id: None,
                    file_id: None,
                    file_name: None,
                })
            })?;
            for h in rows {
                out.push(h?);
            }
            // The user's notes, those typed during an aside left out.
            let mut st = c.prepare(
                "SELECT n.meeting_id, m.title, m.started_at, snippet(notes_fts, 0, '', '', '…', 16), n.ts, n.text \
                 FROM notes_fts JOIN live_notes n ON n.id = notes_fts.rowid JOIN live_meetings m ON m.id = n.meeting_id \
                 WHERE notes_fts MATCH ?1 AND n.private = 0 AND (?3 OR m.confidential = 0) \
                   AND (?4 IS NULL OR m.project_id = ?4) AND (?5 IS NULL OR EXISTS (SELECT 1 FROM live_meeting_tags g WHERE g.meeting_id = m.id AND g.tag_key = ?5)) \
                 ORDER BY bm25(notes_fts) LIMIT ?2",
            )?;
            let rows = st.query_map(params![q, limit, include_confidential, project_id, tag], |r| {
                let hit = SearchHit {
                    meeting_id: r.get(0)?,
                    title: r.get(1)?,
                    started_at: r.get(2)?,
                    kind: "note".into(),
                    snippet: r.get(3)?,
                    ts: r.get(4)?,
                    segment_id: None,
                    extract_id: None,
                    memo_id: None,
                    file_id: None,
                    file_name: None,
                };
                Ok((hit, r.get::<_, Option<String>>(5)?))
            })?;
            for h in rows {
                let (hit, text) = h?;
                // For an agent or `steno mcp`: a line citing something confidential, or gone, is
                // left out, as its label is in the index (`hide_confidential_references`).
                if !include_confidential && super::links::cites_hidden(c, text.as_deref().unwrap_or_default())? {
                    continue;
                }
                out.push(hit);
            }
            let rev = if include_confidential { 0 } else { notes_rev(c)? };
            let corr_col = if include_confidential { "NULL".into() } else { report_notes_rev_col(c, "reports", "r.")? };
            let mut st = c.prepare(&format!(
                "SELECT r.meeting_id, m.title, m.started_at, snippet(reports_fts, 0, '', '', '…', 16), r.markdown, {corr_col} \
                 FROM reports_fts JOIN live_reports r ON r.rowid = reports_fts.rowid JOIN live_meetings m ON m.id = r.meeting_id \
                 WHERE reports_fts MATCH ?1 AND (?3 OR m.confidential = 0) AND (?4 IS NULL OR m.project_id = ?4) \
                   AND (?5 IS NULL OR EXISTS (SELECT 1 FROM live_meeting_tags g WHERE g.meeting_id = m.id AND g.tag_key = ?5)) \
                 ORDER BY bm25(reports_fts) LIMIT ?2"
            ))?;
            let rows = st.query_map(params![q, limit, include_confidential, project_id, tag], |r| {
                let hit = SearchHit {
                    meeting_id: r.get(0)?,
                    title: r.get(1)?,
                    started_at: r.get(2)?,
                    kind: "report".into(),
                    snippet: r.get(3)?,
                    ts: None,
                    segment_id: None,
                    extract_id: None,
                    memo_id: None,
                    file_id: None,
                    file_name: None,
                };
                Ok((hit, r.get::<_, Option<String>>(4)?, r.get::<_, Option<i64>>(5)?))
            })?;
            for h in rows {
                let (mut hit, md, corr_rev) = h?;
                let md = md.unwrap_or_default();
                // Words corrected away or removed by hand (#1290) never match or supply a snippet,
                // nor, for an agent or `steno mcp`, a stale correlation section (#1191).
                let mut shown = corrected_summary(c, &hit.meeting_id, md.clone())?;
                if !include_confidential && corr_rev.is_some_and(|v| v != rev) {
                    shown = crate::report::remove_section(&shown, crate::correlate::SECTION);
                }
                if shown != md {
                    if !fts_matches_text(&shown, q) {
                        continue;
                    }
                    hit.snippet = crate::text::truncate(&shown.split_whitespace().collect::<Vec<_>>().join(" "), 160);
                }
                out.push(hit);
            }
            Ok(out)
        })
    }

    /// Nombre d'occurrences d'un mot dans les segments `me`/`them` des N dernières
    /// réunions, hors commandes. Renvoie (occurrences, réunions examinées).
    pub(crate) fn count_word_in_recent(&self, word: &str, n_meetings: i64) -> Result<(i64, i64)> {
        let Some(q) = fts_query(word) else { return Ok((0, 0)) };
        let ids = self.recent_meeting_ids(n_meetings)?;
        if ids.is_empty() {
            return Ok((0, 0));
        }
        let n = i64::try_from(ids.len())?;
        let count = self.with(|c| {
            let mut total = 0i64;
            let mut st = c.prepare(
                "SELECT COUNT(*) FROM segments_fts JOIN live_segments s ON s.id = segments_fts.rowid \
                 WHERE segments_fts MATCH ?1 AND s.meeting_id = ?2 AND s.request_id IS NULL AND s.is_echo = 0",
            )?;
            for id in &ids {
                total += st.query_row(params![q, id], |r| r.get::<_, i64>(0))?;
            }
            Ok(total)
        })?;
        Ok((count, n))
    }
}

#[cfg(test)]
mod snippet_tests {
    use super::*;

    #[test]
    fn extract_snippet_handles_diacritics_prefixes_and_ellipses() {
        let terms = snippet_terms("ecran oeuvre");
        let text = "Première phrase longue avant la suite du texte avec trois écrans lumineux pour le bureau moderne et d'autres détails après la fin de l'extrait attendu ici.";
        let s = extract_snippet(text, &terms, 8).expect("matches écrans");
        assert!(s.starts_with('…'), "{s}");
        assert!(s.ends_with('…'), "{s}");
        assert!(s.contains("écrans"), "{s}");

        // Ligature expansion (`œ` -> `oe`).
        let s2 = extract_snippet("Mise en œuvre rapide", &terms, 16).expect("matches œuvre");
        assert_eq!(s2, "Mise en œuvre rapide");

        // Short text keeps no leading or trailing ellipsis.
        let s3 = extract_snippet("Le budget\ndu   projet", &snippet_terms("budget"), 16).unwrap();
        assert_eq!(s3, "Le budget du projet");
    }

    #[test]
    fn extract_snippet_finds_match_at_end_of_large_note() {
        let mut big = "alpha beta gamma delta ".repeat(9_000); // ~207 KB
        big.push_str("Validation finale du budget annuel confirmée.");
        let terms = snippet_terms("budget");
        let s = extract_snippet(&big, &terms, 16).expect("match at end");
        assert!(s.starts_with('…'), "{s}");
        assert!(s.contains("budget annuel confirmée"), "{s}");
    }
}
