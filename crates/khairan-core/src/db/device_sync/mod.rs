//! The sync between the user's own devices, in the database (D-023, `docs/contracts.md` §10): the only
//! place that reads the ordinary tables for the other devices, and that writes what they send.
//!
//! Nothing here runs, and no table has a row, until the user turns the sync on.
//!
//! - [`tracking`]: how a change made here is seen;
//! - [`ids`], [`links`]: the names things have on every device, alone and in the texts of notes;
//! - [`objects`]: what is known of each object;
//! - [`snapshot`], with [`devices`], [`projects`], [`folders`], [`notes`] and [`meetings`] ([`sentences`],
//!   [`notepad`], [`outcomes`]): what the tables hold of it;
//! - [`capture`]: what was written here, taken in;
//! - [`reading`]: what this device tells the others;
//! - [`apply`], with [`conflicts`], [`deletions`], [`derived`], [`files`] and [`waits`]: what they tell,
//!   written here;
//! - [`joining`]: the first time the group is read;
//! - [`copies`]: a database put back to an older copy;
//! - [`mirrors`], [`past`]: the folders of Markdown files that several of the devices keep;
//! - [`space`]: what the online space asks;
//! - [`group`]: the devices of the group, for what connects them;
//! - [`waiting`]: what no other device was told of yet.

mod ais;
mod apply;
mod asks;
mod capture;
mod conflicts;
mod copies;
mod days;
mod deletions;
mod derived;
mod devices;
mod elsewhere;
mod files;
mod folders;
pub(crate) mod group;
mod ids;
mod joining;
mod links;
mod meetings;
mod mirrors;
mod notepad;
mod notes;
mod objects;
mod outcomes;
mod past;
mod projects;
mod questions;
mod reading;
mod sentences;
mod snapshot;
pub(crate) mod space;
mod tracking;
pub(crate) mod waiting;
mod waits;

#[cfg(test)]
mod ais_tests;
#[cfg(test)]
mod apply_tests;
#[cfg(test)]
mod asks_tests;
#[cfg(test)]
mod capture_tests;
#[cfg(test)]
mod claims_tests;
#[cfg(test)]
mod copies_tests;
#[cfg(test)]
mod day_tests;
#[cfg(test)]
mod deletions_tests;
#[cfg(test)]
mod documents_tests;
#[cfg(test)]
mod elsewhere_tests;
#[cfg(test)]
pub(crate) mod files_tests;
#[cfg(test)]
mod group_tests;
#[cfg(test)]
mod joining_tests;
#[cfg(test)]
mod linked_tests;
#[cfg(test)]
mod links_tests;
#[cfg(test)]
mod locks_tests;
#[cfg(test)]
mod meeting_apply_tests;
#[cfg(test)]
mod meeting_import_tests;
#[cfg(test)]
mod meeting_lock_tests;
#[cfg(test)]
mod meeting_merge_tests;
#[cfg(test)]
mod meeting_reading_tests;
#[cfg(test)]
mod meeting_sentences_tests;
#[cfg(test)]
pub(crate) mod meeting_testing;
#[cfg(test)]
mod mirrors_copies_tests;
#[cfg(test)]
mod mirrors_files_tests;
#[cfg(test)]
mod mirrors_rules_tests;
#[cfg(test)]
mod mirrors_taking_tests;
#[cfg(test)]
mod mirrors_tests;
#[cfg(test)]
mod past_tests;
#[cfg(test)]
pub(crate) mod perf_tests;
#[cfg(test)]
mod places_tests;
#[cfg(test)]
mod questions_tests;
#[cfg(test)]
pub(crate) mod random_tests;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tracking_tests;
#[cfg(test)]
mod untold_tests;
#[cfg(test)]
mod versions_tests;
#[cfg(test)]
pub(crate) mod world;

pub(crate) use apply::{Applied, SLICE};
pub(crate) use asks::Settled;
pub(crate) use copies::OwnFiles;
pub(super) use copies::mark_copy;
pub(in crate::db) use days::leave_the_trash;
pub(crate) use elsewhere::{Elsewhere, Shown};
pub(crate) use mirrors::{Claim, KeptFolders, Written};
pub(crate) use past::{Past, Said};
pub(crate) use questions::{Put, Questions};
pub(super) use sentences::about_to_purge;

