#![cfg(test)]
//! The world of the random games (`random_tests`): three computers, what their users do, and what goes
//! wrong between them.

mod kept;
mod meetings;

pub(crate) use self::kept::Meetings;
pub(crate) use self::meetings::words_of_value;
use super::ids;
use super::objects::{self, Known};
use super::sentences::Row;
use super::snapshot;
use super::testing::*;
use crate::db::Db;
use crate::db::memo_versions::unpack;
use crate::db::memos::MemoChange;
use crate::device_sync::exchange::{Engine, Remote, Source, pull};
use crate::device_sync::memory::{Dice, Direct};
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::{BODY, CONTEXT, FIXES, Kind};
use crate::device_sync::wire::{Object, Page, Place, Want};
use crate::inbound::links::references;
use crate::model::{LinkKind, LinkRef};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What users do without a lock; past that, they lock and unlock.
const ACTS: u64 = 40;
const LOCKS: u64 = 6;

/// What the database refuses to write now and then, in a troubled world.
const REFUSED: [&str; 10] = [
    "INSERT ON main.memos",
    "UPDATE OF name ON main.memo_folders",
    "UPDATE OF body ON main.memo_bodies",
    "UPDATE OF context ON main.projects",
    "DELETE ON main.memos",
    "INSERT ON main.meetings",
    "INSERT ON main.segments",
    "UPDATE OF text ON main.notes",
    "INSERT ON main.actions",
    "DELETE ON main.meetings",
];

/// The first column of what `sql` selects, a number.
pub(crate) fn numbers(db: &Db, sql: &str) -> Vec<i64> {
    column(db, sql).iter().map(|n| n.parse().unwrap()).collect()
}

/// The word number `n` of a game.
fn word(n: u32) -> String {
    format!("mot{n}.")
}

/// The words of `text` a user wrote: each is written once in a game.
pub(crate) fn words_of(text: &str) -> impl Iterator<Item = String> {
    text.split_whitespace().filter(|w| w.starts_with("mot") && w.ends_with('.')).map(String::from)
}

/// The words `db` holds now, in the trash too, and whether each may leave it: it is somewhere that is not under a lock.
/// `earlier`: see [`meetings::words_when`].
fn words_held(db: &Db, earlier: bool) -> BTreeMap<String, bool> {
    let sql = "SELECT m.title || ' ' || b.body, max(m.confidential, coalesce(p.confidential, 0)) = 0 FROM memos m \
               JOIN memo_bodies b ON b.memo_id = m.id LEFT JOIN projects p ON p.id = m.project_id \
               UNION ALL SELECT name || ' ' || context, confidential = 0 FROM projects \
               UNION ALL SELECT f.text, p.confidential = 0 FROM project_files f JOIN projects p ON p.id = f.project_id";
    let texts: Vec<(String, bool)> = db.with(|c| c.prepare_cached(sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()).unwrap();
    let texts = texts.iter().flat_map(|(text, leaves)| words_of(text).map(|word| (word, *leaves)));
    let mut held = BTreeMap::new();
    for (word, leaves) in texts.chain(meetings::words_when(db, None, earlier)) {
        *held.entry(word).or_default() |= leaves;
    }
    held
}

/// The words `db` holds now, in the trash too.
pub(crate) fn words_in(db: &Db) -> BTreeSet<String> {
    words_held(db, false).into_keys().collect()
}

/// Those of them that may not leave `d`. What it was told of, and holds for the others, it tells: a line that cites what
/// is under a lock there, for one.
fn hidden_words(d: &Device, earlier: bool) -> BTreeSet<String> {
    let told = column(d, "SELECT state FROM sync_objects").concat();
    words_held(d, earlier).into_iter().filter(|(word, leaves)| !leaves && !told.contains(word)).map(|(word, _)| word).collect()
}

/// What `d` holds that is under a lock there, or that is not.
fn objects_of(d: &Db, locked: bool) -> impl Iterator<Item = (Kind, String)> {
    let all = TABLES.iter().flat_map(move |(kind, table)| column(d, &format!("SELECT id FROM {table}")).into_iter().map(|id| (*kind, id)));
    all.filter(move |(kind, id)| d.with(|c| snapshot::is_locked(c, *kind, id)).unwrap() == locked)
}

/// The words of the earlier texts of the notes `filter` selects.
pub(crate) fn words_of_histories(db: &Db, filter: &str) -> BTreeSet<String> {
    let packed: Vec<Vec<u8>> = db
        .with(|c| {
            let sql = format!("SELECT v.body FROM memo_versions v JOIN memos m ON m.id = v.memo_id WHERE {filter}");
            c.prepare(&sql)?.query_map([], |r| r.get(0))?.collect()
        })
        .unwrap();
    packed.iter().flat_map(|body| words_of(&unpack(body).unwrap()).collect::<Vec<_>>()).collect()
}

/// From now on, `db` refuses to write [`REFUSED`] when `dice` say so; with none, it refuses nothing.
pub(crate) fn refuse_some(db: &Db, dice: Option<Dice>) {
    let set = |c: &rusqlite::Connection| {
        let Some(dice) = dice else {
            return c.execute_batch(&(0..REFUSED.len()).map(|i| format!("DROP TRIGGER refuse_{i};")).collect::<String>());
        };
        let dice = std::sync::Mutex::new(dice);
        let flags = rusqlite::functions::FunctionFlags::SQLITE_UTF8;
        c.create_scalar_function("refuses", 0, flags, move |_| Ok(dice.lock().unwrap().one_in(6)))?;
        let trigger =
            |(i, what)| format!("CREATE TEMP TRIGGER refuse_{i} BEFORE {what} WHEN refuses() BEGIN SELECT RAISE(ABORT, 'refused'); END;");
        c.execute_batch(&REFUSED.iter().enumerate().map(trigger).collect::<String>())
    };
    db.with(set).unwrap();
}

/// Another device, and what it says. The line is cut when `cuts` say so.
struct Line<'a> {
    other: Direct<'a>,
    cuts: Option<Dice>,
    said: String,
    /// What names the sentences whose changes it told, each with its meeting.
    prints: BTreeSet<(String, String)>,
    /// The names of what it told of.
    names: BTreeSet<String>,
}

