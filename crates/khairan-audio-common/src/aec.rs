//! Annulation d'écho sur le micro (WebRTC AEC3), sur les trois systèmes (macOS : `khairan-aec`) :
//! le son de l'app d'appel (canal « them ») sert de référence, retirée du micro quand le son
//! sort par des haut-parleurs. Trames de 10 ms à 16 kHz.
//!
//! Active seulement quand la sortie par défaut n'est pas un casque : sans écho à retirer, AEC3
//! atténue le micro pendant ses premières secondes de convergence chaque fois que les
//! participants parlent (mesuré : début de phrase perdu). `KHAIRAN_AEC=1` force l'activation,
//! `KHAIRAN_AEC=0` la désactive. Absente en présentiel (rien n'est joué, et le traitement
//! atténuerait les personnes éloignées du micro).

#[cfg(all(feature = "aec", target_os = "linux"))]
mod imp {
    use webrtc_audio_processing::Processor;
    use webrtc_audio_processing::config::{Config, EchoCanceller, HighPassFilter, NoiseSuppression, NoiseSuppressionLevel};

    #[expect(missing_debug_implementations, reason = "wraps a WebRTC processor, which has no Debug")]
    pub struct EchoCanceller3 {
        processor: Processor,
        frame: usize,
        render: Vec<f32>,
        capture: Vec<f32>,
    }

    impl EchoCanceller3 {
        pub fn new() -> Option<Self> {
            let processor = Processor::new(16_000).ok()?;
            processor.set_config(Config {
                echo_canceller: Some(EchoCanceller::default()),
                high_pass_filter: Some(HighPassFilter::default()),
                noise_suppression: Some(NoiseSuppression { level: NoiseSuppressionLevel::Moderate, ..Default::default() }),
                ..Default::default()
            });
            let frame = processor.num_samples_per_frame();
            Some(EchoCanceller3 { processor, frame, render: vec![], capture: vec![] })
        }

        /// Son joué (référence).
        pub fn render(&mut self, samples: &[f32]) {
            self.render.extend_from_slice(samples);
            let mut off = 0;
            while self.render.len() - off >= self.frame {
                let mut f = self.render[off..off + self.frame].to_vec();
                let _ = self.processor.process_render_frame([f.as_mut_slice()]);
                off += self.frame;
            }
            self.render.drain(..off);
        }

        /// Micro : renvoie les échantillons traités (par trames complètes de 10 ms).
        pub fn capture(&mut self, samples: &[f32]) -> Vec<f32> {
            self.capture.extend_from_slice(samples);
            let mut out = Vec::with_capacity(self.capture.len());
            let mut off = 0;
            while self.capture.len() - off >= self.frame {
                let mut f = self.capture[off..off + self.frame].to_vec();
                if self.processor.process_capture_frame([f.as_mut_slice()]).is_err() {
                    f.copy_from_slice(&self.capture[off..off + self.frame]);
                }
                out.extend_from_slice(&f);
                off += self.frame;
            }
            self.capture.drain(..off);
            out
        }

        /// Microphone: what came in and has not come out yet, untouched.
        pub fn waiting(&self) -> &[f32] {
            &self.capture
        }
    }
}

// Windows and macOS: same processing (AEC3, high-pass filter, moderate noise suppression) through
// `sonora`, a pure Rust port of WebRTC's audio processing. The bundled C++ build of
// `webrtc-audio-processing` does not work with MSVC, and would ask for meson on a Mac.
#[cfg(all(feature = "aec", any(windows, target_os = "macos")))]
mod imp {
    use sonora::config::{EchoCanceller, HighPassFilter, NoiseSuppression, NoiseSuppressionLevel};
    use sonora::{AudioProcessing, Config, StreamConfig};

    use crate::in_step::{InStep, Turn};

    const RATE: u32 = 16_000;
    /// The microphone waits this long before the canceller, which only removes a sound it was given first. Windows hands over
    /// what an output plays after the engine mixed it: up to 21 ms after a virtual cable had brought it to the microphone, and
    /// the whole echo stayed. The rest is for threads that are late. An echo is looked for up to half a second away.
    /// On macOS, the call's sound and the microphone each come through a queue emptied every 20 ms, in any order.
    const HELD_BACK: usize = RATE as usize * 60 / 1000;

    #[derive(Debug)]
    pub struct EchoCanceller3 {
        processor: AudioProcessing,
        frame: usize,
        render: Vec<f32>,
        capture: Vec<f32>,
        scratch: Vec<f32>,
        step: InStep,
    }

