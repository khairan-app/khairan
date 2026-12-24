//! What this device's files say, how many there are, and what goes from them.

use super::super::testing::*;
use super::super::{SpaceError, names};
use crate::db::Db;
use crate::db::device_sync::files_tests::{PNG, attach};
use crate::db::device_sync::testing::{
    column, erase, folder, ignore, is_secret, lock, lock_project, note, note_in, notes, project, text_of, titles, write,
};
use crate::device_sync::state::Kind;
use crate::device_sync::wire::Place;
use std::collections::BTreeSet;
use std::fs;

/// How many bytes the files of `one` take.
fn size_of(one: &Computer) -> u64 {
    one.own_files().iter().map(|name| fs::metadata(one.own_path(name)).unwrap().len()).sum()
}

/// How many times each object is in the files of `one`.
fn times(one: &Computer) -> Vec<usize> {
    let own = records(&one.dir).into_values().filter(|record| record.device == one.id);
    let mut all: Vec<(Kind, String)> = own.flat_map(|record| record.objects).map(|o| (o.k, o.u)).collect();
    all.sort_unstable();
    all.chunk_by(|a, b| a == b).map(<[_]>::len).collect()
}

/// Each device says all it has, what it was told by the others included.
#[test]
fn a_device_says_all_it_has() {
    let dir = tempfile::tempdir().unwrap();
    let all = computers(3, dir.path());
    for (i, one) in all.iter().enumerate() {
        note(one, &format!("Note {i}"), "Une ligne");
        assert!(one.write());
    }
    settle(&all);
    for one in &all {
        let own: BTreeSet<String> =
            records(dir.path()).into_values().filter(|r| r.device == one.id).flat_map(|r| r.objects).map(|o| o.u).collect();
        assert!(notes(one).iter().all(|n| own.contains(&one.uid(Kind::Note, *n))));
    }
    // Nothing new: nothing is written, nothing is read.
    let there = files(dir.path());
    assert!(all.iter().all(|one| !one.write() && one.read() == 0));
    assert_eq!(files(dir.path()), there);
}

/// A file for each change, and few of them: the small ones are said again together, the large ones stay.
#[test]
fn small_files_become_one() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    let long: String = (0..400).map(|i| format!("Le quai n° {} attend {} caisses. ", i * 7919 % 1009, i * 104_729 % 3571)).collect();
    for k in 0..20 {
        note(&a, &format!("Note {k}"), &long);
    }
    a.write();
    let first = a.own_files();
    assert_eq!(first.len(), 1);
    let mut most = 0;
    for k in 0..200 {
        write(&a, notes(&a)[k % 20], &format!("Une ligne, la {k}e"));
        assert!(a.write());
        most = most.max(a.own_files().len());
    }
    assert!(most <= 8, "{most}");
    assert!(a.own_files().contains(&first[0]), "what is large is not written again for a line");
    // An object of which something changed is in several of them, and they take little more than the largest.
    assert!(times(&a).iter().all(|n| *n <= most));
    let largest = a.own_files().iter().map(|name| fs::metadata(a.own_path(name)).unwrap().len()).max().unwrap();
    assert!(size_of(&a) < 2 * largest, "{} {largest}", size_of(&a));
    a.space.visit(&a.engine).unwrap().write_after(0, Vec::new()).unwrap();
    a.write();
    assert_eq!((a.own_files().len(), times(&a).iter().max()), (1, Some(&1)));
}

/// Whoever reads them at any moment finds the device as it was at the last one.
#[test]
fn what_replaces_small_files_says_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    for k in 0..40 {
        if k % 3 == 0 {
            note(&a, &format!("Note {k}"), "Une ligne");
        } else {
            write(&a, notes(&a)[k % notes(&a).len()], &format!("Une ligne, la {k}e"));
        }
        a.write();
        if k % 4 == 0 {
            b.read();
            assert!(b.is_all_read());
            assert_eq!(titles(&b), titles(&a));
        }
    }
    let c = Computer::joining(Db::open_in_memory().unwrap(), 3, dir.path(), (1, a.last_file()));
    c.read();
    assert!(c.is_all_read() && titles(&c).len() == 14);
}

