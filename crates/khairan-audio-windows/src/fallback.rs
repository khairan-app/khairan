//! When to give up on per-app capture for the whole output device, without losing what was said
//! before.
//!
//! Process loopback delivers only silence for the streams that Windows files under
//! « Communications », among them the voice of a call in the new Teams desktop app
//! (microsoft/Windows-classic-samples#414; `docs/spikes.md` S6). Silence alone proves nothing
//! (nobody speaks), so the capture is compared with what Windows' own meters say the app plays:
//! its audio sessions' peak meters, or, when no session can be tied to the app, the output
//! device's meter, over a longer time since that one also counts every other app. Once the
//! capture stayed silent while the app was heard for long enough, the session switches to the
//! output device (`KHAIRAN_TAP_MODE=global` from the start) and says so (`output_captured`).
//!
//! The evidence takes a few seconds of voice. So the output's sound is kept in memory next to the
//! apps' own captures until these are trusted ([`KeptOutput`]): the switch hands over what the
//! app's capture missed, and the rest is forgotten. Then the capture goes where the app plays
//! ([`OutputWatch`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use khairan_audio_common::levels::DIGITAL_SILENCE;

/// Peak (linear, 0 to 1) from which a meter counts as playing sound: about −40 dBFS.
pub const HEARD: f32 = 0.01;
/// Peak below which the captured sound counts as silence.
pub const SILENT: f32 = DIGITAL_SILENCE;
/// Silent capture while the app's own sessions play, before falling back.
pub const SESSION_EVIDENCE: Duration = Duration::from_secs(5);
/// Silent capture while only the output device plays (no session tied to the app), before
/// falling back: longer, since another app (music, a video) may be what is heard.
pub const DEVICE_EVIDENCE: Duration = Duration::from_secs(20);
/// As [`SESSION_EVIDENCE`], when the listening ends before the switch: nothing else is lost by
/// then, and a short call is not left empty.
pub const STOP_EVIDENCE: Duration = Duration::from_secs(2);
/// The meters are read once a second, and may fall between two words: the app may have been heard
/// for this long before the first evidence.
pub const BEFORE_EVIDENCE: Duration = Duration::from_secs(5);
/// Sound a capture must have delivered to be trusted. Longer than a chime or the ring of someone
/// slow to answer: Windows hands these over even when it keeps the voice of the calls.
pub const TRUSTED: Duration = Duration::from_secs(60);
/// How much of the output's sound is kept: the evidence is only gathered while somebody speaks, so
/// the switch may come long after the first words.
pub const KEPT: Duration = Duration::from_secs(60);
/// The app heard on another output only, before the capture goes there although the app still has a
/// session on the first one.
pub const MOVED_EVIDENCE: Duration = Duration::from_secs(3);

/// What the meters said over one observation period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Observation {
    /// How long the app's capture delivered sound.
    pub captured: Duration,
    /// Loudest peak of the app's audio sessions, `None` when no session belongs to it.
    pub session_peak: Option<f32>,
    /// Loudest peak of the output device the app plays on (or the default one).
    pub device_peak: Option<f32>,
    /// Another program is heard on that output: this may be all that the device plays.
    pub others_heard: bool,
}

/// Evidence gathered for one captured app.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SilenceWatch {
    with_session: Duration,
    with_device: Duration,
    /// Time since the first evidence, quiet moments included.
    since: Duration,
    /// How long the capture delivered sound, evidence or not.
    captured: Duration,
    /// The app has an active audio session.
    playing: bool,
}

impl SilenceWatch {
    /// Adds one observation lasting `elapsed`; true when the capture should fall back to the
    /// output device. A sound captured takes back as much evidence as it lasts: a capture that works
    /// makes up for a meter read too early, a chime does not hide the voices that are missed.
    pub fn observe(&mut self, elapsed: Duration, o: Observation) -> bool {
        self.playing = o.session_peak.is_some();
        if !o.captured.is_zero() {
            self.captured += o.captured;
            self.with_session = self.with_session.saturating_sub(o.captured);
            self.with_device = self.with_device.saturating_sub(o.captured);
        } else {
            match o.session_peak {
                Some(peak) if peak >= HEARD => self.with_session += elapsed,
                // The app has a session, and it is quiet: nothing is missed.
                Some(_) => {}
                None if o.device_peak.is_some_and(|p| p >= HEARD) => {
                    self.with_device = if o.others_heard { self.with_device.saturating_sub(elapsed) } else { self.with_device + elapsed };
                }
                None => {}
            }
        }
        self.since = if self.evidence().is_zero() { Duration::ZERO } else { self.since + elapsed };
        self.with_session >= SESSION_EVIDENCE || self.with_device >= DEVICE_EVIDENCE
    }

