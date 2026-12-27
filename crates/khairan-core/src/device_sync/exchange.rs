//! How a device reads what another one has, whatever carries it: what a way of exchanging asks of the
//! engine ([`Engine`]) and of the other device ([`Remote`]).
//!
//! Each device only ever reads: it asks for the objects changed since the last time, then for the
//! values it lacks, then for the attachments it misses. An exchange both ways is one reading each
//! way. Cut anywhere, it goes on from the last page read.

use super::later::Later;
use super::stamp::DeviceId;
use super::wire::{Object, Page, Place, Want, WantedFile};
use crate::db::device_sync::OFF;
use anyhow::{Result, bail};
use std::collections::HashSet;
use std::fmt;

/// Objects announced at once.
pub(crate) const PAGE_OBJECTS: usize = 500;
/// Bytes of values asked at once: an object larger than that comes alone.
pub(crate) const ANSWER_BYTES: usize = 4 << 20;

/// Some of what another device sent could not be saved here, for a reason of its own. It is left as it
/// was, and the rest is there: [`Engine::apply`] and [`Engine::finish`] fail with this once they have
/// done all they could.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LeftOut(pub usize);

impl fmt::Display for LeftOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Éléments reçus qui n'ont pas pu être enregistrés : {}", self.0)
    }
}

impl std::error::Error for LeftOut {}

/// Nothing is read nor written here any more: Khairan quits, the user left the app of a phone, or this device leaves the group.
/// Every method of an [`Engine`] fails with this from then on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shut;

impl fmt::Display for Shut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(OFF)
    }
}

impl std::error::Error for Shut {}

/// Whose objects are read, and by which way: each way has its own place in the numbering of the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Source {
    /// The device itself, that answers.
    Direct(DeviceId),
    /// What it wrote in the online space.
    Space(DeviceId),
}

/// What this device knows and holds, for the ways of exchanging. Every method reads or writes the
/// database: none is called on an async thread.
pub(crate) trait Engine: Send + Sync {
    /// Whether `peer` is still in the group: it may be taken out of it on a connection it already has.
    fn is_with(&self, peer: DeviceId) -> Result<bool>;

    /// `peer` says how far it read this device. Further than it was told, the database here is an older
    /// copy of what `peer` knew: everything is announced again, under another epoch.
    fn met(&self, peer: DeviceId, read: Option<&Place>) -> Result<()>;

    /// How far a device was read by this one.
    fn read_so_far(&self, from: Source) -> Result<Option<Place>>;

    fn set_read(&self, from: Source, at: &Place) -> Result<()>;

    /// The objects of this device changed after `since`, `limit` at most, for `peer`; all of them, from the
    /// first, when `since` is of another epoch.
    fn changes(&self, peer: DeviceId, since: Option<&Place>, limit: usize) -> Result<Page>;

    /// What this device lacks of what `page` announces.
    fn missing(&self, page: &Page) -> Result<Vec<Want>>;

    /// What is asked by the first ones of `wants`, in their order, about `max_bytes` in all and at
    /// least one of them. An object that has nothing to give any more (deleted, locked since) is
    /// there, empty.
    fn values(&self, wants: &[Want], max_bytes: usize) -> Result<Vec<Object>>;

    /// Merges and writes `objects`.
    ///
    /// # Errors
    ///
    /// [`LeftOut`] when some could not be written, the others being there.
    fn apply(&self, objects: &[Object]) -> Result<()>;

    /// Everything a source had was applied: what it deleted goes, unless that is a lot.
    ///
    /// # Errors
    ///
    /// [`LeftOut`], as [`Engine::apply`].
    fn finish(&self) -> Result<()>;

    /// The attachments whose content is not here yet, `limit` at most, those to ask for first before the others.
    fn wanted_files(&self, limit: usize) -> Result<Vec<WantedFile>>;

    /// When they come, on a device where they wait for their time: a phone. `None`: as soon as a reading of the objects is over.
    fn later(&self) -> Option<&Later> {
        None
    }

    /// Whether `peer` was told all there is here, as far as it was read.
    fn is_told(&self, peer: DeviceId) -> Result<bool>;

    /// The content of an attachment, when an object that may leave names it.
    fn file(&self, sha256: &str) -> Result<Option<Vec<u8>>>;

    /// Stores a content received.
    ///
    /// # Errors
    ///
    /// [`LeftOut`] when it is not the one `sha256` names, or when a note that names it could not be
    /// written.
    fn store_file(&self, sha256: &str, content: &[u8]) -> Result<()>;
}

