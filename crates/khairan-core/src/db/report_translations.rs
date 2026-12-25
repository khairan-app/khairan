//! The translations of a meeting's summary (#1028), and the jobs of both translations (`translate_report`,
//! `translate_transcript`).

use super::Db;
use super::memos::require_running;
use crate::core::RunScope;
use crate::model::{Job, JobKind};
use crate::{now_iso, translate};
use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};

/// A translation as listed, without its text.
#[derive(Debug)]
pub(crate) struct StoredTranslation {
    pub language: String,
    pub source_hash: String,
    pub agent: String,
    pub created_at: String,
}

/// The meeting's last translation job of a kind (the summary's or the transcript's).
#[derive(Debug)]
pub(crate) struct TranslationRun {
    pub status: String,
    pub error: Option<String>,
    pub language: String,
    pub not_before: Option<String>,
    /// Display name of the agent whose quota the job waits for.
    pub quota_agent: Option<String>,
    /// Waiting for the local AI: a meeting is being listened to, or it is busy.
    pub local_wait: bool,
}

impl Db {
    /// Keeps what `job` translated, replacing the earlier translation into that language. Refused
    /// when this run of the job is over, or when what it read may no longer be used (`scope`).
    pub(crate) fn save_report_translation(
        &self,
        job: &Job,
        scope: &RunScope,
        language: &str,
        markdown: &str,
        source: &str,
        agent: &str,
    ) -> Result<()> {
        self.try_tx(|t| {
            require_running(t, job)?;
            super::privacy::require_readable(t, scope)?;
            t.execute(
                "INSERT INTO report_translations (meeting_id, language, markdown, source_hash, agent, created_at) VALUES (?1,?2,?3,?4,?5,?6) \
                 ON CONFLICT(meeting_id, language) DO UPDATE SET markdown=excluded.markdown, source_hash=excluded.source_hash, \
                 agent=excluded.agent, created_at=excluded.created_at",
                params![job.meeting_id, language, markdown, source, agent, now_iso()],
            )?;
            Ok(())
        })
    }

    /// The meeting's translations, without their text, in the order of the languages offered.
    pub(crate) fn report_translations(&self, meeting_id: &str) -> Result<Vec<StoredTranslation>> {
        let mut list: Vec<StoredTranslation> = self.with(|c| {
            let mut st = c.prepare("SELECT language, source_hash, agent, created_at FROM live_report_translations WHERE meeting_id=?1")?;
            let rows = st.query_map([meeting_id], |r| {
                Ok(StoredTranslation { language: r.get(0)?, source_hash: r.get(1)?, agent: r.get(2)?, created_at: r.get(3)? })
            })?;
            rows.collect()
        })?;
        list.sort_by_key(|t| translate::LANGUAGES.iter().position(|(code, _)| *code == t.language));
        Ok(list)
    }

    pub(crate) fn report_translation(&self, meeting_id: &str, language: &str) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row("SELECT markdown FROM live_report_translations WHERE meeting_id=?1 AND language=?2", [meeting_id, language], |r| {
                r.get(0)
            })
            .optional()
        })
    }

    /// Deletes a translation; `false` when there was none (a meeting of the trash keeps its own).
    pub(crate) fn delete_report_translation(&self, meeting_id: &str, language: &str) -> Result<bool> {
        let n = self.with(|c| {
            c.execute(
                "DELETE FROM report_translations WHERE meeting_id=?1 AND language=?2 \
                 AND EXISTS (SELECT 1 FROM live_meetings WHERE id=?1)",
                [meeting_id, language],
            )
        })?;
        Ok(n > 0)
    }

    /// Queues a translation, unless one is already pending or running for this meeting.
    pub(crate) fn enqueue_translation(&self, kind: JobKind, meeting_id: &str, payload: &serde_json::Value) -> Result<()> {
        let n = self.with(|c| {
            c.execute(
                "INSERT INTO jobs (type, meeting_id, payload, status, attempts, created_at) SELECT ?1, ?2, ?3, 'pending', 0, ?4 \
                 WHERE NOT EXISTS (SELECT 1 FROM jobs WHERE meeting_id=?2 AND type=?1 AND status IN ('pending','running'))",
                params![kind, meeting_id, payload.to_string(), now_iso()],
            )
        })?;
        if n == 0 && kind == JobKind::TranslateTranscript {
            bail!("une traduction de cette transcription est déjà en cours");
        }
        if n == 0 {
            bail!("une traduction de ce compte rendu est déjà en cours");
        }
        Ok(())
    }

    /// Cancels the meeting's pending and running translation, and sets aside a failed one, so that
    /// its failure is no longer shown; returns the running jobs, whose runs the core stops.
    pub(crate) fn cancel_translation(&self, kind: JobKind, meeting_id: &str) -> Result<Vec<i64>> {
        self.try_tx(|t| {
            let running = t
                .prepare("SELECT id FROM jobs WHERE meeting_id=?1 AND type=?2 AND status='running'")?
                .query_map(params![meeting_id, kind], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<i64>>>()?;
            t.execute(
                "UPDATE jobs SET status='cancelled' WHERE meeting_id=?1 AND type=?2 AND status IN ('pending','running','error')",
                params![meeting_id, kind],
            )?;
            Ok(running)
        })
    }

    pub(crate) fn last_translation_run(&self, kind: JobKind, meeting_id: &str) -> Result<Option<TranslationRun>> {
        self.with(|c| {
            c.query_row(
                "SELECT status, error, json_extract(payload, '$.language'), not_before, json_extract(payload, '$.quota.agent'), \
                 json_extract(payload, '$.local_wait') FROM jobs WHERE meeting_id=?1 AND type=?2 ORDER BY id DESC LIMIT 1",
                params![meeting_id, kind],
                |r| {
                    Ok(TranslationRun {
                        status: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        error: r.get(1)?,
                        language: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        not_before: r.get(3)?,
                        quota_agent: r.get(4)?,
                        local_wait: r.get::<_, Option<bool>>(5)?.unwrap_or(false),
                    })
                },
            )
            .optional()
        })
    }
}
