//! `transcribe_file` (docs/contracts.md §2, "Recording import"): an existing recording, imported or
//! of a meeting that has just ended, becomes sentences and speaker turns. The file is decoded once
//! into a 16 kHz WAV ([`crate::media`]),
//! then read 30 s at a time through voice detection and the segmenter, like live audio: memory
//! holds one excerpt and one sentence, whatever the length of the file. Diarization reads the
//! whole decoded WAV (as after a meeting, `load_mono_16k`).

use crate::media::{Cancel, FileError};
use crate::post::ClipSource;
use crate::segmenter::{SegmenterConfig, UtteranceSegmenter};

/// Samples read at a time (30 s at 16 kHz).
pub const EXCERPT_SAMPLES: usize = 30 * 16_000;
/// Voice detection frame (Silero's).
pub const FRAME: usize = 512;

/// Cuts the decoded audio into sentences and transcribes them. `probability` is the voice
/// detection, `recognize` the transcription, `progress(seconds)` follows the reading and
/// `emit(t0, t1, text)` gets each kept sentence. Returns the number of sentences sent. One sentence that the model fails on
/// does not end the file, but a file of which it gave nothing has failed: nobody would know that something was said in it.
#[expect(clippy::too_many_arguments, reason = "the steps are passed in so tests can replace the models")]
pub fn transcribe<S: ClipSource>(
    source: &mut S,
    probability: &mut dyn FnMut(&[f32]) -> f32,
    language: &str,
    corrector: &crate::filters::VocabularyCorrector,
    cancel: &Cancel,
    recognize: &mut dyn FnMut(&[f32]) -> anyhow::Result<String>,
    progress: &mut dyn FnMut(f64),
    emit: &mut dyn FnMut(f64, f64, String),
) -> Result<usize, FileError> {
    let mut segmenter = UtteranceSegmenter::new(SegmenterConfig::default());
    let length = source.length();
    let mut sent = 0;
    let mut refused = None;
    let mut frame: Vec<f32> = Vec::with_capacity(FRAME);
    let mut position = 0;
    let mut handle = |u: crate::segmenter::Utterance, sent: &mut usize| -> Result<(), FileError> {
        cancel.check()?;
        let text = match recognize(&u.samples) {
            Ok(t) => t,
            Err(e) => {
                crate::log::warn(&format!("file sentence at {:.1} s not transcribed: {e:#}", u.t0()));
                refused = Some(e);
                return Ok(());
            }
        };
        let text = text.trim();
        if !crate::post::usable(text, u.duration()) {
            return Ok(());
        }
        let text = corrector.correct(&crate::filters::normalize_letters(text, Some(language)));
        emit(u.t0(), u.t1(), text);
        *sent += 1;
        Ok(())
    };
    while position < length {
        cancel.check()?;
        let end = (position + EXCERPT_SAMPLES).min(length);
        let samples = source.read(position..end).map_err(|e| FileError::Failed(format!("lecture de l'audio décodé ({e:#})")))?;
        if samples.is_empty() {
            break;
        }
        for &s in &samples {
            frame.push(s);
            if frame.len() == FRAME {
                let p = probability(&frame);
                for u in segmenter.push(&frame, p) {
                    handle(u, &mut sent)?;
                }
                frame.clear();
            }
        }
        position = end;
        progress(position as f64 / 16_000.0);
    }
    if !frame.is_empty() {
        frame.resize(FRAME, 0.0);
        let p = probability(&frame);
        for u in segmenter.push(&frame, p) {
            handle(u, &mut sent)?;
        }
    }
    if let Some(u) = segmenter.flush() {
        handle(u, &mut sent)?;
    }
    cancel.check()?;
    match refused {
        Some(e) if sent == 0 => Err(FileError::Failed(format!("{e:#}"))),
        _ => Ok(sent),
    }
}

/// Sends at most one progress event per second and stage (the last one always goes).
#[derive(Debug, Default)]
pub struct Throttle {
    last: Option<std::time::Instant>,
}

impl Throttle {
    pub fn new() -> Self {
        Throttle { last: None }
    }

    pub fn allow(&mut self, force: bool) -> bool {
        let now = std::time::Instant::now();
        if force || self.last.is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_secs(1)) {
            self.last = Some(now);
            return true;
        }
        false
    }
}