/// The other device, asked over whatever links the two.
pub(crate) trait Remote {
    /// [`Engine::changes`] of the other device.
    fn changes(&mut self, since: Option<&Place>) -> Result<Page>;
    /// [`Engine::values`] of the other device.
    fn values(&mut self, wants: &[Want]) -> Result<Vec<Object>>;
    /// Whether that may give something: a content that is known not to be there is not asked for.
    fn may_have(&self, _sha256: &str) -> bool {
        true
    }
    /// Whether what it says stays on the local network: that costs nothing.
    fn is_near(&self) -> bool {
        false
    }
    /// [`Engine::file`] of the other device.
    fn file(&mut self, sha256: &str) -> Result<Option<Vec<u8>>>;
}

/// How far a reading is, in objects and attachments. The total grows when attachments turn out to be
/// missing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Progress {
    pub done: u64,
    pub total: u64,
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// Adds to `total` what `done` left out. Another error stops the reading.
pub(crate) fn also_left_out(total: &mut usize, done: Result<()>) -> Result<()> {
    match done.as_ref().map_err(anyhow::Error::downcast_ref::<LeftOut>) {
        Err(Some(LeftOut(n))) => {
            *total += n;
            Ok(())
        }
        _ => done,
    }
}

/// Reads everything `from` has that this device lacks.
///
/// # Errors
///
/// [`LeftOut`] when all was read but some of it could not be saved: the next reading asks for that
/// again.
pub(crate) fn pull(engine: &dyn Engine, from: Source, remote: &mut dyn Remote, progress: &mut dyn FnMut(Progress)) -> Result<()> {
    let mut done = Progress::default();
    let (mut objects, mut files) = (0, 0);
    also_left_out(&mut objects, pull_objects(engine, from, remote, &mut done, progress))?;
    match engine.later() {
        None => also_left_out(&mut files, pull_files(engine, remote, &mut done, progress))?,
        Some(later) => {
            let (Source::Direct(peer) | Source::Space(peer)) = from;
            while later.take(engine, peer, remote, &mut files)? {
                // What was left out is asked for again each time.
                objects = 0;
                also_left_out(&mut objects, pull_objects(engine, from, remote, &mut done, progress))?;
            }
        }
    }
    let left_out = objects + files;
    if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) }
}

/// The objects of [`pull`], added to what is `done`.
pub(super) fn pull_objects(
    engine: &dyn Engine,
    from: Source,
    remote: &mut dyn Remote,
    done: &mut Progress,
    progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    let mut at = engine.read_so_far(from)?;
    let (mut left_out, mut epochs) = (0, 0);
    let mut told = None;
    let mut tell = |p: Progress| {
        if told.replace(p) != Some(p) {
            progress(p);
        }
    };
    loop {
        let page = remote.changes(at.as_ref())?;
        let next = Place { epoch: page.epoch.clone(), next: page.next };
        let moved = at.as_ref().is_none_or(|a| a.epoch != next.epoch || a.next < next.next);
        epochs += usize::from(at.as_ref().is_some_and(|a| a.epoch != next.epoch));
        // A numbering that does not move with more to come would be read for ever, and so would one that is
        // another at each page: it changes when an older copy is put back, since the last reading or during
        // this one.
        if page.left > 0 && (!moved || epochs > 2) {
            bail!("la numérotation de l'autre appareil n'avance pas");
        }
        let announced = count(page.objects.len());
        let total = done.done + announced + page.left;
        // A page of long meetings takes a while: each answer counts.
        let within = |left: usize| Progress { done: done.done + announced.saturating_sub(count(left)), total };
        also_left_out(&mut left_out, take(engine, &page, remote, &mut |left| tell(within(left))))?;
        let is_last = page.left == 0;
        if is_last {
            also_left_out(&mut left_out, engine.finish())?;
        }
        // The next reading starts again from the page where something was left out. The last one is read once what
        // was deleted is done: nothing else would say that it was not.
        if left_out == 0 {
            engine.set_read(from, &next)?;
        }
        at = Some(next);
        *done = within(0);
        tell(*done);
        if is_last {
            return if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) };
        }
    }
}

/// Asks `remote` for what this device lacks of what `page` announces, and writes it. `left` is told how many
/// objects are still to come: before the first ones, then after each answer.
pub(super) fn take(engine: &dyn Engine, page: &Page, remote: &mut dyn Remote, left: &mut dyn FnMut(usize)) -> Result<()> {
    let mut left_out = 0;
    let mut wants = engine.missing(page)?;
    while !wants.is_empty() {
        left(wants.len());
        let objects = remote.values(&wants)?;
        if objects.is_empty() || objects.len() > wants.len() {
            bail!("{} objets reçus pour {} demandés", objects.len(), wants.len());
        }
        if objects.iter().zip(&wants).any(|(o, w)| (o.k, &o.u) != (w.k, &w.u)) {
            bail!("un objet qui n'était pas demandé a été reçu");
        }
        also_left_out(&mut left_out, engine.apply(&objects))?;
        wants.drain(..objects.len());
    }
    if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) }
}

