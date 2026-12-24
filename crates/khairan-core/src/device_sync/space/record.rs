//! What a file of a device says: some of its objects, each with all that may leave the device, as it would give them
//! over the direct way.

use super::names::{Part, epoch_in_names};
use crate::db::device_sync::SLICE;
use crate::device_sync::exchange::{ANSWER_BYTES, PAGE_OBJECTS};
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::wire::Object;
use crate::inbound::bytes::read_bounded;
use anyhow::Result;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use serde::{Deserialize, Serialize};
use std::io::{self, BufWriter};
use std::time::Duration;

/// The largest file read, as it is and once inflated.
pub(super) const MAX_BYTES: u64 = 64 << 20;

/// How much a file holds at most.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    pub objects: usize,
    /// About how much JSON; an object that is larger comes alone.
    pub bytes: usize,
    /// The JSON of one object: one that is larger is not written, for nobody could read the file.
    pub object: usize,
    /// About how long the database is held for what a file says.
    pub time: Duration,
}

impl Limits {
    /// `object`: a megabyte less than [`MAX_BYTES`], for what is around it.
    pub(super) const USUAL: Limits = Limits { objects: PAGE_OBJECTS, bytes: ANSWER_BYTES, object: 63 << 20, time: SLICE };
}

/// The plain text of a file, once inflated (raw deflate). All but `objects` is what its name says, whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Record {
    pub device: DeviceId,
    /// Names the numbering.
    pub epoch: String,
    pub first: u64,
    pub last: u64,
    pub upto: u64,
    /// Those that have nothing to say are left out.
    pub objects: Vec<Object>,
}

impl Record {
    /// Whether it is what `device` wrote as `part`.
    pub(super) fn is(&self, device: DeviceId, part: Part) -> bool {
        self.device == device && self.part(part.written) == Some(part)
    }

    /// What its name says, as the file number `written`.
    pub(super) fn part(&self, written: u64) -> Option<Part> {
        Some(Part { written, epoch: epoch_in_names(&self.epoch)?, first: self.first, last: self.last, upto: self.upto })
    }

    pub(super) fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = BufWriter::new(DeflateEncoder::new(Vec::new(), Compression::default()));
        serde_json::to_writer(&mut out, self)?;
        Ok(out.into_inner().map_err(io::IntoInnerError::into_error)?.finish()?)
    }

    /// The record [`Record::to_bytes`] wrote.
    pub(super) fn from_bytes(bytes: &[u8]) -> Result<Record> {
        Ok(serde_json::from_slice(&read_bounded(DeflateDecoder::new(bytes), MAX_BYTES)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_sync::stamp::Stamp;
    use crate::device_sync::state::Kind;
    use crate::device_sync::wire::FieldValue;
    use serde_json::json;
    use std::io::Write;

    fn record() -> Record {
        let f = [("body".to_string(), FieldValue::new(Stamp { clock: 5, device: DeviceId::BEFORE }, json!("Trois écrans")))].into();
        let note = Object { k: Kind::Note, u: "u".into(), all: true, d: None, f };
        let device = DeviceId::parse("0000000a").unwrap();
        Record { device, epoch: "0ab12c3d00112233".into(), first: 3, last: 4, upto: 9, objects: vec![note] }
    }

    #[test]
    fn a_record_is_deflated_json_and_is_read_back() {
        let r = record();
        let bytes = r.to_bytes().unwrap();
        assert_eq!(Record::from_bytes(&bytes).unwrap(), r);
        // The contract other versions read.
        let json: serde_json::Value = serde_json::from_reader(DeflateDecoder::new(&bytes[..])).unwrap();
        assert_eq!(
            json,
            json!({
                "device": "0000000a", "epoch": "0ab12c3d00112233", "first": 3, "last": 4, "upto": 9,
                "objects": [{"k": "note", "u": "u", "all": true, "f": {"body": {"s": "000000000000000500000000", "v": "Trois écrans"}}}],
            })
        );
        assert!(Record::from_bytes(b"not deflated").is_err() && Record::from_bytes(&[]).is_err());
    }

    #[test]
    fn a_record_is_only_what_its_name_says() {
        let r = record();
        let part = Part { written: 7, epoch: 0x0ab1_2c3d, first: 3, last: 4, upto: 9 };
        assert_eq!(r.part(7), Some(part));
        assert!(r.is(r.device, part));
        assert!(!r.is(DeviceId::BEFORE, part));
        for other in [Part { epoch: 1, ..part }, Part { first: 2, ..part }, Part { last: 5, ..part }, Part { upto: 8, ..part }] {
            assert!(!r.is(r.device, other), "{other}");
        }
        assert_eq!(Record { epoch: "é".into(), ..r }.part(7), None);
    }

    #[test]
    fn a_file_that_inflates_to_more_than_the_limit_is_refused() {
        let mut out = DeflateEncoder::new(Vec::new(), Compression::fast());
        let spaces = vec![b' '; 1 << 20];
        for _ in 0..=MAX_BYTES >> 20 {
            out.write_all(&spaces).unwrap();
        }
        let bomb = out.finish().unwrap();
        assert!(bomb.len() < 1 << 20);
        let refused = Record::from_bytes(&bomb).unwrap_err();
        assert!(crate::inbound::refusal(&refused).is_some(), "{refused}");
    }
}
