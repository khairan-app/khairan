//! Voices of a recording on Linux and Windows (`docs/contracts.md` §2): sherpa-onnx's diarization
//! does not give its vectors, so each speaker's own speech goes through the embedding model again.
//! That serves to join the voices that are one person ([`joined`]), and to send the voiceprints when
//! the command asked for them. Pure logic, tested here; the model is in `models.rs`.
//!
//! A voiceprint is personal data: never logged, not even in part or in an error, and never written
//! to disk.

use std::collections::HashMap;
use std::ops::Range;

use khairan_protocol::{Turn, Voiceprint};

use crate::post::RawSpeakerTurn;
use crate::resample::samples;

const RATE: f64 = 16_000.0;

/// Model that makes the vectors (`models::EMBEDDING`). Change it with that model, and only then:
/// vectors of another version of sherpa-onnx with the same model stay comparable.
pub const MODEL: &str = "3dspeaker-eres2net-base-sv-zh-cn-16k";
/// Most speech of one speaker the model is run on.
pub const MAX_SPEECH_SECONDS: f64 = 60.0;
/// Most voiceprints for one recording (the core keeps no more).
pub const MAX_VOICEPRINTS: usize = 100;

/// Two voices of one recording this alike (product of their vectors) are one person. Measured with
/// the values below on 89 made-up meetings (`khairan-audio-linux/README.md`, "Speakers told apart").
/// Lower, two people of a call become one, and nothing separates them again.
const ONE_PERSON: f64 = 0.65;
/// Under this much speech a vector says less of the voice: [`ONE_PERSON_SHORT`] is enough to join it
/// to another.
const SHORT_SECONDS: f64 = 8.0;
const ONE_PERSON_SHORT: f64 = 0.3;
/// A voice heard alone for less than this, and like no other, is a noise or a piece of a word said
/// over somebody else: not one more person.
const SOMEBODY_SECONDS: f64 = 0.5;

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

/// `turns` with the voices that are one person joined, `voices` holding their vectors.
///
/// sherpa-onnx's clustering only joins two groups of sentences when all of them are alike: it splits
/// a person in several voices, more of them as the recording gets longer, and no threshold of it
/// suits short and long recordings alike. Here the closest two voices are joined first, their vector
/// becoming the average by seconds of speech, until none are close enough. The turns of a voice under
/// `SOMEBODY_SECONDS`, or without a vector, are then left out.
pub fn joined(turns: &[Turn], mut voices: Vec<Voiceprint>) -> Vec<Turn> {
    let mut renamed: HashMap<String, String> = HashMap::new();
    while let Some((a, b)) = closest(&voices) {
        let gone = voices.swap_remove(b); // `b` comes after `a`, which does not move.
        let kept = &mut voices[a];
        #[expect(clippy::cast_possible_truncation, reason = "seconds of speech, far within f32")]
        let (x, y) = (kept.seconds as f32, gone.seconds as f32);
        let sum = kept.vector.iter().zip(&gone.vector).map(|(p, q)| p * x + q * y).collect();
        // Two vectors this alike never cancel out.
        kept.vector = unit(sum).unwrap_or_default();
        kept.seconds += gone.seconds;
        for name in renamed.values_mut().filter(|name| **name == gone.speaker) {
            name.clone_from(&kept.speaker);
        }
        renamed.insert(gone.speaker, kept.speaker.clone());
    }
    voices.retain(|v| v.seconds >= SOMEBODY_SECONDS);
    let raw: Vec<RawSpeakerTurn> = turns
        .iter()
        .filter_map(|t| {
            let name = renamed.get(&t.speaker).unwrap_or(&t.speaker);
            let speaker = voices.iter().position(|v| v.speaker == *name)?;
            Some(RawSpeakerTurn { speaker, start: t.t0, end: t.t1 })
        })
        .collect();
    crate::post::turns(&raw)
}

/// The two voices (the first before the second) furthest above what makes them one person.
fn closest(voices: &[Voiceprint]) -> Option<(usize, usize)> {
    let mut best: Option<(f64, usize, usize)> = None;
    for (a, x) in voices.iter().enumerate() {
        for (b, y) in voices.iter().enumerate().skip(a + 1) {
            let alike: f64 = x.vector.iter().zip(&y.vector).map(|(&p, &q)| f64::from(p) * f64::from(q)).sum();
            let above = alike - if x.seconds.min(y.seconds) < SHORT_SECONDS { ONE_PERSON_SHORT } else { ONE_PERSON };
            if above >= 0.0 && best.is_none_or(|(most, ..)| above > most) {
                best = Some((above, a, b));
            }
        }
    }
    best.map(|(_, a, b)| (a, b))
}

