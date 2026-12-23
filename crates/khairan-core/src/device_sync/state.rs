//! What a device knows of each exchanged object, and the one rule that merges what two devices know.
//!
//! An object is a map of paths to values. Each path carries the stamp of its value; of two values, the
//! later one stays. Merging does not depend on the order, the way or the number of times things
//! arrive: devices that have seen the same changes hold the same objects.

use super::stamp::{DeviceId, Seen, Stamp};
use super::value::Digest;
use super::wire::{Header, Mark, Object, Want};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The path of a note's text.
pub(crate) const BODY: &str = "body";
/// The path of the context the user gave to a project or a meeting.
pub(crate) const CONTEXT: &str = "context";
/// Where the lines of a meeting's notepad are.
pub(crate) const LINES: &str = "lines/";
/// The path of an object's lock: `true` when it is confidential.
pub(crate) const SECRET: &str = "secret";
/// The path of the instant an object went to the trash.
pub(crate) const TRASHED: &str = "trashed";
/// The path of the instant a note was last written.
pub(crate) const UPDATED: &str = "updated";

/// What an exchanged object is, in the order they are applied: an object may name those before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Device,
    Project,
    Folder,
    Note,
    Meeting,
    /// Of a later version of Khairan: left alone.
    #[serde(other)]
    Unknown,
}

impl Kind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Kind::Device => "device",
            Kind::Project => "project",
            Kind::Folder => "folder",
            Kind::Note => "note",
            Kind::Meeting => "meeting",
            Kind::Unknown => "unknown",
        }
    }

    pub(crate) fn parse(s: &str) -> Kind {
        [Kind::Device, Kind::Project, Kind::Folder, Kind::Note, Kind::Meeting]
            .into_iter()
            .find(|k| k.as_str() == s)
            .unwrap_or(Kind::Unknown)
    }

    /// Whether this version knows what the value at `path` is. Another one is a later version's: neither
    /// asked for nor kept.
    pub(crate) fn knows(self, path: &str) -> bool {
        let member = |prefixes: &[&str]| prefixes.iter().any(|p| path.strip_prefix(p).is_some_and(|key| !key.is_empty()));
        match self {
            Kind::Device => matches!(path, "name" | "type" | "key" | "addresses" | "port" | "added" | "removed" | "mirrors"),
            Kind::Project => {
                matches!(path, "name" | CONTEXT | "template" | "language" | "archived" | "created" | "keep_days" | "status" | SECRET)
                    || member(&["docs/"])
            }
            Kind::Folder => matches!(path, "name" | "place" | "position" | "created"),
            Kind::Note => {
                matches!(path, "title" | BODY | "place" | "created" | UPDATED | "source" | "pinned" | TRASHED | SECRET)
                    || member(&["tags/", "files/"])
            }
            // Meetings come later.
            Kind::Meeting | Kind::Unknown => false,
        }
    }

    /// Whether the value at `path` is a text the user typed: it remembers what it was written from, and
    /// two of them neither of which knew the other are both kept.
    pub(crate) fn is_text(self, path: &str) -> bool {
        match self {
            Kind::Note => path == BODY,
            Kind::Project => path == CONTEXT,
            Kind::Meeting => path == CONTEXT || path.starts_with(LINES),
            Kind::Device | Kind::Folder | Kind::Unknown => false,
        }
    }

    /// Whether the value at `path` is something the user would miss in the trash.
    fn is_missed(self, path: &str) -> bool {
        match self {
            Kind::Note => matches!(path, "title" | BODY),
            Kind::Meeting => path == "summary" || [LINES, "actions/", "fixes/"].iter().any(|p| path.starts_with(p)),
            Kind::Device | Kind::Project | Kind::Folder | Kind::Unknown => false,
        }
    }
}

/// What a device knows of one value. The value itself is read from the ordinary tables, but when they
/// hold something else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Field {
    /// When the value was given, and by which device.
    pub s: Stamp,
    /// The value's digest.
    pub h: Digest,
    /// Set when the tables hold something else than the value: the digest of what they hold (a
    /// folder whose name is taken here, a project not here yet, a lock kept here…). Reading that
    /// again is no change of the user's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub l: Option<Digest>,
    /// The value itself, with `l` only (`None`: no value).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v: Option<Value>,
    /// Kept apart: neither announced, sent nor written again. What a retention deleted here, and what
    /// may not leave (a line that cites something confidential).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub x: bool,
    /// Given here while the object was locked: not announced until the user unlocks it here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub p: bool,
    /// What whoever gave the value had seen. Of a text ([`Kind::is_text`]): the texts it was written
    /// from, itself included. Of [`TRASHED`]: the values the object was thrown away with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<Seen>,
    /// The device whose files of the online space hold this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c: Option<DeviceId>,
}

