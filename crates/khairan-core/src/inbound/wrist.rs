//! What the app of a watch says of a sound its own microphone recorded, and the pieces of that sound (`docs/contracts.md` §9,
//! « The sound of a watch »). Refused whole when anything in it is not as a watch of Khairan writes it: the watch keeps what was
//! refused, and nothing is lost.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

/// The version of what is said below. A watch of a later one is not understood.
pub(crate) const VERSION: u32 = 1;
/// Most a message holds: what Wear OS carries.
const MAX_MESSAGE: usize = 100 * 1024;
/// A piece is about a minute, 240 KB.
const MAX_PIECE: u64 = 4 * 1024 * 1024;
/// More than two days, a piece a minute.
const MAX_PIECES: u32 = 3_000;
const MAX_STRETCHES: usize = 500;
const MAX_MARKS: usize = 2_000;
const MAX_ASIDES: usize = 500;
const MAX_SECONDS: f64 = 48.0 * 3600.0;
const MAX_KEY: usize = 512;
const RATE: u64 = 16_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SoundKind {
    Meeting,
    /// A few words, for a note.
    Note,
    /// A few words, for the AI: about the meeting of its key, which the phone records.
    Question,
}

/// Why the watch stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// The user asked it to.
    User,
    Battery,
    Space,
    /// The app of the watch was stopped, or the watch.
    Killed,
    /// Something a later watch knows.
    #[serde(other)]
    Other,
}

/// From an opening of the microphone to a pause or to the end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stretch {
    /// The time of day it began at (RFC 3339, with the zone of the watch).
    pub day: String,
    /// Its first piece. Its last one comes before the first of the next stretch.
    pub piece: u32,
    /// Samples that come before the sound in what its pieces give.
    pub skip: u32,
    /// Samples of the sound; unknown while it goes on.
    #[serde(default)]
    pub samples: Option<u64>,
}

/// A recording of a watch, without its sound: said first, then again each time something changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub v: u32,
    /// Given by the watch, once and for all.
    pub id: String,
    pub kind: SoundKind,
    /// Higher each time something changed: an older one that comes late says nothing.
    pub rev: u64,
    /// The meeting it is, as the phone named it (`outside::Coming`).
    #[serde(default)]
    pub key: Option<String>,
    pub stretches: Vec<Stretch>,
    /// Second of the recording.
    #[serde(default)]
    pub marks: Vec<f64>,
    /// Seconds of the recording; without an end while one goes on.
    #[serde(default)]
    pub asides: Vec<(f64, Option<f64>)>,
    /// Seconds recorded.
    pub seconds: f64,
    /// Pieces that are finished: from 0 to this one, left out.
    pub pieces: u32,
    /// Pieces the watch can no longer give.
    #[serde(default)]
    pub lost: Vec<u32>,
    pub over: bool,
    #[serde(default)]
    pub why: Option<Why>,
}

/// What is said of a piece that comes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub v: u32,
    /// Of the recording.
    pub id: String,
    pub n: u32,
    pub bytes: u64,
    /// SHA-256, in lowercase hexadecimal.
    pub sum: String,
}

/// Why something was not taken. Only for the log: the watch keeps what it was not told is here.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not something a watch says, or one of a later version.
    NotUnderstood,
    /// Not the bytes the watch sent.
    Damaged,
}

/// A UUID, as both watches make them: it names a folder.
pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(at, b)| match at {
            8 | 13 | 18 | 23 => b == b'-',
            _ => matches!(b, b'0'..=b'9' | b'a'..=b'f'),
        })
}

fn read<'a, T: Deserialize<'a>>(text: &'a [u8], version: fn(&T) -> u32) -> Result<T, Refused> {
    if text.len() > MAX_MESSAGE {
        return Err(Refused::NotUnderstood);
    }
    serde_json::from_slice(text).ok().filter(|t| version(t) == VERSION).ok_or(Refused::NotUnderstood)
}

pub(crate) fn head(text: &[u8]) -> Result<Head, Refused> {
    let mut head = read(text, |h: &Head| h.v)?;
    let second = |s: f64| (0.0..=MAX_SECONDS).contains(&s);
    let fits = valid_id(&head.id)
        && head.key.as_ref().is_none_or(|k| !k.is_empty() && k.len() <= MAX_KEY && super::text::is_single_line(k))
        && (head.kind != SoundKind::Question || head.key.is_some())
        // None: the recording is over, and nothing of it was heard.
        && (!head.stretches.is_empty() || head.over && head.pieces == 0)
        && head.stretches.len() <= MAX_STRETCHES
        && head.stretches.first().is_none_or(|s| s.piece == 0)
        && head.stretches.windows(2).all(|two| two[0].piece < two[1].piece && two[0].samples.is_some())
        && head.stretches.iter().all(|s| {
            s.piece <= head.pieces
                && s.skip <= 1 << 16
                && s.samples.is_none_or(|n| n <= RATE * 48 * 3600)
                && khairan_protocol::parse_rfc3339(&s.day).is_some()
        })
        && head.marks.len() <= MAX_MARKS
        && head.marks.iter().all(|m| second(*m))
        && head.asides.len() <= MAX_ASIDES
        && head.asides.iter().all(|(from, to)| second(*from) && to.is_none_or(|to| second(to) && to >= *from))
        && second(head.seconds)
        && head.pieces <= MAX_PIECES
        && head.lost.len() <= head.pieces as usize
        && head.lost.iter().all(|n| *n < head.pieces);
    if !fits {
        return Err(Refused::NotUnderstood);
    }
    head.marks.sort_by(f64::total_cmp);
    Ok(head)
}

