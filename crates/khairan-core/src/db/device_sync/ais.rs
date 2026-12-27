//! The AIs that read what is asked of a computer from another device: each computer says its own.

use super::OFF;
use super::group::DeviceRow;
use crate::db::Db;
use crate::model::DeviceSyncAis;
use anyhow::{Context, Result};
use rusqlite::params;

impl DeviceRow {
    /// Those of this device. `None`: a phone, or a computer whose version does not say them, or that has not yet.
    pub(crate) fn ais(&self) -> Option<DeviceSyncAis> {
        self.ai.as_deref().and_then(|json| serde_json::from_str(json).ok())
    }
}

impl Db {
    /// The AIs of this computer, for the other devices. Whether they were told something else: they hear of it then.
    pub(crate) fn sync_say_ais(&self, ais: &DeviceSyncAis) -> Result<bool> {
        let json = serde_json::to_string(ais)?;
        self.with_sync(|t, counters| {
            let said = "UPDATE sync_devices SET ai=?2 WHERE id=?1 AND ai IS NOT ?2";
            Ok(t.execute(said, params![counters.device.to_string(), json])? > 0)
        })?
        .context(OFF)
    }
}
