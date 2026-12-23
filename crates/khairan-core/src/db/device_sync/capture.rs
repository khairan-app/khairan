//! What was written here, taken in: the objects [`super::tracking`] marked are read, and what differs
//! from what is known of them was given now, by this device.

use super::objects::{self, Counters, Known, Mode};
use super::snapshot::{self, Snapshot};
use super::{folders, ids};
use crate::db::Db;
use crate::device_sync::stamp::Stamp;
use crate::device_sync::state::Kind;
use anyhow::Result;
use rusqlite::Connection;
use std::time::{Duration, Instant};

/// The kinds in the order they are read: an object comes after those it may be in.
const ORDER: [Kind; 4] = [Kind::Device, Kind::Project, Kind::Folder, Kind::Note];

/// Objects looked up at once.
const AT_ONCE: i64 = 50;

/// Something written here since the last time.
enum Written {
    /// Deleted for good.
    Gone(Box<Known>),
    Marked {
        kind: Kind,
        id: String,
        /// It was there when the sync was turned on, and was not read since.
        before: bool,
    },
}

impl Db {
    /// Takes in what was written here since the last time, for about `budget` (one object at least).
    /// Whether some is left; `None`: the sync is off.
    pub(crate) fn capture_changes(&self, budget: Duration) -> Result<Option<bool>> {
        let start = Instant::now();
        self.with_sync(|t, counters| {
            let mut read = false;
            loop {
                let written = written(t, counters.mode)?;
                if written.is_empty() {
                    return Ok(false);
                }
                for w in written {
                    if read && start.elapsed() >= budget {
                        return Ok(true);
                    }
                    match w {
                        Written::Gone(mut known) => {
                            let news = take_deletion(counters, &mut known);
                            known.save(t, counters, news)?;
                        }
                        Written::Marked { kind, id, before } => capture(t, counters, kind, &id, before)?,
                    }
                    read = true;
                }
            }
        })
    }
}

/// The next things to read, none when there is nothing left.
fn written(t: &Connection, mode: Mode) -> Result<Vec<Written>> {
    let gone = objects::select(t, "gone = 1 LIMIT ?1", [AT_ONCE])?;
    if !gone.is_empty() {
        return Ok(gone.into_iter().map(|k| Written::Gone(Box::new(k))).collect());
    }
    // The first time the group is read, what it does not know yet waits: some of it may be the same
    // things.
    let known = "AND (?3 OR kind = 'device' OR EXISTS (SELECT 1 FROM sync_objects o \
                 WHERE o.kind = d.kind AND o.local_id = d.id AND o.here = 1 AND o.state <> '{}'))";
    let mut st = t.prepare_cached(&format!("SELECT id, before FROM sync_dirty d WHERE kind=?1 {known} LIMIT ?2"))?;
    for kind in ORDER {
        let marked = st
            .query_map((kind.as_str(), AT_ONCE, mode != Mode::Joining), |r| Ok(Written::Marked { kind, id: r.get(0)?, before: r.get(1)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !marked.is_empty() {
            return Ok(marked);
        }
    }
    Ok(Vec::new())
}

/// The object was deleted for good here. One the others never heard of leaves no trace but its name.
/// Whether there is something to tell.
pub(super) fn take_deletion(counters: &mut Counters, known: &mut Known) -> bool {
    let told = !known.state.is_blank();
    if told {
        known.state.bury(counters.stamp());
    }
    known.left();
    told
}

/// Since when what the tables hold of an object was there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Since {
    /// Written just now.
    Now,
    /// Before the sync knew it: each value since the instant it was given.
    Before,
    /// Before anything else: whatever another device says replaces it.
    Always,
}

/// Takes the row `id` of the object, as the tables hold it (`now`), into what is known. Whether there
/// is something to tell.
pub(super) fn take_in(counters: &mut Counters, known: &mut Known, id: &str, now: &Snapshot, since: Since) -> bool {
    let mut stamp = None;
    let news = known.state.notice(known.kind, &now.reading(), |path| match since {
        Since::Now => *stamp.get_or_insert_with(|| counters.stamp()),
        Since::Before => now.before(path),
        Since::Always => Stamp::before(0, 0),
    });
    known.arrived(id.to_string());
    news
}

/// The object `id`, as the user of this device left it: `None` when it is not there any more.
pub(super) fn written_here(t: &Connection, kind: Kind, id: &str, uid: &str) -> rusqlite::Result<Option<Snapshot>> {
    let now = snapshot::read(t, kind, id, uid)?;
    if now.as_ref().is_some_and(|n| n.worth) {
        folders::open_around(t, kind, id)?;
    }
    Ok(now)
}

/// Reads the object `id` and takes in what differs from what is known of it. `before`: it was there
/// before the sync.
pub(super) fn capture(t: &Connection, counters: &mut Counters, kind: Kind, id: &str, before: bool) -> Result<()> {
    unmark(t, kind, id)?;
    let Some(uid) = ids::uid_of(t, kind, id)? else { return Ok(()) };
    let Some(now) = written_here(t, kind, id, &uid)? else { return Ok(()) };
    let mut known = match objects::by_uid(t, kind, &uid)? {
        Some(known) => known,
        None => Known::new(kind, uid),
    };
    if known.state.is_blank() && !now.worth {
        return Ok(());
    }
    // The same thing was received, and waits for something: the two meet at the end of the next
    // exchange (`Work::retry`).
    if !known.here && !known.state.is_blank() && !known.state.is_dead() {
        return Ok(());
    }
    let since = if before && known.state.is_blank() { Since::Before } else { Since::Now };
    let news = take_in(counters, &mut known, id, &now, since);
    known.save(t, counters, news)
}

/// The object `id` was read: only what is written from now on counts.
pub(super) fn unmark(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<()> {
    t.prepare_cached("DELETE FROM sync_dirty WHERE kind=?1 AND id=?2")?.execute([kind.as_str(), id])?;
    Ok(())
}
