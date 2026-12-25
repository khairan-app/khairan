//! What is said in a recording, one stretch of speech at a time, as it is written.

use crate::sound::{RATE, Reader};
use anyhow::Result;
use khairan_audio_common::segmenter::{EnergyVad, SegmenterConfig, Utterance, UtteranceSegmenter};
use std::path::Path;

/// How likely a frame holds a voice, 0 to 1.
pub(crate) type Voice = Box<dyn FnMut(&[f32]) -> f32 + Send>;

/// What the voice detection takes at once: 32 ms.
const FRAME: usize = 512;

/// By its loudness alone. What is said is not lost when it errs: only where a sentence is cut depends on it.
pub(crate) fn by_loudness() -> Voice {
    let mut energy = EnergyVad::default();
    Box::new(move |frame| energy.probability(frame))
}

pub(crate) struct Utterances {
    reader: Reader,
    cut: UtteranceSegmenter,
    voice: Voice,
    /// Samples of the recording before the first one read here.
    before: usize,
    pending: Vec<f32>,
}

impl Utterances {
    pub(crate) fn open(file: &Path, from: f64, silence_ms: u32, voice: Voice) -> Result<Utterances> {
        let reader = Reader::open(file, from)?;
        let config = SegmenterConfig { silence_ms: usize::try_from(silence_ms)?, ..Default::default() };
        Ok(Utterances { before: reader.sample(), reader, cut: UtteranceSegmenter::new(config), voice, pending: vec![] })
    }

    /// The second read last.
    pub(crate) fn position(&self) -> f64 {
        self.reader.position()
    }

    /// Reads at most a second: the utterances that end in it, `None` when nothing more is there.
    pub(crate) fn next(&mut self) -> Result<Option<Vec<Utterance>>> {
        let read = self.reader.read(RATE)?;
        if read.is_empty() {
            return Ok(None);
        }
        self.pending.extend(read.iter().map(|s| f32::from(*s) / 32_768.0));
        let mut ended = vec![];
        let whole = self.pending.len() / FRAME * FRAME;
        for frame in self.pending[..whole].chunks(FRAME) {
            ended.extend(self.cut.push(frame, (self.voice)(frame)));
        }
        self.pending.drain(..whole);
        Ok(Some(ended.into_iter().map(|u| self.placed(u)).collect()))
    }

    /// The recording holds no more: what was being said ends there.
    pub(crate) fn end(&mut self) -> Vec<Utterance> {
        let mut ended = vec![];
        let left = std::mem::take(&mut self.pending);
        if !left.is_empty() {
            let voice = (self.voice)(&[left.as_slice(), &vec![0.0; FRAME - left.len()]].concat());
            ended.extend(self.cut.push(&left, voice));
        }
        ended.extend(self.cut.flush());
        ended.into_iter().map(|u| self.placed(u)).collect()
    }

    /// In samples of the recording.
    fn placed(&self, mut u: Utterance) -> Utterance {
        u.start_sample += self.before;
        u.end_sample += self.before;
        u
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `seconds` of a voice (loud) or of a silence.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few seconds")]
    fn sound(parts: &[(f64, bool)]) -> Vec<u8> {
        let mut bytes = vec![0; 44];
        for (seconds, voice) in parts {
            let count = (seconds * RATE as f64) as usize;
            bytes.extend((0..count).flat_map(|i| (if *voice && i % 2 == 0 { 8_000i16 } else { 0 }).to_le_bytes()));
        }
        bytes
    }

    fn all(u: &mut Utterances) -> Vec<(f64, f64)> {
        let mut found = vec![];
        while let Some(ended) = u.next().unwrap() {
            found.extend(ended);
        }
        found.extend(u.end());
        found.iter().map(|u| (u.t0(), u.t1())).collect()
    }

    #[test]
    fn each_is_placed_in_the_recording_wherever_the_reading_starts() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("me.wav");
        std::fs::write(&file, sound(&[(1.0, false), (2.0, true), (1.5, false), (3.0, true)])).unwrap();
        let near = |(a, b): (f64, f64), (t0, t1): (f64, f64)| (a - t0).abs() < 0.3 && (b - t1).abs() < 0.3;
        let found = all(&mut Utterances::open(&file, 0.0, 800, by_loudness()).unwrap());
        assert!(found.len() == 2 && near(found[0], (1.0, 3.0)) && near(found[1], (4.5, 7.5)), "{found:?}");
        let found = all(&mut Utterances::open(&file, 3.5, 800, by_loudness()).unwrap());
        assert!(found.len() == 1 && near(found[0], (4.5, 7.5)), "{found:?}");
    }
}
