//! What a device knows of each exchanged object, and the one rule that merges what two devices know.
//!
//! An object is a map of paths to values. Each path carries the stamp of its value; of two values, the
//! later one stays. Merging does not depend on the order, the way or the number of times things
//! arrive: devices that have seen the same changes hold the same objects.

use super::stamp::{DeviceId, Seen, SeenValue, SeenValues, Stamp};
use super::value::Digest;
use super::wire::{Header, Mark, Object, Want};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The path of a note's text.
pub(crate) const BODY: &str = "body";
/// The path of the context the user gave to a project or a meeting.
pub(crate) const CONTEXT: &str = "context";
/// The path of the instant an object was made, which nobody changes.
const CREATED: &str = "created";
/// Where the lines of a meeting's notepad are.
pub(crate) const LINES: &str = "lines/";
/// The path of what a folder or a note is in.
pub(crate) const PLACE: &str = "place";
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
    /// Given here while the object was locked, or not told yet when it was: not announced until the user unlocks
    /// it here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub p: bool,
    /// Of a text ([`Kind::is_text`]): the texts it was written from, itself included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<Seen>,
    /// Of [`TRASHED`]: what the user would miss of the object ([`Kind::is_missed`]), as it was when it was
    /// thrown away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub o: Option<SeenValues>,
}

impl Field {
    fn new(s: Stamp, h: Digest) -> Field {
        Field { s, h, l: None, v: None, x: false, p: false, b: None, o: None }
    }

    /// The texts this one was written from, itself included.
    fn known(&self) -> Seen {
        let mut seen = self.b.clone().unwrap_or_default();
        seen.add(self.s);
        seen
    }

    /// The value, for whoever deletes the object or throws it away with it.
    fn seen(&self) -> SeenValue {
        if self.b.is_some() { SeenValue::Text(self.known()) } else { SeenValue::Value(self.s) }
    }
}

/// An object deleted for good, and the values whoever deleted it had seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tombstone {
    pub s: Stamp,
    pub seen: SeenValues,
}

impl Tombstone {
    /// Whether the value given at `s` at `path` goes with the object: whoever deleted it had seen it, or
    /// nothing says when it was given.
    fn covers(&self, path: &str, s: Stamp) -> bool {
        s.clock == 0 || self.seen.covers(path, s)
    }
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
    /// Whoever deleted the object for good had seen it.
    pub deleted: bool,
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
    /// Held back: it was locked when it was last read or told. Another device may have gone past what
    /// was given before, without reading it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub w: bool,
}

impl ObjectState {
    /// Nothing was ever exchanged about it.
    pub(crate) fn is_blank(&self) -> bool {
        self.d.is_none() && self.f.is_empty()
    }

    /// Deleted, with no change its author had not seen: such a change brings the object back. What is
    /// kept apart does not count: nobody else hears of it.
    pub(crate) fn is_dead(&self) -> bool {
        self.d.as_ref().is_some_and(|d| self.f.iter().all(|(path, f)| f.x || d.covers(path, f.s)))
    }

