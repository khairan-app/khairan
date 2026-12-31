//! In-memory voice dictation (`dictate_start` / `dictate_stop` / `dictate_cancel`).
//!
//! Dictated samples stay in memory (capped at [`MAX_SAMPLES`], 10 minutes at 16 kHz) and are
//! never written to disk. Transcription cuts the buffer into <= 25 s utterances via
//! [`UtteranceSegmenter`] so long dictations never exceed the live ASR model's window, applies
//! spelled-letter normalization, vocabulary correction, and hallucination filtering, and joins
//! the usable parts with spaces.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::filters::VocabularyCorrector;
use crate::media::Cancel;
use crate::segmenter::{SegmenterConfig, Utterance, UtteranceSegmenter};

/// Hard safety cap for a single dictation (10 minutes at 16 kHz).
#[expect(clippy::cast_possible_truncation, reason = "DICTATE_MAX_SECONDS (600) fits in usize on every target")]
pub const MAX_SAMPLES: usize = khairan_protocol::DICTATE_MAX_SECONDS as usize * 16_000;
/// Voice detection frame size (Silero / Energy VAD, 32 ms at 16 kHz).
pub const FRAME: usize = 512;
/// How long the live recognizer stays warm after a dictation outside a capture (5 minutes).
pub const IDLE_UNLOAD_DELAY: Duration = Duration::from_secs(khairan_protocol::DICTATE_IDLE_UNLOAD_SECONDS);

/// Appends `samples` into `buf` without exceeding [`MAX_SAMPLES`].
pub fn push_bounded(buf: &mut Vec<f32>, samples: &[f32]) {
    let remaining = MAX_SAMPLES.saturating_sub(buf.len());
    if remaining == 0 || samples.is_empty() {
        return;
    }
    let take = samples.len().min(remaining);
    buf.extend_from_slice(&samples[..take]);
}

/// Why [`transcribe_samples`] aborted without producing text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DictationAbort {
    Cancelled,
    Failed(String),
}

/// Segments `samples` (16 kHz mono) into <= 25 s utterances and transcribes each one, returning
/// the joined text. Pure over the VAD and recognizer callbacks so unit tests run without models.
pub fn transcribe_samples(
    samples: &[f32],
    probability: &mut dyn FnMut(&[f32]) -> f32,
    language: Option<&str>,
    corrector: &VocabularyCorrector,
    cancel: &Cancel,
    recognize: &mut dyn FnMut(&[f32]) -> anyhow::Result<String>,
) -> Result<String, DictationAbort> {
    if samples.is_empty() {
        return Ok(String::new());
    }
    if cancel.is_cancelled() {
        return Err(DictationAbort::Cancelled);
    }

    let mut segmenter = UtteranceSegmenter::new(SegmenterConfig::default());
    let mut parts: Vec<String> = Vec::new();
    let mut handle = |u: Utterance, parts: &mut Vec<String>| -> Result<(), DictationAbort> {
        if cancel.is_cancelled() {
            return Err(DictationAbort::Cancelled);
        }
        let raw = recognize(&u.samples).map_err(|e| DictationAbort::Failed(format!("{e:#}")))?;
        let trimmed = raw.trim();
        if trimmed.is_empty() || !crate::post::usable(trimmed, u.duration()) {
            return Ok(());
        }
        let cleaned = corrector.correct(&crate::filters::normalize_letters(trimmed, language));
        if !cleaned.is_empty()
            && crate::filters::hallucination::rejection(&cleaned, None, u.duration(), crate::filters::hallucination::rms_db(&u.samples))
                .is_none()
        {
            parts.push(cleaned);
        }
        Ok(())
    };

    let mut offset = 0usize;
    while samples.len() - offset >= FRAME {
        if cancel.is_cancelled() {
            return Err(DictationAbort::Cancelled);
        }
        let frame = &samples[offset..offset + FRAME];
        offset += FRAME;
        let p = probability(frame);
        for u in segmenter.push(frame, p) {
            handle(u, &mut parts)?;
        }
    }
    if offset < samples.len() {
        if cancel.is_cancelled() {
            return Err(DictationAbort::Cancelled);
        }
        let mut last = Vec::with_capacity(FRAME);
        last.extend_from_slice(&samples[offset..]);
        last.resize(FRAME, 0.0);
        let p = probability(&last);
        for u in segmenter.push(&last, p) {
            handle(u, &mut parts)?;
        }
    }
    if let Some(u) = segmenter.flush() {
        handle(u, &mut parts)?;
    }
    if cancel.is_cancelled() {
        return Err(DictationAbort::Cancelled);
    }
    Ok(parts.join(" "))
}

/// Which dictation holds the sidecar's dictation slot (recording, or transcribing in its thread),
/// by generation; none when 0. Each dictation claims a fresh generation and only releases its own,
/// so a transcription thread that ends after it was cancelled never clears the flag of a dictation
/// started meanwhile (which would let a third one start, or unload the model under it).
#[derive(Debug, Clone, Default)]
pub struct DictationActive {
    owner: Arc<AtomicU64>,
    next: Arc<AtomicU64>,
}

