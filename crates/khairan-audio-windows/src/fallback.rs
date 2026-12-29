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
//! ([`OutputWatch`]). How long that output played also completes the meters, read once a second
//! only: more than what the app's capture delivered is a voice under a chime, hardly anything is a
//! sound that starts.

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
/// As [`SESSION_EVIDENCE`], when nothing more comes: the listening ends, or the app has been quiet
/// for [`QUIET`]. A capture that works would have delivered the sound by then, and a few words
/// before a silence are not lost.
pub const LAST_EVIDENCE: Duration = Duration::from_secs(2);
pub const QUIET: Duration = Duration::from_secs(10);
/// An app's capture and its output's sound do not arrive together: less than this between them says
/// nothing.
pub const LATE: Duration = Duration::from_millis(100);
/// The meters are read once a second, and may fall between two words: the app may have been heard
/// for this long before the first evidence.
pub const BEFORE_EVIDENCE: Duration = Duration::from_secs(5);
/// Sound a capture must have delivered to be trusted. Longer than a chime or the ring of someone
/// slow to answer: Windows hands these over even when it keeps the voice of the calls.
pub const TRUSTED: Duration = Duration::from_secs(60);
/// How much of the output's sound is kept: the evidence is only gathered while somebody speaks, so
/// the switch may come long after the first words.
pub const KEPT: Duration = Duration::from_secs(60);
/// Failures in a row to open an app's own capture before it is given up on: one may be the app that starts.
pub const REFUSED: u32 = 2;
/// The app heard on another output only, before the capture goes there although the app still has a
/// session on the first one.
pub const MOVED_EVIDENCE: Duration = Duration::from_secs(3);

/// What the meters said over one observation period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Observation {
    /// How long the app's capture delivered sound.
    pub captured: Duration,
    /// How long the output the app plays on played something, known while its sound is kept.
    pub played: Option<Duration>,
    /// Loudest peak of the app's audio sessions, `None` when no session belongs to it.
    pub session_peak: Option<f32>,
    /// Loudest peak of the output device the app plays on (or the default one).
    pub device_peak: Option<f32>,
    /// Another program is heard on that output: this may be all that the device plays.
    pub others_heard: bool,
}

impl Observation {
    /// How long the app, heard, played without its capture during these `elapsed`.
    fn missed(&self, elapsed: Duration) -> Duration {
        // Nobody else is heard there: all that the output plays is the app's.
        let beside = self.played.filter(|_| !self.others_heard).map(|played| played.saturating_sub(self.captured));
        match beside {
            Some(beside) if beside <= LATE => Duration::ZERO,
            _ if self.captured.is_zero() => elapsed,
            // Without the output's sound, the capture may hold all that was heard.
            beside => beside.unwrap_or_default(),
        }
    }
}

/// Evidence gathered for one captured app.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SilenceWatch {
    with_session: Duration,
    with_device: Duration,
    /// Time since the first evidence, quiet moments included.
    since: Duration,
    /// How long nothing of the app has been heard nor captured.
    quiet: Duration,
    /// How long the capture delivered sound, evidence or not.
    captured: Duration,
    /// The app has an active audio session.
    playing: bool,
}

