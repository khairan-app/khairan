//! The note of the day (#1178) is one note for all the user's devices: its name, how two texts of it are put together, and
//! which note keeps a day that two claim. Made-up data only.

use super::mirrors_tests::{Computer, Vault, a_moment_later};
use super::testing::*;
use crate::db::Db;
use crate::db::memos::MemoChange;
use crate::device_sync::exchange::{Remote, Source, pull};
use crate::device_sync::memory::Direct;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{Object, Page, Place, Want};
use std::time::Duration;

const DAY: &str = "2026-12-15";
const TITLE: &str = "Mardi 15 décembre 2026";

fn item(at: &str, text: &str) -> String {
    format!("- **{at}** {text}")
}

/// Adds the line `text`, written at `at`, to the note of `day`.
fn add_on(db: &Db, day: &str, at: &str, text: &str) -> i64 {
    // What is typed after is later.
    std::thread::sleep(Duration::from_millis(3));
    db.add_day_note_line(day, TITLE, &item(at, text)).unwrap().2.id
}

fn add(db: &Db, at: &str, text: &str) -> i64 {
    add_on(db, DAY, at, text)
}

fn of_the_day(db: &Db) -> Option<i64> {
    db.day_note(DAY).unwrap().map(|card| card.id)
}

/// The text of the note of the day.
fn said(db: &Db) -> String {
    text_of(db, of_the_day(db).unwrap()).1
}

fn bodies(db: &Db) -> Vec<String> {
    column(db, "SELECT b.body FROM memo_bodies b JOIN memos m ON m.id = b.memo_id WHERE m.deleted_at IS NULL ORDER BY b.body")
}

/// The days the live notes are the notes of, one for each.
fn days(db: &Db) -> Vec<String> {
    column(db, "SELECT day FROM memos WHERE day IS NOT NULL AND deleted_at IS NULL ORDER BY day")
}

/// Both hold the same, with `text` as their one note of the day.
#[track_caller]
fn hold(a: &Device, b: &Device, text: &str) {
    assert_eq!((said(a), said(b)), (text.to_string(), text.to_string()));
    assert_eq!((bodies(a).len(), bodies(b).len()), (1, 1), "{:?}\n{:?}", bodies(a), bodies(b));
    assert_eq!(a.all(), b.all());
}

fn lines(lines: &[(&str, &str)]) -> String {
    lines.iter().map(|(at, text)| item(at, text)).collect::<Vec<_>>().join("\n")
}

#[test]
fn two_devices_that_begin_the_day_apart_have_one_note() {
    let (a, b) = pair();
    let first = add(&a, "09:10", "Appeler Inès");
    let second = add(&b, "10:00", "Relire le plan");
    assert_eq!(a.uid(Kind::Note, first), b.uid(Kind::Note, second));
    sync(&a, &b);
    hold(&a, &b, &lines(&[("09:10", "Appeler Inès"), ("10:00", "Relire le plan")]));
    assert_eq!((of_the_day(&a), of_the_day(&b)), (Some(first), Some(second)));
}

#[test]
fn lines_added_apart_are_all_there_in_order() {
    let (a, b) = pair();
    add(&a, "09:10", "Appeler Inès");
    sync(&a, &b);
    // The app stamps what is typed a few seconds later, the other devices in reach or not.
    for (d, at, text) in [(&b, "10:00", "Relire le plan"), (&a, "11:00", "Répondre à Thomas"), (&b, "12:00", "Commander\n  des bacs")] {
        add(d, at, text);
        capture(d);
    }
    sync(&a, &b);
    let all = lines(&[("09:10", "Appeler Inès"), ("10:00", "Relire le plan"), ("11:00", "Répondre à Thomas")]);
    hold(&a, &b, &format!("{all}\n- **12:00** Commander\n  des bacs"));
}

