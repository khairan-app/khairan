//! What a device knows of each exchanged object, and the one rule that merges what two devices know.
//!
//! An object is a map of paths to values. Each path carries the stamp of its value; of two values, the
//! later one stays. Merging does not depend on the order, the way or the number of times things
//! arrive: devices that have seen the same changes hold the same objects.

use super::stamp::{DeviceId, Seen, SeenValue, SeenValues, Stamp};
use super::transcript::{Fix, Print, Told};
use super::value::Digest;
use super::wire::{Header, Mark, Object, Want};
use crate::day_text::{self, Ends, Previous};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The path of a note's text.
pub(crate) const BODY: &str = "body";
/// The path of the context the user gave to a project or a meeting.
pub(crate) const CONTEXT: &str = "context";
/// The path of the day a note is the note of.
pub(crate) const DAY: &str = "day";
/// The path of the instant an object was made, which nobody changes.
const CREATED: &str = "created";
/// When a meeting took place.
pub(crate) const WHEN: &str = "when";
/// The path of a meeting's transcript.
pub(crate) const TRANSCRIPT: &str = "transcript";
/// Where the changes of a meeting's sentences are, by number.
pub(crate) const FIXES: &str = "fixes/";
/// Where the lines of a meeting's notepad are.
pub(crate) const LINES: &str = "lines/";
/// The path of a meeting's summary, and where its actions and its decisions are.
pub(crate) const SUMMARY: &str = "summary";
pub(crate) const ACTIONS: &str = "actions/";
pub(crate) const DECISIONS: &str = "decisions/";
/// Where the actions the user removed are.
pub(crate) const REMOVED: &str = "removed/";
/// What follows the path of an action or a decision for the sentences it comes from, the one of an action
/// for whether it is done and for what the agent's check says of it, and the one of a decision for the meeting that
/// replaced it.
pub(crate) const COMES_FROM: &str = "/from";
pub(crate) const DONE: &str = "/status";
pub(crate) const CHECK: &str = "/check";
pub(crate) const REPLACED: &str = "/replaced";
/// The path of what a project draws from its meetings.
pub(crate) const STATUS: &str = "status";
/// The path of the project a meeting is in.
pub(crate) const PROJECT: &str = "project";
/// The path of the file a meeting was imported from, and of when it was.
pub(crate) const IMPORT: &str = "import";
/// The path of a transcript's chapters, and where the passages kept of it are: a lock deletes both.
pub(crate) const CHAPTERS: &str = "chapters";
pub(crate) const EXTRACTS: &str = "extracts/";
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
        crate::inbound::device_sync::known(self, path).is_some()
    }

    /// The path of the folder or the project an object is in.
    pub(crate) fn place(self) -> Option<&'static str> {
        match self {
            Kind::Folder | Kind::Note => Some(PLACE),
            Kind::Meeting => Some(PROJECT),
            Kind::Device | Kind::Project | Kind::Unknown => None,
        }
    }

    /// Whether the value at `path` is a text the user typed: it remembers what it was written from, and
    /// two of them neither of which knew the other are both kept.
    pub(crate) fn is_text(self, path: &str) -> bool {
        match self {
            Kind::Note => path == BODY,
            Kind::Project => path == CONTEXT,
            Kind::Meeting => path == CONTEXT || path == TRANSCRIPT || path.starts_with(LINES),
            Kind::Device | Kind::Folder | Kind::Unknown => false,
        }
    }

    /// Whether the value at `path` is an action or a decision.
    fn is_an_item(self, path: &str) -> bool {
        self == Kind::Meeting && [ACTIONS, DECISIONS].iter().any(|group| path.strip_prefix(group).is_some_and(|uid| !uid.contains('/')))
    }

    /// The action or the decision that the value at `path` is said of: the sentences it comes from, whether it is done,
    /// what its check found, what replaced it. That says nothing without it.
    fn said_of(self, path: &str) -> Option<&str> {
        let group = [ACTIONS, DECISIONS].into_iter().find(|group| self == Kind::Meeting && path.starts_with(group))?;
        let end = path.get(group.len()..)?.find('/')?;
        path.get(..group.len() + end)
    }

    /// Whether the value at `path` is something the user would miss in the trash: what was said, typed, written or
    /// imported, not what was ticked, checked or filed.
    fn is_missed(self, path: &str) -> bool {
        match self {
            Kind::Note => matches!(path, "title" | BODY),
            Kind::Meeting => {
                matches!(path, TRANSCRIPT | SUMMARY | CONTEXT | IMPORT)
                    || [LINES, FIXES].iter().any(|p| path.starts_with(p))
                    || self.is_an_item(path)
            }
            Kind::Device | Kind::Project | Kind::Folder | Kind::Unknown => false,
        }
    }

    /// Whether what was said at `path`, whose digest was `was`, says too much now that it is `now`: words that were
    /// taken away, a transcript, that changes when a sentence is deleted, or the correction of a sentence that is hidden
    /// or deleted since. Not what is only said otherwise, nor what another summary replaced.
    fn takes_back(self, path: &str, was: &Digest, now: &Digest) -> bool {
        if was.is_none() || was == now {
            return false;
        }
        let is_in = |groups: &[&str]| groups.iter().any(|group| path.starts_with(group));
        if self == Kind::Meeting && is_in(&[FIXES]) {
            let withdrawn = [Fix::Gone, Fix::Cut].map(|fix| Digest::of(&fix.to_value()));
            return withdrawn.contains(now) && !withdrawn.contains(was);
        }
        let holds_words = match self {
            Kind::Project => path == CONTEXT || is_in(&["docs/"]),
            Kind::Note => is_in(&["files/"]),
            Kind::Meeting => matches!(path, TRANSCRIPT | SUMMARY | CONTEXT) || is_in(&["docs/", LINES, EXTRACTS]),
            Kind::Device | Kind::Folder | Kind::Unknown => false,
        };
        holds_words && (path == TRANSCRIPT || now.is_none())
    }

    /// Whether the value at `path` may hold words of other objects: what the agent wrote from them, and the decision of
    /// another meeting that replaced one.
    fn quotes_others(self, path: &str) -> bool {
        match self {
            Kind::Project => path == STATUS,
            Kind::Meeting => path == SUMMARY || (self.said_of(path).is_some() && [CHECK, REPLACED].iter().any(|part| path.ends_with(part))),
            Kind::Device | Kind::Folder | Kind::Note | Kind::Unknown => false,
        }
    }

    /// Whether the value at `path` quotes sentences of a transcript, or names some: it says nothing without them.
    pub(crate) fn quotes_the_transcript(self, path: &str) -> bool {
        let is_source = || [ACTIONS, DECISIONS].iter().any(|p| path.starts_with(p)) && path.ends_with(COMES_FROM);
        self == Kind::Meeting
            && (matches!(path, TRANSCRIPT | CHAPTERS) || path.starts_with(FIXES) || path.starts_with(EXTRACTS) || is_source())
    }

    /// Whether the end of the value at `path` comes with a lock, and says nothing the lock does not: what
    /// quotes a meeting, what its project had drawn from it, and what another one had replaced in it.
    pub(crate) fn ends_with_the_lock(self, path: &str) -> bool {
        match self {
            Kind::Project => path == STATUS,
            Kind::Meeting => {
                let is_said_of = |group: &str, what: &str| path.starts_with(group) && path.ends_with(what);
                path == CHAPTERS || path.starts_with(EXTRACTS) || is_said_of(ACTIONS, CHECK) || is_said_of(DECISIONS, REPLACED)
            }
            Kind::Device | Kind::Folder | Kind::Note | Kind::Unknown => false,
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
    /// Kept apart: neither announced nor sent, nor written again but for a line ([`is_held_back`]). What a retention deleted
    /// here, what may not leave (a line that cites something confidential), and what was said of an action or a decision that
    /// is nowhere any more ([`Kind::said_of`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub x: bool,
    /// Given here while the object was locked, or not told yet when it was: not announced until the user unlocks
    /// it here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub p: bool,
    /// Of a text ([`Kind::is_text`]): the texts it was written from, itself included. Of what is changed in a sentence under a
    /// lock too, as long as that is private ([`ObjectState::forget_unheard`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<Seen>,
    /// Of [`TRASHED`]: what the user would miss of the object ([`Kind::is_missed`]), as it was when it was
    /// thrown away; its place too, when that was with the folder or the project it was in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub o: Option<SeenValues>,
    /// Of what is written for the user, who may type something else instead: what they typed of it ([`typed`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub u: Option<Digest>,
    /// Of the text of a note of the day: the timed items it ends with ([`crate::day_text`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a: Option<Ends>,
    /// Of the text of a note: the digest of it without the blank lines it ends with, when it ends with some
    /// ([`day_text::kept`]). Of this device only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e: Option<Digest>,
}

impl Field {
    fn new(s: Stamp, h: Digest) -> Field {
        Field { s, h, l: None, v: None, x: false, p: false, b: None, o: None, u: None, a: None, e: None }
    }

    /// The texts this one was written from, itself included.
    pub(crate) fn known(&self) -> Seen {
        let mut seen = self.b.clone().unwrap_or_default();
        seen.add(self.s);
        seen
    }

    /// The value, for whoever deletes the object or throws it away with it.
    fn seen(&self) -> SeenValue {
        if self.b.is_some() { SeenValue::Text(self.known()) } else { SeenValue::Value(self.s) }
    }

    fn mark(&self) -> Mark {
        Mark::of(self.s, &self.h)
    }
}

/// An object deleted for good.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tombstone {
    /// The devices that deleted it, and when: what one did before goes with the object, even what it did not
    /// know of (a lock deletes, in its name, what only another device had).
    pub by: Seen,
    /// The values they had seen.
    pub seen: SeenValues,
}