impl SilenceWatch {
    /// Adds one observation lasting `elapsed`; true when the capture should fall back to the
    /// output device. A sound captured takes back as much evidence as it lasts, unless a voice was
    /// missed next to it: a capture that works makes up for a meter read too early, a chime does not
    /// hide the voices that are missed.
    pub fn observe(&mut self, elapsed: Duration, o: Observation) -> bool {
        self.playing = o.session_peak.is_some();
        self.captured += o.captured;
        let heard = o.session_peak.is_some_and(|p| p >= HEARD);
        let missed = if heard { o.missed(elapsed) } else { Duration::ZERO };
        if !missed.is_zero() {
            self.with_session += missed;
        } else if !o.captured.is_zero() {
            self.with_session = self.with_session.saturating_sub(o.captured);
            self.with_device = self.with_device.saturating_sub(o.captured);
        } else if o.session_peak.is_none() && o.device_peak.is_some_and(|p| p >= HEARD) {
            self.with_device = if o.others_heard { self.with_device.saturating_sub(elapsed) } else { self.with_device + elapsed };
        }
        // A session of the app that is quiet misses nothing.
        self.quiet = if heard || !o.captured.is_zero() { Duration::ZERO } else { self.quiet + elapsed };
        self.since = if self.evidence().is_zero() { Duration::ZERO } else { self.since + elapsed };
        let enough = if self.quiet >= QUIET { LAST_EVIDENCE } else { SESSION_EVIDENCE };
        self.with_session >= enough || self.with_device >= DEVICE_EVIDENCE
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
        self.missed().filter(|_| self.with_session >= LAST_EVIDENCE)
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

/// An app whose own capture Windows refuses to open: it delivers nothing, and the refusals are evidence too.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RefusedCapture {
    failures: u32,
    pub watch: SilenceWatch,
}

impl RefusedCapture {
    /// It could not be opened, once more.
    pub fn failed(&mut self) {
        self.failures += 1;
    }

    /// As [`SilenceWatch::observe`], but the app need only have been heard once it was refused [`REFUSED`] times.
    pub fn observe(&mut self, elapsed: Duration, o: Observation) -> bool {
        self.watch.observe(elapsed, o) || (self.failures >= REFUSED && self.watch.doubted())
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
    /// The apps' own captures are enough: only the echo canceller hears the output.
    unneeded: bool,
    live: bool,
}

impl<T> Default for KeptOutput<T> {
    fn default() -> Self {
        KeptOutput { buffers: VecDeque::new(), unneeded: false, live: false }
    }
}

impl<T> KeptOutput<T> {
    /// Keeps what comes from now on, or forgets what it holds and keeps nothing more.
    pub fn keep(&mut self, on: bool) {
        self.unneeded = !on;
        if !on {
            self.buffers.clear();
        }
    }

