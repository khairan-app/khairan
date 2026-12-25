//! What nobody was to hear of (it always was confidential, or in the trash), then told one day: each of its values is as
//! old as it is, not as that day. Two computers whose databases were one both have it. Made-up data only.

use super::joining_tests::copied;
use super::meeting_testing::*;
use super::testing::*;
use crate::db::Db;
use crate::db::memos::MemoChange;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::Want;
use tempfile::TempDir;

/// A confidential meeting, with its summary.
fn secret_meeting(db: &Db) -> String {
    let id = meeting(db, "Point", &["Bonjour Camille.", "Hublot est prêt.", "On livre mardi."]);
    summarize(db, &id, "# Point", &["Livrer mardi"], &["Camille: Relire"]);
    db.set_confidential(&id, true).unwrap();
    id
}

/// The user of `db` corrects it.
fn correct_all(db: &Db, id: &str) {
    ignore(db.edit_report(id, "# Relu").unwrap());
    ignore(db.update_decision(decision(db, id, "Livrer mardi"), "Livrer jeudi").unwrap());
    ignore(db.update_action(action(db, id, "Relire"), Some("Relire tout"), None, None).unwrap());
    correct(db, id, 3, "On livre jeudi.");
}

/// What it says, and whether it is confidential.
fn said(db: &Db, id: &str) -> (Vec<String>, bool) {
    let meeting = db.get_meeting(id).unwrap().unwrap();
    let mut all = vec![meeting.title.unwrap(), db.get_report(id).unwrap().unwrap().markdown];
    all.extend(decisions(db, id));
    all.extend(actions(db, id));
    all.extend(transcript(db, id));
    (all, meeting.confidential)
}

fn as_it_was() -> Vec<String> {
    let all = ["Point", "# Point", "Livrer mardi", "Camille: Relire", "1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre mardi."];
    all.map(String::from).to_vec()
}

fn corrected() -> Vec<String> {
    let all = ["Point", "# Relu", "Livrer jeudi", "Camille: Relire tout", "1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre jeudi."];
    all.map(String::from).to_vec()
}

/// A confidential note.
fn secret_note(db: &Db) -> i64 {
    let id = note(db, "Idées", "Une idée");
    lock(db, id, true);
    id
}

/// `d` says nothing of the object `id`, not even that it is there, to `other`, which asks for it.
fn says_nothing_of(d: &Device, other: &Device, kind: Kind, id: impl ToString) {
    let uid = d.uid(kind, id);
    let page = d.sync_changes(other.id, None, 500).unwrap();
    assert!(page.objects.iter().all(|o| o.u != uid));
    let paths = ["title", "secret", "trashed", "body", "summary", "transcript"].map(String::from).to_vec();
    let given = d.sync_values(&[Want { k: kind, u: uid, all: true, p: paths }], 1_000).unwrap();
    assert!(given.iter().all(|o| o.d.is_none() && o.f.is_empty()), "{given:?}");
}

/// Two computers that both have what `make` made, before the second was copied from the first, and where `one` and `two`
/// were done, before they were linked or `since`.
fn both<T>(make: impl FnOnce(&Db) -> T, since: bool, one: &dyn Fn(&Db, &T), two: &dyn Fn(&Db, &T)) -> (Device, Device, T, TempDir) {
    let before = |act: &dyn Fn(&Db, &T), d: &Db, id: &T| {
        if !since {
            act(d, id);
        }
    };
    let (a, b, id, dir) = copied(make, |d, id| before(one, d, id), |d, id| before(two, d, id));
    sync(&a, &b);
    if since {
        later();
        one(&a, &id);
        later();
        two(&b, &id);
        sync(&a, &b);
    }
    later();
    (a, b, id, dir)
}