#[test]
fn one_writes_freely_while_the_other_adds_a_line() {
    for free_first in [false, true] {
        let (a, b) = pair();
        let n = add(&a, "09:10", "Appeler Inès");
        sync(&a, &b);
        let there = of_the_day(&b).unwrap();
        let free = format!("{}\n\nVu avec le fleuriste.", item("09:10", "Appeler Inès"));
        if free_first {
            write(&a, n, &free);
            capture(&a);
            add(&b, "10:00", "Relire le plan");
        } else {
            add(&b, "10:00", "Relire le plan");
            capture(&b);
            std::thread::sleep(Duration::from_millis(3));
            write(&a, n, &free);
        }
        sync(&a, &b);
        hold(&a, &b, &format!("{free}\n\n{}", item("10:00", "Relire le plan")));
        assert_eq!(of_the_day(&b), Some(there));
    }
}

#[test]
fn two_free_texts_are_both_kept_one_in_a_conflict_copy() {
    let (a, b) = pair();
    let n = add(&a, "09:10", "Appeler Inès");
    sync(&a, &b);
    let there = of_the_day(&b).unwrap();
    write(&a, n, "Du premier");
    capture(&a);
    std::thread::sleep(Duration::from_millis(3));
    write(&b, there, "Du second");
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!((said(&a), said(&b)), ("Du second".into(), "Du second".into()));
    assert_eq!(bodies(&a), ["Du premier", "Du second"]);
    assert_eq!(days(&a), [DAY]);
    assert_eq!(a.all(), b.all());
}

#[test]
fn the_same_line_typed_on_both_is_there_once() {
    let (a, b) = pair();
    add(&a, "09:10", "Appeler Inès");
    add(&b, "09:10", "Appeler Inès");
    sync(&a, &b);
    hold(&a, &b, &item("09:10", "Appeler Inès"));
}

/// The old line does not come back, and no copy is made.
#[test]
fn a_line_corrected_ticked_or_deleted_while_the_other_adds_one_stays_so() {
    let start = [("09:10", "Appeler Inès"), ("09:30", "Relire le plan")];
    for (changed, computer_first) in [
        (lines(&[("09:10", "Appeler Inès"), ("09:30", "Relire le devis")]), true),
        (lines(&[("09:10", "Appeler Inès"), ("09:30", "Relire le devis")]), false),
        (lines(&[("09:10", "[x] Appeler Inès"), ("09:30", "Relire le plan")]), true),
        (lines(&[("09:30", "Relire le plan")]), true),
        (lines(&[("09:10", "Appeler Inès")]), false),
    ] {
        let (a, b) = pair();
        let n = add(&a, start[0].0, start[0].1);
        sync(&a, &b);
        add(&b, start[1].0, start[1].1);
        sync(&a, &b);
        if computer_first {
            write(&a, n, &changed);
            capture(&a);
            add(&b, "11:00", "Commander des bacs");
        } else {
            add(&b, "11:00", "Commander des bacs");
            capture(&b);
            std::thread::sleep(Duration::from_millis(3));
            write(&a, n, &changed);
        }
        sync(&a, &b);
        hold(&a, &b, &format!("{changed}\n{}", item("11:00", "Commander des bacs")));
    }
}

/// Whoever knew only the later of the two texts put together does not pass for knowing the result.
#[test]
fn a_third_device_that_knew_the_later_text_alone_drops_no_line() {
    let (a, b) = pair();
    let c = Device::joining(3);
    sync(&a, &c);
    add(&a, "09:10", "Appeler Inès");
    capture(&a);
    add(&b, "10:00", "Relire le plan");
    c.read(&b);
    // The first puts them together.
    a.read(&b);
    add(&c, "11:00", "Commander des bacs");
    c.read(&a);
    for (x, y) in [(&a, &b), (&b, &c), (&a, &c), (&a, &b)] {
        sync(x, y);
    }
    let all = lines(&[("09:10", "Appeler Inès"), ("10:00", "Relire le plan"), ("11:00", "Commander des bacs")]);
    hold(&a, &b, &all);
    hold(&a, &c, &all);
}

