//! A database put back to an older copy of itself: a backup, or the file as it was.

use super::meeting_testing::*;
use super::objects::Mode;
use super::testing::*;
use crate::db::Db;
use crate::device_sync::exchange::{Engine, Source};
use crate::device_sync::state::Kind;
use crate::model::CheckStatus;
use std::time::Duration;
use tempfile::TempDir;

fn open(dir: &TempDir, name: &str) -> Db {
    Db::open(&dir.path().join(name)).unwrap()
}

/// The backup of the night.
pub(super) fn back_up(d: &Device, dir: &TempDir) {
    d.backup_to(&dir.path().join("older.db")).unwrap();
}

/// The backup takes the place of the database.
pub(super) fn put_back(d: Device, dir: &TempDir) -> Device {
    drop(d);
    Device::on(open(dir, "older.db"))
}

/// A note on two devices, and what it is on each. The database of the second is in `dir`.
fn a_note_on_two(dir: &TempDir) -> (Device, Device, i64, i64) {
    let a = Device::first(1);
    let n = note(&a, "Budget", "Un");
    let b = Device::of(open(dir, "2.db"), 2, true);
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    (a, b, n, there)
}

fn bodies(db: &Db) -> Vec<String> {
    column(db, "SELECT body FROM memo_bodies ORDER BY body")
}

fn mode(d: &Device) -> Mode {
    d.device_sync_state().unwrap().unwrap().mode
}

#[test]
fn what_was_written_after_a_backup_stays_once_it_is_put_back() {
    for (taken_in, reads_first) in [(false, false), (false, true), (true, false), (true, true)] {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, _, there) = a_note_on_two(&dir);
        // On Monday, away from the other one.
        write(&b, there, "Lundi : une ligne");
        if taken_in {
            capture(&b);
        }
        back_up(&b, &dir);
        sync(&a, &b);
        write(&b, there, "Mardi : trois pages");
        sync(&a, &b);
        assert_eq!(bodies(&a), ["Mardi : trois pages"]);
        // Nothing is typed on the copy.
        let b = put_back(b, &dir);
        assert_eq!(mode(&b), Mode::Restored);
        if reads_first {
            b.read(&a);
        }
        sync(&a, &b);
        assert_eq!((bodies(&a), bodies(&b)), (vec!["Mardi : trois pages".into()], vec!["Mardi : trois pages".into()]));
        assert_eq!(a.all(), b.all());
    }
}

/// It may be what the backup was put back for.
#[test]
fn the_text_of_a_backup_is_in_the_history_of_the_note_once_a_later_one_replaces_it() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, n, there) = a_note_on_two(&dir);
    // A text was replaced a moment ago: the next one would not be kept for a while.
    write(&a, n, "Dimanche : rien");
    sync(&a, &b);
    write(&b, there, "Lundi : une ligne");
    sync(&a, &b);
    back_up(&b, &dir);
    write(&b, there, "Mardi : trois pages");
    sync(&a, &b);
    let b = put_back(b, &dir);
    sync(&a, &b);
    assert_eq!(bodies(&b), ["Mardi : trois pages"]);
    let earlier: Vec<String> = b.memo_versions(there).unwrap().iter().map(|v| b.memo_version(there, v.id).unwrap().body).collect();
    assert_eq!(earlier, ["Lundi : une ligne", "Un"]);
}

#[test]
fn what_had_just_been_made_when_a_backup_was_taken_is_the_same_thing_once_it_is_put_back() {
    for reads_first in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, ..) = a_note_on_two(&dir);
        let p = project(&b, "Cygne", "Un");
        let f = b.create_memo_folder("Ateliers", None, Some(p)).unwrap();
        let plan = note_in(&b, "Plan", "Une ligne", Some(p), Some(f));
        note(&b, "Ordre du jour", &format!("[le plan](steno:note/{plan})"));
        back_up(&b, &dir);
        sync(&a, &b);
        write(&b, plan, "Deux lignes");
        sync(&a, &b);
        let told = a.all();
        let b = put_back(b, &dir);
        if reads_first {
            b.read(&a);
        }
        sync(&a, &b);
        assert_eq!((titles(&a).len(), count(&a, "projects"), count(&a, "memo_folders")), (3, 1, 1));
        assert_eq!((a.all(), b.all()), (told.clone(), told));
    }
}

