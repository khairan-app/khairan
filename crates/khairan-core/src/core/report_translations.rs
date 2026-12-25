//! Commands of the translation of a meeting's summary (#1028): ask, cancel, read, delete.

use super::{Core, Inner};
use crate::events::CoreEvent;
use crate::model::{JobKind, MeetingDetail, ReportTranslation, ReportTranslations, TranslationJob};
use crate::translate;
use anyhow::{Context, Result, bail};

const NO_TRANSLATION: &str = "aucune traduction dans cette langue";

/// What the meeting page lists with a summary: its translations without their text, and the one
/// being written. `None` without a summary.
pub(super) fn of(inner: &Inner, d: &MeetingDetail) -> Result<Option<ReportTranslations>> {
    let Some(source) = crate::export::summary_markdown(d) else { return Ok(None) };
    let id = &d.meeting.id;
    let now = translate::hash(&source);
    let list = inner
        .db
        .report_translations(id)?
        .into_iter()
        .map(|t| ReportTranslation { outdated: t.source_hash != now, language: t.language, agent: t.agent, created_at: t.created_at })
        .collect();
    let job = job_of(inner, JobKind::TranslateReport, id)?;
    let unavailable = translate::target(inner, &d.meeting).err().map(|e| crate::i18n_messages::localize(inner.lang(), &format!("{e:#}")));
    Ok(Some(ReportTranslations { source_language: source_language(inner, d, &source)?, list, job, unavailable }))
}

/// The meeting's translation of this kind being written or waiting, or the one that failed last.
pub(super) fn job_of(inner: &Inner, kind: JobKind, meeting_id: &str) -> Result<Option<TranslationJob>> {
    Ok(inner.db.last_translation_run(kind, meeting_id)?.and_then(|run| {
        let waiting = matches!(run.status.as_str(), "pending" | "running");
        let failed = run.status == "error";
        (waiting || failed).then(|| TranslationJob {
            language: run.language,
            error: failed.then(|| crate::i18n_messages::localize(inner.lang(), run.error.as_deref().unwrap_or_default())),
            quota_agent: run.quota_agent.filter(|_| waiting),
            quota_until: run.not_before.filter(|_| waiting),
            waiting_local: waiting && run.local_wait,
        })
    }))
}

fn source_language(inner: &Inner, d: &MeetingDetail, source: &str) -> Result<Option<String>> {
    Ok(translate::source_language(source, crate::report::meeting_language(inner, &d.meeting)?.as_deref()))
}

impl Core {
    /// Asks for the translation of a meeting's summary into `language`, replacing the one in that
    /// language once written. Written by the agent of the meeting's summaries, or by the local AI
    /// only for a confidential meeting or project (D-001, D-024).
    ///
    /// # Errors
    ///
    /// Refused for an unknown language, the summary's own, a meeting without a summary, when
    /// nobody may translate it, and while another translation of it is being written.
    pub fn translate_report(&self, meeting_id: &str, language: &str) -> Result<()> {
        if !translate::LANGUAGES.iter().any(|(code, _)| *code == language) {
            bail!("langue de traduction inconnue");
        }
        let detail = self.inner.db.meeting_detail(meeting_id)?.context("réunion introuvable")?;
        let source = crate::export::summary_markdown(&detail).context("pas encore de compte rendu à traduire")?;
        if source_language(&self.inner, &detail, &source)?.as_deref() == Some(language) {
            bail!("le compte rendu est déjà dans cette langue");
        }
        let target = translate::target(&self.inner, &detail.meeting)?;
        // Refused now rather than once queued: too long for the local AI.
        translate::parts(&self.inner, &source, &target)?;
        self.inner.db.enqueue_translation(JobKind::TranslateReport, meeting_id, &serde_json::json!({ "language": language }))?;
        self.inner.emit(CoreEvent::MeetingsChanged);
        self.inner.jobs_notify.notify_one();
        Ok(())
    }

    /// Cancels the translation being written: its run is stopped and nothing of it is kept. Also
    /// sets aside the failure of the last one.
    pub fn cancel_report_translation(&self, meeting_id: &str) -> Result<()> {
        let running = self.inner.db.cancel_translation(JobKind::TranslateReport, meeting_id)?;
        self.inner.cancel_job_runs(&running);
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// The text of a translation. A correlation that no longer holds is left out, as in the
    /// summary's exports.
    pub fn report_translation(&self, meeting_id: &str, language: &str) -> Result<String> {
        let markdown = self.inner.db.report_translation(meeting_id, language)?.context(NO_TRANSLATION)?;
        let stale = self.inner.db.get_report(meeting_id)?.is_some_and(|r| r.correlation_stale);
        Ok(if stale { crate::report::remove_section(&markdown, crate::correlate::SECTION) } else { markdown })
    }

    /// [`Core::export_meeting_as`] with the translation into `language` in the original's place: the
    /// summary's for Markdown and Word, the transcript's for text and subtitles. The original
    /// without a language.
    ///
    /// # Errors
    ///
    /// Refused when there is no translation into `language`.
    pub fn export_meeting_in(&self, id: &str, format: &str, language: Option<&str>) -> Result<String> {
        if language.is_none() {
            return self.export_meeting_as(id, format);
        }
        let bytes = self.export_bytes_in(id, format, language)?;
        Ok(if format == "docx" { crate::share::encode_base64(&bytes) } else { String::from_utf8(bytes)? })
    }

    /// [`Core::export_file_name`], the language before the extension for a translation.
    pub fn export_file_name_in(&self, id: &str, format: &str, language: Option<&str>) -> Result<String> {
        let name = self.export_file_name(id, format)?;
        Ok(match (language, name.rsplit_once('.')) {
            // Only a language of the list goes into a file name.
            (Some(language), Some((stem, extension))) if translate::LANGUAGES.iter().any(|(code, _)| *code == language) => {
                format!("{stem}-{language}.{extension}")
            }
            _ => name,
        })
    }

    /// Writes the export into `path`, chosen in the save window.
    pub fn write_export_in(&self, id: &str, format: &str, language: Option<&str>, path: &std::path::Path) -> Result<()> {
        std::fs::write(path, self.export_bytes_in(id, format, language)?).with_context(|| format!("écriture de {}", path.display()))
    }

    fn export_bytes_in(&self, id: &str, format: &str, language: Option<&str>) -> Result<Vec<u8>> {
        if let (Some(language), "txt" | "srt" | "vtt") = (language, format) {
            return self.translated_transcript_export(id, format, language);
        }
        let translation = language.map(|l| self.report_translation(id, l)).transpose()?;
        crate::export::meeting_export_bytes_in(&self.inner.db, id, format, self.inner.lang(), translation.as_deref())
    }

    /// Deletes a translation; the backups that hold it are replaced within a minute.
    pub fn delete_report_translation(&self, meeting_id: &str, language: &str) -> Result<()> {
        if !self.inner.db.delete_report_translation(meeting_id, language)? {
            bail!(NO_TRANSLATION);
        }
        crate::maintenance::backups_outdated(&self.inner.db);
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }
}
