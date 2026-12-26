//! The files of the remembered voices (`voices/`, `docs/contracts.md` §9, "Remembered voices"):
//! personal data, so nothing they hold is ever logged, not even in an error: a refusal carries no
//! detail.

use crate::inbound::voiceprint::{MAX_DIMENSIONS, MAX_MODEL_CHARS, MAX_SPEAKER_CHARS};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Version written by this Khairan; a file of another one is not read.
pub(crate) const FORMAT: u32 = 1;
/// Longest `people.json` read.
const MAX_PEOPLE_BYTES: u64 = 32 * 1024 * 1024;
/// Longest waiting file of a meeting read.
const MAX_WAITING_BYTES: u64 = 2 * 1024 * 1024;
pub(crate) const MAX_PEOPLE: usize = 2000;
/// Samples of one person: five meetings per model, with room for two labels in one.
pub(crate) const MAX_SAMPLES: usize = 100;
const MAX_VOICES: usize = 100;
const MAX_REFUSED: usize = 100;
const MAX_NAME_CHARS: usize = 200;
const MAX_ID_CHARS: usize = 200;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Sample {
    pub meeting: String,
    pub label: String,
    /// When the meeting started (RFC 3339).
    pub date: String,
    pub model: String,
    #[serde(serialize_with = "to_base64", deserialize_with = "from_base64")]
    pub vector: Vec<f32>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Person {
    pub id: String,
    pub name: String,
    pub samples: Vec<Sample>,
}

/// A voice of a meeting that waits for a name.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct WaitingVoice {
    pub label: String,
    pub model: String,
    pub seconds: f64,
    #[serde(serialize_with = "to_base64", deserialize_with = "from_base64")]
    pub vector: Vec<f32>,
    /// The remembered person proposed for this voice, by identifier.
    #[serde(default)]
    pub proposal: Option<String>,
    /// People the user said this voice is not.
    #[serde(default)]
    pub refused: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Waiting {
    /// When the voices were told apart (RFC 3339): everything here goes 7 days later.
    pub told_apart_at: String,
    pub voices: Vec<WaitingVoice>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PeopleFile {
    pub version: u32,
    pub people: Vec<Person>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct WaitingFile {
    pub version: u32,
    #[serde(flatten)]
    pub waiting: Waiting,
}

/// Vectors are written as base64 of little-endian `f32`.
fn to_base64<S: serde::Serializer>(vector: &[f32], s: S) -> Result<S::Ok, S::Error> {
    let bytes: Vec<u8> = vector.iter().flat_map(|x| x.to_le_bytes()).collect();
    s.serialize_str(&STANDARD.encode(bytes))
}

fn from_base64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<f32>, D::Error> {
    use serde::de::Error;
    let text = String::deserialize(d)?;
    if text.len() > MAX_DIMENSIONS * 8 {
        return Err(D::Error::custom("vector too long"));
    }
    let bytes = STANDARD.decode(text).map_err(|_not_base64| D::Error::custom("not base64"))?;
    let (numbers, rest) = bytes.as_chunks::<4>();
    let vector: Vec<f32> = numbers.iter().map(|b| f32::from_le_bytes(*b)).collect();
    if !rest.is_empty() || !(1..=MAX_DIMENSIONS).contains(&vector.len()) || vector.iter().any(|x| !x.is_finite()) {
        return Err(D::Error::custom("not a vector"));
    }
    Ok(vector)
}

/// Why a file is not read.
pub(crate) enum ReadError {
    /// No such file.
    Missing,
    /// It cannot be read right now: left where it is.
    Unavailable(std::io::ErrorKind),
    /// Not a file of this format within its bounds: set aside.
    Unreadable,
}

fn bytes_of(path: &Path, max: u64) -> Result<Vec<u8>, ReadError> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => ReadError::Missing,
        kind => ReadError::Unavailable(kind),
    })?;
    let mut data = Vec::new();
    file.take(max + 1).read_to_end(&mut data).map_err(|e| ReadError::Unavailable(e.kind()))?;
    if data.len() as u64 > max { Err(ReadError::Unreadable) } else { Ok(data) }
}

fn line(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

pub(crate) fn read_people(path: &Path) -> Result<Vec<Person>, ReadError> {
    let data = bytes_of(path, MAX_PEOPLE_BYTES)?;
    let file: PeopleFile = serde_json::from_slice(&data).map_err(|_detail| ReadError::Unreadable)?;
    let sample = |s: &Sample| {
        line(&s.meeting, MAX_ID_CHARS) && line(&s.label, MAX_SPEAKER_CHARS) && line(&s.date, 40) && line(&s.model, MAX_MODEL_CHARS)
    };
    let fits = file.version == FORMAT
        && file.people.len() <= MAX_PEOPLE
        && file.people.iter().all(|p| {
            line(&p.id, MAX_ID_CHARS) && line(&p.name, MAX_NAME_CHARS) && p.samples.len() <= MAX_SAMPLES && p.samples.iter().all(sample)
        });
    if fits { Ok(file.people) } else { Err(ReadError::Unreadable) }
}

pub(crate) fn read_waiting(path: &Path) -> Result<Waiting, ReadError> {
    let data = bytes_of(path, MAX_WAITING_BYTES)?;
    let file: WaitingFile = serde_json::from_slice(&data).map_err(|_detail| ReadError::Unreadable)?;
    let voice = |v: &WaitingVoice| {
        line(&v.label, MAX_SPEAKER_CHARS)
            && line(&v.model, MAX_MODEL_CHARS)
            && v.seconds.is_finite()
            && v.proposal.as_deref().is_none_or(|p| line(p, MAX_ID_CHARS))
            && v.refused.len() <= MAX_REFUSED
            && v.refused.iter().all(|p| line(p, MAX_ID_CHARS))
    };
    let w = file.waiting;
    let fits = file.version == FORMAT && line(&w.told_apart_at, 40) && w.voices.len() <= MAX_VOICES && w.voices.iter().all(voice);
    if fits { Ok(w) } else { Err(ReadError::Unreadable) }
}
