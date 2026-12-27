//! What this device tells the others: how far its numbering goes, what changed since a place in it, and
//! the values they ask for.
//!
//! The lock of an object is read in the transaction that reads what is sent, and an object written
//! meanwhile is taken in first: nothing leaves under a stamp that is not its own, nor from what was
//! made confidential a moment before.

use super::objects::{self, Counters, Known, integer};
use super::{OFF, capture, folders, meetings, snapshot};
use crate::db::Db;
use crate::device_sync::exchange::Source;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::{Field, Kind, SECRET, TRASHED};
use crate::device_sync::value::Digest;
use crate::device_sync::wire::{FieldValue, Object, Page, Place, Want};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::collections::BTreeMap;

/// The table of what the devices told each other themselves.
const PEERS: &str = "sync_peers";

/// The table that remembers how far `from` was read, and the device it is of.
fn place_of(from: Source) -> (&'static str, DeviceId) {
    match from {
        Source::Direct(device) => (PEERS, device),
        Source::Space(device) => ("sync_space_read", device),
    }
}

impl Db {
    /// How far this device's numbering goes.
    #[cfg(test)]
    pub(crate) fn sync_place(&self) -> Result<Place> {
        self.with_sync(|_, counters| Ok(Place { epoch: counters.epoch.clone(), next: counters.seq }))?.context(OFF)
    }

    /// How far this device read another one. What it was told of the same numbering by the device itself is not
    /// looked for again in its files; the other way round, the device would take it for more than it told.
    pub(crate) fn sync_read_so_far(&self, from: Source) -> Result<Option<Place>> {
        let (table, device) = place_of(from);
        self.with(|c| {
            let read = |table: &str| {
                c.prepare_cached(&format!("SELECT epoch, next FROM {table} WHERE device=?1 AND epoch <> ''"))?
                    .query_row([device.to_string()], |r| {
                        Ok(Place { epoch: r.get(0)?, next: u64::try_from(r.get::<_, i64>(1)?).unwrap_or(0) })
                    })
                    .optional()
            };
            let at = read(table)?;
            if matches!(from, Source::Direct(_)) {
                return Ok(at);
            }
            let told = read(PEERS)?.filter(|told| at.as_ref().is_none_or(|at| at.epoch == told.epoch && at.next < told.next));
            Ok(told.or(at))
        })
    }

    pub(crate) fn sync_set_read(&self, from: Source, at: &Place) -> Result<()> {
        let (table, device) = place_of(from);
        self.with(|c| {
            c.prepare_cached(&format!(
                "INSERT INTO {table} (device, epoch, next) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(device) DO UPDATE SET epoch=excluded.epoch, next=excluded.next \
                 WHERE (epoch, next) IS NOT (excluded.epoch, excluded.next)",
            ))?
            .execute(params![device.to_string(), at.epoch, integer(at.next)])
        })?;
        Ok(())
    }

    /// The objects changed after `since`, `limit` at most, for `peer`; from the first one when `since` is of
    /// another numbering.
    pub(crate) fn sync_changes(&self, peer: DeviceId, since: Option<&Place>, limit: usize) -> Result<Page> {
        self.with_sync(|t, counters| {
            let since = integer(since.filter(|s| s.epoch == counters.epoch).map_or(0, |s| s.next));
            let changed = objects::select(t, "seq > ?1 ORDER BY seq LIMIT ?2", params![since, i64::try_from(limit)?])?;
            let last = changed.last().map_or(counters.seq, |k| k.seq);
            let left: i64 =
                t.prepare_cached("SELECT count(*) FROM sync_objects WHERE seq > ?1")?.query_row([integer(last)], |r| r.get(0))?;
            // The last page goes to the end of the numbering, whatever its last number is.
            let next = if left == 0 { counters.seq } else { last };
            let mut headers = Vec::with_capacity(changed.len());
            for mut known in changed {
                let locked = holds_back(t, counters, &mut known)?;
                let header = known.state.header(known.kind, &known.uid, |path| may_leave(&known, path, locked));
                if header.d.is_some() || !header.f.is_empty() {
                    headers.push(header);
                }
            }
            counters.tells(t, peer, next, left == 0)?;
            Ok(Page { epoch: counters.epoch.clone(), objects: headers, next, left: u64::try_from(left)? })
        })?
        .context(OFF)
    }

    /// Whether `peer` was told all there is here, but for what was written since this was last read.
    pub(crate) fn sync_is_told(&self, peer: DeviceId) -> Result<bool> {
        self.with(|c| {
            c.prepare_cached("SELECT EXISTS (SELECT 1 FROM sync_state s JOIN sync_peers p ON p.device=?1 WHERE p.told >= s.seq)")?
                .query_row([peer.to_string()], |r| r.get(0))
        })
    }

    /// What this device lacks of what `page` (checked by `inbound::device_sync`) announces.
    pub(crate) fn sync_missing(&self, page: &Page) -> Result<Vec<Want>> {
        self.with_sync(|t, counters| {
            let mut wants = Vec::new();
            for header in page.objects.iter().filter(|h| h.k != Kind::Unknown) {
                let mut known = objects::by_uid(t, header.k, &header.u)?;
                // Deleted here since: a change its deletion had not seen brings it back whole.
                if let Some(gone) = known.as_mut().filter(|k| k.gone) {
                    let news = capture::take_deletion(counters, gone);
                    gone.save(t, counters, news)?;
                }
                let state = known.map(|k| k.state).unwrap_or_default();
                let Some(mut want) = state.wants(header) else { continue };
                // Of a later version: asked for once this one knows what to do with it.
                want.p.retain(|path| header.k.knows(path));
                if !want.p.is_empty() || state.lacks_deletion(header) {
                    wants.push(want);
                }
            }
            Ok(wants)
        })?
        .context(OFF)
    }

