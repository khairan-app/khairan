//! When the sync does something: a little after something was written here, when a device is to be gone
//! to, when something changed (a command, the group, the end of an exchange), and every few seconds for
//! what nothing tells.

use super::Service;
use super::passes::Pass;
use crate::core::Inner;
use crate::events::CoreEvent;
use khairan_protocol::clock;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};
use tokio::sync::broadcast::error::RecvError;
use tokio::time::Instant;

/// The two clocks are never exactly as fast: past this, the computer slept.
const NAP: Duration = Duration::from_secs(30);

/// Tells when the computer slept: the clock on the wall went on without the other one.
#[derive(Debug)]
pub(super) struct Clocks {
    pub(super) wall: SystemTime,
    ticks: std::time::Instant,
}

impl Clocks {
    pub(super) fn new() -> Clocks {
        Clocks { wall: SystemTime::now(), ticks: clock::now() }
    }

    /// Whether it slept since the last time this was asked.
    pub(super) fn slept(&mut self) -> bool {
        let before = std::mem::replace(self, Clocks::new());
        let wall = self.wall.duration_since(before.wall).unwrap_or_default();
        wall.saturating_sub(self.ticks - before.ticks) > NAP
    }
}

/// Something written here that the other devices are to hear of.
#[derive(Debug, Default)]
struct Written(Option<(Instant, Instant)>);

impl Written {
    fn again(&mut self, now: Instant) {
        self.0 = Some(self.0.map_or((now, now), |(first, _)| (first, now)));
    }

    /// A little after the last change, never long after the first: no exchange at each keystroke.
    fn due(&self, service: &Service) -> Option<Instant> {
        self.0.map(|(first, last)| (last + service.rhythm.settled).min(first + service.rhythm.at_most))
    }
}

/// Whether `e` says that something the devices exchange was written.
fn writes(e: &CoreEvent) -> bool {
    matches!(e, CoreEvent::Memos(_) | CoreEvent::MeetingsChanged | CoreEvent::Report { .. } | CoreEvent::Notes { .. })
}

/// Starts the loop (one tracked task). At the shutdown it tells the other devices what was written last,
/// then ends.
pub(crate) fn spawn(inner: Arc<Inner>) {
    let mut events = inner.events.subscribe();
    inner.device_sync.runs_on(tokio::runtime::Handle::current());
    let tasks = inner.tasks.clone();
    tasks.spawn(async move {
        let start = Instant::now() + inner.device_sync.rhythm.startup;
        let mut next = Some(start);
        let mut written = Written::default();
        loop {
            let service = &inner.device_sync;
            let due = [next, written.due(service)].into_iter().flatten().min();
            // Far away: something wakes the loop before.
            let until = due.unwrap_or_else(|| Instant::now() + Duration::from_hours(24));
            tokio::select! {
                biased;
                () = inner.shutdown.cancelled() => break,
                e = events.recv() => {
                    match e {
                        // Nothing is followed while the sync is off.
                        Ok(e) if writes(&e) && service.is_open() => written.again(Instant::now()),
                        Err(RecvError::Lagged(_)) => written.again(Instant::now()),
                        Ok(_) => {}
                        Err(RecvError::Closed) => return,
                    }
                    continue;
                }
                () = service.wake.notified() => {}
                () = tokio::time::sleep_until(until) => {}
            }
            let now = Instant::now();
            if now < start {
                continue;
            }
            // What another process wrote is seen each time, unless the user is typing here.
            let settled = written.due(service).is_none_or(|due| now >= due);
            if settled {
                written = Written::default();
            }
            let i = inner.clone();
            next = tokio::task::spawn_blocking(move || i.device_sync.round(&i, settled)).await.unwrap_or_else(|e| {
                tracing::error!("device sync interrupted: {e}");
                Some(now + inner.device_sync.rhythm.look)
            });
        }
        let i = inner.clone();
        if let Err(e) = tokio::task::spawn_blocking(move || i.device_sync.stop(&i)).await {
            tracing::error!("device sync not closed: {e}");
        }
    });
}

impl Service {
    /// Khairan quits.
    pub(super) fn stop(&self, inner: &Arc<Inner>) {
        let _acting = self.act();
        self.rest(true);
        if inner.owns_heartbeat.load(Ordering::SeqCst) && self.is_open() {
            self.farewell(inner, self.rhythm.last_word, Pass::LastWord);
        }
        // What is written last in the linked folders goes by whether it was waiting.
        self.close(self.is_catching_up().then(Instant::now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::DeviceKind;

    #[test]
    fn a_computer_that_slept_is_noticed_once() {
        let mut clocks = Clocks::new();
        assert!(!clocks.slept());
        clocks.wall -= Duration::from_mins(20);
        assert!(clocks.slept());
        assert!(!clocks.slept());
        // The clock put forward or back by hand says nothing worse.
        clocks.wall += Duration::from_hours(1);
        assert!(!clocks.slept());
    }

    #[test]
    fn something_written_is_told_once_the_user_stops_or_after_a_while() {
        let service = Service::new(std::env::temp_dir(), DeviceKind::Computer, None);
        let (settled, at_most) = (service.rhythm.settled, service.rhythm.at_most);
        let start = Instant::now();
        let mut written = Written::default();
        assert_eq!(written.due(&service), None);
        written.again(start);
        assert_eq!(written.due(&service), Some(start + settled));
        let later = start + Duration::from_secs(1);
        written.again(later);
        assert_eq!(written.due(&service), Some(later + settled));
        written.again(start + at_most);
        assert_eq!(written.due(&service), Some(start + at_most));
    }
}
