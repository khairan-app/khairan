//! Voiceprints for Linux and Windows (`docs/contracts.md` §2): sherpa-onnx's diarization does not
//! give its vectors, so each speaker's own speech goes through the embedding model again, only when
//! the command asked for it. Pure logic, tested here; the model is in `models.rs`.
//!
//! A voiceprint is personal data: never logged, not even in part or in an error, and never written
//! to disk.

use std::ops::Range;

use khairan_protocol::{Turn, Voiceprint};

use crate::resample::samples;

const RATE: f64 = 16_000.0;

/// Model that makes the vectors (`models::EMBEDDING`). Change it with that model, and only then:
/// vectors of another version of sherpa-onnx with the same model stay comparable.
pub const MODEL: &str = "3dspeaker-eres2net-base-sv-zh-cn-16k";
/// Most speech of one speaker the model is run on.
pub const MAX_SPEECH_SECONDS: f64 = 60.0;
/// Most voiceprints for one recording (the core keeps no more).
pub const MAX_VOICEPRINTS: usize = 100;

/// Where `speaker` speaks alone, in 16 kHz samples of a recording of `length` samples: their
/// longest stretches first, [`MAX_SPEECH_SECONDS`] in all.
pub fn own_speech(turns: &[Turn], speaker: &str, length: usize) -> Vec<Range<usize>> {
    let range = |t: &Turn| samples(t.t0 * RATE).min(length)..samples(t.t1 * RATE).min(length);
    let (mut own, others): (Vec<&Turn>, Vec<&Turn>) = turns.iter().partition(|t| t.speaker == speaker);
    own.sort_by(|a, b| a.t0.total_cmp(&b.t0));
    // Their turns, joined where they overlap.
    let mut alone: Vec<Range<usize>> = vec![];
    for t in own {
        let r = range(t);
        match alone.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => alone.push(r),
        }
    }
    // Minus every moment somebody else speaks too.
    for other in others.into_iter().map(range) {
        alone = alone
            .into_iter()
            .flat_map(|r| [r.start..r.end.min(other.start), r.start.max(other.end)..r.end])
            .filter(|r| !r.is_empty())
            .collect();
    }
    alone.retain(|r| !r.is_empty());
    alone.sort_by_key(|r| std::cmp::Reverse(r.len()));
    let mut left = samples(MAX_SPEECH_SECONDS * RATE);
    alone
        .into_iter()
        .map_while(|r| {
            let kept = r.len().min(left);
            left -= kept;
            (kept > 0).then(|| r.start..r.start + kept)
        })
        .collect()
}

/// `v` with unit length, or `None` for a vector that is zero or not finite.
pub fn unit(v: Vec<f32>) -> Option<Vec<f32>> {
    let norm = v.iter().map(|&x| f64::from(x) * f64::from(x)).sum::<f64>().sqrt();
    if !(norm.is_finite() && norm > 0.0) {
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "each value is within [-1, 1]")]
    let scaled = v.into_iter().map(|x| (f64::from(x) / norm) as f32).collect();
    Some(scaled)
}

/// One voiceprint per speaker of `turns` (at most [`MAX_VOICEPRINTS`]), `embed` being the model,
/// run on the speaker's [`own_speech`] in `samples` (16 kHz mono).
pub fn voiceprints(turns: &[Turn], samples: &[f32], embed: &mut dyn FnMut(&[f32]) -> Option<Vec<f32>>) -> Vec<Voiceprint> {
    let mut speakers: Vec<&str> = vec![];
    for t in turns {
        if !speakers.contains(&t.speaker.as_str()) {
            speakers.push(&t.speaker);
        }
    }
    speakers
        .into_iter()
        .take(MAX_VOICEPRINTS)
        .filter_map(|speaker| {
            let speech: Vec<f32> = own_speech(turns, speaker, samples.len()).into_iter().flat_map(|r| &samples[r]).copied().collect();
            if speech.is_empty() {
                return None;
            }
            let vector = unit(embed(&speech)?)?;
            let seconds = speech.len() as f64 / RATE;
            Some(Voiceprint { speaker: speaker.into(), model: MODEL.into(), seconds, vector })
        })
        .collect()
}

