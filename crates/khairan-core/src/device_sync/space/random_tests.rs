//! Three computers whose users do anything, and whose drives bring the files of the space as drives do: late, in any
//! order, in part first, twice, or not at all. The app is killed, a database is put back to an older copy, files are
//! lost. They end the same, nothing that was written is lost, and nothing that was locked is in any file.

use super::record::{Limits, Record};
use super::seal::Keys;
use super::testing::*;
use super::{Space, SpaceError, disk, names};
use crate::db::Db;
use crate::db::device_sync::random_tests::{Story, broken, check_the_end, have_meetings, use_apart};
use crate::db::device_sync::testing::{capture, column, killed_after, unnoticed};
use crate::db::device_sync::world::{World, name_of, notes_of, refuse_some, words_of_object, words_of_value};
use crate::device_sync::exchange::LeftOut;
use crate::device_sync::memory::Dice;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::{BODY, CONTEXT, Kind};
use crate::device_sync::wire::{FieldValue, Object};
use rusqlite::OptionalExtension;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// The games of each kind played every time: one with each of what [`play`] draws from them.
const SEEDS: std::ops::Range<u64> = 0..12;

/// The folder of the space on each computer, and what the drive does of it.
#[derive(Default)]
struct Drive {
    dirs: Vec<TempDir>,
    /// What the provider has.
    there: BTreeMap<String, Vec<u8>>,
    /// The files that were on each computer when its client last looked.
    known: Vec<BTreeSet<String>>,
    /// What is on its way to each computer: a file, or that there is none any more.
    coming: Vec<BTreeMap<String, Option<Vec<u8>>>>,
}

impl Drive {
    /// The folder of one more computer: whose space it is comes at once, the rest when it does.
    fn add(&mut self) -> PathBuf {
        let (dir, at) = (tempfile::tempdir().unwrap(), self.dirs.len());
        let path = dir.path().to_path_buf();
        self.dirs.push(dir);
        self.known.push(BTreeSet::new());
        self.coming.push(BTreeMap::new());
        self.start_again(at);
        self.arrive(at, names::MARKER);
        path
    }

    fn path(&self, at: usize, place: &str) -> PathBuf {
        disk::within(&self.dirs[at].path().join("Khairan"), place)
    }

    /// The client of the computer `at` starts from nothing: everything comes again.
    fn start_again(&mut self, at: usize) {
        let _ = fs::remove_dir_all(self.path(at, ""));
        self.known[at].clear();
        self.coming[at] = self.there.iter().map(|(place, bytes)| (place.clone(), Some(bytes.clone()))).collect();
    }

    /// Sends what the computer `at` wrote and deleted since its client last looked. The new files.
    fn look(&mut self, at: usize) -> Vec<String> {
        let now: BTreeSet<String> = files(self.dirs[at].path()).into_iter().filter(|place| !place.contains("~$")).collect();
        let before = std::mem::replace(&mut self.known[at], now.clone());
        for place in before.difference(&now) {
            self.there.remove(place);
            self.send(Some(at), place, None);
        }
        let new: Vec<String> = now.difference(&before).cloned().collect();
        for place in &new {
            let bytes = fs::read(self.path(at, place)).unwrap();
            // Another one was on its way: the provider keeps both.
            if let Some(Some(other)) = self.coming[at].remove(place)
                && other != bytes
                && is_record(place)
            {
                let copy = copy_of(place);
                self.there.insert(copy.clone(), other.clone());
                self.send(None, &copy, Some(other));
            }
            self.there.insert(place.clone(), bytes.clone());
            self.send(Some(at), place, Some(bytes));
        }
        new
    }

    /// `what` is on its way, as `place`, to every computer but `from`.
    fn send(&mut self, from: Option<usize>, place: &str, what: Option<Vec<u8>>) {
        for (_, coming) in self.coming.iter_mut().enumerate().filter(|(to, _)| Some(*to) != from) {
            coming.insert(place.into(), what.clone());
        }
    }

