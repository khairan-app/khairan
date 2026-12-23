//! How long exchanges take with a lot of notes, or huge ones. By hand, in release:
//! `cargo test -p khairan-core --release --lib device_sync::perf -- --ignored --nocapture`.

use super::testing::*;
use crate::device_sync::exchange::Engine;
use std::time::{Duration, Instant};

const NOTES: usize = 5_000;

/// `f`, with how long it took.
#[expect(clippy::print_stderr, reason = "what this test is run for")]
fn timed<R>(what: &str, f: impl FnOnce() -> R) -> (R, Duration) {
    let start = Instant::now();
    let r = f();
    let took = start.elapsed();
    eprintln!("{what}: {took:.1?}");
    (r, took)
}

#[test]
#[ignore = "by hand, in release"]
fn thousands_of_notes_and_huge_ones() {
    let text = "Trois écrans pour l'accueil du port, et une page pour les horaires. ".repeat(30);
    let a = Device::first(1);
    let folder = a.create_memo_folder("Ateliers", None, None).unwrap();
    a.tx(|t| {
        let mut memo = t.prepare("INSERT INTO memos (title, created_at, updated_at, folder_id) VALUES (?1, ?2, ?2, ?3)")?;
        let mut body = t.prepare("INSERT INTO memo_bodies (memo_id, body) VALUES (?1, ?2)")?;
        let mut tag = t.prepare("INSERT INTO memo_tags (memo_id, tag, tag_key) VALUES (?1, 'À relire', 'à relire')")?;
        for i in 0..NOTES {
            memo.execute(rusqlite::params![format!("Note {i}"), "2026-12-01T09:00:00+01:00", folder])?;
            let id = t.last_insert_rowid();
            body.execute(rusqlite::params![id, format!("{i} {text}\n\nVoir [la suivante](steno:note/{})", id + 1)])?;
            tag.execute([id])?;
        }
        Ok(())
    })
    .unwrap();
    let huge = note(&a, "Énorme", &"Une ligne de plus, encore une.\n".repeat(33_000));
    let b = Device::joining(2);
    timed("reading what is there", || a.engine.changes(None, 1).unwrap());
    timed("first exchange", || b.read(&a));
    timed("the other way", || a.read(&b));
    timed("nothing new", || b.read(&a));
    write(&a, huge, &"Une ligne de plus, encore une.\n".repeat(33_001));
    timed("a huge note changed", || b.read(&a));
    write(&a, 7, "Trois écrans");
    timed("a small note changed", || b.read(&a));
    assert_eq!(count(&b, "memos"), count(&a, "memos"));
}
