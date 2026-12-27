//! The rows of `sync_state` and `sync_objects`: the counters of a transaction, and what is known of
//! each object.

use super::snapshot::Snapshot;
use crate::device_sync::stamp::{DeviceId, Stamp, next_clock};
use crate::device_sync::state::{Kind, ObjectState};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};

/// What the device is doing with the group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Nothing special.
    Steady,
    /// It reads the group for the first time: its own objects wait, and any deletion is asked.
    Joining,
    /// It has just read it whole for the first time: what is called the same is joined.
    Matching,
    /// Its database is an older copy: any deletion is asked.
    Restored,
}

impl Mode {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Mode::Steady => "",
            Mode::Joining => "joining",
            Mode::Matching => "matching",
            Mode::Restored => "restored",
        }
    }

    pub(super) fn parse(s: &str) -> Mode {
        [Mode::Joining, Mode::Matching, Mode::Restored].into_iter().find(|m| m.as_str() == s).unwrap_or(Mode::Steady)
    }

    /// Whether the first reading of the group is not over.
    pub(crate) fn is_first_reading(self) -> bool {
        matches!(self, Mode::Joining | Mode::Matching)
    }
}

/// An integer of SQLite as the counter it is.
fn count(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// A counter as an integer of SQLite (none reaches 2^63).
pub(super) fn integer(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// The sync's counters, read at the start of a transaction and written back at its end
/// ([`Counters::save`]).
#[derive(Debug)]
pub(super) struct Counters {
    pub device: DeviceId,
    /// What gives the values written here.
    pub(super) writer: DeviceId,
    /// The one that gave those written before `since`, in milliseconds.
    former: Option<DeviceId>,
    since: i64,
    /// All that was written here before that instant, in milliseconds, was told to another device.
    told_at: i64,
    pub epoch: String,
    pub mode: Mode,
    /// Deletions wait for the user's answer.
    pub held: bool,
    /// The last number given to an object.
    pub seq: u64,
    /// The greatest clock given or seen.
    clock: u64,
    /// See [`Counters::took_back`].
    taken_back: u64,
    /// Something was given here since this was read, or is told again: no other device says it.
    pub gave: bool,
    now_ms: i64,
    before: (u64, u64),
}

impl Counters {
    /// `None`: the sync is off.
    pub(super) fn load(t: &Connection) -> Result<Option<Counters>> {
        struct Row {
            device: String,
            writer: String,
            former: Option<String>,
            since: i64,
            told_at: i64,
            epoch: String,
            mode: Mode,
            held: bool,
            seq: u64,
            clock: u64,
            taken_back: u64,
        }
        let row = t
            .prepare_cached("SELECT device, writer, former, since, told_at, epoch, mode, held, seq, clock, taken_back FROM sync_state")?
            .query_row([], |r| {
                Ok(Row {
                    device: r.get(0)?,
                    writer: r.get(1)?,
                    former: r.get(2)?,
                    since: r.get(3)?,
                    told_at: r.get(4)?,
                    epoch: r.get(5)?,
                    mode: Mode::parse(r.get_ref(6)?.as_str()?),
                    held: r.get(7)?,
                    seq: count(r.get(8)?),
                    clock: count(r.get(9)?),
                    taken_back: count(r.get(10)?),
                })
            })
            .optional()?;
        let Some(Row { device, writer, former, since, told_at, epoch, mode, held, seq, clock, taken_back }) = row else {
            return Ok(None);
        };
        let id = |s: &str| DeviceId::parse(s).context("état de la synchronisation illisible");
        Ok(Some(Counters {
            device: id(&device)?,
            writer: id(&writer)?,
            former: former.as_deref().map(id).transpose()?,
            since,
            told_at,
            epoch,
            mode,
            held,
            seq,
            clock,
            taken_back,
            gave: false,
            now_ms: jiff::Timestamp::now().as_millisecond(),
            before: (seq, clock),
        }))
    }

    /// The one that gave the values before the database turned out to be an older copy, `-` when it never did.
    pub(super) fn former_name(&self) -> String {
        self.former.map_or_else(|| "-".into(), |id| id.to_string())
    }

    /// The stamp of what is given here now.
    pub(super) fn stamp(&mut self) -> Stamp {
        self.gave = true;
        self.clock = next_clock(self.clock, self.now_ms);
        Stamp { clock: self.clock, device: self.writer }
    }

    /// The stamp of what was written here at `at` (milliseconds; 0: now) over what was known of the object,
    /// whose greatest clock is `over`. Read later, it was given then: what another device wrote meanwhile
    /// comes after it, and so does what this one wrote since, when its database is an older copy.
    pub(super) fn stamp_of(&mut self, at: i64, over: u64) -> Stamp {
        if at <= 0 {
            return self.stamp();
        }
        self.gave = true;
        let clock = next_clock(over, at.min(self.now_ms));
        self.saw(clock);
        let device = self.former.filter(|_| at < self.since).unwrap_or(self.writer);
        Stamp { clock, device }
    }

    /// The stamp of what this device gives instead of a value whose clock is `over`, just after it: whatever a
    /// user gives, before hearing of it or not, is later.
    pub(super) fn stamp_after(&mut self, over: u64) -> Stamp {
        self.gave = true;
        let clock = next_clock(over, 0);
        self.saw(clock);
        Stamp { clock, device: self.writer }
    }

    /// The stamp of what takes the place of a value given at `was`, when nobody typed it: where something is now that its
    /// place cannot be, what is left of what quoted a sentence. That only follows from it ([`Stamp::follow`]): whatever a
    /// user gives, before hearing of it or not, is later, and whoever deleted the thing having seen that value does not
    /// miss this one. Every device gives it the same, however many times one follows from another.
    pub(super) fn stamp_instead_of(&mut self, was: Stamp) -> Stamp {
        self.gave = true;
        let last = if was.only_follows() { Stamp { clock: next_clock(was.clock, 0), ..was } } else { was };
        self.saw(last.clock);
        last.follow()
    }

    /// Whether what was given at `s` was given here, since the sync is on.
    pub(super) fn is_ours(&self, s: Stamp) -> bool {
        s.device == self.writer || Some(s.device) == self.former
    }

    /// The same, and no other device was told of it.
    pub(super) fn is_untold(&self, s: Stamp) -> bool {
        self.is_ours(s) && s.given().is_since(self.told_at)
    }

    /// `peer` is told how far this device's numbering goes as far as `next`, which is `all` there is, or not.
    pub(super) fn tells(&self, t: &Connection, peer: DeviceId, next: u64, all: bool) -> rusqlite::Result<()> {
        let further = t
            .prepare_cached(
                "INSERT INTO sync_peers (device, told) VALUES (?1, ?2) \
                 ON CONFLICT(device) DO UPDATE SET told=excluded.told WHERE told < excluded.told",
            )?
            .execute(params![peer.to_string(), integer(next)])?;
        if all && further > 0 {
            self.told_all(t)?;
        }
        Ok(())
    }

    /// Everything there is to tell was told.
    pub(super) fn told_all(&self, t: &Connection) -> rusqlite::Result<()> {
        // What was written meanwhile, and is not taken in yet, is not in it.
        t.prepare_cached("UPDATE sync_state SET told_at=(SELECT coalesce(min(?1, min(at)), ?1) FROM sync_dirty WHERE at > 0)")?
            .execute([self.now_ms])?;
        Ok(())
    }

    /// Another device's clock was seen: what is given here from now on comes after it.
    pub(super) fn saw(&mut self, clock: u64) {
        self.clock = self.clock.max(clock);
    }

    /// Something was taken out of an object: what this device wrote in the online space until now says too much.
    pub(super) fn took_back(&mut self) {
        self.seq += 1;
        self.taken_back = self.seq;
    }

    /// Does `what`, that gives stamps and tells nothing.
    pub(super) fn keeping_quiet<T>(&mut self, what: impl FnOnce(&mut Counters) -> T) -> T {
        let before = (self.seq, self.taken_back, self.gave);
        let done = what(self);
        (self.seq, self.taken_back, self.gave) = before;
        done
    }

    /// Writes back what was given and seen.
    pub(super) fn save(&mut self, t: &Connection) -> Result<()> {
        if self.before != (self.seq, self.clock) {
            t.prepare_cached("UPDATE sync_state SET seq=?1, clock=?2, taken_back=?3")?
                .execute([self.seq, self.clock, self.taken_back].map(integer))?;
            self.before = (self.seq, self.clock);
        }
        Ok(())
    }
}

/// What this device knows of an object, and its row here.
#[derive(Debug, Clone)]
pub(super) struct Known {
    /// Its row in `sync_objects`, `None` before it is written.
    row: Option<i64>,
    pub kind: Kind,
    pub uid: String,
    /// Its id in its own table; kept once it is gone (`here` false).
    pub local_id: Option<String>,
    pub here: bool,
    /// Deleted on this device since it was last read.
    pub gone: bool,
    /// Deleted on another device: to go at the end of the exchange.
    pub dying: bool,
    /// Something was given to it here while it was written: the other devices are to hear of it.
    pub news: bool,
    pub seq: u64,
    pub state: ObjectState,
    /// What this device read of it for itself, while the others are not to hear that it is here: it always was
    /// confidential, for one. `state` is blank then. Told one day, each of its values is as old as it is.
    own: Option<ObjectState>,
}

const COLUMNS: &str = "id, kind, uid, local_id, here, gone, dying, seq, state, own";

/// The state in the column `i`.
fn state_in(r: &Row<'_>, i: usize) -> rusqlite::Result<ObjectState> {
    let unreadable = |e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e));
    serde_json::from_str(r.get_ref(i)?.as_str()?).map_err(unreadable)
}