impl Remote for Line<'_> {
    fn changes(&mut self, since: Option<&Place>) -> anyhow::Result<Page> {
        let page = match &mut self.cuts {
            None => self.other.changes(since)?,
            Some(dice) => {
                anyhow::ensure!(!dice.one_in(4), "cut");
                // Small pages: something is always left for the next one.
                self.other.0.changes(self.other.1, since, 7)?
            }
        };
        self.said += &serde_json::to_string(&page)?;
        self.names.extend(page.objects.iter().map(|o| o.u.clone()));
        Ok(page)
    }

    fn values(&mut self, wants: &[Want]) -> anyhow::Result<Vec<Object>> {
        let objects = match &mut self.cuts {
            None => self.other.values(wants)?,
            Some(dice) => {
                anyhow::ensure!(!dice.one_in(4), "cut");
                self.other.0.values(wants, 300)?
            }
        };
        self.said += &serde_json::to_string(&objects)?;
        let prints =
            |o: &Object| o.f.keys().filter_map(|path| Some((o.u.clone(), path.strip_prefix(FIXES)?.to_string()))).collect::<Vec<_>>();
        self.prints.extend(objects.iter().flat_map(prints));
        Ok(objects)
    }

    fn file(&mut self, sha256: &str) -> anyhow::Result<Option<Vec<u8>>> {
        self.other.file(sha256)
    }
}

/// Three computers, and what their users know they wrote.
pub(crate) struct World {
    /// The database of each.
    pub dbs: Vec<Db>,
    /// Those that are linked, in the same order.
    pub devices: Vec<Device>,
    pub dice: Dice,
    /// A line may be cut, and a database may refuse to write.
    pub troubled: bool,
    /// The words made so far.
    made: u32,
    /// Those written as a text, or in one, and the computer each was written on.
    pub written: BTreeMap<String, usize>,
    /// Those whose user replaced or deleted what they were in, having seen it.
    pub given_up: BTreeSet<String>,
    /// The notes, the projects and the meetings the linked computers deleted for good, the projects merged into another
    /// included.
    deleted: Vec<(Kind, String)>,
    /// What has to stay of the meetings. `None`: there are none.
    pub meetings: Option<Meetings>,
    /// Those written under a lock, not unlocked since, and on which computers: the copies of a database
    /// hold what is locked in it.
    pub private: BTreeMap<String, BTreeSet<usize>>,
    /// The names of what a computer told of.
    named: BTreeSet<String>,
    /// What was public once on each computer.
    was_public: BTreeSet<(usize, Kind, String)>,
    /// The paths of the sources of the actions and the decisions that some computer had, and left out.
    pub left_out: BTreeSet<String>,
    log: Vec<String>,
    minutes: i64,
}

impl World {
    /// Computers that have nothing in common yet, with these databases.
    pub(crate) fn of(seed: u64, dbs: Vec<Db>) -> World {
        World {
            dbs,
            devices: Vec::new(),
            dice: Dice(seed),
            troubled: false,
            made: 0,
            written: BTreeMap::new(),
            given_up: BTreeSet::new(),
            deleted: Vec::new(),
            meetings: None,
            private: BTreeMap::new(),
            named: BTreeSet::new(),
            was_public: BTreeSet::new(),
            left_out: BTreeSet::new(),
            log: Vec::new(),
            minutes: 0,
        }
    }

    /// Three linked computers, empty.
    pub(crate) fn linked(seed: u64) -> World {
        let devices = vec![Device::first(1), Device::joining(2), Device::joining(3)];
        for d in &devices[1..] {
            sync(&devices[0], d);
        }
        World { dbs: devices.iter().map(|d| (**d).clone()).collect(), devices, ..World::of(seed, Vec::new()) }
    }

    /// One of the first `n` computers.
    pub(crate) fn one_of(&mut self, n: usize) -> usize {
        usize::try_from(self.dice.below(n as u64)).unwrap()
    }

    pub(crate) fn say(&mut self, what: impl Into<String>) {
        self.log.push(what.into());
    }

    /// Fails with all that was done when there is something in `found`.
    pub(crate) fn check(&self, what: &str, found: &[String]) {
        assert!(found.is_empty(), "{what}: {found:#?}\n{}", self.log.join("\n"));
    }

    /// Nothing written under a lock is on another computer.
    pub(crate) fn check_locks(&mut self) {
        for at in 0..self.dbs.len() {
            let there = words_in(&self.dbs[at]);
            let private = self.private.iter().filter(|(word, on)| !on.contains(&at) && there.contains(*word));
            let out = private.map(|(word, _)| word.clone()).collect();
            let leaked = self.leaked(out);
            self.check(&format!("leaked on {at}"), &leaked);
        }
    }

    /// Those of `out`, words written under a lock that left the computers they were written on, that might not. A user of
    /// another computer opened the others: they are private no more.
    pub(crate) fn leaked(&mut self, out: Vec<String>) -> Vec<String> {
        let may_leave = |word: &String| self.private[word].iter().any(|on| self.cites_nothing_private_now(&self.dbs[*on], word));
        let (open, leaked): (Vec<_>, Vec<_>) = out.into_iter().partition(may_leave);
        self.private.retain(|word, _| !open.contains(word));
        leaked
    }

    /// Whether `word` is in a line of a notepad that may leave `db` now that a user, of another computer maybe, deleted for
    /// good what it cites, or made it public.
    fn cites_nothing_private_now(&self, db: &Db, word: &str) -> bool {
        let lines = column(db, &format!("SELECT text FROM notes WHERE instr(text, '{word}') > 0"));
        let is_open = |link: &LinkRef| {
            let (kind, table) = if link.kind == LinkKind::Note { (Kind::Note, "memos") } else { (Kind::Meeting, "meetings") };
            let had = |uid: &str| db.with(|c| ids::gone_id(c, kind, uid)).unwrap();
            let is_public = format!("SELECT id FROM {table} WHERE CAST(id AS TEXT) = '{}' AND confidential = 0", link.target);
            self.deleted.iter().any(|(k, uid)| *k == kind && had(uid).as_ref() == Some(&link.target)) || !column(db, &is_public).is_empty()
        };
        lines.iter().flat_map(|text| references(text)).any(|r| is_open(&r.link)) && words_held(db, false).get(word) == Some(&true)
    }