/// The attachments of [`pull`]: those that are missing here, whatever named them.
pub(super) fn pull_files(
    engine: &dyn Engine,
    remote: &mut dyn Remote,
    done: &mut Progress,
    progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    let mut left_out = 0;
    // Those the other device does not have either stay wanted: another one may.
    let mut asked: HashSet<String> = HashSet::new();
    loop {
        let mut files = engine.wanted_files(PAGE_OBJECTS + asked.len())?;
        files.retain(|f| !asked.contains(&f.sha256));
        if files.is_empty() {
            return if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) };
        }
        asked.extend(files.iter().map(|f| f.sha256.clone()));
        files.retain(|f| remote.may_have(&f.sha256));
        done.total += count(files.len());
        for f in files {
            if let Some(content) = remote.file(&f.sha256)? {
                also_left_out(&mut left_out, engine.store_file(&f.sha256, &content))?;
            }
            done.done += 1;
            progress(*done);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::memory::{Direct, Memory};
    use super::super::state::Kind;
    use super::*;
    use serde_json::json;

    fn read(from: &Memory, to: &Memory) -> Vec<Progress> {
        let mut seen = Vec::new();
        pull(to, Source::Direct(from.id()), &mut Direct(from, to.id()), &mut |p| seen.push(p)).unwrap();
        seen
    }

    #[test]
    fn a_reading_brings_what_the_other_device_has_once() {
        let (a, b) = (Memory::new(1), Memory::new(2));
        for i in 0..1_200 {
            a.write(Kind::Note, &format!("n{i}"), "title", json!(format!("Note {i}")));
        }
        let seen = read(&a, &b);
        assert_eq!(seen, [0, 500, 1_000, 1_200].map(|done| Progress { done, total: 1_200 }));
        assert_eq!(b.read(Kind::Note, "n7"), a.read(Kind::Note, "n7"));
        // Nothing new: one empty page, and what came from here is not asked back.
        assert_eq!(read(&a, &b), [Progress::default()]);
        read(&b, &a);
        assert_eq!((a.asked(), b.asked()), (1_200, 0));
    }

    #[test]
    fn a_page_of_long_meetings_is_counted_as_it_comes() {
        let (a, b) = (Memory::new(1), Memory::new(2));
        let long = "Réunion Cygne. ".repeat(ANSWER_BYTES / 40);
        for i in 0..8 {
            a.write(Kind::Note, &format!("n{i}"), "body", json!(long));
        }
        let seen = read(&a, &b);
        assert!(seen.len() > 3, "{seen:?}");
        assert_eq!((seen[0], seen[seen.len() - 1]), (Progress { done: 0, total: 8 }, Progress { done: 8, total: 8 }));
        assert!(seen.is_sorted_by(|one, next| one.done < next.done && one.total == next.total), "{seen:?}");
    }

    #[test]
    fn a_reading_cut_in_the_middle_goes_on_from_its_last_page() {
        let (a, b) = (Memory::new(1), Memory::new(2));
        for i in 0..1_200 {
            a.write(Kind::Note, &format!("n{i}"), "title", json!(i));
        }
        struct Cut<'a>(Direct<'a>, usize);
        impl Remote for Cut<'_> {
            fn changes(&mut self, since: Option<&Place>) -> Result<Page> {
                self.1 -= 1;
                if self.1 == 0 {
                    bail!("cut");
                }
                self.0.changes(since)
            }
            fn values(&mut self, wants: &[Want]) -> Result<Vec<Object>> {
                self.0.values(wants)
            }
            fn file(&mut self, sha256: &str) -> Result<Option<Vec<u8>>> {
                self.0.file(sha256)
            }
        }
        pull(&b, Source::Direct(a.id()), &mut Cut(Direct(&a, b.id()), 3), &mut |_| {}).unwrap_err();
        assert_eq!(b.count(), 1_000);
        assert_eq!(read(&a, &b), [0, 200].map(|done| Progress { done, total: 200 }));
        assert_eq!(b.count(), 1_200);
    }

    #[test]
    fn what_cannot_be_saved_holds_nothing_back_and_is_asked_again() {
        let (a, b) = (Memory::new(1), Memory::new(2));
        for i in 0..1_200 {
            a.write(Kind::Note, &format!("n{i}"), "title", json!(i));
        }
        b.refuse(Some("n700"));
        for _ in 0..2 {
            let e = pull(&b, Source::Direct(a.id()), &mut Direct(&a, b.id()), &mut |_| {}).unwrap_err();
            assert_eq!(e.downcast_ref::<LeftOut>(), Some(&LeftOut(1)));
            assert_eq!(b.count(), 1_199);
            // The page before it is not read again.
            assert_eq!(b.read_so_far(Source::Direct(a.id())).unwrap().unwrap().next, 500);
        }
        b.refuse(None);
        assert_eq!(read(&a, &b).last(), Some(&Progress { done: 700, total: 700 }));
        assert_eq!((b.count(), a.asked()), (1_200, 1_202));
    }

    #[test]
    fn an_attachment_that_is_not_the_one_asked_for_holds_nothing_back() {
        /// Gives something else in the place of one.
        struct Wrong<'a>(Direct<'a>, String);
        impl Remote for Wrong<'_> {
            fn changes(&mut self, since: Option<&Place>) -> Result<Page> {
                self.0.changes(since)
            }
            fn values(&mut self, wants: &[Want]) -> Result<Vec<Object>> {
                self.0.values(wants)
            }
            fn file(&mut self, sha256: &str) -> Result<Option<Vec<u8>>> {
                if *sha256 == self.1 { Ok(Some(b"something else".to_vec())) } else { self.0.file(sha256) }
            }
        }
        let (a, b) = (Memory::new(1), Memory::new(2));
        let shas = ["one", "two", "three"].map(|name| a.attach("n1", &format!("files/{name}"), name.as_bytes()));
        for sha in &shas {
            let e = pull(&b, Source::Direct(a.id()), &mut Wrong(Direct(&a, b.id()), sha.clone()), &mut |_| {}).unwrap_err();
            assert_eq!(e.downcast_ref::<LeftOut>(), Some(&LeftOut(1)));
            assert_eq!(b.wanted_files(10).unwrap().iter().map(|f| &f.sha256).collect::<Vec<_>>(), [sha]);
            for sha in &shas {
                b.forget_file(sha);
            }
        }
        // Read to its end all the same: nothing but the attachments is asked for again.
        assert_eq!(b.read_so_far(Source::Direct(a.id())).unwrap(), Some(a.place()));
        assert_eq!(read(&a, &b).last().map(|p| p.done), Some(3));
        assert!(b.wanted_files(10).unwrap().is_empty());
    }

    #[test]
    fn attachments_come_after_what_names_them_and_a_missing_one_is_asked_of_another_device() {
        let (a, b, c) = (Memory::new(1), Memory::new(2), Memory::new(3));
        let kept = a.attach("n1", "files/x", b"a drawing");
        let lost = a.attach("n1", "files/y", b"lost since");
        a.forget_file(&lost);
        c.add_file(b"lost since");
        read(&a, &b);
        assert_eq!(b.file(&kept).unwrap().as_deref(), Some(&b"a drawing"[..]));
        assert_eq!(b.wanted_files(10).unwrap().len(), 1);
        read(&c, &b);
        assert!(b.wanted_files(10).unwrap().is_empty());
        assert!(b.store_file(&kept, b"something else").is_err());
    }

    #[test]
    fn a_numbering_that_is_another_one_at_each_page_is_not_read_for_ever() {
        struct Renumbered(u64);
        impl Remote for Renumbered {
            fn changes(&mut self, _: Option<&Place>) -> Result<Page> {
                self.0 += 1;
                assert!(self.0 < 100, "still reading");
                Ok(Page { epoch: format!("e{}", self.0), next: 1, left: 1, objects: Vec::new() })
            }
            fn values(&mut self, _: &[Want]) -> Result<Vec<Object>> {
                Ok(Vec::new())
            }
            fn file(&mut self, _: &str) -> Result<Option<Vec<u8>>> {
                Ok(None)
            }
        }
        pull(&Memory::new(1), Source::Direct(DeviceId::random()), &mut Renumbered(0), &mut |_| {}).unwrap_err();
    }

    #[test]
    fn a_device_put_back_to_an_older_copy_is_read_again_from_the_start() {
        let (a, b) = (Memory::new(1), Memory::new(2));
        a.write(Kind::Note, "n1", "title", json!("Cygne"));
        let older = a.copy();
        a.write(Kind::Note, "n2", "title", json!("Hublot"));
        read(&a, &b);
        older.met(b.id(), b.read_so_far(Source::Direct(a.id())).unwrap().as_ref()).unwrap();
        assert_ne!(older.place().epoch, a.place().epoch);
        older.write(Kind::Note, "n3", "title", json!("Brindille"));
        read(&older, &b);
        assert_eq!(b.count(), 3);
        // Read as far as it was told, or less: nothing changes.
        read(&b, &a);
        let epoch = b.place().epoch;
        b.met(a.id(), Some(&b.place())).unwrap();
        b.met(a.id(), None).unwrap();
        assert_eq!(b.place().epoch, epoch);
        // Not further than its numbering goes, but than this device ever heard: the numbers of the copy went on
        // with something else.
        b.met(DeviceId::random(), Some(&b.place())).unwrap();
        assert_ne!(b.place().epoch, epoch);
    }
}
