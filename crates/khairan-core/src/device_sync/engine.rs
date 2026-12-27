//! The engine on this device's own database: what the ways of exchanging ask of it, in the
//! transactions it takes, and what each of them tells the rest of the core.

use super::exchange::{Engine, LeftOut, Shut, Source};
use super::later::Later;
use super::stamp::DeviceId;
use super::wire::{Object, Page, Place, Want, WantedFile};
use crate::db::Db;
use crate::db::device_sync::{Applied, SLICE};
use crate::inbound::device_sync as checked;
use anyhow::Result;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};

/// How long what was written here is read before another device is told: it waits, but not for ever, and
/// hears of the rest the next time.
const CATCH_UP: Duration = Duration::from_secs(5);

/// What the engine needs of the core.
pub(crate) trait Host: Send + Sync {
    fn db(&self) -> &Db;

    /// The language of the names given here (the copy of a note two devices wrote).
    fn lang(&self) -> &'static str;

    /// A transaction that changed `what` is committed: the interface is to hear of it, the AI runs that
    /// read something now withdrawn stop, and the contents no attachment names any more go.
    fn applied(&self, what: Applied);
}

impl<H: Host> Host for Arc<H> {
    fn db(&self) -> &Db {
        (**self).db()
    }

    fn lang(&self) -> &'static str {
        (**self).lang()
    }

    fn applied(&self, what: Applied) {
        (**self).applied(what);
    }
}

/// The engine on the database of `H`, for the group this device is in.
#[derive(Debug)]
pub(crate) struct Stored<H> {
    pub host: H,
    later: Option<Arc<Later>>,
    /// Taken by each call for as long as it lasts.
    shut: RwLock<bool>,
    /// Something was given here ([`Stored::had_news`]).
    news: AtomicBool,
}

/// The database, while the engine is not shut.
pub(super) struct Open<'a> {
    db: &'a Db,
    _shut: RwLockReadGuard<'a, bool>,
}

impl Deref for Open<'_> {
    type Target = Db;

    fn deref(&self) -> &Db {
        self.db
    }
}

impl<H: Host> Stored<H> {
    pub(crate) fn new(host: H) -> Stored<H> {
        Stored { host, later: None, shut: RwLock::new(false), news: AtomicBool::new(false) }
    }

    /// The same, where the contents of attachments come when `later` says.
    pub(super) fn with_later(self, later: Option<Arc<Later>>) -> Stored<H> {
        Stored { later, ..self }
    }

    /// Nothing is read nor written any more, once the calls under way are over: this device leaves the
    /// group, and an exchange that goes on must not write in the one it joins.
    pub(crate) fn shut(&self) {
        *self.shut.write().unwrap_or_else(|e| e.into_inner()) = true;
    }

    pub(super) fn db(&self) -> Result<Open<'_>> {
        let shut = self.shut.read().unwrap_or_else(|e| e.into_inner());
        if *shut {
            return Err(Shut.into());
        }
        Ok(Open { db: self.host.db(), _shut: shut })
    }

    /// Takes in what was written here until now, for the others to hear of it, for `most` at most. Whether
    /// some is left.
    pub(super) fn take_in(&self, most: Duration) -> Result<bool> {
        let start = Instant::now();
        match self.db()?.sync_meet_finished(self.host.lang(), &mut self.tell()) {
            // Tried again at the end of the next exchange, which says it.
            Err(e) if e.is::<LeftOut>() => {}
            met => met?,
        }
        loop {
            let taken = self.db()?.capture_changes(SLICE)?.unwrap_or_default();
            if taken.news {
                self.news.store(true, Ordering::SeqCst);
            }
            if !taken.days.is_empty() {
                self.host.applied(Applied { notes: taken.days.into_iter().collect(), ..Applied::default() });
            }
            if !taken.left || start.elapsed() >= most {
                return Ok(taken.left);
            }
        }
    }

    pub(super) fn catch_up(&self) -> Result<()> {
        self.take_in(CATCH_UP).map(drop)
    }

    /// Whether something was given here since this was last asked: what was written here and was taken in,
    /// the user's answer… No other device says it.
    pub(super) fn had_news(&self) -> bool {
        self.news.swap(false, Ordering::SeqCst)
    }

    /// The user's answer about the deletions that wait: `delete` them here too, or give all that back.
    pub(super) fn answer(&self, delete: bool) -> Result<()> {
        self.db()?.sync_answer(delete, self.host.lang(), &mut self.tell())
    }

    fn tell(&self) -> impl FnMut(Applied) + '_ {
        |what| {
            if what.gave {
                self.news.store(true, Ordering::SeqCst);
            }
            if !what.is_empty() {
                self.host.applied(what);
            }
        }
    }
}