    /// The provider has the file at `place` no more.
    fn lose(&mut self, place: &str) {
        self.there.remove(place);
        self.send(None, place, None);
    }

    /// Something of what is on its way to the computer `at` arrives, or a part of it.
    fn bring(&mut self, at: usize, dice: &mut Dice) {
        let places: Vec<&String> = self.coming[at].keys().collect();
        let Some(place) = dice.pick(&places).cloned() else { return };
        if let Some(Some(bytes)) = self.coming[at].get(&place).filter(|_| dice.one_in(6)) {
            let part = usize::try_from(dice.below(bytes.len() as u64)).unwrap();
            self.store(at, &place, &bytes[..part]);
            self.known[at].insert(place);
        } else {
            self.arrive(at, &place);
        }
    }

    /// What is on its way to the computer `at` as `place`, if something is, arrives whole.
    fn arrive(&mut self, at: usize, place: &str) {
        match self.coming[at].remove(place) {
            Some(Some(bytes)) => {
                self.store(at, place, &bytes);
                self.known[at].insert(place.into());
            }
            Some(None) => {
                let _ = fs::remove_file(self.path(at, place));
                self.known[at].remove(place);
            }
            None => {}
        }
    }

    fn arrive_all(&mut self, at: usize) {
        let places: Vec<String> = self.coming[at].keys().cloned().collect();
        places.iter().for_each(|place| self.arrive(at, place));
    }

    fn store(&self, at: usize, place: &str, bytes: &[u8]) {
        let path = self.path(at, place);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

fn is_record(place: &str) -> bool {
    place.starts_with("devices/")
}

/// The name a drive gives to the second file of one name.
fn copy_of(place: &str) -> String {
    place.replace(names::SEALED, " (1).kdat")
}

/// How a computer uses the space.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Use {
    Read,
    Write,
    Check,
}

/// A computer whose database was put back to a copy that nothing marks, and that has not noticed yet.
struct Unaware {
    /// Its numbering, another one once it has.
    epoch: String,
    /// When the copy took the place of the database, in milliseconds.
    since: i64,
    /// The words written there since the copy was made, and all those of a note it wrote in since: two notes of one day are
    /// put together by whichever computer has both.
    lost: BTreeSet<String>,
}

struct Game {
    w: World,
    drive: Drive,
    /// The space, as the app of each computer has it open: none once it was killed, or lost it.
    spaces: Vec<Option<Space>>,
    /// The sizes of the files.
    limits: Limits,
    /// The computers meet each other too, now and then.
    is_direct: bool,
    /// An older copy of the database of each, and the words written there by then.
    copies: Vec<Option<(PathBuf, BTreeSet<String>)>>,
    /// Nothing tells that they are copies.
    are_unmarked: bool,
    unaware: Vec<Option<Unaware>>,
    /// Where they are.
    aside: TempDir,
    keys: Keys,
    /// How often each thing happened.
    seen: BTreeMap<&'static str, usize>,
}

impl Game {
    fn new(w: World, seed: u64) -> Game {
        go_back();
        Game {
            w,
            drive: Drive::default(),
            spaces: Vec::new(),
            limits: if seed.is_multiple_of(2) { TINY } else { Limits { objects: 99, bytes: 4_000, object: 1 << 20, ..TINY } },
            is_direct: seed % 4 < 2,
            copies: vec![None; 3],
            are_unmarked: seed % 5 < 2,
            unaware: (0..3).map(|_| None).collect(),
            aside: tempfile::tempdir().unwrap(),
            keys: Keys::of(&group()).unwrap(),
            seen: BTreeMap::new(),
        }
    }

    fn happened(&mut self, what: &'static str) {
        *self.seen.entry(what).or_default() += 1;
    }

    /// The computer `at`, that is linked, turns the space on.
    fn turn_on(&mut self, at: usize) {
        assert_eq!(at, self.spaces.len());
        self.drive.add();
        self.spaces.push(None);
        self.uses(at, Use::Write, None);
    }

