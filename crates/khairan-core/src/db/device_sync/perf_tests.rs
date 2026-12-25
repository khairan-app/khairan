//! How long exchanges take with a lot of notes, or huge ones, and how long they keep the interface from
//! the database. By hand, in release:
//! `cargo test -p khairan-core --release --lib device_sync::perf -- --ignored --nocapture`.

use super::meeting_testing::{correct, line};
use super::testing::*;
use crate::db::Db;
use crate::device_sync::exchange::Engine;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(crate) const NOTES: usize = 5_000;

/// Runs `f` while another thread reads `db` as the interface would, every few milliseconds. Prints how
/// long it took, and the longest and the average time that thread waited.
#[expect(clippy::print_stderr, reason = "what this test is run for")]
pub(crate) fn timed<R>(what: &str, db: &Db, f: impl FnOnce() -> R) -> (R, Duration) {
    let over = AtomicBool::new(false);
    std::thread::scope(|s| {
        let reader = s.spawn(|| {
            let (mut longest, mut total, mut reads) = (Duration::ZERO, Duration::ZERO, 0);
            while !over.load(Ordering::Relaxed) {
                let asked = Instant::now();
                count(db, "sync_state");
                longest = longest.max(asked.elapsed());
                total += asked.elapsed();
                reads += 1;
                std::thread::sleep(Duration::from_millis(3));
            }
            (longest, total / reads)
        });
        let start = Instant::now();
        let r = f();
        let took = start.elapsed();
        over.store(true, Ordering::Relaxed);
        let (longest, average) = reader.join().unwrap();
        eprintln!("{what}: {took:.1?} (the interface waited {longest:.1?} at most, {average:.1?} on average)");
        (r, longest)
    })
}

/// Writes [`NOTES`] notes in `db`, and one of about a megabyte. The number of that one.
pub(crate) fn write_thousands(db: &Db) -> i64 {
    let text = "Trois écrans pour l'accueil du port, et une page pour les horaires. ".repeat(30);
    let folder = db.create_memo_folder("Ateliers", None, None).unwrap();
    db.tx(|t| {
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
    note(db, "Énorme", &"Une ligne de plus, encore une.\n".repeat(33_000))
}

#[test]
#[ignore = "by hand, in release"]
fn thousands_of_notes_and_huge_ones() {
    let a = Device::first(1);
    let huge = write_thousands(&a);
    let b = Device::joining(2);
    timed("reading what is there", &a, || a.engine.changes(b.id, None, 1).unwrap());
    let (_, waited) = timed("first exchange", &b, || b.read(&a));
    timed("the other way", &b, || a.read(&b));
    timed("nothing new", &b, || b.read(&a));
    write(&a, huge, &"Une ligne de plus, encore une.\n".repeat(33_001));
    timed("a huge note changed", &b, || b.read(&a));
    write(&a, 7, "Trois écrans");
    timed("a small note changed", &b, || b.read(&a));
    assert_eq!(count(&b, "memos"), count(&a, "memos"));
    assert!(waited < Duration::from_millis(300), "the interface waited {waited:.1?}");
}

pub(crate) const MEETINGS: usize = 400;

/// Writes [`MEETINGS`] meetings of about an hour in `db`, each with all that comes of one, and one of a whole day: its id,
/// and that of a short one.
pub(crate) fn write_meetings(db: &Db) -> [String; 2] {
    let said = "On garde trois écrans pour l'accueil du port, et une page pour les horaires.";
    let named = |i: usize| format!("2026-12-01_0930_{i}");
    db.tx(|t| {
        let mut meeting = t.prepare(
            "INSERT INTO meetings (id, title, title_source, started_at, ended_at, status) \
             VALUES (?1, ?2, 'user', '2026-12-01T09:30:00+01:00', '2026-12-01T10:30:00+01:00', 'done')",
        )?;
        let mut sentence = t.prepare(
            "INSERT INTO segments (meeting_id, seq, ts, t0, t1, channel, speaker, text) \
             VALUES (?1, ?2, '2026-12-01T09:30:00+01:00', ?3, ?3 + 4.5, 'them', 'Eux-1', ?4)",
        )?;
        let mut line = t.prepare("INSERT INTO notes (meeting_id, ts, text, source) VALUES (?1, ?2, ?3, 'user')")?;
        let mut report = t.prepare("INSERT INTO reports (meeting_id, markdown, generated_at) VALUES (?1, ?2, '2026-12-01T10:31:00+01:00')")?;
        for i in 0..=MEETINGS {
            let id = named(i);
            meeting.execute([&id, &format!("Point Cygne {i}")])?;
            let sentences = if i == MEETINGS { 5_000 } else { 800 };
            for seq in 1..=sentences {
                sentence.execute(rusqlite::params![id, seq, f64::from(seq) * 5.0, format!("{seq} {said}")])?;
            }
            let last = t.last_insert_rowid();
            for n in 0..20 {
                line.execute([&id, &format!("2026-12-01T09:{:02}:00+01:00", 30 + n), &format!("{n} à relire")])?;
            }
            report.execute([&id, &format!("## Résumé\n\n{}", format!("- {said}\n").repeat(60))])?;
            t.execute_batch(&format!(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10) \
                 INSERT INTO actions (meeting_id, owner, text) SELECT '{id}', 'Camille', 'Relire le plan ' || i FROM n; \
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5) \
                 INSERT INTO decisions (meeting_id, text, created_at) SELECT '{id}', 'Garder ' || i || ' écrans', '2026-12-01T10:31:00+01:00' FROM n; \
                 INSERT INTO action_sources (action_id, segment_id) SELECT a.id, {last} - (a.id % 100) FROM actions a WHERE a.meeting_id='{id}'; \
                 INSERT INTO chapters (meeting_id, segment_id, title) VALUES ('{id}', {last} - 200, 'Les horaires');"
            ))?;
        }
        Ok(())
    })
    .unwrap();
    [named(MEETINGS), named(7)]
}

#[test]
#[ignore = "by hand, in release"]
fn hundreds_of_meetings_and_one_of_a_whole_day() {
    let a = Device::first(1);
    let [long, short] = write_meetings(&a);
    let b = Device::joining(2);
    timed("reading what is there", &a, || a.engine.changes(b.id, None, 1).unwrap());
    let (_, waited) = timed("first exchange", &b, || b.read(&a));
    timed("the other way", &b, || a.read(&b));
    timed("nothing new", &b, || b.read(&a));
    line(&a, &short, "Trois écrans");
    timed("a line typed in a meeting", &b, || b.read(&a));
    correct(&a, &long, 40, "On garde quatre écrans.");
    timed("a sentence corrected in a day long one", &b, || b.read(&a));
    for table in ["meetings", "segments", "notes", "reports", "actions", "action_sources", "decisions", "chapters"] {
        assert_eq!(count(&b, table), count(&a, table), "{table}");
    }
    assert!(waited < Duration::from_millis(300), "the interface waited {waited:.1?}");
}
