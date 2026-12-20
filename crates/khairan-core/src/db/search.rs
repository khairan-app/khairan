//! Full-text search.

use super::Db;
use super::privacy::notes_rev;
use super::reports::report_notes_rev_col;
use crate::model::*;
use anyhow::Result;
use rusqlite::params;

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

impl Db {
    // ---------------------------------------------------------------- recherche

    /// Full-text search in transcripts and meeting notes (asides excluded) and summaries, plus the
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
        let mut hits = self.search_fts(&q, limit, true, project_id, tag.as_deref())?;
        hits.extend(self.search_extracts(query, limit, project_id, tag.as_deref())?);
        // The user's own notes outside meetings, confidential ones included: this is the only
        // search that reads them.
        hits.extend(self.search_memos(&q, limit, project_id, tag.as_deref())?);
        // The text and names of the files attached to them, from their own index: hits under their
        // note, never mixed into the notes' index that `list_memo_summaries { query }` reads.
        hits.extend(self.search_memo_files(&q, limit, project_id, tag.as_deref())?);
        Ok(hits)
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
                 FROM segments_fts JOIN segments s ON s.id = segments_fts.rowid JOIN meetings m ON m.id = s.meeting_id \
                 WHERE segments_fts MATCH ?1 AND s.private = 0 AND s.is_echo = 0 AND (?3 OR m.confidential = 0) \
                   AND (?4 IS NULL OR m.project_id = ?4) AND (?5 IS NULL OR EXISTS (SELECT 1 FROM meeting_tags g WHERE g.meeting_id = m.id AND g.tag_key = ?5)) \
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
                 FROM notes_fts JOIN notes n ON n.id = notes_fts.rowid JOIN meetings m ON m.id = n.meeting_id \
                 WHERE notes_fts MATCH ?1 AND n.private = 0 AND (?3 OR m.confidential = 0) \
                   AND (?4 IS NULL OR m.project_id = ?4) AND (?5 IS NULL OR EXISTS (SELECT 1 FROM meeting_tags g WHERE g.meeting_id = m.id AND g.tag_key = ?5)) \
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
                 FROM reports_fts JOIN reports r ON r.rowid = reports_fts.rowid JOIN meetings m ON m.id = r.meeting_id \
                 WHERE reports_fts MATCH ?1 AND (?3 OR m.confidential = 0) AND (?4 IS NULL OR m.project_id = ?4) \
                   AND (?5 IS NULL OR EXISTS (SELECT 1 FROM meeting_tags g WHERE g.meeting_id = m.id AND g.tag_key = ?5)) \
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
                // For an agent or `steno mcp`: a stale correlation section (#1191) never matches or
                // supplies a snippet.
                if !include_confidential && corr_rev.is_some_and(|v| v != rev) {
                    let stripped = crate::report::remove_section(md.as_deref().unwrap_or_default(), crate::correlate::SECTION);
                    if !fts_matches_text(&stripped, q) {
                        continue;
                    }
                    hit.snippet = crate::text::truncate(&stripped.split_whitespace().collect::<Vec<_>>().join(" "), 160);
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
                "SELECT COUNT(*) FROM segments_fts JOIN segments s ON s.id = segments_fts.rowid \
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
