//! The system-independent part of a sidecar's controller: the end of a capture session (`stop`
//! answered once the session drained, or after 4.5 s), the wake word test's transcription,
//! diarization, end-of-meeting retranscription and the text of a recording, imported or of a
//! meeting that has ended (`transcribe_file`). Each sidecar's controller reads the commands and
//! calls these.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::log;
use crate::media::Cancel;
use crate::models::{self, SpeechModels};
use crate::protocol::{FileRequest, Outgoing};
use crate::session::SessionOutput;
use khairan_protocol::{CaptureState, ErrorCode};

/// Longest `stop` waits for the session to drain before answering `stopped`: the core waits 5 s,
/// then replaces this process, and the audio not yet written would be lost with it.
pub const STOP_ANSWER_WITHIN: Duration = Duration::from_millis(4_500);
/// Sent before `stopped` when the session is still draining at [`STOP_ANSWER_WITHIN`].
const STILL_DRAINING: &str =
    "La fin de la réunion était encore en cours de traitement à l'arrêt : ses dernières phrases peuvent manquer à la transcription.";

/// Fin d'un arrêt de capture (les WAV ne sont complets qu'à ce moment).
#[derive(Debug, Default)]
pub struct StopSignal {
    done: Mutex<bool>,
    cv: Condvar,
    /// The stopping session's output, closed when `stopped` cannot wait for it.
    output: SessionOutput,
}

impl StopSignal {
    pub fn new(output: SessionOutput) -> StopSignal {
        StopSignal { output, ..Default::default() }
    }

    pub fn set(&self) {
        *self.done.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.cv.notify_all();
    }

    pub fn wait(&self, timeout: Option<Duration>) -> bool {
        let g = self.done.lock().unwrap_or_else(|e| e.into_inner());
        match timeout {
            Some(t) => *self.cv.wait_timeout_while(g, t, |d| !*d).unwrap_or_else(|e| e.into_inner()).0,
            None => *self.cv.wait_while(g, |d| !*d).unwrap_or_else(|e| e.into_inner()),
        }
    }

    pub fn output(&self) -> &SessionOutput {
        &self.output
    }
}

