//! Voices remembered on this computer (#1029, D-027): the voiceprints of the people the user
//! chose, and those of a meeting's voices while they wait for a name. Kept in files of their own,
//! outside the database, so that no copy of it holds them; never sent, never logged.
//!
//! [`store`] is the files, [`core`] what the rest of the core calls, and this file the rules:
//! who a voice sounds like, and whose voiceprint it is.
//!
//! The figures come from the measurements of `docs/spikes.md`, S7.

mod core;
mod store;
#[cfg(test)]
mod tests;

pub(crate) use store::Voices;

use crate::inbound::voices_file::{MAX_SAMPLES, Person, Sample, WaitingVoice};
use crate::text::normalize;
use khairan_protocol::Voiceprint;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Seconds of speech a voice needs to be remembered, or compared (S7).
const MIN_SECONDS: f64 = 30.0;
/// A remembered person is proposed from this closeness (product of unit vectors, S7).
const PROPOSE: f32 = 0.65;
/// The next remembered person must be at least this far behind, or nobody is proposed (S7).
const MARGIN: f32 = 0.05;
/// A remembered name given without the box is that person's voice from this closeness (S7).
const SAME_PERSON: f32 = 0.5;
/// Meetings a person's voiceprint comes from: the most recent ones.
const MEETINGS_KEPT: usize = 5;

/// The voiceprint of each label of the meeting that one voice, and only it, said. `said` is, for
/// each sentence, the voice the diarization gave it and the label it has in the meeting: in doubt
/// (a voice under several labels, a label with several voices) there is none.
pub(crate) fn by_label(said: &[(&str, &str)], voiceprints: Vec<Voiceprint>) -> Vec<(String, Voiceprint)> {
    let mut labels: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    let mut voices: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for (voice, label) in said {
        labels.entry(voice).or_default().insert(label);
        voices.entry(label).or_default().insert(voice);
    }
    voiceprints
        .into_iter()
        .filter_map(|v| {
            let mut own = labels.get(v.speaker.as_str())?.iter();
            let label = own.next()?;
            (own.next().is_none() && voices.get(label)?.len() == 1).then(|| (label.to_string(), v))
        })
        .collect()
}

/// `vector` at unit length; `None` for a vector of zeros.
fn unit(vector: &[f32]) -> Option<Vec<f32>> {
    let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
    (norm > 0.0 && norm.is_finite()).then(|| vector.iter().map(|x| x / norm).collect())
}

/// How close two voiceprints of the same model are.
fn closeness(a: &[f32], b: &[f32]) -> Option<f32> {
    (a.len() == b.len()).then(|| a.iter().zip(b).map(|(x, y)| x * y).sum())
}

/// A person's voiceprint for `model`: the mean, at unit length, of their samples of it.
fn voiceprint_of(person: &Person, model: &str) -> Option<Vec<f32>> {
    let mut samples = person.samples.iter().filter(|s| s.model == model).map(|s| &s.vector);
    let mut sum = samples.next()?.clone();
    let dimensions = sum.len();
    for vector in samples.filter(|v| v.len() == dimensions) {
        sum.iter_mut().zip(vector).for_each(|(total, x)| *total += x);
    }
    unit(&sum)
}

fn sounds_like(person: &Person, voice: &WaitingVoice) -> Option<f32> {
    closeness(&voiceprint_of(person, &voice.model)?, &voice.vector)
}

/// The name the user confirmed for a speaker, as people are compared: `None` for no name, a name a
/// summary proposed (« Léa ? »), « Moi », and the user's own (`own`, already normalized).
fn confirmed(name: &str, own: &str) -> Option<String> {
    let name = name.trim();
    if name.ends_with('?') {
        return None;
    }
    let key = normalize(name);
    (!key.is_empty() && key != "moi" && key != "me" && key != own).then_some(key)
}

fn person<'a>(people: &'a mut [Person], key: &str) -> Option<&'a mut Person> {
    people.iter_mut().find(|p| normalize(&p.name) == key)
}

/// Adds a meeting to a person's voiceprint, keeping the most recent ones of its model.
fn add_sample(person: &mut Person, sample: Sample) {
    person.samples.retain(|s| (&s.meeting, &s.label) != (&sample.meeting, &sample.label));
    let model = sample.model.clone();
    person.samples.push(sample);
    let at = |s: &Sample| s.date.parse::<jiff::Timestamp>().unwrap_or(jiff::Timestamp::MIN);
    person.samples.sort_by(|a, b| at(b).cmp(&at(a)).then_with(|| b.meeting.cmp(&a.meeting)));
    let mut meetings: HashSet<String> = HashSet::new();
    person.samples.retain(|s| {
        s.model != model || meetings.contains(&s.meeting) || (meetings.len() < MEETINGS_KEPT && meetings.insert(s.meeting.clone()))
    });
    person.samples.truncate(MAX_SAMPLES);
}

/// Sets on each voice the remembered person it sounds like, when there is no doubt. `named` are
/// the labels that have a name already, `taken` those names: neither gets a proposal. A person is
/// proposed for one voice at most, the closest.
fn propose(people: &[Person], voices: &mut [WaitingVoice], named: &HashSet<String>, taken: &HashSet<String>) {
    let mut best: HashMap<&str, (f32, usize)> = HashMap::new();
    for (index, voice) in voices.iter().enumerate() {
        if named.contains(&voice.label) {
            continue;
        }
        let mut close: Vec<(f32, &Person)> = people.iter().filter_map(|p| Some((sounds_like(p, voice)?, p))).collect();
        close.sort_by(|a, b| b.0.total_cmp(&a.0));
        let Some(&(score, person)) = close.first() else { continue };
        let ambiguous = close.get(1).is_some_and(|next| score - next.0 < MARGIN);
        if score < PROPOSE || ambiguous || voice.refused.contains(&person.id) || taken.contains(&normalize(&person.name)) {
            continue;
        }
        let kept = best.entry(person.id.as_str()).or_insert((score, index));
        if score > kept.0 {
            *kept = (score, index);
        }
    }
    for (id, (_, index)) in best {
        if let Some(voice) = voices.get_mut(index) {
            voice.proposal = Some(id.to_string());
        }
    }
}