    /// The next computer joins the group by the space alone.
    fn link(&mut self) {
        let at = self.w.devices.len();
        let knows: Vec<usize> = (0..at).filter(|i| !self.w.devices[*i].is_new()).collect();
        let host = self.w.dice.pick(&knows).unwrap();
        // The one that answers has written all it has.
        while !self.uses(host, Use::Write, None) {
            self.drive.arrive_all(host);
        }
        let file = names_of(self.drive.dirs[host].path(), &self.w.devices[host].id.to_string()).last().unwrap()[..10].parse().unwrap();
        self.w.say(format!("{host} lets {at} in, its last file is {file}"));
        let dir = self.drive.add();
        let numbers = (u32::try_from(at + 1).unwrap(), u32::try_from(host + 1).unwrap());
        let new = Computer::joining(self.w.dbs[at].clone(), numbers.0, &dir, (numbers.1, file));
        self.w.link_as(new.device);
        self.spaces.push(None);
    }

    /// The computer `at` uses the space, if it can; killed once it wrote something `killed` times. Whether all of it was
    /// done.
    fn uses(&mut self, at: usize, how: Use, killed: Option<usize>) -> bool {
        let d = &self.w.devices[at];
        // What the app does when it starts, or once it lost the space.
        let space = match self.spaces[at].take() {
            Some(space) => space,
            None => match Space::open(self.drive.dirs[at].path(), &group()) {
                Ok(space) => Space { limits: self.limits, ..space },
                Err(e) => {
                    self.w.say(format!("{at} cannot open the space: {e:#}"));
                    assert_eq!(SpaceError::of(&e), Some(SpaceError::NotReady), "{e:#}");
                    self.look(at);
                    return false;
                }
            },
        };
        if self.w.troubled {
            refuse_some(d, Some(Dice(self.w.dice.below(u64::MAX))));
        }
        let use_it = || match how {
            Use::Read => space.read(&d.engine, &mut |_| {}),
            Use::Write => space.write(&d.engine).map(drop),
            Use::Check => match space.read(&d.engine, &mut |_| {}) {
                Err(e) if !e.is::<LeftOut>() => Err(e),
                _ => space.check(&d.engine).map(drop),
            },
        };
        let done = match killed {
            Some(n) => killed_after(n, d, use_it),
            None => Some(use_it()),
        };
        if self.w.troubled {
            refuse_some(d, None);
        }
        let (is_done, is_over) = match &done {
            None => {
                self.w.say(format!("{at} is killed: {how:?}"));
                self.happened("killed");
                (false, true)
            }
            Some(Ok(())) => {
                self.w.say(format!("{at}: {how:?}"));
                (true, false)
            }
            Some(Err(e)) => {
                self.w.say(format!("{at}: {how:?}: {e:#}"));
                let why = SpaceError::of(e);
                let is_known = matches!(why, Some(SpaceError::NotReady | SpaceError::Missing)) || (self.w.troubled && e.is::<LeftOut>());
                self.w.check("failed", &(!is_known).then(|| format!("{e:#}")).into_iter().collect::<Vec<_>>());
                (false, why == Some(SpaceError::Missing))
            }
        };
        self.spaces[at] = (!is_over).then_some(space);
        self.look(at);
        self.w.answer(at);
        is_done
    }

    /// The client of the computer `at` looks at what it wrote: nothing that is under a lock anywhere is in it.
    fn look(&mut self, at: usize) {
        for place in self.drive.look(at).into_iter().filter(|place| is_record(place)) {
            let record = self.record_at(&place);
            let text = serde_json::to_string(&record).unwrap();
            let out = self.w.private.keys().filter(|word| text.contains(word.as_str())).cloned().collect();
            let leaked = self.w.leaked(out);
            self.w.check(&format!("leaked in {place}, written by {at}"), &leaked);
            let heard = self.w.heard_of(at);
            self.w.told_of(at, record.objects.into_iter().map(|o| o.u).collect(), &heard);
        }
    }