fn known_row(r: &Row<'_>) -> rusqlite::Result<Known> {
    let own = if r.get_ref(9)? == rusqlite::types::ValueRef::Null { None } else { Some(state_in(r, 9)?) };
    Ok(Known {
        row: Some(r.get(0)?),
        kind: Kind::parse(r.get_ref(1)?.as_str()?),
        uid: r.get(2)?,
        local_id: r.get(3)?,
        here: r.get(4)?,
        gone: r.get(5)?,
        dying: r.get(6)?,
        news: false,
        seq: count(r.get(7)?),
        state: state_in(r, 8)?,
        own,
    })
}

impl Known {
    /// An object nothing is known of yet.
    pub(super) fn new(kind: Kind, uid: String) -> Known {
        Known {
            row: None,
            kind,
            uid,
            local_id: None,
            here: false,
            gone: false,
            dying: false,
            news: false,
            seq: 0,
            state: ObjectState::default(),
            own: None,
        }
    }

    /// Its id as a number (every kind but a meeting's and a device's).
    pub(super) fn number(&self) -> Option<i64> {
        self.local_id.as_ref().and_then(|id| id.parse().ok())
    }

    /// The row of its own table that it means: its id, when it is there.
    pub(super) fn here_as(&self) -> Option<&str> {
        self.local_id.as_deref().filter(|_| self.here)
    }