#[test]
fn the_context_of_a_project_written_after_a_backup_stays_too() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (Device::first(1), Device::of(open(&dir, "2.db"), 2, true));
    let p = project(&b, "Cygne", "Un");
    sync(&a, &b);
    let say = |d: &Db, text: &str| d.update_project(p, "Cygne", Some(text), None, None).unwrap();
    say(&b, "Lundi : une ligne");
    back_up(&b, &dir);
    sync(&a, &b);
    say(&b, "Mardi : trois pages");
    sync(&a, &b);
    let b = put_back(b, &dir);
    sync(&a, &b);
    let all = "SELECT context FROM projects UNION ALL SELECT text FROM project_files";
    assert_eq!((column(&a, all), column(&b, all)), (vec!["Mardi : trois pages".into()], vec!["Mardi : trois pages".into()]));
}

#[test]
fn projects_merged_after_a_backup_stay_so_with_what_both_held() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (Device::first(1), Device::of(open(&dir, "2.db"), 2, true));
    sync(&a, &b);
    let (p, q) = (project(&b, "Cygne", "Trois pages de contexte"), project(&b, "Brindille", "Un"));
    sync(&a, &b);
    b.update_project(q, "Brindille", Some("Lundi : une ligne"), None, None).unwrap();
    back_up(&b, &dir);
    sync(&a, &b);
    ignore(b.merge_projects(p, q).unwrap());
    sync(&a, &b);
    let all = "SELECT context FROM projects UNION ALL SELECT text FROM project_files ORDER BY 1";
    let merged = column(&a, all);
    assert!(merged.concat().contains("Trois pages"), "{merged:?}");
    let b = put_back(b, &dir);
    sync(&a, &b);
    // The one that went with the merge is there again: the user is asked before it goes.
    assert_eq!(b.sync_held().unwrap().map(|held| held.projects), Some(1));
    b.sync_answer(true, "fr", &mut |_| {}).unwrap();
    sync(&a, &b);
    assert_eq!((column(&a, all), column(&b, all)), (merged.clone(), merged));
}

#[test]
fn a_text_typed_on_an_older_copy_does_not_stand_for_what_was_written_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, _, there) = a_note_on_two(&dir);
    back_up(&b, &dir);
    write(&b, there, "Une longue page, le mardi");
    sync(&a, &b);
    let b = put_back(b, &dir);
    write(&b, there, "Un mot, sur la copie");
    sync(&a, &b);
    // Neither knew the other: the note, and a copy next to it.
    for d in [&a, &b] {
        assert_eq!(bodies(d), ["Un mot, sur la copie", "Une longue page, le mardi"]);
    }
    assert_eq!(a.all(), b.all());
}

/// What was typed under a lock never left: another computer knows of it only because this one told it that it
/// had kept it aside, in a note the older copy does not have.
#[test]
fn a_text_typed_under_a_lock_before_a_backup_is_kept_aside_again() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, n, there) = a_note_on_two(&dir);
    let c = Device::joining(3);
    sync(&a, &c);
    lock(&b, there, true);
    write(&b, there, "Sous le verrou");
    sync(&a, &b);
    back_up(&b, &dir);
    lock(&a, n, false);
    write(&a, n, "Deux");
    sync(&a, &b);
    assert_eq!((bodies(&a), bodies(&b)), (vec!["Deux".into()], vec!["Deux".into(), "Sous le verrou".into()]));
    c.read(&b);
    write(&c, c.same(&a, Kind::Note, n), "Deux, puis trois");
    let b = put_back(b, &dir);
    sync(&c, &b);
    assert_eq!((bodies(&c), bodies(&b)), (vec!["Deux, puis trois".into()], vec!["Deux, puis trois".into(), "Sous le verrou".into()]));
    assert_eq!(
        column(&b, "SELECT b.body FROM memo_bodies b JOIN memos m ON m.id = b.memo_id WHERE m.confidential = 1"),
        ["Sous le verrou"]
    );
}