pub(crate) fn piece(text: &[u8]) -> Result<Piece, Refused> {
    let piece = read(text, |p: &Piece| p.v)?;
    if valid_id(&piece.id) && piece.n < MAX_PIECES && (1..=MAX_PIECE).contains(&piece.bytes) {
        Ok(piece)
    } else {
        Err(Refused::NotUnderstood)
    }
}

/// Whether `file` is what the watch sent.
pub(crate) fn same(file: &Path, piece: &Piece) -> std::io::Result<bool> {
    let mut bytes = vec![];
    std::fs::File::open(file)?.take(MAX_PIECE + 1).read_to_end(&mut bytes)?;
    let sum = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok(bytes.len() as u64 == piece.bytes && sum == piece.sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said() -> serde_json::Value {
        json!({
            "v": 1, "id": "0c7d1f2e-5a3b-4c6d-8e9f-a0b1c2d3e4f5", "kind": "meeting", "rev": 3, "key": "meeting:2026-12-25-1405-cygne",
            "stretches": [
                {"day": "2026-12-25T14:05:03+01:00", "piece": 0, "skip": 2112, "samples": 960000},
                {"day": "2026-12-25T14:20:00+01:00", "piece": 1, "skip": 2112, "samples": null},
            ],
            "marks": [80.5, 12.0], "asides": [[10.0, 12.5], [70.0, null]], "seconds": 95.0, "pieces": 1, "over": false,
            "battery": 40
        })
    }

    fn with(change: impl Fn(&mut serde_json::Value)) -> Result<Head, Refused> {
        let mut said = said();
        change(&mut said);
        head(said.to_string().as_bytes())
    }

    #[test]
    fn what_a_watch_says_is_read_and_what_it_adds_later_is_left_alone() {
        let head = with(|_| ()).unwrap();
        assert_eq!(head.marks, [12.0, 80.5]);
        assert_eq!((head.why, head.lost.len(), head.stretches[1].samples), (None, 0, None));
        assert_eq!(with(|h| h["why"] = "heat".into()).unwrap().why, Some(Why::Other), "its sound is not left on the watch for that");
        assert_eq!(with(|h| h["kind"] = "question".into()).unwrap().kind, SoundKind::Question);
    }

    #[test]
    fn what_a_watch_of_khairan_never_says_is_refused_whole() {
        type Change = fn(&mut serde_json::Value);
        let refused: [(&str, Change); 16] = [
            ("a later version", |h| h["v"] = 2.into()),
            ("a folder elsewhere", |h| h["id"] = "../../../../../../../../../../etc/pass".into()),
            ("another name", |h| h["id"] = "0C7D1F2E-5A3B-4C6D-8E9F-A0B1C2D3E4F5".into()),
            ("a kind of its own", |h| h["kind"] = "video".into()),
            ("a key of two lines", |h| h["key"] = "meeting:a\nb".into()),
            ("a question about nothing", |h| (h["kind"], h["key"]) = ("question".into(), json!(null))),
            ("no sound", |h| h["stretches"] = json!([])),
            ("no first piece", |h| h["stretches"][0]["piece"] = 1.into()),
            ("two stretches in one piece", |h| h["stretches"][1]["piece"] = 0.into()),
            ("a stretch that never ended before the last", |h| h["stretches"][0]["samples"] = json!(null)),
            ("no time of day", |h| h["stretches"][0]["day"] = "14:05".into()),
            ("a mark before the beginning", |h| h["marks"] = json!([-1.0])),
            ("an aside that ends before it starts", |h| h["asides"] = json!([[10.0, 9.0]])),
            ("three days", |h| h["seconds"] = json!(3.0 * 86_400.0)),
            ("too many pieces", |h| h["pieces"] = 100_000.into()),
            ("a lost piece that never was", |h| h["lost"] = json!([1])),
        ];
        for (what, change) in refused {
            assert_eq!(with(change).unwrap_err(), Refused::NotUnderstood, "{what}");
        }
        assert!(head(b"{").is_err());
        assert!(with(|h| h["more"] = "x".repeat(MAX_MESSAGE).into()).is_err(), "longer than what Wear OS carries");
    }

    #[test]
    fn a_recording_that_is_over_without_any_sound_is_read() {
        let empty = |h: &mut serde_json::Value| {
            (h["stretches"], h["pieces"], h["seconds"], h["over"]) = (json!([]), 0.into(), 0.into(), true.into());
        };
        assert!(with(empty).unwrap().stretches.is_empty());
        let going_on = with(|h| {
            empty(h);
            h["over"] = false.into();
        });
        assert_eq!(going_on.unwrap_err(), Refused::NotUnderstood);
        let with_a_piece = with(|h| {
            empty(h);
            h["pieces"] = 1.into();
        });
        assert_eq!(with_a_piece.unwrap_err(), Refused::NotUnderstood);
    }

    #[test]
    fn a_piece_is_the_bytes_the_watch_sent() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("0");
        std::fs::write(&file, b"abc").unwrap();
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let said = |bytes: u64, sum: &str| {
            json!({"v": 1, "id": "0c7d1f2e-5a3b-4c6d-8e9f-a0b1c2d3e4f5", "n": 0, "bytes": bytes, "sum": sum}).to_string()
        };
        let read = |bytes, sum: &str| piece(said(bytes, sum).as_bytes());
        assert!(same(&file, &read(3, sum).unwrap()).unwrap());
        assert!(!same(&file, &read(4, sum).unwrap()).unwrap());
        assert!(!same(&file, &read(3, &sum.replace('b', "c")).unwrap()).unwrap());
        assert!(read(0, sum).is_err() && read(5 * 1024 * 1024, sum).is_err());
    }
}
