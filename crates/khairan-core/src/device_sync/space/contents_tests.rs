//! The contents of attachments in the space, between computers that each have a data folder of their own.

use super::super::testing::*;
use super::*;
use crate::db::Db;
use crate::db::device_sync::files_tests::{PNG, attach, attached, stored};
use crate::db::device_sync::testing::{Apart, Device, ignore, lock, note, notes, run, sync, titles};
use crate::device_sync::exchange::Progress;
use crate::device_sync::memory::sha256;
use std::fs;
use std::path::{Path, PathBuf};

const OTHER: &[u8] = b"\x89PNG\r\n\x1a\nun autre plan";

/// Two computers on the folder `dir`, the first one on a thread of its own: its data folder is its own too.
fn two(dir: &Path) -> (Apart<Computer>, Computer) {
    let at = dir.to_path_buf();
    let a = Apart::new(move || Computer::first(1, &at));
    let file = a.run(|a| {
        a.write();
        a.last_file()
    });
    let b = Computer::joining(Db::open_in_memory().unwrap(), 2, dir, (1, file));
    b.pass();
    a.run(|a| a.pass());
    b.pass();
    (a, b)
}

/// The path of the content `content` in the space of `one`.
fn path_of(one: &Computer, content: &[u8]) -> PathBuf {
    disk::within(&one.space.root, &one.space.keys.content_place(&sha256(content)).unwrap())
}

/// A note with `content` attached as `name`, written in the space.
fn write_with(one: &Computer, title: &str, name: &str, content: &[u8]) -> i64 {
    let id = note(one, title, "Une ligne");
    attach(one, id, name, content);
    one.write();
    id
}

#[test]
fn a_content_reaches_the_others_and_is_there_once() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.run(|a| {
        let (plans, other) = (note(a, "Plans", "![](plan.png)"), note(a, "Autre", "Une ligne"));
        attach(a, plans, "plan.png", PNG);
        attach(a, other, "copie.png", PNG);
        assert!(a.write());
    });
    let there = contents(dir.path());
    assert_eq!(there.values().collect::<Vec<_>>(), [PNG]);
    let sha = sha256(PNG);
    assert!(files(dir.path()).iter().all(|place| !place.contains(&sha)), "nor is it said which file that is");

    let mut told: Vec<Progress> = Vec::new();
    b.space.read(&b.engine, &mut |p| told.push(p)).unwrap();
    assert_eq!((fs::read(stored(&sha)).unwrap(), attached(&b).len()), (PNG.to_vec(), 2));
    assert!(told.windows(2).all(|two| two[0].done <= two[1].done), "{told:?}");
    assert!(told.last().is_some_and(|last| last.done == last.total && last.done >= 3), "{told:?}");

    // The other one has it too, for a note of its own: nothing is written for it, not even aside.
    let folder = path_of(&b, PNG).parent().unwrap().to_path_buf();
    let changed = || fs::metadata(&folder).unwrap().modified().unwrap();
    let before = changed();
    write_with(&b, "Du second", "le-plan.png", PNG);
    assert_eq!((changed(), contents(dir.path())), (before, there));
    let read = a.run(|a| {
        a.read();
        (a.is_all_read(), attached(a).len())
    });
    assert_eq!(read, (true, 3));
}

