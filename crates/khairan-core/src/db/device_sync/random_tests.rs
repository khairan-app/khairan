//! Three computers whose users do anything, in any order, reading each other now and then: they end the
//! same, nothing that was written is lost, and nothing that was locked leaves.

use super::testing::*;
use crate::db::Db;
use crate::db::memos::MemoChange;
use crate::device_sync::exchange::{Engine, pull};
use crate::device_sync::memory::{Dice, Direct};
use crate::device_sync::state::Kind;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The ids `sql` selects.
fn ids(db: &Db, sql: &str) -> Vec<i64> {
    column(db, sql).iter().map(|id| id.parse().unwrap()).collect()
}

struct World {
    devices: Vec<Device>,
    dice: Dice,
    /// Words made so far.
    words: u32,
    /// Those that were written as the text of a note or the context of a project: each is all of one.
    texts: BTreeSet<String>,
    /// Those a user replaced or deleted, having seen them.
    given_up: BTreeSet<String>,
    /// Those written under a lock, not unlocked since, and where.
    private: BTreeMap<String, usize>,
    /// What was done, for a failure to be understood.
    log: Vec<String>,
}

impl World {
    fn new(seed: u64) -> World {
        let devices = vec![Device::first(1), Device::joining(2), Device::joining(3)];
        for d in &devices[1..] {
            sync(&devices[0], d);
        }
        World {
            devices,
            dice: Dice(seed),
            words: 0,
            texts: BTreeSet::new(),
            given_up: BTreeSet::new(),
            private: BTreeMap::new(),
            log: Vec::new(),
        }
    }

    fn word(&mut self) -> String {
        self.words += 1;
        format!("mot{}.", self.words)
    }

    /// The device `to` reads the device `from`.
    fn read(&mut self, to: usize, from: usize) {
        self.log.push(format!("{to} reads {from}"));
        let (to, from) = (&self.devices[to], &self.devices[from]);
        from.engine.met(to.id, to.engine.read_so_far(from.id).unwrap().as_ref()).unwrap();
        pull(&to.engine, from.id, &mut Direct(&from.engine, to.id), &mut |_| {}).unwrap();
    }

    /// Every device reads the others until none has anything new to tell.
    fn settle(&mut self) {
        for round in 0.. {
            let before: Vec<u64> = self.devices.iter().map(Device::seq).collect();
            for (to, from) in [(0, 1), (1, 2), (2, 0), (1, 0), (2, 1), (0, 2)] {
                self.read(to, from);
            }
            if self.devices.iter().map(Device::seq).collect::<Vec<_>>() == before {
                return;
            }
            assert!(round < 12, "they never agree:\n{}", self.log.join("\n"));
        }
    }

