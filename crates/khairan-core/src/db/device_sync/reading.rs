//! What this device tells the others: how far its numbering goes, what changed since a place in it, and
//! the values they ask for.
//!
//! The lock of an object is read in the transaction that reads what is sent, and an object written
//! meanwhile is taken in first: nothing leaves under a stamp that is not its own, nor from what was
//! made confidential a moment before.

use super::OFF;
use super::capture;
use super::objects::{self, Counters, Known, Mode, integer};
use super::snapshot;
use crate::db::Db;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::{Kind, SECRET, TRASHED};
use crate::device_sync::value::Digest;
use crate::device_sync::wire::{FieldValue, Object, Page, Place, Want};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::collections::BTreeMap;

impl Db {
    /// How far this device's numbering goes.
    pub(crate) fn sync_place(&self) -> Result<Place> {
        self.with_sync(|_, counters| Ok(Place { epoch: counters.epoch.clone(), next: counters.seq }))?.context(OFF)
    }

    /// `read` is how far another device says it read this one. Further than its numbering goes, this
    /// database is an older copy of the one it knew: everything is told again under another name, and
    /// what the others deleted since is asked about. Whether it was so.
    pub(crate) fn sync_met(&self, read: Option<&Place>) -> Result<bool> {
        self.with_sync(|t, counters| {
            let older = read.is_some_and(|r| r.epoch == counters.epoch && r.next > counters.seq);
            if older {
                let mode = if counters.mode == Mode::Joining { Mode::Joining } else { Mode::Restored };
                t.execute("UPDATE sync_state SET epoch=?1, mode=?2", params![super::new_epoch(), mode.as_str()])?;
            }
            Ok(older)
        })?
        .context(OFF)
    }

    /// How far this device read `peer`.
    pub(crate) fn sync_read_so_far(&self, peer: DeviceId) -> Result<Option<Place>> {
        self.with(|c| {
            c.prepare_cached("SELECT epoch, next FROM sync_peers WHERE device=?1 AND epoch <> ''")?
                .query_row([peer.to_string()], |r| Ok(Place { epoch: r.get(0)?, next: u64::try_from(r.get::<_, i64>(1)?).unwrap_or(0) }))
                .optional()
        })
    }

    pub(crate) fn sync_set_read(&self, peer: DeviceId, at: &Place) -> Result<()> {
        self.with(|c| {
            c.prepare_cached(
                "INSERT INTO sync_peers (device, epoch, next) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(device) DO UPDATE SET epoch=excluded.epoch, next=excluded.next \
                 WHERE (epoch, next) IS NOT (excluded.epoch, excluded.next)",
            )?
            .execute(params![peer.to_string(), at.epoch, integer(at.next)])
        })?;
        Ok(())
    }

    /// The objects changed after `since`, `limit` at most; from the first one when `since` is of another
    /// numbering.
    pub(crate) fn sync_changes(&self, since: Option<&Place>, limit: usize) -> Result<Page> {
        self.with_sync(|t, counters| {
            let since = integer(since.filter(|s| s.epoch == counters.epoch).map_or(0, |s| s.next));
            let changed = objects::select(t, "seq > ?1 ORDER BY seq LIMIT ?2", params![since, i64::try_from(limit)?])?;
            let next = changed.last().map_or(counters.seq, |k| k.seq);
            let left: i64 =
                t.prepare_cached("SELECT count(*) FROM sync_objects WHERE seq > ?1")?.query_row([integer(next)], |r| r.get(0))?;
            let mut headers = Vec::with_capacity(changed.len());
            for mut known in changed {
                let locked = holds_back(t, counters, &mut known)?;
                let header = known.state.header(known.kind, &known.uid, |path| may_leave(known.kind, path, locked));
                if header.d.is_some() || !header.f.is_empty() {
                    headers.push(header);
                }
            }
            Ok(Page {
                epoch: counters.epoch.clone(),
                objects: headers,
                // The last page goes to the end of the numbering, whatever its last number is.
                next: if left == 0 { counters.seq } else { next },
                left: u64::try_from(left)?,
            })
        })?
        .context(OFF)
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
                let object = object(t, counters, want)?;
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
        None => known.state.f.get(SECRET).is_some_and(|f| !f.h.is_none()),
    };
    if locked && known.here && !known.state.w {
        known.state.w = true;
        known.save(t, counters, false)?;
    }
    Ok(locked)
}

/// Whether the value at `path` may be told: of what is locked, only its lock and that it went to the
/// trash. A folder has no lock of its own: nothing at all.
fn may_leave(kind: Kind, path: &str, locked: bool) -> bool {
    !locked || (kind != Kind::Folder && (path == SECRET || path == TRASHED))
}

/// What is asked by `want`: what there is to give of it.
fn object(t: &Connection, counters: &mut Counters, want: &Want) -> Result<Object> {
    let mut object = Object { k: want.k, u: want.u.clone(), all: want.all, d: None, f: BTreeMap::new() };
    let here = match objects::by_uid(t, want.k, &want.u)? {
        // Deleted here meanwhile: the next page says so.
        Some(known) if known.gone => return Ok(object),
        Some(known) => known.here_as().map(String::from),
        None => return Ok(object),
    };
    if let Some(id) = &here {
        let before: Option<bool> = t
            .prepare_cached("SELECT before FROM sync_dirty WHERE kind=?1 AND id=?2")?
            .query_row([want.k.as_str(), id], |r| r.get(0))
            .optional()?;
        if let Some(before) = before {
            capture::capture(t, counters, want.k, id, before)?;
        }
    }
    let Some(mut missed) = give(t, counters, want, &mut object)? else { return Ok(object) };
    if let Some(id) = &here {
        // Nothing said it was written, and it does not say what it did: taken in as it is now.
        capture::capture(t, counters, want.k, id, false)?;
        object.f.clear();
        match give(t, counters, want, &mut object)? {
            Some(again) => missed = again,
            None => return Ok(object),
        }
    }
    tracing::warn!("sync: a {} does not hold the value it is known by ({})", want.k.as_str(), missed.split('/').next().unwrap_or(""));
    Ok(object)
}

/// Adds to `object` the values `want` asks for that may leave. The path of one that is not what is known of
/// it, if any.
fn give(t: &Connection, counters: &mut Counters, want: &Want, object: &mut Object) -> Result<Option<String>> {
    let Some(mut known) = objects::by_uid(t, want.k, &want.u)? else { return Ok(None) };
    object.d.clone_from(&known.state.d);
    let locked = holds_back(t, counters, &mut known)?;
    let mut held = match known.here_as() {
        Some(id) => snapshot::read(t, known.kind, id, &known.uid)?.map(|s| s.values).unwrap_or_default(),
        None => BTreeMap::new(),
    };
    let mut missed = None;
    for path in want.p.iter().filter(|p| may_leave(want.k, p, locked)) {
        let Some(f) = known.state.f.get(path).filter(|f| !f.x && !f.p) else { continue };
        let v = if f.l.is_some() { f.v.clone() } else { held.remove(path) }.unwrap_or(Value::Null);
        if Digest::of(&v) == f.h {
            object.f.insert(path.clone(), FieldValue { s: f.s, v, b: f.b.clone(), o: f.o.clone() });
        } else {
            missed = Some(path.clone());
        }
    }
    Ok(missed)
}
