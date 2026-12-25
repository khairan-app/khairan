//! What the online space asks of the database: what this device puts in its files, and what is remembered of the
//! files that are there. The files themselves are `device_sync::space`'s.

use super::notes::{Attachment, FILES};
use super::objects::{self, Mode, integer};
use super::reading::object;
use super::{OFF, waits};
use crate::db::Db;
use crate::db::links::MEMO_CONFIDENTIAL;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{Object, Place};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// `sync_peers.via` of a device last heard of by the space.
pub(crate) const SPACE: &str = "space";
/// How much later than the last direct exchange a device must have written, in seconds, for the space to be what the two
/// are in step by: a device that answers is gone to more often than that.
const DIRECT: i64 = 150;

/// What this device is, for its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InSpace {
    pub group: String,
    pub device: DeviceId,
    /// How far its numbering goes.
    pub at: Place,
    /// The first reading of the group is not over: nothing of this device is told yet.
    pub is_joining: bool,
}

/// Objects as this device puts them in a file, read at once.
#[derive(Debug, Default)]
pub(crate) struct Batch {
    /// The numbering they are of.
    pub epoch: String,
    /// Each with all it has that may leave, and the length of its JSON; not those that have nothing to say.
    pub objects: Vec<(Object, usize)>,
    /// The last number looked at.
    pub last: u64,
    /// How far the numbering went then.
    pub upto: u64,
    /// The contents of the attachments they name (their SHA-256), and who added each.
    pub contents: BTreeSet<(String, DeviceId)>,
}

/// The content of an attachment, as this database names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Named {
    pub sha256: String,
    /// By a note that is not confidential: others are of no use in the space.
    pub is_public: bool,
    /// When it was added here; `None`: it is not here yet.
    pub added_at: Option<String>,
}

