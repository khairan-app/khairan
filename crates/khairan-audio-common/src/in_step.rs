//! Keeps what is played and what the microphone hears side by side for the echo canceller, when two threads bring them
//! (Windows, macOS). The canceller pairs the two sounds as they come: 30 ms of what is played that come too late once, or a pause that
//! an output does not hand over, and the echo is back for seconds, until it has found again how far apart they are. So the
//! microphone waits for a sound that is late, and a pause is told as silence.
//!
//! Counted in samples at 16 kHz, never in time: a thread that is late brings all of its samples at once.

/// Two threads are never quite even: up to 20 ms may be missing without the microphone waiting.
const UNEVEN: isize = 320;
/// The microphone waits 250 ms at most. A late thread has brought its sound by then, since WASAPI keeps 200 ms of it: past that,
/// nothing is played, and an output that plays nothing hands nothing over. The same goes for a microphone that was unplugged.
const PATIENCE: isize = 4_000;
/// What is missing as a rule is learned over the last five seconds: the clocks of a microphone and of an output differ a little.
const LEARNED_OVER: isize = 80_000;

#[derive(Debug, Default)]
pub(crate) struct InStep {
    /// Whether both sounds come: not yet at first, and no longer once one of them has stopped.
    both: bool,
    /// Samples of the microphone less those of what is played: now, then as a rule (in thousandths) and over how many samples
    /// that was learned.
    ahead: isize,
    usual: isize,
    learned_over: isize,
    /// Samples of the microphone since something played came.
    alone: isize,
    /// Samples of the microphone since something played came again, without making up for what is missing.
    again: isize,
}

/// What to do with a buffer of the microphone.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// Process it.
    Go,
    /// Keep it: what is played is late.
    Wait,
    /// Process it, once told that nothing was played for so many samples before what came since the last turn.
    Silence(usize),
    /// Process it, once so many samples of what was played are dropped, the oldest first: silence was told in their place, or no
    /// microphone heard them.
    Skip(usize),
}

impl InStep {
    fn missing(&self) -> isize {
        self.ahead - self.usual / 1_000
    }

    /// So many samples of what is played came. Answers how many to drop, the oldest first: no microphone is there to hear them.
    #[must_use]
    pub(crate) fn played(&mut self, samples: usize) -> usize {
        self.ahead -= samples.cast_signed();
        self.alone = 0;
        let unheard = (-self.missing() - PATIENCE).max(0);
        self.both &= unheard == 0;
        self.ahead += unheard;
        unheard.unsigned_abs()
    }

    /// So many samples of the microphone came.
    pub(crate) fn heard(&mut self, samples: usize) -> Turn {
        let samples = samples.cast_signed();
        self.ahead += samples;
        self.alone += samples;
        let missing = self.missing();
        let nothing_played = self.alone >= PATIENCE;
        if std::mem::replace(&mut self.both, !nothing_played) && !nothing_played {
            let both_came = self.alone == samples;
            if missing <= UNEVEN {
                if both_came {
                    self.learned_over = (self.learned_over + samples).min(LEARNED_OVER);
                    self.usual += (self.ahead * 1_000 - self.usual) * samples / self.learned_over.max(1);
                }
                self.again = 0;
                return Turn::Go;
            }
            if both_came {
                self.again += samples;
            }
            // A late sound may come in several pieces.
            if self.again <= UNEVEN {
                return Turn::Wait;
            }
        }
        self.again = 0;
        self.ahead -= missing;
        match missing {
            0 => Turn::Go,
            1.. => Turn::Silence(missing.unsigned_abs()),
            _ => Turn::Skip(missing.unsigned_abs()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{InStep, Turn};

    const PACKET: usize = 160;

    fn play(step: &mut InStep, packets: usize) {
        assert_eq!(step.played(packets * PACKET), 0);
    }

    /// Two seconds of both sounds, packet by packet.
    fn in_step() -> InStep {
        let mut step = InStep::default();
        for _ in 0..200 {
            play(&mut step, 1);
            assert_eq!(step.heard(PACKET), Turn::Go);
        }
        step
    }

    /// What is answered to `packets` of the microphone that come alone, the same answers in a row said once.
    fn alone(step: &mut InStep, packets: usize) -> Vec<(usize, Turn)> {
        let mut answers: Vec<(usize, Turn)> = vec![];
        for _ in 0..packets {
            let turn = step.heard(PACKET);
            match answers.last_mut() {
                Some((times, last)) if *last == turn => *times += 1,
                _ => answers.push((1, turn)),
            }
        }
        answers
    }

    #[test]
    fn the_microphone_waits_for_a_sound_that_is_late() {
        let mut step = in_step();
        assert_eq!(alone(&mut step, 20), [(2, Turn::Go), (18, Turn::Wait)]);
        // All at once, or in pieces.
        play(&mut step, 15);
        assert_eq!(step.heard(PACKET), Turn::Wait);
        play(&mut step, 6);
        assert_eq!(step.heard(PACKET), Turn::Go);
    }

    #[test]
    fn a_short_pause_is_told_as_silence_before_the_sound_that_ends_it() {
        let mut step = in_step();
        assert_eq!(alone(&mut step, 10), [(2, Turn::Go), (8, Turn::Wait)]);
        for turn in [Turn::Wait, Turn::Wait, Turn::Silence(10 * PACKET), Turn::Go] {
            play(&mut step, 1);
            assert_eq!(step.heard(PACKET), turn);
        }
    }

    #[test]
    fn the_microphone_goes_on_through_a_long_pause() {
        let mut step = in_step();
        let waited = [(2, Turn::Go), (21, Turn::Wait), (1, Turn::Silence(24 * PACKET)), (76, Turn::Silence(PACKET))];
        assert_eq!(alone(&mut step, 100), waited);
        // The sound that ends it is late: its beginning was told as silence.
        play(&mut step, 7);
        assert_eq!(step.heard(PACKET), Turn::Skip(6 * PACKET));
        play(&mut step, 1);
        assert_eq!(step.heard(PACKET), Turn::Go);
    }

    #[test]
    fn a_microphone_that_is_late_waits_for_nothing() {
        let mut step = in_step();
        play(&mut step, 20);
        assert_eq!(alone(&mut step, 20), [(20, Turn::Go)]);
    }

    /// Unplugged for a minute, or opened a minute after the output: only what is played from then on serves.
    #[test]
    fn what_no_microphone_heard_is_dropped() {
        for mut step in [InStep::default(), in_step()] {
            let dropped: usize = (0..6_000).map(|_| step.played(PACKET)).sum();
            assert_eq!(dropped, 5_975 * PACKET);
            assert_eq!(step.heard(PACKET), Turn::Skip(24 * PACKET));
            play(&mut step, 1);
            assert_eq!(step.heard(PACKET), Turn::Go);
        }
    }

    /// An hour of a call, the output's clock being slower by 100 millionths: 360 ms at the end.
    #[test]
    fn two_clocks_that_differ_make_nothing_late() {
        let mut step = in_step();
        for packet in 1..=360_000 {
            assert_eq!(step.played(if packet % 100 == 0 { PACKET - 2 } else { PACKET }), 0);
            assert_eq!(step.heard(PACKET), Turn::Go, "after {packet} packets");
        }
    }
}
