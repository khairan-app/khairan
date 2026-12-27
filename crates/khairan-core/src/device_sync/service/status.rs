//! What the settings page shows of the sync.

use super::online::Online;
use super::{Now, Service, Standing, Ways};
use crate::core::Inner;
use crate::db::device_sync::FORMAT_LEVEL;
use crate::db::device_sync::group::DeviceRow;
use crate::db::device_sync::space::SPACE;
use crate::device_sync::direct::{self, AddressKind, Listener};
use crate::device_sync::space::{self, SpaceError};
use crate::events::CoreEvent;
use crate::i18n::tr;
use crate::model::{
    DeviceSyncAddress, DeviceSyncAddressKind, DeviceSyncAi, DeviceSyncAis, DeviceSyncDevice, DeviceSyncDeviceKind, DeviceSyncDeviceState,
    DeviceSyncDirect, DeviceSyncHeld, DeviceSyncProgress, DeviceSyncSpace, DeviceSyncSpaceState, DeviceSyncStatus, DeviceSyncVersion,
};
use anyhow::Result;
use std::cmp::Ordering;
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
            state.name = self.own_name(inner);
            return Ok(state);
        };
        let (ways, rows, held) = (Ways::load(db)?, db.sync_devices()?, db.sync_held()?);
        state.files = self.later.as_ref().map(|later| later.files(db, ways.any_network)).transpose()?;
        state.elsewhere = self.elsewhere(db)?;
        let service = ways.space.as_deref().map(space::service_of);
        let now = self.now();
        let told = now.told.as_ref();
        let name = told.map(|(name, _)| name.clone()).or_else(|| rows.iter().find(|d| d.id == stored.device).map(|d| d.name.clone()));
        state.name = name.filter(|name| !name.is_empty()).unwrap_or_else(|| self.own_name(inner));
        state.direct = DeviceSyncDirect {
            on: ways.direct,
            port: now.open.as_ref().and_then(|o| o.listener.as_ref()).map(Listener::port),
            addresses: told.map(|(_, addresses)| addresses.iter().filter_map(shown_address).collect()).unwrap_or_default(),
            error: now.error.as_deref().map(|e| inner.device.says(lang, e)),
        };
        let (online, trouble) = (now.online.as_ref(), now.online.as_ref().and_then(|online| online.trouble.as_ref()));
        state.space = ways.space.zip(service).map(|(dir, service)| DeviceSyncSpace {
            service,
            dir: dir.to_string_lossy().into_owned(),
            state: match trouble {
                None => DeviceSyncSpaceState::Active,
                Some(trouble) if trouble.why == Some(SpaceError::Missing) => DeviceSyncSpaceState::Missing,
                Some(_) => DeviceSyncSpaceState::Error,
            },
            last_at: online.and_then(|online| online.last_at.as_ref()).map(|(_, at)| at.clone()),
            error: trouble.and_then(|trouble| trouble.said.as_deref()).map(|e| inner.device.says(lang, e)),
        });
        let others: Vec<&DeviceRow> = rows.iter().filter(|d| !d.removed && d.id != stored.device).collect();
        state.devices = others.iter().map(|d| self.device(inner, &now, d)).collect();
        // Only the first reading of a device is long enough to be counted.
        let mut first = others.iter().filter(|d| d.last_at.is_none()).peekable();
        let by_space = online.and_then(|online| online.reading).filter(|_| first.peek().is_some());
        state.progress = first
            .find_map(|d| now.reading.get(&d.id).copied())
            .or(by_space)
            .map(|(p, _)| DeviceSyncProgress { done: p.done, total: p.total });
        state.held = held.map(|h| DeviceSyncHeld { notes: h.notes, meetings: h.meetings, projects: h.projects, folders: h.folders });
        state.code.clone_from(&now.code);
        Ok(state)
    }

    fn device(&self, inner: &Inner, now: &Now, d: &DeviceRow) -> DeviceSyncDevice {
        let lang = inner.lang();
        // Trying to reach a device is not to be at it.
        let since = now.visits.get(&d.id).copied().or_else(|| now.reading.contains_key(&d.id).then(|| now.turns.running(d.id)).flatten());
        let first = d.last_at.is_none();
        let (mut via, mut error) = (d.via.as_deref(), d.error.as_deref());
        let lately = d.last_at.as_deref().is_some_and(|at| age(at) < self.rhythm.out_of_reach);
        // What each wrote in the space was read, whenever that was: a device writes there when it has something to say.
        let is_read = |online: &Online| online.trouble.as_ref().is_none_or(|trouble| trouble.is_read);
        let by_space = now.online.as_ref().is_some_and(|online| online.there.contains(&d.id) && is_read(online));
        let state = if since.is_some_and(|since| first || Instant::now() - since >= self.rhythm.shown) {
            DeviceSyncDeviceState::Syncing
        } else if first {
            let is_at_it = now.online.as_ref().is_some_and(|online| online.reading.is_some());
            if is_at_it { DeviceSyncDeviceState::Syncing } else { DeviceSyncDeviceState::Never }
        } else if error.is_none() && via != Some(SPACE) && lately {
            DeviceSyncDeviceState::UpToDate
        } else if by_space {
            // Whatever keeps the two from talking directly.
            (via, error) = (Some(SPACE), None);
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
            via: via.map(str::to_string),
            last_at: d.last_at.clone(),
            error: error.map(|e| inner.device.says(lang, e)),
            version: match d.level.map(|level| level.cmp(&FORMAT_LEVEL)) {
                Some(Ordering::Less) => DeviceSyncVersion::Older,
                Some(Ordering::Greater) => DeviceSyncVersion::Newer,
                Some(Ordering::Equal) | None => DeviceSyncVersion::Same,
            },
            answers: d.answers(),
            ai: ais(d),
            silent: state != DeviceSyncDeviceState::Syncing && now.turns.is_silent(d.id),
        }
    }
}

/// The AIs of the device `d` that read what is asked of it.
fn ais(d: &DeviceRow) -> DeviceSyncAis {
    // A computer whose version does not say which has one, that is not known.
    let unknown = || DeviceSyncAis { report: vec![DeviceSyncAi::default()], question: vec![DeviceSyncAi::default()] };
    if d.kind == "phone" { DeviceSyncAis::default() } else { d.ais().unwrap_or_else(unknown) }
}

/// What this computer is called on the other devices.
pub(super) fn computer_name(lang: &str) -> String {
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
    khairan_protocol::parse_rfc3339(at).map_or(Duration::MAX, |at| since(at.timestamp()))
}

/// How long ago `at` was. In the future once the clock is put back: just now.
pub(super) fn since(at: jiff::Timestamp) -> Duration {
    Duration::try_from(jiff::Timestamp::now().duration_since(at)).unwrap_or_default()
}
