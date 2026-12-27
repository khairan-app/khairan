//! Three computers whose users do anything, in any order, reading each other now and then: they end the
//! same, nothing that was written is lost, and nothing that was locked leaves.

use super::objects::{self, Known};
use super::sentences::Row;
use super::testing::*;
use super::world::{Meetings, World, name_of, words_in, words_of_histories};
use super::{days, ids, snapshot};
use crate::db::Db;
use crate::device_sync::state::{FIXES, Kind};
use crate::device_sync::transcript::Quoted;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The games of each kind played every time: one with each of what [`play`] draws from them.
const SEEDS: std::ops::Range<u64> = 0..12;

/// How the three computers come to share what they hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Story {
    /// They were linked before anything was written.
    Linked,
    /// They held something before: copies of one database, or not.
    Joined,
    /// Their database is put back to an older copy now and then.
    PutBack,
}

/// Plays one game to its end. Half of them have locks, half have meetings, and in a third the lines are cut and the
/// databases refuse to write now and then.
fn play(story: Story, seed: u64) {
    let (locks, troubled) = (seed % 2 == 1, seed % 3 == 2);
    let dir = tempfile::tempdir().unwrap();
    let mut w = match story {
        Story::Linked | Story::PutBack => World::linked(seed),
        Story::Joined => World::of(seed, vec![Db::open_in_memory().unwrap()]),
    };
    w.say(format!("{story:?}, seed {seed}"));
    w.troubled = troubled;
    w.meetings = have_meetings(seed);
    match story {
        Story::Linked => (0..160).for_each(|_| go_on(&mut w, 3, locks)),
        Story::Joined => join(&mut w, locks, dir.path()),
        Story::PutBack => put_back_now_and_then(&mut w, locks, dir.path()),
    }
    w.troubled = false;
    w.settle();
    check_the_end(&mut w, story);
}

/// Half of the games have meetings; in half of these, the users do most things to the same one.
pub(crate) fn have_meetings(seed: u64) -> Option<Meetings> {
    (seed / 6 % 2 == 1).then(|| Meetings::of(seed % 4 > 1))
}

/// Once the computers have nothing new to tell each other, they hold the same, and all that was written.
pub(crate) fn check_the_end(w: &mut World, story: Story) {
    for (at, d) in w.devices.iter().enumerate() {
        w.check(&format!("broken on {at}"), &broken(d));
        w.check(&format!("not noticed on {at}"), &unnoticed(d));
        w.check(&format!("never met on {at}"), &unmet(d));
        let waiting = "SELECT kind || ' ' || uid FROM sync_objects WHERE gone=1 OR state ->> '$.q' IS NOT NULL";
        w.check(&format!("never taken in on {at}"), &column(d, waiting));
        w.check(&format!("quoted for another on {at}"), &quoted_for_another(w, d));
        w.check(&format!("quotes nothing on {at}"), &w.meetings.iter().flat_map(|m| m.quote_nothing(d)).collect::<Vec<_>>());
        w.check(&format!("mixed up on {at}"), &w.meetings.iter().flat_map(|m| m.mix_up(d)).collect::<Vec<_>>());
    }
    w.check_locks();
    w.check("they differ", &differences(w, story));
    w.check("lost", &lost(w, story));
    w.check("back", &w.meetings.iter().flat_map(|m| m.came_back(&w.dbs)).collect::<Vec<_>>());
}

/// One of the first `among` computers reads another one, or its user does something.
fn go_on(w: &mut World, among: usize, locks: bool) {
    let at = w.one_of(among);
    if w.dice.one_in(6) {
        let from = (at + 1 + w.one_of(among - 1)) % among;
        w.read(at, from);
    } else {
        w.act(at, locks);
        if w.devices[at].is_new() {
            w.let_a_minute_pass(at);
        }
    }
    // Until it has read the group once, a computer tells nothing of what it holds.
    let d = &w.devices[at];
    if w.dice.one_in(4) && !d.is_new() {
        capture(d);
        w.check(&format!("not noticed on {at}"), &unnoticed(d));
    }
    w.check(&format!("broken on {at}"), &broken(&w.dbs[at]));
    w.check(&format!("quoted for another on {at}"), &quoted_for_another(w, &w.dbs[at]));
    w.check_locks();
}