#[test]
fn what_was_corrected_in_a_confidential_meeting_stays_when_its_copy_is_opened() {
    for since in [false, true] {
        let (a, b, id, _dir) = both(secret_meeting, since, &|_, _| (), &|d, id| correct_all(d, id));
        for (d, other) in [(&a, &b), (&b, &a)] {
            says_nothing_of(d, other, Kind::Meeting, &id);
        }
        a.set_confidential(&id, false).unwrap();
        sync(&a, &b);
        // Only the user of the other one makes public what was written there.
        assert_eq!((said(&a, &id), said(&b, &id)), ((as_it_was(), false), (corrected(), true)), "since: {since}");
        b.set_confidential(&id, false).unwrap();
        sync(&a, &b);
        assert_eq!((said(&a, &id), said(&b, &id)), ((corrected(), false), (corrected(), false)), "since: {since}");
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn the_copy_of_a_meeting_that_is_opened_follows_it() {
    for since in [false, true] {
        let (a, b, id, _dir) = both(secret_meeting, since, &|d, id| correct_all(d, id), &|_, _| ());
        a.set_confidential(&id, false).unwrap();
        sync(&a, &b);
        assert_eq!((said(&a, &id), said(&b, &id)), ((corrected(), false), (corrected(), false)), "since: {since}");
        assert_eq!(a.all(), b.all());
    }
}

/// Nothing in it is of its user alone, whichever was corrected last.
#[test]
fn a_copy_that_was_corrected_alike_is_opened_with_the_other_one() {
    for since in [false, true] {
        let (a, b, id, _dir) = both(secret_meeting, since, &|d, id| correct_all(d, id), &|d, id| correct_all(d, id));
        a.set_confidential(&id, false).unwrap();
        sync(&a, &b);
        assert_eq!((said(&a, &id), said(&b, &id)), ((corrected(), false), (corrected(), false)), "since: {since}");
        assert_eq!(a.all(), b.all());
    }
}

/// Both were changed: the later change of each value stays.
#[test]
fn of_two_corrections_of_a_confidential_meeting_the_later_one_stays() {
    let one = |d: &Db, id: &String| ignore(d.update_decision(decision(d, id, "Livrer mardi"), "Livrer mercredi").unwrap());
    let two = |d: &Db, id: &String| correct_all(d, id);
    let (a, b, id, _dir) = both(secret_meeting, true, &one, &two);
    a.set_confidential(&id, false).unwrap();
    b.set_confidential(&id, false).unwrap();
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!(said(d, &id), (corrected(), false));
    }

    let (a, b, id, _dir) = both(secret_meeting, true, &one, &|_, _| ());
    b.rename_meeting(&id, "Point Cygne").unwrap();
    b.set_confidential(&id, false).unwrap();
    later();
    a.set_confidential(&id, false).unwrap();
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!(d.get_meeting(&id).unwrap().unwrap().title.as_deref(), Some("Point Cygne"));
        assert_eq!(decisions(d, &id), ["Livrer mercredi"]);
    }
}

#[test]
fn a_sentence_deleted_from_a_confidential_meeting_does_not_come_back_from_its_copy() {
    let delete = |d: &Db, id: &String| ignore(d.delete_segment(sentence(d, id, 2)).unwrap());
    let (a, b, id, _dir) = both(secret_meeting, true, &delete, &|_, _| ());
    a.set_confidential(&id, false).unwrap();
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!(transcript(d, &id), ["1 Bonjour Camille.", "3 On livre mardi."]);
    }
}

#[test]
fn the_retention_of_a_computer_takes_nothing_from_the_copy_of_a_confidential_meeting() {
    let purge = |d: &Db, _: &String| assert!(d.purge_transcripts_before("2027-01-01T00:00:00+01:00").unwrap() > 0);
    let (a, b, id, _dir) = both(secret_meeting, true, &purge, &|_, _| ());
    a.set_confidential(&id, false).unwrap();
    sync(&a, &b);
    assert_eq!(transcript(&a, &id), Vec::<String>::new());
    assert_eq!(transcript(&b, &id), ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre mardi."]);
}

#[test]
fn a_confidential_note_written_since_the_link_replaces_its_copy_once_it_is_opened() {
    let rewrite = |d: &Db, id: &i64| write(d, *id, "Deux idées");
    let (a, b, id, _dir) = both(secret_note, true, &rewrite, &|_, _| ());
    for (d, other) in [(&a, &b), (&b, &a)] {
        says_nothing_of(d, other, Kind::Note, id);
    }
    lock(&a, id, false);
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!((text_of(d, id), is_secret(d, id)), (("Idées".into(), "Deux idées".into()), false));
        // Neither text is kept in another note: one was written from the other.
        assert_eq!(count(d, "memos"), 1);
    }
}

#[test]
fn a_note_taken_out_of_the_trash_does_not_undo_what_was_written_since_in_its_copy() {
    let trashed = |d: &Db| {
        let id = note(d, "Idées", "Une idée");
        ignore(d.trash_memo(id).unwrap());
        id
    };
    let (a, b, id, _dir) = both(trashed, false, &|_, _| (), &|_, _| ());
    for (d, other) in [(&a, &b), (&b, &a)] {
        says_nothing_of(d, other, Kind::Note, id);
    }
    ignore(b.restore_memo(id).unwrap());
    ignore(b.update_memo(id, &MemoChange { title: Some("Idées du port"), ..Default::default() }).unwrap());
    later();
    ignore(a.restore_memo(id).unwrap());
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!(text_of(d, id), ("Idées du port".into(), "Une idée".into()));
        assert_eq!((count(d, "memos"), titles(d)), (1, vec!["Idées du port".into()]));
    }
}

/// Deleted, it leaves nothing: another object may get its number.
#[test]
fn nothing_is_remembered_of_what_was_deleted_before_it_was_told() {
    let a = Device::first(1);
    let id = secret_note(&a);
    let project = a.insert_project("Cygne").unwrap();
    lock_project(&a, project, true);
    capture(&a);
    erase(&a, id);
    ignore(a.delete_project(project, false).unwrap());
    capture(&a);
    assert_eq!(count(&a, "sync_objects WHERE own IS NOT NULL"), 0);
}
