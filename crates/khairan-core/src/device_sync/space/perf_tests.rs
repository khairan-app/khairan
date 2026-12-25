//! How long the space takes with a lot of notes, or huge ones, on databases that are files. By hand, in release:
//! `cargo test -p khairan-core --release --lib space::perf -- --ignored --nocapture`.

use super::record::Limits;
use super::testing::*;
use crate::db::Db;
use crate::db::device_sync::perf_tests::{MEETINGS, NOTES, timed, write_meetings, write_thousands};
use crate::db::device_sync::testing::{Device, count, erase, run, write};
use std::path::Path;
use std::time::Duration;

/// Prints how many files the space `dir` has, and what they take.
#[expect(clippy::print_stderr, reason = "what these tests are run for")]
fn show_files(dir: &Path) {
    let there = files(dir).into_iter().filter(|place| place.starts_with("devices/"));
    let sizes: Vec<usize> = there.map(|place| bytes(dir, &place).len()).collect();
    eprintln!("  {} files, {} KB", sizes.len(), sizes.iter().sum::<usize>() / 1000);
}

#[test]
#[ignore = "by hand, in release"]
fn thousands_of_notes_and_huge_ones() {
    let (dir, own) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let open = |name: &str| Db::open(&own.path().join(name)).unwrap();
    let a = Computer::on(Device::of(open("1.db"), 1, false), dir.path()).limited(Limits::USUAL);
    let huge = write_thousands(&a);
    let (_, first) = timed("all is written", &a, || a.write());
    show_files(dir.path());
    let b = Computer::joining(open("2.db"), 2, dir.path(), (1, a.last_file())).limited(Limits::USUAL);
    let (_, waited) = timed("all is read", &b, || b.read());
    timed("the other one writes what it has", &b, || b.write());
    timed("what this one has already is read", &a, || a.read());
    show_files(dir.path());
    // Every few seconds, then every hour, for as long as the app is open.
    a.pass();
    b.pass();
    for _ in 0..2 {
        timed("nothing new: a reading", &a, || a.read());
        timed("nothing new: a writing", &a, || a.write());
        timed("nothing new: a check", &a, || a.check());
    }
    write(&a, 7, "Trois écrans");
    timed("a small note changed: written", &a, || a.write());
    timed("a small note changed: read", &b, || b.read());
    write(&a, huge, &"Une ligne de plus, encore une.\n".repeat(33_001));
    timed("a huge note changed: written", &a, || a.write());
    timed("a huge note changed: read", &b, || b.read());
    show_files(dir.path());
    erase(&a, 9);
    a.write();
    wait(25);
    timed("all is written again, a day after a deletion", &a, || a.check());
    b.read();
    show_files(dir.path());
    assert_eq!((count(&a, "memos"), count(&b, "memos")), (i64::try_from(NOTES).unwrap(), i64::try_from(NOTES).unwrap()));
    assert!(first.max(waited) < Duration::from_millis(300), "the interface waited {first:.1?}, then {waited:.1?}");
}

#[test]
#[ignore = "by hand, in release"]
fn hundreds_of_meetings_and_one_of_a_whole_day() {
    let (dir, own) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let open = |name: &str| Db::open(&own.path().join(name)).unwrap();
    let a = Computer::on(Device::of(open("1.db"), 1, false), dir.path()).limited(Limits::USUAL);
    let [long, short] = write_meetings(&a);
    let (_, first) = timed("all is written", &a, || a.write());
    show_files(dir.path());
    let b = Computer::joining(open("2.db"), 2, dir.path(), (1, a.last_file())).limited(Limits::USUAL);
    let (_, waited) = timed("all is read", &b, || b.read());
    timed("the other one writes what it has", &b, || b.write());
    timed("what this one has already is read", &a, || a.read());
    show_files(dir.path());
    for (what, id) in [("an hour", &short), ("a whole day", &long)] {
        run(&a, "UPDATE segments SET original_text=text, text='Quatre écrans.' WHERE meeting_id=?1 AND seq=40", &[id]);
        timed(&format!("a sentence of {what} corrected: written"), &a, || a.write());
        timed(&format!("a sentence of {what} corrected: read"), &b, || b.read());
    }
    show_files(dir.path());
    let corrected = |db: &Db| count(db, "segments WHERE original_text IS NOT NULL");
    assert_eq!((count(&a, "meetings"), count(&b, "meetings")), (count(&b, "meetings"), i64::try_from(MEETINGS + 1).unwrap()));
    assert_eq!((count(&b, "segments"), corrected(&b)), (count(&a, "segments"), 2));
    assert!(first.max(waited) < Duration::from_millis(300), "the interface waited {first:.1?}, then {waited:.1?}");
}