/// What a job sends: nothing, and nothing computed, unless the command asked. A failure leaves the
/// message without voiceprints: its turns are still sent.
pub fn when_asked(asked: bool, compute: impl FnOnce() -> anyhow::Result<Vec<Voiceprint>>) -> Vec<Voiceprint> {
    if !asked {
        return vec![];
    }
    match compute() {
        Ok(out) => {
            crate::log::info(&format!("voiceprints: {}", out.len()));
            out
        }
        Err(e) => {
            crate::log::warn(&format!("no voiceprints: {e:#}"));
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 16_000;

    fn turn(t0: f64, t1: f64, speaker: &str) -> Turn {
        Turn { t0, t1, speaker: speaker.into() }
    }

    fn seconds(ranges: &[Range<usize>]) -> Vec<(f64, f64)> {
        ranges.iter().map(|r| (r.start as f64 / RATE as f64, r.end as f64 / RATE as f64)).collect()
    }

    #[test]
    fn own_speech_leaves_out_the_others_and_starts_with_the_longest() {
        let turns = [turn(0.0, 10.0, "S1"), turn(2.0, 3.0, "S2"), turn(20.0, 22.0, "S1"), turn(9.0, 12.0, "S2")];
        assert_eq!(seconds(&own_speech(&turns, "S1", 100 * RATE)), [(3.0, 9.0), (0.0, 2.0), (20.0, 22.0)]);
        assert_eq!(seconds(&own_speech(&turns, "S2", 100 * RATE)), [(10.0, 12.0)]);
        // Never past the end of the recording, and the same seconds are never taken twice.
        assert_eq!(seconds(&own_speech(&[turn(1.0, 9.0, "S1"), turn(2.0, 5.0, "S1")], "S1", 4 * RATE)), [(1.0, 4.0)]);
        assert!(own_speech(&turns, "S3", 100 * RATE).is_empty());
    }

    #[test]
    fn own_speech_stops_at_a_minute() {
        let turns = [turn(0.0, 25.0, "S1"), turn(30.0, 75.0, "S1"), turn(80.0, 90.0, "S1")];
        assert_eq!(seconds(&own_speech(&turns, "S1", 100 * RATE)), [(30.0, 75.0), (0.0, 15.0)]);
    }

    #[test]
    fn unit_length_or_nothing() {
        assert_eq!(unit(vec![3.0, 4.0]), Some(vec![0.6, 0.8]));
        for bad in [vec![], vec![0.0, 0.0], vec![1.0, f32::NAN], vec![f32::INFINITY, 1.0]] {
            assert_eq!(unit(bad.clone()), None, "{}", bad.len());
        }
    }

    /// Each speaker's vector comes from their own samples, under the label of their turns.
    #[test]
    fn a_voiceprint_per_speaker_from_their_own_speech() {
        let turns = [turn(0.0, 2.0, "S1"), turn(2.0, 5.0, "S2"), turn(5.0, 6.0, "S3")];
        // The sample's value says who speaks; the third speaker's gives a zero vector.
        let samples: Vec<f32> = (0..6 * RATE)
            .map(|i| {
                if i < 2 * RATE {
                    1.0
                } else if i < 5 * RATE {
                    2.0
                } else {
                    0.0
                }
            })
            .collect();
        let mut heard = vec![];
        let out = voiceprints(&turns, &samples, &mut |s| {
            heard.push((s.len(), s[0]));
            Some(vec![3.0 * s[0], 4.0 * s[0]])
        });
        assert_eq!(heard, [(2 * RATE, 1.0), (3 * RATE, 2.0), (RATE, 0.0)]);
        let got: Vec<_> = out.iter().map(|v| (v.speaker.as_str(), v.model.as_str(), v.seconds, v.vector.clone())).collect();
        assert_eq!(got, [("S1", MODEL, 2.0, vec![0.6, 0.8]), ("S2", MODEL, 3.0, vec![0.6, 0.8])]);
        assert!(voiceprints(&turns, &samples, &mut |_| None).is_empty());
    }

    #[test]
    fn at_most_a_hundred_speakers() {
        let turns: Vec<Turn> = (0..120).map(|i| turn(f64::from(i), f64::from(i) + 1.0, &format!("S{}", i + 1))).collect();
        let mut runs = 0;
        let out = voiceprints(&turns, &vec![0.5; 120 * RATE], &mut |_| {
            runs += 1;
            Some(vec![1.0])
        });
        assert_eq!((out.len(), runs), (MAX_VOICEPRINTS, MAX_VOICEPRINTS));
        assert_eq!(out.last().map(|v| v.speaker.as_str()), Some("S100"));
    }

    #[test]
    fn nothing_is_computed_unless_asked() {
        let mut ran = false;
        assert!(
            when_asked(false, || {
                ran = true;
                Ok(vec![])
            })
            .is_empty()
        );
        assert!(!ran);
        let one = Voiceprint { speaker: "S1".into(), model: MODEL.into(), seconds: 1.0, vector: vec![1.0] };
        assert_eq!(when_asked(true, || Ok(vec![one.clone()])), vec![one]);
        assert!(when_asked(true, || anyhow::bail!("no model")).is_empty());
    }
}