    /// The device `to` reads the device `from`, as they do when they meet. Its user answers at once.
    pub(crate) fn read(&mut self, to: usize, from: usize) {
        self.say(format!("{to} reads {from}"));
        let (reader, other) = (&self.devices[to], &self.devices[from]);
        reader.engine.met(other.id, other.engine.read_so_far(Source::Direct(reader.id)).unwrap().as_ref()).unwrap();
        other.engine.met(reader.id, reader.engine.read_so_far(Source::Direct(other.id)).unwrap().as_ref()).unwrap();
        let heard = self.heard_of(from);
        let mut silent: BTreeSet<String> = [reader, other].into_iter().flat_map(kept::silent_on).collect();
        let mut line = Line {
            other: Direct(&other.engine, reader.id),
            cuts: None,
            said: String::new(),
            prints: BTreeSet::new(),
            names: BTreeSet::new(),
        };
        if self.troubled {
            refuse_some(reader, Some(Dice(self.dice.below(u64::MAX))));
            line.cuts = Some(Dice(self.dice.below(u64::MAX)));
        }
        let done = pull(&reader.engine, Source::Direct(other.id), &mut line, &mut |_| {});
        if self.troubled {
            refuse_some(reader, None);
        }
        // Not even what names a sentence, when it was under a lock from the start. The same moment of another meeting, one a
        // copy of the database holds too, names its own.
        let is_told = |id: &String, r: &Row| {
            name_of(other, Kind::Meeting, id).is_some_and(|meeting| line.prints.contains(&(meeting, r.of.to_string())))
        };
        let named = sentences_of(other).into_iter().filter(|(id, r)| is_told(id, r));
        let named: BTreeSet<String> = named.flat_map(|(_, r)| words_of(&r.sentence.text).collect::<Vec<_>>()).collect();
        let is_named = |word: &String| self.private.contains_key(word) && named.contains(word);
        let told = hidden_words(other, false).into_iter().filter(|word| line.said.contains(word) || is_named(word));
        self.check(&format!("{from} tells what it may not"), &told.collect::<Vec<_>>());
        self.told_of(from, line.names, &heard);
        match done {
            Err(e) => {
                assert!(self.troubled, "{e:#}\n{}", self.log.join("\n"));
                self.say(format!("   {e:#}"));
            }
            // Until it has read the group once, it tells nothing of what it holds.
            Ok(_) if self.devices[from].is_new() => {}
            Ok(_) => {
                silent.extend([to, from].into_iter().flat_map(|at| kept::silent_on(&self.devices[at])));
                self.meetings.iter_mut().for_each(|m| m.deeds.hears(to, from, &silent));
            }
        }
        self.answer(to);
    }

    /// The names of what was told of once, or that another computer than `at` knows of.
    pub(crate) fn heard_of(&self, at: usize) -> BTreeSet<String> {
        let others = self.devices.iter().enumerate().filter(|(other, _)| *other != at);
        let known = others.flat_map(|(_, d)| column(d, "SELECT uid FROM sync_objects WHERE state <> '{}'"));
        self.named.iter().cloned().chain(known).collect()
    }

    /// The computer `at` told of these `names`. There is something that always was confidential: nobody hears that,
    /// unless they had `heard` of it.
    pub(crate) fn told_of(&mut self, at: usize, names: BTreeSet<String>, heard: &BTreeSet<String>) {
        let d = &self.devices[at];
        let secrets = objects_of(d, true).filter(|(kind, id)| !self.was_public.contains(&(at, *kind, id.clone())));
        let named = secrets.filter_map(|(kind, id)| Some((format!("{} {id}", kind.as_str()), name_of(d, kind, id)?)));
        let told = named.filter(|(_, uid)| names.contains(uid) && !heard.contains(uid)).map(|(what, uid)| format!("{what}, {uid}"));
        self.check(&format!("{at} tells that there is"), &told.collect::<Vec<_>>());
        self.named.extend(names);
    }

    /// The words that the files of the computer `at` in the online space may not hold a day later: what is hidden there,
    /// and what was in the sentences and the lines that were deleted. What was said otherwise since may still be there.
    pub(crate) fn in_no_file(&self, at: usize) -> BTreeSet<String> {
        let (d, taken_out) = (&self.devices[at], self.meetings.iter().flat_map(|m| &m.taken_out));
        let mut all = hidden_words(d, true);
        let (there, told) = (words_in(d), column(d, "SELECT state FROM sync_objects").concat());
        all.extend(taken_out.filter(|word| !there.contains(*word) && !told.contains(*word)).cloned());
        all
    }

    /// The user of the computer `at` says what is to become of what others deleted, if they are asked.
    pub(crate) fn answer(&mut self, at: usize) {
        self.look_at_what_is_left_out(at);
        // What came may be under a lock at the next reading, before its user does anything.
        self.look_at_what_is_public(at);
        self.look_at_what_is_locked(at);
        let d = &self.devices[at];
        if d.sync_held().unwrap().is_none() {
            return;
        }
        let delete = self.dice.one_in(2);
        let mut gone = BTreeSet::new();
        if delete {
            let dying = |kind| column(d, &format!("SELECT local_id FROM sync_objects WHERE dying=1 AND here=1 AND kind='{kind}'"));
            gone.extend(dying("note").iter().flat_map(|id| given_up_with(d, id.parse().unwrap())));
            gone.extend(dying("project").iter().flat_map(|id| all_of_a_project(d, id.parse().unwrap())));
            gone.extend(dying("meeting").iter().flat_map(|id| meetings::words(d, Some(id))).map(|(word, _)| word));
        }
        let dying = "SELECT local_id FROM sync_objects WHERE dying=1 AND here=1 AND kind='meeting'";
        let kept = if delete { Vec::new() } else { column(d, dying).iter().map(|id| kept::start_of(d, id)).collect() };
        d.sync_answer(delete, "fr", &mut |_| {}).unwrap();
        self.meetings.iter_mut().for_each(|m| kept.iter().for_each(|start| m.deeds.done(at, start, false)));
        self.give_up(gone);
        self.say(format!("   the user of {at} lets things go: {delete}"));
    }

