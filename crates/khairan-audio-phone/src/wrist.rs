//! The sound of a watch, put back together: the same file and the same journal the phone's own microphone would have left.

use crate::journal::Journal;
use crate::sound::RATE;
use anyhow::{Context, Result};
use khairan_audio_common::adts::{FRAME, Reader};
use khairan_audio_common::wav::WavWriter;
use std::path::{Path, PathBuf};

/// From an opening of the microphone of the watch to a pause or to the end.
#[derive(Debug, Clone, PartialEq)]
pub struct Stretch {
    /// When it was opened (RFC 3339).
    pub day: String,
    /// Samples to leave out at the beginning.
    pub skip: u32,
    /// Samples it lasts, `None`: all its pieces hold.
    pub samples: Option<u64>,
    /// `None`: a piece that will never come, a silence.
    pub pieces: Vec<Option<PathBuf>>,
}

/// Writes `me.wav` and the journal of a recording in `dir`, in place of what is there. Nothing is lost nor heard twice where two
/// pieces meet. `asides`: in seconds of the recording.
///
/// # Errors
///
/// Fails when a piece cannot be read, or the sound not written: what `dir` held before stays.
pub fn join(stretches: &[Stretch], asides: &[(f64, Option<f64>)], dir: &Path) -> Result<()> {
    join_pieces(stretches, asides, dir, PIECE)
}

/// Samples in a whole piece, a minute in whole frames. Only the last piece of a stretch is shorter.
const PIECE: usize = 938 * FRAME;