impl Tombstone {
    /// Whether the value given at `s` at `path` goes with the object: whoever deleted it had given or seen it,
    /// nothing says when it was given, or nobody would miss it.
    fn covers(&self, path: &str, s: Stamp) -> bool {
        s.origin().clock == 0 || self.by.covers(s.given()) || self.seen.covers(path, s) || is_drawn(path)
    }

    /// Whether the value `mark` announces at `path` does not bring the object back: it goes with it, or it came with a lock,
    /// as the end of something, or as the lock that a meeting got from its project. Nobody put that one on the meeting.
    fn takes(&self, path: &str, mark: &Mark) -> bool {
        let came_with_a_lock = (mark.is_the_end() && Kind::Meeting.ends_with_the_lock(path)) || (path == SECRET && mark.s.only_follows());
        self.covers(path, mark.s) || came_with_a_lock
    }

    /// Adds another device's deletion. Whether that said something new.
    fn join(&mut self, other: &Tombstone) -> bool {
        self.by.join(&other.by) | self.seen.join(&other.seen)
    }

    /// The greatest clock of its stamps.
    pub(crate) fn latest_clock(&self) -> u64 {
        self.by.latest_clock().max(self.seen.latest_clock())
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
    /// When it was given; `None`: no other device was ever told of it.
    pub s: Option<Stamp>,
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
    /// What had been said of it says too much now.
    pub took_back: bool,
}

/// What the tables of a device hold of an object, as it is read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    /// The digest of each value; a path without one is not there.
    pub values: BTreeMap<String, Digest>,
    /// The paths whose value may not leave this device (a line that cites something confidential, a
    /// recording attached to a note).
    pub apart: BTreeSet<String>,
    /// The digests of the values that something else took some of away (a note a summary quoted, since withdrawn), as
    /// they were before.
    pub whole: BTreeMap<String, Digest>,
    /// The digests of what the user typed of the values that are also written for them ([`typed`]).
    pub typed: BTreeMap<String, Digest>,
    /// The text of a note of the day: what it ends with is found in it.
    pub day_text: Option<String>,
    /// The object is confidential.
    pub locked: bool,
    /// The folder or the project it was in was deleted here, which alone says where it is now.
    pub fell_out: bool,
}

