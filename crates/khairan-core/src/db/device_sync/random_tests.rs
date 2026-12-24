//! Three computers whose users do anything, in any order, reading each other now and then: they end the
//! same, nothing that was written is lost, and nothing that was locked leaves.

use super::testing::*;
use super::world::{World, words_in, words_of_histories};
use super::{ids, objects, snapshot};
use crate::db::Db;
use crate::device_sync::state::Kind;
use crate::device_sync::value::Digest;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The games of each kind played every time: one with each of what [`play`] draws from them.
const SEEDS: std::ops::Range<u64> = 0..6;

/// How the three computers come to share what they hold.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Story {
    /// They were linked before anything was written.
    Linked,
    /// They held something before: copies of one database, or not.
    Joined,
    /// Their database is put back to an older copy now and then.
    PutBack,
}

/// Plays one game to its end. Half of them have locks, and in a third the lines are cut and the databases
/// refuse to write now and then.
fn play(story: Story, seed: u64) {
    let (locks, troubled) = (seed % 2 == 1, seed % 3 == 2);
    let dir = tempfile::tempdir().unwrap();
    let mut w = match story {
        Story::Linked | Story::PutBack => World::linked(seed),
        Story::Joined => World::of(seed, vec![Db::open_in_memory().unwrap()]),
    };
    w.say(format!("{story:?}, seed {seed}"));
    w.troubled = troubled;
    match story {
        Story::Linked => (0..160).for_each(|_| go_on(&mut w, 3, locks)),
        Story::Joined => join(&mut w, locks, dir.path()),
        Story::PutBack => put_back_now_and_then(&mut w, locks, dir.path()),
    }
    w.troubled = false;
    w.settle();
    for (at, d) in w.devices.iter().enumerate() {
        w.check(&format!("broken on {at}"), &broken(d));
        w.check(&format!("not noticed on {at}"), &unnoticed(d));
        w.check(&format!("never taken in on {at}"), &column(d, "SELECT kind || ' ' || uid FROM sync_objects WHERE gone=1"));
    }
    w.check_locks();
    w.check("they differ", &differences(&w.devices, story));
    w.check("lost", &lost(&w, story));
}

/// One of the first `among` computers reads another one, or its user does something.
fn go_on(w: &mut World, among: usize, locks: bool) {
    let at = w.one_of(among);
    if w.dice.one_in(6) {
        let from = (at + 1 + w.one_of(among - 1)) % among;
        w.read(at, from);
    } else {
        w.act(at, locks);
    }
    // Until it has read the group once, a computer tells nothing of what it holds.
    let d = &w.devices[at];
    if w.dice.one_in(4) && !d.device_sync_state().unwrap().unwrap().mode.is_first_reading() {
        capture(d);
        w.check(&format!("not noticed on {at}"), &unnoticed(d));
    }
    w.check(&format!("broken on {at}"), &broken(&w.dbs[at]));
    w.check_locks();
}

/// The first computer is used, then the others, copies of it or not, before they are linked, one after
/// the other.
fn join(w: &mut World, locks: bool, dir: &Path) {
    let use_them = |w: &mut World, times: usize| {
        for _ in 0..times {
            let at = w.one_of(w.dbs.len());
            w.act(at, locks);
            w.let_a_minute_pass(at);
        }
    };
    use_them(w, 40);
    for at in 1..3 {
        if w.dice.one_in(3) {
            w.say(format!("{at} is a computer of its own"));
            w.dbs.push(Db::open_in_memory().unwrap());
        } else {
            w.say(format!("{at} is a copy of 0"));
            let path = dir.join(format!("{at}.db"));
            w.dbs[0].backup_to(&path).unwrap();
            w.add_copy(Db::open(&path).unwrap(), 0);
        }
    }
    use_them(w, 120);
    w.devices.push(Device::of(w.dbs[0].clone(), 1, false));
    for at in 1..3 {
        w.say(format!("{at} joins"));
        w.devices.push(Device::of(w.dbs[at].clone(), u32::try_from(at).unwrap() + 1, true));
        let from = w.one_of(at);
        w.read(at, from);
        w.read(from, at);
        (0..15).for_each(|_| go_on(w, at + 1, locks));
    }
    (0..40).for_each(|_| go_on(w, 3, locks));
}

