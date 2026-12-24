//! How long the space takes with a lot of notes, or huge ones, on databases that are files. By hand, in release:
//! `cargo test -p khairan-core --release --lib space::perf -- --ignored --nocapture`.

use super::record::Limits;
use super::testing::*;
use crate::db::Db;
use crate::db::device_sync::perf_tests::{NOTES, timed, write_thousands};
use crate::db::device_sync::testing::{Device, count, erase, write};
use std::time::Duration;

#[test]
#[ignore = "by hand, in release"]
#[expect(clippy::print_stderr, reason = "what this test is run for")]
fn thousands_of_notes_and_huge_ones() {
    let (dir, own) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let open = |name: &str| Db::open(&own.path().join(name)).unwrap();
    let a = Computer::on(Device::of(open("1.db"), 1, false), dir.path()).limited(Limits::USUAL);
    let huge = write_thousands(&a);
    let sizes = || {
        let there = files(dir.path()).into_iter().filter(|place| place.starts_with("devices/"));
        let sizes: Vec<usize> = there.map(|place| bytes(dir.path(), &place).len()).collect();
        eprintln!("  {} files, {} KB", sizes.len(), sizes.iter().sum::<usize>() / 1000);
    };
    let (_, first) = timed("all is written", &a, || a.write());
    sizes();
    let b = Computer::joining(open("2.db"), 2, dir.path(), (1, a.last_file())).limited(Limits::USUAL);
    let (_, waited) = timed("all is read", &b, || b.read());
    timed("the other one writes what it has", &b, || b.write());
    timed("what this one has already is read", &a, || a.read());
    sizes();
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
    sizes();
    erase(&a, 9);
    a.write();
    wait(25);
    timed("all is written again, a day after a deletion", &a, || a.check());
    b.read();
    sizes();
    assert_eq!((count(&a, "memos"), count(&b, "memos")), (i64::try_from(NOTES).unwrap(), i64::try_from(NOTES).unwrap()));
    assert!(first.max(waited) < Duration::from_millis(300), "the interface waited {first:.1?}, then {waited:.1?}");
}
