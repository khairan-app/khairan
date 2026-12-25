//! A computer whose app is killed anywhere: after each thing it writes in its database or on the disk, in every kind
//! of pass. It starts again, all of them go on, and they end as if nothing had happened.

use super::record::Limits;
use super::testing::*;
use super::{Space, disk, folder};
use crate::db::Db;
use crate::db::device_sync::files_tests::{PNG, attach, attached, stored};
use crate::db::device_sync::testing::{
    Device, capture, erase, ignore, killed_after, lock, note, note_in, notes, open_titles, project, run, titles, write,
};
use crate::device_sync::memory::sha256;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// The database of a computer, as it was at one moment.
struct Copy(PathBuf, Limits);

impl Copy {
    fn of(one: &Computer, dir: &Path) -> Copy {
        // What is new has its name for the others, the same each time.
        capture(one);
        let path = dir.join(format!("{}.db", one.id));
        one.backup_to(&path).unwrap();
        // It is that computer's, not an older copy put in its place.
        unmark(&path);
        Copy(path, one.space.limits)
    }

    /// That computer again, on the folder `dir`; `aside`: where its database is meanwhile.
    fn again(&self, dir: &Path, aside: &Path) -> Computer {
        let path = aside.join(self.0.file_name().unwrap());
        fs::copy(&self.0, &path).unwrap();
        Computer::on(Device::on(Db::open(&path).unwrap()), dir).limited(self.1)
    }
}

/// Computers and the folder they share as they were at one moment, to go on from there as often as it takes.
struct Saved {
    copies: TempDir,
    computers: Vec<Copy>,
    files: Vec<(String, Vec<u8>)>,
}

/// One time they went on from there: nothing of it is left afterwards.
struct Again {
    all: Vec<Computer>,
    dir: TempDir,
}

impl Saved {
    fn of(all: &[Computer]) -> Saved {
        let copies = tempfile::tempdir().unwrap();
        let dir = &all[0].dir;
        let files = files(dir).into_iter().map(|place| (place.clone(), bytes(dir, &place))).collect();
        Saved { computers: all.iter().map(|one| Copy::of(one, copies.path())).collect(), files, copies }
    }