#[test]
fn a_large_set_comes_in_several_files_and_what_no_file_holds_stays() {
    let dir = tempfile::tempdir().unwrap();
    let all: Vec<Computer> = computers(2, dir.path()).into_iter().map(|one| one.limited(TINY)).collect();
    let [a, b] = &all[..] else { panic!() };
    for k in 0..30 {
        note(a, &format!("Note {k}"), "Une ligne");
    }
    let large = note(a, "Trop longue", &"Trois écrans. ".repeat(1_000));
    a.write();
    assert!(a.own_files().len() >= 8, "{:?}", a.own_files());
    for (place, record) in records(dir.path()) {
        assert!(record.objects.len() <= 4, "{place}");
    }
    b.read();
    assert!(b.is_all_read());
    assert_eq!(titles(b).len(), 30);
    // Small enough, it goes with the others.
    write(a, large, "Trois écrans");
    settle(&all);
    agree(&all);
}

#[test]
fn what_is_confidential_is_in_no_file_until_it_is_public() {
    let dir = tempfile::tempdir().unwrap();
    let all = computers(2, dir.path());
    let [a, b] = &all[..] else { panic!() };
    let n = note(a, "Titre caché", "Un corps caché");
    lock(a, n, true);
    let p = project(a, "Projet caché", "Contexte caché");
    lock_project(a, p, true);
    let f = a.create_memo_folder("Dossier caché", None, Some(p)).unwrap();
    let inside = note_in(a, "Dedans caché", "Un autre corps caché", Some(p), Some(f));
    note(a, "Accueil", "Trois écrans");
    settle(&all);
    let hidden = |text: &str| assert!(!said(dir.path()).contains(text), "{text}");
    hidden("cach");
    assert_eq!(titles(b), ["Accueil"]);

    // Public, it is written whole, the folder of the project too. (The note made there has its own lock.)
    let publish = |ids: &[i64]| {
        lock_project(a, p, false);
        ids.iter().for_each(|id| lock(a, *id, false));
    };
    publish(&[n, inside]);
    settle(&all);
    agree(&all);
    assert_eq!(titles(b), ["Accueil", "Dedans caché", "Titre caché"]);
    assert_eq!(folder(b, b.same(a, Kind::Folder, f)).0, "Dossier caché");

    // Locked again: the others lock theirs, what is typed then stays, and what the files hold goes a day later.
    lock(a, n, true);
    write(a, n, "Écrit sous le verrou");
    lock_project(a, p, true);
    settle(&all);
    assert!(is_secret(b, b.same(a, Kind::Note, n)) && is_secret(b, b.same(a, Kind::Note, inside)));
    hidden("verrou");
    wait(25);
    for one in &all {
        one.check();
    }
    hidden("cach");
    settle(&all);
    hidden("cach");

    // Public again, from the other computer: only what was not typed under the lock of the first one.
    lock(b, b.same(a, Kind::Note, n), false);
    settle(&all);
    hidden("verrou");
    publish(&[n, inside]);
    settle(&all);
    agree(&all);
    assert_eq!(text_of(b, b.same(a, Kind::Note, n)).1, "Écrit sous le verrou");
    assert_eq!(folder(b, b.same(a, Kind::Folder, f)).0, "Dossier caché");
}

/// What a computer that did not write it locks goes from the files of all of them.
#[test]
fn what_another_computer_locks_or_deletes_goes_from_the_files_a_day_later() {
    let dir = tempfile::tempdir().unwrap();
    let all = computers(3, dir.path());
    let [a, b, c] = &all[..] else { panic!() };
    // Large enough for what follows not to be written with it.
    let text = "Un corps assez long pour rester seul dans son fichier. ";
    let texts: Vec<String> = (0..200).map(|i| format!("{text} {}", i * 7919 % 1009)).collect();
    note(a, "Accueil", &texts.concat());
    let locked = note(a, "Bientôt caché", "Un texte");
    let deleted = note(a, "Bientôt effacé", "Un texte");
    settle(&all);
    lock(b, b.same(a, Kind::Note, locked), true);
    erase(c, c.same(a, Kind::Note, deleted));
    settle(&all);
    for one in &all {
        one.check();
    }
    assert!(said(dir.path()).contains("Bientôt"), "not at each start");
    wait(25);
    for one in &all {
        one.check();
    }
    let after = said(dir.path());
    assert!(after.contains("Accueil") && !after.contains("Bientôt") && !after.contains("Un texte"), "{after}");
    settle(&all);
    agree(&all);
    assert!(is_secret(a, locked) && a.memo(deleted).unwrap().is_none());
    // A day later again, nothing is to go.
    let before = files(dir.path());
    wait(25);
    for one in &all {
        one.check();
    }
    assert_eq!(files(dir.path()), before);
}