/// The computers are used; now and then, the database of one is copied, and put back later.
fn put_back_now_and_then(w: &mut World, locks: bool, dir: &Path) {
    let mut copies = [None, None, None];
    for step in 0..200 {
        let at = w.one_of(3);
        match copies[at].take() {
            None if w.dice.one_in(12) => {
                let path = dir.join(format!("{step}.db"));
                w.dbs[at].backup_to(&path).unwrap();
                w.say(format!("{at} is copied"));
                copies[at] = Some(path);
            }
            Some(copy) if w.dice.one_in(25) => put_back(w, at, &copy, locks),
            copy => {
                copies[at] = copy;
                go_on(w, 3, locks);
            }
        }
    }
}

/// The database of the computer `at` is put back to `copy`: its user writes there at once, or it reads the
/// others first.
fn put_back(w: &mut World, at: usize, copy: &Path, locks: bool) {
    w.say(format!("{at} is put back to its copy"));
    let kept = |db: &Db| {
        let mut words = words_in(db);
        words.extend(words_of_histories(db, "m.deleted_at IS NULL"));
        words
    };
    let had = kept(&w.dbs[at]);
    w.dbs[at] = Db::open(copy).unwrap();
    w.devices[at] = Device::on(w.dbs[at].clone());
    // What no other computer had read is gone with the disk.
    let left: BTreeSet<String> = w.dbs.iter().flat_map(kept).collect();
    w.given_up.extend(had.difference(&left).cloned());
    w.private.retain(|word, _| left.contains(word));
    if w.dice.one_in(2) {
        (0..5).for_each(|_| w.act(at, locks));
    } else {
        w.read(at, (at + 1) % 3);
        w.read(at, (at + 2) % 3);
    }
}

/// What the tables of `d` hold and the sync does not know, once everything was taken in.
fn unnoticed(d: &Db) -> Vec<String> {
    let look = |c: &rusqlite::Connection| {
        let mut out = Vec::new();
        for (kind, table) in [(Kind::Project, "projects"), (Kind::Folder, "memo_folders"), (Kind::Note, "memos")] {
            let mut st = c.prepare(&format!("SELECT CAST(id AS TEXT) FROM {table}"))?;
            for id in st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()? {
                let name = format!("{} {id}", kind.as_str());
                let now = snapshot::read(c, kind, &id, &ids::uid_of(c, kind, &id)?.unwrap())?.unwrap();
                let Some(known) = objects::by_local(c, kind, &id).unwrap().filter(|k| !k.state.is_blank()) else {
                    out.extend(now.worth.then(|| format!("{name}: never told")));
                    continue;
                };
                if known.state.is_dead() {
                    continue;
                }
                let (now, known) = (now.reading(), known.state.f);
                for path in now.values.keys().chain(known.keys()).collect::<BTreeSet<_>>() {
                    let f = known.get(path);
                    let here = now.values.get(path).cloned().unwrap_or_else(Digest::none);
                    let told = f.map_or_else(Digest::none, |f| f.l.clone().unwrap_or_else(|| f.h.clone()));
                    if here != told && !now.apart.contains(path) && f.is_none_or(|f| !f.x) {
                        out.push(format!("{name} {path}"));
                    }
                }
            }
        }
        Ok(out)
    };
    d.with(look).unwrap()
}

/// What nothing done on one computer would leave in its tables.
fn broken(d: &Db) -> Vec<String> {
    let found = |(what, sql): (&str, &str)| column(d, sql).into_iter().map(|id| format!("{what}: {id}")).collect::<Vec<_>>();
    let never = [
        (
            "a note whose project is not its folder's",
            "SELECT m.id FROM memos m JOIN memo_folders f ON f.id = m.folder_id WHERE m.project_id IS NOT f.project_id",
        ),
        (
            "a folder whose project is not its parent's",
            "SELECT f.id FROM memo_folders f JOIN memo_folders p ON p.id = f.parent_id WHERE f.project_id IS NOT p.project_id",
        ),
        (
            "a public note in a confidential project",
            "SELECT m.id FROM memos m JOIN projects p ON p.id = m.project_id WHERE p.confidential <> 0 AND m.confidential = 0",
        ),
        ("a note without a text", "SELECT id FROM memos WHERE id NOT IN (SELECT memo_id FROM memo_bodies)"),
        ("a reference to nothing", "SELECT \"table\" FROM pragma_foreign_key_check"),
    ];
    never.into_iter().flat_map(found).collect()
}