    /// A user does something on the device `at`.
    fn act(&mut self, at: usize, locks: bool) {
        let what = self.dice.below(if locks { 20 } else { 17 });
        let word = self.word();
        let d = &self.devices[at];
        let live = ids(d, "SELECT id FROM memos WHERE deleted_at IS NULL ORDER BY id");
        let folders = ids(d, "SELECT id FROM memo_folders ORDER BY id");
        let projects = ids(d, "SELECT id FROM projects ORDER BY id");
        let one = |dice: &mut Dice, all: &[i64]| if dice.one_in(3) { None } else { dice.pick(all) };
        let mut said = format!("{at}: {what} {word}");
        let (mut gone, mut wrote): (Vec<String>, bool) = (Vec::new(), false);
        match (what, self.dice.pick(&live)) {
            (0..=2, _) => {
                let folder = one(&mut self.dice, &folders);
                let project = match folder {
                    Some(f) => d.memo_folder(f).unwrap().unwrap().project_id,
                    None => one(&mut self.dice, &projects),
                };
                let id = note_in(d, &format!("Note {word}"), &word, project, folder);
                said += &format!(" new note {}", d.uid(Kind::Note, id));
                wrote = true;
            }
            (3..=6, Some(id)) => {
                gone.push(text_of(d, id).1);
                write(d, id, &word);
                said += &format!(" writes {}", d.uid(Kind::Note, id));
                wrote = true;
            }
            (7, Some(id)) => {
                ignore(d.update_memo(id, &MemoChange { title: Some(&format!("Titre {word}")), ..Default::default() }).unwrap());
            }
            (8, Some(id)) => {
                let tags: Vec<String> =
                    ["Un", "Deux", "Trois", "Quatre"].iter().filter(|_| self.dice.one_in(2)).map(|t| (*t).into()).collect();
                ignore(d.set_memo_tags(id, &tags).unwrap());
            }
            (9, Some(id)) => {
                let place = if self.dice.one_in(2) {
                    MemoChange { folder_id: Some(one(&mut self.dice, &folders)), ..Default::default() }
                } else {
                    MemoChange { project_id: Some(one(&mut self.dice, &projects)), ..Default::default() }
                };
                ignore(d.update_memo(id, &place).unwrap());
            }
            (10, Some(id)) => {
                said += &format!(" trashes {}", d.uid(Kind::Note, id));
                ignore(d.trash_memo(id).unwrap());
            }
            (11, _) => {
                if let Some(id) = self.dice.pick(&ids(d, "SELECT id FROM memos WHERE deleted_at IS NOT NULL ORDER BY id")) {
                    said += &format!(" restores or erases {}", d.uid(Kind::Note, id));
                    if self.dice.one_in(2) {
                        ignore(d.restore_memo(id).unwrap());
                    } else {
                        gone.push(text_of(d, id).1);
                        ignore(d.permanently_delete_memo(id).unwrap());
                    }
                }
            }
            (12, _) => {
                let parent = one(&mut self.dice, &folders);
                let project = match parent {
                    Some(f) => d.memo_folder(f).unwrap().unwrap().project_id,
                    None => one(&mut self.dice, &projects),
                };
                // The same few names, for some to be taken.
                let name = format!("Dossier {}", self.dice.below(3));
                ignore(d.create_memo_folder(&name, parent, project));
            }
            (13, _) => {
                if let Some(id) = self.dice.pick(&folders) {
                    match self.dice.below(4) {
                        0 => ignore(d.rename_memo_folder(id, &format!("Dossier {}", self.dice.below(3)))),
                        1 => ignore(d.delete_memo_folder(id).unwrap()),
                        _ => {
                            let parent = one(&mut self.dice, &folders);
                            let project = match parent {
                                Some(f) => d.memo_folder(f).unwrap().unwrap().project_id,
                                None => one(&mut self.dice, &projects),
                            };
                            ignore(d.move_memo_folder(id, parent, project, None));
                        }
                    }
                }
            }
            (14, _) => {
                said += &format!(" new project {}", d.uid(Kind::Project, project(d, &format!("Projet {word}"), &word)));
                wrote = true;
            }
            (15, _) => {
                if let Some(id) = self.dice.pick(&projects) {
                    let p = d.get_project(id).unwrap().unwrap();
                    gone.push(p.context);
                    d.update_project(id, &p.name, Some(&word), None, None).unwrap();
                    said += &format!(" context of {}", d.uid(Kind::Project, id));
                    wrote = true;
                }
            }
            (16, _) => {
                if let Some(id) = self.dice.pick(&projects).filter(|_| self.dice.one_in(2)) {
                    gone.push(d.get_project(id).unwrap().unwrap().context);
                    gone.extend(column(d, &format!("SELECT text FROM project_files WHERE project_id={id}")));
                    ignore(d.delete_project(id, false).unwrap());
                }
            }
            (17 | 18, Some(id)) => {
                let on = !is_secret(d, id);
                said += &format!(" locks {} {on}", d.uid(Kind::Note, id));
                // Refused in a confidential project.
                ignore(d.update_memo(id, &MemoChange { confidential: Some(on), ..Default::default() }));
            }
            (19, _) => {
                if let Some(id) = self.dice.pick(&projects) {
                    let on = !d.get_project(id).unwrap().unwrap().confidential;
                    said += &format!(" locks project {} {on}", d.uid(Kind::Project, id));
                    lock_project(d, id, on);
                }
            }
            _ => {}
        }
        self.log.push(said);
        self.given_up.extend(gone);
        if wrote {
            self.texts.insert(word.clone());
        }
        self.look_at_locks(at, &word);
    }

    /// What is written on the device `at`: `word`, just now, is private when it is under a lock, and what
    /// its user has just made public is not any more.
    fn look_at_locks(&mut self, at: usize, word: &str) {
        let d = &self.devices[at];
        let hidden: BTreeSet<String> = column(
            d,
            "SELECT b.body FROM memos m JOIN memo_bodies b ON b.memo_id = m.id LEFT JOIN projects p ON p.id = m.project_id \
             WHERE m.confidential <> 0 OR p.confidential <> 0 \
             UNION ALL SELECT context FROM projects WHERE confidential <> 0 \
             UNION ALL SELECT f.text FROM project_files f JOIN projects p ON p.id = f.project_id WHERE p.confidential <> 0",
        )
        .into_iter()
        .collect();
        if hidden.contains(word) {
            self.private.insert(word.into(), at);
        }
        self.private.retain(|w, dev| *dev != at || hidden.contains(w));
    }
}