#[test]
fn a_note_of_the_day_thrown_away_or_erased_leaves_its_day_to_the_next() {
    for erased in [false, true] {
        let (a, b) = pair();
        let n = add(&a, "09:10", "Appeler Inès");
        sync(&a, &b);
        let first = a.uid(Kind::Note, n);
        ignore(a.trash_memo(n).unwrap());
        if erased {
            ignore(a.permanently_delete_memo(n).unwrap());
        }
        let again = add(&a, "14:00", "Préparer la réunion");
        assert_ne!(a.uid(Kind::Note, again), first);
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!((said(&a), said(&b)), (item("14:00", "Préparer la réunion"), item("14:00", "Préparer la réunion")));
        assert_eq!((days(&a), days(&b)), (vec![DAY.into()], vec![DAY.into()]));
        assert_eq!(a.all(), b.all());
    }
}

/// Thrown away on one device while the other adds a line, it comes back, and is the note of the day unless another one
/// whose name comes first is.
#[test]
fn one_note_of_two_that_claim_a_day_keeps_it_the_same_everywhere() {
    for first_named_is_here in [true, false] {
        let (a, b) = pair();
        let n = add(&a, "09:10", "Appeler Inès");
        sync(&a, &b);
        let mine = a.uid(Kind::Note, n);
        let uid = if first_named_is_here { "ffffffff-0000-4000-8000-000000000000" } else { "00000000-0000-4000-8000-000000000000" };
        // A note of the day that the second has too, named otherwise, as an older version did.
        let c = Device::joining(3);
        let other = add(&c, "10:00", "Relire le plan");
        run(&c, "UPDATE memos SET uid=?2 WHERE id=?1", &[&other, &uid]);
        sync(&c, &a);
        for _ in 0..2 {
            sync(&a, &b);
        }
        let keeps = if first_named_is_here { mine.clone() } else { uid.to_string() };
        for d in [&a, &b] {
            assert_eq!(column(d, "SELECT uid FROM memos WHERE day IS NOT NULL"), std::slice::from_ref(&keeps));
            assert_eq!(bodies(d).len(), 2);
        }
        assert_eq!(a.all(), b.all());
        // Nothing more is said of it.
        let said = (a.seq(), b.seq());
        sync(&a, &b);
        assert_eq!((a.seq(), b.seq()), said);
        // The one that had the day gone, the other one has it again, everywhere.
        let holder = a.find(Kind::Note, &keeps).unwrap();
        ignore(a.trash_memo(holder).unwrap());
        for _ in 0..2 {
            sync(&a, &b);
        }
        let left = if first_named_is_here { uid.to_string() } else { mine };
        for d in [&a, &b] {
            assert_eq!(column(d, "SELECT uid FROM memos WHERE day IS NOT NULL AND deleted_at IS NULL"), std::slice::from_ref(&left));
        }
        assert_eq!(a.all(), b.all());
    }
}

/// The index allows one live note a day: taking one out of the trash does not break it.
#[test]
fn a_note_restored_while_another_has_its_day_leaves_one_note_of_the_day() {
    let (a, b) = pair();
    let n = add(&a, "09:10", "Appeler Inès");
    sync(&a, &b);
    let there = of_the_day(&b).unwrap();
    ignore(a.trash_memo(n).unwrap());
    sync(&a, &b);
    // Begun again on the second, which keeps the first in its trash; the first reads it.
    add(&b, "14:00", "Préparer la réunion");
    sync(&a, &b);
    ignore(a.restore_memo(n).unwrap());
    sync(&a, &b);
    ignore(b.restore_memo(there).unwrap());
    sync(&a, &b);
    assert_eq!((days(&a), days(&b)), (vec![DAY.into()], vec![DAY.into()]));
    assert_eq!(a.all(), b.all());
}