    /// A user, having seen them, replaced or deleted what these words were in.
    pub(crate) fn give_up(&mut self, words: impl IntoIterator<Item = String>) {
        for word in words {
            self.meetings.iter_mut().for_each(|m| m.gave_up(&word));
            self.given_up.insert(word);
        }
    }

    /// Every device reads the others until none has anything new to tell.
    pub(crate) fn settle(&mut self) {
        (0..self.devices.len()).for_each(|at| self.stop_listening(at));
        for round in 0.. {
            let before: Vec<u64> = self.devices.iter().map(Device::seq).collect();
            for (to, from) in [(0, 1), (1, 2), (2, 0), (1, 0), (2, 1), (0, 2)] {
                self.read(to, from);
            }
            if self.devices.iter().map(Device::seq).collect::<Vec<_>>() == before {
                return;
            }
            assert!(round < 15, "they never agree:\n{}", self.log.join("\n"));
        }
    }

    /// The next computer is linked.
    pub(crate) fn link(&mut self) {
        let at = self.devices.len();
        let d = Device::of(self.dbs[at].clone(), u32::try_from(at).unwrap() + 1, at > 0);
        self.link_as(d);
    }

    /// The next computer is linked, as `d`.
    pub(crate) fn link_as(&mut self, d: Device) {
        let at = self.devices.len();
        self.say(format!("{at} joins"));
        self.devices.push(d);
        self.give_up_with_what_is_deleted(at, |_| true);
    }

    /// What the others deleted, of the kinds `of` accepts, goes with what was written in it on the computer `at` before
    /// it had read them.
    fn give_up_with_what_is_deleted(&mut self, at: usize, of: impl Fn(Kind) -> bool) {
        let Some(d) = self.devices.get(at) else { return };
        let deleted = self.deleted.iter().filter(|(kind, _)| of(*kind));
        let gone: BTreeSet<String> = deleted.flat_map(|(kind, uid)| goes_with(d, *kind, uid)).collect();
        self.give_up(gone);
    }

    /// The database of the computer `at` is copied, as `copy`.
    pub(crate) fn copy(&mut self, at: usize, copy: &Path) {
        self.dbs[at].backup_to(copy).unwrap();
        self.say(format!("{at} is copied"));
        self.meetings.iter_mut().for_each(|m| m.deeds.copied(at, copy));
    }

    /// The database of the computer `at` is put back to `copy`. What no other one had read is gone with the
    /// disk. `told`: what is on its way to them.
    pub(crate) fn put_back(&mut self, at: usize, copy: &Path, told: &[Object]) {
        self.say(format!("{at} is put back to its copy"));
        let held = |db: &Db| {
            let mut words = words_in(db);
            words.extend(words_of_histories(db, "m.deleted_at IS NULL"));
            words
        };
        let had = held(&self.dbs[at]);
        // The others hid them too, and may have forgotten them since.
        let hidden = meetings::hidden_sentences(&self.dbs[at]);
        self.dbs[at] = Db::open(copy).unwrap();
        self.devices[at] = Device::on(self.dbs[at].clone());
        self.meetings.iter_mut().for_each(|m| m.deeds.put_back(at, copy));
        let left = self.words_that_stay(told);
        self.given_up.extend(had.difference(&left).cloned());
        let by_hand = meetings::worded_by_hand(&self.dbs, told);
        let waiting = self.devices.iter().flat_map(words_that_wait).collect();
        self.meetings.iter_mut().for_each(|m| m.put_back(&left, &waiting, &by_hand));
        self.give_up(hidden);
        let there: BTreeSet<String> = self.dbs.iter().flat_map(held).collect();
        self.private.retain(|word, _| there.contains(word));
        // What was deleted there since is back, by the copy alone.
        let back = held(&self.dbs[at]);
        self.private.iter_mut().filter(|(word, _)| back.contains(*word)).for_each(|(_, on)| ignore(on.insert(at)));
    }

    /// The words the computers hold, but in what one of them, or `told`, knows is deleted: whoever deleted it had seen
    /// them.
    fn words_that_stay(&self, told: &[Object]) -> BTreeSet<String> {
        let known = |d: &Device, kind, uid: &str| d.with(|c| Ok(objects::by_uid(c, kind, uid).unwrap())).unwrap();
        let goes = |d: &Device, kind, id: &str| {
            let uid = d.uid(kind, id);
            let Some(Known { mut state, .. }) = known(d, kind, &uid) else { return false };
            let on_its_way = told.iter().filter(|o| o.k == kind && o.u == uid).filter_map(|o| o.d.clone());
            for end in self.devices.iter().filter_map(|other| known(other, kind, &uid)?.state.d).chain(on_its_way) {
                state.absorb(&Object { k: kind, u: uid.clone(), all: false, d: Some(end), f: BTreeMap::new() });
            }
            state.is_dead()
        };
        let mut words = BTreeSet::new();
        for d in &self.devices {
            for id in numbers(d, "SELECT id FROM memos").into_iter().filter(|id| !goes(d, Kind::Note, &id.to_string())) {
                words.extend(words_of(&text_of(d, id).0).chain(words_of(&text_of(d, id).1)));
                words.extend(words_of_histories(d, &format!("m.id = {id} AND m.deleted_at IS NULL")));
            }
            for id in numbers(d, "SELECT id FROM projects").into_iter().filter(|id| !goes(d, Kind::Project, &id.to_string())) {
                words.extend(all_of_a_project(d, id));
            }
            for id in column(d, "SELECT id FROM meetings").iter().filter(|id| !goes(d, Kind::Meeting, id)) {
                words.extend(meetings::words(d, Some(id)).into_iter().map(|(word, _)| word));
            }
        }
        words
    }