/// What transcribes a file.
#[cfg(feature = "speech")]
enum FileRecognizer {
    /// Canary, at the fixed language of the file.
    Final(crate::models::FinalRecognizer),
    /// `as_live`: what this model writes on noise is left out, as while listening.
    Live { model: std::sync::Arc<crate::models::Recognizer>, as_live: bool },
}

#[cfg(feature = "speech")]
impl FileRecognizer {
    /// The end-of-meeting model when it knows the language, else, or when the request says so, the live one, which may have to
    /// be downloaded first.
    fn load(request: &crate::protocol::FileRequest, cancel: &Cancel, models: &crate::models::SpeechModels) -> Result<Self, FileError> {
        let language = request.language.as_str();
        if !request.live && crate::models::FINAL_LANGUAGES.contains(&language) {
            match crate::models::FinalRecognizer::load(language) {
                Ok(r) => return Ok(Self::Final(r)),
                Err(e) => crate::log::warn(&format!("Canary unavailable for the file ({e:#}): Parakeet instead")),
            }
        }
        models.retry_if_failed();
        match models.recognizer_unless(&|| cancel.is_cancelled()) {
            Ok(model) => Ok(Self::Live { model, as_live: request.live }),
            Err((why, _)) => Err(cancel.check().err().unwrap_or(FileError::NoModel(why))),
        }
    }

    fn transcribe(&self, samples: &[f32]) -> anyhow::Result<String> {
        use crate::filters::hallucination;
        let (model, as_live) = match self {
            Self::Final(canary) => return canary.transcribe(samples),
            Self::Live { model, as_live } => (model, *as_live),
        };
        let heard = model.transcribe_scored(samples)?;
        let duration = samples.len() as f64 / 16_000.0;
        if as_live
            && !heard.text.is_empty()
            && let Some(why) = hallucination::rejection(&heard.text, heard.confidence, duration, hallucination::rms_db(samples))
        {
            crate::log::info(&crate::pipeline::rejected_line("file", &heard.text, duration, &why));
            return Ok(String::new());
        }
        Ok(heard.text)
    }
}

/// Runs a whole request on the calling thread, sends its progress and its sentences, and returns what is left to send:
/// `file_done` or one `error`. The decoded audio is deleted whatever happens.
#[cfg(feature = "speech")]
pub fn run(request: crate::protocol::FileRequest, cancel: Cancel, models: &crate::models::SpeechModels) -> crate::protocol::Outgoing {
    use crate::log;
    use crate::protocol::Outgoing;
    let id = request.request_id.clone();
    let decoded = std::path::Path::new(&request.audio_dir).join(khairan_protocol::DECODED_FILE);
    let started = std::time::Instant::now();
    let result = run_steps(&request, &cancel, models, &decoded);
    if let Err(e) = std::fs::remove_file(&decoded)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn(&format!("decoded audio not deleted ({e}): {}", decoded.display()));
    }
    match result {
        Ok((duration, turns, voiceprints)) => {
            log::info(&format!("file transcribed: {duration:.0} s of audio in {:.1} s", started.elapsed().as_secs_f64()));
            Outgoing::FileDone { request_id: id, duration, turns, voiceprints }
        }
        Err(e) => {
            log::warn(&format!("transcribe_file: {}", e.message()));
            Outgoing::Error { code: e.code(), message: e.message(), recoverable: true }
        }
    }
}

