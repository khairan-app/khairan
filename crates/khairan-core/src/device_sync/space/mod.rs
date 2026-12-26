//! The online space (D-023): the devices of a group exchange through encrypted files in a folder that an online drive
//! (iCloud Drive, Google Drive, OneDrive, Dropbox, Nextcloud…) keeps on each computer. They need not be on at the same
//! time, nor reach each other.
//!
//! It is a letter box. Each device writes, in a folder of its own, the objects it would give another one that asks;
//! to read that folder is to read the device as it was when it wrote its last file, with the same
//! [`pull`](super::exchange::pull) as over the direct way.
//!
//! The drive is trusted with nothing but the files: it sees when they are written, how large they are and how many
//! devices there are. It may be late, bring files in any order, in part, or not at all: nothing here waits for it,
//! and nothing is deduced from a file that is not there.
//!
//! The format is in `docs/contracts.md` §10.
//!
//! - [`folder`], [`names`], [`record`], [`seal`]: what is where, what each file says, and what seals it.
//! - [`disk`]: how files are written, read and removed.
//! - [`writing`], [`contents`]: what this device puts there, and takes away.
//! - [`reading`]: what the others wrote.
//! - [`joining`]: a computer that joins the group by the space alone.
//! - [`services`]: the online drives of this computer.
//!
//! # How it is used
//!
//! One thread calls [`Space::read`] every few seconds, then [`Space::write`] a moment after a change, or
//! [`Space::check`] at the start and every hour. Once it is [`SpaceError::Missing`], the space is opened again: the
//! folder may have been emptied, or moved. A pass that is cut anywhere goes on from what it had done.

mod contents;
mod disk;
mod error;
mod folder;
mod joining;
mod names;
mod reading;
mod record;
mod seal;
mod services;
mod writing;

#[cfg(test)]
#[path = "killed_tests.rs"]
mod killed;
#[cfg(test)]
mod perf_tests;
#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod testing;

pub(crate) use error::SpaceError;
pub(crate) use folder::root_in;
pub(crate) use joining::{Joined, join};
pub(crate) use services::{choices, service_of};

use super::engine::{Host, Stored};
use super::exchange::Progress;
use super::identity::Group;
use super::stamp::DeviceId;
use crate::db::device_sync::space::InSpace;
use crate::db::device_sync::{OFF, OwnFiles};
use anyhow::{Result, bail};
use names::{Files, Part};
use record::{Limits, Record};
use seal::Keys;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long what failed is left alone, unless it changes: a file that is there and does not open, a device something
/// of which could not be saved.
const AGAIN: Duration = Duration::from_secs(5 * 60);

/// The folder of the online space, opened for this device's group.
pub(crate) struct Space {
    /// Khairan's own folder, in the one the user picked.
    root: PathBuf,
    keys: Keys,
    limits: Limits,
    /// Held for as long as something is read or written: one thing at a time.
    memory: Mutex<Memory>,
}

/// What is remembered from one use to the next, while the app runs. The times are in seconds since 1970.
#[derive(Debug, Default)]
struct Memory {
    /// What says whose space it is, as it was when it was read.
    marker: disk::State,
    /// When this app first looked at the files of its own device.
    since: Option<u64>,
    /// The files that are there and did not open, by their place: as they were then, and when that was.
    shut: BTreeMap<String, (disk::State, u64)>,
    /// The devices something of which could not be saved: how many objects, the last file of theirs then, and when
    /// that was.
    left_out: BTreeMap<DeviceId, (usize, Option<Part>, u64)>,
    /// The contents of attachments (their SHA-256) that are this device's to write and that it does not have yet.
    owed: BTreeSet<String>,
    /// The codes that were answered, by the place of what asked: each is good for one computer.
    answered: BTreeSet<String>,
}

/// Whose space is in the folder `dir` the user picked: the id of a group. `None`: nobody's.
///
/// # Errors
///
/// Those of [`SpaceError`]: the folder is not there, or what it holds cannot be read.
pub(crate) fn group_in(dir: &Path) -> Result<Option<String>> {
    folder::group_of(&root_in(dir)?)
}

/// One use of the space.
struct Visit<'a, H> {
    space: &'a Space,
    engine: &'a Stored<H>,
    memory: MutexGuard<'a, Memory>,
    /// This device, as its database says when the visit starts.
    own: InSpace,
}

impl Space {
    /// Opens the space in the folder the user picked, and makes it when there is none.
    ///
    /// # Errors
    ///
    /// Those of [`SpaceError`], as every method of the space.
    pub(crate) fn open(dir: &Path, group: &Group) -> Result<Space> {
        let keys = Keys::of(group)?;
        let root = root_in(dir)?;
        match folder::group_of(&root)? {
            Some(id) if id == group.id => {}
            Some(_) => return Err(SpaceError::OtherGroup.into()),
            None => folder::make(&root, &keys)?,
        }
        Ok(Space { root, keys, limits: Limits::USUAL, memory: Mutex::default() })
    }

    /// Reads what the other devices wrote since the last time.
    ///
    /// # Errors
    ///
    /// [`LeftOut`](super::exchange::LeftOut) when all that is there was read, but some of it could not be saved.
    pub(crate) fn read<H: Host>(&self, engine: &Stored<H>, progress: &mut dyn FnMut(Progress)) -> Result<()> {
        self.visit(engine)?.read(progress)
    }