/// What the computers do not hold alike, of what none of them has under a lock.
fn differences(devices: &[Device], story: Story) -> Vec<String> {
    let apart: BTreeSet<String> = devices.iter().flat_map(apart).collect();
    // A folder whose name is taken is shown with a number, but on the computer whose user deleted the
    // project it was in: there, two may be called the same.
    let same_name = |(path, value): (String, Value)| {
        let is_name = path.starts_with("folder ") && path.ends_with(" name");
        let name = value.as_str().filter(|_| is_name).and_then(|n| n.split(" (").next()).map(Value::from);
        (path, name.unwrap_or(value))
    };
    let is_shared = |(path, _): &(String, Value)| !apart.contains(path.rsplit_once(' ').unwrap().0);
    let shared = |all: BTreeMap<String, Value>| all.into_iter().filter(is_shared).map(same_name).collect::<BTreeMap<_, _>>();
    let nowhere = if story == Story::PutBack { nowhere(devices) } else { BTreeSet::new() };
    let shown = |d: &Device| {
        let mut all = shared(d.shown());
        all.retain(|path, _| !nowhere.contains(path));
        all
    };
    let mut out = Vec::new();
    for (at, d) in devices.iter().enumerate().skip(1) {
        for (a, b) in [(shared(devices[0].all()), shared(d.all())), (shown(&devices[0]), shown(d))] {
            let paths: BTreeSet<&String> = a.keys().chain(b.keys()).filter(|path| a.get(*path) != b.get(*path)).collect();
            out.extend(paths.into_iter().map(|path| format!("{path}: {:?} on 0, {:?} on {at}", a.get(path), b.get(path))));
        }
    }
    out
}

/// The paths of the places that no computer has: something was put there, and an older copy was put back
/// before the place itself was read. Each shows the thing where it was, or at the root.
fn nowhere(devices: &[Device]) -> BTreeSet<String> {
    let there: BTreeSet<String> = devices.iter().flat_map(|d| column(d, "SELECT uid FROM sync_objects WHERE here=1")).collect();
    let is_there = |place: &Value| place.as_object().unwrap().values().all(|uid| there.contains(uid.as_str().unwrap()));
    let places = devices.iter().flat_map(Device::all).filter(|(path, _)| path.ends_with(" place"));
    places.filter(|(_, place)| !is_there(place)).map(|(path, _)| path).collect()
}

/// The objects under a lock on `d`, as in [`Device::shown`].
fn apart(d: &Device) -> Vec<String> {
    let look = |c: &rusqlite::Connection| {
        let mut out = Vec::new();
        for k in objects::select(c, "here=1", []).unwrap() {
            if snapshot::is_locked(c, k.kind, k.here_as().unwrap())? {
                out.push(format!("{} {}", k.kind.as_str(), k.uid));
            }
        }
        Ok(out)
    };
    d.with(look).unwrap()
}

/// What users wrote, did not give up, and is on no computer.
fn lost(w: &World, story: Story) -> Vec<String> {
    let mut there: BTreeSet<String> = w.dbs.iter().flat_map(words_in).collect();
    // Of two texts of a note that were never read by the same computer, the later one stays, and the other
    // is in its history.
    if story != Story::Linked {
        there.extend(w.dbs.iter().flat_map(|db| words_of_histories(db, "1")));
    }
    w.written.iter().filter(|word| !w.given_up.contains(*word) && !there.contains(*word)).cloned().collect()
}

#[test]
fn whatever_their_users_do_they_end_the_same_and_lose_nothing() {
    SEEDS.for_each(|seed| play(Story::Linked, seed));
}

#[test]
fn whatever_they_held_before_being_linked_they_end_the_same_and_lose_nothing() {
    SEEDS.for_each(|seed| play(Story::Joined, seed));
}

#[test]
fn whatever_copy_they_are_put_back_to_they_end_the_same_and_lose_nothing() {
    SEEDS.for_each(|seed| play(Story::PutBack, seed));
}

/// Hundreds of games, by hand after a change to the merge: `SEEDS=100..400`, in several processes at
/// once (SQLite makes the threads of one wait for each other).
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