#[test]
fn neither_a_sound_nor_what_only_confidential_notes_name_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    let hidden = a.run(|a| {
        let n = note(a, "Plans", "Une ligne");
        attach(a, n, "point.mp3", b"ID3 un son");
        // A sound under another name.
        attach(a, n, "releve.txt", b"OggS\0\x02 un autre son");
        let hidden = note(a, "Cachée", "Une ligne");
        attach(a, hidden, "plan.png", PNG);
        lock(a, hidden, true);
        a.write();
        wait(48);
        a.check();
        hidden
    });
    assert!(contents(dir.path()).is_empty());
    let text = said(dir.path());
    assert!(["point.mp3", "releve.txt", "plan.png", &sha256(PNG)].iter().all(|word| !text.contains(word)), "{text}");

    // Public, it is given; confidential again, it goes with the next daily check, whoever does it.
    a.run(move |a| {
        lock(a, hidden, false);
        a.write();
    });
    assert_eq!(contents(dir.path()).len(), 1);
    b.pass();
    assert_eq!(attached(&b).len(), 1);
    a.run(move |a| {
        lock(a, hidden, true);
        a.pass();
    });
    assert_eq!(contents(dir.path()).len(), 1);
    b.check();
    assert!(contents(dir.path()).is_empty());
    assert!(stored(&sha256(PNG)).exists(), "it stays on the computers that have it");
}

/// One public note is enough for the content to be there, and what a confidential one says of it is not.
#[test]
fn a_content_a_public_note_names_too_stays() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _) = two(dir.path());
    a.run(|a| {
        write_with(a, "Plans", "plan.png", PNG);
        let hidden = write_with(a, "Cachée", "secret.png", PNG);
        lock(a, hidden, true);
        a.write();
        a.check();
    });
    assert_eq!(contents(dir.path()).len(), 1);
}

/// Nothing says that a note has no attachment because its content is not there.
#[test]
fn a_content_that_is_late_or_cut_is_waited_for() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.run(|a| ignore(write_with(a, "Plans", "plan.png", PNG)));
    let path = path_of(&b, PNG);
    let whole = fs::read(&path).unwrap();
    let another = b.space.keys.seal_content(&format!("files/{}", "0".repeat(64)), PNG).unwrap();
    for cut in [&whole[..40], b"", another.as_slice()] {
        fs::write(&path, cut).unwrap();
        b.read();
        assert!(b.is_all_read(), "all that is said was read");
        assert_eq!((titles(&b), attached(&b)), (vec!["Plans".to_string()], Vec::new()));
    }
    fs::remove_file(&path).unwrap();
    b.pass();
    assert!(attached(&b).is_empty());
    fs::write(&path, &whole).unwrap();
    b.read();
    assert_eq!((attached(&b).len(), fs::read(stored(&sha256(PNG))).unwrap()), (1, PNG.to_vec()));
    a.run(|a| {
        a.pass();
        assert_eq!(attached(a).len(), 1);
    });
}

/// It may be large: it is neither read at each look, nor counted as what is to come.
#[test]
fn a_content_that_cannot_be_saved_is_left_alone_for_a_while() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.run(|a| ignore(write_with(a, "Plans", "plan.png", PNG)));
    run(&b, "CREATE TRIGGER refused BEFORE INSERT ON memo_files BEGIN SELECT RAISE(ABORT, 'refused'); END", &[]);
    assert_eq!(left_out(b.space.read(&b.engine, &mut |_| {})), 1);
    run(&b, "DROP TRIGGER refused", &[]);
    let mut told = Vec::new();
    b.space.read(&b.engine, &mut |p| told.push(p)).unwrap();
    assert_eq!((told, attached(&b)), (Vec::new(), Vec::new()));
    wait_minutes(5);
    b.read();
    assert_eq!(attached(&b).len(), 1);
}

#[test]
fn a_content_that_was_lost_is_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.run(|a| ignore(write_with(a, "Plans", "plan.png", PNG)));
    b.pass();
    let path = path_of(&b, PNG);
    fs::remove_file(&path).unwrap();
    // By any device, once the one that added it had the time to.
    for (hours, there) in [(0, false), (19, false), (2, true)] {
        wait(hours);
        b.check();
        assert_eq!(path.exists(), there, "{hours} hours later");
    }
    assert_eq!(contents(dir.path()).into_values().collect::<Vec<_>>(), [PNG]);
}

