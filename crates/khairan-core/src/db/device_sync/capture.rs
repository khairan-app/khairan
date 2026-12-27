//! What was written here, taken in: the objects [`super::tracking`] marked are read, and what differs
//! from what is known of them was given now, by this device.

use super::derived::following;
use super::objects::{self, Counters, Known, Mode};
use super::snapshot::{self, Snapshot};
use super::{days, folders, ids, meetings, past};
use crate::db::Db;
use crate::device_sync::stamp::Stamp;
use crate::device_sync::state::Kind;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use std::time::{Duration, Instant};

/// The kinds in the order they are read: an object comes after those it may be in.
const ORDER: [Kind; 5] = [Kind::Device, Kind::Project, Kind::Folder, Kind::Note, Kind::Meeting];

/// Objects looked up at once.
const AT_ONCE: i64 = 50;

/// What [`Db::capture_changes`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Captured {
    /// The other devices are to hear of some of it.
    pub news: bool,
    /// Some is left to take in.
    pub left: bool,
    /// The rows of the notes that were given a day, or gave one up.
    pub days: Vec<i64>,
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
                    // What changed may give a day to another note.
                    let days = if read { days::choose(t, counters)? } else { Vec::new() };
                    return Ok(Captured { news: counters.seq != before, left: false, days });
                }
                for w in written {
                    if read && start.elapsed() >= budget {
                        return Ok(Captured { news: counters.seq != before, left: true, days: Vec::new() });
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

    /// What was just imported from a file is read at once, as old as the file ([`Snapshot::of_the_file`]): read with
    /// what the user changes in it, that would be as old.
    pub(in crate::db) fn read_what_was_imported(&self, project: Option<i64>, meetings: &[&str]) {
        let project = project.map(|id| (Kind::Project, id.to_string()));
        for (kind, id) in project.into_iter().chain(meetings.iter().map(|id| (Kind::Meeting, id.to_string()))) {
            let read = self.with_sync(|t, counters| {
                // See [`written`]: a meeting goes by the name its file gives it.
                if counters.mode.is_first_reading() && kind == Kind::Project { Ok(()) } else { note(t, counters, kind, &id) }
            });
            if let Err(e) = read {
                // It is here all the same, and read later.
                tracing::error!("sync: what was imported could not be read: {e:#}");
            }
        }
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
    if let Some(told) = &now.told {
        known.state.forget_unheard(told);
    }
    let took_back = known.state.says_too_much(kind, &read);
    let left = known.state.follow(kind, &read);
    if took_back || left {
        counters.took_back();
    }
    let (mut stamp, over, is_new) = (None, known.state.latest_clock(), known.state.is_unread());
    let of_the_text = |path: &str, s: Stamp| if kind.is_text(path) { s.of_text(&read.of(path)) } else { s };
    let rewritten = known.state.rewritten(kind, &read);
    let held = std::mem::take(&mut known.state.c);
    let news = known.state.notice(kind, &read, |path, was| {
        if let Some((_, s)) = held.get(path).filter(|(h, _)| *h == read.of(path)) {
            return *s;
        }
        let nobody_typed_it = (read.fell_out && kind.place() == Some(path)) || rewritten.contains(path);
        if let Some(was) = was.filter(|_| nobody_typed_it) {
            return counters.stamp_instead_of(was);
        }
        if let Some(at) = now.was_written_at(path).filter(|_| was.is_none() && !is_new) {
            return counters.stamp_of(at, 0);
        }
        let s = match since {
            Since::With(at) if !kind.is_text(path) => following(at, was, counters),
            Since::With(_) => *stamp.get_or_insert_with(|| counters.stamp()),
            // The same file may be imported on another computer, and what it says be changed there meanwhile.
            Since::Written(at) => match now.of_the_file(path).filter(|_| is_new) {
                Some(s) => of_the_text(path, s),
                None => {
                    let s = *stamp.get_or_insert_with(|| counters.stamp_of(at, over));
                    // An older copy of this database may say it whole, as old.
                    if read.whole.contains_key(path) { s.follow() } else { s }
                }
            },
            Since::Before => of_the_text(path, now.before(path)),
            Since::Always => of_the_text(path, Stamp::before(0, 0)),
        };
        if was.is_none() { now.first_given(path, s) } else { s }
    });
    known.arrived(id.to_string());
    known.remember(now);
    news | left | std::mem::take(&mut known.state.r)
}

/// The same, of an object that another device heard of or tells of now (`told`), or that the user would look for on another
/// device. Nobody hears that any other is here (it always was confidential, or in the trash): it is read for this device
/// alone.
pub(super) fn take_in_or_apart(counters: &mut Counters, known: &mut Known, id: &str, now: &Snapshot, since: Since, told: bool) -> bool {
    if told || now.worth {
        return take_in(counters, known, id, now, since);
    }
    let gave = counters.gave;
    take_in(counters, known, id, now, since);
    // Not to the others: nothing of it was told, nor is.
    counters.gave = gave;
    known.set_apart();
    false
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
    let told = !known.state.is_blank();
    known.bring_out();
    let Some(mut now) = written_here(t, id, &known)? else { return Ok(()) };
    now.fell_out = mark.fell_out;
    if kind == Kind::Note {
        past::keep(t, id, &now)?;
    }
    // The same thing was received, and waits for something: the two meet at the end of the next
    // exchange (`Work::retry`).
    if !known.here && told && !known.state.is_dead() {
        return Ok(());
    }
    let since = if known.state.is_unread() { mark.untold_since() } else { mark.since() };
    let news = take_in_or_apart(counters, &mut known, id, &now, since, told);
    known.save(t, counters, news)
}

/// The database that `c` opened is an older copy of itself: what had just been written in it is read at once. Read with
/// what is written from now on, all of it would be as new, and take the place of what the other devices wrote since.
pub(super) fn read_an_older_copy(c: &Connection) -> Result<()> {
    // Another process may be writing.
    let t = Transaction::new_unchecked(c, TransactionBehavior::Immediate)?;
    let Some(mut counters) = Counters::load(&t)? else { return Ok(()) };
    if counters.mode.is_first_reading() {
        // See [`written`].
        return Ok(());
    }
    for kind in ORDER {
        let marked = t
            .prepare("SELECT id FROM sync_dirty WHERE kind=?1 AND before=0")?
            .query_map([kind.as_str()], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        for id in marked {
            if kind == Kind::Meeting && meetings::is_busy(&t, &id)? {
                note(&t, &mut counters, kind, &id)?;
            } else {
                capture(&t, &mut counters, kind, &id)?;
            }
        }
    }
    counters.save(&t)?;
    Ok(t.commit()?)
}

/// Remembers what the object `id` holds: it is told the next time it is read, with what is written in it until then, and
/// only that is of then.
fn note(t: &Connection, counters: &mut Counters, kind: Kind, id: &str) -> Result<()> {
    let Some(uid) = ids::uid_of(t, kind, id)? else { return Ok(()) };
    let mut known = objects::by_uid(t, kind, &uid)?.unwrap_or_else(|| Known::new(kind, uid));
    if known.is_apart() {
        return Ok(());
    }
    let (Some(mark), Some(now)) = (mark_of(t, kind, id)?, written_here(t, id, &known)?) else { return Ok(()) };
    if known.state.is_unread() {
        let told = !known.state.is_blank();
        known.state.r = take_in_or_apart(counters, &mut known, id, &now, mark.untold_since(), told);
    } else {
        // The others may ask for it before then: they are given what it was the last time it was read.
        let mut then = known.clone();
        counters.keeping_quiet(|counters| take_in(counters, &mut then, id, &now, mark.since()));
        let is_known = |path: &String, s: Stamp| known.state.f.get(path).is_some_and(|f| f.s == s);
        let written = then.state.f.into_iter().filter(|(path, f)| !is_known(path, f.s));
        known.state.c = written.map(|(path, f)| (path, (f.h, f.s))).collect();
    }
    known.save(t, counters, false)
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
    /// What it was in was deleted, and the user did not move it since.
    pub fell_out: bool,
}

impl Mark {
    fn of(r: &Row<'_>) -> rusqlite::Result<Mark> {
        let follows: Option<String> = r.get(3)?;
        let follows = follows.as_deref().and_then(Stamp::parse);
        Ok(Mark { before: r.get(0)?, at: r.get(1)?, made: r.get(2)?, follows, fell_out: r.get(4)? })
    }

    /// Since when an object that was read before holds what was written.
    pub(super) fn since(self) -> Since {
        self.follows.map_or(Since::Written(self.at), Since::With)
    }

    /// Since when one that was not holds what it does.
    fn untold_since(self) -> Since {
        if self.before { Since::Before } else { Since::Written(self.at) }
    }
}

/// What was noted of the object `id`, written since it was last read.
fn mark_of(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<Option<Mark>> {
    t.prepare_cached("SELECT before, at, made > 0, follows, fell_out FROM sync_dirty WHERE kind=?1 AND id=?2")?
        .query_row([kind.as_str(), id], Mark::of)
        .optional()
}

/// The object `id` is read: only what is written from now on counts. What was noted, when it had been written.
pub(super) fn unmark(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<Option<Mark>> {
    t.prepare_cached("DELETE FROM sync_dirty WHERE kind=?1 AND id=?2 RETURNING before, at, made > 0, follows, fell_out")?
        .query_row([kind.as_str(), id], Mark::of)
        .optional()
}