/// The other one arrived while this one was in the trash, with its day still.
#[test]
fn a_note_taken_out_of_the_trash_after_another_got_its_day_is_an_ordinary_one() {
    let (a, b) = pair();
    let n = add(&a, "09:10", "Appeler Inès");
    ignore(a.trash_memo(n).unwrap());
    let other = add(&b, "10:00", "Relire le plan");
    // Named otherwise, as an older version did.
    run(&b, "UPDATE memos SET uid='0b9d7c1a-52e6-4a0c-9f2b-6d5c1e7a8f30' WHERE id=?1", &[&other]);
    sync(&a, &b);
    ignore(a.restore_memo(n).unwrap());
    assert_eq!((days(&a), said(&a)), (vec![DAY.into()], item("10:00", "Relire le plan")));
    sync(&a, &b);
    assert_eq!((days(&b), bodies(&b).len()), (vec![DAY.into()], 2));
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_confidential_note_of_the_day_keeps_what_each_device_has() {
    let (a, b) = pair();
    let n = add(&a, "09:10", "Appeler Inès");
    sync(&a, &b);
    let there = of_the_day(&b).unwrap();
    lock(&a, n, true);
    sync(&a, &b);
    assert!(is_secret(&b, there));
    add(&a, "10:00", "Secret du premier");
    add(&b, "11:00", "Secret du second");
    sync(&a, &b);
    assert!(said(&a).contains("Secret du premier") && !said(&a).contains("second"));
    assert!(said(&b).contains("Secret du second") && !said(&b).contains("premier"));
    assert_eq!((bodies(&a).len(), bodies(&b).len()), (1, 1));
}

/// Two computers that already have notes of the same days when the sync is turned on.
#[test]
fn computers_linked_later_have_one_note_a_day() {
    let (one, two) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    add(&one, "09:10", "Appeler Inès");
    add(&two, "10:00", "Relire le plan");
    add_on(&one, "2026-12-14", "09:00", "Lundi");
    add_on(&two, "2026-12-14", "09:00", "Lundi");
    let a = Device::of(one, 1, false);
    let b = Device::of(two, 2, true);
    sync(&a, &b);
    sync(&a, &b);
    let both = lines(&[("09:10", "Appeler Inès"), ("10:00", "Relire le plan")]);
    for d in [&a, &b] {
        assert_eq!(days(d), ["2026-12-14", DAY]);
        assert_eq!(said(d), both);
        assert_eq!(bodies(d).len(), 2);
    }
    assert_eq!(a.all(), b.all());
}

/// A computer set up by copying the database of another one.
#[test]
fn a_database_copied_to_another_computer_has_the_same_note_of_the_day() {
    let dir = tempfile::tempdir().unwrap();
    let first = Db::open(&dir.path().join("1.db")).unwrap();
    add(&first, "09:10", "Appeler Inès");
    first.backup_to(&dir.path().join("2.db")).unwrap();
    let second = Db::open(&dir.path().join("2.db")).unwrap();
    add(&first, "10:00", "Relire le plan");
    add(&second, "11:00", "Commander des bacs");
    let a = Device::of(first, 1, false);
    let b = Device::of(second, 2, true);
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!(days(&a), [DAY]);
    hold(&a, &b, &lines(&[("09:10", "Appeler Inès"), ("10:00", "Relire le plan"), ("11:00", "Commander des bacs")]));
}

#[test]
fn a_database_put_back_and_linked_again_keeps_one_note_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::first(1);
    let b = Device::of(Db::open(&dir.path().join("2.db")).unwrap(), 2, true);
    add(&a, "09:10", "Appeler Inès");
    sync(&a, &b);
    b.backup_to(&dir.path().join("older.db")).unwrap();
    add(&b, "10:00", "Relire le plan");
    sync(&a, &b);
    drop(b);
    let b = Device::on(Db::open(&dir.path().join("older.db")).unwrap());
    add(&b, "11:00", "Commander des bacs");
    sync(&a, &b);
    sync(&a, &b);
    let all = lines(&[("09:10", "Appeler Inès"), ("10:00", "Relire le plan"), ("11:00", "Commander des bacs")]);
    hold(&a, &b, &all);
    // Turned off, then on again.
    b.stop_device_sync().unwrap();
    add(&b, "12:00", "Payer le stand");
    let older: Db = (*b).clone();
    drop(b);
    let b = Device::of(older, 2, true);
    sync(&a, &b);
    sync(&a, &b);
    hold(&a, &b, &format!("{all}\n{}", item("12:00", "Payer le stand")));
}