    /// Its row is `id` from now on.
    pub(super) fn arrived(&mut self, id: String) {
        self.local_id = Some(id);
        self.here = true;
        self.gone = false;
    }

    /// What `now`, a reading of its row, says of the sentences that were exchanged.
    pub(super) fn remember(&mut self, now: &Snapshot) {
        if let Some(told) = &now.told {
            self.state.m = told.clone();
        }
    }

    /// Its row is no longer there.
    pub(super) fn left(&mut self) {
        self.here = false;
        self.gone = false;
        self.dying = false;
        self.own = None;
    }

    /// It gave up the day it claims: see [`ObjectState::claim_day`].
    pub(super) fn claim_day(&mut self, day: &str) {
        for state in std::iter::once(&mut self.state).chain(&mut self.own) {
            state.claim_day(day);
        }
    }

    /// The tables hold the day it claimed again: see [`ObjectState::holds_its_day`].
    pub(super) fn holds_its_day(&mut self) {
        for state in std::iter::once(&mut self.state).chain(&mut self.own) {
            state.holds_its_day();
        }
    }

    /// Whether it was read for this device alone.
    pub(super) fn is_apart(&self) -> bool {
        self.own.is_some()
    }

    /// What it was read as, for this device alone or not.
    #[cfg(test)]
    pub(super) fn read_as(&self) -> Option<&ObjectState> {
        self.own.as_ref().or(Some(&self.state).filter(|state| !state.is_unread()))
    }

