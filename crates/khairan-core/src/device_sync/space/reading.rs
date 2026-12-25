//! Reads what the devices wrote, each of them as it was when it wrote its last file.

use super::names::{self, Files, Part, Sized};
use super::{SpaceError, Visit, folder, is_left_alone, now};
use crate::device_sync::engine::Host;
use crate::device_sync::exchange::{Engine, LeftOut, Progress, Remote, Source, also_left_out, pull_files, pull_objects, take};
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{Object, Page, Place, Want};
use anyhow::{Result, bail};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

/// How many times the files of a device are looked at in one visit: one of them may not open, or be replaced by others
/// meanwhile.
const LOOKS: usize = 10;

impl<H: Host> Visit<'_, H> {
    /// Reads what every device wrote since the last time.
    pub(super) fn read(&mut self, progress: &mut dyn FnMut(Progress)) -> Result<()> {
        let mut done = Progress::default();
        let mut left_out = 0;
        let host = self.engine.db()?.space_host()?;
        let after = |device: DeviceId| host.filter(|(host, _)| *host == device).map(|(_, after)| after);
        let mut devices = self.devices()?;
        // The first time the group is read, the device that let this one in is, whole, before the others.
        devices.sort_by_key(|device| after(*device).is_none());
        for device in devices {
            if self.own.is_joining && after(device).is_none() {
                break;
            }
            also_left_out(&mut left_out, self.read_device(device, after(device).unwrap_or(0), &mut done, progress))?;
        }
        let engine = self.engine;
        also_left_out(&mut left_out, pull_files(engine, &mut Written::by(self, None, Vec::new()), &mut done, progress))?;
        if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) }
    }

    /// Whether everything that is there was read.
    pub(super) fn is_all_read(&self) -> Result<bool> {
        for device in self.devices()? {
            if !self.is_read(device)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The devices that wrote something, but those that were taken out of the group.
    pub(super) fn devices(&self) -> Result<Vec<DeviceId>> {
        let known = self.engine.db()?.sync_devices()?;
        let removed: BTreeSet<DeviceId> = known.into_iter().filter(|d| d.removed).map(|d| d.id).collect();
        Ok(folder::devices(&self.space.root)?.into_iter().filter(|id| !removed.contains(id)).collect())
    }

    /// The files of `device` that may say something this one does not know: of its own, those its database lost when it
    /// was put back to an older copy.
    pub(super) fn files_to_read(&self, device: DeviceId) -> Result<Files> {
        let files = self.files_of(device)?;
        Ok(if device == self.own.device { files.numbered(&self.engine.db()?.space_lost_files()?) } else { files })
    }

    /// How far the files of `device` were read, as their names say it.
    pub(super) fn read_so_far(&self, device: DeviceId) -> Result<Option<(u32, u64)>> {
        let at = self.engine.read_so_far(Source::Space(device))?;
        Ok(at.and_then(|at| Some((names::epoch_in_names(&at.epoch)?, at.next))))
    }

    /// Whether everything `device` wrote was read.
    pub(super) fn is_read(&self, device: DeviceId) -> Result<bool> {
        let Some(newest) = self.files_to_read(device)?.newest() else { return Ok(true) };
        Ok(self.read_so_far(device)?.is_some_and(|(epoch, next)| epoch == newest.epoch && newest.upto <= next))
    }

    /// Reads what `device` wrote since the last time: nothing before its file number `after` is there.
    fn read_device(&mut self, device: DeviceId, after: u64, done: &mut Progress, progress: &mut dyn FnMut(Progress)) -> Result<()> {
        let files = self.files_to_read(device)?;
        let newest = files.newest();
        if let Some((left_out, last, at)) = self.memory.left_out.get(&device)
            && *last == newest
            && is_left_alone(*at)
        {
            return Err(LeftOut(*left_out).into());
        }
        self.memory.left_out.remove(&device);
        let read = if device == self.own.device {
            self.read_lost_files(&files, done, progress)
        } else {
            self.read_files_of(device, files, after, done, progress)
        };
        if let Some(LeftOut(n)) = read.as_ref().err().and_then(anyhow::Error::downcast_ref) {
            self.memory.left_out.insert(device, (*n, newest, now()));
        }
        self.own = self.engine.db()?.space_state()?;
        read
    }

    /// Reads the files of this device that its database does not know: each for itself, whatever became of the others.
    /// The last one first: what the others say was true before.
    fn read_lost_files(&mut self, lost: &Files, done: &mut Progress, progress: &mut dyn FnMut(Progress)) -> Result<()> {
        let (engine, device) = (self.engine, self.own.device);
        let (mut read, mut left_out) = (Vec::new(), 0);
        for file in lost.sized() {
            let mut written = Written::by(self, Some(device), vec![file]);
            let page = match written.changes(None) {
                Err(e) if SpaceError::of(&e) == Some(SpaceError::NotReady) => continue,
                page => page?,
            };
            engine.db()?.space_reads_lost_file()?;
            let before = left_out;
            also_left_out(&mut left_out, take(engine, &page, &mut written, &mut |_| {}))?;
            if left_out == before {
                read.push(file.0.written);
            }
            done.done += u64::try_from(page.objects.len())?;
            done.total = done.done;
            progress(*done);
        }
        if read.is_empty() && left_out == 0 {
            return Ok(());
        }
        engine.finish()?;
        engine.db()?.space_found_files(&read)?;
        if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) }
    }

    /// Reads `files`, those of `device`, as far as what is there says it whole.
    fn read_files_of(
        &mut self,
        device: DeviceId,
        mut files: Files,
        after: u64,
        done: &mut Progress,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<()> {
        let engine = self.engine;
        for _ in 0..LOOKS {
            let at = self.read_so_far(device)?;
            let Some(way) = files.news(at, &|part| self.is_shut(&names::place_of(device, part))) else { break };
            let written = way.iter().map(|(part, _)| part.written).max().unwrap_or(0);
            if written < after {
                break;
            }
            match pull_objects(engine, Source::Space(device), &mut Written::by(self, Some(device), way), done, progress) {
                Ok(()) => engine.db()?.space_heard(device, written)?,
                // One of them did not open, or went: others may say the same.
                Err(e) if SpaceError::of(&e) == Some(SpaceError::NotReady) => {}
                Err(e) => return Err(e),
            }
            files = self.files_of(device)?;
        }
        Ok(())
    }
}