/// The clock of the computer was a year ahead for a while: what its files say then does not stay for as long.
#[test]
fn what_was_written_by_a_clock_that_was_ahead_goes_too() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    note(&a, "Accueil", &"Trois écrans et un corps assez long pour rester seul. ".repeat(80));
    let deleted = note(&a, "Bientôt effacé", "Un texte");
    wait(24 * 365);
    a.write();
    go_back();
    erase(&a, deleted);
    a.write();
    a.check();
    let after = said(dir.path());
    assert!(after.contains("Accueil") && !after.contains("Bientôt"), "{after}");
}

#[test]
fn a_file_of_its_own_that_was_lost_is_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    let a = a.limited(TINY);
    for k in 0..12 {
        note(&a, &format!("Note {k}"), "Une ligne");
    }
    a.write();
    let own = a.own_files();
    assert!(own.len() >= 3, "{own:?}");
    b.read();
    for (lost, name) in own.iter().enumerate() {
        let there = a.own_files();
        fs::remove_file(a.own_path(if lost == 0 { name } else { &there[lost.min(there.len() - 1)] })).unwrap();
        assert!(a.write(), "{lost}");
        assert!(!a.write());
        // An older copy of it would not know how far it was read: it is read again, once.
        assert!(b.read() > 0 && b.read() == 0);
        assert!(b.is_all_read());
    }
    let c = Computer::joining(Db::open_in_memory().unwrap(), 3, dir.path(), (1, a.last_file()));
    c.read();
    assert_eq!(titles(&c), titles(&a));
}

/// Killed anywhere, or refused by the drive: a file that was never there was read by nobody.
#[test]
fn what_could_not_be_written_is_not_a_file_that_was_lost() {
    for n in 1.. {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Computer::first(1, dir.path());
        let epoch = a.sync_place().unwrap().epoch;
        let is_over = !a.killed_after(n, |a| {
            a.write();
        });
        a.write();
        assert_eq!((a.sync_place().unwrap().epoch, records(dir.path()).len()), (epoch, 1), "{n}");
        if is_over {
            assert!(n > 4, "{n}");
            return;
        }
    }
}

/// While this one writes, another device says directly that it had read further than it was ever told: the database is an
/// older copy, that tells all it has under another numbering.
#[test]
fn a_numbering_that_changes_meanwhile_is_told_from_its_start() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    note(&a, "Accueil", "Trois écrans");
    a.write();
    note(&a, "Ensuite", "Une ligne");
    let mut visit = a.space.visit(&a.engine).unwrap();
    let Place { epoch, next } = a.sync_place().unwrap();
    assert!(a.sync_met(b.id, Some(&Place { epoch, next: next + 9 })).unwrap());
    assert!(visit.write().unwrap());
    b.read();
    assert!(b.is_all_read());
    assert_eq!(titles(&b), ["Accueil", "Ensuite"]);
}

#[test]
fn a_folder_that_was_emptied_is_filled_again_by_each_computer() {
    let dir = tempfile::tempdir().unwrap();
    let mut all = computers(3, dir.path());
    for one in &all {
        note(one, &format!("Note de {}", one.id), "Une ligne");
    }
    settle(&all);
    fs::remove_dir_all(dir.path().join("Khairan")).unwrap();
    for one in &all {
        assert_eq!(SpaceError::of(&one.space.write(&one.engine).unwrap_err()), Some(SpaceError::Missing));
    }
    for one in &mut all {
        one.restart();
        assert!(one.write());
    }
    settle(&all);
    let new = Computer::joining(Db::open_in_memory().unwrap(), 4, dir.path(), (1, all[0].last_file()));
    new.read();
    assert_eq!(titles(&new), titles(&all[0]));
    assert_eq!(titles(&new).len(), 3);
}