    fn again(&self) -> Again {
        let dir = tempfile::Builder::new().tempdir_in(self.copies.path()).unwrap();
        for (place, bytes) in &self.files {
            let path = disk::within(&dir.path().join("Khairan"), place);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        Again { all: self.computers.iter().map(|copy| copy.again(dir.path(), dir.path())).collect(), dir }
    }
}

/// What they all have in the end, the same.
fn end_of(all: &[Computer]) -> BTreeMap<String, Value> {
    // As each does when it starts.
    all.iter().for_each(Computer::check);
    settle(all);
    agree(all);
    assert!(all.iter().all(Computer::is_all_read));
    // Nothing that was being written is taken for a file, and every one of them opens.
    ignore(records(&all[0].dir));
    let mut end = said_by(&all[0]);
    end.values_mut().for_each(forget_dates);
    end
}

/// What was made when another time is the same.
fn forget_dates(value: &mut Value) {
    match value {
        Value::String(text) if khairan_protocol::parse_rfc3339(text).is_some() => *value = Value::Null,
        Value::Array(all) => all.iter_mut().for_each(forget_dates),
        Value::Object(all) => all.values_mut().for_each(forget_dates),
        _ => {}
    }
}

/// Kills the computer `who` after each thing it writes in `pass`, from the same start each time: they end as if it
/// had not been. How many things that was.
fn killed_anywhere(all: Vec<Computer>, who: usize, pass: impl Fn(&Computer)) -> usize {
    let start = Saved::of(&all);
    drop(all);
    let Again { all, dir } = start.again();
    pass(&all[who]);
    let end = end_of(&all);
    // It is all there for a computer that joins.
    let new = Computer::joining(Db::open_in_memory().unwrap(), 99, dir.path(), (all[0].number(), all[0].last_file()));
    new.read();
    assert!(new.is_all_read());
    assert_eq!(open_titles(&new), open_titles(&all[0]));
    for n in 1.. {
        let mut again = start.again();
        if !again.all[who].killed_after(n, &pass) {
            return n - 1;
        }
        // The others see what it left.
        for (i, one) in again.all.iter().enumerate() {
            if i != who {
                one.read();
            }
        }
        let differs = differences(&end_of(&again.all), &end);
        assert!(differs.is_empty(), "killed after thing number {n}: {differs:#?}");
    }
    unreachable!()
}

/// Two files or three each time.
const FEW: Limits = Limits { objects: 99, bytes: 2_500, ..TINY };

/// Something of each kind, in several files once written.
fn fill(one: &Computer) {
    let p = project(one, "Refonte", "Un site plus simple");
    let folder = one.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    for i in 0..3 {
        note_in(one, &format!("Atelier {i}"), &text_of_size(2_000), Some(p), Some(folder));
    }
}

/// The first computer of a group, that has things and wrote nothing yet.
fn alone() -> (TempDir, Computer) {
    let dir = tempfile::tempdir().unwrap();
    let one = Computer::first(1, dir.path()).limited(FEW);
    fill(&one);
    (dir, one)
}

/// `n` computers that have the same things and nothing more to say.
fn several(n: u32) -> (TempDir, Vec<Computer>) {
    let (dir, first) = alone();
    first.write();
    let mut all = vec![first];
    for i in 2..=n {
        all.push(Computer::joining(Db::open_in_memory().unwrap(), i, dir.path(), (1, all[0].last_file())).limited(FEW));
        settle(&all);
    }
    (dir, all)
}

/// The user of `one` changes, adds, deletes and hides things: several files.
fn change(one: &Computer) {
    let some = notes(one);
    write(one, some[0], "Réécrite");
    erase(one, some[1]);
    lock(one, some[2], true);
    for i in 0..3 {
        note(one, &format!("Nouvelle {i}"), &text_of_size(400));
    }
}

#[test]
fn killed_while_the_folder_is_made() {
    let one = Device::first(1);
    note(&one, "Accueil", "Trois écrans");
    for n in 1.. {
        let dir = tempfile::tempdir().unwrap();
        let killed = killed_after(n, &one, || Space::open(dir.path(), &group()).map(drop)).is_none();
        assert_eq!(folder::group_of(&dir.path().join("Khairan")).unwrap().is_some(), !killed, "said last");
        let space = Space::open(dir.path(), &group()).unwrap();
        assert!(space.write(&one.engine).unwrap());
        assert_eq!(folder::group_of(&dir.path().join("Khairan")).unwrap(), Some(group().id.clone()));
        if !killed {
            assert!(n > 6, "{n}");
            return;
        }
    }
}

#[test]
fn killed_while_the_first_set_is_written() {
    let (_dir, one) = alone();
    let things = killed_anywhere(vec![one], 0, |one| ignore(one.write()));
    assert!(things >= 10, "{things}");
}

#[test]
fn killed_while_changes_are_written() {
    let (_dir, all) = several(2);
    change(&all[0]);
    let things = killed_anywhere(all, 0, |one| ignore(one.write()));
    assert!(things >= 10, "{things}");
}

#[test]
fn killed_while_the_changes_of_another_are_read() {
    let (_dir, all) = several(2);
    change(&all[0]);
    all[0].write();
    note(&all[1], "Du second", "Une ligne");
    let things = killed_anywhere(all, 1, |one| ignore(one.pass()));
    assert!(things >= 14, "{things}");
}

#[test]
fn killed_while_small_files_become_one() {
    let (_dir, all) = several(2);
    for i in 0..3 {
        // Each is half as large as the one before: none is written again until now.
        note(&all[0], &format!("Petite {i}"), &text_of_size(2_000 >> (2 * i)));
        all[0].write();
    }
    // The other one has read half of them.
    all[1].pass();
    note(&all[0], "Petite de plus", &text_of_size(2_000));
    let small = all[0].own_files().split_off(3);
    assert!(!small.is_empty());
    let things = killed_anywhere(all, 0, |one| {
        one.write();
        assert!(small.iter().all(|file| !one.own_files().contains(file)), "{small:?} {:?}", one.own_files());
    });
    assert!(things >= 6, "{things}");
}

/// What was deleted, or hidden, goes from the files the next day.
#[test]
fn killed_while_all_is_written_again() {
    let (_dir, all) = several(2);
    change(&all[0]);
    settle(&all);
    wait(25);
    let before = all[0].own_files();
    let things = killed_anywhere(all, 0, |one| {
        one.check();
        assert!(one.own_files().iter().all(|now| !before.contains(now)));
    });
    assert!(things >= 10, "{things}");
}

/// A computer that joins has things of its own, some of which the group has too.
#[test]
fn killed_while_the_group_is_read_for_the_first_time() {
    let (dir, mut all) = several(2);
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "Refonte", "Un autre contexte");
    note_in(&db, "Apportée", "Une ligne", Some(p), None);
    all.push(Computer::joining(db, 3, dir.path(), (1, all[0].last_file())).limited(FEW));
    let things = killed_anywhere(all, 2, |one| ignore(one.pass()));
    assert!(things >= 14, "{things}");
}