    /// What the provider has at `place`, that may be a copy of what was there.
    fn record_at(&self, place: &str) -> Record {
        let own = place.replace(" (1).kdat", names::SEALED);
        let plain = self.keys.open_record(&own, &self.drive.there[place]).unwrap_or_else(|| panic!("{place} does not open"));
        Record::from_bytes(&plain).unwrap()
    }

    /// Something happens, among the first `among` computers.
    fn go_on(&mut self, among: usize, locks: bool) {
        wait_minutes(1);
        for _ in 0..self.w.dice.below(3) {
            let to = self.w.one_of(among);
            self.drive.bring(to, &mut self.w.dice);
        }
        let at = self.w.one_of(among);
        match self.w.dice.below(40) {
            0..=19 => {
                self.w.act(at, locks);
                self.give_up_what_is_written_over(at);
                if self.w.devices[at].is_new() {
                    self.w.let_a_minute_pass(at);
                }
            }
            20..=25 => {
                self.uses(at, Use::Read, None);
                self.uses(at, Use::Write, None);
            }
            26 => drop(self.uses(at, Use::Read, None)),
            27 | 28 => drop(self.uses(at, Use::Write, None)),
            29 | 30 => {
                let hours = self.w.dice.below(30);
                self.w.say(format!("{hours} hours later"));
                wait(hours);
                self.uses(at, Use::Check, None);
            }
            31 | 32 => {
                let how = self.w.dice.pick(&[Use::Read, Use::Write, Use::Check]).unwrap();
                let n = usize::try_from(self.w.dice.below(25)).unwrap() + 1;
                self.uses(at, how, Some(n));
            }
            33 | 34 => {
                self.w.say(format!("a lot arrives on {at}"));
                (0..10).for_each(|_| self.drive.bring(at, &mut self.w.dice));
            }
            35..=37 if self.is_direct => {
                let from = (at + 1 + self.w.one_of(among - 1)) % among;
                self.w.read(at, from);
                self.happened("met");
            }
            35..=37 => {
                self.drive.arrive_all(at);
                self.uses(at, Use::Read, None);
            }
            _ => self.accident(at),
        }
        let d = &self.w.devices[at];
        if self.w.dice.one_in(4) && !d.is_new() {
            capture(d);
            self.w.check(&format!("not noticed on {at}"), &unnoticed(d));
        }
        self.w.check(&format!("broken on {at}"), &broken(&self.w.dbs[at]));
        self.w.check_locks();
    }

    /// One of the things that seldom happen.
    fn accident(&mut self, at: usize) {
        let pick = |w: &mut World, places: Vec<String>| w.dice.pick(&places.iter().collect::<Vec<_>>()).cloned();
        let records: Vec<String> = self.drive.there.keys().filter(|place| is_record(place) && !place.contains(" (1)")).cloned().collect();
        match self.w.dice.below(6) {
            0 => {
                self.w.say(format!("the drive of {at} starts again"));
                self.drive.start_again(at);
                self.happened("started again");
            }
            1 => {
                let Some(place) = pick(&mut self.w, records) else { return };
                self.w.say(format!("{place} is lost"));
                self.drive.lose(&place);
                self.happened("lost");
            }
            2 => {
                let Some(place) = pick(&mut self.w, records) else { return };
                self.w.say(format!("{place} is there twice"));
                let (copy, bytes) = (copy_of(&place), self.drive.there[&place].clone());
                self.drive.there.insert(copy.clone(), bytes.clone());
                self.drive.send(None, &copy, Some(bytes));
                self.happened("there twice");
            }
            3 => {
                self.w.say("what says whose space it is is lost");
                self.drive.lose(names::MARKER);
                self.happened("marker lost");
            }
            _ => {
                self.w.say(format!("the app of {at} starts again"));
                self.spaces[at] = None;
            }
        }
    }