#[test]
fn the_space_moved_to_another_folder_goes_on_and_an_empty_one_is_filled() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, mut b) = pair(dir.path());
    note(&a, "Accueil", "Trois écrans");
    a.write();
    b.pass();
    a.pass();
    let elsewhere = tempfile::tempdir().unwrap();
    fs::rename(dir.path().join("Khairan"), elsewhere.path().join("Khairan")).unwrap();
    for one in [&mut a, &mut b] {
        one.dir = elsewhere.path().to_path_buf();
        one.restart();
    }
    let there = files(elsewhere.path());
    assert!(!a.pass() && !b.pass());
    assert_eq!(files(elsewhere.path()), there);

    // Another drive.
    let other = tempfile::tempdir().unwrap();
    for one in [&mut a, &mut b] {
        one.dir = other.path().to_path_buf();
        one.restart();
    }
    assert!(a.pass() && b.pass());
    let c = Computer::joining(Db::open_in_memory().unwrap(), 3, other.path(), (1, a.last_file()));
    c.read();
    assert_eq!(titles(&c), ["Accueil"]);
}

/// The first reading of the group is not over: what this one has may be what the others have, under the same names.
#[test]
fn a_computer_writes_nothing_before_it_knows_the_group() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    note(&a, "Accueil", "Trois écrans");
    a.write();
    let db = Db::open_in_memory().unwrap();
    let horaires = note(&db, "Horaires", "Une ligne");
    attach(&db, horaires, "plan.png", PNG);
    let b = Computer::joining(db, 2, dir.path(), (1, a.last_file() + 5));
    b.read();
    wait(24);
    b.check();
    assert!(!b.write() && b.own_files().is_empty() && titles(&b) == ["Horaires"], "its host's last file is not there");
    assert!(contents(dir.path()).is_empty());
    wait(1);
    note(&a, "Ensuite", "Une ligne");
    a.write();
    assert!(b.pass());
    settle(&[a, b]);
}

/// Those that are there, and those that were a month ago at most.
#[test]
fn a_device_forgets_its_files_a_month_after_they_went() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    for k in 0..4 {
        note(&a, &format!("Note {k}"), "Une ligne");
        a.write();
    }
    let known = || column(&a, "SELECT written FROM sync_space_own").len();
    let there = a.own_files();
    assert!(there.len() < known());
    for _ in 0..2 {
        wait(20 * 24);
        a.check();
    }
    assert_eq!((a.own_files().as_slice(), known()), (there.as_slice(), there.len()));
}

/// The database was copied to another computer, or put back while the app runs elsewhere: both would write the same
/// files.
#[test]
fn two_copies_of_one_device_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _) = pair(dir.path());
    note(&a, "Accueil", "Trois écrans");
    a.write();
    let copy = dir.path().join("copy.db");
    a.backup_to(&copy).unwrap();
    let twin = Computer::on(crate::db::device_sync::testing::Device::on(Db::open(&copy).unwrap()), dir.path());
    note(&twin, "Du double", "Une ligne");
    assert!(twin.pass());
    for used in [a.space.write(&a.engine).map(drop), a.space.read(&a.engine, &mut |_| {}), a.space.check(&a.engine).map(drop)] {
        assert_eq!(SpaceError::of(&used.unwrap_err()), Some(SpaceError::Twice));
    }
    assert!(!twin.pass(), "the last one that came goes on");
}

