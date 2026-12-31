//! The recorder inside the app (a phone, [`InAppRecorder`](crate::sidecar::InAppRecorder)): the sound is on disk before
//! anything else, and the text is written from the file, during the meeting and after it.

use super::*;
use crate::events::{Interruption, Writing};
use crate::local_summary::ListeningStarted;
use std::collections::VecDeque;
use tokio_util::sync::CancellationToken;

/// A sentence of a stopped meeting, read in its recording.
pub(super) struct RestSentence {
    pub meeting_id: String,
    pub ts: String,
    pub t0: f64,
    pub t1: f64,
    pub text: String,
    pub private: bool,
}

/// Under half an hour of sound left, the user is told.
const LITTLE_SPACE_S: f64 = 1_800.0;

/// Before sentences the database did not take are tried again, without one that follows: longer each time.
const FIRST_AGAIN: Duration = Duration::from_secs(1);
const LAST_AGAIN: Duration = Duration::from_secs(60);

/// Sentences of the recording the database did not take, in order. After the end, the text goes on from the last one saved:
/// one saved before them would hide them for ever.
#[derive(Default)]
pub(super) struct Unsaved {
    sentences: VecDeque<NewSegment>,
    /// When they are tried again, and how long that was waited for.
    again: Option<(Instant, Duration)>,
}

impl Session {
    /// Whether this session records with the recorder inside the app.
    pub(super) fn records_itself(&self) -> bool {
        self.inner.recorder.is_some()
    }

    /// The recording holds `t` seconds of sound: the time shown, and the time of a note.
    pub(super) fn on_recorded(&mut self, t: f64) {
        if self.meeting.is_some() && t.is_finite() && t >= 0.0 {
            // Told with the level that follows.
            self.inner.live_state.lock().unwrap_or_else(|e| e.into_inner()).recorded_s = Some(t);
        }
    }

    /// Something else has the microphone. Only the user's « Reprendre » takes it back.
    pub(super) fn on_interrupted(&mut self, reason: String) {
        if self.meeting.is_none() || self.ending {
            return;
        }
        self.paused = true;
        self.inner.set_live_state(|s| {
            s.state = "paused".into();
            s.interrupted = Some(Interruption { reason, at_s: s.recorded_s.unwrap_or(0.0) });
        });
    }

    /// Little room is left on the phone, or enough again. None at all is the one thing besides the user that ends a
    /// meeting: the microphone is closed already, and what was recorded is kept.
    pub(super) fn on_space(&mut self, left: f64) {
        if self.meeting.is_none() || self.ending {
            return;
        }
        if left <= 0.0 {
            self.no_space = true;
            self.end_at = Some(Instant::now());
            return;
        }
        self.inner.set_live_state(|s| s.space_left_s = (left < LITTLE_SPACE_S).then_some(left));
    }

    /// Saves a sentence of the meeting being recorded. Whether it is an aside was decided by its place in the
    /// recording: it may come long after it was said. No echo here, and nobody to answer a question.
    pub(super) fn save_recorded(&mut self, m: &Meeting, segment: &IncomingSegment<'_>) -> Result<()> {
        self.unsaved.sentences.push_back(NewSegment {
            meeting_id: m.id.clone(),
            ts: segment.ts.clone(),
            t0: segment.t0,
            t1: segment.t1,
            channel: "me".into(),
            speaker: String::new(),
            text: segment.text.to_string(),
            private: segment.private,
            is_echo: false,
        });
        self.save_waiting(m)
    }

    /// Saves the sentences that wait, up to one the database does not take.
    fn save_waiting(&mut self, m: &Meeting) -> Result<()> {
        while let Some(next) = self.unsaved.sentences.front().cloned() {
            let seg = self.save_segment(m, next, None).inspect_err(|_| {
                let wait = self.unsaved.again.map_or(FIRST_AGAIN, |(_, wait)| (wait * 2).min(LAST_AGAIN));
                self.unsaved.again = Some((Instant::now() + wait, wait));
            })?;
            self.unsaved.sentences.pop_front();
            self.t_max = self.t_max.max(seg.t1.or(seg.t0).unwrap_or(0.0));
            self.inner.emit(CoreEvent::Segment(seg));
        }
        self.unsaved.again = None;
        Ok(())
    }

