//! The sound a watch sends: frames of AAC (LC, 16 kHz, one channel), each with its ADTS header, in files cut between two frames.
//! One decoder reads the files of a stretch of sound one after the other: nothing is lost nor heard twice where two files meet.

use crate::media::RATE;
use symphonia::core::audio::{Channels, Position};
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions, well_known::CODEC_ID_AAC};
use symphonia::core::packet::PacketRef;
use symphonia::core::units::{Duration, Timestamp};

/// Samples in a frame.
pub const FRAME: usize = 1024;
const HEADER: usize = 7;

/// The sound of each whole frame of `file`, without their headers, and how many bytes they are. What comes after, if anything,
/// is not a frame.
fn frames(file: &[u8]) -> (Vec<&[u8]>, usize) {
    let (mut all, mut at) = (vec![], 0);
    while let Some(head) = file.get(at..at + HEADER) {
        // AAC-LC, 16 kHz, one channel, no sum: what a watch of Khairan writes, and nothing else.
        if head[0] != 0xFF || head[1] != 0xF1 || head[2] != 0x60 || head[3] & 0xFC != 0x40 {
            break;
        }
        let size = usize::from(head[3] & 3) << 11 | usize::from(head[4]) << 3 | usize::from(head[5]) >> 5;
        let Some(frame) = file.get(at + HEADER..at + size).filter(|f| !f.is_empty()) else { break };
        all.push(frame);
        at += size;
    }
    (all, at)
}

/// Whether `file` is whole frames and nothing else.
#[must_use]
pub fn is_whole(file: &[u8]) -> bool {
    !file.is_empty() && frames(file).1 == file.len()
}

/// Where each whole frame of `file` ends, in bytes: where it may be cut.
#[must_use]
pub fn ends(file: &[u8]) -> Vec<usize> {
    let mut at = 0;
    let end = |frame: &&[u8]| {
        at += HEADER + frame.len();
        at
    };
    frames(file).0.iter().map(end).collect()
}

/// Reads the files of one stretch of sound.
pub struct Reader(Box<dyn AudioDecoder>);

impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reader")
    }
}

impl Reader {
    /// # Errors
    ///
    /// Fails without a decoder.
    pub fn new() -> anyhow::Result<Reader> {
        let mut params = AudioCodecParameters::new();
        params.for_codec(CODEC_ID_AAC).with_sample_rate(RATE).with_channels(Channels::Positioned(Position::FRONT_LEFT));
        Ok(Reader(symphonia::default::get_codecs().make_audio_decoder(&params, &AudioDecoderOptions::default())?))
    }

    /// The sound of the next file. A frame that cannot be read is as long a silence: what comes after stays at its time.
    pub fn read(&mut self, file: &[u8]) -> Vec<f32> {
        let mut sound = vec![];
        let mut samples = vec![0f32; FRAME];
        for frame in frames(file).0 {
            samples.fill(0.0);
            // A frame made to do harm stops this one only.
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                match self.0.decode_ref(&PacketRef::new(0, Timestamp::ZERO, Duration::new(FRAME as u64), frame)) {
                    Ok(b) if b.samples_interleaved() == FRAME => b.copy_to_slice_interleaved(&mut samples[..]),
                    Ok(_) | Err(_) => {}
                }
            }));
            if read.is_err() {
                samples.fill(0.0);
                self.0.reset();
            }
            sound.extend_from_slice(&samples);
        }
        sound
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten seconds of a sound that rises, as `SoundFrames.swift` writes it: `SKIP` samples come before it.
    const CHIRP: &[u8] = include_bytes!("../../../fixtures/wrist/chirp.aac");
    const SKIP: usize = 2112;

    fn chirp(at: usize) -> f64 {
        let t = at as f64 / f64::from(RATE);
        0.4 * (std::f64::consts::TAU * (200.0 * t + 150.0 * t * t)).sin()
    }

    /// Where the first `n` frames end.
    fn end_of(n: usize) -> usize {
        ends(CHIRP)[n - 1]
    }

    /// The loudest difference with the sound that was made, by tenth of a second.
    fn off(sound: &[f32]) -> Vec<f64> {
        sound
            .chunks(1600)
            .enumerate()
            .map(|(n, part)| part.iter().enumerate().map(|(i, s)| (f64::from(*s) - chirp(n * 1600 + i)).abs()).fold(0.0, f64::max))
            .collect()
    }

    #[test]
    fn pieces_give_the_sound_back_to_the_sample() {
        assert_eq!(frames(CHIRP).0.len(), 159);
        let whole = Reader::new().unwrap().read(CHIRP);
        assert_eq!(whole.len(), 159 * FRAME);
        let sound = &whole[SKIP..SKIP + 160_000];
        // The sound stops short at its end: an encoder rounds that.
        assert!(off(sound).iter().all(|d| *d < 0.1), "{:?}", off(sound));
        // One sample earlier or later is told apart.
        assert!(off(&whole[SKIP + 1..SKIP + 160_000]).iter().any(|d| *d > 0.2));
        let mut reader = Reader::new().unwrap();
        let cut = [end_of(50), end_of(51), end_of(120)];
        let pieces = [&CHIRP[..cut[0]], &CHIRP[cut[0]..cut[1]], &CHIRP[cut[1]..cut[2]], &CHIRP[cut[2]..]];
        assert!(pieces.iter().all(|p| is_whole(p)));
        assert_eq!(pieces.iter().flat_map(|p| reader.read(p)).collect::<Vec<_>>(), whole);
    }

    #[test]
    fn a_frame_that_cannot_be_read_moves_nothing() {
        let mut broken = CHIRP.to_vec();
        let at = end_of(80);
        broken[at + HEADER..end_of(81)].fill(0xFF);
        let sound = Reader::new().unwrap().read(&broken);
        assert_eq!(sound.len(), 159 * FRAME);
        let off = off(&sound[SKIP..SKIP + 160_000]);
        assert!(off[..49].iter().chain(&off[53..]).all(|d| *d < 0.1), "{off:?}");
    }

    #[test]
    fn a_file_cut_in_the_middle_of_a_frame_is_not_whole() {
        assert!(is_whole(CHIRP) && !is_whole(&CHIRP[..CHIRP.len() - 1]) && !is_whole(b"") && !is_whole(b"RIFF"));
        let cut = &CHIRP[..end_of(3) + 9];
        assert_eq!((frames(cut).0.len(), frames(cut).1), (3, end_of(3)));
        let stereo = [&[0xFF, 0xF1, 0x60, 0x80, 1, 0x1F, 0xFC, 0][..], CHIRP].concat();
        assert!(!is_whole(&stereo) && Reader::new().unwrap().read(&stereo).is_empty());
    }
}