    /// Whether a device that does not have it has nothing to wait for: it was deleted, and all that its author had not
    /// seen, if anything, is a lock. Whoever gave that one keeps the object to itself.
    pub(crate) fn is_not_to_come(&self) -> bool {
        self.d.as_ref().is_some_and(|d| self.f.iter().all(|(path, f)| f.x || path == SECRET || d.covers(path, f.s)))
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
        let mut changed = self.opened(read.locked);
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

    /// The tables hold the same as `before`, said as in `now`: something it names goes by another name. What was
    /// told by the first one is given again at the instant `after` gives for its clock, just after it: that is
    /// no change of the user's. Whether there is something to announce.
    pub(crate) fn said_anew(&mut self, k: Kind, before: &Reading, now: &Reading, mut after: impl FnMut(u64) -> Stamp) -> bool {
        let mut given = false;
        for (path, f) in &mut self.f {
            let (was, is) = (before.of(path), now.of(path));
            if was == is {
                continue;
            }
            if f.h == was {
                (f.s, f.h) = (after(f.s.clock), is);
                if k.is_text(path) {
                    f.b = Some(f.known());
                }
                given = true;
            } else if f.l.as_ref() == Some(&was) {
                f.l = Some(is);
            }
        }
        given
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
        if thrown_away {
            // The values given at the same time included.
            let with = self.missed_values(k);
            if let Some(f) = self.f.get_mut(TRASHED) {
                f.o = Some(with);
            }
            // It had been deleted for good and came back: it goes to the trash as anything else does.
            if let Some(f) = self.f.get_mut(CREATED).filter(|_| self.d.is_some()) {
                (f.s, f.p) = (s, stays_private(CREATED, locked));
            }
        }
    }

    /// The user of this device locked the object: what was given here before and that no other device was told
    /// yet (`untold`) stays here, like what is given from now on.
    pub(crate) fn keep_back(&mut self, untold: impl Fn(Stamp) -> bool) {
        if self.w {
            return;
        }
        for (_, f) in self.f.iter_mut().filter(|(path, f)| stays_private(path, true) && untold(f.s)) {
            f.p = true;
        }
    }

    /// The object was read, `locked` or not. Whether that opened it: the user unlocked it here, or
    /// another device did. What was given under the lock is announced from now on, with what was given
    /// before it.
    pub(crate) fn opened(&mut self, locked: bool) -> bool {
        let held_back = std::mem::replace(&mut self.w, locked);
        !locked && (self.unlock() | held_back)
    }

    /// What was given under a lock is no longer private. Whether there was anything.
    fn unlock(&mut self) -> bool {
        self.f.values_mut().fold(false, |any, f| std::mem::take(&mut f.p) | any)
    }

    /// Whether something was given here under a lock: only the user of this device makes it public. When
    /// it was last written tells nothing of it.
    pub(crate) fn has_private(&self) -> bool {
        self.f.iter().any(|(path, f)| f.p && path != UPDATED)
    }

    /// Whether the devices say that it is confidential.
    pub(crate) fn is_secret(&self) -> bool {
        self.f.get(SECRET).is_some_and(|f| !f.h.is_none())
    }

    /// What the user would miss of the object, as it is.
    fn missed_values(&self, k: Kind) -> SeenValues {
        self.f.iter().filter(|(path, f)| k.is_missed(path) && !f.h.is_none()).map(|(path, f)| (path.clone(), f.seen())).collect()
    }

    /// Whether the object is in the trash while whoever put it there had not seen what is written in
    /// it: it is to be taken out.
    pub(crate) fn is_missed(&self, k: Kind) -> bool {
        self.lost_in_the_trash(k).any(|f| !f.p)
    }

    /// The same, what was typed here under a lock included: only this device has it, where the object
    /// stays out of the trash.
    pub(crate) fn is_missed_here(&self, k: Kind) -> bool {
        self.lost_in_the_trash(k).next().is_some()
    }

    /// What the user would miss of the object, that whoever put it in the trash had not seen.
    fn lost_in_the_trash(&self, k: Kind) -> impl Iterator<Item = &Field> {
        let with = self.f.get(TRASHED).filter(|f| !f.h.is_none()).and_then(|f| f.o.as_ref());
        let lost = move |(path, f): &(&String, &Field)| k.is_missed(path) && !f.h.is_none() && with.is_some_and(|w| !w.covers(path, f.s));
        self.f.iter().filter(lost).map(|(_, f)| f)
    }

    /// Every value given again here at `s`: what brings an object deleted elsewhere back.
    pub(crate) fn give_again(&mut self, k: Kind, s: Stamp) {
        for (path, f) in &mut self.f {
            f.s = s;
            if k.is_text(path) {
                f.b.get_or_insert_default().add(s);
            }
        }
        let now = self.missed_values(k);
        if let Some(with) = self.f.get_mut(TRASHED).and_then(|f| f.o.as_mut()) {
            with.join(&now);
        }
    }

    /// The object was deleted for good here at `s`, everything known of it having been seen.
    pub(crate) fn bury(&mut self, s: Stamp) {
        let mut seen = self.d.take().map(|d| d.seen).unwrap_or_default();
        for (path, f) in &self.f {
            seen.add(path, &f.seen());
        }
        *self = ObjectState { d: Some(Tombstone { s, seen }), ..Default::default() };
    }

    /// Merges what another device knows of the object into this.
    pub(crate) fn absorb(&mut self, theirs: &Object) -> Absorbed {
        let mut news = theirs.d.as_ref().is_some_and(|d| self.join_tombstone(d));
        let was_gone = self.d.is_some() && self.f.is_empty();
        let mut done = Absorbed::default();
        for (path, t) in &theirs.f {
            let text = theirs.k.is_text(path);
            let mut new = Field::new(t.s, Digest::of(&t.v));
            if text {
                new.b.clone_from(&t.b);
                new.b = Some(new.known());
            } else if path == TRASHED {
                new.o.clone_from(&t.o);
            }
            let Some(mine) = self.f.get_mut(path) else {
                self.f.insert(path.clone(), new);
                done.taken.push(path.clone());
                done.changed = true;
                continue;
            };
            let is_later = (new.s, &new.h) > (mine.s, &mine.h);
            let side = if takes_over(self.d.as_ref(), path, new.s, mine.s, is_later) { Side::Theirs } else { Side::Mine };
            if text {
                let (stays, goes, whose) = if side == Side::Theirs { (&new, &*mine, Side::Mine) } else { (&*mine, &new, Side::Theirs) };
                let deleted = self.d.as_ref().is_some_and(|d| d.covers(path, goes.s));
                done.lost.extend(why_lost(stays, goes).map(|why| Lost { path: path.clone(), side: whose, why, deleted }));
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
                mine.p = false;
                mine.o = new.o;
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
        news |= self.nobody_misses_it();
        done.changed |= news;
        if was_gone && self.is_dead() {
            // Values its deletion had seen, from a device that has not heard of it: still deleted.
            self.f.clear();
            return Absorbed { changed: news, ..Default::default() };
        }
        done
    }

    /// Whoever threw the object away does not miss it: its deletion for good takes that in as seen, and what
    /// was done of the trash before. Whether that said something new.
    fn nobody_misses_it(&mut self) -> bool {
        let thrown = self.f.get(TRASHED).filter(|f| !f.h.is_none()).map(Field::seen);
        self.d.as_mut().zip(thrown).is_some_and(|(d, seen)| d.seen.add(TRASHED, &seen))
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
        let mut mine = ObjectState { d: self.d.clone(), ..Default::default() };
        theirs.d.as_ref().is_some_and(|d| mine.join_tombstone(d))
    }

    /// What to ask of the device that announces `theirs`: the paths whose value is later there, none
    /// for a deletion alone; `None` when it holds nothing new.
    pub(crate) fn wants(&self, theirs: &Header) -> Option<Want> {
        let mut merged = ObjectState { d: self.d.clone(), ..Default::default() };
        let news = theirs.d.as_ref().is_some_and(|d| merged.join_tombstone(d));
        let dead = merged.d.as_ref().is_some_and(|d| {
            let mine = self.f.iter().filter(|(_, f)| !f.x).map(|(path, f)| (path, f.s));
            let mut all = mine.chain(theirs.f.iter().map(|(path, mark)| (path, mark.s)));
            all.all(|(path, s)| d.covers(path, s))
        });
        let newer = |path: &str, mark: &Mark| {
            let takes_over = |mine: Mark| takes_over(merged.d.as_ref(), path, mark.s, mine.s, *mark > mine);
            self.f.get(path).is_none_or(|mine| !mine.x && takes_over(Mark::of(mine.s, &mine.h)))
        };
        let p: Vec<String> = if dead { Vec::new() } else { theirs.f.iter().filter(|(p, m)| newer(p, m)).map(|(p, _)| p.clone()).collect() };
        (news || !p.is_empty()).then(|| Want { k: theirs.k, u: theirs.u.clone(), all: self.f.is_empty() && !p.is_empty(), p })
    }

    /// Whether `theirs` brings the object, deleted here, back without all it had: it was deleted after its
    /// values were asked for. It is to be asked for again, whole.
    pub(crate) fn lacks_the_rest(&self, theirs: &Object) -> bool {
        let was_gone = self.d.is_some() && self.f.is_empty();
        was_gone && !theirs.all && !theirs.f.is_empty() && {
            let mut merged = self.clone();
            merged.absorb(theirs);
            !merged.is_dead()
        }
    }
}

/// Whether the value given at `path` at `theirs` takes the place of the one given at `mine`: the later one stays, but for
/// a value that went with the object, deleted for good (`d`), when the other is one that brings it back.
fn takes_over(d: Option<&Tombstone>, path: &str, theirs: Stamp, mine: Stamp, is_later: bool) -> bool {
    let went = |s: Stamp| d.is_some_and(|d| d.covers(path, s));
    match (went(theirs), went(mine)) {
        (false, true) => true,
        (true, false) => false,
        _ => is_later,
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
    // One typed under a lock never left this device. The others may still know of it: it told them it had kept
    // it aside, before its database was put back to an older copy.
    if goes.p || !known.covers(goes.s) {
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