fn number(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

impl Db {
    pub(crate) fn space_state(&self) -> Result<InSpace> {
        self.with_sync(|t, counters| {
            Ok(InSpace {
                group: t.query_row("SELECT group_id FROM sync_state", [], |r| r.get(0))?,
                device: counters.device,
                at: Place { epoch: counters.epoch.clone(), next: counters.seq },
                is_joining: counters.mode.is_first_reading(),
            })
        })?
        .context(OFF)
    }

    /// The objects whose number comes after `since`, in the order of the numbers: `limit` of them at most, about
    /// `max_bytes` of JSON, and what can be read in about `time`, but one at least.
    pub(crate) fn space_batch(&self, since: u64, limit: usize, max_bytes: usize, time: Duration) -> Result<Batch> {
        self.with_sync(|t, counters| {
            let start = Instant::now();
            let mut batch = Batch { epoch: counters.epoch.clone(), last: since, ..Default::default() };
            let mut bytes = 0;
            for known in objects::select(t, "seq > ?1 ORDER BY seq LIMIT ?2", params![integer(since), i64::try_from(limit)?])? {
                if batch.last > since && (bytes >= max_bytes || start.elapsed() >= time) {
                    break;
                }
                batch.last = known.seq;
                let object = object(t, counters, (known.kind, &known.uid, true), None)?;
                if object.d.is_none() && object.f.is_empty() {
                    continue;
                }
                batch.contents.extend(contents_of(&object));
                let length = serde_json::to_string(&object)?.len();
                bytes += length;
                batch.objects.push((object, length));
            }
            // What was written meanwhile was given a number just now.
            let more: bool = t
                .prepare_cached("SELECT EXISTS (SELECT 1 FROM sync_objects WHERE seq > ?1)")?
                .query_row([integer(batch.last)], |r| r.get(0))?;
            batch.upto = counters.seq;
            if !more {
                batch.last = counters.seq;
                counters.told_all(t)?;
            }
            Ok(batch)
        })?
        .context(OFF)
    }

    /// The number of the file of the numbering `epoch` this device is about to write at `now` (seconds since 1970):
    /// greater than all those before. It is remembered before the file is there.
    pub(crate) fn space_next_file(&self, epoch: u32, now: u64) -> Result<u64> {
        self.tx(|t| {
            let last: Option<i64> = t.prepare_cached("SELECT max(written) FROM sync_space_own")?.query_row([], |r| r.get(0))?;
            let next = last.map_or(now, |last| now.max(number(last) + 1));
            note_file(t, (next, epoch), false, None)?;
            Ok(next)
        })
    }

    /// The numbers of the files a later state of this database wrote, that it did not read yet.
    pub(crate) fn space_lost_files(&self) -> Result<BTreeSet<u64>> {
        self.with(|c| {
            c.prepare_cached("SELECT written FROM sync_space_own WHERE lost=1")?.query_map([], |r| Ok(number(r.get(0)?)))?.collect()
        })
    }

    /// One of these files is about to be read. What was deleted since the copy is asked about, even when another device was
    /// read to the end before the drive brought the file back.
    pub(crate) fn space_reads_lost_file(&self) -> Result<()> {
        self.with(|c| c.execute("UPDATE sync_state SET mode=?1 WHERE mode=?2", [Mode::Restored, Mode::Steady].map(Mode::as_str)))?;
        Ok(())
    }

    /// The files numbered `read` say nothing any more that this database does not know.
    pub(crate) fn space_found_files(&self, read: &[u64]) -> Result<()> {
        self.tx(|t| {
            let mut found = t.prepare_cached("UPDATE sync_space_own SET lost=0 WHERE written=?1")?;
            read.iter().try_for_each(|written| found.execute([integer(*written)]).map(drop))
        })
    }

    /// The files of this device numbered `there` are there at `now` (seconds since 1970). Those that were not since
    /// `before` are forgotten: no drive brings them again.
    pub(crate) fn space_seen_files(&self, there: &[u64], now: u64, before: u64) -> Result<()> {
        self.tx(|t| {
            let mut seen = t.prepare_cached("UPDATE sync_space_own SET seen=?2 WHERE written=?1")?;
            there.iter().try_for_each(|written| seen.execute(params![integer(*written), integer(now)]).map(drop))?;
            t.prepare_cached("DELETE FROM sync_space_own WHERE coalesce(seen, written) < ?1")?.execute([integer(before)])?;
            Ok(())
        })
    }

    /// The folder of the space is another one from now on: that the files of this device are not in it says nothing of
    /// its database.
    pub(crate) fn space_moved(&self) -> Result<()> {
        self.with(|c| c.execute("UPDATE sync_space_own SET seen=NULL", []))?;
        Ok(())
    }

    /// The device that let this one in by the space, and the number of its last file then: nothing of its is to be read
    /// without it.
    pub(crate) fn space_host(&self) -> Result<Option<(DeviceId, u64)>> {
        let host: Option<(String, i64)> = self.with(|c| {
            let host = "SELECT device, after FROM sync_space_read WHERE after > 0";
            c.prepare_cached(host)?.query_row([], |r| Ok((r.get(0)?, r.get(1)?))).optional()
        })?;
        Ok(host.and_then(|(device, after)| Some((DeviceId::parse(&device)?, number(after)))))
    }

    /// Whether something said before the numbering reached `upto` is to be said no more: it was deleted since, made
    /// confidential, or taken out of an object that is still there.
    pub(crate) fn space_says_too_much(&self, upto: u64) -> Result<bool> {
        self.with(|c| {
            c.query_row(
                "SELECT EXISTS (SELECT 1 FROM sync_state WHERE taken_back > ?1) \
                 OR EXISTS (SELECT 1 FROM sync_objects WHERE seq > ?1 AND (state ->> '$.d' IS NOT NULL OR state ->> '$.w'))",
                [integer(upto)],
                |r| r.get(0),
            )
        })
    }

    /// The devices taken out of the group before `at` (seconds since 1970).
    pub(crate) fn space_gone(&self, at: u64) -> Result<Vec<DeviceId>> {
        let gone: Vec<String> = self.with(|c| {
            c.prepare("SELECT id FROM sync_devices WHERE unixepoch(removed_at) < ?1")?.query_map([integer(at)], |r| r.get(0))?.collect()
        })?;
        Ok(gone.iter().filter_map(|id| DeviceId::parse(id)).collect())
    }

    /// Something `device` wrote at `at` (seconds since 1970) was read.
    pub(crate) fn space_heard(&self, device: DeviceId, at: u64) -> Result<()> {
        let at = jiff::Timestamp::from_second(integer(at)).unwrap_or(jiff::Timestamp::MAX).min(jiff::Timestamp::now());
        let at = khairan_protocol::iso8601(&at.to_zoned_datetime(jiff::tz::TimeZone::system()));
        self.with(|c| {
            c.prepare_cached(
                "INSERT INTO sync_peers (device, via, last_at) SELECT id, ?3, ?2 FROM sync_devices WHERE id=?1 AND removed_at IS NULL \
                 ON CONFLICT(device) DO UPDATE SET via=excluded.via, last_at=excluded.last_at, error=NULL \
                 WHERE last_at IS NULL OR unixepoch(last_at) + iif(via IS ?3, 0, ?4) < unixepoch(excluded.last_at)",
            )?
            .execute(params![device.to_string(), at, SPACE, DIRECT])
        })?;
        Ok(())
    }

    /// The contents attachments name, those that are not here yet included.
    pub(crate) fn space_named(&self) -> Result<Vec<Named>> {
        self.with(|c| {
            let mut all: Vec<Named> = c
                .prepare(&format!(
                    "SELECT f.sha256, max(NOT {MEMO_CONFIDENTIAL}), min(f.added_at) FROM memo_files f JOIN memos ON memos.id = f.memo_id \
                     GROUP BY f.sha256"
                ))?
                .query_map([], |r| Ok(Named { sha256: r.get(0)?, is_public: r.get(1)?, added_at: r.get(2)? }))?
                .collect::<rusqlite::Result<_>>()?;
            let awaited = c
                .prepare("SELECT DISTINCT for_uid FROM sync_waits WHERE for_kind=?1")?
                .query_map([waits::CONTENT], |r| Ok(Named { sha256: r.get(0)?, is_public: true, added_at: None }))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            all.extend(awaited);
            Ok(all)
        })
    }

    /// The contents at `places` of the space are those nothing names `now` (seconds since 1970): since when each of them
    /// is.
    pub(crate) fn space_unnamed(&self, places: &BTreeSet<String>, now: u64) -> Result<Vec<(String, u64)>> {
        self.tx(|t| {
            let mut known: BTreeSet<String> =
                t.prepare("SELECT place FROM sync_space_unnamed")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            for place in places {
                if !known.remove(place) {
                    t.execute("INSERT INTO sync_space_unnamed (place, since) VALUES (?1, ?2)", params![place, integer(now)])?;
                }
            }
            for named_again in &known {
                t.execute("DELETE FROM sync_space_unnamed WHERE place=?1", [named_again])?;
            }
            t.prepare("SELECT place, since FROM sync_space_unnamed ORDER BY place")?
                .query_map([], |r| Ok((r.get(0)?, number(r.get(1)?))))?
                .collect()
        })
    }
}

/// This device has a file of this number and this numbering; `lost`: this database does not know what it says. `seen`:
/// when it was there (seconds since 1970), if it was.
pub(super) fn note_file(t: &Connection, (written, epoch): (u64, u32), lost: bool, seen: Option<u64>) -> rusqlite::Result<()> {
    t.prepare_cached("INSERT INTO sync_space_own (written, epoch, lost, seen) VALUES (?1, ?2, ?3, ?4)")?.execute(params![
        integer(written),
        epoch,
        lost,
        seen.map(integer)
    ])?;
    Ok(())
}

/// This device joins the group by the space: `host` is read first, once its file number `after` is there.
pub(super) fn wait_for(c: &Connection, host: DeviceId, after: u64) -> rusqlite::Result<()> {
    c.execute("INSERT INTO sync_space_read (device, after) VALUES (?1, ?2)", params![host.to_string(), integer(after)])?;
    Ok(())
}

/// The contents of the attachments `object` names, and who added each.
fn contents_of(object: &Object) -> impl Iterator<Item = (String, DeviceId)> + '_ {
    let files = object.f.iter().filter(|(path, _)| object.k == Kind::Note && path.starts_with(FILES));
    files.filter_map(|(_, f)| Some((Attachment::of(&f.v)?.sha256.to_string(), f.s.device)))
}

#[cfg(test)]
#[path = "space_tests.rs"]
mod tests;
