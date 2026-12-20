//! Chapters of a meeting's transcript and the extracts its summary suggests (issue #1030). Both
//! come from the summary job, with no AI call of their own (`report::write`); the user keeps or
//! dismisses each suggestion, and nothing is saved as an extract without them.

use super::Core;
use super::extracts::checked_title;
use crate::events::CoreEvent;
use crate::model::{Chapter, Extract, ExtractSuggestion};
use anyhow::{Context, Result, bail};

impl Core {
    /// The chapters of a meeting's transcript, in its order (none without a summary).
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn list_chapters(&self, meeting_id: &str) -> Result<Vec<Chapter>> {
        self.inner.db.chapters(meeting_id)
    }

    /// The extracts the meeting's summary suggests, not kept nor dismissed yet, in the order of the
    /// transcript. Never of a confidential meeting.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn list_extract_suggestions(&self, meeting_id: &str) -> Result<Vec<ExtractSuggestion>> {
        self.inner.db.extract_suggestions(meeting_id)
    }

    /// Keeps a suggested extract: its sentences still in the transcript become an extract, titled
    /// `title` (one line; empty or `None`: the suggestion's title), and the suggestion is gone.
    ///
    /// # Errors
    ///
    /// Refused for an unknown suggestion, one whose passage is no longer in the transcript, a
    /// confidential meeting, and a title over `MAX_EXTRACT_TITLE` characters.
    pub fn keep_extract_suggestion(&self, id: i64, title: Option<&str>) -> Result<Extract> {
        let title = checked_title(title)?;
        let (extract, _) = self.inner.db.keep_extract_suggestion(id, title.as_deref())?;
        self.inner.emit(CoreEvent::MeetingsChanged);
        self.inner.db.extract(extract)?.context("extrait introuvable")
    }

    /// Dismisses a suggested extract: it is deleted, the transcript is unchanged.
    ///
    /// # Errors
    ///
    /// Refused for an unknown suggestion.
    pub fn dismiss_extract_suggestion(&self, id: i64) -> Result<()> {
        if self.inner.db.dismiss_extract_suggestion(id)?.is_none() {
            bail!("extrait suggéré introuvable");
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }
}