/// The sync was off, or the app closed, when the line of the morning was written: it is stamped after the one of the other
/// device.
#[test]
fn a_line_stamped_late_takes_the_place_of_its_time() {
    let (a, b) = pair();
    add(&b, "10:00", "Relire le plan");
    capture(&b);
    add(&a, "09:10", "Appeler Inès");
    sync(&a, &b);
    let both = [("09:10", "Appeler Inès"), ("10:00", "Relire le plan")];
    hold(&a, &b, &lines(&both));
    // And what is added then is known as such.
    add(&a, "11:00", "Commander des bacs");
    capture(&a);
    add(&b, "10:30", "Payer le stand");
    sync(&a, &b);
    hold(&a, &b, &lines(&[both[0], both[1], ("10:30", "Payer le stand"), ("11:00", "Commander des bacs")]));
}

#[test]
fn two_languages_make_one_note() {
    let (a, b) = pair();
    add(&a, "09:10", "Appeler Inès");
    ignore(b.add_day_note_line(DAY, "Tuesday 15 December 2026", &item("10:00", "Read the plan")).unwrap());
    sync(&a, &b);
    hold(&a, &b, &lines(&[("09:10", "Appeler Inès"), ("10:00", "Read the plan")]));
}

/// `memos.uid` is written in the files of a linked folder, which several people may share: their own notes of one day are
/// not one note.
#[test]
fn the_notes_of_one_day_of_two_groups_have_two_names() {
    let name = |group: &str| {
        let db = Db::open_in_memory().unwrap();
        let n = add(&db, "09:10", "Appeler Inès");
        let new = super::NewSync {
            group,
            device: device(1),
            key: &"1".repeat(64),
            name: "Ordinateur",
            joining: false,
            host: None,
            host_file: None,
        };
        db.start_device_sync(new).unwrap();
        column(&db, &format!("SELECT uid FROM memos WHERE id={n}"))
    };
    assert_eq!(name(GROUP), name(GROUP));
    assert_ne!(name(GROUP), name("ffeeddccbbaa99887766554433221100"));
}

/// A device of the version before this one, which neither says the day of a note nor what its text ends with.
struct Older<'a>(Direct<'a>);

impl Remote for Older<'_> {
    fn changes(&mut self, since: Option<&Place>) -> anyhow::Result<Page> {
        let mut page = self.0.changes(since)?;
        page.objects.iter_mut().for_each(|o| ignore(o.f.remove("day")));
        Ok(page)
    }

    fn values(&mut self, wants: &[Want]) -> anyhow::Result<Vec<Object>> {
        let mut objects = self.0.values(wants)?;
        for o in &mut objects {
            o.f.remove("day");
            o.f.values_mut().for_each(|f| f.a = None);
        }
        Ok(objects)
    }

    fn file(&mut self, sha256: &str) -> anyhow::Result<Option<Vec<u8>>> {
        self.0.file(sha256)
    }
}

#[test]
fn a_note_of_the_day_exchanged_by_the_version_before_is_one_once_both_are_updated() {
    let dir = tempfile::tempdir().unwrap();
    let paths = [dir.path().join("1.db"), dir.path().join("2.db")];
    let a = Device::of(Db::open(&paths[0]).unwrap(), 1, false);
    let b = Device::of(Db::open(&paths[1]).unwrap(), 2, true);
    let n = add(&a, "09:10", "Appeler Inès");
    // As it named a note made then.
    run(&a, "UPDATE memos SET uid='0b9d7c1a-52e6-4a0c-9f2b-6d5c1e7a8f30' WHERE id=?1", &[&n]);
    for _ in 0..2 {
        pull(&b.engine, Source::Direct(a.id), &mut Older(Direct(&a.engine, b.id)), &mut |_| {}).unwrap();
        pull(&a.engine, Source::Direct(b.id), &mut Older(Direct(&b.engine, a.id)), &mut |_| {}).unwrap();
    }
    assert_eq!((bodies(&b).len(), of_the_day(&b)), (1, None));
    run(&a, "UPDATE sync_objects SET state = json_remove(state, '$.f.day', '$.f.body.a') WHERE kind='note'", &[]);
    // Each has begun a note of its own meanwhile, on another day for the first.
    add(&b, "10:00", "Relire le plan");
    for d in [&a, &b] {
        run(d, "UPDATE sync_state SET level = 5", &[]);
    }
    drop((a, b));
    let [a, b] = paths.map(|path| Device::on(Db::open(&path).unwrap()));
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!((days(&a), days(&b)), (vec![DAY.into()], vec![DAY.into()]));
    assert_eq!((bodies(&a).len(), bodies(&b).len()), (2, 2));
    assert_eq!(said(&a), said(&b));
    assert_eq!(a.all(), b.all());
}