    /// Writes what this device's files do not say yet. Whether a file was written.
    pub(crate) fn write<H: Host>(&self, engine: &Stored<H>) -> Result<bool> {
        self.visit(engine)?.write()
    }

    /// At the start and every hour, once the others were read: what is to be written again, and what is to go. Whether a
    /// file was written.
    pub(crate) fn check<H: Host>(&self, engine: &Stored<H>) -> Result<bool> {
        self.visit(engine)?.check()
    }

    /// The devices that have files in the space.
    pub(crate) fn devices(&self) -> Result<Vec<DeviceId>> {
        folder::devices(&self.root)
    }

    /// Deletes everything there: the group it was opened for never was.
    pub(crate) fn erase(&self) -> Result<()> {
        folder::erase(&self.root)
    }

    /// This device leaves the group: its own `removed` is already in the database. The last one deletes the space.
    pub(crate) fn leave<H: Host>(&self, engine: &Stored<H>) -> Result<()> {
        self.visit(engine)?.leave()
    }

    fn remembered(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts using the space, when it is still there and the group's.
    fn visit<'a, H: Host>(&'a self, engine: &'a Stored<H>) -> Result<Visit<'a, H>> {
        let mut memory = self.remembered();
        let marker = disk::state_of(&self.root.join(names::MARKER));
        // Two drives may each have had one before they met: another group's may take its place at any time.
        if marker.is_none() || marker != memory.marker {
            match folder::group_of(&self.root)? {
                Some(id) if id == self.keys.group() => memory.marker = marker,
                Some(_) => return Err(SpaceError::OtherGroup.into()),
                None => return Err(SpaceError::Missing.into()),
            }
        }
        let own = engine.db()?.space_state()?;
        if own.group != self.keys.group() {
            bail!(OFF);
        }
        let mut visit = Visit { space: self, engine, memory, own };
        visit.know_own_files()?;
        Ok(visit)
    }
}

impl<H: Host> Visit<'_, H> {
    /// Files of this device that its database does not know come from a later state of it, or from a copy of it that is
    /// at work.
    fn know_own_files(&mut self) -> Result<()> {
        let there: Vec<(u64, u32)> = self.own_files()?.parts().map(|part| (part.written, part.epoch)).collect();
        let met = self.engine.db()?.space_met_own_files(&there, now(), self.memory.since)?;
        match met {
            OwnFiles::Known => {}
            OwnFiles::Later => {
                tracing::warn!("online space: this device wrote files its database does not know: it was put back to an older copy");
                self.own = self.engine.db()?.space_state()?;
            }
            OwnFiles::Twice => return Err(SpaceError::Twice.into()),
        }
        self.memory.since.get_or_insert_with(now);
        Ok(())
    }

    /// The files of `device`, as their names say.
    fn files_of(&self, device: DeviceId) -> Result<Files> {
        folder::files_of(&self.space.root, device)
    }

    fn own_files(&self) -> Result<Files> {
        self.files_of(self.own.device)
    }

    /// What `device` wrote as `part`; `None`: it is not all there, or it is not that.
    fn open(&mut self, device: DeviceId, part: Part) -> Option<Record> {
        let place = names::place_of(device, part);
        let bytes = self.read_sealed(&place, record::MAX_BYTES)?;
        let plain = self.space.keys.open_record(&place, &bytes);
        let record = plain.and_then(|plain| Record::from_bytes(&plain).ok()).filter(|record| record.is(device, part));
        if record.is_none() {
            self.shut(&place);
        }
        record
    }

    /// The bytes of the sealed file at `place`, unless it was there just the same a moment ago and did not open.
    fn read_sealed(&mut self, place: &str, max: u64) -> Option<Vec<u8>> {
        if self.is_shut(place) {
            return None;
        }
        let bytes = disk::read(&disk::within(&self.space.root, place), max);
        if bytes.is_none() {
            self.shut(place);
        }
        bytes
    }

    /// The file at `place` does not open: it is not whole yet, it went, or something else took its place.
    fn shut(&mut self, place: &str) {
        let state = disk::state_of(&disk::within(&self.space.root, place));
        if state.is_some() {
            tracing::warn!("online space: a file does not open yet: {place}");
        }
        self.memory.shut.insert(place.to_string(), (state, now()));
    }

    fn is_shut(&self, place: &str) -> bool {
        self.memory
            .shut
            .get(place)
            .is_some_and(|(state, at)| is_left_alone(*at) && *state == disk::state_of(&disk::within(&self.space.root, place)))
    }
}

/// The time, in seconds since 1970.
pub(crate) fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    #[cfg(test)]
    let now = now.saturating_add_signed(testing::waited());
    now
}

/// Whether what failed at `at`, in seconds since 1970, is not to be tried again yet. (Of a time to come, the clock was
/// set back since.)
fn is_left_alone(at: u64) -> bool {
    now().abs_diff(at) < AGAIN.as_secs()
}

/// Whether `at`, in seconds since 1970, is more than `age` ago.
fn is_past(at: u64, age: Duration) -> bool {
    now().saturating_sub(at) > age.as_secs()
}