/// The same, typed just before the lock.
#[test]
fn a_text_nobody_had_read_when_its_note_was_locked_is_kept_aside_again_too() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, n, there) = a_note_on_two(&dir);
    write(&b, there, "Juste avant le verrou");
    capture(&b);
    lock(&b, there, true);
    back_up(&b, &dir);
    write(&a, n, "Deux");
    sync(&a, &b);
    lock(&b, there, false);
    write(&b, there, "Deux, puis trois");
    sync(&a, &b);
    assert_eq!(bodies(&a), ["Deux, puis trois"]);
    let b = put_back(b, &dir);
    sync(&a, &b);
    assert_eq!(
        (bodies(&a), bodies(&b)),
        (vec!["Deux, puis trois".into()], vec!["Deux, puis trois".into(), "Juste avant le verrou".into()])
    );
}

#[test]
fn a_note_taken_out_of_the_trash_after_a_backup_stays_out_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, _, there) = a_note_on_two(&dir);
    ignore(b.trash_memo(there).unwrap());
    back_up(&b, &dir);
    sync(&a, &b);
    ignore(b.restore_memo(there).unwrap());
    sync(&a, &b);
    let b = put_back(b, &dir);
    sync(&a, &b);
    assert_eq!((titles(&a), titles(&b)), (vec!["Budget".into()], vec!["Budget".into()]));
}

/// Three devices, the second and the third meeting only the first. Its database is put back, and it meets
/// first the one that had read the least of it.
#[test]
fn an_older_copy_is_told_again_whole_whoever_it_meets_first() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::of(open(&dir, "1.db"), 1, false);
    let (b, c) = (Device::joining(2), Device::joining(3));
    sync(&a, &b);
    sync(&a, &c);
    back_up(&a, &dir);
    (0..5).for_each(|i| ignore(note(&a, &format!("Du premier {i}"), "Une ligne")));
    sync(&a, &b);
    (0..10).for_each(|i| ignore(note(&c, &format!("Du troisième {i}"), "Une ligne")));
    let a = put_back(a, &dir);
    sync(&a, &c);
    for _ in 0..2 {
        sync(&a, &b);
        sync(&a, &c);
    }
    assert_eq!(titles(&a).len(), 15);
    assert_eq!((titles(&b), titles(&c)), (titles(&a), titles(&a)));
}

#[test]
fn a_database_opened_again_or_moved_is_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, _, there) = a_note_on_two(&dir);
    let state = |d: &Device| texts(d, "SELECT epoch || mode || writer FROM sync_state");
    let before = state(&b);
    back_up(&b, &dir);
    drop(b);
    assert_eq!(state(&Device::on(open(&dir, "2.db"))), before);
    std::fs::rename(dir.path().join("2.db"), dir.path().join("moved.db")).unwrap();
    let b = Device::on(open(&dir, "moved.db"));
    assert_eq!(state(&b), before);
    write(&b, there, "Deux");
    sync(&a, &b);
    assert_eq!((bodies(&a), mode(&b)), (vec!["Deux".into()], Mode::Steady));
    // Its backup is one, once: from then on it is this device's database.
    let b = put_back(b, &dir);
    let after = state(&b);
    assert_ne!(after, before);
    drop(b);
    assert_eq!(state(&Device::on(open(&dir, "older.db"))), after);
}

/// The bytes of an older copy, made by something else than Khairan, written over those of the database: its
/// file is the same one.
#[test]
fn a_copy_nothing_marked_is_known_by_what_the_others_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("2.db");
    let (a, b, _, there) = a_note_on_two(&dir);
    write(&b, there, "Lundi : une ligne");
    drop(b);
    let older = std::fs::read(&path).unwrap();
    let b = Device::on(Db::open(&path).unwrap());
    sync(&a, &b);
    write(&b, there, "Mardi : trois pages");
    sync(&a, &b);
    drop(b);
    std::fs::write(&path, older).unwrap();
    let b = Device::on(Db::open(&path).unwrap());
    assert_eq!(mode(&b), Mode::Steady);
    b.engine.met(a.id, a.engine.read_so_far(Source::Direct(b.id)).unwrap().as_ref()).unwrap();
    assert_eq!(mode(&b), Mode::Restored);
    sync(&a, &b);
    // What waited to be told may have been written on the copy as well as before it: it is kept aside.
    for d in [&a, &b] {
        assert_eq!(bodies(d), ["Lundi : une ligne", "Mardi : trois pages"]);
        assert_eq!(count(d, "memos"), 2);
    }
    assert_eq!(a.all(), b.all());
}