/// A note of the day under a lock here, and one of the same day that another device begins: each keeps its own.
#[test]
fn a_lock_on_one_side_takes_nothing_from_the_other() {
    let (a, b) = pair();
    let n = add(&a, "09:10", "Secret");
    lock(&a, n, true);
    add(&b, "10:00", "Relire le plan");
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!((days(&a), days(&b)), (vec![DAY.into()], vec![DAY.into()]));
    assert!(!bodies(&b).concat().contains("Secret"));
    assert!(bodies(&a).concat().contains("Secret"));
    let changed = MemoChange { title: Some("Rien"), ..Default::default() };
    ignore(a.update_memo(n, &changed).unwrap());
    sync(&a, &b);
    assert!(!column(&b, "SELECT title FROM memos").contains(&"Rien".to_string()));
}

const FIRST: &str = "00000000-0000-4000-8000-000000000000";
const LAST: &str = "ffffffff-0000-4000-8000-000000000000";

/// The uid of the note each device has as its note of the day.
fn holder(d: &Device) -> Vec<String> {
    column(d, "SELECT uid FROM memos WHERE day IS NOT NULL AND deleted_at IS NULL")
}

/// `a` has a confidential note of the day that it never told of, whose name comes second; `b` a public one. With the row
/// of the first.
fn one_confidential_one_public() -> (Device, Device, i64) {
    let (a, b) = pair();
    let n = add(&a, "09:10", "Secret");
    run(&a, "UPDATE memos SET uid=?2 WHERE id=?1", &[&n, &LAST]);
    lock(&a, n, true);
    let other = add(&b, "10:00", "Relire le plan");
    run(&b, "UPDATE memos SET uid=?2 WHERE id=?1", &[&other, &FIRST]);
    sync(&a, &b);
    (a, b, n)
}

/// What is typed next stays in it, and nobody hears that there is one.
#[test]
fn a_confidential_note_of_the_day_keeps_its_day_whatever_the_names() {
    let (a, b, n) = one_confidential_one_public();
    assert_eq!((of_the_day(&a), holder(&b)), (Some(n), vec![FIRST.into()]));
    // What it gives of the public one is as the other has it: its day too.
    let told = |d: &Device| d.all().get(&format!("note {FIRST} day")).cloned();
    assert_eq!((told(&a), told(&b)), (Some(DAY.into()), Some(DAY.into())));
    assert!(a.all().keys().all(|path| !path.contains(LAST)), "{:?}", a.all());
    let seq = (a.seq(), b.seq());
    sync(&a, &b);
    assert_eq!((a.seq(), b.seq()), seq);
    add(&a, "11:00", "La suite du secret");
    sync(&a, &b);
    assert!(!bodies(&b).concat().contains("secret"));
}

#[test]
fn a_note_in_a_confidential_project_keeps_its_day_too() {
    let (a, b) = pair();
    let brindille = project(&a, "Brindille", "");
    let n = add(&a, "09:10", "Secret");
    run(&a, "UPDATE memos SET uid=?2, project_id=?3 WHERE id=?1", &[&n, &LAST, &brindille]);
    lock_project(&a, brindille, true);
    let other = add(&b, "10:00", "Relire le plan");
    run(&b, "UPDATE memos SET uid=?2 WHERE id=?1", &[&other, &FIRST]);
    sync(&a, &b);
    assert_eq!((of_the_day(&a), holder(&b)), (Some(n), vec![FIRST.into()]));
    // The project made public, then confidential again, with nothing received.
    lock_project(&a, brindille, false);
    lock(&a, n, false);
    capture(&a);
    assert_eq!(holder(&a), [FIRST]);
    lock_project(&a, brindille, true);
    capture(&a);
    assert_eq!(of_the_day(&a), Some(n));
}