    /// The user of the computer `at` does something.
    pub(crate) fn act(&mut self, at: usize, locks: bool) {
        // What the exchanges made since the last time too: a copy of a text, for one.
        self.look_at_what_is_public(at);
        if self.meetings.is_some() && self.dice.one_in(2) {
            return self.act_on_a_meeting(at, locks);
        }
        self.made += 1;
        let word = word(self.made);
        let what = self.dice.below(if locks { ACTS + LOCKS } else { ACTS });
        let mut act = Act::new(&self.dbs[at], &mut self.dice, &word);
        match what {
            0..=17 => act.on_a_note(what),
            18..=23 => act.on_a_folder(what),
            24..=33 => act.on_a_project(what),
            34..ACTS => act.on_the_day(what - 34),
            _ => act.on_a_lock(what - ACTS),
        }
        let Act { said, gone, deleted, moved, wrote, .. } = act;
        self.say(format!("{at}: {word} {said}"));
        self.meetings.iter_mut().for_each(|m| moved.iter().for_each(|start| m.deeds.done(at, start, false)));
        self.took_place(gone, deleted);
        if wrote {
            self.written.insert(word.clone(), at);
        }
        self.look_at_locks(at, &[word]);
    }

    /// A user gave up the words `gone`, and deleted these for good.
    fn took_place(&mut self, gone: BTreeSet<String>, deleted: Vec<(Kind, String)>) {
        self.give_up(gone);
        for (kind, uid) in deleted {
            let gone: BTreeSet<String> = self.devices.iter().flat_map(|d| goes_with(d, kind, &uid)).collect();
            self.give_up(gone);
            self.deleted.push((kind, uid));
        }
    }

    /// One more computer, whose database, at `copy`, is that of the computer `from`.
    pub(crate) fn add_copy(&mut self, from: usize, copy: &Path) {
        self.copy(from, copy);
        self.meetings.iter_mut().for_each(|m| m.deeds.put_back(self.dbs.len(), copy));
        for on in self.private.values_mut().filter(|on| on.contains(&from)) {
            on.insert(self.dbs.len());
        }
        let was_public: Vec<_> = self.was_public.iter().filter(|(at, ..)| *at == from).cloned().collect();
        self.was_public.extend(was_public.into_iter().map(|(_, kind, id)| (self.dbs.len(), kind, id)));
        self.dbs.push(Db::open(copy).unwrap());
    }

    fn look_at_what_is_public(&mut self, at: usize) {
        self.was_public.extend(objects_of(&self.dbs[at], false).map(|(kind, id)| (at, kind, id)));
    }

    /// A meeting that is confidential on the computer `at` has no passage and no chapter any more, nor will have once it is
    /// public.
    fn look_at_what_is_locked(&mut self, at: usize) {
        let locked = column(&self.dbs[at], "SELECT unixepoch(started_at) FROM meetings WHERE confidential <> 0");
        self.meetings.iter_mut().for_each(|m| m.lose_what_quotes(&locked));
    }

    /// Takes in what a new summary, or what it reads of the others, has just made the computer `at` leave out.
    fn look_at_what_is_left_out(&mut self, at: usize) {
        let left_out = "SELECT 'meeting ' || owner || ' ' || kind || 's/' || uid || '/from' FROM sync_items \
                        WHERE (kind = 'action' AND local_id NOT IN (SELECT id FROM actions UNION ALL SELECT id FROM removed_actions)) \
                        OR (kind = 'decision' AND local_id NOT IN (SELECT id FROM decisions))";
        self.left_out.extend(column(&self.dbs[at], left_out));
    }

    /// Those of `words`, just written on the computer `at`, that are under a lock are private; what the user has just made
    /// public is not any more.
    fn look_at_locks(&mut self, at: usize, words: &[String]) {
        self.look_at_what_is_public(at);
        self.look_at_what_is_locked(at);
        let held = words_held(&self.dbs[at], false);
        let is_hidden = |word: &str| held.get(word) == Some(&false);
        for word in words.iter().filter(|word| is_hidden(word)) {
            self.private.insert(word.clone(), BTreeSet::from([at]));
        }
        for (_, on) in self.private.iter_mut().filter(|(word, _)| !is_hidden(word)) {
            on.remove(&at);
        }
        self.private.retain(|word, on| held.get(word) != Some(&true) && !on.is_empty());
    }

    /// Until a computer has read the others, each act is made there a minute after the one before: that is all
    /// that tells which of two texts is the later one. What it has read of them keeps its date.
    pub(crate) fn let_a_minute_pass(&mut self, at: usize) {
        self.minutes += 1;
        let ago = |hours, minutes| {
            let then = jiff::SignedDuration::from_hours(hours) - jiff::SignedDuration::from_mins(minutes);
            khairan_protocol::iso8601(&jiff::ZonedDateTime::now().checked_sub(then).unwrap())
        };
        let (then, just_now) = (ago(24 * 20, self.minutes), ago(24 * 5, 0));
        for (table, column, kind, object) in [
            ("memos", "created_at", "note", "id"),
            ("memos", "updated_at", "note", "id"),
            ("memos", "pinned_at", "note", "id"),
            ("memos", "deleted_at", "note", "id"),
            ("memo_versions", "written_at", "note", "memo_id"),
            ("memo_folders", "created_at", "folder", "id"),
            ("projects", "created_at", "project", "id"),
            ("projects", "updated_at", "project", "id"),
            ("project_files", "added_at", "project", "project_id"),
            ("project_status", "updated_at", "project", "project_id"),
            ("meetings", "deleted_at", "meeting", "id"),
            ("meeting_shares", "imported_at", "meeting", "meeting_id"),
            ("meeting_context", "updated_at", "meeting", "meeting_id"),
            ("context_files", "added_at", "meeting", "meeting_id"),
            ("reports", "generated_at", "meeting", "meeting_id"),
            ("report_versions", "generated_at", "meeting", "meeting_id"),
            ("actions", "checked_at", "meeting", "meeting_id"),
            ("removed_actions", "removed_at", "meeting", "meeting_id"),
            ("decisions", "created_at", "meeting", "meeting_id"),
            ("decisions", "replaced_at", "meeting", "meeting_id"),
            ("extracts", "created_at", "meeting", "meeting_id"),
            ("extracts", "updated_at", "meeting", "meeting_id"),
        ] {
            let sql = format!(
                "UPDATE {table} SET {column}=?1 WHERE unixepoch({column}) > unixepoch(?2) AND NOT EXISTS (SELECT 1 FROM sync_objects o \
                 WHERE o.kind = '{kind}' AND o.local_id = CAST({table}.{object} AS TEXT) AND o.here = 1 AND o.state <> '{{}}')"
            );
            run(&self.dbs[at], &sql, &[&then, &just_now]);
        }
        self.give_up_with_what_is_deleted(at, |_| true);
    }
}