fn join_pieces(stretches: &[Stretch], asides: &[(f64, Option<f64>)], dir: &Path, whole: usize) -> Result<()> {
    let new = dir.join("me.wav.new");
    let mut wav = WavWriter::create_new(&new, u32::try_from(RATE)?)?;
    let mut openings = vec![];
    let mut total = 0usize;
    for s in stretches {
        #[expect(clippy::cast_precision_loss, reason = "a recording holds fewer than 2^31 samples")]
        openings.push((total as f64 / RATE as f64, khairan_protocol::parse_rfc3339(&s.day).context("no time of day")?));
        let all = s.samples.map(usize::try_from).transpose()?;
        let mut reader = Reader::new()?;
        let (mut skip, mut written) = (s.skip as usize, 0);
        for (at, piece) in s.pieces.iter().enumerate() {
            let left = all.map_or(usize::MAX, |all| all - written);
            let Some(piece) = piece else {
                let silence = if at + 1 == s.pieces.len() && all.is_some() { left } else { (whole - skip.min(whole)).min(left) };
                skip = 0;
                wav.append_silence(silence)?;
                written += silence;
                reader = Reader::new()?;
                continue;
            };
            let mut sound = reader.read(&std::fs::read(piece).with_context(|| piece.display().to_string())?);
            let out = skip.min(sound.len());
            skip -= out;
            sound.drain(..out);
            sound.truncate(left);
            wav.append(&sound)?;
            written += sound.len();
        }
        total += written;
    }
    wav.close()?;
    std::fs::File::open(&new)?.sync_all()?;
    Journal::forget(dir)?;
    let mut journal = Journal::open(dir);
    for (at, day) in openings {
        journal.opened(at, &day)?;
    }
    for (from, to) in asides {
        journal.aside(*from, true)?;
        if let Some(to) = to {
            journal.aside(*to, false)?;
        }
    }
    Ok(std::fs::rename(new, dir.join("me.wav"))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::{Reader as Wav, seconds};

    const CHIRP: &[u8] = include_bytes!("../../../fixtures/wrist/chirp.aac");

    /// The made-up sound of the fixture: ten seconds that rise.
    fn chirp(t: f64) -> f64 {
        0.4 * (std::f64::consts::TAU * (200.0 * t + 150.0 * t * t)).sin()
    }

    /// The fixture cut after each of these frames, in files.
    fn cut(dir: &Path, name: &str, at: &[usize]) -> Vec<Option<PathBuf>> {
        let ends = khairan_audio_common::adts::ends(CHIRP);
        let mut from = 0;
        let mut files = vec![];
        for (n, frame) in at.iter().chain([&ends.len()]).enumerate() {
            let to = ends[frame - 1];
            let file = dir.join(format!("{name}{n}.aac"));
            std::fs::write(&file, &CHIRP[from..to]).unwrap();
            files.push(Some(file));
            from = to;
        }
        files
    }

    /// How far the sound from `at` seconds on is from the made-up one from `t` on, for `long` seconds.
    fn off(wav: &Path, at: f64, t: f64, long: f64) -> f64 {
        let count = (0..).take_while(|n| (*n as f64) < long * RATE as f64).count();
        let sound = Wav::open(wav, at).unwrap().read(count).unwrap();
        assert_eq!(sound.len(), count);
        let made = |i: usize| chirp(t + i as f64 / RATE as f64);
        sound.iter().enumerate().map(|(i, s)| (f64::from(*s) / 32768.0 - made(i)).abs()).fold(0.0, f64::max)
    }

    fn stretch(day: &str, samples: Option<u64>, pieces: Vec<Option<PathBuf>>) -> Stretch {
        Stretch { day: day.into(), skip: 2112, samples, pieces }
    }

    #[test]
    fn the_sound_is_whole_where_pieces_meet_and_where_the_microphone_was_opened_again() {
        let dir = tempfile::tempdir().unwrap();
        let first = stretch("2026-12-25T14:05:00+01:00", Some(160_000), cut(dir.path(), "a", &[40, 41, 100]));
        let second = stretch("2026-12-25T15:00:00+01:00", Some(64_000), cut(dir.path(), "b", &[20]));
        join(&[first, second], &[(12.0, Some(13.0))], dir.path()).unwrap();
        let wav = dir.path().join("me.wav");
        assert_eq!(seconds(&wav), 14.0);
        // Not the very end, which an encoder rounds.
        assert!(off(&wav, 0.0, 0.0, 9.9) < 0.05 && off(&wav, 10.0, 0.0, 4.0) < 0.05);
        let journal = Journal::open(dir.path());
        assert_eq!(journal.clock(9.0).unwrap(), "2026-12-25T14:05:09+01:00");
        assert_eq!(journal.clock(11.0).unwrap(), "2026-12-25T15:00:01+01:00");
        assert!(journal.is_aside(12.5, 12.6) && !journal.is_aside(5.0, 6.0));
    }

    #[test]
    fn done_again_it_says_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let all = [stretch("2026-12-25T14:05:00+01:00", Some(160_000), cut(dir.path(), "a", &[40]))];
        join(&all, &[(1.0, Some(2.0))], dir.path()).unwrap();
        let read = || ["me.wav", "journal.jsonl"].map(|f| std::fs::read(dir.path().join(f)).unwrap());
        let before = read();
        join(&all, &[(1.0, Some(2.0))], dir.path()).unwrap();
        assert!(before == read());
    }

    #[test]
    fn a_piece_that_never_came_is_a_silence_and_what_follows_is_at_its_time() {
        let dir = tempfile::tempdir().unwrap();
        let mut pieces = cut(dir.path(), "a", &[40, 80]);
        pieces[1] = None;
        join_pieces(&[stretch("2026-12-25T14:05:00+01:00", Some(160_000), pieces)], &[], dir.path(), 40 * FRAME).unwrap();
        let wav = dir.path().join("me.wav");
        assert_eq!(seconds(&wav), 10.0);
        // 40 frames are 2.56 s; the third piece starts at 80 frames, less what is skipped.
        assert!(off(&wav, 0.0, 0.0, 2.3) < 0.05);
        assert!(off(&wav, 5.2, 5.2, 4.6) < 0.05, "{}", off(&wav, 5.2, 5.2, 4.6));
        assert_eq!(Wav::open(&wav, 3.0).unwrap().read(16_000).unwrap(), vec![0; 16_000]);
    }

    #[test]
    fn a_watch_that_was_stopped_gives_all_its_pieces_hold() {
        let dir = tempfile::tempdir().unwrap();
        let mut pieces = cut(dir.path(), "a", &[100]);
        pieces.pop();
        join(&[stretch("2026-12-25T14:05:00+01:00", None, pieces)], &[], dir.path()).unwrap();
        assert_eq!(seconds(&dir.path().join("me.wav")), (100.0 * 1024.0 - 2112.0) / 16_000.0);
    }

    #[test]
    fn what_cannot_be_read_takes_nothing_away() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("me.wav"), b"before").unwrap();
        let gone = vec![Some(dir.path().join("gone.aac"))];
        assert!(join(&[stretch("2026-12-25T14:05:00+01:00", Some(9), gone)], &[], dir.path()).is_err());
        assert_eq!(std::fs::read(dir.path().join("me.wav")).unwrap(), b"before");
    }
}