/// The choice is made again when the user changes something here, with nothing received.
#[test]
fn the_day_is_given_again_when_the_notes_change_here() {
    let (a, b, n) = one_confidential_one_public();
    let public = vec![FIRST.to_string()];
    let secret = vec![LAST.to_string()];
    // Thrown away, then taken out of the trash.
    ignore(a.trash_memo(n).unwrap());
    capture(&a);
    assert_eq!(holder(&a), public);
    ignore(a.restore_memo(n).unwrap());
    capture(&a);
    assert_eq!(holder(&a), secret);
    // Public again: the name that comes first has the day, everywhere.
    lock(&a, n, false);
    capture(&a);
    assert_eq!(holder(&a), public);
    // And confidential again.
    lock(&a, n, true);
    capture(&a);
    assert_eq!(holder(&a), secret);
    // Deleted for good.
    ignore(a.trash_memo(n).unwrap());
    ignore(a.permanently_delete_memo(n).unwrap());
    capture(&a);
    assert_eq!(holder(&a), public);
    sync(&a, &b);
    assert_eq!(holder(&b), public);
}

#[test]
fn once_it_is_public_again_every_device_shows_the_same_note_of_the_day() {
    let (a, b, n) = one_confidential_one_public();
    lock(&a, n, false);
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!((holder(&a), holder(&b)), (vec![FIRST.into()], vec![FIRST.into()]));
    assert_eq!(a.all(), b.all());
}

/// A note that the other device had when it was locked is confidential there too, and keeps the day there.
#[test]
fn a_note_locked_on_one_device_keeps_its_day_on_the_others_that_had_it() {
    let (a, b) = pair();
    let n = add(&a, "09:10", "Appeler Inès");
    run(&a, "UPDATE memos SET uid=?2 WHERE id=?1", &[&n, &LAST]);
    sync(&a, &b);
    let there = of_the_day(&b).unwrap();
    lock(&a, n, true);
    sync(&a, &b);
    assert!(is_secret(&b, there));
    // A public one of the same day, named first, as a third device made it.
    let c = Device::joining(3);
    let other = add(&c, "10:00", "Relire le plan");
    run(&c, "UPDATE memos SET uid=?2 WHERE id=?1", &[&other, &FIRST]);
    sync(&c, &b);
    sync(&c, &a);
    assert_eq!((holder(&a), holder(&b), holder(&c)), (vec![LAST.into()], vec![LAST.into()], vec![FIRST.into()]));
}

/// A linked folder sees an ordinary note: once the two texts are put together, its file says both lines, and nothing
/// comes back from it as a conflict.
#[test]
fn a_note_of_the_day_put_together_writes_its_file_once() {
    let (a, b) = (Computer::first(1), Computer::joining(2));
    sync(&a, &b);
    let vault = Vault::new();
    // A folder takes the notes of a project.
    let there = project(&a, "Cygne", "");
    let n = add(&a, "09:10", "Appeler Inès");
    ignore(a.update_memo(n, &MemoChange { project_id: Some(Some(there)), ..Default::default() }).unwrap());
    sync(&a, &b);
    let link = a.links(&vault, there, 1);
    a.pass(link);
    assert_eq!(vault.files(), [format!("{TITLE}.md")]);
    add(&b, "10:00", "Relire le plan");
    a_moment_later();
    sync(&a, &b);
    let both = lines(&[("09:10", "Appeler Inès"), ("10:00", "Relire le plan")]);
    assert_eq!(said(&a), both);
    a.pass(link);
    let written = vault.holds();
    assert_eq!(vault.files(), [format!("{TITLE}.md")]);
    assert!(written[&format!("{TITLE}.md")].0.contains(&both), "{written:?}");
    for _ in 0..2 {
        a.pass(link);
        sync(&a, &b);
    }
    assert!(vault.holds() == written, "not written again");
    hold(&a, &b, &both);
}
