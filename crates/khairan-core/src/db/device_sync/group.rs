//! The devices of the group, for what connects them: who they are, where they are reached, and how the
//! last exchange with each one went.

use super::OFF;
use crate::db::Db;
use crate::device_sync::stamp::DeviceId;
use anyhow::{Context, Result};
use rusqlite::{Connection, params};

/// The [`super::FORMAT_LEVEL`] of the device `d`, that `p` tells the last exchange of. One that says none although an exchange
/// with it went to its end has a version from before they said it. NULL: none did yet.
pub(super) const LEVEL_OF: &str = "coalesce(d.level, iif(p.last_at IS NULL, NULL, 2))";

/// A device of the group, as the tables hold it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeviceRow {
    pub id: DeviceId,
    /// Its public key, in hexadecimal.
    pub key: String,
    pub name: String,
    /// `computer` or `phone`.
    pub kind: String,
    /// JSON `[{kind, value}]`.
    pub addresses: String,
    pub port: Option<u16>,
    /// It was taken out of the group.
    pub removed: bool,
    /// The [`super::FORMAT_LEVEL`] of its version. `None`: it was linked a moment ago, and has not said it yet.
    pub level: Option<i64>,
    /// JSON [`crate::model::DeviceSyncAis`].
    pub ai: Option<String>,
    /// The way of the last exchange with it that went to its end, and when that was.
    pub via: Option<String>,
    pub last_at: Option<String>,
    /// What stopped the last one.
    pub error: Option<String>,
}

/// A device, as it says it is.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Described<'a> {
    pub id: DeviceId,
    /// Its public key, in hexadecimal.
    pub key: &'a str,
    pub name: &'a str,
    /// `computer` or `phone`.
    pub kind: &'a str,
    /// JSON `[{kind, value}]`.
    pub addresses: &'a str,
    pub port: Option<u16>,
}

impl Db {
    /// The devices that are or were in the group, this one included, the oldest first.
    pub(crate) fn sync_devices(&self) -> Result<Vec<DeviceRow>> {
        let rows: Vec<(String, DeviceRow)> = self.with(|c| {
            c.prepare_cached(&format!(
                "SELECT d.id, d.key, d.name, d.type, d.addresses, d.port, d.removed_at IS NOT NULL, {LEVEL_OF}, d.ai, p.via, p.last_at, p.error \
                 FROM sync_devices d LEFT JOIN sync_peers p ON p.device = d.id ORDER BY unixepoch(d.added_at), d.id"
            ))?
            .query_map([], |r| {
                let row = DeviceRow {
                    id: DeviceId::BEFORE,
                    key: r.get(1)?,
                    name: r.get(2)?,
                    kind: r.get(3)?,
                    addresses: r.get(4)?,
                    port: r.get(5)?,
                    removed: r.get(6)?,
                    level: r.get(7)?,
                    ai: r.get(8)?,
                    via: r.get(9)?,
                    last_at: r.get(10)?,
                    error: r.get(11)?,
                };
                Ok((r.get(0)?, row))
            })?
            .collect()
        })?;
        rows.into_iter()
            .map(|(id, row)| Ok(DeviceRow { id: DeviceId::parse(&id).context("identifiant d'appareil illisible")?, ..row }))
            .collect()
    }

    /// Whether the device `id` is in the group now.
    pub(crate) fn sync_is_with(&self, id: DeviceId) -> Result<bool> {
        let there = "SELECT EXISTS (SELECT 1 FROM sync_devices WHERE id=?1 AND removed_at IS NULL)";
        self.with(|c| c.prepare_cached(there)?.query_row([id.to_string()], |r| r.get(0)))
    }

    /// `d` is in the group from now on, or again: the other devices hear of it from this one.
    pub(crate) fn sync_welcome(&self, d: &Described<'_>) -> Result<()> {
        self.with_sync(|t, _| {
            insert(t, d)?;
            // What it was told, and what it told, was in the group it had then.
            forget_places(t, d.id)?;
            Ok(())
        })?
        .context(OFF)
    }

    /// Where this device is reached, and its name. Whether that changed: the others hear of it then.
    pub(crate) fn sync_describe(&self, name: &str, port: Option<u16>, addresses: &str) -> Result<bool> {
        self.with_sync(|t, counters| {
            let changed = t.execute(
                "UPDATE sync_devices SET name=?2, port=?3, addresses=?4 WHERE id=?1 AND (name, port, addresses) IS NOT (?2, ?3, ?4)",
                params![counters.device.to_string(), name, port, addresses],
            )?;
            Ok(changed > 0)
        })?
        .context(OFF)
    }

    /// What this device is: `computer` or `phone`. The others hear of it with the rest.
    pub(crate) fn sync_is_a(&self, kind: &str) -> Result<()> {
        self.with_sync(|t, counters| {
            t.execute("UPDATE sync_devices SET type=?2 WHERE id=?1 AND type<>?2", params![counters.device.to_string(), kind])?;
            Ok(())
        })?
        .context(OFF)
    }

    /// Takes the device `id` out of the group, this one or another. Whether it was in it.
    pub(crate) fn sync_remove_device(&self, id: DeviceId) -> Result<bool> {
        self.with_sync(|t, _| {
            let removed = t.execute(
                "UPDATE sync_devices SET removed_at=?2 WHERE id=?1 AND removed_at IS NULL",
                params![id.to_string(), crate::now_iso()],
            )?;
            forget_places(t, id)?;
            Ok(removed > 0)
        })?
        .context(OFF)
    }

    /// An exchange with `peer` went to its end by a way (`Ok`), or was stopped by an error (`Err`).
    pub(crate) fn sync_exchanged(&self, peer: DeviceId, outcome: Result<&str, &str>) -> Result<()> {
        self.with(|c| {
            // One that is not in the group any more leaves nothing.
            c.prepare_cached(
                "INSERT INTO sync_peers (device, via, last_at, error) SELECT id, ?2, ?3, ?4 FROM sync_devices \
                 WHERE id=?1 AND removed_at IS NULL \
                 ON CONFLICT(device) DO UPDATE SET via=coalesce(excluded.via, via), last_at=coalesce(excluded.last_at, last_at), \
                 error=excluded.error",
            )?
            .execute(params![peer.to_string(), outcome.ok(), outcome.ok().map(|_| crate::now_iso()), outcome.err()])
        })?;
        Ok(())
    }
}

/// How far the device `id` was read, and told, is no longer true.
fn forget_places(c: &Connection, id: DeviceId) -> rusqlite::Result<()> {
    for table in ["sync_peers", "sync_space_read"] {
        c.execute(&format!("DELETE FROM {table} WHERE device=?1"), [id.to_string()])?;
    }
    Ok(())
}

/// Writes the device `d`, in the group from now on. One that was there and does not say where it listens
/// still does where it did.
pub(super) fn insert(c: &Connection, d: &Described<'_>) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO sync_devices (id, key, name, type, addresses, port, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT(id) DO UPDATE SET key=excluded.key, name=excluded.name, type=excluded.type, removed_at=NULL, \
         addresses=CASE WHEN excluded.port IS NULL THEN addresses ELSE excluded.addresses END, port=coalesce(excluded.port, port)",
        params![d.id.to_string(), d.key, d.name, d.kind, d.addresses, d.port, crate::now_iso()],
    )?;
    Ok(())
}
