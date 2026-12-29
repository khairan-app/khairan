//! Time limits that a sleep of the computer does not use up: what they limit stopped with it, and is not to be given up on as
//! soon as it wakes up. The clock of tokio's own ones goes on during a sleep on Windows.

use khairan_protocol::clock;
use std::future::Future;
use std::time::{Duration, Instant};

/// Returns at `end`, a time of [`clock::now`].
pub(crate) async fn until(end: Instant) {
    loop {
        let left = end.saturating_duration_since(clock::now());
        if left.is_zero() {
            return;
        }
        // A sleep of the computer cuts it short.
        tokio::time::sleep(left).await;
    }
}

/// What `f` answers, or `None` if it takes longer than `limit`.
pub(crate) async fn within<F: Future>(limit: Duration, f: F) -> Option<F::Output> {
    let end = clock::now() + limit;
    tokio::select! {
        biased;
        out = f => Some(out),
        () = until(end) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tokio's clock, paused, jumps to the end of each wait, as Windows' does during a sleep.
    #[tokio::test(start_paused = true)]
    async fn a_sleep_does_not_use_a_limit_up() {
        let start = clock::now();
        until(start + Duration::from_millis(50)).await;
        assert!(clock::now() - start >= Duration::from_millis(50));
    }

    #[tokio::test]
    async fn an_answer_in_time_is_given() {
        let (short, long) = (Duration::from_millis(10), Duration::from_secs(60));
        assert_eq!(within(long, async { 3 }).await, Some(3));
        assert_eq!(within(short, tokio::time::sleep(long)).await, None);
        assert_eq!(within(Duration::ZERO, tokio::time::sleep(long)).await, None);
    }
}