    /// Tries again to save what waits, once it is time to.
    pub(super) fn save_again(&mut self, now: Instant) {
        if self.unsaved.again.is_none_or(|(at, _)| now < at) {
            return;
        }
        let Some(m) = self.meeting.clone() else { return };
        if let Err(e) = self.save_waiting(&m) {
            tracing::error!("{} sentences still not saved: {e:#}", self.unsaved.sentences.len());
        }
    }

    /// The meeting ends. What is still not saved is written again, from its recording.
    pub(super) fn leave_unsaved(&mut self, m: &Meeting) {
        if let Err(e) = self.save_waiting(m) {
            tracing::error!("{} sentences left to be written from the recording: {e:#}", self.unsaved.sentences.len());
        }
        self.unsaved = Unsaved::default();
    }

    /// Asks for the text a stopped meeting still lacks.
    pub(super) fn transcribe_rest(&mut self, meeting_id: String, reply: oneshot::Sender<Result<()>>) {
        if self.meeting.is_some() {
            let _ = reply.send(Err(ListeningStarted.into()));
            return;
        }
        let asked = self.rest_command(&meeting_id).and_then(|cmd| {
            anyhow::ensure!(self.send(cmd), "session en direct indisponible");
            Ok(())
        });
        match asked {
            Ok(()) => {
                self.rest_waiters.insert(meeting_id, reply);
            }
            Err(e) => {
                let _ = reply.send(Err(e));
            }
        }
    }

    fn rest_command(&self, meeting_id: &str) -> Result<SidecarCommand> {
        let m = self.inner.db.get_meeting(meeting_id)?.context("réunion introuvable")?;
        let dir = crate::paths::meeting_subdir(&crate::paths::cache_dir(), meeting_id).context("identifiant de réunion invalide")?;
        let s = self.inner.settings();
        let written = self.inner.db.max_segment_end_s(meeting_id)?.unwrap_or(0.0).max(0.0);
        Ok(SidecarCommand::TranscribeRest {
            meeting_id: meeting_id.into(),
            from: written.max(recording::recorded_from(&dir)),
            audio_dir: dir.display().to_string(),
            silence_ms: s.audio.silence_ms,
            language: crate::report::text_language(&self.inner, &m)?,
            vocabulary: s.audio.vocabulary.clone(),
        })
    }

    /// Saved at once: a phone may stop the app at any time, and what is written is not written again.
    pub(super) fn on_rest_sentence(&mut self, sentence: RestSentence) {
        // Withdrawn meanwhile: the meeting goes on, or is gone.
        if !self.rest_waiters.contains_key(&sentence.meeting_id) || sentence.text.trim().is_empty() {
            return;
        }
        let saved = self.inner.db.insert_segment(&NewSegment {
            meeting_id: sentence.meeting_id.clone(),
            ts: sentence.ts,
            t0: Some(sentence.t0),
            t1: Some(sentence.t1),
            channel: "me".into(),
            speaker: ROOM_SPEAKER.into(),
            text: sentence.text.trim().to_string(),
            private: sentence.private,
            is_echo: false,
        });
        match saved {
            Ok(seg) => {
                if let Err(e) = self.inner.db.text_goes_on(&sentence.meeting_id) {
                    tracing::warn!("progress of the text of meeting {} not noted: {e:#}", sentence.meeting_id);
                }
                self.inner.emit(CoreEvent::Segment(seg));
            }
            // Nothing after it may be saved: the text goes on from its last sentence, and this one would be missing.
            Err(e) => self.rest_over(&sentence.meeting_id, Err(e.context("phrase non enregistrée"))),
        }
    }

    pub(super) fn on_rest_progress(&self, meeting_id: String, done_s: f64, total_s: f64) {
        if self.rest_waiters.contains_key(&meeting_id) && total_s > 0.0 && done_s.is_finite() && total_s.is_finite() {
            self.inner
                .set_live_state(|s| s.writing = Some(Writing { meeting_id, speakers: false, done_s: done_s.clamp(0.0, total_s), total_s }));
        }
    }

