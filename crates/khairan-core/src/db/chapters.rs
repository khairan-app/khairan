//! Chapters of a meeting's transcript and the extracts its summary suggests (issue #1030), both
//! written by the summary job (`report::write`) along with the summary.
//!
//! A chapter points at the sentence it starts at; a suggestion at its sentences. What they show is
//! read from the transcript as it is now: a deleted sentence takes its chapter with it and leaves
//! the suggestions it was in, and an aside sentence or an echo is never shown in either (the core
//! never sends one to the agent, so none is anchored on one: this is a second barrier). A summary
//! written again replaces both; editing the summary by hand or restoring an earlier version keeps
//! them. A confidential meeting has no suggestion, and its chapters are deleted when it becomes so
//! (`db/privacy.rs`).

use super::Db;
use super::extracts::{SENTENCE_COLS, SENTENCE_ORDER, SPEAKER_JOIN, sentence_row};
use crate::model::{Chapter, ExtractSuggestion};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

/// A chapter about to be saved: the sentence it starts at and its title (already cleaned).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewChapter {
    pub segment_id: i64,
    pub title: String,
}

/// An extract suggestion about to be saved: its title (already cleaned) and its sentences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewSuggestion {
    pub title: String,
    pub segment_ids: Vec<i64>,
}

/// Replaces the meeting's chapters and extract suggestions by those of a summary just written, in
/// its transaction. Only sentences of the meeting that are neither an aside nor an echo are kept
/// (each one starts one chapter at most); a suggestion left without a sentence is not saved, and a
/// confidential meeting gets none.
pub(super) fn replace_outline(
    t: &Transaction<'_>,
    meeting_id: &str,
    chapters: &[NewChapter],
    suggestions: &[NewSuggestion],
) -> rusqlite::Result<()> {
    t.execute("DELETE FROM chapters WHERE meeting_id=?1", [meeting_id])?;
    t.execute("DELETE FROM extract_suggestions WHERE meeting_id=?1", [meeting_id])?;
    insert_chapters(t, meeting_id, chapters)?;
    let confidential: bool =
        t.query_row("SELECT confidential <> 0 FROM live_meetings WHERE id=?1", [meeting_id], |r| r.get(0)).optional()?.unwrap_or(true);
    if confidential {
        return Ok(());
    }
    for s in suggestions {
        t.execute("INSERT INTO extract_suggestions (meeting_id, title) VALUES (?1,?2)", params![meeting_id, s.title])?;
        let id = t.last_insert_rowid();
        let mut kept = 0;
        for seg in &s.segment_ids {
            kept += t.execute(
                "INSERT OR IGNORE INTO extract_suggestion_segments (suggestion_id, segment_id) \
                 SELECT ?1, id FROM live_segments WHERE id=?2 AND meeting_id=?3 AND private=0 AND is_echo=0",
                params![id, seg, meeting_id],
            )?;
        }
        if kept == 0 {
            t.execute("DELETE FROM extract_suggestions WHERE id=?1", [id])?;
        }
    }
    Ok(())
}

/// Adds chapters to the meeting (see [`replace_outline`]): a sentence of another meeting, an aside,
/// an echo or a sentence that already starts a chapter is left out.
pub(super) fn insert_chapters(t: &Transaction<'_>, meeting_id: &str, chapters: &[NewChapter]) -> rusqlite::Result<()> {
    for c in chapters.iter().filter(|c| !c.title.trim().is_empty()) {
        t.execute(
            "INSERT INTO chapters (meeting_id, segment_id, title) \
             SELECT ?1, s.id, ?3 FROM live_segments s WHERE s.id=?2 AND s.meeting_id=?1 AND s.private=0 AND s.is_echo=0 \
               AND NOT EXISTS (SELECT 1 FROM live_chapters c WHERE c.segment_id = s.id)",
            params![meeting_id, c.segment_id, c.title],
        )?;
    }
    Ok(())
}

/// The sentences of a suggestion as the transcript holds them now (asides and echoes left out).
fn suggestion_sentences(c: &Connection, id: i64) -> rusqlite::Result<Vec<crate::model::ExtractSentence>> {
    let mut st = c.prepare_cached(&format!(
        "SELECT {SENTENCE_COLS} FROM extract_suggestion_segments x JOIN live_segments s ON s.id = x.segment_id {SPEAKER_JOIN} \
         WHERE x.suggestion_id = ?1 AND s.private = 0 AND s.is_echo = 0 {SENTENCE_ORDER}"
    ))?;
    let rows = st.query_map([id], sentence_row)?;
    rows.collect()
}