/// Every text of the database that a user may have written.
fn all_texts(db: &Db) -> BTreeSet<String> {
    let sql = "SELECT body FROM memo_bodies UNION SELECT context FROM projects UNION SELECT text FROM project_files \
               UNION SELECT title FROM memos UNION SELECT first_line FROM memos UNION SELECT name FROM projects";
    column(db, sql).into_iter().collect()
}

/// Plays one game without locks: the three computers end the same, and nothing written is lost.
fn ends_the_same(seed: u64) {
    let mut w = World::new(seed);
    for _ in 0..120 {
        let at = usize::try_from(w.dice.below(3)).unwrap();
        if w.dice.one_in(6) {
            let from = (at + 1 + usize::try_from(w.dice.below(2)).unwrap()) % 3;
            w.read(at, from);
        } else {
            w.act(at, false);
        }
    }
    w.settle();
    let log = || w.log.join("\n");
    // A folder whose name is taken is shown with a number, but on the computer whose user deleted the
    // project it was in: there, two may be called the same.
    let shown = |d: &Device| {
        let mut all = d.shown();
        for (_, name) in all.iter_mut().filter(|(path, _)| path.starts_with("folder ") && path.ends_with(" name")) {
            *name = name.as_str().and_then(|n| n.split(" (").next()).into();
        }
        all
    };
    let (first, first_shown) = (w.devices[0].all(), shown(&w.devices[0]));
    let diff = |a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>| {
        let paths: BTreeSet<&String> = a.keys().chain(b.keys()).filter(|k| a.get(*k) != b.get(*k)).collect();
        paths.into_iter().map(|k| format!("{k}: {:?} / {:?}", a.get(k), b.get(k))).collect::<Vec<_>>()
    };
    for d in &w.devices[1..] {
        assert_eq!(diff(&first, &d.all()), Vec::<String>::new(), "seed {seed}\n{}", log());
        assert_eq!(diff(&first_shown, &shown(d)), Vec::<String>::new(), "seed {seed}\n{}", log());
    }
    // What is exchanged is the same everywhere: a text is on all of them, or in the trash of the only one
    // that ever had it.
    let there: BTreeSet<String> = w.devices.iter().flat_map(|d| all_texts(d)).collect();
    let lost: Vec<&String> = w.texts.iter().filter(|word| !w.given_up.contains(*word) && !there.contains(*word)).collect();
    assert_eq!(lost, Vec::<&String>::new(), "seed {seed}\n{}", log());
    assert!(w.devices.iter().all(|d| titles(d) == titles(&w.devices[0])), "seed {seed}\n{}", log());
}

/// Plays one game with locks: what was written under one is on no other computer, until its user unlocks
/// it there. How many texts were still so at the end.
fn nothing_leaks(seed: u64) -> usize {
    let mut w = World::new(seed);
    let leaked = |w: &World, at: usize| {
        let there = all_texts(&w.devices[at]);
        let leaked: Vec<&String> =
            w.private.iter().filter(|(word, dev)| **dev != at && there.contains(*word)).map(|(word, _)| word).collect();
        assert_eq!(leaked, Vec::<&String>::new(), "seed {seed}\n{}", w.log.join("\n"));
    };
    for _ in 0..150 {
        let at = usize::try_from(w.dice.below(3)).unwrap();
        if w.dice.one_in(4) {
            let from = (at + 1 + usize::try_from(w.dice.below(2)).unwrap()) % 3;
            w.read(at, from);
            leaked(&w, at);
        } else {
            w.act(at, true);
        }
    }
    w.settle();
    (0..3).for_each(|at| leaked(&w, at));
    w.private.len()
}

#[test]
fn whatever_they_do_three_computers_end_the_same_and_lose_nothing() {
    (0..12).for_each(ends_the_same);
}

#[test]
fn whatever_they_do_nothing_written_under_a_lock_leaves() {
    let hidden: usize = (0..12).map(nothing_leaks).sum();
    assert!(hidden > 50, "too few locks: {hidden}");
}

/// Hundreds of games, by hand after a change to the merge: `SEEDS=100..400`, in several processes at
/// once (SQLite makes the threads of one wait for each other).
#[test]
#[ignore = "by hand"]
fn many_games() {
    let seeds = std::env::var("SEEDS").unwrap_or_else(|_| "100..200".into());
    let (from, to) = seeds.split_once("..").unwrap();
    for seed in from.parse().unwrap()..to.parse().unwrap() {
        ends_the_same(seed);
        nothing_leaks(seed);
    }
}