use super::Db;
use crate::device_sync::space::now;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use anyhow::Result;
use objects::{Counters, Mode};
use rusqlite::{Connection, Transaction, params};
use std::path::Path;
use std::time::{Duration, Instant};

/// What a device exchanges, and does for the others. Raised when a version reads something the ones before it left aside:
/// the other devices are then read again from the start. Each device says the one of its version: what a version does for
/// another device that asks it is not asked of one of a lower level, and the user reads which one to update (see
/// [`asks::LEVEL`]).
pub(crate) const FORMAT_LEVEL: i64 = 7;

/// A transaction that kept the database this long is followed by a [`BREATH`].
const LONG: Duration = Duration::from_millis(10);
/// Long enough for a thread that waits for the database to wake up and take it.
const BREATH: Duration = Duration::from_millis(2);

/// What is only true of the group this device is in.
const OF_THE_GROUP: [&str; 10] = [
    "sync_state",
    "sync_dirty",
    "sync_waits",
    "sync_devices",
    "sync_peers",
    "sync_space_own",
    "sync_space_read",
    "sync_space_unnamed",
    "sync_note_past",
    "meetings_elsewhere",
];

/// The sync was turned off while something was exchanged.
pub(crate) const OFF: &str = "la synchronisation est arrêtée";

/// The sync as it is turned on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NewSync<'a> {
    pub group: &'a str,
    pub device: DeviceId,
    /// The device's public key, in hexadecimal.
    pub key: &'a str,
    /// What the user reads on the other devices.
    pub name: &'a str,
    /// The group is another device's: it is read whole before anything of this one is said.
    pub joining: bool,
    /// The device that showed the code, when this one joins its group.
    pub host: Option<group::Described<'a>>,
    /// It joins by the online space: the number of the last file the host wrote there, that is to be read first.
    pub host_file: Option<u64>,
}

/// The sync, as it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyncState {
    pub group: String,
    pub device: DeviceId,
    pub mode: Mode,
    /// Deletions wait for the user's answer.
    pub held: bool,
}

/// Follows the changes made on the connection `c`, when the sync is on. Each time the database at `path` is
/// opened.
pub(super) fn follow(c: &Connection, path: &Path) -> rusqlite::Result<()> {
    if tracking::is_on(c)? {
        let is_older = copies::recognize(c, path)?;
        copies::name_what_was_made(c)?;
        tracking::start(c)?;
        tracking::catch_up(c)?;
        read_again(c)?;
        say_the_level(c)?;
        if is_older && let Err(e) = capture::read_an_older_copy(c) {
            // The user has all there is all the same: what was written last is read later.
            tracing::error!("sync: what an older copy of the database holds could not be read: {e:#}");
        }
    }
    Ok(())
}

/// The name of the note `id` on every device, given now when it has none. `None`: it is not there.
pub(super) fn note_name(t: &Connection, id: i64) -> rusqlite::Result<Option<String>> {
    ids::uid_of(t, Kind::Note, &id.to_string())
}

/// The version before this one left aside what it did not know: the other devices are read again from
/// the start, the first time this one opens the database.
fn read_again(c: &Connection) -> rusqlite::Result<()> {
    if c.execute("UPDATE sync_state SET level=?1 WHERE level < ?1", [FORMAT_LEVEL])? > 0 {
        c.execute("UPDATE sync_peers SET epoch='', next=0", [])?;
        c.execute("UPDATE sync_space_read SET epoch='', next=0", [])?;
        // What this version says that the one before did not: the days of the notes it had read already.
        c.execute("INSERT INTO sync_dirty (kind, id) SELECT 'note', id FROM memos WHERE day IS NOT NULL ON CONFLICT DO NOTHING", [])?;
    }
    Ok(())
}

/// The other devices are to hear what this version exchanges, when it is not the one that wrote this database last.
fn say_the_level(c: &Connection) -> rusqlite::Result<()> {
    let own = "UPDATE sync_devices SET level=?1 WHERE id=(SELECT device FROM sync_state) AND level IS NOT ?1";
    c.execute(own, [FORMAT_LEVEL])?;
    Ok(())
}

