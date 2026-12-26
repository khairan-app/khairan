//! What nobody was to hear of (it always was confidential, or in the trash), then told one day: each of its values is as
//! old as it is, not as that day. Two computers whose databases were one both have it. Made-up data only.

use super::capture::capture as capture_one;
use super::copies_tests::{back_up, put_back};
use super::joining_tests::copied;
use super::meeting_sentences_tests::without_times;
use super::meeting_testing::*;
use super::objects;
use super::testing::*;
use crate::db::Db;
use crate::db::memos::MemoChange;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::Want;
use serde_json::json;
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

fn is_locked(db: &Db, id: &str) -> bool {
    db.get_meeting(id).unwrap().unwrap().confidential
}

/// What names the sentences of the meeting `id` that the devices heard were changed.
fn changed(db: &Db, id: &str) -> Vec<String> {
    let known = db.with(|c| Ok(objects::by_local(c, Kind::Meeting, id).unwrap().unwrap())).unwrap();
    known.state.f.into_keys().filter(|path| path.starts_with("fixes/")).collect()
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

/// Nobody else hears of it: each of its values is noted as this device's alone, but that it is in the trash or locked.
#[test]
fn what_is_read_for_this_device_alone_is_noted_as_its_own() {
    let d = Device::first(1);
    let (thrown, secret) = (note(&d, "Idées", "Une idée"), secret_note(&d));
    ignore(d.trash_memo(thrown).unwrap());
    capture(&d);
    for id in [thrown, secret] {
        let known = d.with(|c| Ok(objects::by_local(c, Kind::Note, &id.to_string()).unwrap().unwrap())).unwrap();
        assert!(known.is_apart());
        let read = &known.read_as().unwrap().f;
        assert!(read.contains_key("title") && read.contains_key("body"));
        assert!(read.iter().all(|(path, f)| f.p != matches!(path.as_str(), "secret" | "trashed")), "{read:?}");
    }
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
    let alike = |d: &Db, id: &String| {
        correct_all(d, id);
        // A summary says when it was written.
        run(d, "UPDATE reports SET generated_at='2026-12-20T10:00:00+01:00' WHERE meeting_id=?1", &[id]);
    };
    for since in [false, true] {
        let (a, b, id, _dir) = both(secret_meeting, since, &alike, &alike);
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

    // Opened last, the earlier one is no later for that.
    let one = |d: &Db, id: &String| correct(d, id, 2, "Hublot est livré.");
    let two = |d: &Db, id: &String| correct(d, id, 2, "Hublot est parti.");
    let (a, b, id, _dir) = both(secret_meeting, true, &one, &two);
    b.set_confidential(&id, false).unwrap();
    capture(&b);
    later();
    a.set_confidential(&id, false).unwrap();
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!(transcript(d, &id)[1], "2 Hublot est parti.");
    }
    assert_eq!(a.all(), b.all());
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

/// Nobody hears that there was a sentence that was corrected, then hidden or deleted, all while the meeting was confidential.
#[test]
fn nothing_is_told_of_a_sentence_that_was_corrected_then_went_before_the_meeting_was_opened() {
    let delete = |d: &Db, id: &str| ignore(d.delete_segment(sentence(d, id, 2)).unwrap());
    let ways: [(&str, Act<'_>); 2] = [("hidden", &|d, id| hide(d, id, 2)), ("deleted", &delete)];
    for (how, goes) in ways {
        for read_in_between in [true, false] {
            for was_told in [false, true] {
                let (a, b) = pair();
                let id = if was_told {
                    let id = meeting(&a, "Point", &["Bonjour Camille."]);
                    sync(&a, &b);
                    a.set_confidential(&id, true).unwrap();
                    listen_again(&a, &id);
                    for text in ["Hublot est prêt.", "On livre mardi."] {
                        ignore(say(&a, &id, text));
                    }
                    a.end_meeting(&id, "2026-12-01T10:45:00+01:00").unwrap();
                    a.set_meeting_status(&id, "done").unwrap();
                    id
                } else {
                    secret_meeting(&a)
                };
                sync(&a, &b);
                correct(&a, &id, 2, "Hublot est livré.");
                capture(&a);
                goes(&a, &id);
                if read_in_between {
                    capture(&a);
                }
                a.set_confidential(&id, false).unwrap();
                sync(&a, &b);
                let there = b.meeting_of(&a, &id);
                let seen = (transcript(&b, &there), changed(&b, &there));
                let all = (vec!["1 Bonjour Camille.".to_owned(), "3 On livre mardi.".to_owned()], Vec::<String>::new());
                assert_eq!(seen, all, "{how}, read in between: {read_in_between}, told before: {was_told}");
            }
        }
    }
}

/// They had that sentence, and what it was corrected to. Imported again under the lock, its file says something else at its
/// number: the correction is over for them too.
#[test]
fn a_correction_the_others_had_goes_with_what_its_file_said_before_the_lock() {
    for corrected_again in [false, true] {
        let (a, b) = pair();
        let id = meeting(&a, "Point", &["Bonjour Camille.", "Hublot est prêt."]);
        without_times(&a);
        correct(&a, &id, 2, "Hublot est livré.");
        sync(&a, &b);
        a.set_confidential(&id, true).unwrap();
        if corrected_again {
            correct(&a, &id, 2, "Hublot est parti.");
            capture(&a);
        }
        run(&a, "UPDATE segments SET text='Hublot attend.', original_text=NULL WHERE seq=2", &[]);
        a.set_confidential(&id, false).unwrap();
        sync(&a, &b);
        for (d, id) in [(&a, &id), (&b, &b.meeting_of(&a, &id))] {
            assert_eq!(transcript(d, id), ["1 Bonjour Camille.", "2 Hublot attend."]);
            assert_eq!(paths(d, id, "fixes/"), Vec::<String>::new(), "{corrected_again}");
        }
        assert_eq!(a.all(), b.all());
    }
}

/// Its copy has the correction too.
#[test]
fn a_correction_taken_back_in_a_confidential_meeting_does_not_come_back_from_its_copy() {
    let corrected = |d: &Db| {
        let id = secret_meeting(d);
        correct(d, &id, 3, "On livre jeudi.");
        id
    };
    let take_back = |d: &Db, id: &String| ignore(d.edit_segment_text(sentence(d, id, 3), None).unwrap().unwrap());
    for opened_by_both in [false, true] {
        let (a, b, id, _dir) = both(corrected, true, &take_back, &|_, _| ());
        a.set_confidential(&id, false).unwrap();
        if opened_by_both {
            b.set_confidential(&id, false).unwrap();
        }
        sync(&a, &b);
        for d in [&a, &b] {
            assert_eq!((said(d, &id), opened_by_both), ((as_it_was(), false), opened_by_both));
        }
        assert_eq!(a.all(), b.all());
    }
}

/// Its copy has that sentence, and the correction: it hears that both are over, whatever was typed here since, and whether or
/// not its user opens it too.
#[test]
fn a_corrected_sentence_that_went_from_a_confidential_meeting_goes_from_its_copy_too() {
    let corrected = |d: &Db| {
        let id = secret_meeting(d);
        correct(d, &id, 2, "Hublot est livré.");
        id
    };
    let ways: [Act<'_>; 2] = [&|d, id| hide(d, id, 2), &|d, id| ignore(d.delete_segment(sentence(d, id, 2)).unwrap())];
    for (goes, corrected_again, opened_by_both) in
        ways.into_iter().flat_map(|goes| [(goes, false, false), (goes, false, true), (goes, true, false), (goes, true, true)])
    {
        let act = |d: &Db, id: &String| {
            if corrected_again {
                correct(d, id, 2, "Hublot est livré jeudi.");
            }
            goes(d, id);
        };
        let (a, b, id, _dir) = both(corrected, true, &act, &|_, _| ());
        a.set_confidential(&id, false).unwrap();
        if opened_by_both {
            b.set_confidential(&id, false).unwrap();
        }
        sync(&a, &b);
        for d in [&a, &b] {
            assert_eq!((transcript(d, &id), is_locked(d, &id)), (vec!["1 Bonjour Camille.".into(), "3 On livre mardi.".into()], false));
        }
        assert_eq!(a.all(), b.all());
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

/// Whether it stays in the trash is decided as it is of what the others hear of: whoever threw it away last had it there.
#[test]
fn a_note_put_back_in_the_trash_stays_there_when_its_copy_is_taken_out() {
    let trashed = |d: &Db| {
        let id = note(d, "Idées", "Une idée");
        ignore(d.trash_memo(id).unwrap());
        run(d, "UPDATE memos SET deleted_at='2026-12-01T18:00:00+01:00' WHERE id=?1", &[&id]);
        id
    };
    let (a, b, id, _dir) = both(trashed, false, &|_, _| (), &|_, _| ());
    ignore(b.restore_memo(id).unwrap());
    later();
    ignore(a.restore_memo(id).unwrap());
    ignore(a.trash_memo(id).unwrap());
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!((open_titles(d), count(d, "memos WHERE deleted_at IS NOT NULL")), (Vec::<String>::new(), 1));
    }
    assert_eq!(a.all(), b.all());
}

/// What was done since the link to one that nobody hears of is a change like any other once it is told.
#[test]
fn a_confidential_note_thrown_away_since_the_link_goes_with_its_copy_once_it_is_opened() {
    let throw_away = |d: &Db, id: &i64| ignore(d.trash_memo(*id).unwrap());
    let (a, b, id, _dir) = both(secret_note, true, &throw_away, &|_, _| ());
    lock(&b, id, false);
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!((open_titles(d), count(d, "memos WHERE deleted_at IS NOT NULL")), (Vec::<String>::new(), 1));
    }
    assert_eq!(a.all(), b.all());
}

#[test]
fn where_a_confidential_note_was_put_since_the_link_replaces_where_its_copy_is_once_it_is_opened() {
    let filed = |d: &Db| {
        let [one, two] = ["Un", "Deux"].map(|name| d.create_memo_folder(name, None, None).unwrap());
        let id = note_in(d, "Idées", "Une idée", None, Some(one));
        lock(d, id, true);
        (id, one, two)
    };
    let put_in_two = |d: &Db, (id, _, two): &(i64, i64, i64)| {
        ignore(d.update_memo(*id, &MemoChange { folder_id: Some(Some(*two)), ..Default::default() }).unwrap());
    };
    let (a, b, (id, one, two), _dir) = both(filed, true, &put_in_two, &|_, _| ());
    let is_in = |d: &Db| (d.memo(id).unwrap().unwrap().folder_id, is_secret(d, id));
    lock(&b, id, false);
    sync(&a, &b);
    // Only the user of the first one says where they put it.
    assert_eq!((is_in(&a), is_in(&b)), ((Some(two), true), (Some(one), false)));
    lock(&a, id, false);
    sync(&a, &b);
    assert_eq!((is_in(&a), is_in(&b)), ((Some(two), false), (Some(two), false)));
    assert_eq!(a.all(), b.all());
}

/// Both copies of a meeting were in the trash: which sentences it had is known all the same.
#[test]
fn a_sentence_deleted_as_soon_as_a_meeting_leaves_the_trash_stays_so_when_its_copy_went_on() {
    let trashed = |d: &Db| {
        let id = meeting(d, "Point", &["Bonjour Camille.", "Hublot est prêt.", "On livre mardi."]);
        ignore(d.trash_meeting(&id).unwrap());
        id
    };
    let restore = |d: &Db, id: &String| ignore(d.restore_meetings(std::slice::from_ref(id)).unwrap());
    let delete = |d: &Db, id: &String| {
        restore(d, id);
        ignore(d.delete_segment(sentence(d, id, 2)).unwrap());
    };
    let go_on = |d: &Db, id: &String| {
        restore(d, id);
        listen_again(d, id);
        say(d, id, "Zoé arrive.");
        d.end_meeting(id, "2026-12-01T10:45:00+01:00").unwrap();
        d.set_meeting_status(id, "done").unwrap();
    };
    let (a, b, id, _dir) = both(trashed, true, &delete, &go_on);
    for d in [&a, &b] {
        assert_eq!(transcript(d, &id), ["1 Bonjour Camille.", "3 On livre mardi.", "4 Zoé arrive."]);
    }
    assert_eq!(a.all(), b.all());
}

/// Neither is what this device wrote in the online space to be written again, nor is another exchange worth it.
#[test]
fn what_is_done_to_what_nobody_hears_of_is_no_news() {
    let a = Device::first(1);
    let (point, idea) = (secret_meeting(&a), secret_note(&a).to_string());
    capture(&a);
    let told = || column(&a, "SELECT seq || ' ' || taken_back FROM sync_state");
    let before = told();
    let row = idea.parse().unwrap();
    let acts: [(&str, Kind, &str, &dyn Fn()); 5] = [
        ("a shorter text", Kind::Note, &idea, &|| write(&a, row, "Une")),
        ("corrections", Kind::Meeting, &point, &|| correct_all(&a, &point)),
        ("a sentence deleted", Kind::Meeting, &point, &|| ignore(a.delete_segment(sentence(&a, &point, 2)).unwrap())),
        ("a line", Kind::Meeting, &point, &|| ignore(line(&a, &point, "Rappeler Camille"))),
        ("the retention", Kind::Meeting, &point, &|| {
            assert!(a.purge_transcripts_before("2027-01-01T00:00:00+01:00").unwrap() > 0);
        }),
    ];
    for (act, kind, id, does) in acts {
        does();
        let gave = a.with_sync(|t, counters| {
            capture_one(t, counters, kind, id)?;
            Ok(counters.gave)
        });
        assert_eq!((gave.unwrap(), told()), (Some(false), before.clone()), "{act}");
    }
}

/// This device was restored to a backup made while the meeting went on, then it is finished: what it was before is as old
/// as it is.
#[test]
fn a_confidential_meeting_that_goes_on_in_a_backup_undoes_no_correction_of_its_copy() {
    let (a, b, id, dir) = both(secret_meeting, true, &|_, _| (), &|d, id| correct_all(d, id));
    // Its end does not change.
    run(&a, "UPDATE meetings SET status='live' WHERE id=?1", &[&id]);
    back_up(&a, &dir);
    let a = put_back(a, &dir);
    a.set_meeting_status(&id, "done").unwrap();
    for d in [&a, &b] {
        d.set_confidential(&id, false).unwrap();
    }
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!(said(d, &id), (corrected(), false));
    }
}

/// Until then this device had read it for itself alone: what it was is nothing the user said since, even put off here
/// meanwhile.
#[test]
fn a_planned_meeting_is_no_more_what_it_was_once_it_took_place_on_the_other_computer() {
    let planned = |db: &Db| {
        let id = meeting(db, "Point", &[]);
        run(db, "UPDATE meetings SET status='planned' WHERE id=?1", &[&id]);
        id
    };
    let hold = |db: &Db, id: &String| {
        ignore(say(db, id, "Bonjour Camille."));
        db.rename_meeting(id, "Point Cygne").unwrap();
        db.set_meeting_status(id, "done").unwrap();
    };
    let put_off = |db: &Db, id: &String| run(db, "UPDATE meetings SET started_at='2026-12-08T09:30:00+01:00' WHERE id=?1", &[id]);
    let (a, b, id, _dir) = both(planned, true, &hold, &put_off);
    let title = |d: &Device| d.get_meeting(&id).unwrap().unwrap().title.unwrap();
    assert_eq!((title(&b).as_str(), transcript(&b, &id)), ("Point Cygne", vec!["1 Bonjour Camille.".to_owned()]));
    let took_place = json!({ "start": "2026-12-01T08:30:00Z", "end": "2026-12-01T09:30:00Z" });
    assert_eq!([&a, &b].map(|d| value(d, Kind::Meeting, &id, "when")), [took_place.clone(), took_place]);
    a.rename_meeting(&id, "Point Cygne et Hublot").unwrap();
    capture(&a);
    later();
    ignore(line(&b, &id, "Rappeler Camille"));
    sync(&b, &a);
    for d in [&a, &b] {
        assert_eq!((title(d).as_str(), lines(d, &id)), ("Point Cygne et Hublot", vec!["Rappeler Camille".to_owned()]));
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

/// The dates that the notes of `d` have in the file that each device read.
fn dated(d: &Db) {
    run(d, "UPDATE memos SET created_at='2026-12-01T10:00:00+01:00', updated_at='2026-12-01T10:00:00+01:00'", &[]);
}

/// Both devices have a note that neither told of yet (each read it in a folder that both see). One of them locks it, or throws it
/// away: the other hears of that as soon as it tells of the note, whichever wrote it last.
#[test]
fn a_note_that_another_device_has_too_is_locked_or_thrown_away_there() {
    for (lock_it, wrote_first) in [(true, true), (true, false), (false, true), (false, false)] {
        let (a, b) = pair();
        let has = |d: &Db| {
            later();
            let id = note(d, "Idées", "Une idée");
            run(d, "UPDATE memos SET uid='7b0e1f52-6c3d-4a8e-9f10-2d3c4b5a6978' WHERE id=?1", &[&id]);
            dated(d);
            id
        };
        let first = has(if wrote_first { &a } else { &b });
        let second = has(if wrote_first { &b } else { &a });
        let (here, there) = if wrote_first { (first, second) } else { (second, first) };
        later();
        if lock_it {
            lock(&a, here, true);
        } else {
            ignore(a.trash_memo(here).unwrap());
        }
        dated(&a);
        capture(&a);
        sync(&a, &b);
        let is_gone = |d: &Db, id: i64| if lock_it { is_secret(d, id) } else { count(d, "memos WHERE deleted_at IS NOT NULL") == 1 };
        assert_eq!((is_gone(&a, here), is_gone(&b, there)), (true, true), "locked: {lock_it}, wrote first: {wrote_first}");
        assert_eq!(a.all(), b.all());
    }
}