/// The same, and the first device it meets never read it: nothing says that it is an older copy.
#[test]
fn what_had_just_been_made_is_the_same_thing_on_a_copy_that_nothing_tells_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("2.db");
    let (a, b, ..) = a_note_on_two(&dir);
    let c = Device::joining(3);
    sync(&a, &c);
    let p = project(&b, "Cygne", "Un");
    let f = b.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    let plan = note_in(&b, "Plan", "Une ligne", Some(p), Some(f));
    note(&b, "Ordre du jour", &format!("[le plan](steno:note/{plan})"));
    drop(b);
    let older = std::fs::read(&path).unwrap();
    let b = Device::on(Db::open(&path).unwrap());
    sync(&a, &b);
    sync(&a, &c);
    let told = c.all();
    drop(b);
    std::fs::write(&path, older).unwrap();
    let b = Device::on(Db::open(&path).unwrap());
    b.read(&c);
    assert_eq!(mode(&b), Mode::Steady);
    sync(&b, &c);
    assert_eq!((titles(&b).len(), count(&b, "projects"), count(&b, "memo_folders")), (3, 1, 1));
    assert_eq!((b.all(), c.all()), (told.clone(), told));
}

/// Of what was made a moment before a backup, only what is written once it is put back is new: the rest does not
/// replace what the other devices wrote since.
#[test]
fn what_is_added_to_an_older_copy_leaves_what_the_others_changed_in_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, ..) = a_note_on_two(&dir);
    let plan = note(&b, "Plan", "Une ligne");
    let id = meeting(&b, "Point", &["Bonjour.", "On livre mardi."]);
    summarize(&b, &id, "# Point", &["Livrer mardi"], &["Camille: Relire"]);
    back_up(&b, &dir);
    sync(&a, &b);
    let (n, there) = (a.same(&b, Kind::Note, plan), a.meeting_of(&b, &id));
    run(&a, "UPDATE memos SET title='Plan Cygne' WHERE id=?1", &[&n]);
    a.rename_meeting(&there, "Point Cygne").unwrap();
    a.update_decision(decision(&a, &there, "Livrer mardi"), "Livrer jeudi").unwrap();
    a.set_action_status(action(&a, &there, "Relire"), "done").unwrap();
    sync(&a, &b);
    let b = put_back(b, &dir);
    write(&b, plan, "Deux lignes");
    line(&b, &id, "Rappeler Camille");
    sync(&a, &b);
    for (d, id) in [(&a, &there), (&b, &id)] {
        assert_eq!(
            column(d, "SELECT title || ': ' || body FROM memos JOIN memo_bodies ON memo_id=id ORDER BY 1"),
            ["Budget: Un", "Plan Cygne: Deux lignes"]
        );
        assert_eq!(d.get_meeting(id).unwrap().unwrap().title.as_deref(), Some("Point Cygne"));
        assert_eq!((decisions(d, id), actions(d, id)), (vec!["Livrer jeudi".into()], vec!["*Camille: Relire".into()]));
        assert_eq!(lines(d, id), ["Rappeler Camille"]);
    }
    assert_eq!(a.all(), b.all());
}

/// Before the summary was told, a note its agent had read was thrown away elsewhere: only what is left of it was told. The
/// backup says it whole, and as old.
#[test]
fn what_is_left_of_a_summary_replaces_the_whole_one_of_a_backup() {
    for case in 0..8 {
        let [is_new, reads_first, keeps] = [1, 2, 4].map(|bit| case & bit != 0);
        let dir = tempfile::tempdir().unwrap();
        let (a, b, there, _) = a_note_on_two(&dir);
        let id = meeting(&b, "Point", &["Bonjour."]);
        if !is_new {
            summarize(&b, &id, "# Premier point", &[], &[]);
            sync(&a, &b);
            later();
        }
        summarize(&b, &id, "# Point\n\nLe point.\n", &[], &[]);
        let markdown = format!("# Point\n\nLe point.\n\n## {}\n\nVu dans une note.\n", crate::correlate::SECTION);
        let scope = crate::core::RunScope { notes_rev: Some(b.notes_rev().unwrap()), ..Default::default() };
        ignore(b.save_correlation(&id, &scope, &markdown, ("claude", None), &[]).unwrap());
        back_up(&b, &dir);
        ignore(a.trash_memo(there).unwrap());
        b.read(&a);
        a.read(&b);
        let b = put_back(b, &dir);
        if reads_first {
            b.read(&a);
        }
        sync(&a, &b);
        // The user is asked about the note first.
        b.sync_answer(!keeps, "fr", &mut |_| {}).unwrap();
        sync(&a, &b);
        assert_eq!((open_titles(&a).len(), open_titles(&b).len()), if keeps { (1, 1) } else { (0, 0) });
        let told = [&a, &b].map(|d| d.all().remove(&format!("meeting {} summary", b.name(&id))).unwrap()["markdown"].clone());
        assert_eq!(told, ["# Point\n\nLe point."; 2], "{is_new} {reads_first} {keeps}");
        assert_eq!(a.all(), b.all());
    }
}