/// The passages of the meetings of `d`, and what their summaries say, that show something else than what they were made of.
fn quoted_for_another(w: &World, d: &Db) -> Vec<String> {
    w.meetings.iter().flat_map(|m| m.quote_another(d)).collect()
}

/// The first computer is used, then the others, copies of it or not, before they are linked, one after
/// the other.
fn join(w: &mut World, locks: bool, dir: &Path) {
    use_apart(w, locks, dir);
    w.link();
    for at in 1..3 {
        w.link();
        let from = w.one_of(at);
        w.read(at, from);
        w.read(from, at);
        (0..15).for_each(|_| go_on(w, at + 1, locks));
    }
    (0..40).for_each(|_| go_on(w, 3, locks));
}

/// The first computer is used, then two others, copies of it or not.
pub(crate) fn use_apart(w: &mut World, locks: bool, dir: &Path) {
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
            w.add_copy(0, &dir.join(format!("{at}.db")));
        }
    }
    use_them(w, 120);
}

/// The computers are used; now and then, the database of one is copied, and put back later.
fn put_back_now_and_then(w: &mut World, locks: bool, dir: &Path) {
    let mut copies = [None, None, None];
    for step in 0..200 {
        let at = w.one_of(3);
        match copies[at].take() {
            None if w.dice.one_in(12) => {
                let path = dir.join(format!("{step}.db"));
                w.copy(at, &path);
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
    w.put_back(at, copy, &[]);
    if w.dice.one_in(2) {
        (0..5).for_each(|_| w.act(at, locks));
    } else {
        w.read(at, (at + 1) % 3);
        w.read(at, (at + 2) % 3);
    }
}

/// What nothing done on one computer would leave in its tables.
pub(crate) fn broken(d: &Db) -> Vec<String> {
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
        ("two notes of one day", "SELECT day FROM memos WHERE day IS NOT NULL AND deleted_at IS NULL GROUP BY day HAVING count(*) > 1"),
        ("a note without a text", "SELECT id FROM memos WHERE id NOT IN (SELECT memo_id FROM memo_bodies)"),
        (
            "a public meeting in a confidential project",
            "SELECT m.id FROM meetings m JOIN projects p ON p.id = m.project_id WHERE p.confidential <> 0 AND m.confidential = 0",
        ),
        (
            "a passage of a confidential meeting",
            "SELECT e.meeting_id FROM extracts e JOIN meetings m ON m.id = e.meeting_id WHERE m.confidential <> 0",
        ),
        ("a reference to nothing", "SELECT \"table\" FROM pragma_foreign_key_check"),
    ];
    never.into_iter().flat_map(found).collect()
}

/// What the computers do not hold alike, of what none of them has under a lock.
fn differences(w: &World, story: Story) -> Vec<String> {
    let devices = &w.devices;
    let apart: BTreeSet<String> = devices.iter().flat_map(apart).collect();
    let mut kept: BTreeSet<String> = devices.iter().flat_map(kept_apart).collect();
    let purged: BTreeSet<String> = w.meetings.iter().flat_map(|m| devices.iter().flat_map(|d| m.purged(d))).collect();
    kept.extend(devices.iter().flat_map(Device::all).map(|(path, _)| path).filter(|path| {
        let quotes = path.strip_prefix("meeting ").and_then(|path| path.split_once(' '));
        quotes.is_some_and(|(uid, path)| purged.contains(uid) && Kind::Meeting.quotes_the_transcript(path))
    }));
    kept.extend(quotes_what_is_gone(w, story));
    if story == Story::PutBack {
        kept.extend(devices.iter().flat_map(Device::waiting).filter(|path| corrects_nothing(devices, path)));
    }
    // A folder whose name is taken is shown with a number, but on the computer whose user deleted the
    // project it was in: there, two may be called the same.
    let same_name = |(path, value): (String, Value)| {
        let is_name = path.starts_with("folder ") && path.ends_with(" name");
        let name = value.as_str().filter(|_| is_name).and_then(|n| n.split(" (").next()).map(Value::from);
        (path, name.unwrap_or(value))
    };
    let is_shared = |path: &String| {
        let object = path.match_indices(' ').nth(1).map(|(at, _)| &path[..at]).unwrap();
        !apart.contains(object) && !kept.contains(path) && !path.ends_with(NOT_HERE)
    };
    let shared = |all: BTreeMap<String, Value>| {
        let all = all.into_iter().filter(|(path, _)| is_shared(path));
        all.map(same_name).collect::<BTreeMap<_, _>>()
    };
    let out_of_sight = out_of_sight(devices, &apart, story);
    let shown = |d: &Device| {
        let mut all = shared(d.shown());
        all.retain(|path, _| !out_of_sight.contains(path));
        all
    };
    // Nothing else is known and not written: the name of a folder is, when another has it there.
    let in_reserve = |path: &String| path.starts_with("folder ") && path.ends_with(" name");
    let claims: Vec<BTreeSet<(String, String, bool)>> = devices.iter().map(day_claims).collect();
    // The day of a note that another one has here.
    let has_another = |at: usize, path: &String, d: &Device| {
        let Some(uid) = path.strip_prefix("note ").and_then(|path| path.strip_suffix(" day")) else { return false };
        claims[at].iter().any(|(day, of, _)| of == uid && column(d, &held_day(day)).iter().any(|has_it| has_it != uid))
    };
    let waits = |path: &String| is_shared(path) && !out_of_sight.contains(path) && !in_reserve(path);
    let mut out = Vec::new();
    for (at, d) in devices.iter().enumerate() {
        let waiting = d.waiting().into_iter().filter(|path| waits(path) && !has_another(at, path, d));
        out.extend(waiting.map(|path| format!("{path}: waits on {at}, {}", known_of(d, &path))));
    }
    for (at, d) in devices.iter().enumerate().skip(1) {
        for (a, b) in [(shared(devices[0].all()), shared(d.all())), (shown(&devices[0]), shown(d))] {
            let paths: BTreeSet<&String> = a.keys().chain(b.keys()).filter(|path| a.get(*path) != b.get(*path)).collect();
            // The day may differ where one of the two has a note for it that is confidential on some computer: that one says
            // nothing of what became of it since.
            let is_of_a_secret_day = |path: &&String| {
                let Some(uid) = path.strip_prefix("note ").and_then(|path| path.strip_suffix(" day")) else { return false };
                let secrets = |of: usize| claims[of].iter().filter(|(_, uid, secret)| *secret || apart.contains(&format!("note {uid}")));
                let lacks = |of: usize, other: usize| {
                    secrets(of).filter(|claim| !claims[other].contains(claim)).map(|(day, ..)| day).collect::<BTreeSet<_>>()
                };
                let hidden: BTreeSet<&String> = lacks(0, at).union(&lacks(at, 0)).copied().collect();
                [0, at].iter().any(|&of| claims[of].iter().any(|(day, of, _)| of == uid && hidden.contains(day)))
            };
            out.extend(paths.into_iter().filter(|path| !is_of_a_secret_day(path)).map(|path| {
                let known: Vec<String> = devices.iter().map(|d| known_of(d, path)).collect();
                format!("{path}: {:?} on 0, {:?} on {at}; known as {known:#?}", a.get(path), b.get(path))
            }));
        }
    }
    out
}

fn held_day(day: &str) -> String {
    format!("SELECT uid FROM memos WHERE day = '{day}' AND deleted_at IS NULL")
}

/// The live notes of `d` that claim a day, the one that has it and those that gave it up: each day, the name of the note,
/// and whether it is confidential there.
fn day_claims(d: &Device) -> BTreeSet<(String, String, bool)> {
    let look = |c: &rusqlite::Connection| {
        let mut all = days::set_aside_claims(c)?;
        let mut st = c.prepare("SELECT id, day FROM memos WHERE day IS NOT NULL AND deleted_at IS NULL")?;
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (row, day) = row?;
            all.push((row, ids::uid_of(c, Kind::Note, &row.to_string())?.unwrap(), day));
        }
        all.into_iter().map(|(row, uid, day)| Ok((day, uid, snapshot::is_locked(c, Kind::Note, &row.to_string())?))).collect()
    };
    d.with(look).unwrap()
}

/// Whether `path` is the correction of a sentence that no computer has: it was only on one that was put back to an older copy.
/// The others never had it, or had deleted it, not knowing of the correction.
fn corrects_nothing(devices: &[Device], path: &str) -> bool {
    let Some((uid, sentence)) = path.strip_prefix("meeting ").and_then(|path| path.split_once(&format!(" {FIXES}"))) else { return false };
    let has_it = |d: &Device| {
        let named = |(id, r): &(String, Row)| r.of.to_string() == sentence && name_of(d, Kind::Meeting, id).as_deref() == Some(uid);
        sentences_of(d).iter().any(named)
    };
    !devices.iter().any(has_it)
}

/// What `d` knows of the value at `path`, that of an object it is part of.
fn known_of(d: &Device, path: &str) -> String {
    let mut parts = path.splitn(3, ' ');
    let (kind, uid, path) = (Kind::parse(parts.next().unwrap()), parts.next().unwrap(), parts.next().unwrap());
    let Some(known) = d.with(|c| Ok(objects::by_uid(c, kind, uid).unwrap())).unwrap() else { return "nothing".into() };
    let field = serde_json::to_string(&known.state.f.get(path)).unwrap();
    let deleted = serde_json::to_string(&known.state.d).unwrap();
    format!("{field}, here: {}, held back: {}, deleted: {deleted}", known.here, known.state.w)
}

/// The paths of the places some computer cannot show, where the thing is at its former place or at the root; and those of
/// the decisions replaced in a meeting that only one computer has, in its trash, and never told of, or that none has whole
/// since they were put back to an older copy.
/// - The one that has the folder or the project holds it back (`apart`).
/// - None has it: an older copy was put back before it was read; or the thing was deleted before what it was in
///   was joined to another of its name, and came back since.
fn out_of_sight(devices: &[Device], apart: &BTreeSet<String>, story: Story) -> BTreeSet<String> {
    let named = |d: &Device, filter: &dyn Fn(&Known) -> bool| -> BTreeSet<String> {
        let all = d.with(|c| Ok(objects::select(c, "1", []).unwrap())).unwrap();
        all.iter().filter(|k| filter(k)).map(|k| format!("{} {}", k.kind.as_str(), k.uid)).collect()
    };
    let there: Vec<BTreeSet<String>> = devices.iter().map(|d| named(d, &|k| k.here)).collect();
    let deleted: BTreeSet<String> = devices.iter().flat_map(|d| named(d, &|k| k.state.d.is_some())).collect();
    let withdrawn: BTreeSet<String> = devices.iter().flat_map(|d| named(d, &|k| k.state.is_secret() || k.state.is_dead())).collect();
    let is_out = |(path, place): &(String, Value)| {
        let (thing, place) = match (path.strip_suffix(" place"), path.strip_suffix(" project")) {
            (Some(thing), _) => (thing, place.clone()),
            (_, Some(meeting)) if meeting.starts_with("meeting ") => (meeting, serde_json::json!({ "project": place })),
            _ if path.starts_with("meeting ") && path.ends_with("/replaced") => {
                let meeting = format!("meeting {}", place["in"].as_str().unwrap());
                // Or no computer has it whole any more: those that had it were put back to a copy made before.
                let is_nowhere = story == Story::PutBack && there.iter().all(|names| !names.contains(&meeting));
                return (apart.contains(&meeting) || is_nowhere) && !withdrawn.contains(&meeting);
            }
            _ => return false,
        };
        place.as_object().unwrap().iter().filter(|(_, uid)| !uid.is_null()).any(|(key, uid)| {
            let around = format!("{} {}", if key == "in" { "folder" } else { key }, uid.as_str().unwrap());
            let on = there.iter().filter(|names| names.contains(&around)).count();
            match on {
                0 => apart.contains(&around) || story == Story::PutBack || deleted.contains(thing),
                _ => apart.contains(&around) && on < devices.len(),
            }
        })
    };
    devices.iter().flat_map(Device::all).filter(is_out).map(|(path, _)| path).collect()
}

/// The paths of what quotes a sentence that no computer shows any more. When a meeting is listened to again, or when a
/// sentence is deleted, the one that shows a quotation tells what it became; that one was put back to a copy made before
/// the quotation, or had left out what it was of, or deleted the meeting, that came back. A computer that had it earlier
/// shows it as it was then.
fn quotes_what_is_gone(w: &World, story: Story) -> BTreeSet<String> {
    let devices = &w.devices;
    let said = |d: &Device| -> Vec<(String, Quoted)> {
        let shown = sentences_of(d).into_iter().filter(|(_, r)| !r.hidden);
        shown.filter_map(|(id, r)| Some((name_of(d, Kind::Meeting, &id)?, r.quoted()))).collect()
    };
    let said: BTreeSet<(String, Quoted)> = devices.iter().flat_map(said).collect();
    let deleted = "SELECT uid FROM sync_objects WHERE kind = 'meeting' AND state ->> '$.d' IS NOT NULL";
    let deleted: BTreeSet<String> = devices.iter().flat_map(|d| column(d, deleted)).collect();
    let of_nothing = |d: &Device| {
        let all = d.all();
        let is_of_nothing = |path: &String| {
            let meeting = path.strip_prefix("meeting ").and_then(|path| path.split_once(' '));
            let missing = |q: &Quoted, uid: &str| !said.contains(&(uid.to_string(), *q));
            let quotes = |uid: &str| all.get(path).is_some_and(|value| quoted_in(value).iter().any(|q| missing(q, uid)));
            let came_back = |uid: &str| story == Story::PutBack || deleted.contains(uid) || w.left_out.contains(path);
            meeting.is_some_and(|(uid, _)| came_back(uid) && quotes(uid))
        };
        d.waiting().into_iter().filter(is_of_nothing).collect::<Vec<_>>()
    };
    devices.iter().flat_map(of_nothing).collect()
}

/// The sentences `value` names, wherever it does.
fn quoted_in(value: &Value) -> Vec<Quoted> {
    match value {
        Value::Array(all) => all.iter().flat_map(quoted_in).collect(),
        Value::Object(all) => match Quoted::from_value(value) {
            Some(quoted) => vec![quoted],
            None => all.values().flat_map(quoted_in).collect(),
        },
        _ => Vec::new(),
    }
}

/// The paths of what `d` keeps to itself in what it exchanges: a line that cites what is under a lock there, whether
/// that was noticed yet or not.
fn kept_apart(d: &Device) -> Vec<String> {
    let look = |c: &rusqlite::Connection| {
        let mut out = Vec::new();
        for k in objects::select(c, "here = 1", []).unwrap() {
            let now = snapshot::read(c, k.here_as().unwrap(), &k)?.unwrap().apart;
            let known = k.state.f.iter().filter(|(_, f)| f.x).map(|(path, _)| path);
            out.extend(known.chain(&now).map(|path| format!("{} {} {path}", k.kind.as_str(), k.uid)));
        }
        Ok(out)
    };
    d.with(look).unwrap()
}

/// The objects under a lock on `d`, as in [`Device::shown`]; the folders it does not show because what they are in
/// is locked: one that came before the lock stays where it came; and the meetings thrown away before they were
/// ever told.
fn apart(d: &Device) -> Vec<String> {
    let look = |c: &rusqlite::Connection| {
        let mut out = Vec::new();
        for (kind, table) in TABLES {
            let mut st = c.prepare(&format!("SELECT CAST(id AS TEXT) FROM {table}"))?;
            for id in st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()? {
                if snapshot::is_locked(c, kind, &id)? {
                    out.push(format!("{} {}", kind.as_str(), ids::uid_of(c, kind, &id)?.unwrap()));
                }
            }
        }
        let mut st = c.prepare("SELECT uid FROM sync_objects WHERE kind='folder' AND here=0 AND json_extract(state, '$.w')")?;
        for uid in st.query_map([], |r| r.get::<_, String>(0))? {
            out.push(format!("folder {}", uid?));
        }
        let mut st = c.prepare("SELECT id FROM meetings WHERE deleted_at IS NOT NULL")?;
        for id in st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()? {
            if objects::by_local(c, Kind::Meeting, &id).unwrap().is_none_or(|known| known.state.f.is_empty()) {
                out.push(format!("meeting {}", ids::uid_of(c, Kind::Meeting, &id)?.unwrap()));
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
    let texts = w.written.keys().filter(|word| !w.given_up.contains(*word) && !there.contains(*word)).cloned();
    texts.chain(w.meetings.iter().flat_map(|m| m.lost(&there))).collect()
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
