//! Khairan's own models on the phone, the ones of the computers (`khairan_audio_common::models`): Parakeet writes the
//! text on Android, and who speaks is told apart on both systems.

use crate::engine::{Said, Work};
use crate::sound::{RATE, Reader};
use crate::utterances::{Utterances, Voice, louder};
use crate::voices::{self, Spoken, measured};
use crate::words::{Heard, Sentences};
use anyhow::{Context, Result};
use khairan_audio_common::filters::{VocabularyCorrector, hallucination, normalize_letters};
use khairan_audio_common::models::{Asset, ChannelVad, Recognizer, Transcript, VoiceMeter, models_dir};
use khairan_audio_common::segmenter::Utterance;
use std::fmt::{Display, Formatter};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

const LOOK: Duration = Duration::from_millis(200);

/// Told to stop when what wanted its work is gone.
#[derive(Clone, Default)]
pub(crate) struct Wanted(Arc<AtomicBool>);

/// Kept by who wants the work.
pub(crate) struct Wants(Wanted);

impl Wanted {
    pub(crate) fn new() -> (Wants, Wanted) {
        let wanted = Wanted::default();
        (Wants(wanted.clone()), wanted)
    }

    fn over(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

impl Drop for Wants {
    fn drop(&mut self) {
        self.0.0.store(true, Ordering::SeqCst);
    }
}

/// Runs `work` on a thread of its own; the future dropped, it is told to stop.
pub(crate) async fn away<T: Send + 'static>(work: impl FnOnce(Wanted) -> Result<T> + Send + 'static) -> Result<T> {
    let (wants, wanted) = Wanted::new();
    let done = tokio::task::spawn_blocking(move || work(wanted)).await?;
    drop(wants);
    done
}

/// The model that writes, kept in memory as long as something is being written.
#[derive(Default, Clone)]
pub(crate) struct Parakeet(Arc<Mutex<std::sync::Weak<Recognizer>>>);

impl Parakeet {
    fn load(&self) -> Result<Arc<Recognizer>> {
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(there) = kept.upgrade() {
            return Ok(there);
        }
        let loaded = Arc::new(Recognizer::load()?);
        *kept = Arc::downgrade(&loaded);
        Ok(loaded)
    }

    pub(crate) fn write(&self, work: &Work, said: &UnboundedSender<Said>, wanted: &Wanted) -> Result<()> {
        let mut vad = ChannelVad::make();
        let voice = louder(Box::new(move |frame| vad.probability(frame)));
        // Loaded at the first voice, and by one writing at a time: the memory of a phone holds it once.
        let mut recognizer = None;
        let tally = transcribe(work, voice, wanted, said, |samples| {
            if recognizer.is_none() {
                recognizer = Some(self.load()?);
            }
            recognizer.as_ref().context("no model")?.transcribe_scored(samples)
        })?;
        tracing::info!("{tally}");
        Ok(())
    }
}

/// How many utterances, and the level of the quietest and of the loudest one, in dBFS.
#[derive(Debug, Default, Clone, Copy)]
struct Levels {
    count: usize,
    quietest: f64,
    loudest: f64,
}

impl Levels {
    fn add(&mut self, level: f64) {
        if self.count == 0 {
            (self.quietest, self.loudest) = (level, level);
        }
        self.count += 1;
        self.quietest = self.quietest.min(level);
        self.loudest = self.loudest.max(level);
    }
}

impl Display for Levels {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self.count {
            0 => write!(f, "0"),
            n => write!(f, "{n} ({:.0} to {:.0} dBFS)", self.quietest, self.loudest),
        }
    }
}

/// What the log says of a writing, never its words: whether the people around the phone are in the text is read there.
#[derive(Debug, Default)]
struct Tally {
    written: Levels,
    left_out: Levels,
    /// Noises, in which the model found no word.
    empty: Levels,
}

impl Display for Tally {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "utterances written: {}, left out: {}, without words: {}", self.written, self.left_out, self.empty)
    }
}

/// As on the computers, except that being quiet is no reason to leave a sentence out when the model is sure of it: Android
/// asks phones for a quiet sound, and someone two metres away is under what a computer takes for silence.
fn is_left_out(heard: &Transcript, duration: f64, level: f64) -> bool {
    let sure = heard.confidence.is_some_and(|c| c >= hallucination::FILLER_CONFIDENCE);
    let level = if sure { level.max(hallucination::SILENCE_DB) } else { level };
    hallucination::rejection(&heard.text, heard.confidence, duration, level).is_some()
}