    fn evidence(&self) -> Duration {
        self.with_session + self.with_device
    }

    /// How long ago the app may have started to be heard without its capture, if it was.
    pub fn missed(&self) -> Option<Duration> {
        (!self.since.is_zero()).then(|| self.since + BEFORE_EVIDENCE)
    }

    /// The same when the listening ends now, with less evidence.
    pub fn missed_at_stop(&self) -> Option<Duration> {
        self.missed().filter(|_| self.with_session >= STOP_EVIDENCE)
    }

    /// The app itself was heard without its capture: what this one delivers may be a chime over the
    /// voices that it misses.
    pub fn doubted(&self) -> bool {
        !self.with_session.is_zero()
    }

    /// The capture delivered enough sound, and misses nothing: Windows does hand over what this
    /// app plays.
    pub fn trusted(&self) -> bool {
        self.captured >= TRUSTED && self.evidence().is_zero()
    }
}

/// Is the output's sound to be kept next to the apps' own captures? Until every app that plays has
/// a trusted one, and while none plays: the next to open its sound may be one that Windows keeps.
pub fn output_needed<'a>(watches: impl IntoIterator<Item = &'a SilenceWatch>) -> bool {
    let mut playing = watches.into_iter().filter(|w| w.playing).peekable();
    playing.peek().is_none() || playing.any(|w| !w.trusted())
}

/// The last [`KEPT`] of what an output plays, each buffer with the moment it arrived.
#[derive(Debug)]
pub struct KeptOutput<T> {
    buffers: VecDeque<(Instant, T)>,
    live: bool,
}

impl<T> Default for KeptOutput<T> {
    fn default() -> Self {
        KeptOutput { buffers: VecDeque::new(), live: false }
    }
}

impl<T> KeptOutput<T> {
    /// Keeps a buffer, or gives it back once the output is the capture itself.
    pub fn push(&mut self, at: Instant, buffer: T) -> Option<T> {
        if self.live {
            return Some(buffer);
        }
        while self.buffers.front().is_some_and(|(t, _)| at.saturating_duration_since(*t) > KEPT) {
            self.buffers.pop_front();
        }
        self.buffers.push_back((at, buffer));
        None
    }

    /// The output becomes the capture itself: hands over what it played in the last `missed`.
    pub fn go_live(&mut self, now: Instant, missed: Duration) -> Vec<T> {
        self.live = true;
        let kept = std::mem::take(&mut self.buffers);
        kept.into_iter().filter(|(at, _)| now.saturating_duration_since(*at) <= missed).map(|(_, b)| b).collect()
    }
}

/// Which output to capture once the app's sound is taken from one: the app may move to another (a
/// headset plugged in during the call).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OutputWatch {
    elsewhere: Duration,
}

