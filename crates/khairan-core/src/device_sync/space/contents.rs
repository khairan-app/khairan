//! The contents of attachments: a file for each, that any device may write and that is the same whoever does.

use super::{Visit, disk, folder, names};
use crate::device_sync::engine::Host;
use crate::device_sync::exchange::Engine;
use crate::device_sync::stamp::DeviceId;
use crate::memo_files::{MAX_BYTES, is_stored};
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// What sealing adds to a content, at most.
const SEAL_BYTES: u64 = 1 << 10;
/// How long the device that added an attachment is left to write its content, before another one does.
const TO_OTHERS: Duration = Duration::from_secs(20 * 3600);
/// How long a content no attachment names is kept.
const UNNAMED: Duration = Duration::from_secs(30 * 24 * 3600);

impl<H: Host> Visit<'_, H> {
    /// Whether the content `sha256` can be looked for: it is there, and was not a moment ago in vain.
    pub(super) fn may_have_content(&self, sha256: &str) -> bool {
        let Some(place) = self.space.keys.content_place(sha256) else { return false };
        disk::is_there(&disk::within(&self.space.root, &place)) && !self.is_shut(&place)
    }

    /// The content `sha256`; `None`: it is not all there.
    pub(super) fn content(&mut self, sha256: &str) -> Option<Vec<u8>> {
        let place = self.space.keys.content_place(sha256)?;
        let bytes = self.read_sealed(&place, u64::try_from(MAX_BYTES).ok()? + SEAL_BYTES)?;
        // Once is enough, whatever comes of it.
        self.shut(&place);
        self.space.keys.open_content(&place, &bytes)
    }

    /// A file is about to name the content `sha256`, that `by` added: writes it, unless that device is to, that uses the
    /// space too.
    pub(super) fn put_named_content(&mut self, sha256: &str, by: DeviceId) -> Result<()> {
        if by != self.own.device && disk::is_there(&folder::dir_of(&self.space.root, by)) {
            return Ok(());
        }
        if !is_stored(sha256) {
            self.memory.owed.insert(sha256.to_string());
            return Ok(());
        }
        self.put_content(sha256)
    }

    /// Writes the contents that were not here yet when a file named them, and are now.
    pub(super) fn put_owed_contents(&mut self) -> Result<()> {
        let here: Vec<String> = self.memory.owed.iter().filter(|sha256| is_stored(sha256)).cloned().collect();
        for sha256 in here {
            self.put_content(&sha256)?;
            self.memory.owed.remove(&sha256);
        }
        Ok(())
    }

    /// Writes the content `sha256` when the space does not have it, and this device may give it.
    fn put_content(&self, sha256: &str) -> Result<()> {
        let Some(place) = self.space.keys.content_place(sha256) else { return Ok(()) };
        let path = disk::within(&self.space.root, &place);
        if disk::is_kept(&path) {
            return Ok(());
        }
        let content = match self.engine.file(sha256) {
            Ok(Some(content)) => content,
            Ok(None) => return Ok(()),
            // The notes go without it.
            Err(e) => {
                tracing::warn!("online space: an attachment cannot be read: {e:#}");
                return Ok(());
            }
        };
        match disk::put(&self.space.root, &place, &self.space.keys.seal_content(&place, &content)?) {
            // Another device wrote it meanwhile.
            Err(_) if disk::is_kept(&path) => Ok(()),
            put => put,
        }
    }

    /// Writes the contents that are named and long to come, and removes those that are of no use.
    pub(super) fn check_contents(&self) -> Result<()> {
        let (mut public, mut private) = (BTreeMap::new(), BTreeSet::new());
        let all = self.engine.db()?.space_named()?;
        for named in all {
            let Some(place) = self.space.keys.content_place(&named.sha256) else { continue };
            if named.is_public {
                public.insert(place, named);
            } else {
                private.insert(place);
            }
        }
        let there = self.contents_there()?;
        for (place, named) in &public {
            if !there.contains(place) && named.added_at.as_deref().is_some_and(is_left_to_others) {
                self.put_content(&named.sha256)?;
            }
        }
        let unnamed: BTreeSet<String> = there.into_iter().filter(|place| !public.contains_key(place)).collect();
        let unnamed = self.engine.db()?.space_unnamed(&unnamed, super::now())?;
        // What is not read yet may name one.
        if !self.is_all_read()? {
            return Ok(());
        }
        for (place, since) in unnamed {
            // What only confidential notes name is not to be there, no more than what they say.
            if private.contains(&place) || super::is_past(since, UNNAMED) {
                disk::remove(&disk::within(&self.space.root, &place));
            }
        }
        Ok(())
    }

    /// The places of the contents that are there, and of the copies the drive made of them.
    fn contents_there(&self) -> Result<BTreeSet<String>> {
        let mut there = BTreeSet::new();
        let all = self.space.root.join(names::CONTENTS);
        for folder in disk::list(&all)?.into_iter().filter(|entry| entry.is_dir && entry.name.len() == 2) {
            let dir = all.join(&folder.name);
            disk::clean_aside(&dir);
            for file in disk::list(&dir)?.into_iter().filter(|file| !file.is_dir && file.name.contains(names::SEALED)) {
                let name = file.name.strip_suffix(names::NOT_HERE).unwrap_or(&file.name);
                there.insert(format!("{}/{}/{name}", names::CONTENTS, folder.name));
            }
        }
        Ok(there)
    }
}

/// Whether the device that added an attachment, here since `added_at`, had the time to write its content.
fn is_left_to_others(added_at: &str) -> bool {
    let then = khairan_protocol::parse_rfc3339(added_at).map(|then| then.timestamp().as_second());
    then.and_then(|then| u64::try_from(then).ok()).is_some_and(|then| super::is_past(then, TO_OTHERS))
}

#[cfg(test)]
#[path = "contents_tests.rs"]
mod tests;
