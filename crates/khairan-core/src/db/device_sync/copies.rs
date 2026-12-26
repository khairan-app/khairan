//! A database that is an older copy of itself: a backup put back, or a file restored by the system. The
//! other devices know what was written after the copy was made, and it does not.
//!
//! It is seen when the database is opened, by its file; or else by what another device says it read, or by the
//! files this one has in the online space, or has there no more. From then on, all is told again under another
//! numbering, and what is written here is given by another writer: no text of the other devices is taken for an
//! earlier one of the same.

use super::objects::integer;
use super::{OFF, ids, space};
use crate::db::Db;
use crate::device_sync::space::now;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{Place, epoch_in_names};
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// What `sync_state.file` says in a copy made by Khairan: no file is called that.
const COPY: &str = "copy";

/// What tells the file of a database from any other one, a copy of it included; moved or renamed, it stays
/// the same. `None`: the system does not say.
pub(super) fn identity(path: &Path) -> Option<String> {
    let file = std::fs::metadata(path).ok()?;
    let created = file.created().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map(|at| at.as_nanos());
    #[cfg(unix)]
    let number = Some(std::os::unix::fs::MetadataExt::ino(&file));
    // Windows gives no number a program can rely on.
    #[cfg(not(unix))]
    let number: Option<u64> = None;
    match (number, created) {
        (None, None) => None,
        (number, created) => Some(format!("{:x}-{:x}", number.unwrap_or(0), created.unwrap_or(0))),
    }
}

/// The database at `path` has just been made from another one: whenever it is opened, it is an older copy.
pub(in crate::db) fn mark_copy(path: &Path) -> Result<()> {
    let copy = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    // A version without the sync may have written it.
    let knows: bool = copy.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name = 'sync_state')", [], |r| r.get(0))?;
    if knows {
        copy.execute("UPDATE sync_state SET file=?1", [COPY])?;
    }
    Ok(())
}

/// The database at `path` is being opened, the sync on. Whether its file is not the one it was in: it is an older copy.
pub(super) fn recognize(c: &Connection, path: &Path) -> rusqlite::Result<bool> {
    let Some(file) = identity(path) else { return Ok(false) };
    let known = |c: &Connection| c.query_row("SELECT file FROM sync_state", [], |r| r.get::<_, String>(0));
    if known(c)? == file {
        return Ok(false);
    }
    // Another process may be opening it too.
    let t = Transaction::new_unchecked(c, TransactionBehavior::Immediate)?;
    let was = known(&t)?;
    // Never opened from a file: nothing to compare.
    let is_older = was != file && !was.is_empty();
    if is_older {
        tracing::warn!("sync: this database is a copy put in the place of the one the other devices know");
        put_back(&t, jiff::Timestamp::now().as_millisecond(), now())?;
    }
    t.execute("UPDATE sync_state SET file=?1", [&file])?;
    t.commit()?;
    Ok(is_older)
}

/// This database is an older copy. All is told again under another numbering, that starts at `now` (seconds since 1970), what
/// the others deleted since is asked about, and what is written from the instant `since` on is another writer's.
fn put_back(t: &Connection, since: i64, now: u64) -> rusqlite::Result<()> {
    t.execute(
        "UPDATE sync_state SET epoch=?1, mode=CASE WHEN mode IN ('joining', 'matching') THEN 'joining' ELSE 'restored' END, former=writer, writer=?2, since=?3",
        params![super::new_epoch(now), DeviceId::random().to_string(), since],
    )?;
    t.execute("UPDATE sync_peers SET told=0", [])?;
    Ok(())
}

/// When the numbering `epoch` started, in seconds since 1970, as its name says ([`super::new_epoch`]). `None`: it was named before
/// names said so.
fn start_of(epoch: &str) -> Option<u64> {
    epoch.split_once('-')?.1.parse().ok()
}