    /// The values `wants` asks for, in its order: about `max_bytes` of them, and one object at least.
    pub(crate) fn sync_values(&self, wants: &[Want], max_bytes: usize) -> Result<Vec<Object>> {
        self.with_sync(|t, counters| {
            let mut out: Vec<Object> = Vec::new();
            let mut bytes = 0;
            for want in wants {
                let object = object(t, counters, (want.k, &want.u, want.all), Some(&want.p))?;
                bytes += serde_json::to_string(&object)?.len();
                if !out.is_empty() && bytes > max_bytes {
                    break;
                }
                out.push(object);
            }
            Ok(out)
        })?
        .context(OFF)
    }
}

/// Whether the object is confidential now, whatever was last read of it. It is remembered: whoever reads
/// this device goes on without what is held back, which is to be told again once the object is open.
fn holds_back(t: &Connection, counters: &mut Counters, known: &mut Known) -> Result<bool> {
    let locked = match known.here_as() {
        Some(id) => snapshot::is_locked(t, known.kind, id)?,
        // Not here: what the others say of it.
        None => known.state.is_secret() || folders::waits_for_something_locked(t, known)?,
    };
    if locked && (known.here || known.kind == Kind::Folder) && !known.state.w {
        known.state.keep_back(known.kind, |s| counters.is_untold(s));
        known.state.w = true;
        known.save(t, counters, false)?;
    }
    Ok(locked)
}

/// Whether the value of `known` at `path` may be told: of what is locked, only its lock, what that deleted,
/// and that it went to the trash. A folder has no lock of its own: nothing at all.
fn may_leave(known: &Known, path: &str, locked: bool) -> bool {
    let ended = || known.kind.ends_with_the_lock(path) && known.state.f.get(path).is_some_and(|f| f.h.is_none());
    !locked || (known.kind != Kind::Folder && (path == SECRET || path == TRASHED || ended()))
}

/// What there is to give of the object `kind` named `uid`: the values at `paths`, or `None` for all of them. `all`:
/// whoever gets it knows nothing else of the object.
pub(super) fn object(
    t: &Connection,
    counters: &mut Counters,
    (kind, uid, all): (Kind, &str, bool),
    paths: Option<&[String]>,
) -> Result<Object> {
    let mut object = Object { k: kind, u: uid.to_string(), all, d: None, f: BTreeMap::new() };
    let here = match objects::by_uid(t, kind, uid)? {
        // Deleted here meanwhile: the next page says so.
        Some(known) if known.gone => return Ok(object),
        Some(known) => known.here_as().map(String::from),
        None => return Ok(object),
    };
    // A meeting that is not finished gives what is known of it, as far as that still holds.
    let busy = match &here {
        Some(id) if kind == Kind::Meeting => meetings::is_busy(t, id)?,
        _ => false,
    };
    if let Some(id) = here.as_ref().filter(|_| !busy) {
        let written: bool = t
            .prepare_cached("SELECT EXISTS (SELECT 1 FROM sync_dirty WHERE kind=?1 AND id=?2)")?
            .query_row([kind.as_str(), id], |r| r.get(0))?;
        if written {
            capture::capture(t, counters, kind, id)?;
        }
    }
    let Some(mut missed) = give(t, counters, paths, &mut object)? else { return Ok(object) };
    if busy {
        // Whoever asked goes on without the rest. Announced again now, it would be asked for the same, for as long as the
        // meeting lasts.
        if let Some(mut known) = objects::by_uid(t, kind, uid)?.filter(|known| !known.state.r) {
            known.state.r = true;
            known.save(t, counters, false)?;
        }
        return Ok(object);
    }
    if let Some(id) = &here {
        // Nothing said it was written, and it does not say what it did: taken in as it is now.
        capture::capture(t, counters, kind, id)?;
        object.f.clear();
        match give(t, counters, paths, &mut object)? {
            Some(again) => missed = again,
            None => return Ok(object),
        }
    }
    tracing::warn!("sync: a {} does not hold the value it is known by ({})", kind.as_str(), missed.split('/').next().unwrap_or(""));
    Ok(object)
}

/// Adds to `object` its values at `paths` (`None`: all of them) that may leave. The path of one that is not what
/// is known of it, if any.
fn give(t: &Connection, counters: &mut Counters, paths: Option<&[String]>, object: &mut Object) -> Result<Option<String>> {
    let Some(mut known) = objects::by_uid(t, object.k, &object.u)? else { return Ok(None) };
    object.d.clone_from(&known.state.d);
    if known.state.is_dead() {
        // As in what announces it.
        return Ok(None);
    }
    let locked = holds_back(t, counters, &mut known)?;
    let mut held = match known.here_as() {
        Some(id) => snapshot::read(t, id, &known)?.map(|s| s.values).unwrap_or_default(),
        None => BTreeMap::new(),
    };
    let mut missed = None;
    let given: Vec<(&String, &Field)> = match paths {
        Some(paths) => paths.iter().filter_map(|path| known.state.f.get_key_value(path)).collect(),
        None => known.state.f.iter().collect(),
    };
    for (path, f) in given.into_iter().filter(|(path, f)| !f.x && !f.p && may_leave(&known, path, locked)) {
        let v = if f.l.is_some() { f.v.clone() } else { held.remove(path) }.unwrap_or(Value::Null);
        if Digest::of(&v) == f.h {
            object.f.insert(path.clone(), FieldValue { s: f.s, v, b: f.b.clone(), o: f.o.clone(), a: f.a.clone() });
        } else {
            missed = Some(path.clone());
        }
    }
    Ok(missed)
}