/// Stops `session` on a thread of its own once the controller's reference is the last one (the
/// wake word tests only hold weak ones), and returns the signal set when it is done.
pub fn stop_in_background<S: Send + Sync + 'static>(
    session: Arc<S>,
    output: SessionOutput,
    stop: impl FnOnce(S) + Send + 'static,
) -> Arc<StopSignal> {
    let done = Arc::new(StopSignal::new(output));
    let d = done.clone();
    std::thread::spawn(move || {
        let mut s = session;
        let session = loop {
            match Arc::try_unwrap(s) {
                Ok(x) => break x,
                Err(back) => {
                    s = back;
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        };
        stop(session);
        d.set();
    });
    done
}

/// Answers `stop` for a stopping session: `stopped` once it drained, or at
/// [`STOP_ANSWER_WITHIN`] with a recoverable `asr_skipped` before it. Stopped is a drain boundary:
/// no segment from this session may follow it. A session that takes too long goes on writing
/// its audio in the background (`diarize`, `retranscribe`, `transcribe_file` and `shutdown` wait
/// for it), but sends nothing more. The model is then unloaded unless another capture or
/// dictation is active.
pub fn answer_stop(
    done: Arc<StopSignal>,
    models: &SpeechModels,
    active: &Arc<AtomicBool>,
    dictation_active: &crate::dictation::DictationActive,
) {
    if !done.wait(Some(STOP_ANSWER_WITHIN)) {
        done.output.close();
        log::warn("the session is still draining: answering `stopped`, its audio is still being written");
        log::send(&Outgoing::Error { code: ErrorCode::AsrSkipped, message: STILL_DRAINING.into(), recoverable: true });
    }
    log::info("capture stopped");
    log::send(&Outgoing::State(CaptureState::Stopped));
    // Retour au niveau de repos, jamais pendant que les derniers énoncés sont transcrits.
    let (models, active, dictation_active) = (models.clone(), active.clone(), dictation_active.clone());
    std::thread::spawn(move || {
        done.wait(None);
        if !dictation_active.is_active() {
            unload_if_idle(&models, &active);
        }
    });
}

/// Frees the transcription model unless a capture runs: memory goes back to its idle level.
pub fn unload_if_idle(models: &SpeechModels, active: &AtomicBool) {
    if !active.load(Ordering::SeqCst) {
        models.unload();
    }
}

/// Transcribes a wake word test's recording and sends `wake_test`, or `wake_test_failed`. Returns once
/// the model is no longer being loaded: the caller then takes it out of memory if nothing uses it.
pub fn finish_wake_test(models: &SpeechModels, samples: &[f32]) {
    log::send(&wake_test_answer(models, samples));
    models.wait_until_settled();
}

fn wake_test_answer(models: &SpeechModels, samples: &[f32]) -> Outgoing {
    // The next test or `start` tries the model again.
    let failed = |message| Outgoing::Error { code: ErrorCode::WakeTestFailed, message, recoverable: true };
    // The user is in front of the screen, and the core gives up after 30 s: a download takes minutes.
    if models.downloading() {
        return failed(
            "Première utilisation : téléchargement du modèle de transcription (≈ 490 Mo, une seule fois). \
             Refaites l'essai à la fin du téléchargement, dans quelques minutes."
                .into(),
        );
    }
    match models.recognizer() {
        Err((msg, _)) => failed(format!("Modèle de transcription indisponible : {msg}")),
        // Transcription brute, sans correction par le vocabulaire (c'est ce qu'on teste).
        Ok(recognizer) => match recognizer.transcribe(samples) {
            Ok(text) => Outgoing::WakeTest { text: text.trim().to_string() },
            Err(e) => failed(format!("Transcription du test impossible : {e:#}")),
        },
    }
}

fn wait_pending(pending: Option<Arc<StopSignal>>) {
    if let Some(p) = pending {
        p.wait(None);
    }
}

/// `diarize`: speaker turns of a meeting's `them.wav`, once the capture that writes it stopped.
pub fn diarize(pending: Option<Arc<StopSignal>>, meeting_id: String, dir: PathBuf, file: String, voiceprints: bool) {
    // Le fichier n'est complet qu'une fois la capture arrêtée.
    wait_pending(pending);
    let path = dir.join(&file);
    if !path.is_file() {
        log::send(&Outgoing::Error {
            code: ErrorCode::DiarizeFailed,
            message: format!("Diarisation impossible : Fichier audio introuvable : {}", path.display()),
            recoverable: true,
        });
        return;
    }
    let samples = match crate::wav::load_mono_16k(&path) {
        Ok(s) => s,
        Err(e) => {
            log::send(&Outgoing::Error {
                code: ErrorCode::DiarizeFailed,
                message: format!("Diarisation impossible : {e:#}"),
                recoverable: true,
            });
            return;
        }
    };
    // Personne n'a parlé côté appel (fichier vide ou silencieux) : rien à attribuer.
    if samples.len() < 16_000 || crate::levels::dbfs(&samples) < -70.0 {
        log::info(&format!("diarisation : aucune voix dans {file}"));
        log::send(&Outgoing::Diarization { meeting_id, turns: vec![], voiceprints: vec![] });
        return;
    }
    let started = Instant::now();
    match models::diarize(&samples, &|| false) {
        Ok(turns) => {
            let speakers: std::collections::HashSet<&str> = turns.iter().map(|t| t.speaker.as_str()).collect();
            log::info(&format!(
                "diarisation : {} tours, {} locuteurs, {:.1} s",
                turns.len(),
                speakers.len(),
                started.elapsed().as_secs_f64()
            ));
            let voiceprints = crate::voiceprint::when_asked(voiceprints, || models::voiceprints(&samples, &turns, &|| false));
            log::send(&Outgoing::Diarization { meeting_id, turns, voiceprints });
        }
        Err(e) => {
            let msg = format!("{e:#}");
            log::error(&format!("diarisation : {msg}"));
            let prefix = if msg.contains("téléchargement") || msg.contains("chargement") {
                "Modèles de diarisation indisponibles"
            } else {
                "Diarisation impossible"
            };
            log::send(&Outgoing::Error { code: ErrorCode::DiarizeFailed, message: format!("{prefix} : {msg}"), recoverable: true });
        }
    }
}

/// `retranscribe`: the meeting's sentences again with the end-of-meeting model.
pub fn retranscribe(
    pending: Option<Arc<StopSignal>>,
    meeting_id: String,
    dir: PathBuf,
    language: String,
    vocabulary: Vec<String>,
    items: Vec<khairan_protocol::RetranscribeItem>,
) {
    wait_pending(pending);
    let started = Instant::now();
    let recognizer = match models::FinalRecognizer::load(&language) {
        Ok(r) => r,
        Err(e) => {
            log::error(&format!("modèle de retranscription : {e:#}"));
            log::send(&Outgoing::Error {
                code: ErrorCode::RetranscribeFailed,
                message: format!("Retranscription impossible : {e:#}"),
                recoverable: true,
            });
            return;
        }
    };
    log::info(&format!("modèle de retranscription {} prêt en {:.1} s", recognizer.name, started.elapsed().as_secs_f64()));
    let corrector = crate::filters::VocabularyCorrector::new(&vocabulary);
    let out = crate::post::run(
        &items,
        &dir,
        |s| recognizer.transcribe(s),
        |t| corrector.correct(&crate::filters::normalize_letters(t, Some(&language))),
        crate::wav::WavClipReader::open,
    );
    log::send(&Outgoing::Retranscription { meeting_id, items: out });
}

/// What `start` tells the core when the live transcription model is not on disk yet: its first
/// download (≈ 490 MB) takes minutes, during which nothing is transcribed. `None` when it is there.
/// Sent as a recoverable `model_missing` (docs/contracts.md §2); the core shows it until the first
/// sentence. `--prefetch-models` (run by the install script) avoids it.
pub fn live_model_notice(dir: &std::path::Path) -> Option<String> {
    (!models::Asset::Parakeet.present(dir)).then(|| {
        "Première utilisation : téléchargement du modèle de transcription (≈ 490 Mo, une seule fois). \
         La transcription en direct commencera à la fin du téléchargement, dans quelques minutes."
            .to_string()
    })
}

/// What a dictation tells the core in the same way when its text waits for that download. `None` in a meeting too, whose
/// `start` said so.
pub fn dictation_model_notice(dir: &std::path::Path, in_meeting: bool) -> Option<String> {
    (!in_meeting && !models::Asset::Parakeet.present(dir)).then(|| {
        "Première utilisation : téléchargement du modèle de transcription (≈ 490 Mo, une seule fois). \
         Votre dictée sera écrite à la fin du téléchargement, dans quelques minutes."
            .to_string()
    })
}

/// The `transcribe_file` in progress (one at a time): its request id and cancellation flag.
#[derive(Debug, Clone, Default)]
pub struct FileJobs(Arc<Mutex<Option<(String, Cancel)>>>);

impl FileJobs {
    /// Starts a `transcribe_file` on a thread of its own, once the capture that may write its file has stopped; a second
    /// request while one runs is refused.
    pub fn start(&self, pending: Option<Arc<StopSignal>>, request: FileRequest, models: &SpeechModels, active: &Arc<AtomicBool>) {
        self.start_and(pending, request, models, active, log::send);
    }

    fn start_and(
        &self,
        pending: Option<Arc<StopSignal>>,
        request: FileRequest,
        models: &SpeechModels,
        active: &Arc<AtomicBool>,
        answer: impl FnOnce(&Outgoing) + Send + 'static,
    ) {
        let cancel = Cancel::default();
        {
            let mut job = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if job.is_some() {
                log::send(&Outgoing::Error {
                    code: ErrorCode::FileFailed,
                    message: "Une transcription de fichier est déjà en cours.".into(),
                    recoverable: true,
                });
                return;
            }
            *job = Some((request.request_id.clone(), cancel.clone()));
        }
        let (job, models, active) = (self.0.clone(), models.clone(), active.clone());
        let spawned = std::thread::Builder::new().name("steno.file".into()).spawn(move || {
            while !cancel.is_cancelled() && pending.as_ref().is_some_and(|p| !p.wait(Some(Duration::from_millis(100)))) {}
            let last = crate::filejob::run(request, cancel, &models);
            // The core may ask for another file, or cancel this one, as soon as it reads the answer: both wait for the end of this.
            let mut job = job.lock().unwrap_or_else(|e| e.into_inner());
            *job = None;
            answer(&last);
            drop(job);
            unload_if_idle(&models, &active);
        });
        if let Err(e) = spawned {
            *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
            log::send(&Outgoing::Error {
                code: ErrorCode::FileFailed,
                message: format!("Transcription du fichier impossible : {e}"),
                recoverable: true,
            });
        }
    }

    /// `cancel_file`: cancels the job `request_id`, or answers at once when none runs under it.
    pub fn cancel(&self, request_id: &str) {
        let job = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match job.as_ref() {
            Some((id, cancel)) if *id == request_id => {
                log::info(&format!("transcribe_file {request_id}: cancelling"));
                cancel.cancel();
            }
            // Nothing runs under that id: the core gets its answer at once.
            _ => log::send(&Outgoing::Error {
                code: ErrorCode::FileCancelled,
                message: "Transcription du fichier annulée.".into(),
                recoverable: true,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #327: the first meeting after a package install downloaded the model without a word.
    #[test]
    fn start_says_when_the_live_model_must_be_downloaded_first() {
        let d = tempfile::tempdir().unwrap();
        let notice = live_model_notice(d.path()).expect("no notice while the model is missing");
        assert!(notice.contains("490 Mo"), "the size is shown: {notice}");
        assert!(!notice.to_lowercase().contains("retranscription"), "the core would take it for a retranscription error");

        live_model_in(d.path());
        assert_eq!(live_model_notice(d.path()), None);
    }

    /// The core waits 30 s for the answer: it then said that the microphone had given nothing, of a download of minutes.
    #[test]
    fn a_wake_word_test_says_at_once_that_the_model_is_being_downloaded() {
        let models = SpeechModels::downloading_forever();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(wake_test_answer(&models, &[])));
        let Ok(Outgoing::Error { code: ErrorCode::WakeTestFailed, message, recoverable: true }) = rx.recv_timeout(Duration::from_secs(2))
        else {
            panic!("no answer while the model is being downloaded")
        };
        assert!(message.contains("490 Mo") && message.contains("essai"), "{message}");
    }

    fn live_model_in(dir: &std::path::Path) {
        let parakeet = dir.join(models::PARAKEET);
        std::fs::create_dir_all(&parakeet).unwrap();
        for f in ["encoder.int8.onnx", "tokens.txt"] {
            std::fs::write(parakeet.join(f), b"").unwrap();
        }
    }

    /// The first thing ever asked of Khairan may be a dictation: minutes went by without a word before its text came.
    #[test]
    fn a_dictation_says_when_it_waits_for_the_live_model() {
        let d = tempfile::tempdir().unwrap();
        let notice = dictation_model_notice(d.path(), false).expect("no notice while the model is missing");
        assert!(notice.contains("490 Mo") && notice.contains("dictée"), "{notice}");
        assert!(!notice.contains("direct"), "there is no meeting: {notice}");
        assert_eq!(dictation_model_notice(d.path(), true), None, "the start of the meeting said so");

        live_model_in(d.path());
        assert_eq!(dictation_model_notice(d.path(), false), None);
    }

    /// The recording of a meeting.
    fn recording() -> FileRequest {
        FileRequest {
            request_id: "import-1".into(),
            file: "/nowhere/them.wav".into(),
            audio_dir: "/nowhere".into(),
            language: "fr".into(),
            vocabulary: vec![],
            diarize: false,
            voiceprints: false,
            live: true,
        }
    }

    /// The core asks for the second channel of a meeting as soon as it reads the answer about the first, however busy the computer.
    #[test]
    fn the_next_file_is_taken_as_soon_as_this_one_is_answered() {
        let (files, (tx, rx)) = (FileJobs::default(), std::sync::mpsc::channel());
        for asked in ["the first", "the second"] {
            let tx = tx.clone();
            let answer = move |answer: &Outgoing| {
                let _ = tx.send(matches!(answer, Outgoing::Error { code: ErrorCode::FileFailed, .. }));
                std::thread::sleep(Duration::from_millis(100));
            };
            files.start_and(None, recording(), &SpeechModels::default(), &Arc::new(AtomicBool::new(false)), answer);
            assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true), "{asked}");
        }
    }

    /// The recording of a meeting, asked for while the capture that writes it stops.
    fn asked_while_it_is_written() -> (FileJobs, Arc<StopSignal>) {
        let (files, stopping) = (FileJobs::default(), Arc::new(StopSignal::default()));
        files.start(Some(stopping.clone()), recording(), &SpeechModels::default(), &Arc::new(AtomicBool::new(false)));
        std::thread::sleep(Duration::from_millis(200));
        assert!(files.0.lock().unwrap().is_some(), "read, and found missing, while it was being written");
        (files, stopping)
    }

    fn is_over_within(files: &FileJobs, seconds: u64) -> bool {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        while files.0.lock().unwrap().is_some() {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    /// The recording of the meeting that has just stopped: its sound may still be on its way to the disk.
    #[test]
    fn a_file_is_read_once_the_capture_that_writes_it_has_stopped() {
        let (files, stopping) = asked_while_it_is_written();
        stopping.set();
        assert!(is_over_within(&files, 5), "never read");
    }

    /// A meeting starts: the core waits for the answer before it asks for another file.
    #[test]
    fn a_file_cancelled_while_a_capture_is_still_being_written_is_left_at_once() {
        let (files, _stopping) = asked_while_it_is_written();
        files.cancel("import-1");
        assert!(is_over_within(&files, 2), "the end of the capture was waited for");
    }

    #[test]
    fn a_session_is_stopped_once_the_last_strong_reference_is_its_own() {
        let session = Arc::new(7_u32);
        let weak = Arc::downgrade(&session);
        let extra = session.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let done = stop_in_background(session, SessionOutput::default(), move |s| {
            let _ = tx.send(s);
        });
        assert!(!done.wait(Some(Duration::from_millis(100))), "stopped while another reference lives");
        drop(extra);
        assert!(done.wait(Some(Duration::from_secs(5))));
        assert_eq!(rx.recv().unwrap(), 7);
        assert!(weak.upgrade().is_none());
    }
}