/// The name on every device of the object `id` of `db`, when it has one: looking at it gives it none.
pub(crate) fn name_of(db: &Db, kind: Kind, id: impl ToString) -> Option<String> {
    let id = id.to_string();
    let name = |c: &rusqlite::Connection| {
        let known = objects::by_local(c, kind, &id).unwrap();
        known.map_or_else(|| ids::kept_name(c, kind, &id), |k| Ok(Some(k.uid)))
    };
    db.with(name).unwrap()
}

/// The words that came to `d` for a meeting that is not finished there: they show once it is.
fn words_that_wait(d: &Device) -> Vec<String> {
    let waiting = d.with(|c| Ok(objects::select(c, "pending = 1", []).unwrap())).unwrap().into_iter().flat_map(|known| known.state.q);
    waiting.flat_map(|told| told.f.into_values()).flat_map(|f| words_of_value(&f.v)).collect()
}

/// The words of the texts of the object named `uid` on the computer `d`, those of its history included.
pub(crate) fn words_of_object(d: &Device, kind: Kind, uid: &str) -> BTreeSet<String> {
    match (kind, d.local(kind, uid)) {
        (Kind::Note, Some(id)) => given_up_with(d, id.parse().unwrap()),
        (Kind::Project, Some(id)) => words_of(&d.get_project(id.parse().unwrap()).unwrap().unwrap().context).collect(),
        (Kind::Meeting, Some(id)) => meetings::words(d, Some(&id)).into_iter().map(|(word, _)| word).collect(),
        _ => BTreeSet::new(),
    }
}

/// The words in the text of each note of `d`, and when each writer last wrote in that text.
pub(crate) fn notes_of(d: &Device) -> BTreeMap<String, (BTreeMap<String, String>, BTreeSet<String>)> {
    let known = "SELECT uid || ' ' || local_id || ' ' || (state -> '$.f.body.b') FROM sync_objects WHERE kind='note' AND here=1";
    let of = |note: &String| {
        let [uid, id, writers] = note.splitn(3, ' ').collect::<Vec<_>>()[..] else { panic!("{note}") };
        let words = words_of(&text_of(d, id.parse().unwrap()).1).collect();
        (uid.to_string(), (serde_json::from_str(writers).unwrap(), words))
    };
    column(d, &format!("{known} AND state -> '$.f.body.b' IS NOT NULL")).iter().map(of).collect()
}

/// The words that go when the note `id` is deleted: its history goes with it.
fn given_up_with(db: &Db, id: i64) -> BTreeSet<String> {
    let mut words = words_of_histories(db, &format!("m.id = {id}"));
    words.extend(words_of(&text_of(db, id).1));
    words
}

/// Those that go when it is thrown away: nobody reads the history of a note of the trash, and it may be
/// emptied anywhere.
fn hidden_with(db: &Db, id: i64) -> BTreeSet<String> {
    let now: BTreeSet<String> = words_of(&text_of(db, id).1).collect();
    words_of_histories(db, &format!("m.id = {id}")).into_iter().filter(|w| !now.contains(w)).collect()
}

/// The words of `d` that go with an object whoever deletes it on another computer, read there or not: the
/// history of a note, and what was written in the object before the computers were linked, unless others
/// replaced it since (those texts are given under one name by all the computers).
fn goes_with(d: &Device, kind: Kind, uid: &str) -> BTreeSet<String> {
    if kind == Kind::Meeting {
        return meetings::that_go_with(d, uid);
    }
    let path = if kind == Kind::Note { BODY } else { CONTEXT };
    let Some(id) = d.find(kind, uid) else { return BTreeSet::new() };
    let known = d.with(|c| Ok(objects::by_uid(c, kind, uid).unwrap())).unwrap();
    let is_before = known.and_then(|k| Some(k.state.f.get(path)?.s.device == DeviceId::BEFORE)).unwrap_or(true);
    match kind {
        Kind::Note if is_before => given_up_with(d, id),
        Kind::Note => words_of_histories(d, &format!("m.id = {id}")),
        _ if is_before => words_of(&d.get_project(id).unwrap().unwrap().context).collect(),
        _ => BTreeSet::new(),
    }
}

/// The words of the project `id`, its documents included.
fn all_of_a_project(db: &Db, id: i64) -> BTreeSet<String> {
    let mut words = documents(db, &format!("project_id={id}"));
    words.extend(words_of(&db.get_project(id).unwrap().unwrap().context));
    words
}

/// The words of the documents `filter` selects.
fn documents(db: &Db, filter: &str) -> BTreeSet<String> {
    column(db, &format!("SELECT text FROM project_files WHERE {filter}")).iter().flat_map(|text| words_of(text)).collect()
}

/// Something a user does.
struct Act<'a> {
    d: &'a Db,
    dice: &'a mut Dice,
    word: &'a str,
    /// The notes out of the trash, those in it, the folders and the projects.
    live: Vec<i64>,
    trashed: Vec<i64>,
    folders: Vec<i64>,
    projects: Vec<i64>,
    /// What was done, for the log.
    said: String,
    /// The words given up.
    gone: BTreeSet<String>,
    /// The notes and the projects deleted for good, those merged into another included.
    deleted: Vec<(Kind, String)>,
    /// When the meetings started that are in another project now, or in none.
    moved: Vec<String>,
    /// The new word is in a text now.
    wrote: bool,
}