impl Reading {
    pub(crate) fn of(&self, path: &str) -> Digest {
        self.values.get(path).cloned().unwrap_or_else(Digest::none)
    }

    /// Whether the action or the decision at `item` is there, one the user removed included.
    fn has(&self, item: &str) -> bool {
        is_somewhere(item, |path| self.values.contains_key(path))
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
    /// The sentences of a meeting that were exchanged.
    #[serde(default, skip_serializing_if = "Told::is_empty")]
    pub m: Told,
    /// What arrived for a meeting that was not finished here: merged once it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub q: Vec<Object>,
    /// Some of it arrived when the user is asked before anything goes (the group was read for the first time, or
    /// the database is an older copy): they are, should it delete the meeting or throw it away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub a: bool,
    /// Another device was told of a meeting that was not finished here, without what had changed in it since: all of it
    /// is announced again once it is, and once only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub r: bool,
    /// What a meeting known to the others already held when its database, an older copy, was opened while it was not
    /// finished: told once it is, that is as old as this says, unless it was changed since.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub c: BTreeMap<String, (Digest, Stamp)>,
}

impl ObjectState {
    /// Nothing was ever exchanged about it.
    pub(crate) fn is_blank(&self) -> bool {
        self.is_unread() && self.q.is_empty()
    }

    /// Nothing was taken in yet, whatever waits for it.
    pub(crate) fn is_unread(&self) -> bool {
        self.d.is_none() && self.f.is_empty()
    }

    /// Deleted, with no change its author had not seen: such a change brings the object back. What is
    /// kept apart does not count: nobody else hears of it.
    pub(crate) fn is_dead(&self) -> bool {
        self.d.as_ref().is_some_and(|d| self.f.iter().all(|(path, f)| f.x || d.takes(path, &f.mark())))
    }

    /// Whether whoever deleted the object for good had seen the text given at `path` at `s` ([`Lost::s`]): it went with it,
    /// whatever brings the object back.
    pub(crate) fn went(&self, path: &str, s: Option<Stamp>) -> bool {
        self.d.as_ref().zip(s).is_some_and(|(d, s)| d.covers(path, s))
    }

    /// The same for a text given at `s` before the link, that this device never told. The copies of a database may each hold
    /// another one there, and nothing says which is the later: only that very one was seen.
    pub(crate) fn went_untold(&self, path: &str, s: Stamp) -> bool {
        self.d.as_ref().is_some_and(|d| d.seen.ends_with(path, s))
    }

    /// Whether a device that does not have it has nothing to wait for: it was deleted, and all that its author had not
    /// seen, if anything, is a lock. Whoever gave that one keeps the object to itself.
    pub(crate) fn is_not_to_come(&self) -> bool {
        self.d.as_ref().is_some_and(|d| self.f.iter().all(|(path, f)| f.x || path == SECRET || d.covers(path, f.s)))
    }

    /// Whether a value is not what the tables hold: to be tried again when what it waits for changes.
    pub(crate) fn is_pending(&self) -> bool {
        !self.q.is_empty() || self.f.values().any(|f| f.l.is_some())
    }

    /// The greatest clock of its stamps.
    pub(crate) fn latest_clock(&self) -> u64 {
        let deleted = self.d.iter().chain(self.q.iter().filter_map(|o| o.d.as_ref()));
        let dead = deleted.map(Tombstone::latest_clock).fold(0, u64::max);
        let waiting = self.q.iter().flat_map(|o| o.f.values()).map(|f| f.s.clock);
        self.f.values().map(|f| f.s.clock).chain(waiting).fold(dead, u64::max)
    }

    /// Keeps `theirs` until the object is finished here. `ask`: see [`ObjectState::a`].
    pub(crate) fn put_off(&mut self, theirs: &Object, ask: bool) {
        if !self.q.contains(theirs) {
            self.q.push(theirs.clone());
            self.a |= ask;
        }
    }

    /// Whether what had been said of the object says too much, now that the tables hold `read`.
    pub(crate) fn says_too_much(&self, k: Kind, read: &Reading) -> bool {
        let was_told = |path: &String, f: &Field| !((f.x && !is_held_back(path)) || f.p || read.apart.contains(path));
        self.f.iter().any(|(path, f)| was_told(path, f) && k.takes_back(path, f.l.as_ref().unwrap_or(&f.h), &read.of(path)))
    }