/// What had just been made when the database was last written goes by its name from now on. In an older copy, which
/// nothing may tell yet, the other devices know it by that name, and so does its file in a linked folder.
pub(super) fn name_what_was_made(c: &Connection) -> rusqlite::Result<()> {
    let made: Vec<(Kind, String)> = c
        .prepare("SELECT kind, id FROM sync_dirty WHERE made > 0")?
        .query_map([], |r| Ok((Kind::parse(r.get_ref(0)?.as_str()?), r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if made.is_empty() {
        return Ok(());
    }
    // Another process may be writing.
    let t = Transaction::new_unchecked(c, TransactionBehavior::Immediate)?;
    for (kind, id) in made {
        ids::uid_of(&t, kind, &id)?;
    }
    t.commit()
}

impl Db {
    /// `read` is how far `peer` says it read this device. Further than it was ever told, this database is an
    /// older copy of the one it knew. Whether it was so.
    pub(crate) fn sync_met(&self, peer: DeviceId, read: Option<&Place>) -> Result<bool> {
        self.with_sync(|t, counters| {
            let Some(read) = read.filter(|r| r.epoch == counters.epoch) else { return Ok(false) };
            let told: Option<i64> =
                t.prepare_cached("SELECT told FROM sync_peers WHERE device=?1")?.query_row([peer.to_string()], |r| r.get(0)).optional()?;
            let older = integer(read.next) > told.unwrap_or(0);
            if older {
                // Since when, nothing says: what was not told yet may have been written on the copy.
                put_back(t, 0, now())?;
            }
            Ok(older)
        })?
        .context(OFF)
    }

    /// The files of this device in the online space are `there`, each with its number and the start of the name of its
    /// numbering, at `now` (seconds since 1970): what those this database does not know say of it. `since`: when this
    /// app first looked; from then on, it knows all it writes.
    pub(crate) fn space_met_own_files(&self, there: &[(u64, u32)], now: u64, since: Option<u64>) -> Result<OwnFiles> {
        self.with_sync(|t, counters| {
            let mut unknown = Vec::new();
            for (written, epoch) in there {
                let known = "SELECT EXISTS (SELECT 1 FROM sync_space_own WHERE written=?1)";
                if !t.prepare_cached(known)?.query_row([integer(*written)], |r| r.get(0))? {
                    unknown.push((*written, *epoch));
                }
            }
            if since.is_some_and(|since| unknown.iter().any(|(written, _)| since <= *written)) {
                return Ok(OwnFiles::Twice);
            }
            // A numbering that came after the present one, or more of this one: this database never got that far. One that
            // came before is what it was until it was put back.
            let present = epoch_in_names(&counters.epoch);
            let first: Option<i64> = t
                .prepare_cached("SELECT min(written) FROM sync_space_own WHERE epoch IS ?1 AND lost=0")?
                .query_row([present], |r| r.get(0))?;
            // The clock may have gone back since it started.
            let start = start_of(&counters.epoch).map(integer).into_iter().chain(first).min();
            let is_later = |(written, epoch): &(u64, u32)| Some(*epoch) == present || start.is_some_and(|start| start < integer(*written));
            let is_older = unknown.iter().any(is_later);
            if is_older {
                put_back(t, 0, now)?;
            }
            for (written, epoch) in unknown {
                space::note_file(t, (written, epoch), true, Some(now))?;
            }
            Ok(if is_older { OwnFiles::Later } else { OwnFiles::Known })
        })?
        .context(OFF)
    }

    /// What this device said in the online space under its present numbering is not all there. Files that were there went:
    /// they were lost, or a later state of this database took them away, and the other devices read further than it knows.
    /// All is told again. Whether it was so: otherwise none was there yet.
    pub(crate) fn space_lost_own_files(&self) -> Result<bool> {
        self.with_sync(|t, counters| {
            let were_there = "SELECT EXISTS (SELECT 1 FROM sync_space_own WHERE epoch IS ?1 AND seen IS NOT NULL)";
            let were_there: bool = t.prepare_cached(were_there)?.query_row([epoch_in_names(&counters.epoch)], |r| r.get(0))?;
            if were_there {
                put_back(t, 0, now())?;
            }
            Ok(were_there)
        })?
        .context(OFF)
    }
}

/// What the files of this device in the online space say of its database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnFiles {
    /// Nothing it did not know: it wrote them, or did before it was put back to an older copy.
    Known,
    /// Some were written by a later state of it, that it is an older copy of: all is told again.
    Later,
    /// Some were written since the app started, and not by it: a copy of the database is at work elsewhere.
    Twice,
}