#[cfg(feature = "speech")]
fn run_steps(
    request: &crate::protocol::FileRequest,
    cancel: &Cancel,
    models: &crate::models::SpeechModels,
    decoded: &std::path::Path,
) -> Result<(f64, Vec<khairan_protocol::Turn>, Vec<khairan_protocol::Voiceprint>), FileError> {
    use crate::log;
    use crate::models;
    use crate::protocol::Outgoing;
    let id = &request.request_id;
    let send_progress = |stage: &'static str, done: f64, total: f64| {
        log::send(&Outgoing::FileProgress { request_id: id.clone(), stage, done, total });
    };

    // 1. Decoding.
    cancel.check()?;
    let ffmpeg = crate::media::ffmpeg_from_core();
    let mut throttle = Throttle::new();
    let duration = crate::media::decode_to_wav(
        std::path::Path::new(&request.file),
        decoded,
        cancel,
        &mut |done, total| {
            if throttle.allow(done == 0.0) {
                send_progress("decode", done, total);
            }
        },
        ffmpeg.as_deref(),
    )?;
    send_progress("decode", duration, duration);

    // 2. Transcription.
    cancel.check()?;
    let recognizer = FileRecognizer::load(request, cancel, models)?;
    models::fetch_vad_model();
    let mut vad = models::ChannelVad::make();
    let mut reader = crate::wav::WavClipReader::open(decoded).map_err(|e| FileError::Failed(format!("{e:#}")))?;
    let corrector = crate::filters::VocabularyCorrector::new(&request.vocabulary);
    let mut throttle = Throttle::new();
    send_progress("transcribe", 0.0, duration);
    let sentences = transcribe(
        &mut reader,
        &mut |frame| vad.probability(frame),
        &request.language,
        &corrector,
        cancel,
        &mut |samples| recognizer.transcribe(samples),
        &mut |done| {
            if throttle.allow(false) {
                send_progress("transcribe", done, duration);
            }
        },
        &mut |t0, t1, text| log::send(&Outgoing::FileSegment { request_id: id.clone(), t0, t1, text }),
    )?;
    drop(recognizer);
    send_progress("transcribe", duration, duration);
    if sentences == 0 {
        // No speech: nothing to diarize, and the core creates no meeting.
        return Ok((duration, vec![], vec![]));
    }

    // 3. Speakers.
    if !request.diarize {
        return Ok((duration, vec![], vec![]));
    }
    cancel.check()?;
    send_progress("diarize", 0.0, duration);
    let cancelled = || cancel.check().is_err();
    let (turns, voiceprints) = match crate::wav::load_mono_16k(decoded).and_then(|s| Ok((models::diarize(&s, &cancelled)?, s))) {
        Ok((turns, samples)) => {
            let voiceprints = crate::voiceprint::when_asked(request.voiceprints, || models::voiceprints(&samples, &turns, &cancelled));
            (turns, voiceprints)
        }
        Err(e) => {
            // The sentences stay usable without speakers.
            log::warn(&format!("file diarization failed: {e:#}"));
            (vec![], vec![])
        }
    };
    cancel.check()?;
    send_progress("diarize", duration, duration);
    Ok((duration, turns, voiceprints))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::tests::bursts;

    struct Memory(Vec<f32>);
    impl ClipSource for Memory {
        fn length(&self) -> usize {
            self.0.len()
        }
        fn read(&mut self, range: std::ops::Range<usize>) -> anyhow::Result<Vec<f32>> {
            Ok(self.0[range.start.min(self.0.len())..range.end.min(self.0.len())].to_vec())
        }
    }

    /// A recording of `seconds` never held in memory: one 2 s burst every minute.
    struct Generated {
        length: usize,
        reads: usize,
        largest: usize,
    }
    impl ClipSource for Generated {
        fn length(&self) -> usize {
            self.length
        }
        #[expect(clippy::cast_possible_truncation, reason = "samples within [-0.3, 0.3]")]
        fn read(&mut self, range: std::ops::Range<usize>) -> anyhow::Result<Vec<f32>> {
            self.reads += 1;
            self.largest = self.largest.max(range.len());
            Ok(range
                .map(|i| {
                    let in_minute = i % (60 * 16_000);
                    if (10 * 16_000..12 * 16_000).contains(&in_minute) { (0.3 * (i as f64 * 0.0864).sin()) as f32 } else { 0.0 }
                })
                .collect())
        }
    }

    #[cfg(feature = "speech")]
    fn recording_of_a_meeting() -> crate::protocol::FileRequest {
        crate::protocol::FileRequest {
            request_id: "import-1".into(),
            file: "/tmp/steno/m1/them.wav".into(),
            audio_dir: "/tmp/steno/import-1".into(),
            language: "fr".into(),
            vocabulary: vec![],
            diarize: false,
            voiceprints: false,
            live: true,
        }
    }

    /// Listening starts while the text of the meeting before waits for the download of the model: the file is left at once.
    #[cfg(feature = "speech")]
    #[test]
    fn a_file_cancelled_during_the_download_of_its_model_is_left_at_once() {
        let (cancel, (tx, rx)) = (Cancel::default(), std::sync::mpsc::channel());
        let flag = cancel.clone();
        std::thread::spawn(move || {
            let models = crate::models::SpeechModels::downloading_forever();
            tx.send(FileRecognizer::load(&recording_of_a_meeting(), &flag, &models).map(|_| ()))
        });
        assert!(rx.recv_timeout(std::time::Duration::from_millis(200)).is_err(), "waits for the model");
        cancel.cancel();
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(2)), Ok(Err(FileError::Cancelled)));
    }

    /// The core asks again later: the model that could not be downloaded is then tried again.
    #[cfg(feature = "speech")]
    #[test]
    fn a_file_without_its_model_says_so_and_the_next_one_tries_again() {
        static LOADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn offline() -> anyhow::Result<crate::models::Recognizer> {
            LOADS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err(anyhow::anyhow!("réseau absent"))
        }
        let models = crate::models::SpeechModels::with_loader(offline);
        for tries in 1..=2 {
            let Err(error) = FileRecognizer::load(&recording_of_a_meeting(), &Cancel::default(), &models) else {
                panic!("there is no model")
            };
            assert_eq!(error, FileError::NoModel("réseau absent".into()));
            assert_eq!(error.code(), khairan_protocol::ErrorCode::FileNoModel);
            assert_eq!(error.message(), "Modèle de transcription indisponible : réseau absent");
            assert_eq!(LOADS.load(std::sync::atomic::Ordering::SeqCst), tries);
        }
    }

    /// Beside a call, the microphone often hears nothing but noise: the word that the model writes on it is left out of the
    /// meeting, as while listening. An import is written as it is heard.
    #[cfg(feature = "speech")]
    #[test]
    fn a_word_written_on_noise_is_left_out_of_a_meeting() {
        struct Noise;
        impl crate::models::Decoder for Noise {
            fn decode(&self, _: &[f32]) -> anyhow::Result<crate::models::Transcript> {
                Ok(crate::models::Transcript { text: "Yeah.".into(), confidence: Some(0.5), pieces: vec![] })
            }
        }
        let models = crate::models::SpeechModels::with_loader(|| Ok(crate::models::Recognizer::with_decoder(Noise)));
        // The end-of-meeting model does not know this language.
        let import = crate::protocol::FileRequest { language: "it".into(), live: false, ..recording_of_a_meeting() };
        for (request, written) in [(recording_of_a_meeting(), ""), (import, "Yeah.")] {
            let recognizer = FileRecognizer::load(&request, &Cancel::default(), &models).ok().unwrap();
            assert_eq!(recognizer.transcribe(&[0.25; 16_000]).unwrap(), written, "live: {}", request.live);
        }
    }

    fn energy() -> impl FnMut(&[f32]) -> f32 {
        let mut vad = crate::segmenter::EnergyVad::default();
        move |f| vad.probability(f)
    }

    #[test]
    fn each_burst_is_one_sentence_at_its_place() {
        let mut n = 0;
        let mut sentences = vec![];
        let mut progress = vec![];
        let signal = bursts(3, 2.0, 1.5, 16_000);
        let count = transcribe(
            &mut Memory(signal.clone()),
            &mut energy(),
            "fr",
            &crate::filters::VocabularyCorrector::new(&["Hublot".into()]),
            &Cancel::default(),
            &mut |_| {
                n += 1;
                Ok(format!("  Phrase numéro {n} sur le projet Hublot. "))
            },
            &mut |s| progress.push(s),
            &mut |t0, t1, text| sentences.push((t0, t1, text)),
        )
        .unwrap();
        assert_eq!(count, 3);
        for (k, (t0, t1, text)) in sentences.iter().enumerate() {
            let start = 1.5 + k as f64 * 3.5;
            assert!((t0 - start).abs() < 0.3, "sentence {k} starts at {t0}");
            assert!((t1 - (start + 2.0)).abs() < 0.3, "sentence {k} ends at {t1}");
            assert_eq!(text, &format!("Phrase numéro {} sur le projet Hublot.", k + 1));
        }
        assert!((progress.last().unwrap() - signal.len() as f64 / 16_000.0).abs() < 1e-9);
    }

    /// Doubtful text (no letter, loops) is dropped, a failed sentence does not stop the file.
    #[test]
    fn doubtful_or_failed_sentences_are_dropped() {
        let mut n = 0;
        let mut texts = vec![];
        let count = transcribe(
            &mut Memory(bursts(3, 2.0, 1.5, 16_000)),
            &mut energy(),
            "fr",
            &crate::filters::VocabularyCorrector::new(&[]),
            &Cancel::default(),
            &mut |_| {
                n += 1;
                match n {
                    1 => Ok("…".into()),
                    2 => Err(anyhow::anyhow!("modèle en panne")),
                    _ => Ok("On garde celle-ci.".into()),
                }
            },
            &mut |_| {},
            &mut |_, _, t| texts.push(t),
        )
        .unwrap();
        assert_eq!(count, 1);
        assert_eq!(texts, vec!["On garde celle-ci."]);
    }

    /// The recording of a meeting is deleted once its text is written: a model that refuses all of it is no silence.
    #[test]
    fn a_file_of_which_no_sentence_could_be_transcribed_has_failed() {
        let ends = |recognize: &mut dyn FnMut(&[f32]) -> anyhow::Result<String>| {
            transcribe(
                &mut Memory(bursts(3, 2.0, 1.5, 16_000)),
                &mut energy(),
                "fr",
                &crate::filters::VocabularyCorrector::new(&[]),
                &Cancel::default(),
                recognize,
                &mut |_| {},
                &mut |_, _, _| {},
            )
        };
        assert_eq!(ends(&mut |_| Err(anyhow::anyhow!("mémoire insuffisante"))), Err(FileError::Failed("mémoire insuffisante".into())));
        assert_eq!(ends(&mut |_| Ok(String::new())), Ok(0), "only noise");
    }

    /// The last sentence is refused just as the file is cancelled: whoever cancelled it is not told that it has failed.
    #[test]
    fn a_file_cancelled_during_its_only_sentence_is_not_a_failure() {
        let cancel = Cancel::default();
        let ends = transcribe(
            &mut Memory(bursts(1, 2.0, 1.5, 16_000)),
            &mut energy(),
            "fr",
            &crate::filters::VocabularyCorrector::new(&[]),
            &cancel,
            &mut |_| {
                cancel.cancel();
                Err(anyhow::anyhow!("mémoire insuffisante"))
            },
            &mut |_| {},
            &mut |_, _, _| {},
        );
        assert_eq!(ends, Err(FileError::Cancelled));
    }

    /// A 3-hour file is read by 30 s excerpts only, and a sentence holds its own samples only.
    #[test]
    fn a_three_hour_file_is_read_by_excerpts() {
        let mut source = Generated { length: 3 * 3600 * 16_000, reads: 0, largest: 0 };
        let mut longest = 0;
        let count = transcribe(
            &mut source,
            &mut energy(),
            "fr",
            &crate::filters::VocabularyCorrector::new(&[]),
            &Cancel::default(),
            &mut |s| {
                longest = longest.max(s.len());
                Ok("Une phrase du point hebdomadaire.".into())
            },
            &mut |_| {},
            &mut |_, _, _| {},
        )
        .unwrap();
        assert_eq!(count, 180);
        assert_eq!(source.largest, EXCERPT_SAMPLES);
        assert_eq!(source.reads, 3 * 3600 / 30);
        assert!(longest <= 4 * 16_000, "{longest}");
    }

    #[test]
    fn cancellation_stops_between_sentences() {
        let cancel = Cancel::default();
        let mut sentences = 0;
        let r = transcribe(
            &mut Memory(bursts(5, 2.0, 1.5, 16_000)),
            &mut energy(),
            "fr",
            &crate::filters::VocabularyCorrector::new(&[]),
            &cancel.clone(),
            &mut |_| Ok("Une phrase.".into()),
            &mut |_| {},
            &mut |_, _, _| {
                sentences += 1;
                cancel.cancel();
            },
        );
        assert_eq!(r, Err(FileError::Cancelled));
        assert_eq!(sentences, 1);
    }

    #[test]
    fn progress_is_throttled_but_forced_events_go() {
        let mut t = Throttle::new();
        assert!(t.allow(false));
        assert!(!t.allow(false));
        assert!(t.allow(true));
    }
}