impl Field {
    fn new(s: Stamp, h: Digest) -> Field {
        Field { s, h, l: None, v: None, x: false, p: false, b: None, c: None }
    }

    /// The texts this one was written from, itself included.
    fn known(&self) -> Seen {
        let mut seen = self.b.clone().unwrap_or_default();
        seen.add(self.s);
        seen
    }
}

/// An object deleted for good, and the changes whoever deleted it had seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tombstone {
    pub s: Stamp,
    pub seen: Seen,
}

/// Why a text that does not stay is not simply an earlier one of the text that does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// Both were there before the devices were linked.
    Before,
    /// Neither knew the other: a conflict.
    Conflict,
}

/// A text that did not stay, and that the one that did was not written from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lost {
    pub path: String,
    /// Whose it was.
    pub side: Side,
    pub why: Why,
}

/// Whose value stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Mine,
    Theirs,
}

/// What [`ObjectState::absorb`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Absorbed {
    /// The paths whose value is now theirs: to be written to the tables.
    pub taken: Vec<String>,
    /// The texts to keep some other way.
    pub lost: Vec<Lost>,
    /// Something another device would see changed: the object is to be announced again.
    pub changed: bool,
}

/// What the tables of a device hold of an object, as it is read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    /// The digest of each value; a path without one is not there.
    pub values: BTreeMap<String, Digest>,
    /// The paths whose value may not leave this device (a line that cites something confidential, a
    /// recording attached to a note).
    pub apart: BTreeSet<String>,
    /// The object is confidential.
    pub locked: bool,
}

impl Reading {
    fn of(&self, path: &str) -> Digest {
        self.values.get(path).cloned().unwrap_or_else(Digest::none)
    }
}

/// What a device knows of an object.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ObjectState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<Tombstone>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub f: BTreeMap<String, Field>,
}

impl ObjectState {
    /// Nothing was ever exchanged about it.
    pub(crate) fn is_blank(&self) -> bool {
        self.d.is_none() && self.f.is_empty()
    }

    /// Deleted, with no change its author had not seen: such a change brings the object back.
    pub(crate) fn is_dead(&self) -> bool {
        self.d.as_ref().is_some_and(|d| self.f.values().all(|f| d.seen.covers(f.s)))
    }

    /// Whether a value is not what the tables hold: to be tried again when what it waits for changes.
    pub(crate) fn is_pending(&self) -> bool {
        self.f.values().any(|f| f.l.is_some())
    }

    /// The greatest clock of its stamps.
    pub(crate) fn latest_clock(&self) -> u64 {
        let dead = self.d.as_ref().map_or(0, |d| d.s.clock.max(d.seen.latest()));
        self.f.values().map(|f| f.s.clock).fold(dead, u64::max)
    }

    /// Takes in what the tables hold now: what differs from what is known was given here, at the
    /// instant `stamp` gives for its path. Whether there is something to announce.
    pub(crate) fn notice(&mut self, k: Kind, read: &Reading, mut stamp: impl FnMut(&str) -> Stamp) -> bool {
        let mut given = Vec::new();
        let mut changed = !read.locked && self.unlock();
        let paths: BTreeSet<String> = self.f.keys().chain(read.values.keys()).cloned().collect();
        for path in paths {
            let now = read.of(&path);
            match self.f.get_mut(&path) {
                // Never announced: it stays so. Announced once: a value withheld is no deletion.
                None if read.apart.contains(&path) || now.is_none() => {}
                None => given.push((path, now)),
                Some(f) if read.apart.contains(&path) => f.x = true,
                Some(f) if f.x && now.is_none() => {}
                Some(f) if f.h == now => {
                    changed |= std::mem::take(&mut f.x);
                    f.l = None;
                    f.v = None;
                }
                Some(f) if f.l.as_ref() == Some(&now) => {}
                Some(_) => given.push((path, now)),
            }
        }
        changed |= given.iter().any(|(path, _)| !stays_private(path, read.locked));
        // Last what remembers the others: with their stamps of now.
        given.sort_by_key(|(path, _)| path == TRASHED);
        for (path, h) in given {
            let s = stamp(&path);
            self.set_here(k, [(path, h)], s, read.locked);
        }
        changed
    }