/// One voiceprint per speaker of `turns`, for the first `limit` of them, `embed` being the model,
/// run on the speaker's [`own_speech`] in `samples` (16 kHz mono).
pub fn voiceprints(turns: &[Turn], samples: &[f32], limit: usize, embed: &mut dyn FnMut(&[f32]) -> Option<Vec<f32>>) -> Vec<Voiceprint> {
    let mut speakers: Vec<&str> = vec![];
    for t in turns {
        if !speakers.contains(&t.speaker.as_str()) {
            speakers.push(&t.speaker);
        }
    }
    speakers
        .into_iter()
        .take(limit)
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
        let out = voiceprints(&turns, &samples, MAX_VOICEPRINTS, &mut |s| {
            heard.push((s.len(), s[0]));
            Some(vec![3.0 * s[0], 4.0 * s[0]])
        });
        assert_eq!(heard, [(2 * RATE, 1.0), (3 * RATE, 2.0), (RATE, 0.0)]);
        let got: Vec<_> = out.iter().map(|v| (v.speaker.as_str(), v.model.as_str(), v.seconds, v.vector.clone())).collect();
        assert_eq!(got, [("S1", MODEL, 2.0, vec![0.6, 0.8]), ("S2", MODEL, 3.0, vec![0.6, 0.8])]);
        assert!(voiceprints(&turns, &samples, MAX_VOICEPRINTS, &mut |_| None).is_empty());
    }

    fn voice(speaker: &str, seconds: f64, vector: &[f32]) -> Voiceprint {
        Voiceprint { speaker: speaker.into(), model: MODEL.into(), seconds, vector: vector.to_vec() }
    }

    fn speakers(turns: &[Turn]) -> Vec<&str> {
        turns.iter().map(|t| t.speaker.as_str()).collect()
    }

    /// The clustering found one person twice: their turns take one name, those that now follow each
    /// other are one, and the speakers are numbered again.
    #[test]
    fn the_voices_of_one_person_are_joined() {
        let turns = [turn(0.0, 10.0, "S1"), turn(10.0, 30.0, "S2"), turn(30.2, 50.0, "S3"), turn(51.0, 70.0, "S4"), turn(70.0, 80.0, "S1")];
        let voices = vec![
            voice("S1", 20.0, &[1.0, 0.0, 0.0]),
            voice("S2", 20.0, &[0.0, 1.0, 0.0]),
            voice("S3", 19.8, &[0.0, 0.75, 0.6614]),
            voice("S4", 19.0, &[0.0, 0.0, 1.0]),
        ];
        // S3 is like S2 (0.75) and nearly enough like S4 (0.66): the closest first. The average of S2
        // and S3 is then no longer like S4, and one person does not lead to the next.
        let joined = joined(&turns, voices);
        assert_eq!(joined, [turn(0.0, 10.0, "S1"), turn(10.0, 50.0, "S2"), turn(51.0, 70.0, "S3"), turn(70.0, 80.0, "S1")]);
    }

    /// A few words say less of a voice: less likeness is enough to join it to one that spoke more.
    #[test]
    fn a_short_voice_joins_more_easily() {
        let turns = [turn(0.0, 20.0, "S1"), turn(20.0, 40.0, "S2"), turn(40.0, 42.0, "S3")];
        let voices = |seconds| vec![voice("S1", 20.0, &[1.0, 0.0]), voice("S2", 20.0, &[0.0, 1.0]), voice("S3", seconds, &[0.4, -0.917])];
        assert_eq!(speakers(&joined(&turns, voices(2.0))), ["S1", "S2", "S1"]);
        assert_eq!(speakers(&joined(&turns, voices(20.0))), ["S1", "S2", "S3"]);
    }

    /// A voice that joined another follows it when it joins a third.
    #[test]
    fn joins_follow_one_another() {
        let turns = [turn(0.0, 9.0, "S1"), turn(10.0, 19.0, "S2"), turn(20.0, 60.0, "S3"), turn(61.0, 71.0, "S4")];
        let voices = vec![
            voice("S1", 9.0, &[0.6, 0.8]),
            voice("S2", 9.0, &[0.62, 0.785]),
            voice("S3", 40.0, &[0.95, 0.312]),
            voice("S4", 10.0, &[-0.6, 0.8]),
        ];
        assert_eq!(speakers(&joined(&turns, voices)), ["S1", "S1", "S1", "S2"]);
    }

    /// A piece of a word over somebody else is not one more person; somebody who only says « oui » is.
    #[test]
    fn a_voice_hardly_heard_is_nobody() {
        let turns = [turn(0.0, 20.0, "S1"), turn(5.0, 5.4, "S2"), turn(8.0, 8.3, "S3"), turn(21.0, 21.6, "S4")];
        let voices = vec![voice("S1", 19.3, &[1.0, 0.0]), voice("S3", 0.3, &[0.0, 1.0]), voice("S4", 0.6, &[0.0, -1.0])];
        assert_eq!(joined(&turns, voices), [turn(0.0, 20.0, "S1"), turn(21.0, 21.6, "S2")]);
    }

    #[test]
    fn at_most_a_hundred_speakers() {
        let turns: Vec<Turn> = (0..120).map(|i| turn(f64::from(i), f64::from(i) + 1.0, &format!("S{}", i + 1))).collect();
        let mut runs = 0;
        let out = voiceprints(&turns, &vec![0.5; 120 * RATE], MAX_VOICEPRINTS, &mut |_| {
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
