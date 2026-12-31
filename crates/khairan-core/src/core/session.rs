//! Live session control: start, stop, pause, aside and meeting preparation.

use super::{Core, Inner};
use crate::events::{CoreEvent, LiveState};
use crate::live::LiveCmd;
use crate::model::*;
use crate::now_iso;
use anyhow::{Context, Result, bail};
use tokio_util::sync::CancellationToken;

/// Runtime key holding the last stopped meeting, the only one that may be resumed.
pub(crate) const RESUMABLE: &str = "resumable_meeting";
/// How long after its end a stopped meeting may be resumed.
const RESUME_WINDOW: jiff::SignedDuration = jiff::SignedDuration::from_mins(15);

impl Inner {
    /// Forgets the tokens of meetings deleted or ended more than [`RESUME_WINDOW`] ago: nothing
    /// can cancel them any more. A job holding one keeps its clone, which is never cancelled.
    /// `keep`, the meeting being asked for, is left to the caller; a meeting still live, or one
    /// that cannot be read, keeps its token.
    fn sweep_post_meeting_work(&self, keep: &str) {
        let ids: Vec<String> =
            self.post_meeting.lock().unwrap_or_else(|e| e.into_inner()).keys().filter(|id| *id != keep).cloned().collect();
        let now = jiff::Timestamp::now();
        let expired: Vec<String> = ids
            .into_iter()
            .filter(|id| match self.past_resume_window(id, now) {
                Ok(past) => past,
                Err(e) => {
                    tracing::warn!("post-meeting token of meeting {id} kept: {e:#}");
                    false
                }
            })
            .collect();
        if !expired.is_empty() {
            let mut tokens = self.post_meeting.lock().unwrap_or_else(|e| e.into_inner());
            for id in &expired {
                tokens.remove(id);
            }
        }
    }

    /// The meeting is gone, or ended more than [`RESUME_WINDOW`] before `now`.
    fn past_resume_window(&self, meeting_id: &str, now: jiff::Timestamp) -> Result<bool> {
        let Some(m) = self.db.get_meeting(meeting_id)? else {
            return Ok(true);
        };
        Ok(m.ended_at
            .as_deref()
            .and_then(khairan_protocol::parse_rfc3339)
            .and_then(|end| end.timestamp().checked_add(RESUME_WINDOW).ok())
            .is_some_and(|until| until <= now))
    }

    /// Meetings that still hold a post-meeting token.
    #[cfg(test)]
    pub(crate) fn post_meeting_tokens(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.post_meeting.lock().unwrap_or_else(|e| e.into_inner()).keys().cloned().collect();
        ids.sort();
        ids
    }

    /// Until when `m` may be resumed: the last stopped meeting, while no other one has started and
    /// for 15 minutes after its end. `None` when it may not.
    pub(crate) fn resumable_until(&self, m: &Meeting) -> Result<Option<String>> {
        if !matches!(m.status.as_str(), "ended" | "processing" | "done" | "error")
            || self.db.get_runtime(RESUMABLE)?.is_none_or(|(id, _)| id != m.id)
            || self.db.live_meeting()?.is_some()
        {
            return Ok(None);
        }
        let until = m
            .ended_at
            .as_deref()
            .and_then(khairan_protocol::parse_rfc3339)
            .and_then(|end| end.timestamp().checked_add(RESUME_WINDOW).ok())
            .filter(|until| *until > jiff::Timestamp::now());
        Ok(until.map(|t| t.to_string()))
    }

    /// The token of what follows the end of a meeting (transcription again, diarization, summary,
    /// correlation): cancelled when the meeting is resumed, after which none of it is kept.
    /// Also drops the tokens of the other meetings that can no longer be resumed.
    pub(crate) fn post_meeting_work(&self, meeting_id: &str) -> CancellationToken {
        self.sweep_post_meeting_work(meeting_id);
        self.post_meeting.lock().unwrap_or_else(|e| e.into_inner()).entry(meeting_id.to_string()).or_default().clone()
    }

    /// The meeting is listened to again: drops its queued processing and stops what runs.
    pub(crate) fn supersede_post_meeting_work(&self, meeting_id: &str) -> Result<()> {
        // What runs is stopped first, so a failed deletion of the queued jobs still stops it
        // (and those jobs do nothing while the meeting is live).
        if let Some(token) = self.post_meeting.lock().unwrap_or_else(|e| e.into_inner()).remove(meeting_id) {
            token.cancel();
        }
        self.summary_holds.lock().unwrap_or_else(|e| e.into_inner()).remove(meeting_id);
        self.db.delete_post_meeting_jobs(meeting_id)
    }