/// One utterance after the other, as on the computers.
fn transcribe(
    work: &Work,
    voice: Voice,
    wanted: &Wanted,
    said: &UnboundedSender<Said>,
    mut write: impl FnMut(&[f32]) -> Result<Transcript>,
) -> Result<Tally> {
    let corrector = VocabularyCorrector::new(&work.vocabulary);
    let mut tally = Tally::default();
    let mut utterances = Utterances::open(&work.file, work.from, work.silence_ms, voice)?;
    let mut on = |u: Utterance| -> Result<()> {
        if wanted.over() {
            return Ok(());
        }
        let heard = write(&u.samples)?;
        let level = hallucination::rms_db(&u.samples);
        let empty = hallucination::normalized(&heard.text).is_empty();
        if empty || is_left_out(&heard, u.duration(), level) {
            if empty { &mut tally.empty } else { &mut tally.left_out }.add(level);
            return Ok(());
        }
        tally.written.add(level);
        for sentence in sentences(&u, &heard) {
            let text = corrector.correct(&normalize_letters(&sentence.text, Some(&work.language)));
            said.send(Said { text, ..sentence })?;
        }
        Ok(())
    };
    while !wanted.over() && work.to.is_none_or(|to| utterances.position() < to) {
        match utterances.next()? {
            Some(ended) => ended.into_iter().try_for_each(&mut on)?,
            None if work.to.is_some() => break,
            None => std::thread::sleep(LOOK),
        }
    }
    utterances.end().into_iter().try_for_each(&mut on)?;
    Ok(tally)
}

/// Gives `said` what comes from `written`, once the voice of each sentence is measured and noted next to `file`. A voice
/// that cannot be measured costs no text.
pub(crate) fn measure_voices(file: &Path, mut written: UnboundedReceiver<Said>, said: &UnboundedSender<Said>) -> Result<()> {
    let mut meter = None;
    while let Some(sentence) = written.blocking_recv() {
        let voice = voice(file, &sentence, &mut meter).unwrap_or_else(|e| {
            tracing::warn!("the voice of a sentence is not measured: {e:#}");
            vec![]
        });
        if let Some(dir) = file.parent()
            && let Err(e) = voices::note(dir, &Spoken { t0: sentence.t0, t1: sentence.t1, voice })
        {
            tracing::warn!("the voice of a sentence is not noted: {e:#}");
        }
        said.send(sentence)?;
    }
    Ok(())
}

/// What is measured of a long sentence.
const ENOUGH_S: f64 = 12.0;

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "a few seconds")]
fn voice(file: &Path, sentence: &Said, meter: &mut Option<VoiceMeter>) -> Result<Vec<f32>> {
    let count = ((sentence.t1 - sentence.t0).clamp(0.0, ENOUGH_S) * RATE as f64) as usize;
    let samples: Vec<f32> = Reader::open(file, sentence.t0)?.read(count)?.iter().map(|s| f32::from(*s) / 32_768.0).collect();
    if meter.is_none() {
        // Not there yet, or never: it may come before the next sentence.
        if !Asset::Embedding.present(&models_dir()) {
            return Ok(vec![]);
        }
        *meter = Some(VoiceMeter::load()?);
    }
    Ok(meter.as_ref().and_then(|m| m.measure(&samples)).map(measured).unwrap_or_default())
}