    /// Now and then, the database of the computer `at` is copied, and put back later.
    fn copy_or_put_back(&mut self, step: usize) {
        let at = self.w.one_of(3);
        match self.copies[at].take() {
            None if self.w.dice.one_in(12) => {
                let path = self.aside.path().join(format!("{step}.db"));
                self.w.copy(at, &path);
                if self.are_unmarked {
                    unmark(&path);
                }
                let mut known = self.written_on(at);
                known.retain(|word| self.unaware[at].as_ref().is_none_or(|u| !u.lost.contains(word)));
                self.copies[at] = Some((path, known));
            }
            Some((copy, known)) if self.w.dice.one_in(25) => {
                let told: Vec<Object> =
                    self.drive.there.keys().filter(|place| is_record(place)).flat_map(|place| self.record_at(place).objects).collect();
                let since = jiff::Timestamp::now().as_millisecond();
                let notes = notes_of(&self.w.devices[at]);
                self.w.put_back(at, &copy, &told);
                self.unaware[at] = self.are_unmarked.then(|| {
                    let d = &self.w.devices[at];
                    let (writer, then) = (column(d, "SELECT writer FROM sync_state").remove(0), notes_of(d));
                    let last = |note: Option<&(BTreeMap<String, String>, _)>| note.and_then(|(writers, _)| writers.get(&writer)).cloned();
                    let wrote_since = notes.iter().filter(|&(uid, note)| last(Some(note)) > last(then.get(uid)));
                    let mut lost: BTreeSet<String> = wrote_since.flat_map(|(_, (_, words))| words.clone()).collect();
                    lost.extend(self.written_on(at).difference(&known).cloned());
                    Unaware { epoch: d.sync_place().unwrap().epoch, since, lost }
                });
                self.spaces[at] = None;
                self.happened("put back");
            }
            copy => self.copies[at] = copy,
        }
    }

    /// The words written on the computer `at`.
    fn written_on(&self, at: usize) -> BTreeSet<String> {
        self.w.written.iter().filter(|(_, on)| **on == at).map(|(word, _)| word.clone()).collect()
    }

    /// Something was written on the computer `at`. As long as nothing told it that its database is an older copy, what it
    /// says takes the place of what it had said of the same texts since (`docs/contracts.md` §10, « Known limits »).
    fn give_up_what_is_written_over(&mut self, at: usize) {
        let d = &self.w.devices[at];
        let Some(Unaware { epoch, since, lost }) = &self.unaware[at] else { return };
        if d.sync_place().unwrap().epoch != *epoch {
            self.unaware[at] = None;
            return;
        }
        let written = "SELECT kind || ' ' || id FROM sync_dirty WHERE kind IN ('note', 'project', 'meeting')";
        let written = column(d, &format!("{written} AND at >= {since}"));
        let mut gone = BTreeSet::new();
        for written in written {
            let (kind, id) = written.split_once(' ').unwrap();
            let kind = Kind::parse(kind);
            let Some(uid) = name_of(d, kind, id) else { continue };
            let mut over: BTreeSet<String> = self.w.devices.iter().flat_map(|d| words_of_object(d, kind, &uid)).collect();
            for place in self.drive.there.keys().filter(|place| is_record(place)) {
                let said = self.record_at(place).objects.into_iter().filter(|o| o.k == kind && o.u == uid).flat_map(|o| o.f);
                let texts = said.filter(|(path, _)| kind == Kind::Meeting || [BODY, CONTEXT].contains(&path.as_str()));
                over.extend(texts.flat_map(|(_, f)| words_of_value(&f.v)));
            }
            let here = words_of_object(d, kind, &uid);
            over.retain(|word| lost.contains(word) && !here.contains(word));
            gone.append(&mut over);
        }
        self.w.give_up(gone);
    }

    /// Everything arrives everywhere, and every computer reads and writes until none has anything new to say.
    fn settle(&mut self) {
        (0..self.w.devices.len()).for_each(|at| self.w.stop_listening(at));
        // What could not be saved is tried again at once by an app that starts.
        self.spaces.iter_mut().for_each(|space| *space = None);
        for round in 0.. {
            let before: Vec<String> = self.drive.there.keys().cloned().collect();
            let mut is_over = true;
            for at in 0..self.w.devices.len() {
                self.drive.arrive_all(at);
                is_over &= self.uses(at, Use::Read, None) && self.uses(at, Use::Write, None);
            }
            if is_over && self.drive.there.keys().eq(&before) && self.drive.coming.iter().all(BTreeMap::is_empty) {
                return;
            }
            self.w.check("they never agree", &if round < 15 { Vec::new() } else { self.new_since(&before) });
        }
    }