    /// The meeting was deleted: a phone stops writing its text. A computer has it all by then.
    pub(super) fn drop_text(&self, meeting_id: &str) {
        if self.recorder.is_none() {
            return;
        }
        let token = self.post_meeting.lock().unwrap_or_else(|e| e.into_inner()).remove(meeting_id);
        if let Some(token) = token {
            token.cancel();
            self.send_live(LiveCmd::DropRest { meeting_id: meeting_id.into() });
        }
    }
}

impl Core {
    /// Listens to the last stopped meeting again, on the user's request.
    pub async fn resume_stopped_meeting(&self, id: &str) -> Result<Meeting> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::Resume { meeting_id: id.into(), reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// Listens again, on the user's request, to the meeting that was being recorded when the system ended the app, which this
    /// start has just closed. However long ago its last sound was: a pause has no longest time either.
    ///
    /// # Errors
    ///
    /// Fails when this start found no such meeting, and once another one has begun.
    pub async fn resume_left_meeting(&self) -> Result<Meeting> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::ResumeLeft { reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// Writes the text of a meeting recorded by this phone again, after it failed or was left unfinished.
    pub fn retry_transcription(&self, id: &str) -> Result<()> {
        self.inner.db.get_meeting(id)?.context("réunion introuvable")?;
        if !self.inner.db.text_left(id)? {
            bail!("la transcription de cette réunion n'a pas échoué");
        }
        let before = self.inner.db.recorded_here(id)?;
        self.inner.db.enqueue_text(id, before.as_ref().and_then(|r| r.cut_at_s), before.is_some_and(|r| r.no_space))?;
        self.inner.jobs_notify.notify_one();
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    pub fn live_state(&self) -> LiveState {
        let mut s = self.inner.live_state.lock().unwrap_or_else(|e| e.into_inner()).clone();
        s.pending_requests = self.inner.db.count_active_requests().unwrap_or(0);
        if let Some(m) = &s.meeting
            && let Ok(Some(fresh)) = self.inner.db.get_meeting(&m.id)
        {
            s.meeting = Some(fresh);
        }
        self.inner.localized_live(s)
    }

    /// The live session takes commands (start, stop…): `start_background` has started it.
    pub fn live_session_started(&self) -> bool {
        self.inner.live.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Démarre une réunion manuellement.
    pub async fn start_meeting(&self, title: Option<String>) -> Result<Meeting> {
        self.start_meeting_with(title, false).await
    }

    /// `in_person` : réunion en présentiel, sans app de visio (micro du Mac seul).
    pub async fn start_meeting_with(&self, title: Option<String>, in_person: bool) -> Result<Meeting> {
        self.start_live(title, in_person, None).await
    }

    pub(super) async fn start_live(&self, title: Option<String>, in_person: bool, project_id: Option<i64>) -> Result<Meeting> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::Start { title, in_person, project_id, reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    // ------------------------------------------------------------------ préparation

    /// Réunions prévues et événements du calendrier des `days` prochains jours.
    pub async fn upcoming(&self, days: i64) -> Result<crate::planning::Upcoming> {
        crate::planning::upcoming(&self.inner, days).await
    }

    pub fn plan_meeting(&self, title: &str, scheduled_at: &str, event_id: Option<&str>) -> Result<Meeting> {
        crate::planning::plan_meeting(&self.inner, title, scheduled_at, event_id)
    }

    /// Démarre l'écoute d'une réunion prévue, même en avance sur l'heure prévue.
    pub async fn start_planned(&self, id: &str, in_person: bool) -> Result<Meeting> {
        let m = self.inner.db.get_meeting(id)?.context("réunion introuvable")?;
        if m.status != "planned" {
            bail!("cette réunion n'est pas une réunion prévue");
        }
        if self.inner.recorder.is_some() {
            let (tx, rx) = tokio::sync::oneshot::channel();
            if !self.inner.send_live(LiveCmd::StartPlanned { id: id.into(), reply: tx }) {
                bail!("la session en direct n'est pas démarrée");
            }
            return rx.await.context("session en direct arrêtée")?;
        }
        let set_time = |at: &str| {
            let sql = "UPDATE meetings SET started_at=?2 WHERE id=?1 AND status='planned'";
            self.inner.db.with(|c| c.execute(sql, rusqlite::params![id, at]))
        };
        // L'heure prévue devient maintenant : la réunion est reprise au démarrage.
        set_time(&now_iso())?;
        let started = self.start_meeting_with(None, in_person).await;
        if !started.as_ref().is_ok_and(|s| s.id == id) {
            // Not started, as without the program that listens: it is still planned, at its own time.
            set_time(&m.started_at)?;
        }
        let started = started?;
        if started.id != id {
            bail!("une autre réunion a été démarrée ({})", started.id);
        }
        Ok(started)
    }

    pub fn participants(&self, id: &str) -> Result<Vec<crate::planning::Participant>> {
        self.inner.db.get_meeting(id)?.context("réunion introuvable")?;
        self.inner.db.participants(id)
    }

    pub fn set_participants(&self, id: &str, list: &[crate::planning::Participant]) -> Result<Vec<crate::planning::Participant>> {
        self.inner.db.get_meeting(id)?.context("réunion introuvable")?;
        self.inner.db.set_participants(id, list)?;
        crate::report::context_touched(&self.inner, id)?;
        self.inner.db.participants(id)
    }

    pub async fn prepare_questions(&self, id: &str) -> Result<Vec<String>> {
        self.inner.require_agent_features()?;
        crate::planning::prepare_questions(&self.inner, id).await
    }

    pub async fn prepare_apply(&self, id: &str, answers: &[crate::planning::PrepAnswer]) -> Result<crate::context::MeetingContext> {
        self.inner.require_agent_features()?;
        crate::planning::prepare_apply(&self.inner, id, answers).await?;
        self.meeting_context(id)
    }

    pub async fn stop_meeting(&self) -> Result<()> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::Stop { reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// The « Arrêter l’écoute » button of the call-end notice `notice` (#1291): stops listening
    /// only while that notice is the one of the meeting listened to. A stale notice does nothing.
    /// Whether listening was stopped: `false` when `notice` is not the current call-end notice.
    pub async fn stop_after_call_end(&self, notice: u64) -> Result<bool> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::StopCallEnd { notice, reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// Closes the call-end message on the Live screen and the island (#1291). Listening goes on.
    pub async fn dismiss_call_end_notice(&self) -> Result<()> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::DismissCallEnd { reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// The meeting whose stop window is to be shown, once: `None` when the user did not just stop
    /// one, or it is gone or confidential by now.
    pub fn take_stop_prompt(&self) -> Result<Option<String>> {
        let Some(id) = self.inner.stop_prompt.lock().unwrap_or_else(|e| e.into_inner()).take() else { return Ok(None) };
        Ok(self.inner.db.get_meeting(&id)?.filter(|m| !m.confidential && m.status != "live").map(|m| m.id))
    }

    /// Aside on or off. No effect outside a meeting, and a meeting always starts out of aside.
    pub fn set_aside(&self, on: bool) {
        self.inner.send_live(LiveCmd::Aside(on));
    }

    /// Flips the aside from the live session's own state (`khairan-app --aside`); no effect outside
    /// a meeting.
    pub fn toggle_aside(&self) {
        self.inner.send_live(LiveCmd::ToggleAside);
    }

    /// Met l'écoute en pause (rien n'est transcrit, la réunion continue) ou la reprend.
    pub fn pause_meeting(&self, on: bool) -> Result<()> {
        if self.live_state().meeting.is_none() {
            bail!("aucune écoute en cours");
        }
        self.inner.send_live(LiveCmd::Pause(on));
        Ok(())
    }

    /// Coupe ou rétablit le micro dans Khairan (indépendant du micro de l'app de visio).
    pub fn set_mic_muted(&self, on: bool) {
        self.inner.send_live(LiveCmd::Mute(on));
    }

    pub fn set_live_confidential(&self, on: bool) -> Result<()> {
        if let Some(m) = self.inner.db.live_meeting()? {
            self.set_confidential(&m.id, on)?;
        } else {
            self.inner.send_live(LiveCmd::NextConfidential(on));
        }
        Ok(())
    }

    /// The language the text of the meeting being recorded is written in, else that of the next one only. `None`: its
    /// project's, else the settings'. Changed on the way, all of the text is written again once the meeting ends.
    ///
    /// # Errors
    ///
    /// Fails for what is not a language code, or when the database cannot be written. Which languages can be written is
    /// the phone's to say: its engine knows more than the models of the computers.
    pub fn set_live_language(&self, language: Option<&str>) -> Result<()> {
        if let Some(code) = language
            && !(matches!(code.len(), 2 | 3) && code.bytes().all(|b| b.is_ascii_lowercase()))
        {
            bail!("{}", self.inner.tr("langue inconnue", "unknown language"));
        }
        let Some(m) = self.inner.db.live_meeting()? else {
            self.inner.send_live(LiveCmd::NextLanguage(language.map(String::from)));
            return Ok(());
        };
        let before = crate::report::text_language(&self.inner, &m)?;
        self.inner.db.set_meeting_language(&m.id, language)?;
        if crate::report::text_language(&self.inner, &m)? != before {
            self.inner.db.set_runtime(&crate::live::text_again_key(&m.id), "")?;
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// Micros et sorties disponibles (dernière liste reçue du sidecar).
    pub fn audio_devices(&self) -> crate::sidecar::AudioDevices {
        self.inner.audio_devices.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Current voice dictation state (`steno://dictation`, #1083).
    pub fn dictation_state(&self) -> crate::events::DictationStatus {
        self.inner.dictation_state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Starts a voice dictation (#1083). When `memo_id` is `None`, the transcribed text creates a
    /// new note (`source = "dictated"`); when `Some(id)`, the note must exist and the text is
    /// delivered on `steno://dictation` for the open editor to insert at the cursor. When `hold`
    /// is true, releasing in under 400 ms cancels the dictation silently.
    pub async fn start_dictation(&self, memo_id: Option<i64>, hold: bool) -> Result<crate::events::DictationStatus> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::DictateStart { memo_id, hold, reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// Starts a dictation whose text goes where the cursor is, in the app in front when it stops
    /// (« Dicter ici », #1085). `hold` as for [`Core::start_dictation`].
    pub async fn start_dictation_here(&self, hold: bool) -> Result<crate::events::DictationStatus> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::DictateHere { hold, reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// Stops the active voice dictation and starts transcription (or cancels it silently when a
    /// held shortcut was released in under 400 ms).
    pub async fn stop_dictation(&self) -> Result<()> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::DictateStop { reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// Cancels the active voice dictation, recording or transcribing, without saving or inserting
    /// text.
    pub async fn cancel_dictation(&self) -> Result<()> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::DictateCancel { reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// The note editor that started the dictation `id` is closing before its text came: the core
    /// appends the text to the note itself (a recording dictation is stopped first, its words
    /// kept). Called only by an editor that has not inserted the text, so it is written once.
    pub async fn hand_over_dictation(&self, id: &str) -> Result<()> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::DictateHandOver { id: id.to_string(), reply: tx }) {
            bail!("la session en direct n'est pas démarrée");
        }
        rx.await.context("session en direct arrêtée")?
    }

    /// Records the microphone for `seconds`, clamped to the bounds every sidecar applies
    /// ([`khairan_protocol::WAKE_TEST_SECONDS`]), and returns what was heard. Gives up 30 s after
    /// the recording should have ended.
    ///
    /// # Errors
    ///
    /// Fails without a live session, when the sidecar reports an error, or when nothing comes
    /// back in time.
    pub async fn wake_test_record(&self, seconds: u32) -> Result<String> {
        let seconds = wake_test_seconds(seconds);
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.inner.send_live(LiveCmd::WakeTest { seconds, reply: tx }) {
            bail!("la capture audio n'est pas disponible");
        }
        let Ok(reply) = tokio::time::timeout(std::time::Duration::from_secs(u64::from(seconds) + 30), rx).await else {
            bail!("le micro n'a rien renvoyé à temps");
        };
        reply.context("session en direct arrêtée")?
    }
}

/// Recording length actually asked of the sidecar: both sidecars clamp to the same bounds, so
/// asking for more would only lengthen the wait.
fn wake_test_seconds(requested: u32) -> u32 {
    let (min, max) = khairan_protocol::WAKE_TEST_SECONDS;
    requested.clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::wake_test_seconds;

    #[test]
    fn wake_test_length_within_the_sidecar_bounds() {
        let (min, max) = khairan_protocol::WAKE_TEST_SECONDS;
        assert_eq!(wake_test_seconds(0), min);
        assert_eq!(wake_test_seconds(8), 8);
        assert_eq!(wake_test_seconds(45), max);
        assert_eq!(wake_test_seconds(u32::MAX), max);
    }
}