/// The sentences of an utterance: the model says when each piece of its text starts.
fn sentences(u: &Utterance, heard: &Transcript) -> Vec<Said> {
    let (t0, t1) = (u.t0(), u.t1());
    let ends = heard.pieces.iter().skip(1).map(|(at, _)| t0 + at).chain([t1]);
    let words = heard.pieces.iter().zip(ends);
    let mut cut = Sentences::default();
    cut.hear(words.map(|((at, text), end)| Heard { t0: t0 + at, t1: end.min(t1), text: text.clone() }).collect());
    let mut all = cut.whole(t0);
    all.extend(cut.rest());
    let whole: String = all.iter().flat_map(|s| s.text.split_whitespace()).collect();
    // Pieces that do not make up the text are of no use.
    if all.is_empty() || whole != heard.text.split_whitespace().collect::<String>() {
        return vec![Said { t0, t1, text: heard.text.clone() }];
    }
    all[0].t0 = t0;
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utterances::by_loudness;
    use tokio::sync::mpsc::unbounded_channel;

    fn recording(dir: &Path) -> Work {
        recording_at(dir, [8_000, 8_000])
    }

    /// Two utterances, from 0 to 2 s and from 4 to 7 s, and how high each is.
    fn recording_at(dir: &Path, [first, second]: [i16; 2]) -> Work {
        let voice = |high: i16, s: usize| (0..s * RATE).flat_map(move |i| (if i % 2 == 0 { high } else { 0 }).to_le_bytes());
        let sound: Vec<u8> = std::iter::repeat_n(0, 44).chain(voice(first, 2)).chain(voice(0, 2)).chain(voice(second, 3)).collect();
        let file = dir.join("me.wav");
        std::fs::write(&file, sound).unwrap();
        Work { file, from: 0.0, to: Some(7.0), language: "fr".into(), vocabulary: vec!["Brindille".into()], silence_ms: 800 }
    }

    #[test]
    fn each_utterance_is_written_in_its_place_and_an_unsure_word_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let (tell, mut said) = unbounded_channel();
        let (_wants, wanted) = Wanted::new();
        let mut heard = [("euh oui", 0.2), ("L'atelier Brindile commence.", 0.9)].into_iter();
        transcribe(&recording(dir.path()), by_loudness(), &wanted, &tell, |_| {
            let (text, sure) = heard.next().unwrap();
            Ok(Transcript { text: text.into(), confidence: Some(sure), pieces: vec![] })
        })
        .unwrap();
        let s = said.try_recv().unwrap();
        assert_eq!(s.text, "L'atelier Brindille commence.");
        assert!((s.t0 - 4.0).abs() < 0.3 && (s.t1 - 7.0).abs() < 0.3, "{s:?}");
        assert!(said.try_recv().is_err());
    }

    /// Someone two metres away: -61 dBFS, -62 with the silence kept around what is said.
    const FAR: i16 = 40;

    #[test]
    fn a_quiet_sentence_is_left_out_only_when_the_model_is_not_sure_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let (tell, mut said) = unbounded_channel();
        let (_wants, wanted) = Wanted::new();
        let mut heard = [("On tire tout", 0.6), ("On garde Hublot.", 0.9)].into_iter();
        let noticed: Voice = Box::new(|frame| if frame.iter().any(|s| *s != 0.0) { 1.0 } else { 0.0 });
        transcribe(&recording_at(dir.path(), [FAR, FAR]), noticed, &wanted, &tell, |_| {
            let (text, sure) = heard.next().unwrap();
            Ok(Transcript { text: text.into(), confidence: Some(sure), pieces: vec![] })
        })
        .unwrap();
        assert_eq!(said.try_recv().unwrap().text, "On garde Hublot.");
        assert!(said.try_recv().is_err());
    }

    #[test]
    fn the_log_counts_what_is_left_out_and_how_loud_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let (tell, _said) = unbounded_channel();
        let (_wants, wanted) = Wanted::new();
        let told = |heard: [(&str, f32); 2]| {
            let mut heard = heard.into_iter();
            let work = recording_at(dir.path(), [FAR, 8_000]);
            transcribe(&work, louder(by_loudness()), &wanted, &tell, |_| {
                let (text, sure) = heard.next().unwrap();
                Ok(Transcript { text: text.into(), confidence: Some(sure), pieces: vec![] })
            })
            .unwrap()
            .to_string()
        };
        assert_eq!(
            told([("On tire tout", 0.6), ("On garde Hublot.", 0.9)]),
            "utterances written: 1 (-16 to -16 dBFS), left out: 1 (-62 to -62 dBFS), without words: 0"
        );
        assert_eq!(told([("", 0.1), (".", 0.1)]), "utterances written: 0, left out: 0, without words: 2 (-62 to -16 dBFS)");
    }

    #[test]
    fn two_sentences_of_a_breath_are_two() {
        let u = Utterance { samples: vec![], start_sample: 10 * RATE, end_sample: 16 * RATE, sample_rate: RATE, clock_shift: 0.0 };
        let piece = |at: f64, text: &str| (at, text.to_string());
        let heard = Transcript {
            text: "On garde Hublot. Tu viens ?".into(),
            confidence: None,
            pieces: vec![
                piece(0.3, " On"),
                piece(0.5, " gar"),
                piece(0.8, "de"),
                piece(1.0, " Hublot"),
                piece(2.0, "."),
                piece(3.0, " Tu"),
                piece(3.5, " viens"),
                piece(4.0, " ?"),
            ],
        };
        let said = |t0, t1, text: &str| Said { t0, t1, text: text.into() };
        assert_eq!(sentences(&u, &heard), [said(10.0, 13.0, "On garde Hublot."), said(13.0, 16.0, "Tu viens ?")]);
        let other = Transcript { text: "Autre chose".into(), ..heard };
        assert_eq!(sentences(&u, &other), [said(10.0, 16.0, "Autre chose")]);
    }

    #[test]
    fn nothing_more_is_written_once_nobody_wants_it() {
        let dir = tempfile::tempdir().unwrap();
        let (tell, mut said) = unbounded_channel();
        let (wants, wanted) = Wanted::new();
        drop(wants);
        let work = Work { to: None, ..recording(dir.path()) };
        transcribe(&work, by_loudness(), &wanted, &tell, |_| unreachable!("nobody listens")).unwrap();
        assert!(said.try_recv().is_err());
    }
}
