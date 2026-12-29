//! The clock that stops while the computer sleeps. A meeting is measured with it (`t0`, `t1`, the recordings), and so is the
//! time given to what stops with the computer (an agent that answers).
//!
//! `Instant` is that clock, but on Windows, where it goes on during a sleep (`QueryPerformanceCounter`). The one that leaves
//! a sleep out (`QueryUnbiasedInterruptTime`) is not said to do so on the laptops whose sleep only suspends the programs
//! (« Modern Standby »). What every sleep has in common is that nothing runs: there, a thread looks at the clock every second,
//! and a much longer hole between two looks is a sleep, which is left out.

#[cfg(windows)]
use std::sync::{LazyLock, Mutex, PoisonError};
#[cfg(any(windows, test))]
use std::time::Duration;
use std::time::Instant;

/// Now. Only to be compared with what this clock said, never with `Instant::now()`.
#[cfg(not(windows))]
pub fn now() -> Instant {
    Instant::now()
}

/// Now. Only to be compared with what this clock said, never with `Instant::now()`.
#[cfg(windows)]
pub fn now() -> Instant {
    static LOOKS: Mutex<Option<Looks>> = Mutex::new(None);
    fn look() -> Instant {
        let mut looks = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
        // Read under the lock: the looks of the threads follow one another.
        let now = Instant::now();
        looks.get_or_insert(Looks { last: now, slept: Duration::ZERO }).at(now)
    }
    static WATCHED: LazyLock<bool> = LazyLock::new(|| {
        let watch = || loop {
            std::thread::sleep(Duration::from_secs(1));
            look();
        };
        std::thread::Builder::new().name("khairan.clock".into()).spawn(watch).is_ok()
    });
    // Unwatched, a quiet moment would pass for a sleep.
    if *WATCHED { look() } else { Instant::now() }
}

/// Nobody looked at the clock for so long: the computer slept.
#[cfg(any(windows, test))]
const SLEPT: Duration = Duration::from_secs(10);

/// The looks at the clock so far.
#[cfg(any(windows, test))]
struct Looks {
    last: Instant,
    /// How long the computer slept in all.
    slept: Duration,
}

#[cfg(any(windows, test))]
impl Looks {
    fn at(&mut self, now: Instant) -> Instant {
        let unseen = now.saturating_duration_since(self.last);
        if unseen >= SLEPT {
            self.slept += unseen;
        }
        self.last = now;
        now - self.slept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_slept_is_left_out() {
        let start = Instant::now();
        let mut looks = Looks { last: start, slept: Duration::ZERO };
        // Seconds on this clock at so many seconds of `Instant`.
        let mut at = |seconds: u64| looks.at(start + Duration::from_secs(seconds)).duration_since(start).as_secs();
        assert_eq!([at(0), at(1), at(2)], [0, 1, 2]);
        assert_eq!(at(9), 9, "a busy computer looks at it late");
        // The lid closed for the night.
        assert_eq!([at(36_009), at(36_010), at(36_012)], [9, 10, 12]);
        // For a minute, twice in a row: some laptops wake up now and then.
        assert_eq!([at(36_072), at(36_132), at(36_133)], [12, 12, 13]);
    }

    #[test]
    fn it_never_goes_back() {
        let first = now();
        assert!(now() >= first);
    }
}