    /// The files the provider has now and did not have `before`, with what they say.
    fn new_since(&self, before: &[String]) -> Vec<String> {
        let new = self.drive.there.keys().filter(|place| is_record(place) && !before.contains(place));
        new.map(|place| format!("{place}: {}", serde_json::to_string(&self.record_at(place)).unwrap())).collect()
    }

    /// Everything was read, a computer that joins finds it all, and a day later nothing that was deleted or locked is in
    /// the files.
    fn check_the_files(&mut self, story: Story) {
        for (at, space) in self.spaces.iter().enumerate() {
            let visit = space.as_ref().unwrap().visit(&self.w.devices[at].engine).unwrap();
            let unread = |id: &DeviceId| !visit.is_read(*id).unwrap();
            let left = visit.devices().unwrap().into_iter().filter(unread);
            let left = left.map(|id| format!("{id}, read as far as {:?}: {:#?}", visit.read_so_far(id), visit.files_to_read(id).unwrap()));
            self.w.check(&format!("not all read by {at} ({})", self.w.devices[at].id), &left.collect::<Vec<_>>());
        }
        // One more computer: it finds it all at its first visit.
        self.w.dbs.push(Db::open_in_memory().unwrap());
        self.link();
        self.drive.arrive_all(3);
        self.uses(3, Use::Read, None);
        check_the_end(&mut self.w, story);

        wait(25);
        for at in 0..4 {
            self.uses(at, Use::Check, None);
        }
        self.settle();
        for (at, d) in self.w.devices.iter().enumerate() {
            // A folder that was put in something confidential is still where it was for the others, and they say so.
            let sql = "SELECT kind || ' ' || uid FROM sync_objects WHERE (state ->> '$.d' IS NOT NULL AND here = 0) \
                       OR (state ->> '$.w' AND kind <> 'folder')";
            let hidden: BTreeSet<String> = column(d, sql).into_iter().collect();
            let own = format!("devices/{}/", d.id);
            let mut too_much = Vec::new();
            for place in self.drive.there.keys().filter(|place| place.starts_with(&own)) {
                for o in self.record_at(place).objects.iter().filter(|o| hidden.contains(&format!("{} {}", o.k.as_str(), o.u))) {
                    // What went with the lock is said to be there no more.
                    let said = o.f.iter().filter(|(path, f)| !["secret", "trashed"].contains(&path.as_str()) && !f.v.is_null());
                    too_much.extend(said.map(|(path, _)| format!("{place}: {} {}: {path}", o.k.as_str(), o.u)));
                }
            }
            if !too_much.is_empty() {
                too_much.extend(self.drive.there.keys().filter(|place| place.starts_with(&own)).cloned());
            }
            self.w.check(&format!("still in the files of {at}"), &too_much);
            // A text written again since may still be there, with words that are also in something under a lock.
            let is_there_no_more = |o: &Object, path: &str, f: &FieldValue| {
                let sql = "SELECT state ->> ?3 FROM sync_objects WHERE kind=?1 AND uid=?2 AND state ->> ?4 <> '-'";
                let of = [o.k.as_str(), &o.u, &format!("$.f.{path}.s"), &format!("$.f.{path}.h")];
                let now: Option<String> = d.with(|c| c.query_row(sql, of, |r| r.get(0)).optional()).unwrap();
                [BODY, CONTEXT].contains(&path) && now.is_some_and(|now| now != f.s.to_string())
            };
            let mut said = String::new();
            for place in self.drive.there.keys().filter(|place| place.starts_with(&own)) {
                for o in &self.record_at(place).objects {
                    let still = o.f.iter().filter(|(path, f)| !is_there_no_more(o, path, f));
                    said.extend(still.map(|(_, f)| f.v.to_string()));
                }
            }
            let left: Vec<String> = self.w.in_no_file(at).into_iter().filter(|word| said.contains(word)).collect();
            self.w.check(&format!("hidden or deleted on {at}, and still in its files"), &left);
        }
    }
}

/// The names of the files of the device `id` in the folder `dir`, in their order.
fn names_of(dir: &Path, id: &str) -> Vec<String> {
    let start = format!("devices/{id}/");
    let own = files(dir).into_iter().filter_map(|place| Some(place.strip_prefix(&start)?.to_string()));
    own.filter(|name| name.ends_with(names::SEALED) && !name.contains(' ') && !name.starts_with("~$")).collect()
}

/// Plays one game to its end. Half of them have locks, half have meetings, in half the computers meet each other too, and
/// in a third the databases refuse to write now and then. What happened.
fn play(story: Story, seed: u64) -> BTreeMap<&'static str, usize> {
    let (locks, troubled) = (seed % 2 == 1, seed % 3 == 2);
    let dir = tempfile::tempdir().unwrap();
    let mut w = match story {
        Story::Linked | Story::PutBack => World::linked(seed),
        Story::Joined => World::of(seed, vec![Db::open_in_memory().unwrap()]),
    };
    w.say(format!("{story:?}, seed {seed}"));
    w.meetings = have_meetings(seed);
    if story == Story::Joined {
        use_apart(&mut w, locks, dir.path());
        w.link();
    }
    w.troubled = troubled;
    let mut game = Game::new(w, seed);
    match story {
        Story::Linked => {
            (0..3).for_each(|at| game.turn_on(at));
            (0..200).for_each(|_| game.go_on(3, locks));
        }
        Story::Joined => {
            game.turn_on(0);
            for among in 2..=3 {
                game.link();
                (0..40).for_each(|_| game.go_on(among, locks));
            }
            (0..60).for_each(|_| game.go_on(3, locks));
        }
        Story::PutBack => {
            (0..3).for_each(|at| game.turn_on(at));
            for step in 0..200 {
                game.copy_or_put_back(step);
                game.go_on(3, locks);
            }
        }
    }
    game.w.troubled = false;
    game.settle();
    check_the_end(&mut game.w, story);
    game.check_the_files(story);
    check_the_end(&mut game.w, story);
    game.seen
}