impl<'a> Act<'a> {
    fn new(d: &'a Db, dice: &'a mut Dice, word: &'a str) -> Act<'a> {
        Act {
            d,
            dice,
            word,
            live: numbers(d, "SELECT id FROM memos WHERE deleted_at IS NULL ORDER BY id"),
            trashed: numbers(d, "SELECT id FROM memos WHERE deleted_at IS NOT NULL ORDER BY id"),
            folders: numbers(d, "SELECT id FROM memo_folders ORDER BY id"),
            projects: numbers(d, "SELECT id FROM projects ORDER BY id"),
            said: String::new(),
            gone: BTreeSet::new(),
            deleted: Vec::new(),
            moved: Vec::new(),
            wrote: false,
        }
    }

    /// When the meetings of that project started.
    fn meetings_of(&self, project: i64) -> Vec<String> {
        column(self.d, &format!("SELECT unixepoch(started_at) FROM meetings WHERE project_id = {project}"))
    }

    /// What the log calls it.
    fn name(&self, kind: Kind, id: i64) -> String {
        name_of(self.d, kind, id).map_or_else(|| format!("{} {id}", kind.as_str()), |uid| uid[..8].to_string())
    }

    fn does(&mut self, what: &str, kind: Kind, id: i64) {
        self.said = format!("{what} {}", self.name(kind, id));
    }

    /// Somewhere to put something: in a folder, at the root of a project, or in neither.
    fn spot(&mut self) -> (Option<i64>, Option<i64>) {
        let folder = self.dice.pick(&self.folders).filter(|_| !self.dice.one_in(3));
        let project = match folder {
            Some(f) => self.d.memo_folder(f).unwrap().unwrap().project_id,
            None => self.dice.pick(&self.projects).filter(|_| !self.dice.one_in(3)),
        };
        (project, folder)
    }

    fn in_the_spot(&mut self, (project, folder): (Option<i64>, Option<i64>)) {
        let named = |kind, id: Option<i64>| id.map_or("-".to_string(), |id| self.name(kind, id));
        self.said += &format!(" in {}/{}", named(Kind::Project, project), named(Kind::Folder, folder));
    }

    fn change(&self, id: i64, change: &MemoChange<'_>) {
        // Some are refused: into a project of the archives, out of a confidential one.
        ignore(self.d.update_memo(id, change));
    }

    /// The note `id` is about to be deleted for good.
    fn erases(&mut self, id: i64) {
        self.gone.extend(given_up_with(self.d, id));
        self.deleted.extend(name_of(self.d, Kind::Note, id).map(|uid| (Kind::Note, uid)));
    }

    fn on_a_note(&mut self, what: u64) {
        let (d, word) = (self.d, self.word);
        match (what, self.dice.pick(&self.live), self.dice.pick(&self.trashed)) {
            (0..=3, other, _) => {
                let (project, folder) = self.spot();
                if project.is_some_and(|p| d.get_project(p).unwrap().unwrap().archived) {
                    return;
                }
                let link = other.filter(|_| self.dice.one_in(3)).map(|id| format!(" [lien](steno:note/{id})")).unwrap_or_default();
                let id = note_in(d, &format!("Note {word}"), &format!("{word}{link}"), project, folder);
                self.does("new note", Kind::Note, id);
                self.in_the_spot((project, folder));
                self.wrote = true;
            }
            (4..=7, Some(id), _) => {
                let was = text_of(d, id).1;
                if self.dice.one_in(2) {
                    write(d, id, &format!("{was} {word}"));
                } else {
                    self.gone.extend(words_of(&was));
                    write(d, id, word);
                }
                self.does("writes", Kind::Note, id);
                self.wrote = true;
            }
            (8, Some(id), _) => {
                self.change(id, &MemoChange { title: Some(&format!("Titre {word}")), ..Default::default() });
                self.does("titles", Kind::Note, id);
            }
            (9, Some(id), _) => {
                let tags: Vec<String> = ["Un", "Deux", "Trois"].iter().filter(|_| self.dice.one_in(2)).map(|t| (*t).into()).collect();
                ignore(d.set_memo_tags(id, &tags).unwrap());
                self.does("tags", Kind::Note, id);
            }
            (10 | 11, Some(id), _) => {
                let (project, folder) = self.spot();
                let change = match folder {
                    Some(_) => MemoChange { folder_id: Some(folder), ..Default::default() },
                    None => MemoChange { project_id: Some(project), ..Default::default() },
                };
                self.change(id, &change);
                self.does("moves", Kind::Note, id);
                self.in_the_spot((project, folder));
            }
            (12 | 13, Some(id), _) => {
                self.does("throws away", Kind::Note, id);
                self.gone = hidden_with(d, id);
                ignore(d.trash_memo(id).unwrap());
            }
            (14, _, Some(id)) => {
                self.does("restores", Kind::Note, id);
                ignore(d.restore_memo(id).unwrap());
            }
            (15, _, Some(id)) => {
                self.does("erases", Kind::Note, id);
                self.erases(id);
                ignore(d.permanently_delete_memo(id).unwrap());
            }
            (16, _, Some(_)) if self.dice.one_in(3) => {
                self.said = "empties the trash".into();
                for id in self.trashed.clone() {
                    self.erases(id);
                }
                ignore(d.empty_memo_trash().unwrap());
            }
            (17, Some(id), _) if self.dice.one_in(2) => {
                ignore(d.set_memo_pinned(id, self.dice.one_in(2)).unwrap());
                self.does("pins", Kind::Note, id);
            }
            (17, Some(id), _) => {
                self.does("copies", Kind::Note, id);
                ignore(d.duplicate_memo(id, &format!("Copie {word}"), &[]));
            }
            _ => {}
        }
    }

    /// A few days, few times and a line that several computers type alike, so that their notes of the day meet.
    fn on_the_day(&mut self, what: u64) {
        let (d, word) = (self.d, self.word);
        let day = ["2026-12-01", "2026-12-02", "2026-12-03"][usize::try_from(self.dice.below(3)).unwrap()];
        if what <= 2 {
            let at = ["09:00", "10:00"][usize::try_from(self.dice.below(2)).unwrap()];
            let line = if self.dice.one_in(5) { "- **09:00** Café".to_string() } else { format!("- **{at}** {word}") };
            // Refused when the note is in an archived project.
            let Ok((_, _, card)) = d.add_day_note_line(day, &format!("Jour {day}"), &line) else { return };
            let id = card.id;
            self.wrote = line.ends_with(word);
            self.does("adds to the day", Kind::Note, id);
            return;
        }
        let Some(id) = d.day_note(day).unwrap().map(|card| card.id) else { return };
        let was = text_of(d, id).1;
        let mut lines: Vec<String> = was.lines().map(String::from).collect();
        let items: Vec<usize> = (0..lines.len()).filter(|&i| crate::day_text::timed(&lines[i]).is_some()).collect();
        let Some(i) = self.dice.pick(&items.iter().map(|&i| i64::try_from(i).unwrap()).collect::<Vec<_>>()) else { return };
        let i = usize::try_from(i).unwrap();
        match what {
            3 => {
                self.gone.extend(words_of(&lines[i]));
                lines[i] = format!("- **09:30** {word}");
                self.wrote = true;
                self.does("corrects a line of the day", Kind::Note, id);
            }
            4 => {
                lines[i] = lines[i].replacen("** ", "** [x] ", 1);
                self.does("ticks a line of the day", Kind::Note, id);
            }
            _ => {
                self.gone.extend(words_of(&lines.remove(i)));
                self.does("deletes a line of the day", Kind::Note, id);
            }
        }
        write(d, id, &lines.join("\n"));
    }

    fn on_a_folder(&mut self, what: u64) {
        let d = self.d;
        // The same few names, for some to be taken.
        let name = format!("Dossier {}", self.dice.below(4));
        let (project, parent) = self.spot();
        if what <= 19 {
            if let Ok(id) = d.create_memo_folder(&name, parent, project) {
                self.does(&format!("new folder {name}"), Kind::Folder, id);
                self.in_the_spot((project, parent));
            }
            return;
        }
        let Some(id) = self.dice.pick(&self.folders) else { return };
        match what {
            20 => {
                self.does(&format!("calls {name}"), Kind::Folder, id);
                ignore(d.rename_memo_folder(id, &name));
            }
            21 | 22 => {
                self.does("moves", Kind::Folder, id);
                self.in_the_spot((project, parent));
                ignore(d.move_memo_folder(id, parent, project, None));
            }
            _ if self.dice.one_in(2) => {
                self.does("deletes folder", Kind::Folder, id);
                let inside = "m.folder_id IN (WITH RECURSIVE sub(id) AS (SELECT {} UNION ALL \
                              SELECT f.id FROM memo_folders f JOIN sub ON f.parent_id = sub.id) SELECT id FROM sub)";
                for note in numbers(d, &format!("SELECT m.id FROM memos m WHERE {}", inside.replace("{}", &id.to_string()))) {
                    self.gone.extend(hidden_with(d, note));
                }
                ignore(d.delete_memo_folder(id).unwrap());
            }
            _ => {}
        }
    }

    fn on_a_project(&mut self, what: u64) {
        let (d, word) = (self.d, self.word);
        if what <= 25 {
            let id = project(d, &format!("Projet {word}"), word);
            self.does("new project", Kind::Project, id);
            self.wrote = true;
            return;
        }
        let (Some(id), other) = (self.dice.pick(&self.projects), self.dice.pick(&self.projects)) else { return };
        let was = d.get_project(id).unwrap().unwrap();
        match what {
            26 | 27 => {
                self.does("context of", Kind::Project, id);
                self.gone = words_of(&was.context).collect();
                d.update_project(id, &was.name, Some(word), None, None).unwrap();
                self.wrote = true;
            }
            28 => {
                self.does("document in", Kind::Project, id);
                d.add_project_file(id, &format!("{word}md"), "md", 12, word, false).unwrap();
                self.wrote = true;
            }
            29 => {
                if let Some(file) = self.dice.pick(&numbers(d, "SELECT id FROM project_files ORDER BY id")) {
                    self.said = format!("deletes the document {file}");
                    self.gone = documents(d, &format!("id={file}"));
                    ignore(d.delete_project_file(file).unwrap());
                }
            }
            30 if self.dice.one_in(2) => {
                self.does("deletes project", Kind::Project, id);
                self.gone = all_of_a_project(d, id);
                self.deleted.extend(name_of(self.d, Kind::Project, id).map(|uid| (Kind::Project, uid)));
                self.moved = self.meetings_of(id);
                ignore(d.delete_project(id, false).unwrap());
            }
            31 => {
                if let Some(into) = other.filter(|into| *into != id) {
                    self.does("merges", Kind::Project, id);
                    self.said += &format!(" into {}", self.name(Kind::Project, into));
                    let (uid, moved) = (name_of(self.d, Kind::Project, id), self.meetings_of(id));
                    if d.merge_projects(id, into).is_ok() {
                        self.deleted.extend(uid.map(|uid| (Kind::Project, uid)));
                        self.moved = moved;
                    }
                }
            }
            32 => {
                self.does(if was.archived { "takes out of the archives" } else { "archives" }, Kind::Project, id);
                d.set_project_archived(id, !was.archived).unwrap();
            }
            33 if !was.confidential => {
                self.does("status of", Kind::Project, id);
                d.save_project_status(id, &format!("État {word}"), None).unwrap();
            }
            _ => {}
        }
    }

    fn on_a_lock(&mut self, what: u64) {
        let d = self.d;
        if what < 4 {
            let Some(id) = self.dice.pick(&self.live) else { return };
            let on = !is_secret(d, id);
            self.does(if on { "locks" } else { "unlocks" }, Kind::Note, id);
            self.change(id, &MemoChange { confidential: Some(on), ..Default::default() });
        } else if let Some(id) = self.dice.pick(&self.projects) {
            let on = !d.get_project(id).unwrap().unwrap().confidential;
            self.does(if on { "locks" } else { "unlocks" }, Kind::Project, id);
            lock_project(d, id, on);
        }
    }
}