/// What was there before the sync was turned on is read little by little, not as the database opens: there may be a lot.
#[test]
fn an_older_copy_reads_at_once_only_what_was_written_since_the_sync_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let db = open(&dir, "1.db");
    let before = note(&db, "Budget", "Un");
    let a = Device::of(db, 1, false);
    note(&a, "Plan", "Une ligne");
    back_up(&a, &dir);
    let a = put_back(a, &dir);
    assert_eq!(mode(&a), Mode::Restored);
    assert_eq!(dirty(&a).iter().filter(|marked| marked.starts_with("note ")).collect::<Vec<_>>(), [&format!("note {before}")]);
}

/// The backup was taken while the computer read the group for the first time: what it had is not told from it yet.
#[test]
fn a_project_called_as_one_of_the_group_is_that_one_on_an_older_copy_too() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (Device::first(1), Device::of(open(&dir, "2.db"), 2, true));
    for d in [&a, &b] {
        project(d, "Cygne", "Le site du port");
    }
    back_up(&b, &dir);
    let b = put_back(b, &dir);
    sync(&a, &b);
    assert_eq!((count(&a, "projects"), count(&b, "projects")), (1, 1));
    assert_eq!(a.all(), b.all());
}

/// The backup was taken while the user went on with a meeting that the others have.
#[test]
fn nobody_hears_of_what_was_being_said_during_a_backup_before_the_meeting_ends() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, ..) = a_note_on_two(&dir);
    let id = meeting(&b, "Point", &["Bonjour."]);
    sync(&a, &b);
    listen_again(&b, &id);
    say(&b, &id, "Zoé arrive.");
    back_up(&b, &dir);
    let (b, c) = (put_back(b, &dir), Device::joining(3));
    let said = |d: &Db| column(d, "SELECT text FROM segments ORDER BY seq");
    a.read(&b);
    c.read(&b);
    assert_eq!((said(&a), said(&c)), (vec!["Bonjour.".into()], vec![]));
    b.end_meeting(&id, END).unwrap();
    b.set_meeting_status(&id, "done").unwrap();
    sync(&a, &b);
    sync(&b, &c);
    for d in [&a, &b, &c] {
        assert_eq!(said(d), ["Bonjour.", "Zoé arrive."]);
    }
}

/// The same, and the meeting had just been called something else: that is as old as the backup, not as the end of the meeting on
/// the copy. What the user gave since stays, whether the copy hears of it before that end or after it.
#[test]
fn what_was_given_to_a_meeting_before_a_backup_does_not_replace_what_was_given_after_it() {
    for hears_first in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, ..) = a_note_on_two(&dir);
        let id = meeting(&b, "Point", &["Bonjour."]);
        sync(&a, &b);
        let finish = |d: &Db| {
            d.end_meeting(&id, END).unwrap();
            d.set_meeting_status(&id, "done").unwrap();
        };
        b.rename_meeting(&id, "Point Cygne").unwrap();
        listen_again(&b, &id);
        back_up(&b, &dir);
        std::thread::sleep(Duration::from_millis(3));
        b.rename_meeting(&id, "Point Hublot").unwrap();
        finish(&b);
        sync(&a, &b);
        let b = put_back(b, &dir);
        if hears_first {
            sync(&a, &b);
        }
        say(&b, &id, "Zoé arrive.");
        finish(&b);
        sync(&a, &b);
        for (d, id) in [(&a, a.meeting_of(&b, &id)), (&b, id.clone())] {
            let m = d.get_meeting(&id).unwrap().unwrap();
            assert_eq!(m.title.as_deref(), Some("Point Hublot"), "on {}, that hears first: {hears_first}", d.id);
            assert_eq!(transcript(d, &id), ["1 Bonjour.", "2 Zoé arrive."]);
        }
        assert_eq!(a.all(), b.all());
    }
}