fn play_all(story: Story, all: &[&str]) {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for seed in SEEDS {
        play(story, seed).into_iter().for_each(|(what, n)| *seen.entry(what).or_default() += n);
    }
    assert!(all.iter().all(|what| seen.contains_key(what)), "{seen:?}");
}

const ACCIDENTS: [&str; 6] = ["killed", "met", "started again", "lost", "there twice", "marker lost"];

#[test]
fn whatever_the_drive_does_they_end_the_same_and_lose_nothing() {
    play_all(Story::Linked, &ACCIDENTS);
}

#[test]
fn whatever_the_drive_does_a_computer_can_join_by_it() {
    play_all(Story::Joined, &ACCIDENTS[..3]);
}

#[test]
fn whatever_copy_they_are_put_back_to_the_files_tell_the_rest() {
    play_all(Story::PutBack, &["put back"]);
}

/// Hundreds of games, by hand after a change to the space: `SEEDS=100..400`, in several processes at once (SQLite makes
/// the threads of one wait for each other).
#[test]
#[ignore = "by hand"]
fn many_games() {
    let seeds = std::env::var("SEEDS").unwrap_or_else(|_| "100..200".into());
    let (from, to) = seeds.split_once("..").unwrap();
    let mut failed = Vec::new();
    for seed in from.parse().unwrap()..to.parse().unwrap() {
        for story in [Story::Linked, Story::Joined, Story::PutBack] {
            if std::panic::catch_unwind(|| play(story, seed)).is_err() {
                failed.push((story, seed));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}