    /// The others are not to hear that it is here: what was just read of it is for this device alone.
    pub(super) fn set_apart(&mut self) {
        let mut own = std::mem::take(&mut self.state);
        own.never_told();
        self.own = Some(own);
    }

    /// What was read of it for this device alone is what is known of it from now on: it is told, or read again. Whether
    /// there was something.
    pub(super) fn bring_out(&mut self) -> bool {
        let Some(own) = self.own.take() else { return false };
        (self.state.f, self.state.w, self.state.m) = (own.f, own.w, own.m);
        true
    }

    /// The retention of this device deletes its sentences: see [`ObjectState::leave_transcript`].
    pub(super) fn leave_transcript(&mut self) {
        for state in std::iter::once(&mut self.state).chain(&mut self.own) {
            state.leave_transcript(self.kind);
        }
    }

    /// Writes what is known. `changed`: something the other devices should hear of did.
    pub(super) fn save(&mut self, t: &Connection, counters: &mut Counters, changed: bool) -> Result<()> {
        // Deleted elsewhere, it stayed for a value whoever deleted it had not seen: that one is over now.
        self.dying |= self.here && self.state.is_dead();
        if std::mem::take(&mut self.news) | self.state.take_along() || changed {
            counters.seq += 1;
            self.seq = counters.seq;
        }
        counters.saw(self.state.latest_clock());
        let pending = self.state.is_pending();
        let state = serde_json::to_string(&self.state)?;
        if !self.state.is_unread() {
            // The others hear of it.
            self.own = None;
        }
        let own = self.own.as_ref().map(serde_json::to_string).transpose()?;
        if self.row.is_none() {
            // A text of the object that names it had its name remembered (`ids::linked_uid`).
            self.row = t
                .prepare_cached("SELECT id FROM sync_objects WHERE kind=?1 AND uid=?2")?
                .query_row([self.kind.as_str(), self.uid.as_str()], |r| r.get(0))
                .optional()?;
        }
        match self.row {
            Some(row) => {
                t.prepare_cached(
                    "UPDATE sync_objects SET local_id=?1, here=?2, gone=?3, dying=?4, pending=?5, seq=?6, state=?7, own=?8 WHERE id=?9",
                )?
                .execute(params![
                    self.local_id,
                    self.here,
                    self.gone,
                    self.dying,
                    pending,
                    integer(self.seq),
                    state,
                    own,
                    row
                ])?;
            }
            None => {
                t.prepare_cached(
                    "INSERT INTO sync_objects (local_id, here, gone, dying, pending, seq, state, own, kind, uid) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )?
                .execute(params![
                    self.local_id,
                    self.here,
                    self.gone,
                    self.dying,
                    pending,
                    integer(self.seq),
                    state,
                    own,
                    self.kind.as_str(),
                    self.uid
                ])?;
                self.row = Some(t.last_insert_rowid());
            }
        }
        Ok(())
    }
}

/// What is known of the object named `uid`. One whose name alone is remembered (a link to it was read
/// once it was gone) counts, with a blank state.
pub(super) fn by_uid(t: &Connection, kind: Kind, uid: &str) -> Result<Option<Known>> {
    Ok(t.prepare_cached(&format!("SELECT {COLUMNS} FROM sync_objects WHERE kind=?1 AND uid=?2"))?
        .query_row([kind.as_str(), uid], known_row)
        .optional()?)
}

/// What is known of the object whose row is `id`.
pub(super) fn by_local(t: &Connection, kind: Kind, id: &str) -> Result<Option<Known>> {
    Ok(t.prepare_cached(&format!("SELECT {COLUMNS} FROM sync_objects WHERE kind=?1 AND local_id=?2 AND here=1"))?
        .query_row([kind.as_str(), id], known_row)
        .optional()?)
}

/// The objects `filter` (an SQL condition, with what follows it) selects.
pub(super) fn select(t: &Connection, filter: &str, params: impl rusqlite::Params) -> Result<Vec<Known>> {
    let mut st = t.prepare_cached(&format!("SELECT {COLUMNS} FROM sync_objects WHERE {filter}"))?;
    let rows = st.query_map(params, known_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