    impl EchoCanceller3 {
        pub fn new() -> Option<Self> {
            let stream = StreamConfig::new(RATE, 1);
            let processor = AudioProcessing::builder()
                .config(Config {
                    echo_canceller: Some(EchoCanceller::default()),
                    high_pass_filter: Some(HighPassFilter::default()),
                    noise_suppression: Some(NoiseSuppression { level: NoiseSuppressionLevel::Moderate, ..Default::default() }),
                    ..Default::default()
                })
                .capture_config(stream)
                .render_config(stream)
                .build();
            let frame = stream.num_frames();
            Some(EchoCanceller3 {
                processor,
                frame,
                render: vec![],
                capture: vec![0.0; HELD_BACK],
                scratch: vec![0.0; frame],
                step: InStep::default(),
            })
        }

        /// Played sound (reference).
        pub fn render(&mut self, samples: &[f32]) {
            self.render.extend_from_slice(samples);
            let unheard = self.step.played(samples.len());
            self.drop_played(unheard);
        }

        fn drop_played(&mut self, samples: usize) {
            self.render.drain(..samples.min(self.render.len()));
        }

        fn give_what_is_played(&mut self) {
            let mut off = 0;
            while self.render.len() - off >= self.frame {
                let _ = self.processor.process_render_f32(&[&self.render[off..off + self.frame]], &mut [self.scratch.as_mut_slice()]);
                off += self.frame;
            }
            self.render.drain(..off);
        }

        /// Microphone: returns the processed samples (in whole 10 ms frames), `HELD_BACK` late, or more when what is played is.
        pub fn capture(&mut self, samples: &[f32]) -> Vec<f32> {
            self.capture.extend_from_slice(samples);
            match self.step.heard(samples.len()) {
                Turn::Wait => return vec![],
                Turn::Go => {}
                Turn::Silence(length) => drop(self.render.splice(..0, std::iter::repeat_n(0.0, length))),
                Turn::Skip(length) => self.drop_played(length),
            }
            self.give_what_is_played();
            let mut out = Vec::with_capacity(samples.len() + self.frame);
            let mut off = 0;
            while self.capture.len() - off >= HELD_BACK + self.frame {
                let input = &self.capture[off..off + self.frame];
                if self.processor.process_capture_f32(&[input], &mut [self.scratch.as_mut_slice()]).is_ok() {
                    out.extend_from_slice(&self.scratch);
                } else {
                    out.extend_from_slice(input);
                }
                off += self.frame;
            }
            self.capture.drain(..off);
            out
        }

        /// Microphone: what came in and has not come out yet, untouched.
        pub fn waiting(&self) -> &[f32] {
            &self.capture
        }
    }
}

// Without the feature, or on another system (a phone).
#[cfg(not(all(feature = "aec", any(target_os = "linux", windows, target_os = "macos"))))]
mod imp {
    #[derive(Debug)]
    pub struct EchoCanceller3;
    impl EchoCanceller3 {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn render(&mut self, _: &[f32]) {}
        pub fn capture(&mut self, s: &[f32]) -> Vec<f32> {
            s.to_vec()
        }
        pub fn waiting(&self) -> &[f32] {
            &[]
        }
    }
}

pub use imp::EchoCanceller3;

/// Choix forcé par `KHAIRAN_AEC` (ou `STENO_AEC`) (`Some(true)` / `Some(false)`), `None` = automatique.
pub fn forced_by_env() -> Option<bool> {
    match crate::env::var("AEC").as_deref() {
        Some("0") => Some(false),
        Some("1") => Some(true),
        _ => None,
    }
}

/// Faut-il annuler l'écho pour cette sortie par défaut ? Oui sauf casque (ou sortie inconnue).
pub fn wanted(headphones_output: Option<bool>) -> bool {
    forced_by_env().unwrap_or(!headphones_output.unwrap_or(false))
}

#[cfg(all(test, feature = "aec", any(target_os = "linux", windows, target_os = "macos")))]
pub(crate) mod tests {
    use super::EchoCanceller3;
    use std::f32::consts::{PI, TAU};