/// What a device wrote, that answers as the device itself would.
struct Written<'v, 'a, H> {
    visit: &'v mut Visit<'a, H>,
    device: Option<DeviceId>,
    /// The files to read, in their order.
    way: VecDeque<Part>,
    /// When there are several, the last one that has each object: what the others say of it was true before.
    last: HashMap<(Kind, String), Part>,
    /// How many objects are to come.
    left: usize,
    /// Those of the file being read.
    open: HashMap<(Kind, String), Object>,
}

impl<'v, 'a, H: Host> Written<'v, 'a, H> {
    /// The files `way` of `device`; `None`: none of them, only the contents of attachments.
    fn by(visit: &'v mut Visit<'a, H>, device: Option<DeviceId>, way: Vec<Sized>) -> Written<'v, 'a, H> {
        let way = way.into_iter().map(|(part, _)| part).collect();
        Written { visit, device, way, last: HashMap::new(), left: 0, open: HashMap::new() }
    }

    fn objects_of(&mut self, part: Part) -> Result<(String, Vec<Object>)> {
        let record = self.device.and_then(|device| self.visit.open(device, part)).ok_or(SpaceError::NotReady)?;
        Ok((record.epoch, record.objects))
    }

    fn look_ahead(&mut self) -> Result<()> {
        for part in self.way.clone() {
            let (_, objects) = self.objects_of(part)?;
            self.last.extend(objects.into_iter().map(|o| ((o.k, o.u), part)));
        }
        self.left = self.last.len();
        Ok(())
    }
}

impl<H: Host> Remote for Written<'_, '_, H> {
    fn changes(&mut self, _: Option<&Place>) -> Result<Page> {
        if self.way.len() > 1 && self.last.is_empty() {
            self.look_ahead()?;
        }
        let Some(part) = self.way.pop_front() else { bail!(SpaceError::NotReady) };
        let (epoch, objects) = self.objects_of(part)?;
        self.open = objects.into_iter().map(|o| ((o.k, o.u.clone()), o)).collect();
        let last = &self.last;
        self.open.retain(|name, _| last.get(name).is_none_or(|last| *last == part));
        self.left = self.left.saturating_sub(self.open.len());
        let objects = self.open.values().map(Object::header).collect();
        Ok(Page { epoch, objects, next: part.last, left: u64::try_from(self.left)? })
    }

    fn values(&mut self, wants: &[Want]) -> Result<Vec<Object>> {
        let mut answer = |want: &Want| {
            let mut given = Object { k: want.k, u: want.u.clone(), all: want.all, d: None, f: BTreeMap::new() };
            if let Some(held) = self.open.get_mut(&(want.k, want.u.clone())) {
                given.d.clone_from(&held.d);
                // Each is asked for once.
                given.f = want.p.iter().filter_map(|path| held.f.remove_entry(path)).collect();
            }
            given
        };
        Ok(wants.iter().map(&mut answer).collect())
    }

    fn may_have(&self, sha256: &str) -> bool {
        self.visit.may_have_content(sha256)
    }

    fn file(&mut self, sha256: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.visit.content(sha256))
    }
}

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;