/// The data folder was put back to an older copy.
#[test]
fn killed_while_an_older_copy_learns_from_its_files() {
    let (dir, mut all) = several(2);
    let aside = tempfile::tempdir().unwrap();
    let older = Copy::of(&all[1], aside.path());
    write(&all[1], notes(&all[1])[0], "Reprise depuis");
    note(&all[1], "Écrite depuis", "Une ligne");
    all[1].write();
    all[0].read();
    all.pop();
    let there = tempfile::tempdir().unwrap();
    all.push(older.again(dir.path(), there.path()));
    note(&all[1], "Écrite sur la copie", "Une ligne");
    let things = killed_anywhere(all, 1, |one| {
        one.pass();
        assert!(["Écrite depuis", "Écrite sur la copie"].iter().all(|title| titles(one).contains(&title.to_string())));
    });
    assert!(things >= 14, "{things}");
}

/// The last computer of the group leaves: nothing is left of the space, whenever it is asked again.
#[test]
fn killed_while_the_space_is_deleted() {
    let (_dir, all) = several(1);
    run(&all[0], "UPDATE sync_devices SET removed_at=?1", &[&crate::now_iso()]);
    let start = Saved::of(&all);
    for n in 1.. {
        let Again { mut all, dir } = start.again();
        let one = &mut all[0];
        let killed = killed_after(n, one, || one.space.leave(&one.engine).unwrap()).is_none();
        if killed && dir.path().join("Khairan").exists() {
            // As long as something says whose it is, the same computer can go on.
            one.restart();
            one.space.leave(&one.engine).unwrap();
        }
        assert!(!dir.path().join("Khairan").exists(), "killed after thing number {n}: {:?}", files(dir.path()));
        assert!(!titles(one).is_empty());
        if !killed {
            assert!(n > 8, "{n}");
            return;
        }
    }
}

/// The contents of what it wrote are there once, and those it took are here.
#[test]
fn killed_while_contents_are_written_or_taken() {
    const OTHER: &[u8] = b"\x89PNG\r\n\x1a\nun autre plan";
    let dir = tempfile::tempdir().unwrap();
    let first = Computer::first(1, dir.path());
    let id = note(&first, "Plans", "Une ligne");
    attach(&first, id, "plan.png", PNG);
    attach(&first, id, "autre.png", OTHER);
    let start = Saved::of(&[first]);
    let all_there = |dir: &Path| {
        let mut all: Vec<Vec<u8>> = contents(dir).into_values().collect();
        all.sort();
        all == [OTHER, PNG]
    };
    let mut written = 0;
    let there = loop {
        let mut again = start.again();
        let killed = again.all[0].killed_after(written + 1, |a| ignore(a.write()));
        // A file that names a content comes after it.
        let dir = again.dir.path();
        assert!(!said(dir).contains("plan.png") || all_there(dir));
        again.all[0].write();
        assert!(all_there(dir), "killed after thing number {}", written + 1);
        if !killed {
            break again;
        }
        written += 1;
    };
    assert!(written >= 10, "{written}");

    let file = there.all[0].last_file();
    let mut taken = 0;
    loop {
        for content in [PNG, OTHER] {
            let _ = fs::remove_file(stored(&sha256(content)));
        }
        let mut b = Computer::joining(Db::open_in_memory().unwrap(), 2, there.dir.path(), (1, file));
        let killed = b.killed_after(taken + 1, |b| ignore(b.read()));
        b.read();
        assert_eq!(attached(&b).len(), 2, "killed after thing number {}", taken + 1);
        assert!([PNG, OTHER].iter().all(|content| fs::read(stored(&sha256(content))).unwrap() == *content));
        if !killed {
            break;
        }
        taken += 1;
    }
    assert!(taken >= 5, "{taken}");
}