    /// Takes in what the tables lost of the values known ([`Reading::whole`]): no change of the user's, but what
    /// follows from them. Whether there is something to announce.
    pub(crate) fn follow(&mut self, k: Kind, read: &Reading) -> bool {
        let mut changed = false;
        for (path, whole) in &read.whole {
            // What is left of a value was no more typed under a lock than it was.
            if let Some(f) = self.f.get_mut(path).filter(|f| !f.x && f.h == *whole) {
                (f.s, f.h, f.l, f.v) = (f.s.follow(), read.of(path), None, None);
                changed |= !f.p && !stays_private(k, path, &f.h, read.locked);
            }
        }
        changed
    }

    /// The values that changed here while what the user had typed of them did not, now that the tables hold `read`: a
    /// summary written again words an action otherwise, leaves it out or says it again, a call has another title, a
    /// sentence that a passage or the summary quoted is gone. Nobody typed that, and what was typed elsewhere meanwhile
    /// was not known.
    pub(crate) fn rewritten(&self, k: Kind, read: &Reading) -> BTreeSet<String> {
        if k != Kind::Meeting {
            return BTreeSet::new();
        }
        let summary = self.f.get(SUMMARY).map_or_else(Digest::none, |f| f.l.as_ref().unwrap_or(&f.h).clone());
        let is_the_same_summary = summary == read.of(SUMMARY);
        let nobody_typed_it = |path: &str, f: &Field| {
            let is_as_typed = || read.typed.get(path) == f.u.as_ref();
            if path == CHAPTERS || path.ends_with(COMES_FROM) {
                // Written with the summary. What a lock deletes is over since that lock.
                is_the_same_summary && !read.locked
            } else if path.starts_with(EXTRACTS) {
                // Only its user deletes a passage, or calls it something else.
                !read.of(path).is_none() && is_as_typed()
            } else if !(k.is_an_item(path) || path == "title") {
                false
            } else if read.of(path).is_none() {
                // One that is in neither list was not removed by the user.
                !read.has(path)
            } else {
                // They did not put it back in its list, nor type anything of it.
                !(f.h.is_none() && self.has(path)) && is_as_typed()
            }
        };
        let rewritten = self.f.iter().filter(|(path, f)| nobody_typed_it(path, f) && f.h != read.of(path));
        rewritten.map(|(path, _)| path.clone()).collect()
    }

    /// Takes in what the tables hold now: what differs from what is known was given here, at the
    /// instant `stamp` gives for its path and for when what it replaces was given. Whether there is something to announce.
    pub(crate) fn notice(&mut self, k: Kind, read: &Reading, mut stamp: impl FnMut(&str, Option<Stamp>) -> Stamp) -> bool {
        let mut given = Vec::new();
        let mut changed = self.opened(read.locked);
        let paths: BTreeSet<String> = self.f.keys().chain(read.values.keys()).cloned().collect();
        for path in paths.iter().cloned() {
            let now = read.of(&path);
            match self.f.get_mut(&path) {
                // Never announced: it stays so. Announced once: a value withheld is no deletion.
                None if read.apart.contains(&path) || now.is_none() => {}
                None => {
                    // An action removed before anyone was told of it may be in the list of another summary: not here.
                    let listed = path.strip_prefix(REMOVED).map(|uid| format!("{ACTIONS}{uid}"));
                    given.extend(listed.filter(|listed| !paths.contains(listed)).map(|listed| (listed, Digest::none())));
                    given.push((path, now));
                }
                Some(f) if read.apart.contains(&path) => f.x = true,
                // Said of an action or a decision that is nowhere here: where that stays, so does this.
                Some(f) if k.said_of(&path).is_some_and(|item| !read.has(item)) => (f.x, f.l, f.v) = (true, None, None),
                Some(f) if f.x && now.is_none() && !is_held_back(&path) => {}
                // Of one that came back, nobody else had said it.
                Some(f) if f.x && k.said_of(&path).is_some() => given.push((path, now)),
                Some(f) if f.h == now => {
                    changed |= std::mem::take(&mut f.x);
                    f.l = None;
                    f.v = None;
                }
                Some(f) if f.l.as_ref() == Some(&now) => {}
                Some(_) => given.push((path, now)),
            }
        }
        changed |= given.iter().any(|(path, now)| !stays_private(k, path, now, read.locked));
        let thrown_away = given.iter().any(|(path, now)| path == TRASHED && !now.is_none());
        // Last what remembers the others: with their stamps of now.
        given.sort_by_key(|(path, _)| path == TRASHED);
        for (path, h) in given {
            let was = self.f.get(&path);
            let s = stamp(&path, was.map(|f| f.s));
            let text = read.day_text.as_deref().filter(|_| path == BODY && !h.is_none());
            let ends = text.map(|text| {
                let previous =
                    was.filter(|f| !f.h.is_none()).map(|f| Previous { kept: f.e.as_ref().unwrap_or(&f.h), a: f.a.as_ref(), s: f.s });
                (day_text::ends_after(previous, text, s), day_text::kept(text))
            });
            self.set_here(k, [(path.clone(), h)], s, read.locked);
            if let Some(f) = self.f.get_mut(&path) {
                f.u = read.typed.get(&path).cloned();
                if let Some((a, e)) = ends {
                    (f.a, f.e) = (a, e);
                }
            }
        }
        if thrown_away && read.fell_out {
            // Not for itself: whoever had put it elsewhere misses it.
            self.see_in_the_trash(k, true);
        }
        changed
    }

