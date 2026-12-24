//! What was written here, taken in: the objects [`super::tracking`] marked are read, and what differs
//! from what is known of them was given now, by this device.

use super::derived::end_of;
use super::objects::{self, Counters, Known, Mode};
use super::snapshot::{self, Snapshot};
use super::{folders, ids, meetings};
use crate::db::Db;
use crate::device_sync::stamp::Stamp;
use crate::device_sync::state::Kind;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Row};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The kinds in the order they are read: an object comes after those it may be in.
const ORDER: [Kind; 5] = [Kind::Device, Kind::Project, Kind::Folder, Kind::Note, Kind::Meeting];

/// Objects looked up at once.
const AT_ONCE: i64 = 50;

/// What [`Db::capture_changes`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Captured {
    /// The other devices are to hear of some of it.
    pub news: bool,
    /// Some is left to take in.
    pub left: bool,
}

/// Something written here since the last time.
enum Written {
    /// Deleted for good.
    Gone(Box<Known>),
    Marked {
        kind: Kind,
        id: String,
    },
}

impl Db {
    /// Takes in what was written here since the last time, for about `budget` (one object at least).
    /// `None`: the sync is off.
    pub(crate) fn capture_changes(&self, budget: Duration) -> Result<Option<Captured>> {
        let start = Instant::now();
        self.with_sync(|t, counters| {
            let (before, mut read) = (counters.seq, false);
            loop {
                let written = written(t, counters.mode)?;
                if written.is_empty() {
                    return Ok(Captured { news: counters.seq != before, left: false });
                }
                for w in written {
                    if read && start.elapsed() >= budget {
                        return Ok(Captured { news: counters.seq != before, left: true });
                    }
                    match w {
                        Written::Gone(mut known) => {
                            let news = take_deletion(counters, &mut known);
                            known.save(t, counters, news)?;
                        }
                        Written::Marked { kind, id } => capture(t, counters, kind, &id)?,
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
    // A meeting that is not finished stays marked, and one of which something arrived meanwhile, when nothing was read
    // of it, until the two meet (`Work::retry`).
    let finished = format!(
        "AND (d.kind <> 'meeting' OR NOT ({} OR EXISTS (SELECT 1 FROM sync_objects o WHERE o.kind = 'meeting' AND o.local_id = d.id \
         AND o.here = 1 AND json_type(o.state, '$.q') IS NOT NULL AND coalesce(json_type(o.state, '$.f'), json_type(o.state, '$.d')) IS NULL)))",
        meetings::is_busy_sql("d.id")
    );
    let mut st = t.prepare_cached(&format!("SELECT id FROM sync_dirty d WHERE kind=?1 {known} {finished} LIMIT ?2"))?;
    for kind in ORDER {
        let marked = st
            .query_map((kind.as_str(), AT_ONCE, !mode.is_first_reading()), |r| Ok(Written::Marked { kind, id: r.get(0)? }))?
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
    /// Written at that instant, in milliseconds (0: just now).
    Written(i64),
    /// Before the sync knew it: each value since the instant it was given.
    Before,
    /// Before anything else: whatever another device says replaces it.
    Always,
    /// It only follows from what another device did then.
    With(Stamp),
}

/// Takes the row `id` of the object, as the tables hold it (`now`), into what is known. Whether there
/// is something to tell.
pub(super) fn take_in(counters: &mut Counters, known: &mut Known, id: &str, now: &Snapshot, since: Since) -> bool {
    let kind = known.kind;
    if now.locked {
        known.state.keep_back(kind, |s| counters.is_untold(s));
    }
    let read = now.reading();
    let took_back = known.state.says_too_much(kind, &read);
    let left = known.state.follow(kind, &read);
    if took_back || left {
        counters.took_back();
    }
    let (mut stamp, over) = (None, known.state.latest_clock());
    let of_the_text = |path: &str, s: Stamp| if kind.is_text(path) { s.of_text(&read.of(path)) } else { s };
    let was: HashMap<String, Stamp> = match since {
        Since::With(_) => known.state.f.iter().map(|(path, f)| (path.clone(), f.s)).collect(),
        Since::Written(_) | Since::Before | Since::Always => HashMap::new(),
    };
    let news = known.state.notice(kind, &read, |path| match since {
        // As old as that is. Later, it would undo what was given there since, or bring back a meeting deleted since.
        Since::With(at) if !kind.is_text(path) => match was.get(path) {
            // What is there instead depends on what was, which may not be the same on every device.
            Some(s) if now.values.contains_key(path) => s.follow(),
            Some(s) => end_of(*s, counters, Some(at)),
            None => at.follow(),
        },
        Since::With(_) => *stamp.get_or_insert_with(|| counters.stamp()),
        Since::Written(at) => *stamp.get_or_insert_with(|| counters.stamp_of(at, over)),
        Since::Before => of_the_text(path, now.before(path)),
        Since::Always => of_the_text(path, Stamp::before(0, 0)),
    });
    known.arrived(id.to_string());
    known.remember(now);
    news | left | std::mem::take(&mut known.state.r)
}

/// The object `known`, whose row is `id`, as the user of this device left it: `None` when it is not there any
/// more.
pub(super) fn written_here(t: &Connection, id: &str, known: &Known) -> rusqlite::Result<Option<Snapshot>> {
    let now = snapshot::read(t, id, known)?;
    if now.as_ref().is_some_and(|n| n.worth) && folders::settle_around(t, known.kind, id)? {
        return snapshot::read(t, id, known);
    }
    Ok(now)
}

/// Reads the object `id` and takes in what differs from what is known of it.
pub(super) fn capture(t: &Connection, counters: &mut Counters, kind: Kind, id: &str) -> Result<()> {
    // Its name comes from what was noted of it.
    let Some(uid) = ids::uid_of(t, kind, id)? else {
        unmark(t, kind, id)?;
        return Ok(());
    };
    let mut known = match objects::by_uid(t, kind, &uid)? {
        Some(known) => known,
        None => Known::new(kind, uid),
    };
    if known.state.is_unread() && !known.state.q.is_empty() {
        // See [`written`].
        return Ok(());
    }
    let mark = unmark(t, kind, id)?.unwrap_or_default();
    let Some(now) = written_here(t, id, &known)? else { return Ok(()) };
    if known.state.is_blank() && !now.worth {
        return Ok(());
    }
    // The same thing was received, and waits for something: the two meet at the end of the next
    // exchange (`Work::retry`).
    if !known.here && !known.state.is_blank() && !known.state.is_dead() {
        return Ok(());
    }
    let since = match known.state.is_unread() {
        true if mark.before => Since::Before,
        true => Since::Written(mark.at),
        false => mark.since(),
    };
    let news = take_in(counters, &mut known, id, &now, since);
    known.save(t, counters, news)
}

/// What [`super::tracking`] noted of an object written here.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Mark {
    /// It was there when the sync was turned on, and was not read since.
    pub before: bool,
    /// When it was last written, in milliseconds; 0: nobody knows.
    pub at: i64,
    /// It was made since the sync was turned on.
    pub made: bool,
    /// All that was written only follows from what another device did then ([`super::tracking::follow_from`]).
    follows: Option<Stamp>,
}

impl Mark {
    fn of(r: &Row<'_>) -> rusqlite::Result<Mark> {
        let follows: Option<String> = r.get(3)?;
        Ok(Mark { before: r.get(0)?, at: r.get(1)?, made: r.get(2)?, follows: follows.as_deref().and_then(Stamp::parse) })
    }

    /// Since when an object that was read before holds what was written.
    pub(super) fn since(self) -> Since {
        self.follows.map_or(Since::Written(self.at), Since::With)
    }
}

/// The object `id` is read: only what is written from now on counts. What was noted, when it had been written.
pub(super) fn unmark(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<Option<Mark>> {
    t.prepare_cached("DELETE FROM sync_dirty WHERE kind=?1 AND id=?2 RETURNING before, at, made > 0, follows")?
        .query_row([kind.as_str(), id], Mark::of)
        .optional()
}
