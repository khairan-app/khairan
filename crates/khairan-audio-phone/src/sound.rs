//! Reading the recording while it is written: 16 kHz, one channel, 16 bits, after the 44 bytes of a WAV header the
//! core wrote and completes at the end.

use std::fs::File;
use std::io::{Read, Result, Seek, SeekFrom};
use std::path::Path;

pub const RATE: usize = 16_000;
const HEADER: u64 = 44;

/// The whole samples a file of `len` bytes holds.
fn samples(len: u64) -> u64 {
    len.saturating_sub(HEADER) / 2
}

#[expect(clippy::cast_precision_loss, reason = "a recording holds fewer than 2^31 samples")]
fn to_seconds(samples: u64) -> f64 {
    samples as f64 / RATE as f64
}

/// Seconds of sound `file` holds. 0 when it is not there.
#[must_use]
pub fn seconds(file: &Path) -> f64 {
    std::fs::metadata(file).map_or(0.0, |m| to_seconds(samples(m.len())))
}

/// Reads the sound from a place on, as it comes.
#[derive(Debug)]
pub struct Reader {
    file: File,
    at: u64,
}

impl Reader {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a time of the recording, clamped")]
    pub fn open(file: &Path, from: f64) -> Result<Reader> {
        let at = (from.clamp(0.0, 1e6) * RATE as f64) as u64;
        Ok(Reader { file: File::open(file)?, at })
    }

    /// How many samples of the recording come before the next one.
    #[cfg(feature = "models")]
    #[expect(clippy::cast_possible_truncation, reason = "a recording holds fewer than 2^31 samples")]
    pub(crate) fn sample(&self) -> usize {
        self.at as usize
    }

    /// The second the next sample is at.
    #[must_use]
    pub fn position(&self) -> f64 {
        to_seconds(self.at)
    }

    /// At most `max` samples of what is there; empty: nothing more yet.
    pub fn read(&mut self, max: usize) -> Result<Vec<i16>> {
        let there = samples(self.file.metadata()?.len()).saturating_sub(self.at);
        let count = usize::try_from(there).unwrap_or(max).min(max);
        let mut bytes = vec![0; count * 2];
        self.file.seek(SeekFrom::Start(HEADER + self.at * 2))?;
        self.file.read_exact(&mut bytes)?;
        self.at += count as u64;
        Ok(bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect())
    }
}

/// The level of `samples`, in decibels below the loudest a sample can be.
pub(crate) fn level(samples: &[i16]) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "a quarter of a second of samples")]
    let mean = samples.iter().map(|s| (f64::from(*s) / 32768.0).powi(2)).sum::<f64>() / samples.len().max(1) as f64;
    (10.0 * mean.max(1e-9).log10()).max(-90.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_sound_is_read_as_it_comes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("me.wav");
        assert_eq!(seconds(&path), 0.0);
        std::fs::write(&path, [0; 44]).unwrap();
        let mut reader = Reader::open(&path, 0.0).unwrap();
        assert!(reader.read(100).unwrap().is_empty());
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        // Two samples and a half: the end of the third is still to come.
        file.write_all(&[1, 0, 2, 0, 3]).unwrap();
        assert_eq!(reader.read(100).unwrap(), [1, 2]);
        file.write_all(&[0, 4, 0]).unwrap();
        assert_eq!(reader.read(1).unwrap(), [3]);
        assert_eq!(reader.read(100).unwrap(), [4]);
        assert_eq!(seconds(&path), 4.0 / 16_000.0);
        assert_eq!(Reader::open(&path, 2.0 / 16_000.0).unwrap().read(9).unwrap(), [3, 4]);
    }

    #[test]
    fn silence_and_the_loudest_sound_are_the_two_ends_of_the_level() {
        assert_eq!(level(&[]), -90.0);
        assert_eq!(level(&[0; 10]), -90.0);
        assert!(level(&[i16::MIN; 10]).abs() < 0.001);
    }
}