    /// Received values were just written: what the tables hold instead of a value is recorded, so
    /// that reading it again is no change of the user's. `value` gives the value of a path that may
    /// not be in the tables: received, or read before the write. Whether the write changed something
    /// else, which is a change of this device like another (a lock it reached, for one).
    pub(crate) fn settle(&mut self, read: &Reading, value: impl Fn(&str) -> Option<Value>) -> bool {
        let mut other = false;
        for (path, f) in &mut self.f {
            let now = read.of(path);
            if f.x || f.h == now {
                f.l = None;
                f.v = None;
            } else if let Some(v) = value(path) {
                f.l = Some(now);
                f.v = Some(v).filter(|v| !v.is_null());
            } else if f.l.is_some() {
                f.l = Some(now);
            } else {
                other |= !read.apart.contains(path);
            }
        }
        other || read.values.keys().any(|path| !self.f.contains_key(path) && !read.apart.contains(path))
    }

    /// The value at `path` is `value`, given at `s`, while the tables go on holding what they do, whose
    /// digest is `here`.
    pub(crate) fn hold(&mut self, path: &str, s: Stamp, value: &Value, here: Digest) {
        let mut f = Field::new(s, Digest::of(value));
        if f.h != here {
            f.l = Some(here);
            f.v = Some(value.clone()).filter(|v| !v.is_null());
        }
        self.f.insert(path.to_string(), f);
    }

    /// The values given here at `s`: each path with the digest of its value, and whether the object was
    /// `locked` then.
    pub(crate) fn set_here(&mut self, k: Kind, values: impl IntoIterator<Item = (String, Digest)>, s: Stamp, locked: bool) {
        let mut thrown_away = false;
        for (path, h) in values {
            let b = k.is_text(&path).then(|| {
                let mut known = self.f.get(&path).map(Field::known).unwrap_or_default();
                known.add(s);
                known
            });
            thrown_away |= path == TRASHED && !h.is_none();
            let p = stays_private(&path, locked);
            self.f.insert(path, Field { b, p, ..Field::new(s, h) });
        }
        // The values given at the same time included, but not its own stamp: of what was there before the
        // sync, every device gives its own under the same name.
        if thrown_away {
            let seen = Seen::of(self.f.iter().filter(|(path, _)| *path != TRASHED).map(|(_, f)| f.s));
            if let Some(f) = self.f.get_mut(TRASHED) {
                f.b = Some(seen);
            }
        }
    }

    /// The user unlocked the object here: what was given under the lock is announced. Whether there was
    /// anything.
    pub(crate) fn unlock(&mut self) -> bool {
        self.f.values_mut().fold(false, |any, f| std::mem::take(&mut f.p) | any)
    }

    /// Whether something was given here under a lock: only the user of this device makes it public. When
    /// it was last written tells nothing of it.
    pub(crate) fn has_private(&self) -> bool {
        self.f.iter().any(|(path, f)| f.p && path != UPDATED)
    }

    /// Whether the object is in the trash while whoever put it there had not seen what is written in
    /// it: it is to be taken out.
    pub(crate) fn is_missed(&self, k: Kind) -> bool {
        let Some(seen) = self.f.get(TRASHED).filter(|f| !f.h.is_none()).and_then(|f| f.b.as_ref()) else { return false };
        self.f.iter().any(|(path, f)| k.is_missed(path) && !f.h.is_none() && !seen.covers(f.s))
    }

    /// Every value given again here at `s`: what brings an object deleted elsewhere back.
    pub(crate) fn give_again(&mut self, k: Kind, s: Stamp) {
        for (path, f) in &mut self.f {
            f.s = s;
            f.c = None;
            if k.is_text(path) {
                f.b.get_or_insert_default().add(s);
            }
        }
        let seen = Seen::of([s]);
        if let Some(f) = self.f.get_mut(TRASHED).filter(|f| f.b.is_some()) {
            f.b.get_or_insert_default().join(&seen);
        }
    }

    /// The object was deleted for good here at `s`, everything known of it having been seen.
    pub(crate) fn bury(&mut self, s: Stamp) {
        let mut seen = self.d.take().map(|d| d.seen).unwrap_or_default();
        for f in self.f.values() {
            seen.add(f.s);
        }
        self.d = Some(Tombstone { s, seen });
        self.f.clear();
    }