    /// A made-up voice: syllables whose pitch glides, each with its loudness and its length. Steady sounds would prove nothing:
    /// the noise suppression takes a noise away by itself, and the canceller cannot tell when a note was played.
    fn voice(samples: usize) -> Vec<f32> {
        let mut x: u32 = 1;
        let mut below_a_thousand = || {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 8) % 1_000
        };
        let mut out = vec![];
        while out.len() < samples {
            let length = 1_600 + 3 * below_a_thousand() as usize;
            let mut between = |low: f32, high: f32| low + (high - low) * below_a_thousand() as f32 / 1_000.0;
            let (pitch, glide, loud) = (between(100.0, 220.0), between(-0.3, 0.3), between(0.05, 0.2));
            let mut phase = 0.0;
            out.extend((0..length).map(|i| {
                let along = i as f32 / length as f32;
                phase += TAU * pitch * (1.0 + glide * along) / 16_000.0;
                let harmonics: f32 = (1..20).map(|k| (phase * k as f32).sin() / k as f32).sum();
                loud * harmonics * (PI * along).sin()
            }));
            out.resize(out.len() + 800, 0.0);
        }
        out
    }

    /// What is left of the echo of a voice, in energy, once the canceller has had four seconds to settle. The microphone hears
    /// it at half its strength, `after` samples after the canceller was given it (negative: before).
    fn left_of_an_echo(mut aec: EchoCanceller3, after: isize) -> f64 {
        left_when(after, |played, mic| {
            aec.render(played);
            aec.capture(&mic)
        })
    }

    /// The same, `turn` being given 20 ms of what is played, then of what the microphone hears, and answering what comes out.
    pub(crate) fn left_when(after: isize, turn: impl FnMut(&[f32], Vec<f32>) -> Vec<f32>) -> f64 {
        left_of(&voice(16_000 * 10), after, turn)
    }

    fn left_of(played: &[f32], after: isize, mut turn: impl FnMut(&[f32], Vec<f32>) -> Vec<f32>) -> f64 {
        let heard = |k: usize| k.checked_add_signed(-after).and_then(|k| played.get(k)).map_or(0.0, |s| s * 0.5);
        let energy = |samples: &[f32]| samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>();
        let (mut before, mut left) = (0.0, 0.0);
        for (i, chunk) in played.chunks(320).enumerate() {
            let start = i * 320;
            let mic: Vec<f32> = (start..start + chunk.len()).map(heard).collect();
            let given = energy(&mic);
            let out = turn(chunk, mic);
            if start > 16_000 * 4 {
                before += given;
                left += energy(&out);
            }
        }
        left / before
    }

    #[test]
    fn an_echo_is_removed() {
        // 20 ms after, as from loudspeakers.
        let left = left_of_an_echo(EchoCanceller3::new().unwrap(), 320);
        assert!(left < 0.001, "{left} of it is left");
    }

    /// Windows may hand over what an output plays after the microphone has heard it, and so may the queues of macOS.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn an_echo_that_comes_before_its_sound_is_removed() {
        for ms in [10, 20] {
            let left = left_of_an_echo(EchoCanceller3::new().unwrap(), -16 * ms);
            assert!(left < 0.001, "{ms} ms before: {left} of it is left");
        }
    }

    /// The thread that brings what is played may have to wait for its turn: it then brings it all at once.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn an_echo_whose_sound_came_late_is_removed() {
        for ms in [40, 100, 200] {
            let mut aec = EchoCanceller3::new().unwrap();
            let (mut turns, mut late) = (0, vec![]);
            let left = left_when(320, |played, mic| {
                turns += 1;
                late.extend_from_slice(played);
                if !(300..300 + ms / 20).contains(&turns) {
                    aec.render(&std::mem::take(&mut late));
                }
                aec.capture(&mic)
            });
            assert!(left < 0.0001, "{ms} ms late: {left} of it is left");
        }
    }

    /// An output hands nothing over while no app plays on it.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn an_echo_that_comes_after_a_pause_is_removed() {
        for ms in [100, 200, 1_500] {
            let pause = 16_000 * 6..16_000 * 6 + 16 * ms;
            let mut played = voice(16_000 * 10);
            played[pause.clone()].fill(0.0);
            let mut aec = EchoCanceller3::new().unwrap();
            let mut at = 0;
            let left = left_of(&played, 320, |chunk, mic| {
                if !pause.contains(&at) {
                    aec.render(chunk);
                }
                at += chunk.len();
                aec.capture(&mic)
            });
            assert!(left < 0.0001, "after {ms} ms: {left} of it is left");
        }
    }

    /// The same for the microphone: what is played is not late then.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn an_echo_heard_by_a_microphone_that_is_late_is_removed() {
        for ms in [40, 100, 200] {
            let mut aec = EchoCanceller3::new().unwrap();
            let (mut turns, mut late) = (0, vec![]);
            let left = left_when(320, |played, mic| {
                turns += 1;
                aec.render(played);
                late.extend(mic);
                if (300..300 + ms / 20).contains(&turns) { vec![] } else { aec.capture(&std::mem::take(&mut late)) }
            });
            assert!(left < 0.0001, "{ms} ms late: {left} of it is left");
        }
    }

    /// Nothing may be played for a whole meeting: the microphone waits for it once, for a moment, and loses nothing.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn a_microphone_goes_on_when_nothing_is_played() {
        let mut aec = EchoCanceller3::new().unwrap();
        let ahead = aec.waiting().len();
        let (mut given, mut out) = (0, 0);
        for sound in voice(16_000 * 3).as_chunks::<160>().0 {
            given += sound.len();
            out += aec.capture(sound).len();
            let waits = aec.waiting().len();
            assert_eq!(ahead + given, out + waits);
            assert!(waits <= 16 * if given < 16_000 { 320 } else { 70 }, "{waits} samples wait after {given}");
        }
    }
}
