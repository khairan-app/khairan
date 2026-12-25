//! The translations of a meeting's transcript (#1028), sentence by sentence. Their
//! `translate_transcript` jobs are queued and followed with the summary's (`report_translations`).

use super::Db;
use super::memos::require_running;
use crate::core::RunScope;
use crate::model::{Job, TranscriptTranslation, TranslatedSentence};
use crate::{now_iso, translate};
use anyhow::Result;
use rusqlite::params;

/// The sentences a translation covers: said aloud to the others, with words in them.
const TRANSLATABLE: &str = "private=0 AND is_echo=0 AND trim(text, char(32,9,10,13))<>''";

fn count(n: i64) -> usize {
    usize::try_from(n).unwrap_or_default()
}

impl Db {
    /// Keeps what `job` translated: `(sentence, the text that was sent, its translation)`. A
    /// sentence whose text is no longer the one sent, that is gone or became an aside is left out.
    /// Refused when this run of the job is over, or when what it read may no longer be used (`scope`).
    pub(crate) fn save_sentence_translations(
        &self,
        job: &Job,
        scope: &RunScope,
        language: &str,
        sentences: &[(i64, &str, &str)],
        agent: &str,
    ) -> Result<()> {
        self.try_tx(|t| {
            require_running(t, job)?;
            super::privacy::require_readable(t, scope)?;
            let mut insert = t.prepare(&format!(
                "INSERT INTO segment_translations (segment_id, meeting_id, language, text, agent, created_at) \
                 SELECT id, meeting_id, ?3, ?4, ?5, ?6 FROM live_segments WHERE id=?1 AND text=?2 AND meeting_id=?7 AND {TRANSLATABLE} \
                 ON CONFLICT(segment_id, language) DO UPDATE SET text=excluded.text, agent=excluded.agent, created_at=excluded.created_at"
            ))?;
            let now = now_iso();
            for (id, sent, translated) in sentences {
                insert.execute(params![id, sent, language, translated, agent, now, job.meeting_id])?;
            }
            Ok(())
        })
    }

    /// Number of sentences of the meeting a translation covers.
    pub(crate) fn translatable_sentences(&self, meeting_id: &str) -> Result<usize> {
        self.with(|c| {
            c.query_row(&format!("SELECT COUNT(*) FROM live_segments WHERE meeting_id=?1 AND {TRANSLATABLE}"), [meeting_id], |r| {
                r.get(0).map(count)
            })
        })
    }

    /// The meeting's translations of its transcript, without their text, in the order of the
    /// languages offered: how many sentences, and who wrote the last one, when.
    pub(crate) fn transcript_translations(&self, meeting_id: &str) -> Result<Vec<TranscriptTranslation>> {
        let mut list: Vec<TranscriptTranslation> = self.with(|c| {
            // With one MAX, SQLite takes the bare column `agent` from the row that holds it.
            let mut st = c.prepare(
                "SELECT language, COUNT(*), agent, MAX(created_at) FROM live_segment_translations WHERE meeting_id=?1 GROUP BY language",
            )?;
            let rows = st.query_map([meeting_id], |r| {
                Ok(TranscriptTranslation { language: r.get(0)?, done: count(r.get(1)?), agent: r.get(2)?, created_at: r.get(3)? })
            })?;
            rows.collect()
        })?;
        list.sort_by_key(|t| translate::LANGUAGES.iter().position(|(code, _)| *code == t.language));
        Ok(list)
    }

    /// The sentences translated into `language`.
    pub(crate) fn sentence_translations(&self, meeting_id: &str, language: &str) -> Result<Vec<TranslatedSentence>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT segment_id, text FROM live_segment_translations WHERE meeting_id=?1 AND language=?2 ORDER BY segment_id",
            )?;
            let rows = st.query_map([meeting_id, language], |r| Ok(TranslatedSentence { segment_id: r.get(0)?, text: r.get(1)? }))?;
            rows.collect()
        })
    }

    /// Deletes a translation; `false` when there was none (a meeting of the trash keeps its own).
    pub(crate) fn delete_transcript_translation(&self, meeting_id: &str, language: &str) -> Result<bool> {
        let n = self.with(|c| {
            c.execute(
                "DELETE FROM segment_translations WHERE meeting_id=?1 AND language=?2 \
                 AND EXISTS (SELECT 1 FROM live_meetings WHERE id=?1)",
                [meeting_id, language],
            )
        })?;
        Ok(n > 0)
    }
}