#[test]
fn the_files_of_a_device_that_left_go_a_week_later() {
    let dir = tempfile::tempdir().unwrap();
    let mut all = computers(3, dir.path());
    note(&all[2], "Du troisième", "Une ligne");
    let c = all.pop().unwrap();
    // It says what it did not say yet, then that it is out.
    c.sync_remove_device(c.id).unwrap();
    c.space.leave(&c.engine).unwrap();
    let own = |of: &Computer| files(dir.path()).iter().filter(|place| place.starts_with(&format!("devices/{}/", of.id))).count();
    let theirs = own(&c);
    assert!(theirs > 0);
    settle(&all);
    for one in &all {
        assert_eq!(titles(one), ["Du troisième"]);
        assert!(one.sync_devices().unwrap().iter().any(|d| d.id == c.id && d.removed));
        one.check();
    }
    assert_eq!(own(&c), theirs, "one that was off reads them");
    wait(24 * 8);
    all[0].check();
    assert_eq!(own(&c), 0);
    assert!(!dir.path().join(format!("Khairan/devices/{}", c.id)).exists());
    settle(&all);
}

#[test]
fn the_last_one_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut all = computers(2, dir.path());
    note(&all[0], "Accueil", "Trois écrans");
    settle(&all);
    fs::write(dir.path().join("Photo.jpg"), b"mine").unwrap();
    while let Some(one) = all.pop() {
        one.sync_remove_device(one.id).unwrap();
        one.space.leave(&one.engine).unwrap();
        assert_eq!(dir.path().join("Khairan").exists(), !all.is_empty());
        for other in &all {
            other.read();
        }
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "what is not Khairan's stays");
}

/// One that others still know of, though nobody told this one, has files there: they are not this one's to delete.
#[test]
fn one_that_leaves_keeps_the_files_of_a_device_it_never_heard_of() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    a.write();
    let b = Computer::joining(Db::open_in_memory().unwrap(), 2, dir.path(), (1, a.last_file()));
    b.pass();
    a.sync_remove_device(a.id).unwrap();
    a.space.leave(&a.engine).unwrap();
    assert!(!b.own_files().is_empty());
    b.read();
    assert!(b.sync_devices().unwrap().iter().any(|d| d.id == a.id && d.removed));
}

#[test]
fn what_nobody_reads_goes_and_what_is_not_ours_stays() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    note(&a, "Accueil", "Trois écrans");
    a.write();
    let last = a.own_files().pop().unwrap();
    let khairan = dir.path().join("Khairan");
    let ours = [
        a.own_path(&last.replace(".kdat", " (1).kdat")),
        a.own_path(&last.replace(".kdat", " (copie en conflit de Cygne).kdat")),
        a.own_path("~$0011223344556677.tmp"),
        khairan.join("~$0011223344556677.tmp"),
        khairan.join("join/~$0011223344556677.tmp"),
        khairan.join("join/00112233445566778899aabbccddeeff.kdat"),
    ];
    let mine = [
        a.own_path(".DS_Store"),
        a.own_path("Notes.txt"),
        khairan.join("devices/notes"),
        khairan.join("devices/Photos/Photo.jpg"),
        khairan.join("Photo.jpg"),
        khairan.join("files/Photo.jpg"),
        khairan.join("files/ab/Photo.jpg"),
        khairan.join("join/Photo.jpg"),
        b.own_path(&last.replace(".kdat", " (1).kdat")),
    ];
    for path in ours.iter().chain(&mine) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }
    // What is being written, or shown a code for, is recent.
    a.check();
    assert!(ours[2..].iter().all(|path| path.exists()));
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(48 * 3600);
    for path in ours.iter().chain(&mine).filter(|path| path.exists()) {
        fs::File::options().write(true).open(path).unwrap().set_modified(old).unwrap();
    }
    a.check();
    let left: Vec<_> = ours.iter().filter(|path| path.exists()).collect();
    assert!(left.is_empty(), "{left:?}");
    assert!(mine.iter().all(|path| path.exists()));
    assert_eq!(
        a.own_files().iter().filter(|name| name.contains(names::SEALED)).count(),
        records(dir.path()).values().filter(|r| r.device == a.id).count()
    );
    b.read();
    assert!(b.is_all_read());
    assert_eq!(titles(&b), ["Accueil"]);
    // The other one's own copy is for it to delete.
    b.check();
    assert!(!mine[8].exists());
    ignore(());
}