    /// Received values were just written: what the tables hold instead of a value is recorded, so
    /// that reading it again is no change of the user's. `value` gives the value of a path that may
    /// not be in the tables: received, or read before the write. Whether the write changed something
    /// else, which is a change of this device like another (a lock it reached, for one).
    pub(crate) fn settle(&mut self, k: Kind, read: &Reading, value: impl Fn(&str) -> Option<Value>) -> bool {
        let mut other = false;
        // What is said of an action or a decision that is known to be gone waits for nothing.
        let is_of_nothing = |path: &&String| k.said_of(path).is_some_and(|item| !self.has(item));
        let of_nothing: BTreeSet<String> = self.f.keys().filter(is_of_nothing).cloned().collect();
        for (path, f) in &mut self.f {
            let now = read.of(path);
            if of_nothing.contains(path) {
                (f.x, f.l, f.v) = (true, None, None);
            } else if f.x || f.h == now {
                f.l = None;
                f.v = None;
                // It may be told again.
                other |= f.x && !now.is_none();
            } else if is_held_back(path) && read.apart.contains(path) {
                (f.x, f.l, f.v) = (true, None, None);
            } else if let Some(v) = value(path) {
                f.l = Some(now);
                f.v = Some(v).filter(|v| !v.is_null());
            } else if f.l.is_some() {
                f.l = Some(now);
            } else if read.apart.contains(path) {
                f.x = true;
            } else {
                other = true;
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
                (f.s, f.h, f.e) = (after(f.s.clock), is, None);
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
            let p = stays_private(k, &path, &h, locked);
            let b = (k.is_text(&path) || (p && path.starts_with(FIXES))).then(|| {
                let mut known = self.f.get(&path).map(Field::known).unwrap_or_default();
                known.add(s);
                known
            });
            thrown_away |= path == TRASHED && !h.is_none();
            // The same text given again ends as it did.
            let (a, e) = self.f.get(&path).filter(|f| f.h == h).map_or((None, None), |f| (f.a.clone(), f.e.clone()));
            self.f.insert(path, Field { b, p, a, e, ..Field::new(s, h) });
        }
        if thrown_away {
            // The values given at the same time included.
            self.see_in_the_trash(k, false);
            // It had been deleted for good and came back: it goes to the trash as anything else does.
            if let Some(f) = self.f.get_mut(CREATED).filter(|_| self.d.is_some()) {
                (f.s, f.p) = (s, stays_private(k, CREATED, &f.h, locked));
            }
        }
    }

    /// The user of this device locked the object: what was given here before and that no other device was told
    /// yet (`untold`) stays here, like what is given from now on.
    pub(crate) fn keep_back(&mut self, k: Kind, untold: impl Fn(Stamp) -> bool) {
        if self.w {
            return;
        }
        for (_, f) in self.f.iter_mut().filter(|(path, f)| stays_private(k, path, &f.h, true) && untold(f.s)) {
            f.p = true;
        }
    }

    /// The object is told: it is not confidential, or no longer. What was changed under a lock in a sentence that is neither
    /// here nor known of the others (`told`: those that are) is forgotten: nobody is to hear that there was one. A copy of
    /// this database may have a correction from before the sync: it is told that this one is over.
    pub(crate) fn forget_unheard(&mut self, told: &Told) {
        self.f.retain(|path, f| {
            let Some(of) = path.strip_prefix(FIXES).and_then(Print::parse).filter(|_| f.p) else { return true };
            let may_be_elsewhere = f.known().clock(DeviceId::BEFORE).is_some();
            f.b = None;
            told.has(of) || may_be_elsewhere
        });
    }

    /// The other devices are not to hear of the object: nothing of it was told, but its lock or the trash once they do
    /// (`Known::own`).
    pub(crate) fn never_told(&mut self) {
        for (_, f) in self.f.iter_mut().filter(|(path, _)| *path != SECRET && *path != TRASHED) {
            f.p = true;
        }
    }

    /// The tables no longer hold the `day` of this note, which another note has here: it goes on claiming it, and nobody
    /// hears of it.
    pub(crate) fn claim_day(&mut self, day: &str) {
        if let Some(f) = self.f.get_mut(DAY) {
            f.l = Some(Digest::none());
            f.v = Some(Value::String(day.to_string()));
        }
    }

    /// The tables hold the day of this note again ([`ObjectState::claim_day`]).
    pub(crate) fn holds_its_day(&mut self) {
        if let Some(f) = self.f.get_mut(DAY) {
            (f.l, f.v) = (None, None);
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
    pub(crate) fn unlock(&mut self) -> bool {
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

    /// Whether the devices say that it is confidential, or was at some time, for the one that deleted it for good: nothing else
    /// is told of it then.
    pub(crate) fn was_secret(&self) -> bool {
        self.is_secret() || self.d.as_ref().is_some_and(|d| d.seen.has(SECRET))
    }

    /// The object is in the trash, all that the user would miss of it having been seen as it is. `with_its_place`: it
    /// went there with the folder or the project it was in.
    fn see_in_the_trash(&mut self, k: Kind, with_its_place: bool) {
        let is_its_place = |path: &str| with_its_place && k.place() == Some(path);
        let missed = self.f.iter().filter(|(path, f)| is_its_place(path) || (k.is_missed(path) && !f.h.is_none()));
        let now: SeenValues = missed.map(|(path, f)| (path.clone(), f.seen())).collect();
        if let Some(f) = self.f.get_mut(TRASHED) {
            f.o.get_or_insert_default().join(&now);
        }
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
        // Out of any folder and project is a place too.
        let counts = move |path: &str, f: &Field, with: &SeenValues| {
            if k.place() == Some(path) { with.has(path) } else { k.is_missed(path) && !f.h.is_none() }
        };
        let lost = move |(path, f): &(&String, &Field)| with.is_some_and(|with| counts(path, f, with) && !with.covers(path, f.s));
        self.f.iter().filter(lost).map(|(_, f)| f)
    }

    /// The value at `path` given again here at `s`, unless it is kept apart: whoever deleted the object for good had
    /// not seen all of it. Whether that was done.
    pub(crate) fn say_again(&mut self, k: Kind, path: &str, s: Stamp) -> bool {
        let Some(h) = self.f.get(path).filter(|f| !f.x).map(|f| f.h.clone()) else { return false };
        self.set_here(k, [(path.to_string(), h)], s, false);
        true
    }

    /// Brings the object back as it is known here, that was deleted for good elsewhere. One value is given again, that no
    /// user changes, or its lock; `after` gives the stamp just after a clock. All the rest stays as old as it is: what was
    /// changed since on another device, that neither this one nor whoever deleted the object knows, is later.
    pub(crate) fn give_again(&mut self, k: Kind, mut after: impl FnMut(u64) -> Stamp) {
        let Some(d) = self.d.clone() else { return };
        let is_said = |path: &&String| self.f.get(*path).is_some_and(|f| !(f.x || f.p || f.h.is_none()) && !is_drawn(path));
        let first = [SECRET, CREATED, WHEN].map(String::from);
        let Some(path) = first.iter().chain(self.f.keys()).find(is_said).cloned() else { return };
        let mut s = after(d.seen.clock(&path).max(self.f[&path].s.clock));
        if d.covers(&path, s) {
            // This device had deleted it too, before.
            s = after(d.latest_clock());
        }
        self.say_again(k, &path, s);
    }

    /// The object was deleted for good here at `s`, everything known of it having been seen.
    pub(crate) fn bury(&mut self, s: Stamp) {
        let mut d = self.d.take().unwrap_or_default();
        d.by.add(s);
        for (path, f) in &self.f {
            d.seen.add(path, &f.seen());
            if Kind::Meeting.is_an_item(path) && !self.has(path) {
                // What was said of it went with it, and may never have been told here.
                let said = [COMES_FROM, DONE, CHECK, REPLACED].map(|part| format!("{path}{part}"));
                for path in said.iter().filter(|path| Kind::Meeting.knows(path)) {
                    d.seen.add(path, &SeenValue::Value(f.s.given()));
                }
            }
        }
        *self = ObjectState { d: Some(d), ..Default::default() };
    }

    /// Deleted elsewhere, the object went from here too: only that is remembered of it. Should it come back, no sentence
    /// that was exchanged before has been cut from it here.
    pub(crate) fn leave(&mut self) {
        *self = ObjectState { d: self.d.take(), ..Default::default() };
    }

    /// Deleted elsewhere, the object may have stayed for a value whoever deleted it had not seen, that a change of theirs
    /// ended since (a passage, by the lock of its meeting). It goes now: whoever still has that value is to know that it is
    /// over. Whether that says something new.
    pub(crate) fn take_along(&mut self) -> bool {
        if !self.is_dead() {
            return false;
        }
        let Some(d) = &mut self.d else { return false };
        let gone = self.f.iter().filter(|(_, f)| !f.x && !f.p && f.s.origin().clock > 0);
        gone.fold(false, |more, (path, f)| d.seen.add(path, &f.seen()) | more)
    }

    /// The sentences of a meeting go, deleted by the retention of this device alone: what quotes them is
    /// kept apart, and nothing is remembered of them.
    pub(crate) fn leave_transcript(&mut self, k: Kind) {
        for f in self.f.iter_mut().filter(|(path, _)| k.quotes_the_transcript(path)).map(|(_, f)| f) {
            (f.x, f.l, f.v) = (true, None, None);
        }
        self.m = Told::default();
    }

    /// Merges what another device knows of the object into this.
    pub(crate) fn absorb(&mut self, theirs: &Object) -> Absorbed {
        let mut news = theirs.d.as_ref().is_some_and(|d| self.join_tombstone(d));
        let was_gone = self.d.is_some() && self.f.is_empty();
        let mut done = Absorbed::default();
        // What is said of an action or a decision comes after it.
        let (said, others): (Vec<_>, Vec<_>) = theirs.f.iter().partition(|(path, _)| theirs.k.said_of(path).is_some());
        for (path, t) in others.into_iter().chain(said) {
            let text = theirs.k.is_text(path);
            let mut new = Field::new(t.s, Digest::of(&t.v));
            new.u = typed(path, &t.v);
            if text {
                new.b.clone_from(&t.b);
                new.b = Some(new.known());
                if theirs.k == Kind::Note {
                    new.a.clone_from(&t.a);
                    new.e = t.v.as_str().and_then(day_text::kept);
                }
            } else if path == TRASHED {
                new.o.clone_from(&t.o);
            }
            let is_of_an_item = theirs.k.said_of(path).map(|item| self.has(item));
            let came_back = is_of_an_item == Some(true) && self.is_apart_with_its_item(theirs.k, path);
            let is_new = came_back || !self.f.contains_key(path);
            if is_of_an_item == Some(false) {
                // It says nothing here, and nobody hears of it: only that it was seen counts, should the meeting be deleted.
                let f = self.f.entry(path.clone()).or_insert_with(|| new.clone());
                *f = Field { x: true, l: None, v: None, ..if (new.s, &new.h) > (f.s, &f.h) { new } else { f.clone() } };
                continue;
            }
            let Some(mine) = self.f.get_mut(path).filter(|_| !is_new) else {
                self.f.insert(path.clone(), new);
                done.taken.push(path.clone());
                done.changed = true;
                continue;
            };
            let is_later = (new.s, &new.h) > (mine.s, &mine.h);
            let side = if takes_over(self.d.as_ref(), path, new.s, mine.s, is_later) { Side::Theirs } else { Side::Mine };
            if text {
                let (stays, goes, whose) = if side == Side::Theirs { (&new, &*mine, Side::Mine) } else { (&*mine, &new, Side::Theirs) };
                done.lost.extend(why_lost(stays, goes).map(|why| Lost { path: path.clone(), side: whose, why, s: Some(goes.s) }));
                // Whichever stays, both are known from now on: the same conflict is settled once.
                let mut known = mine.known();
                known.join(&new.known());
                mine.b = Some(known.clone());
                new.b = Some(known);
            }
            if side == Side::Mine {
                // Said there too, it is no secret of this device, whenever it was typed here.
                mine.p &= new.h != mine.h;
                continue;
            }
            done.changed = true;
            // The device that wrote it hears only now of what was withdrawn: this one said it meanwhile.
            let is_withdrawn = new.s.only_follows() && theirs.k.quotes_others(path) && !mine.h.is_none() && new.h != mine.h;
            let is_apart = mine.x && !is_held_back(path);
            done.took_back |= !(is_apart || mine.p) && (is_withdrawn || theirs.k.takes_back(path, &mine.h, &new.h));
            if new.h == mine.h {
                // The same value given again: the tables have nothing to write.
                mine.s = new.s;
                mine.p = false;
                mine.o = new.o;
                (mine.a, mine.e) = (new.a, new.e);
                continue;
            }
            if is_apart {
                // A later value is not written either.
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

    /// What is known of the values whose path starts with `prefix`, by what follows it.
    pub(crate) fn members<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a Field)> {
        self.f.range(prefix.to_string()..).map_while(move |(path, f)| path.strip_prefix(prefix).map(|key| (key, f)))
    }

    /// Whether there is a value at `path`.
    fn holds(&self, path: &str) -> bool {
        self.f.get(path).is_some_and(|f| !f.h.is_none())
    }

    /// Whether the action or the decision at `item` is known to be there, one the user removed included.
    fn has(&self, item: &str) -> bool {
        is_somewhere(item, |path| self.holds(path))
    }

    /// Whether the value at `path` is kept apart because what it is said of was nowhere, not for a transcript that a
    /// retention deleted here.
    fn is_apart_with_its_item(&self, k: Kind, path: &str) -> bool {
        let is_apart = |path: &str| self.f.get(path).is_some_and(|f| f.x);
        k.said_of(path).is_some() && is_apart(path) && !(k.quotes_the_transcript(path) && is_apart(TRANSCRIPT))
    }

    /// Whoever threw the object away does not miss it: its deletion for good takes that in as seen, and what
    /// was done of the trash before. Whether that said something new.
    fn nobody_misses_it(&mut self) -> bool {
        let thrown = self.f.get(TRASHED).filter(|f| !f.h.is_none()).map(Field::seen);
        self.d.as_mut().zip(thrown).is_some_and(|(d, seen)| d.seen.add(TRASHED, &seen))
    }

    /// The same as [`Tombstone::join`], when it may be the first one heard of.
    fn join_tombstone(&mut self, d: &Tombstone) -> bool {
        let first = self.d.is_none();
        self.d.get_or_insert_default().join(d) | first
    }

    /// Whether `theirs` tells of a deletion this device has not heard of whole.
    pub(crate) fn lacks_deletion(&self, theirs: &Header) -> bool {
        let mut mine = self.deletion();
        theirs.d.as_ref().is_some_and(|d| mine.join_tombstone(d))
    }

    /// What is known of its deletion alone, what waits included.
    fn deletion(&self) -> ObjectState {
        let mut mine = ObjectState { d: self.d.clone(), ..Default::default() };
        for d in self.q.iter().filter_map(|o| o.d.as_ref()) {
            mine.join_tombstone(d);
        }
        mine
    }

    /// What to ask of the device that announces `theirs`: the paths whose value is later there, none
    /// for a deletion alone; `None` when it holds nothing new.
    pub(crate) fn wants(&self, theirs: &Header) -> Option<Want> {
        let mut merged = self.deletion();
        let news = theirs.d.as_ref().is_some_and(|d| merged.join_tombstone(d));
        let dead = merged.d.as_ref().is_some_and(|d| {
            let mut mine = self.f.iter().filter(|(_, f)| !f.x);
            mine.all(|(path, f)| d.takes(path, &f.mark())) && theirs.f.iter().all(|(path, mark)| d.takes(path, mark))
        });
        let takes_over = |path: &str, mark: &Mark, mine: Mark| takes_over(merged.d.as_ref(), path, mark.s, mine.s, *mark > mine);
        let waits = |path: &str, mark: &Mark| {
            let mut waiting = self.q.iter().filter_map(|o| o.f.get(path)).map(|f| Mark::of(f.s, &Digest::of(&f.v)));
            waiting.any(|mine| !takes_over(path, mark, mine))
        };
        let newer = |path: &str, mark: &Mark| {
            let mine = self.f.get(path);
            mine.is_none_or(|mine| (!mine.x || is_held_back(path)) && takes_over(path, mark, mine.mark())) && !waits(path, mark)
        };
        // Of an action or a decision that is nowhere here, and does not come, nothing else is asked; of one that comes back,
        // all that is said of it.
        let comes = |path: &str| {
            let waits = || self.q.iter().any(|o| o.f.get(path).is_some_and(|f| !f.v.is_null()));
            theirs.f.get(path).is_some_and(|mark| newer(path, mark)) || self.holds(path) || waits()
        };
        let asks = |path: &str, mark: &Mark| match theirs.k.said_of(path) {
            None => newer(path, mark),
            Some(item) if !is_somewhere(item, comes) => false,
            Some(_) => newer(path, mark) || (self.is_apart_with_its_item(theirs.k, path) && !waits(path, mark)),
        };
        let p: Vec<String> = if dead { Vec::new() } else { theirs.f.iter().filter(|(p, m)| asks(p, m)).map(|(p, _)| p.clone()).collect() };
        // What waits is not asked for again: the rest is not all there is.
        let all = self.f.is_empty() && self.q.is_empty() && !p.is_empty();
        (news || !p.is_empty()).then(|| Want { k: theirs.k, u: theirs.u.clone(), all, p })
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

/// Whether the action or the decision at `item` is somewhere, in its list or among the actions the user removed: `holds`
/// says whether there is a value at a path.
fn is_somewhere(item: &str, holds: impl Fn(&str) -> bool) -> bool {
    holds(item) || item.strip_prefix(ACTIONS).is_some_and(|uid| holds(&format!("{REMOVED}{uid}")))
}

/// What the user typed of the value `v` at `path`, that something else may write too: the title of a meeting, the words of
/// an action or a decision, whom it is for, and when they set its date, which a later meeting may move; what they call a
/// passage, whose sentences may go. `None`: nothing.
pub(crate) fn typed(path: &str, v: &Value) -> Option<Digest> {
    let parts: &[(&str, &str)] = match path {
        "title" if v.get("source").is_some_and(|source| source == "user") => &[("source", "text")],
        path if Kind::Meeting.is_an_item(path) => &[("summary_text", "text"), ("owner_edited", "owner"), ("due_edited", "due_edited")],
        path if path.starts_with(EXTRACTS) => &[("title", "title")],
        _ => &[],
    };
    let typed = parts
        .iter()
        .filter(|(sign, _)| v.get(sign).is_some_and(|sign| *sign != Value::Bool(false)))
        .map(|(_, part)| ((*part).to_string(), v.get(part).cloned().unwrap_or_default()));
    let typed: serde_json::Map<String, Value> = typed.collect();
    (!typed.is_empty()).then(|| Digest::of(&Value::Object(typed)))
}

/// Whether the value at `path`, kept apart here, is a line of a notepad that only stays here for what it cites: what the other
/// devices do to it is done here too, and what is done to it here is told as soon as it may be.
fn is_held_back(path: &str) -> bool {
    path.starts_with(LINES)
}

/// Whether nobody would miss the value at `path`: the agent draws it from the rest, or it quotes the meeting that replaced a
/// decision, which says it too.
fn is_drawn(path: &str) -> bool {
    let is_of = |group: &str, part: &str| path.starts_with(group) && path.ends_with(part);
    // The day of a note is given by the app.
    matches!(path, STATUS | CHAPTERS | DAY) || is_of(ACTIONS, CHECK) || is_of(DECISIONS, REPLACED)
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

/// Whether the value given at `path`, whose digest is `h`, stays on this device while the object is
/// `locked`: all but the lock itself, what it deletes, and the trash.
fn stays_private(k: Kind, path: &str, h: &Digest, locked: bool) -> bool {
    locked && path != SECRET && path != TRASHED && !(h.is_none() && k.ends_with_the_lock(path))
}

/// Why the text `goes`, replaced by `stays`, is to be kept some other way; `None` when `stays` was
/// written from it, says the same, or there was no text to lose.
fn why_lost(stays: &Field, goes: &Field) -> Option<Why> {
    if stays.h == goes.h || goes.h.is_none() {
        return None;
    }
    let known = stays.known();
    let before = goes.s.device == DeviceId::BEFORE;
    // One typed under a lock never left this device. The others may still know of it: it told them it had kept
    // it aside, before its database was put back to an older copy. One from before the sync, a copy of it has.
    if (goes.p && !before) || !known.covers(goes.s) {
        return Some(Why::Conflict);
    }
    // Every device gives the texts it had before the sync under the same name: of those, only the
    // very one the other text was written from is known.
    let written_from = stays.s.device != DeviceId::BEFORE && known.clock(DeviceId::BEFORE) == Some(goes.s.clock);
    (before && !written_from).then_some(Why::Before)
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
