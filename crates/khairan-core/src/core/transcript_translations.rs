//! Commands of the translation of a meeting's transcript (#1028): what it would send, ask, cancel,
//! read, delete.

use super::{Core, Inner};
use crate::events::CoreEvent;
use crate::model::{JobKind, Meeting, MeetingDetail, TranscriptTranslationPlan, TranscriptTranslations, TranslatedSentence};
use crate::{translate, translate_transcript};
use anyhow::{Context, Result, bail};

const NO_TRANSLATION: &str = "aucune traduction dans cette langue";

/// What the meeting page lists with a transcript: its translations without their text, and the one
/// being written. `None` while the meeting is listened to, and without a sentence.
pub(super) fn of(inner: &Inner, d: &MeetingDetail) -> Result<Option<TranscriptTranslations>> {
    let id = &d.meeting.id;
    let total = inner.db.translatable_sentences(id)?;
    if d.meeting.status == "live" || total == 0 {
        return Ok(None);
    }
    Ok(Some(TranscriptTranslations {
        total,
        list: inner.db.transcript_translations(id)?,
        job: super::report_translations::job_of(inner, JobKind::TranslateTranscript, id)?,
        unavailable: translate::target(inner, &d.meeting).err().map(|e| crate::i18n_messages::localize(inner.lang(), &format!("{e:#}"))),
    }))
}

impl Core {
    /// What a translation into `language` would send, to say it before: the sentences not yet
    /// translated, the number of requests and the agent that gets them.
    ///
    /// # Errors
    ///
    /// Refused as [`Core::translate_transcript`], a translation being written aside.
    pub fn transcript_translation_plan(&self, meeting_id: &str, language: &str) -> Result<TranscriptTranslationPlan> {
        let meeting = self.translatable_meeting(meeting_id, language)?;
        let missing = translate_transcript::missing(&self.inner, meeting_id, language)?;
        if missing.is_empty() {
            let done = self.inner.db.translatable_sentences(meeting_id)? > 0;
            bail!(if done { "la transcription est déjà traduite dans cette langue" } else { "aucune phrase à traduire" });
        }
        let target = translate::target(&self.inner, &meeting)?;
        Ok(TranscriptTranslationPlan {
            sentences: missing.len(),
            requests: translate_transcript::requests(&self.inner, &missing, &target),
            agent: target.agent,
        })
    }

    /// Asks for the translation into `language` of the sentences not yet translated, by the agent of
    /// the meeting's summaries, or by the local AI only for a confidential meeting or project
    /// (D-001, D-026).
    ///
    /// # Errors
    ///
    /// Refused for an unknown language, a meeting not finished, nothing left to translate, when
    /// nobody may translate it, and while another translation of its transcript is being written.
    pub fn translate_transcript(&self, meeting_id: &str, language: &str) -> Result<()> {
        self.transcript_translation_plan(meeting_id, language)?;
        let payload = serde_json::json!({ "language": language });
        self.inner.db.enqueue_translation(JobKind::TranslateTranscript, meeting_id, &payload)?;
        self.inner.emit(CoreEvent::MeetingsChanged);
        self.inner.jobs_notify.notify_one();
        Ok(())
    }

    fn translatable_meeting(&self, meeting_id: &str, language: &str) -> Result<Meeting> {
        if !translate::LANGUAGES.iter().any(|(code, _)| *code == language) {
            bail!("langue de traduction inconnue");
        }
        let meeting = self.inner.db.get_meeting(meeting_id)?.context("réunion introuvable")?;
        if meeting.status == "live" {
            bail!("la réunion n'est pas terminée");
        }
        Ok(meeting)
    }

    /// Cancels the translation being written: its run is stopped, and the sentences already
    /// translated stay. Also sets aside the failure of the last one.
    pub fn cancel_transcript_translation(&self, meeting_id: &str) -> Result<()> {
        let running = self.inner.db.cancel_translation(JobKind::TranslateTranscript, meeting_id)?;
        self.inner.cancel_job_runs(&running);
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// The sentences translated into `language`.
    pub fn transcript_translation(&self, meeting_id: &str, language: &str) -> Result<Vec<TranslatedSentence>> {
        let sentences = self.inner.db.sentence_translations(meeting_id, language)?;
        if sentences.is_empty() {
            bail!(NO_TRANSLATION);
        }
        Ok(sentences)
    }

    /// Deletes a translation; the backups that hold it are replaced within a minute.
    pub fn delete_transcript_translation(&self, meeting_id: &str, language: &str) -> Result<()> {
        if !self.inner.db.delete_transcript_translation(meeting_id, language)? {
            bail!(NO_TRANSLATION);
        }
        crate::maintenance::backups_outdated(&self.inner.db);
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// The transcript's export with its translation into `language`, whose labels it takes: French
    /// for French, English for the others.
    pub(super) fn translated_transcript_export(&self, id: &str, format: &str, language: &str) -> Result<Vec<u8>> {
        let translated = self.transcript_translation(id, language)?.into_iter().map(|s| (s.segment_id, s.text)).collect();
        let labels = if language == "fr" { "fr" } else { "en" };
        Ok(crate::export::transcript_export(&self.inner.db, id, format, labels, &translated)?.into_bytes())
    }
}