    /// Merges what another device knows of the object into this.
    pub(crate) fn absorb(&mut self, theirs: &Object) -> Absorbed {
        let news = theirs.d.as_ref().is_some_and(|d| self.join_tombstone(d));
        let was_gone = self.d.is_some() && self.f.is_empty();
        let mut done = Absorbed { changed: news, ..Default::default() };
        for (path, t) in &theirs.f {
            let text = theirs.k.is_text(path);
            let mut new = Field { b: t.b.clone(), ..Field::new(t.s, Digest::of(&t.v)) };
            if text {
                new.b = Some(new.known());
            }
            let Some(mine) = self.f.get_mut(path) else {
                self.f.insert(path.clone(), new);
                done.taken.push(path.clone());
                done.changed = true;
                continue;
            };
            let side = if (new.s, &new.h) > (mine.s, &mine.h) { Side::Theirs } else { Side::Mine };
            if text {
                let (stays, goes, whose) = if side == Side::Theirs { (&new, &*mine, Side::Mine) } else { (&*mine, &new, Side::Theirs) };
                done.lost.extend(why_lost(stays, goes).map(|why| Lost { path: path.clone(), side: whose, why }));
                // Whichever stays, both are known from now on: the same conflict is settled once.
                let mut known = mine.known();
                known.join(&new.known());
                mine.b = Some(known.clone());
                new.b = Some(known);
            }
            if side == Side::Mine {
                continue;
            }
            done.changed = true;
            if new.h == mine.h {
                // The same value given again: the tables have nothing to write.
                mine.s = new.s;
                mine.c = None;
                mine.p = false;
                if !text {
                    mine.b = new.b;
                }
                continue;
            }
            if mine.x {
                // Kept apart here: a later value is not written either.
                new.x = true;
            } else {
                done.taken.push(path.clone());
            }
            *mine = new;
        }
        if was_gone && self.is_dead() {
            // Values its deletion had seen, from a device that has not heard of it: still deleted.
            self.f.clear();
            return Absorbed { changed: news, ..Default::default() };
        }
        done
    }

    /// Adds another device's deletion. Whether that said something new.
    fn join_tombstone(&mut self, d: &Tombstone) -> bool {
        match &mut self.d {
            None => {
                self.d = Some(d.clone());
                true
            }
            Some(mine) => {
                let later = d.s > mine.s;
                mine.s = mine.s.max(d.s);
                mine.seen.join(&d.seen) || later
            }
        }
    }

    /// Whether `theirs` tells of a deletion this device has not heard of whole.
    pub(crate) fn lacks_deletion(&self, theirs: &Header) -> bool {
        let mut mine = ObjectState { d: self.d.clone(), f: BTreeMap::new() };
        theirs.d.as_ref().is_some_and(|d| mine.join_tombstone(d))
    }

    /// What to ask of the device that announces `theirs`: the paths whose value is later there, none
    /// for a deletion alone; `None` when it holds nothing new.
    pub(crate) fn wants(&self, theirs: &Header) -> Option<Want> {
        let mut merged = ObjectState { d: self.d.clone(), f: BTreeMap::new() };
        let news = theirs.d.as_ref().is_some_and(|d| merged.join_tombstone(d));
        let dead = merged.d.as_ref().is_some_and(|d| {
            let mut stamps = self.f.values().map(|f| f.s).chain(theirs.f.values().map(|m| m.s));
            stamps.all(|s| d.seen.covers(s))
        });
        let newer = |path: &str, mark: &Mark| self.f.get(path).is_none_or(|mine| !mine.x && *mark > Mark::of(mine.s, &mine.h));
        let p: Vec<String> = if dead { Vec::new() } else { theirs.f.iter().filter(|(p, m)| newer(p, m)).map(|(p, _)| p.clone()).collect() };
        (news || !p.is_empty()).then(|| Want { k: theirs.k, u: theirs.u.clone(), p })
    }
}

/// Whether what is given at `path` stays on this device while the object is `locked`: all but the lock
/// itself and the trash.
fn stays_private(path: &str, locked: bool) -> bool {
    locked && path != SECRET && path != TRASHED
}

/// Why the text `goes`, replaced by `stays`, is to be kept some other way; `None` when `stays` was
/// written from it, says the same, or there was no text to lose.
fn why_lost(stays: &Field, goes: &Field) -> Option<Why> {
    if stays.h == goes.h || goes.h.is_none() {
        return None;
    }
    let known = stays.known();
    if !known.covers(goes.s) {
        return Some(Why::Conflict);
    }
    // Every device gives the texts it had before the sync under the same name: of those, only the
    // very one the other text was written from is known.
    let before = goes.s.device == DeviceId::BEFORE;
    let written_from = stays.s.device != DeviceId::BEFORE && known.clock(DeviceId::BEFORE) == Some(goes.s.clock);
    (before && !written_from).then_some(Why::Before)
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
