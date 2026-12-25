//! What this device puts in the space, and takes away.

use super::names::{self, Files, Part, Run, Sized};
use super::record::{Limits, Record};
use super::{Visit, disk, folder, is_past};
use crate::db::device_sync::space::Batch;
use crate::device_sync::engine::Host;
use crate::device_sync::stamp::DeviceId;
use anyhow::Result;
use std::collections::BTreeSet;
use std::time::Duration;

const DAY: Duration = Duration::from_secs(24 * 3600);
/// How long the files of a device that left are there, for the others to read what it had written.
const GONE: Duration = Duration::from_secs(7 * 24 * 3600);
/// How long a file of this device that its database does not know is kept when it cannot be read, and how long one that
/// is not there any more is remembered.
const MONTH: Duration = Duration::from_secs(30 * 24 * 3600);

/// What a file is to say, before it has a name.
struct Ready {
    record: Record,
    bytes: Vec<u8>,
    /// The contents of the attachments it names, and who added each.
    contents: BTreeSet<(String, DeviceId)>,
}

impl<H: Host> Visit<'_, H> {
    /// Writes what this device's files do not say yet. Whether one was written.
    pub(super) fn write(&mut self) -> Result<bool> {
        // Nothing of this device is told before it knows the group.
        if self.own.is_joining {
            return Ok(false);
        }
        self.put_owed_contents()?;
        let way = self.own_way(&self.own_files()?);
        if way.is_none() && self.engine.db()?.space_lost_own_files()? {
            tracing::warn!("online space: files this device wrote are not there any more: it says all it has again");
            self.own = self.engine.db()?.space_state()?;
        }
        let way = way.unwrap_or_default();
        let wrote = self.write_after(way.last().map_or(0, |(part, _)| part.last), names::runs(&way))?;
        self.remove_former_files()?;
        Ok(wrote)
    }

    /// Those of `files`, this device's own, that say all it has as it was when it wrote the last one. `None`: they do not.
    fn own_way(&self, files: &Files) -> Option<Vec<Sized>> {
        files.way(names::epoch_in_names(&self.own.at.epoch)?, 0, &|_| false)
    }

    /// Writes what comes after the number `since`, where the files that said `runs` end. The last of these are said again
    /// with it, as long as they are not much larger: there are few files, that take less than twice what the largest one
    /// does.
    pub(super) fn write_after(&mut self, since: u64, mut runs: Vec<Run>) -> Result<bool> {
        self.engine.catch_up()?;
        let mut at = since;
        let (mut ready, mut size, mut wrote) = (Vec::new(), 0, false);
        loop {
            let Limits { objects, bytes, time, .. } = self.space.limits;
            let batch = self.engine.db()?.space_batch(at, objects, bytes, time)?;
            if batch.epoch != self.own.at.epoch {
                // Put back to an older copy, another device just said: all is told again.
                self.own = self.engine.db()?.space_state()?;
                return self.write_after(0, Vec::new());
            }
            let is_end = batch.last == batch.upto;
            if is_end && batch.objects.is_empty() && at == since && ready.is_empty() && !wrote {
                return Ok(false);
            }
            let next = self.ready(at + 1, batch)?;
            at = next.record.last;
            size += u64::try_from(next.bytes.len())?;
            ready.push(next);
            if let Some(run) = runs.pop_if(|run| run.size <= 2 * size) {
                (at, size) = (run.after, 0);
                ready.clear();
                continue;
            }
            // Held until what they replace is known.
            if is_end || runs.is_empty() {
                for file in ready.drain(..) {
                    self.put(file)?;
                    wrote = true;
                }
            }
            if is_end {
                return Ok(wrote);
            }
        }
    }

    /// The file that says what `batch` holds, from the number `first` on.
    fn ready(&self, first: u64, batch: Batch) -> Result<Ready> {
        let Batch { epoch, mut objects, last, upto, contents } = batch;
        objects.retain(|(o, length)| {
            let fits = *length <= self.space.limits.object;
            if !fits {
                tracing::warn!("online space: a {} is too large to be written there", o.k.as_str());
            }
            fits
        });
        let objects = objects.into_iter().map(|(o, _)| o).collect();
        let record = Record { device: self.own.device, epoch, first, last, upto, objects };
        Ok(Ready { bytes: record.to_bytes()?, record, contents })
    }

    fn put(&mut self, file: Ready) -> Result<()> {
        // First: whoever reads the file finds them there.
        for (sha256, by) in &file.contents {
            self.put_named_content(sha256, *by)?;
        }
        let Some(epoch) = names::epoch_in_names(&file.record.epoch) else { return Ok(()) };
        let Some(part) = file.record.part(self.engine.db()?.space_next_file(epoch, super::now())?) else { return Ok(()) };
        let place = names::place_of(self.own.device, part);
        disk::put(&self.space.root, &place, &self.space.keys.seal_record(&place, &file.bytes)?)?;
        self.engine.db()?.space_seen_files(&[part.written], super::now(), 0)
    }

    /// Removes the files of this device that others say the same as, once these are all there.
    fn remove_former_files(&self) -> Result<()> {
        let files = self.own_files()?;
        let Some(way) = self.own_way(&files) else { return Ok(()) };
        let kept: BTreeSet<Part> = way.into_iter().map(|(part, _)| part).collect();
        let lost = self.engine.db()?.space_lost_files()?;
        for part in files.parts().filter(|part| !kept.contains(part)) {
            if !lost.contains(&part.written) || is_past(part.written, MONTH) {
                disk::remove(&folder::dir_of(&self.space.root, self.own.device).join(part.to_string()));
            }
        }
        Ok(())
    }

    /// What is done at the start and every hour. Whether a file was written.
    pub(super) fn check(&mut self) -> Result<bool> {
        if self.own.is_joining {
            return Ok(false);
        }
        let again = self.says_too_much()? && self.write_after(0, Vec::new())?;
        let wrote = self.write()? || again;
        self.clean()?;
        self.check_contents()?;
        Ok(wrote)
    }

    /// Whether the files of this device say, for more than a day, something that was deleted since or made
    /// confidential: they are encrypted, but it is to go. (Not at once: all is written again for it.)
    fn says_too_much(&self) -> Result<bool> {
        let way = self.own_way(&self.own_files()?).unwrap_or_default();
        let Some(oldest) = way.iter().map(|(part, _)| part).min_by_key(|part| part.upto) else { return Ok(false) };
        // Of a day to come, the clock was ahead when it was written: nobody knows for how long it has been there.
        let is_recent = super::now().abs_diff(oldest.written) <= DAY.as_secs();
        Ok(!is_recent && self.engine.db()?.space_says_too_much(oldest.upto)?)
    }

    /// Removes what nobody reads: the copies the drive made of this device's files, what an app that was killed was
    /// writing, what is left of a code, the files of the devices that left.
    fn clean(&self) -> Result<()> {
        let root = &self.space.root;
        let own = folder::dir_of(root, self.own.device);
        let files = self.own_files()?;
        for name in files.strays() {
            disk::remove(&own.join(name));
        }
        let there: Vec<u64> = files.parts().map(|part| part.written).collect();
        self.engine.db()?.space_seen_files(&there, super::now(), super::now().saturating_sub(MONTH.as_secs()))?;
        let join = root.join(names::JOIN);
        for dir in [root, &own, &join] {
            disk::clean_aside(dir);
        }
        for entry in disk::list(&join)? {
            if entry.name.contains(names::SEALED) && entry.is_older_than(DAY) {
                disk::remove(&join.join(entry.name));
            }
        }
        let there = folder::devices(root)?;
        let long_gone = self.engine.db()?.space_gone(super::now().saturating_sub(GONE.as_secs()))?;
        for device in long_gone.into_iter().filter(|gone| there.contains(gone)) {
            folder::erase_files(&folder::dir_of(root, device))?;
        }
        Ok(())
    }

    /// Tells the others that this device left, with what it did not say yet. The last one leaves nothing.
    pub(super) fn leave(&mut self) -> Result<()> {
        let known = self.engine.db()?.sync_devices()?;
        let is_here = |id| known.iter().all(|d| d.id != id || !d.removed);
        let there = folder::devices(&self.space.root)?.into_iter().chain(known.iter().map(|d| d.id));
        if there.filter(|id| *id != self.own.device).any(is_here) {
            return self.write().map(drop);
        }
        folder::erase(&self.space.root)
    }
}

#[cfg(test)]
#[path = "writing_tests.rs"]
mod tests;