    /// Keeps a buffer when it is to, or gives it back once the output is the capture itself.
    pub fn push(&mut self, at: Instant, buffer: T) -> Option<T> {
        if self.live {
            return Some(buffer);
        }
        if self.unneeded {
            return None;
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
        Observation { captured, played: None, session_peak: session, device_peak: device, others_heard: false }
    }

    /// The app is heard, on an output whose sound is kept and that nobody else uses.
    fn alone(captured: f64, played: f64) -> Observation {
        let played = Some(Duration::from_secs_f64(played));
        Observation { played, ..obs(Duration::from_secs_f64(captured), Some(0.2), Some(0.2)) }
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

    /// Several people join while somebody talks: a chime of 1.05 s every 3 s, wherever the readings of the meters fall.
    #[test]
    fn chimes_one_after_the_other_do_not_hide_the_voice_under_them() {
        for start in (0..30).map(|tenths| f64::from(tenths) / 10.0) {
            let chimes = |from: f64| {
                let heard = |chime: f64| (chime + 1.05).min(from + 1.0) - chime.max(from);
                (0..10).map(|n| heard(start + 3.0 * f64::from(n)).max(0.0)).sum::<f64>()
            };
            let mut w = SilenceWatch::default();
            let after = (0..30).find(|&s| w.observe(TICK, alone(chimes(f64::from(s)), 1.0))).map(|s| s + 1);
            let after = after.unwrap_or_else(|| panic!("the first chime at {start} s: the voice is never heard"));
            assert!(TICK * after < KEPT / 2, "the first chime at {start} s: {after} s");
            assert!(w.missed() >= Some(TICK * after), "the first chime at {start} s: the first words are lost");
        }
    }

    /// The meter hears a sound that starts, and the streams have hardly delivered it yet; or one of them is late.
    #[test]
    fn a_working_capture_gives_no_evidence_when_the_output_is_known() {
        for streams in [[(0.0, 0.05), (0.3, 0.25)], [(0.7, 1.0), (1.3, 1.0)]] {
            let mut w = SilenceWatch::default();
            for _ in 0..600 {
                for (captured, played) in streams {
                    assert!(!w.observe(TICK, alone(captured, played)), "{streams:?}");
                }
                assert_eq!(w.missed(), None, "{streams:?}");
            }
        }
    }

    /// Somebody else is heard on the same output: how long it played says nothing of the app.
    #[test]
    fn the_output_shared_with_another_program_does_not_answer_for_the_app() {
        let shared = |captured: f64| Observation { others_heard: true, ..alone(captured, 1.0) };
        let mut w = SilenceWatch::default();
        for _ in 0..600 {
            assert!(!w.observe(TICK, shared(0.4)), "the app was captured, and music is the rest");
        }
        assert!((0..5).any(|_| w.observe(TICK, shared(0.0))), "the app itself is heard, without its capture");
    }

    /// « Hello? », then everybody waits for the others.
    #[test]
    fn a_few_words_are_enough_once_the_app_has_been_quiet_for_a_while() {
        let quiet = obs(NONE, Some(0.0), Some(0.0));
        let mut w = SilenceWatch::default();
        w.observe(TICK, obs(NONE, Some(0.2), Some(0.2)));
        for _ in 0..3_600 {
            assert!(!w.observe(TICK, quiet), "one reading of a meter proves nothing");
        }
        w.observe(TICK, obs(NONE, Some(0.2), Some(0.2)));
        let waited = (1..60).find(|_| w.observe(TICK, quiet));
        assert_eq!(waited, Some(10), "a capture that works would have delivered them by then");

        // The quiet moment starts again at each word.
        let mut w = SilenceWatch::default();
        for tick in 0..24 {
            let heard = if tick % 8 == 0 { 0.2 } else { 0.0 };
            assert!(!w.observe(TICK, obs(NONE, Some(heard), Some(heard))), "after {tick} s");
        }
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

    /// An old version of Windows, or a security program, refuses to open the app's own capture.
    #[test]
    fn a_refused_capture_is_given_up_on_as_soon_as_the_app_was_heard() {
        let (heard, quiet) = (obs(NONE, Some(0.2), Some(0.2)), obs(NONE, Some(0.0), Some(0.0)));
        let refused = |times: u32| {
            let mut c = RefusedCapture::default();
            (0..times).for_each(|_| c.failed());
            c
        };
        // A few words before the second failure, and nobody speaks when it comes.
        let mut c = refused(1);
        assert!(!c.observe(TICK, heard), "it may be the app that starts");
        assert!(!c.observe(TICK, quiet));
        c.failed();
        assert!(c.observe(TICK, quiet));
        assert_eq!(c.watch.missed(), Some(TICK * 3 + BEFORE_EVIDENCE), "these words are not lost");

        let mut c = refused(2);
        for _ in 0..600 {
            assert!(!c.observe(TICK, quiet), "nobody speaks: nothing is lost yet");
        }
        assert!(c.observe(TICK, heard));
        assert_eq!(c.watch.missed(), Some(TICK + BEFORE_EVIDENCE), "nor are the first ones here");

        // No session can be tied to the app: what is heard may be another program's.
        let mut c = refused(2);
        let waited = (1..60).find(|_| c.observe(TICK, obs(NONE, None, Some(0.3))));
        assert_eq!(waited, Some(20), "as for a silent capture");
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
    fn an_output_that_only_the_echo_canceller_needs_is_not_kept() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut kept = KeptOutput::default();
        kept.push(at(0), 0);
        kept.keep(false);
        assert_eq!(kept.push(at(1), 1), None);
        assert!(kept.buffers.is_empty(), "forgotten at once");
        // A second app opens its sound.
        kept.keep(true);
        kept.push(at(2), 2);
        assert_eq!(kept.go_live(at(2), KEPT), [2]);
        kept.keep(false);
        assert_eq!(kept.push(at(3), 3), Some(3), "the capture itself stays it");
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