impl OutputWatch {
    /// Adds one observation lasting `elapsed` of the app's active sessions (their output and
    /// peak); the output to capture instead of `current`, if the app moved.
    pub fn observe<'a>(&mut self, elapsed: Duration, current: &str, sessions: &[(&'a str, f32)]) -> Option<&'a str> {
        let here = sessions.iter().filter(|s| s.0 == current).map(|s| s.1).reduce(f32::max);
        let (there, peak) = sessions.iter().filter(|s| s.0 != current).max_by(|a, b| a.1.total_cmp(&b.1)).copied()?;
        match here {
            None => {}
            Some(here) if here >= HEARD => {
                self.elsewhere = Duration::ZERO;
                return None;
            }
            Some(_) => {
                if peak >= HEARD {
                    self.elsewhere += elapsed;
                }
                if self.elsewhere < MOVED_EVIDENCE {
                    return None;
                }
            }
        }
        self.elsewhere = Duration::ZERO;
        Some(there)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_secs(1);
    /// Nothing captured over one period.
    const NONE: Duration = Duration::ZERO;

    fn obs(captured: Duration, session: Option<f32>, device: Option<f32>) -> Observation {
        Observation { captured, session_peak: session, device_peak: device, others_heard: false }
    }

    #[test]
    fn a_working_capture_never_falls_back() {
        let mut w = SilenceWatch::default();
        for _ in 0..600 {
            assert!(!w.observe(TICK, obs(TICK, Some(0.3), Some(0.3))));
        }
    }

    #[test]
    fn silence_while_the_app_plays_falls_back_after_a_few_seconds() {
        let mut w = SilenceWatch::default();
        for _ in 0..4 {
            assert!(!w.observe(TICK, obs(NONE, Some(0.2), Some(0.2))));
        }
        // A quiet moment of the call neither counts nor clears the evidence.
        assert!(!w.observe(TICK, obs(NONE, Some(0.001), Some(0.001))));
        assert!(w.observe(TICK, obs(NONE, Some(0.2), Some(0.2))));
    }

    /// Somebody joins while others talk: Windows hands over the chime, and still not the voices.
    #[test]
    fn a_captured_sound_makes_up_for_its_own_length_only() {
        let mut w = SilenceWatch::default();
        for _ in 0..2 {
            w.observe(TICK, obs(NONE, Some(0.2), None));
        }
        // A chime of 1.2 s, over three readings of the meters.
        for captured in [0.1, 1.0, 0.1] {
            assert!(!w.observe(TICK, obs(Duration::from_secs_f64(captured), Some(0.2), None)));
        }
        assert_eq!(w.missed(), Some(TICK * 5 + BEFORE_EVIDENCE), "what was said before the chime is missed too");
        let voices = (1..).take_while(|_| !w.observe(TICK, obs(NONE, Some(0.2), None))).count();
        assert_eq!(voices, 4, "0.8 s of evidence was left");
    }

    #[test]
    fn a_capture_is_doubted_while_the_app_was_heard_without_it() {
        let mut w = SilenceWatch::default();
        w.observe(TICK, obs(NONE, Some(0.0), Some(0.3)));
        assert!(!w.doubted(), "the app plays nothing");
        w.observe(TICK, obs(NONE, Some(0.2), Some(0.3)));
        assert!(w.doubted());
        w.observe(TICK, obs(NONE, Some(0.0), Some(0.0)));
        assert!(w.doubted(), "a quiet moment does not say that the capture works");
        w.observe(TICK, obs(TICK, Some(0.2), Some(0.3)));
        assert!(!w.doubted(), "it does, and the meter was read too early");
        // Only the output is heard: it may be another app, and the sentences do not wait for that long.
        w.observe(TICK, obs(NONE, None, Some(0.3)));
        assert!(!w.doubted());
    }

    /// Slack is open and plays nothing, while the call is in another app, or music plays.
    #[test]
    fn a_silent_app_does_not_answer_for_what_another_program_plays() {
        let another = Observation { others_heard: true, ..obs(NONE, None, Some(0.3)) };
        let mut w = SilenceWatch::default();
        // The meters are not all read at the same moment: now and then the output is heard first.
        for tick in 0..3_600 {
            let o = if tick % 10 == 0 { Observation { others_heard: false, ..another } } else { another };
            assert!(!w.observe(TICK, o), "after {tick} s");
        }
        // Nobody else is heard any more: what the output plays may be the app's.
        assert!((0..20).any(|_| w.observe(TICK, obs(NONE, None, Some(0.3)))));
    }

    /// The meter is read at one moment, and may be ahead of the capture.
    #[test]
    fn a_working_capture_makes_up_for_what_the_meter_says_too_early() {
        let mut w = SilenceWatch::default();
        for _ in 0..600 {
            assert!(!w.observe(TICK, obs(NONE, Some(0.2), None)));
            assert!(!w.observe(TICK, obs(TICK, Some(0.2), None)));
        }
        assert_eq!(w.missed(), None);
    }

    #[test]
    fn what_was_missed_starts_before_the_first_evidence_and_counts_the_quiet_moments() {
        let mut w = SilenceWatch::default();
        for _ in 0..30 {
            w.observe(TICK, obs(NONE, Some(0.0), Some(0.0)));
        }
        assert_eq!(w.missed(), None, "nothing was heard");
        for peak in [0.2, 0.0, 0.0, 0.2] {
            w.observe(TICK, obs(NONE, Some(peak), Some(peak)));
        }
        assert_eq!(w.missed(), Some(TICK * 4 + BEFORE_EVIDENCE));
        for _ in 0..2 {
            w.observe(TICK, obs(TICK, Some(0.3), Some(0.3)));
        }
        assert_eq!(w.missed(), None, "the capture works after all");
    }

    #[test]
    fn a_listening_stopped_early_needs_less_evidence_but_never_the_output_alone() {
        let mut w = SilenceWatch::default();
        w.observe(TICK, obs(NONE, Some(0.2), Some(0.2)));
        assert_eq!(w.missed_at_stop(), None, "the meter may have caught the start of a word");
        w.observe(TICK, obs(NONE, Some(0.2), Some(0.2)));
        assert_eq!(w.missed_at_stop(), Some(TICK * 2 + BEFORE_EVIDENCE));
        let mut w = SilenceWatch::default();
        for _ in 0..15 {
            w.observe(TICK, obs(NONE, None, Some(0.3)));
        }
        assert_eq!(w.missed_at_stop(), None, "another app may be what is heard");
    }

    /// Windows hands over the sounds of Teams itself (a chime, the ring of someone slow to answer) and keeps its calls.
    #[test]
    fn a_chime_or_a_long_ring_does_not_make_a_capture_trusted() {
        let mut w = SilenceWatch::default();
        for _ in 0..3 {
            w.observe(TICK, obs(TICK, Some(0.2), Some(0.2)));
        }
        assert!(!w.trusted());
        for _ in 0..4 {
            w.observe(TICK, obs(NONE, Some(0.2), Some(0.2)));
        }
        assert!(!w.trusted());
        for _ in 0..40 {
            w.observe(TICK, obs(TICK, Some(0.2), Some(0.2)));
        }
        assert!(!w.trusted(), "it rings for long: the first words of who answers are still to come");
        for _ in 0..17 {
            w.observe(TICK, obs(TICK, Some(0.2), Some(0.2)));
        }
        assert!(w.trusted(), "a minute of sound in all");
        w.observe(TICK, obs(NONE, Some(0.2), Some(0.2)));
        assert!(!w.trusted(), "it misses something after all");
    }

    #[test]
    fn the_output_is_kept_until_every_app_that_plays_is_trusted() {
        let watch = |captured: u32, session: Option<f32>| {
            let mut w = SilenceWatch::default();
            for _ in 0..captured {
                w.observe(TICK, obs(TICK, session, None));
            }
            w.observe(TICK, obs(NONE, session.map(|_| 0.0), None));
            w
        };
        let (idle, trusted, new) = (watch(0, None), watch(60, Some(0.2)), watch(0, Some(0.0)));
        assert!(output_needed([&idle]), "the call has not started");
        assert!(output_needed([&idle, &new]));
        assert!(output_needed([&trusted, &new]), "a second app opens its sound");
        assert!(!output_needed([&trusted, &idle]), "an app that plays nothing asks for nothing");
        assert!(output_needed([&watch(60, None)]), "the trusted app has ended its call: the next one may be another's");
    }

    #[test]
    fn a_minute_of_the_output_is_kept_then_handed_over_from_the_moment_asked() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut kept = KeptOutput::default();
        for s in 0..=90 {
            assert_eq!(kept.push(at(s), s), None);
        }
        assert_eq!(kept.buffers.front().map(|b| b.1), Some(30));
        assert_eq!(kept.go_live(at(90), Duration::from_secs(3)), [87, 88, 89, 90]);
        assert_eq!(kept.push(at(91), 91), Some(91), "from then on it is the capture itself");
        assert!(kept.go_live(at(92), KEPT).is_empty(), "handed over once");
    }

    #[test]
    fn the_capture_follows_the_app_to_another_output() {
        const HERE: &str = "speakers";
        const THERE: &str = "headset";
        let mut w = OutputWatch::default();
        for _ in 0..600 {
            assert_eq!(w.observe(TICK, HERE, &[(HERE, 0.2)]), None);
            assert_eq!(w.observe(TICK, HERE, &[]), None, "between two calls");
        }
        // Only on the headset now: at once, even in a quiet moment.
        assert_eq!(w.observe(TICK, HERE, &[(THERE, 0.0)]), Some(THERE));

        // A session left open on the old output, where nothing is heard any more.
        let both = |here: f32, there: f32| [(HERE, here), (THERE, there)];
        assert_eq!(w.observe(TICK, HERE, &both(0.0, 0.2)), None);
        assert_eq!(w.observe(TICK, HERE, &both(0.0, 0.0)), None, "a quiet moment neither counts nor clears");
        assert_eq!(w.observe(TICK, HERE, &both(0.0, 0.2)), None);
        assert_eq!(w.observe(TICK, HERE, &both(0.0, 0.2)), Some(THERE));

        // It rings on both outputs, the call is still on the first.
        for _ in 0..60 {
            assert_eq!(w.observe(TICK, HERE, &both(0.0, 0.2)), None);
            assert_eq!(w.observe(TICK, HERE, &both(0.0, 0.2)), None);
            assert_eq!(w.observe(TICK, HERE, &both(0.1, 0.2)), None);
        }
    }

    #[test]
    fn silence_with_nothing_playing_is_just_a_quiet_call() {
        let mut w = SilenceWatch::default();
        for _ in 0..3_600 {
            assert!(!w.observe(TICK, obs(NONE, Some(0.0), Some(0.0))));
            assert!(!w.observe(TICK, obs(NONE, None, None)));
        }
    }

    #[test]
    fn without_a_session_of_the_app_the_device_meter_needs_longer() {
        let mut w = SilenceWatch::default();
        for _ in 0..19 {
            assert!(!w.observe(TICK, obs(NONE, None, Some(0.3))));
        }
        assert!(w.observe(TICK, obs(NONE, None, Some(0.3))));
        // The app's own quiet session wins over a loud device (another app plays).
        let mut w = SilenceWatch::default();
        for _ in 0..60 {
            assert!(!w.observe(TICK, obs(NONE, Some(0.0), Some(0.3))));
        }
    }
}
