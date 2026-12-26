//! What a phone adds. Its system freezes the app a few seconds after the user leaves it, and takes its
//! connections back: the app says so before, and says when it is back. The rest of the time a phone syncs
//! as a computer does.

use super::passes::Pass;
use super::{Now, Service};
use crate::core::{Core, DeviceKind, Inner};
use crate::device_sync::direct::DirectError;
use crate::device_sync::{direct, identity};
use crate::i18n::tr;
use anyhow::Result;
use std::sync::atomic::Ordering;
use std::sync::{Arc, MutexGuard};
use std::time::Duration;
use tokio::time::Instant;

/// For the exchanges cut by the sleep to close their connections: the other devices hear at once that this one
/// is gone, and do not wait for it.
const CUT: Duration = Duration::from_secs(1);
/// Between two tries while the system asks the user about the local network.
const AGAIN: Duration = if cfg!(test) { Duration::from_millis(10) } else { Duration::from_secs(2) };

impl Core {
    /// What the system calls this phone, and what names it among all others, which only the app can ask of it.
    /// Nothing given leaves things as they were. `machine` never leaves the phone: it tells that the data folder
    /// was copied to another one (`device_sync::identity`).
    pub fn set_this_device(&self, name: Option<&str>, machine: Option<&str>) {
        if let Some(machine) = machine.map(str::trim).filter(|id| !id.is_empty()) {
            identity::use_machine_id(machine);
        }
        if let Some(name) = name.map(direct::short).filter(|name| !name.is_empty()) {
            self.inner.device_sync.is_called(name);
        }
    }

    /// The first time an iPhone goes to a device of the local network, its system asks the user whether it may, and
    /// refuses everything until they answered. A computer that seems not to answer is then gone to again, for `most`
    /// at most, as long as this phone was never linked.
    pub fn device_sync_waits_for_an_answer(&self, most: Duration) {
        *self.inner.device_sync.question.lock().unwrap_or_else(|e| e.into_inner()) = most;
    }

    /// The system is about to freeze the app: what was written last is told to the devices that answer, for `most`
    /// at most, and a first exchange goes on as long. Then every connection is closed and nothing is asked of
    /// the database any more, until [`Core::device_sync_wake`], which may also come before the end of this. Blocks.
    pub fn device_sync_sleep(&self, most: Duration) {
        self.inner.device_sync.sleep(&self.inner, most);
    }

    /// The app is back, or has just opened: it listens again, and every device is gone to at once, whatever failed
    /// before.
    pub fn device_sync_wake(&self) {
        self.inner.device_sync.wake_up();
    }
}

impl Service {
    /// What this device is called on the others.
    pub(super) fn own_name(&self, inner: &Inner) -> String {
        match inner.device {
            DeviceKind::Computer => super::status::computer_name(inner.lang()),
            DeviceKind::Phone => self.name().clone().unwrap_or_else(|| tr(inner.lang(), "Téléphone", "Phone")),
        }
    }

    fn name(&self) -> MutexGuard<'_, Option<String>> {
        self.name.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_called(&self, name: String) {
        *self.name() = Some(name);
        // The others are told of it.
        self.now().told = None;
        self.wake.notify_one();
    }

    /// What `go` gives, tried again while it says that nothing answers and the user may not have answered the system
    /// ([`Core::device_sync_waits_for_an_answer`]).
    pub(super) fn answered<T>(&self, is_first: bool, mut go: impl FnMut() -> Result<T>) -> Result<T> {
        let most = *self.question.lock().unwrap_or_else(|e| e.into_inner());
        let end = Instant::now() + if is_first { most } else { Duration::ZERO };
        loop {
            let got = go();
            let refused = got.as_ref().is_err_and(|e| DirectError::find(e) == Some(DirectError::Unreachable));
            if !refused || Instant::now() + AGAIN > end {
                return got;
            }
            std::thread::sleep(AGAIN);
        }
    }

    /// Whether nothing may be opened: the app is frozen, or about to be.
    pub(super) fn is_asleep(&self) -> bool {
        self.asleep.load(Ordering::SeqCst)
    }

    /// A phone says when it is there: nothing is opened before.
    pub(crate) fn waits_for_the_app(&self) {
        self.asleep.store(true, Ordering::SeqCst);
    }

    fn sleep(&self, inner: &Arc<Inner>, most: Duration) {
        self.asleep.store(true, Ordering::SeqCst);
        {
            let _acting = self.act();
            if inner.owns_heartbeat.load(Ordering::SeqCst) && self.is_open() {
                self.farewell(inner, most, Pass::LastWord);
            }
            if self.is_asleep() {
                self.close(None);
                self.until_all_are_back(Instant::now() + CUT);
            }
            self.look_again.store(true, Ordering::SeqCst);
        }
        // Woken meanwhile, the loop could not do anything.
        self.wake.notify_one();
    }

    fn wake_up(&self) {
        if self.asleep.swap(false, Ordering::SeqCst) {
            self.look_again.store(true, Ordering::SeqCst);
            self.now().at_once();
            // A sleep that waits for an exchange stops there.
            self.ended.notify_all();
        }
        self.wake.notify_one();
    }

    /// Waits until `end` at most for the threads that went to the other devices.
    fn until_all_are_back(&self, end: Instant) {
        let mut now: MutexGuard<'_, Now> = self.now();
        while self.gone.load(Ordering::SeqCst) > 0 {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            now = self.ended.wait_timeout(now, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    #[cfg(test)]
    pub(super) fn failures(&self, id: &str) -> usize {
        crate::device_sync::stamp::DeviceId::parse(id).map_or(0, |id| self.now().turns.failures(id))
    }
}

/// A thread that goes to another device, until it is back.
pub(super) struct Gone(Arc<Inner>);

impl Gone {
    pub(super) fn new(inner: Arc<Inner>) -> Gone {
        inner.device_sync.gone.fetch_add(1, Ordering::SeqCst);
        Gone(inner)
    }
}

impl Drop for Gone {
    fn drop(&mut self) {
        let service = &self.0.device_sync;
        // Under the lock: whoever waits is told after it looked.
        let _now = service.now();
        service.gone.fetch_sub(1, Ordering::SeqCst);
        service.ended.notify_all();
    }
}