#[test]
fn a_content_nothing_names_goes_after_thirty_days() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.run(|a| ignore(write_with(a, "Plans", "plan.png", PNG)));
    b.read();
    let path = path_of(&b, PNG);
    let detach = || {
        run(&b, "DELETE FROM memo_files", &[]);
        b.write();
        b.check();
    };
    detach();
    wait(29 * 24);
    b.check();
    assert!(path.exists());
    // Named again meanwhile: its days start over.
    let own = write_with(&b, "Du second", "plan.png", PNG);
    b.check();
    detach();
    assert_eq!(own, notes(&b)[0]);
    wait(29 * 24);
    b.check();
    assert!(path.exists());
    wait(2 * 24);
    // Another computer may have named it since, in a file that is not all there.
    let late = a.run(|a| {
        write_with(a, "Du premier", "un-plan.png", PNG);
        a.own_path(a.own_files().last().unwrap())
    });
    let away = dir.path().join("away");
    fs::rename(&late, &away).unwrap();
    fs::write(&late, b"").unwrap();
    b.check();
    assert!(path.exists());
    fs::remove_file(&late).unwrap();
    fs::rename(&away, &late).unwrap();
    b.check();
    assert!(path.exists(), "it had");
    // Nobody did.
    a.run(|a| {
        run(a, "DELETE FROM memo_files", &[]);
        a.write();
    });
    b.check();
    wait(31 * 24);
    b.check();
    assert!(!path.exists());
}

/// A computer that does not use the space added an attachment, and another one, that does, was given it: it is the one
/// to write it, at once, or as soon as it has it.
#[test]
fn what_was_added_by_a_computer_that_is_not_there_is_written_by_another() {
    let dir = tempfile::tempdir().unwrap();
    let (first, second) = (Device::first(1), Device::joining(2));
    let id = note(&first, "Plans", "Une ligne");
    attach(&first, id, "plan.png", PNG);
    sync(&first, &second);
    let away = |content: &[u8]| fs::remove_file(stored(&sha256(content))).unwrap();
    away(PNG);
    let b = Computer::on(second, dir.path());
    assert!(b.write(), "the note does not wait for it");
    assert!(said(dir.path()).contains("plan.png") && contents(dir.path()).is_empty());
    assert!(!b.write());
    fs::write(stored(&sha256(PNG)), PNG).unwrap();
    b.write();
    assert_eq!(contents(dir.path()).len(), 1);
    assert!(b.space.remembered().owed.is_empty(), "once is enough");

    // It uses the space from now on: what it adds is its own to write.
    let a = Computer::on(first, dir.path());
    a.pass();
    attach(&a, id, "autre.png", OTHER);
    sync(&a, &b);
    b.write();
    assert_eq!(contents(dir.path()).len(), 1);
    a.write();
    assert_eq!(contents(dir.path()).len(), 2);
}

/// What the disk spoilt is given to nobody: no file is ever changed there, and nobody would have the right one.
#[test]
fn a_content_that_is_not_what_it_was_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    let id = note(&a, "Plans", "Une ligne");
    attach(&a, id, "plan.png", PNG);
    fs::write(stored(&sha256(PNG)), OTHER).unwrap();
    a.write();
    assert!(contents(dir.path()).is_empty());
    fs::write(stored(&sha256(PNG)), PNG).unwrap();
    wait(24);
    a.check();
    assert_eq!(contents(dir.path()).into_values().collect::<Vec<_>>(), [PNG]);
}

/// The whole space is written again elsewhere: the contents are there before the files that name them.
#[test]
fn a_new_space_has_the_contents_too() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _) = two(dir.path());
    a.run(|a| ignore(write_with(a, "Plans", "plan.png", PNG)));
    let there = contents(dir.path());
    assert_eq!(there.len(), 1);
    let other = tempfile::tempdir().unwrap();
    let at = other.path().to_path_buf();
    a.run(move |a| {
        a.dir = at;
        a.restart();
        a.write();
    });
    assert_eq!(contents(other.path()), there);
}