/// Everything is about to be deleted: no change is followed any more, and nothing is remembered.
pub(super) fn forget(c: &Connection) -> rusqlite::Result<()> {
    tracking::stop(c)?;
    for table in ["sync_objects", "sync_items"].iter().chain(&OF_THE_GROUP) {
        c.execute(&format!("DELETE FROM {table}"), [])?;
    }
    Ok(())
}

/// Leaves the group: what is here stays, with its names (linked again, it is the same thing), and so
/// do the names of what is gone, that texts still hold.
fn leave(c: &Connection) -> Result<()> {
    mirrors::leave(c)?;
    questions::leave(c)?;
    tracking::stop(c)?;
    for table in OF_THE_GROUP {
        c.execute(&format!("DELETE FROM {table}"), [])?;
    }
    c.execute_batch(
        "DELETE FROM sync_objects WHERE here = 1 OR local_id IS NULL;
         UPDATE sync_objects SET state = '{}', seq = 0, gone = 0, dying = 0, pending = 0;",
    )?;
    Ok(())
}

impl Db {
    /// Turns the sync on: everything there is, is to be read, and every change from now on is
    /// followed. A group already joined is left.
    pub(crate) fn start_device_sync(&self, new: NewSync<'_>) -> Result<()> {
        // By batches, the database free between two of them.
        while breathe(|| self.tx(|t| ids::name_after_what_they_are(t, new.group)))? {}
        self.try_tx(|t| {
            // What was created meanwhile.
            while ids::name_after_what_they_are(t, new.group)? {}
            leave(t)?;
            t.execute(
                "INSERT INTO sync_state (id, group_id, device, writer, epoch, level, mode, file) VALUES (1, ?1, ?2, ?2, ?3, ?4, ?5, ?6)",
                params![
                    new.group,
                    new.device.to_string(),
                    new_epoch(now()),
                    FORMAT_LEVEL,
                    if new.joining { Mode::Joining } else { Mode::Steady }.as_str(),
                    self.path().and_then(copies::identity).unwrap_or_default(),
                ],
            )?;
            tracking::mark_all(t, true)?;
            // Before the changes are followed: it is for the host itself to say what it is.
            if let Some(host) = &new.host {
                group::insert(t, host)?;
                new.host_file.map(|file| space::wait_for(t, host.id, file)).transpose()?;
            }
            tracking::start(t)?;
            t.execute(
                "INSERT INTO sync_devices (id, key, name, added_at, level) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![new.device.to_string(), new.key, new.name, crate::now_iso(), FORMAT_LEVEL],
            )?;
            Ok(())
        })
    }

    /// Turns the sync off. Nothing the user has changes.
    pub(crate) fn stop_device_sync(&self) -> Result<()> {
        self.try_tx(|t| leave(t))
    }

    /// The sync, `None` when it is off.
    pub(crate) fn device_sync_state(&self) -> Result<Option<SyncState>> {
        self.with_sync(|t, counters| {
            let group = t.query_row("SELECT group_id FROM sync_state", [], |r| r.get(0))?;
            Ok(SyncState { group, device: counters.device, mode: counters.mode, held: counters.held })
        })
    }

    /// Runs `f` in a transaction, with the counters of the sync, saved after it. `None`: the sync is
    /// off.
    fn with_sync<R>(&self, f: impl FnOnce(&Transaction<'_>, &mut Counters) -> Result<R>) -> Result<Option<R>> {
        breathe(|| {
            self.try_tx(|t| {
                let Some(mut counters) = Counters::load(t)? else { return Ok(None) };
                let r = f(t, &mut counters)?;
                counters.save(t)?;
                Ok(Some(r))
            })
        })
    }
}

/// Runs the transaction `f`. After a long one, whoever waits for the database has it before the next:
/// the connection's lock goes to whoever asks first, and a thread that asks for it again at once would
/// keep it from all the others for as long as an exchange lasts.
fn breathe<R>(f: impl FnOnce() -> R) -> R {
    let start = Instant::now();
    let r = f();
    if start.elapsed() >= LONG {
        std::thread::sleep(BREATH);
    }
    r
}

/// A new name for the numbering of the objects, that starts at `now` (seconds since 1970): it ends with it.
fn new_epoch(now: u64) -> String {
    format!("{}-{now}", uuid::Uuid::new_v4().simple())
}