    pub(super) fn rest_over(&mut self, meeting_id: &str, how: Result<()>) {
        if let Some(waiter) = self.rest_waiters.remove(meeting_id) {
            self.inner.set_live_state(|s| s.writing = None);
            let _ = waiter.send(how);
        }
    }

    /// The meeting was deleted: the recorder stops writing its text, or telling its speakers apart.
    pub(super) fn drop_rest(&mut self, meeting_id: String) {
        let text = self.rest_waiters.remove(&meeting_id).is_some();
        let speakers = self.diarize_waiters.remove(&meeting_id).is_some();
        if text || speakers {
            self.inner.set_live_state(|s| s.writing = None);
            self.send(SidecarCommand::DropRest { meeting_id });
        }
    }

    /// No text of a stopped meeting is being written any more, and `why`.
    pub(super) fn no_more_rest(&mut self, why: &str) {
        if self.rest_waiters.is_empty() {
            return;
        }
        for (_, waiter) in self.rest_waiters.drain() {
            let _ = waiter.send(Err(anyhow!(why.to_string())));
        }
        self.inner.set_live_state(|s| s.writing = None);
    }

    /// A meeting starts: the recorder drops what it was doing for another one, whose job goes back in the queue.
    pub(super) fn rest_waits(&mut self) {
        if !self.records_itself() || (self.rest_waiters.is_empty() && self.diarize_waiters.is_empty()) {
            return;
        }
        for (_, waiter) in self.rest_waiters.drain() {
            let _ = waiter.send(Err(ListeningStarted.into()));
        }
        for (_, waiter) in self.diarize_waiters.drain() {
            let _ = waiter.send(Err(ListeningStarted.into()));
        }
        self.inner.set_live_state(|s| s.writing = None);
    }

    /// Completes the header of the recording of a meeting that has just ended, and that nothing writes any more: the recorder only
    /// ever adds sound, and a sidecar that died may have written more than it had declared.
    pub(super) async fn complete_recording(&self, meeting_id: &str) {
        let Some(dir) = crate::paths::meeting_subdir(&crate::paths::cache_dir(), meeting_id) else { return };
        if let Err(e) = tokio::task::spawn_blocking(move || recording::repair_interrupted_recordings(&dir)).await {
            tracing::warn!("recording of meeting {meeting_id} not completed: {e}");
        }
    }

    /// After the end on a phone: the rest of the text, then the speakers. No AI, whatever the settings say.
    pub(super) fn after_recorded(&self, m: &Meeting, by_user: bool, no_space: bool) -> Result<()> {
        self.inner.db.set_runtime(crate::core::RESUMABLE, &m.id)?;
        let dir = crate::paths::meeting_subdir(&crate::paths::cache_dir(), &m.id);
        if let Some(dir) = dir.as_deref()
            && let Some(seconds) = recording::seconds(&dir.join("me.wav"))
        {
            // Its language changed on the way: all of the text is written again, from the sound that is there.
            let again = text_again_key(&m.id);
            if self.inner.db.get_runtime(&again)?.is_some() {
                self.inner.db.drop_segments_from(&m.id, recording::recorded_from(dir))?;
                self.inner.db.delete_runtime(&again)?;
            }
            self.inner.db.enqueue_text(&m.id, (!by_user).then_some(seconds), no_space)?;
            self.inner.jobs_notify.notify_one();
        } else {
            self.inner.db.settle_without_summary(&m.id)?;
            self.release_audio(&m.id);
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }
}

/// Writes the text `meeting_id` still lacks, from its recording. Takes as long as it takes: minutes for a long meeting.
pub(crate) async fn transcribe_rest(inner: &Inner, meeting_id: &str, superseded: &CancellationToken) -> Result<()> {
    let (tx, rx) = oneshot::channel();
    if !inner.send_live(LiveCmd::TranscribeRest { meeting_id: meeting_id.into(), reply: tx }) {
        bail!("session en direct indisponible");
    }
    tokio::select! {
        done = rx => done.context("transcription interrompue")?,
        () = superseded.cancelled() => Ok(()),
    }
}