/// Start and end of sentences on the transcript's timeline (`None` when none has a time).
fn span(sentences: &[crate::model::ExtractSentence]) -> (Option<f64>, Option<f64>) {
    let starts = sentences.iter().filter_map(|s| s.t0.filter(|t| t.is_finite()));
    let ends = sentences.iter().filter_map(|s| s.t1.or(s.t0).filter(|t| t.is_finite()));
    (starts.reduce(f64::min), ends.reduce(f64::max))
}

impl Db {
    /// The chapters of a meeting, in the order of its transcript. A chapter whose sentence is now an
    /// aside or an echo is left out.
    pub fn chapters(&self, meeting_id: &str) -> Result<Vec<Chapter>> {
        self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT c.id, c.meeting_id, c.segment_id, s.ts, s.t0, c.title FROM live_chapters c JOIN live_segments s ON s.id = c.segment_id \
                 WHERE c.meeting_id = ?1 AND s.private = 0 AND s.is_echo = 0 ORDER BY COALESCE(s.t0, 0), s.seq",
            )?;
            let rows = st.query_map([meeting_id], |r| {
                Ok(Chapter { id: r.get(0)?, meeting_id: r.get(1)?, segment_id: r.get(2)?, ts: r.get(3)?, t0: r.get(4)?, title: r.get(5)? })
            })?;
            rows.collect()
        })
    }

    /// The extracts the summary suggests for a meeting, in the order of its transcript (by their
    /// first sentence). One with no sentence left, or of a confidential meeting, is left out.
    pub fn extract_suggestions(&self, meeting_id: &str) -> Result<Vec<ExtractSuggestion>> {
        self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT x.id, x.meeting_id, x.title FROM live_extract_suggestions x JOIN live_meetings m ON m.id = x.meeting_id \
                 WHERE x.meeting_id = ?1 AND m.confidential = 0 ORDER BY x.id",
            )?;
            let heads = st
                .query_map([meeting_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut out = vec![];
            for (id, meeting_id, title) in heads {
                let sentences = suggestion_sentences(c, id)?;
                if sentences.is_empty() {
                    continue;
                }
                let (t0, t1) = span(&sentences);
                out.push(ExtractSuggestion { id, meeting_id, title, t0, t1, sentences });
            }
            out.sort_by(|a, b| a.t0.unwrap_or(0.0).total_cmp(&b.t0.unwrap_or(0.0)));
            Ok(out)
        })
    }

    /// Keeps a suggestion: its sentences still in the transcript become an extract, titled `title`
    /// (already checked) or else with the suggestion's title, and the suggestion is gone. Returns the
    /// extract's id and its meeting.
    ///
    /// # Errors
    ///
    /// Refused, writing nothing, for an unknown suggestion, one whose sentences are no longer in the
    /// transcript, and a confidential meeting (as [`Db::create_extract`]).
    pub(crate) fn keep_extract_suggestion(&self, id: i64, title: Option<&str>) -> Result<(i64, String)> {
        self.try_tx(|t| {
            let (meeting_id, own): (String, String) = t
                .query_row("SELECT meeting_id, title FROM live_extract_suggestions WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?
                .context("extrait suggéré introuvable")?;
            let ids: Vec<i64> = suggestion_sentences(t, id)?.into_iter().map(|s| s.segment_id).collect();
            if ids.is_empty() {
                bail!("ce passage n'est plus dans la transcription");
            }
            let title = title.map(str::trim).filter(|t| !t.is_empty()).unwrap_or(own.as_str());
            let extract = super::extracts::insert_extract(t, &meeting_id, &ids, Some(title))?;
            t.execute("DELETE FROM extract_suggestions WHERE id=?1", [id])?;
            Ok((extract, meeting_id))
        })
    }

    /// Dismisses a suggestion: it is deleted, nothing else changes. Returns its meeting, `None` for
    /// an unknown one.
    pub(crate) fn dismiss_extract_suggestion(&self, id: i64) -> Result<Option<String>> {
        self.tx(|t| {
            let meeting: Option<String> =
                t.query_row("SELECT meeting_id FROM live_extract_suggestions WHERE id=?1", [id], |r| r.get(0)).optional()?;
            t.execute("DELETE FROM extract_suggestions WHERE id=?1 AND EXISTS (SELECT 1 FROM live_extract_suggestions WHERE id=?1)", [id])?;
            Ok(meeting)
        })
    }
}
