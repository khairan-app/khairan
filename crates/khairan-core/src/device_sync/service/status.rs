//! What the settings page shows of the sync.

use super::{Now, Service, Standing, Ways};
use crate::core::Inner;
use crate::db::device_sync::group::DeviceRow;
use crate::device_sync::direct::{self, AddressKind, Listener};
use crate::events::CoreEvent;
use crate::i18n::tr;
use crate::i18n_messages::localize;
use crate::model::{
    DeviceSyncAddress, DeviceSyncAddressKind, DeviceSyncDevice, DeviceSyncDeviceKind, DeviceSyncDeviceState, DeviceSyncDirect,
    DeviceSyncHeld, DeviceSyncProgress, DeviceSyncStatus,
};
use anyhow::Result;
use std::time::Duration;
use tokio::time::Instant;

impl Service {
    /// Where the sync is. The interface is told of it when that changed since the last time.
    pub(super) fn state(&self, inner: &Inner) -> Result<DeviceSyncStatus> {
        // One at a time: the last one told is the last one read.
        let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        let state = self.read(inner)?;
        if shown.as_ref() != Some(&state) {
            *shown = Some(state.clone());
            inner.emit(CoreEvent::DeviceSync(Box::new(state.clone())));
        }
        Ok(state)
    }

    /// Nobody has asked for the state yet, and there is none to tell.
    pub(super) fn is_silent(&self) -> bool {
        !self.is_open() && self.shown.lock().unwrap_or_else(|e| e.into_inner()).is_none()
    }

    fn read(&self, inner: &Inner) -> Result<DeviceSyncStatus> {
        let (db, lang) = (&inner.db, inner.lang());
        let mut state = DeviceSyncStatus::default();
        let stored = db.device_sync_state()?;
        if stored.is_some()
            && !self.is_open()
            && let Standing::Paused(why) = self.standing(db)?
        {
            state.paused = Some(why);
        }
        let Some(stored) = stored.filter(|_| state.paused.is_none()) else {
            state.name = own_name(lang);
            return Ok(state);
        };
        let (ways, rows, held) = (Ways::load(db)?, db.sync_devices()?, db.sync_held()?);
        let now = self.now();
        let told = now.told.as_ref();
        let name = told.map(|(name, _)| name.clone()).or_else(|| rows.iter().find(|d| d.id == stored.device).map(|d| d.name.clone()));
        state.name = named(name.unwrap_or_default(), lang);
        state.direct = DeviceSyncDirect {
            on: ways.direct,
            port: now.open.as_ref().and_then(|o| o.listener.as_ref()).map(Listener::port),
            addresses: told.map(|(_, addresses)| addresses.iter().filter_map(shown_address).collect()).unwrap_or_default(),
            error: now.error.as_deref().map(|e| localize(lang, e)),
        };
        let others: Vec<&DeviceRow> = rows.iter().filter(|d| !d.removed && d.id != stored.device).collect();
        state.devices = others.iter().map(|d| self.device(&now, d, lang)).collect();
        // Only the first reading of a device is long enough to be counted.
        state.progress = others
            .iter()
            .filter(|d| d.last_at.is_none())
            .find_map(|d| now.reading.get(&d.id))
            .map(|(p, _)| DeviceSyncProgress { done: p.done, total: p.total });
        state.held = held.map(|h| DeviceSyncHeld { notes: h.notes, meetings: h.meetings, projects: h.projects, folders: h.folders });
        state.code.clone_from(&now.code);
        Ok(state)
    }

    fn device(&self, now: &Now, d: &DeviceRow, lang: &str) -> DeviceSyncDevice {
        // Trying to reach a device is not to be at it.
        let since = now.visits.get(&d.id).copied().or_else(|| now.reading.contains_key(&d.id).then(|| now.turns.running(d.id)).flatten());
        let first = d.last_at.is_none();
        let state = if since.is_some_and(|since| first || Instant::now() - since >= self.rhythm.shown) {
            DeviceSyncDeviceState::Syncing
        } else if first {
            DeviceSyncDeviceState::Never
        } else if d.error.is_none() && d.last_at.as_deref().is_some_and(|at| age(at) < self.rhythm.out_of_reach) {
            DeviceSyncDeviceState::UpToDate
        } else {
            DeviceSyncDeviceState::Unreachable
        };
        let phone = d.kind == "phone";
        DeviceSyncDevice {
            id: d.id.to_string(),
            name: if phone && d.name.is_empty() { tr(lang, "Téléphone", "Phone") } else { named(d.name.clone(), lang) },
            kind: if phone { DeviceSyncDeviceKind::Phone } else { DeviceSyncDeviceKind::Computer },
            state,
            via: d.via.clone(),
            last_at: d.last_at.clone(),
            error: d.error.as_deref().map(|e| localize(lang, e)),
        }
    }
}

/// What this computer is called on the other devices.
pub(super) fn own_name(lang: &str) -> String {
    named(direct::computer_name().unwrap_or_default(), lang)
}

/// `name`, or what a computer without one is called.
fn named(name: String, lang: &str) -> String {
    if name.is_empty() { tr(lang, "Ordinateur", "Computer") } else { name }
}

/// The names of the local network are not shown: a code does not hold them.
fn shown_address(a: &direct::Address) -> Option<DeviceSyncAddress> {
    let kind = match a.kind {
        AddressKind::Wifi => DeviceSyncAddressKind::Wifi,
        AddressKind::Tailscale => DeviceSyncAddressKind::Tailscale,
        AddressKind::Name => return None,
    };
    Some(DeviceSyncAddress { kind, value: a.value.clone() })
}

/// How long ago `at` was; for ever when it cannot be read.
fn age(at: &str) -> Duration {
    let Some(at) = khairan_protocol::parse_rfc3339(at) else { return Duration::MAX };
    // In the future once the clock is put back: just now.
    Duration::try_from(jiff::Timestamp::now().duration_since(at.timestamp())).unwrap_or_default()
}