/// The other computer heard of the meeting while it was listened to again, and cannot show it yet: it alone knows what
/// was summarized since the backup.
#[test]
fn a_summary_told_while_its_meeting_was_listened_to_again_comes_back_whole_to_an_older_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (Device::of(open(&dir, "1.db"), 1, false), Device::joining(2));
    sync(&a, &b);
    let id = meeting(&a, "Point", &["Bonjour.", "Hublot est prêt."]);
    capture(&a);
    back_up(&a, &dir);
    summarize(&a, &id, "# Point", &["Livrer mardi"], &["Camille: Relire"]);
    let relire = action(&a, &id, "Relire");
    ignore(a.set_action_status(relire, "done"));
    ignore(a.set_action_check(relire, Some((CheckStatus::Done, "Relu lundi", None))));
    capture(&a);
    listen_again(&a, &id);
    b.read(&a);
    assert_eq!((count(&b, "meetings"), count(&b, "sync_objects WHERE kind = 'meeting' AND pending = 1")), (0, 1));
    let a = put_back(a, &dir);
    sync(&a, &b);
    for (d, id) in [(&a, id.clone()), (&b, b.meeting_of(&a, &id))] {
        assert_eq!((actions(d, &id), decisions(d, &id)), (vec!["*Camille: Relire".to_string()], vec!["Livrer mardi".to_string()]));
        assert_eq!(column(d, "SELECT check_evidence FROM actions"), ["Relu lundi"]);
        for of in ["action", "decision"] {
            let sources = format!("SELECT s.text FROM {of}_sources x JOIN segments s ON s.id = x.segment_id");
            assert_eq!(column(d, &sources), ["Bonjour."], "{of} on {}", d.id);
        }
    }
    assert_eq!(a.all(), b.all());
}

/// The backup was taken while the user listened to a meeting: it is finished on the copy, and says nothing of it before.
#[test]
fn a_meeting_that_was_listened_to_during_a_backup_takes_nothing_from_what_became_of_it() {
    for known in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, ..) = a_note_on_two(&dir);
        let id = meeting(&b, "Point", &["Bonjour."]);
        run(&b, "UPDATE meetings SET status='live', ended_at=NULL WHERE id=?1", &[&id]);
        line(&b, &id, "Rappeler Camille");
        capture(&b);
        back_up(&b, &dir);
        if known {
            say(&b, &id, "On livre mardi.");
            run(&b, "UPDATE meetings SET status='done', ended_at=?2 WHERE id=?1", &[&id, &END]);
            sync(&a, &b);
            a.rename_meeting(&a.meeting_of(&b, &id), "Point Cygne").unwrap();
            sync(&a, &b);
        }
        let b = put_back(b, &dir);
        sync(&a, &b);
        assert_eq!(a.try_meeting_of(&b, &id).is_some(), known);
        run(&b, "UPDATE meetings SET status='done', ended_at='2026-12-01T09:31:00+01:00' WHERE id=?1", &[&id]);
        sync(&a, &b);
        let there = a.meeting_of(&b, &id);
        for (d, id) in [(&a, &there), (&b, &id)] {
            assert_eq!(d.get_meeting(id).unwrap().unwrap().title.as_deref(), Some(if known { "Point Cygne" } else { "Point" }));
            assert_eq!(lines(d, id), ["Rappeler Camille"]);
            assert_eq!(transcript(d, id), ["1 Bonjour.", "2 On livre mardi."][..if known { 2 } else { 1 }]);
        }
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn nobody_hears_of_a_confidential_meeting_that_was_listened_to_during_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, ..) = a_note_on_two(&dir);
    let id = meeting(&b, "Paie", &["Un montant."]);
    run(&b, "UPDATE meetings SET status='live', ended_at=NULL, confidential=1 WHERE id=?1", &[&id]);
    capture(&b);
    back_up(&b, &dir);
    let b = put_back(b, &dir);
    run(&b, "UPDATE meetings SET status='done', ended_at=?2 WHERE id=?1", &[&id, &END]);
    sync(&a, &b);
    assert!(b.all().keys().chain(a.all().keys()).all(|path| !path.starts_with("meeting ")));
}