impl<H: Host> Engine for Stored<H> {
    fn is_with(&self, peer: DeviceId) -> Result<bool> {
        self.db()?.sync_is_with(peer)
    }

    fn met(&self, peer: DeviceId, read: Option<&Place>) -> Result<()> {
        if self.db()?.sync_met(peer, read)? {
            tracing::warn!("sync: device {peer} knew a later state of this one, which was put back to an older copy");
        }
        Ok(())
    }

    fn read_so_far(&self, from: Source) -> Result<Option<Place>> {
        self.db()?.sync_read_so_far(from)
    }

    fn set_read(&self, from: Source, at: &Place) -> Result<()> {
        self.db()?.sync_set_read(from, at)
    }

    fn changes(&self, peer: DeviceId, since: Option<&Place>, limit: usize) -> Result<Page> {
        self.catch_up()?;
        self.db()?.sync_changes(peer, since, limit)
    }

    fn missing(&self, page: &Page) -> Result<Vec<Want>> {
        self.db()?.sync_missing(&checked::page(page))
    }

    fn values(&self, wants: &[Want], max_bytes: usize) -> Result<Vec<Object>> {
        self.db()?.sync_values(wants, max_bytes)
    }

    fn apply(&self, objects: &[Object]) -> Result<()> {
        self.db()?.sync_apply(&checked::objects(objects), self.host.lang(), &mut self.tell())
    }

    fn finish(&self) -> Result<()> {
        self.db()?.sync_finish(self.host.lang(), &mut self.tell())
    }

    fn wanted_files(&self, limit: usize) -> Result<Vec<WantedFile>> {
        self.db()?.sync_wanted_files(limit)
    }

    fn later(&self) -> Option<&Later> {
        self.later.as_deref()
    }

    fn is_told(&self, peer: DeviceId) -> Result<bool> {
        self.db()?.sync_is_told(peer)
    }

    fn file(&self, sha256: &str) -> Result<Option<Vec<u8>>> {
        crate::memo_files::for_device(&*self.db()?, sha256)
    }

    fn store_file(&self, sha256: &str, content: &[u8]) -> Result<()> {
        crate::memo_files::from_device(&*self.db()?, sha256, content, self.host.lang(), &mut self.tell())
    }
}

#[cfg(test)]
mod tests {
    use crate::db::device_sync::testing::{capture, erase, lock_project, note, pair, project, sync, write};
    use crate::device_sync::state::Kind;

    /// What a device gives is for all the others at once. What it only passes on, they may have already.
    #[test]
    fn what_is_given_here_is_told_apart_from_what_came() {
        let (a, b) = pair();
        let here: Vec<i64> = (0..30).map(|i| note(&a, &format!("Note {i:02}"), "Une ligne")).collect();
        sync(&a, &b);
        let there = b.same(&a, Kind::Note, here[0]);
        b.engine.had_news();
        write(&a, here[0], "Une autre ligne");
        b.read(&a);
        assert!(!b.engine.had_news(), "it came");

        // Written in a note while something comes for it: taken in with what comes.
        b.set_memo_tags(there, &["Relu".into()]).unwrap();
        write(&a, here[0], "Encore une autre");
        b.read(&a);
        assert!(b.engine.had_news(), "the tag");
        assert!(!b.engine.had_news(), "said once");

        // Public again here, as it was: only this device tells what it held back meanwhile.
        let p = project(&b, "Cygne", "");
        let f = b.create_memo_folder("Ateliers", None, Some(p)).unwrap();
        let touch = || ["Séances", "Ateliers"].map(|name| b.rename_memo_folder(f, name).unwrap());
        sync(&a, &b);
        lock_project(&b, p, true);
        touch();
        capture(&b);
        lock_project(&b, p, false);
        touch();
        b.engine.had_news();
        a.rename_memo_folder(a.same(&b, Kind::Folder, f), "Rendez-vous").unwrap();
        b.read(&a);
        assert!(b.engine.had_news(), "the folder");

        for &n in &here[5..] {
            erase(&a, n);
        }
        b.read(&a);
        assert!(b.sync_held().unwrap().is_some() && !b.engine.had_news(), "they wait for an answer");
        b.engine.answer(false).unwrap();
        assert!(b.engine.had_news(), "all that is given back");
    }
}
