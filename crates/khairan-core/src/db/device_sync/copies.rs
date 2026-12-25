//! A database that is an older copy of itself: a backup put back, or a file restored by the system. The
//! other devices know what was written after the copy was made, and it does not.
//!
//! It is seen when the database is opened, by its file; or else by what another device says it read. From
//! then on, all is told again under another numbering, and what is written here is given by another writer:
//! no text of the other devices is taken for an earlier one of the same.

use super::objects::integer;
use super::{OFF, ids};
use crate::db::Db;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::Place;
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

/// The database at `path` is being opened, the sync on: whether its file is the one it was in.
pub(super) fn recognize(c: &Connection, path: &Path) -> rusqlite::Result<()> {
    let Some(file) = identity(path) else { return Ok(()) };
    let known = |c: &Connection| c.query_row("SELECT file FROM sync_state", [], |r| r.get::<_, String>(0));
    if known(c)? == file {
        return Ok(());
    }
    // Another process may be opening it too.
    let t = Transaction::new_unchecked(c, TransactionBehavior::Immediate)?;
    let was = known(&t)?;
    if was != file {
        // Never opened from a file: nothing to compare.
        if !was.is_empty() {
            tracing::warn!("sync: this database is a copy put in the place of the one the other devices know");
            put_back(&t, jiff::Timestamp::now().as_millisecond())?;
        }
        t.execute("UPDATE sync_state SET file=?1", [&file])?;
    }
    t.commit()
}

/// This database is an older copy. All is told again under another numbering, what the others deleted since
/// is asked about, and what is written from the instant `since` on is another writer's.
fn put_back(t: &Connection, since: i64) -> rusqlite::Result<()> {
    t.execute(
        "UPDATE sync_state SET epoch=?1, mode=CASE WHEN mode IN ('joining', 'matching') THEN 'joining' ELSE 'restored' END, former=writer, writer=?2, since=?3",
        params![super::new_epoch(), DeviceId::random().to_string(), since],
    )?;
    t.execute("UPDATE sync_peers SET told=0", [])?;
    Ok(())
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
                put_back(t, 0)?;
            }
            Ok(older)
        })?
        .context(OFF)
    }
}