impl DictationActive {
    /// Makes a new dictation the owner and returns its generation.
    pub fn claim(&self) -> u64 {
        let generation = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        self.owner.store(generation, Ordering::SeqCst);
        generation
    }

    /// Ends the dictation `generation`: nothing when a newer one owns the slot.
    pub fn release(&self, generation: u64) {
        let _ = self.owner.compare_exchange(generation, 0, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// A dictation records or transcribes.
    pub fn is_active(&self) -> bool {
        self.owner.load(Ordering::SeqCst) != 0
    }

    /// The dictation `generation` still records or transcribes.
    pub fn is_owned_by(&self, generation: u64) -> bool {
        self.owner.load(Ordering::SeqCst) == generation
    }
}

/// Cancellable timer owner that unloads the live recognizer after a dictation outside a capture
/// has been idle for [`IDLE_UNLOAD_DELAY`] (5 minutes).
#[derive(Debug, Clone, Default)]
pub struct IdleUnload(Arc<AtomicU64>);

impl IdleUnload {
    /// Cancels any scheduled idle unload (e.g. when a new dictation or capture starts).
    pub fn cancel(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }

    /// True while a scheduled unload is still pending.
    pub fn generation(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    /// Schedules an unload of `models` after `delay`, cancelled if `cancel()` is called again or
    /// if a capture or dictation is active when the delay elapses.
    #[cfg(feature = "speech")]
    pub fn schedule(
        &self,
        models: crate::models::SpeechModels,
        session_active: Arc<std::sync::atomic::AtomicBool>,
        dictation_active: DictationActive,
        delay: Duration,
    ) {
        let token = self.0.fetch_add(1, Ordering::SeqCst) + 1;
        let counter = self.0.clone();
        let _ = std::thread::Builder::new().name("steno.dictate.idle".into()).spawn(move || {
            let step = Duration::from_millis(250);
            let mut remaining = delay;
            while !remaining.is_zero() {
                if counter.load(Ordering::SeqCst) != token {
                    return;
                }
                let nap = remaining.min(step);
                std::thread::sleep(nap);
                remaining = remaining.saturating_sub(nap);
            }
            if counter.load(Ordering::SeqCst) == token && !session_active.load(Ordering::SeqCst) && !dictation_active.is_active() {
                models.unload();
            }
        });
    }
}

/// Emits `level { me, them: FLOOR_DB }` every 250 ms while a standalone dictation is recording.
#[derive(Debug)]
pub struct StandaloneLevels {
    meter: Arc<crate::levels::LevelMeter>,
    stop: Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl StandaloneLevels {
    pub fn start() -> Self {
        let meter = Arc::new(crate::levels::LevelMeter::default());
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (m, s) = (meter.clone(), stop.clone());
        let handle = std::thread::Builder::new()
            .name("steno.dictate.levels".into())
            .spawn(move || {
                while !s.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(250));
                    if s.load(Ordering::SeqCst) {
                        break;
                    }
                    let (me, _) = m.take();
                    crate::log::send(&crate::protocol::Outgoing::Level { me, them: crate::levels::FLOOR_DB });
                }
            })
            .ok();
        StandaloneLevels { meter, stop, handle }
    }

    pub fn meter(&self) -> Arc<crate::levels::LevelMeter> {
        self.meter.clone()
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for StandaloneLevels {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Runs dictation transcription on the calling thread, sends `dictation_done` (or `dictate_failed`),
/// releases its `generation` of `dictation_active`, and schedules the 5-minute warm-recognizer
/// unload when outside a capture.
#[cfg(feature = "speech")]
#[expect(clippy::too_many_arguments, reason = "explicit worker state shared with the sidecar controller")]
pub fn run(
    id: String,
    samples: Vec<f32>,
    language: Option<String>,
    vocabulary: Vec<String>,
    cancel: Cancel,
    models: crate::models::SpeechModels,
    session_active: Arc<std::sync::atomic::AtomicBool>,
    dictation_active: DictationActive,
    generation: u64,
    idle_unload: IdleUnload,
) {
    use crate::log;
    use crate::models;
    use crate::protocol::Outgoing;
    use khairan_protocol::ErrorCode;

    let result = (|| -> Result<String, DictationAbort> {
        if cancel.is_cancelled() {
            return Err(DictationAbort::Cancelled);
        }
        if samples.is_empty() {
            return Ok(String::new());
        }
        if let Some(message) = crate::jobs::dictation_model_notice(&models::models_dir(), session_active.load(Ordering::SeqCst)) {
            log::info(&format!("dictation {id}: live transcription model missing, waiting for its download"));
            log::send(&Outgoing::Error { code: ErrorCode::ModelMissing, message, recoverable: true });
        }
        let recognizer =
            models.recognizer().map_err(|(msg, _)| DictationAbort::Failed(format!("Modèle de transcription indisponible : {msg}")))?;
        models::fetch_vad_model();
        let mut vad = models::ChannelVad::make();
        let corrector = VocabularyCorrector::new(&vocabulary);
        transcribe_samples(&samples, &mut |frame| vad.probability(frame), language.as_deref(), &corrector, &cancel, &mut |chunk| {
            recognizer.transcribe(chunk)
        })
    })();

    dictation_active.release(generation);
    match result {
        Ok(text) if !cancel.is_cancelled() => {
            log::info(&format!("dictation {id} transcribed ({} chars)", text.len()));
            log::send(&Outgoing::DictationDone { id, text });
        }
        Ok(_) | Err(DictationAbort::Cancelled) => {
            log::info(&format!("dictation {id} cancelled during transcription"));
        }
        Err(DictationAbort::Failed(msg)) if !cancel.is_cancelled() => {
            log::warn(&format!("dictation {id} failed: {msg}"));
            log::send(&Outgoing::Error {
                code: ErrorCode::DictateFailed,
                message: format!("Transcription de la dictée impossible : {msg}"),
                recoverable: true,
            });
        }
        Err(DictationAbort::Failed(_)) => {}
    }

    if !session_active.load(Ordering::SeqCst) {
        idle_unload.schedule(models, session_active, dictation_active, IDLE_UNLOAD_DELAY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segmenter::EnergyVad;

    fn tone(seconds: f64) -> Vec<f32> {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "test tone length")]
        let n = (seconds * 16_000.0) as usize;
        (0..n).map(|i| 0.25 * (i as f32 * 2.0 * std::f32::consts::PI * 440.0 / 16_000.0).sin()).collect()
    }

    #[test]
    fn long_dictation_is_split_into_bounded_chunks_and_corrected() {
        let mut vad = EnergyVad::default();
        let corrector = VocabularyCorrector::new(&["Andromède".into()]);
        let cancel = Cancel::default();
        let samples = tone(60.0);
        let mut lengths = Vec::new();
        let text = transcribe_samples(&samples, &mut |frame| vad.probability(frame), Some("fr"), &corrector, &cancel, &mut |chunk| {
            lengths.push(chunk.len());
            Ok(format!("Partie {} andromede.", lengths.len()))
        })
        .unwrap();
        assert!(lengths.len() >= 3, "60 s must be split into >= 3 utterances: {lengths:?}");
        for len in &lengths {
            assert!(*len <= 26 * 16_000, "utterance too long: {len}");
        }
        assert_eq!(text, "Partie 1 Andromède. Partie 2 Andromède. Partie 3 Andromède.");
    }

    #[test]
    fn silence_produces_empty_text() {
        let mut vad = EnergyVad::default();
        let corrector = VocabularyCorrector::new(&[]);
        let cancel = Cancel::default();
        let mut calls = 0;
        let text = transcribe_samples(&vec![0.0; 16_000], &mut |f| vad.probability(f), Some("fr"), &corrector, &cancel, &mut |_| {
            calls += 1;
            Ok("nope".into())
        })
        .unwrap();
        assert_eq!(calls, 0);
        assert!(text.is_empty());
    }

    #[test]
    fn cancel_aborts_transcription() {
        let mut vad = EnergyVad::default();
        let corrector = VocabularyCorrector::new(&[]);
        let cancel = Cancel::default();
        cancel.cancel();
        let res = transcribe_samples(&tone(1.0), &mut |f| vad.probability(f), Some("fr"), &corrector, &cancel, &mut |_| {
            Ok("should not run".into())
        });
        assert_eq!(res, Err(DictationAbort::Cancelled));
    }

    /// A transcription thread ending after its dictation was cancelled leaves the newer dictation's
    /// flag alone.
    #[test]
    fn only_the_owner_releases_the_dictation_flag() {
        let active = DictationActive::default();
        assert!(!active.is_active());
        let cancelled = active.claim();
        let next = active.claim();
        assert_ne!(cancelled, next);
        active.release(cancelled);
        assert!(active.is_active() && active.is_owned_by(next) && !active.is_owned_by(cancelled));
        active.release(next);
        assert!(!active.is_active());
        active.release(next);
        assert!(!active.is_active());
    }

    /// The same through [`run`]: the cancelled dictation's thread ends while the next one records.
    #[cfg(feature = "speech")]
    #[test]
    fn a_cancelled_transcription_ending_late_keeps_the_next_dictation_active() {
        let active = DictationActive::default();
        let session_active = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let cancelled = active.claim();
        let cancel = Cancel::default();
        cancel.cancel();
        let next = active.claim();
        let models = crate::models::SpeechModels::default();
        run("d-1".into(), tone(1.0), None, vec![], cancel, models, session_active, active.clone(), cancelled, IdleUnload::default());
        assert!(active.is_owned_by(next), "the next dictation still holds the slot");
    }

    #[test]
    fn push_bounded_caps_at_ten_minutes() {
        let mut buf = vec![0.1; MAX_SAMPLES - 10];
        push_bounded(&mut buf, &[0.5; 50]);
        assert_eq!(buf.len(), MAX_SAMPLES);
        assert_eq!(buf[MAX_SAMPLES - 1], 0.5);
    }
}
