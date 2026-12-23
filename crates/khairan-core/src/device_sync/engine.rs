//! The engine on this device's own database: what the ways of exchanging ask of it, in the
//! transactions it takes, and what each of them tells the rest of the core.

use super::exchange::Engine;
use super::stamp::DeviceId;
use super::wire::{Object, Page, Place, Want, WantedFile};
use crate::db::Db;
use crate::db::device_sync::{Applied, SLICE};
use crate::inbound::device_sync as checked;
use anyhow::Result;

/// What the engine needs of the core.
pub(crate) trait Host: Send + Sync {
    fn db(&self) -> &Db;

    /// The language of the names given here (the copy of a note two devices wrote).
    fn lang(&self) -> &str;

    /// A transaction that changed `what` is committed: the interface is to hear of it, the AI runs that
    /// read something now withdrawn stop, and the contents no attachment names any more go.
    fn applied(&self, what: Applied);
}

/// The engine on the database of `H`.
#[derive(Debug)]
pub(crate) struct Stored<H>(pub H);

impl<H: Host> Stored<H> {
    fn tell(&self) -> impl FnMut(Applied) + '_ {
        |what| {
            if !what.is_empty() {
                self.0.applied(what);
            }
        }
    }
}

impl<H: Host> Engine for Stored<H> {
    fn place(&self) -> Result<Place> {
        self.0.db().sync_place()
    }

    fn met(&self, peer: DeviceId, read: Option<&Place>) -> Result<()> {
        if self.0.db().sync_met(read)? {
            tracing::warn!("sync: device {peer} knew a later state of this one, which was put back to an older copy");
        }
        Ok(())
    }

    fn read_so_far(&self, peer: DeviceId) -> Result<Option<Place>> {
        self.0.db().sync_read_so_far(peer)
    }

    fn set_read(&self, peer: DeviceId, at: &Place) -> Result<()> {
        self.0.db().sync_set_read(peer, at)
    }

    fn changes(&self, since: Option<&Place>, limit: usize) -> Result<Page> {
        // What was written here until now is told too.
        while self.0.db().capture_changes(SLICE)?.unwrap_or(false) {}
        self.0.db().sync_changes(since, limit)
    }

    fn missing(&self, page: &Page) -> Result<Vec<Want>> {
        self.0.db().sync_missing(&checked::page(page))
    }

    fn values(&self, wants: &[Want], max_bytes: usize) -> Result<Vec<Object>> {
        self.0.db().sync_values(wants, max_bytes)
    }

    fn apply(&self, objects: &[Object]) -> Result<()> {
        self.0.db().sync_apply(&checked::objects(objects), self.0.lang(), &mut self.tell())
    }

    fn finish(&self) -> Result<()> {
        self.0.db().sync_finish(self.0.lang(), &mut self.tell())
    }

    fn wanted_files(&self, limit: usize) -> Result<Vec<WantedFile>> {
        self.0.db().sync_wanted_files(limit)
    }

    fn file(&self, sha256: &str) -> Result<Option<Vec<u8>>> {
        crate::memo_files::for_device(self.0.db(), sha256)
    }

    fn store_file(&self, sha256: &str, content: &[u8]) -> Result<()> {
        let applied = crate::memo_files::from_device(self.0.db(), sha256, content, self.0.lang())?;
        self.tell()(applied);
        Ok(())
    }
}
