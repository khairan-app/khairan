//! Core calls asked for from the main thread (menu bar menu, window events). The core has one
//! database connection: while a backup or a bulk deletion holds it, a read on the main thread
//! freezes every window, the menu and the shortcuts. Such work is queued here instead, and comes
//! back with `run_on_main_thread` for the window work that needs it.

use std::sync::LazyLock;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

type Job = Box<dyn FnOnce() + Send>;

/// Jobs run one at a time, in the order they were given, and never on the thread that gives them.
pub(crate) struct Queue(LazyLock<UnboundedSender<Job>>);

impl Queue {
    pub(crate) const fn new() -> Self {
        Self(LazyLock::new(|| {
            let (tx, mut rx) = unbounded_channel::<Job>();
            tauri::async_runtime::spawn(async move {
                while let Some(job) = rx.recv().await {
                    // Blocking pool, inside the runtime (the core may spawn tasks). One at a time.
                    if let Err(e) = tauri::async_runtime::spawn_blocking(job).await {
                        tracing::warn!("background action failed: {e}");
                    }
                }
            });
            tx
        }))
    }

    pub(crate) fn add(&self, job: impl FnOnce() + Send + 'static) {
        if self.0.send(Box::new(job)).is_err() {
            tracing::warn!("background action dropped: the queue is closed");
        }
    }
}

static CORE: Queue = Queue::new();

/// Runs `job` off the main thread, after the jobs queued before it: two clicks on a check item
/// reach the core in the order they were made.
pub(crate) fn queue(job: impl FnOnce() + Send + 'static) {
    CORE.add(job);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    /// The caller does not wait, the jobs run in order, and one that panics does not stop the
    /// next ones.
    #[test]
    fn jobs_run_in_order_without_blocking_the_caller() {
        let (release, held) = channel::<()>();
        let (done, ran) = channel();
        let first = done.clone();
        // Stands for a database held by a long operation.
        queue(move || {
            held.recv_timeout(Duration::from_secs(10)).unwrap();
            first.send(1).unwrap();
        });
        queue(|| panic!("synthetic failure"));
        queue(move || done.send(2).unwrap());
        assert!(ran.try_recv().is_err(), "queued, not run on the caller's thread");
        release.send(()).unwrap();
        let wait = || ran.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!((wait(), wait()), (1, 2));
    }

    #[test]
    fn a_queue_that_waits_does_not_hold_another() {
        static WAITS: Queue = Queue::new();
        static GOES_ON: Queue = Queue::new();
        let (release, held) = channel::<()>();
        let (done, ran) = channel();
        WAITS.add(move || held.recv_timeout(Duration::from_secs(10)).unwrap());
        GOES_ON.add(move || done.send(()).unwrap());
        ran.recv_timeout(Duration::from_secs(5)).unwrap();
        release.send(()).unwrap();
    }
}
