//! The sentences of a meeting, whatever its devices do to them at the same time: none the user keeps is
//! lost, none they hid comes back. Made-up data only.

use super::joining_tests::copied;
use super::meeting_testing::*;
use super::sentences;
use super::testing::*;
use crate::db::{Db, ExtractFilter, FromTrash};
use crate::device_sync::state::Kind;
use crate::device_sync::transcript::Sentence;
use crate::model::JobKind;
use serde_json::{Value, json};

const SAID: [&str; 3] = ["Bonjour Camille.", "Hublot est prêt.", "On livre mardi."];

/// A meeting that two devices have, and its row on each.
fn shared() -> (Device, Device, String, String) {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &SAID);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    (a, b, id, there)
}

/// Both devices read the meeting the same, and know the same of everything: what they read.
fn alike(a: &Device, id: &str, b: &Device) -> Vec<String> {
    let (here, there) = (transcript(a, id), transcript(b, &b.meeting_of(a, id)));
    assert_eq!(here, there);
    assert_eq!(a.all(), b.all());
    assert_eq!(a.shown(), b.shown());
    let (from_a, from_b) = (a.seq(), b.seq());
    sync(a, b);
    assert_eq!((a.seq(), b.seq()), (from_a, from_b), "nothing left to say");
    here
}

/// Runs what `one` and `other` do at the same time, on two devices that have the same meeting, whichever
/// is later and whichever is read first: what is read in the end, always the same but for what `differs`.
fn at_the_same_time(one: impl Fn(&Db, &str), other: impl Fn(&Db, &str)) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    for (one_is_first, a_is_read_first) in [(true, true), (true, false), (false, true), (false, false)] {
        let (a, b, id, there) = shared();
        apart([(&a, &id, &one), (&b, &there, &other)], !one_is_first);
        if a_is_read_first {
            b.read(&a);
        } else {
            a.read(&b);
        }
        sync(&a, &b);
        sync(&a, &b);
        all.push(alike(&a, &id, &b));
    }
    all
}

/// The same four times.
fn always(expected: &[&str]) -> Vec<Vec<String>> {
    vec![expected.iter().map(|s| (*s).to_string()).collect(); 4]
}

/// The meeting is listened to again, and `said` is said.
fn resume(db: &Db, id: &str, said: &[&str]) {
    db.reopen_meeting(id).unwrap();
    for text in said {
        say(db, id, text);
    }
    db.end_meeting(id, "2026-12-01T10:45:00+01:00").unwrap();
    db.set_meeting_status(id, "done").unwrap();
}

/// The re-transcription at the end of a meeting understands the sentence number `seq` otherwise.
fn understand(db: &Db, id: &str, seq: i64, text: &str) {
    ignore(db.set_segment_text(sentence(db, id, seq), text).unwrap());
}

fn delete(db: &Db, id: &str, seq: i64) {
    ignore(db.delete_segment(sentence(db, id, seq)).unwrap());
}

/// Where what is changed in the sentence number `seq` is told.
fn change_of(db: &Db, id: &str, seq: i64) -> String {
    let row = sentences_of(db).into_iter().map(|(_, r)| r).find(|r| r.id == sentence(db, id, seq));
    format!("fixes/{}", row.unwrap().of)
}

#[test]
fn corrections_of_two_computers_are_put_together() {
    let both = at_the_same_time(|d, id| correct(d, id, 1, "Bonjour à tous."), |d, id| correct(d, id, 2, "Hublot est livré."));
    assert_eq!(both, always(&["1 Bonjour à tous.", "2 Hublot est livré.", "3 On livre mardi."]));

    // Of one sentence, the later one, everywhere.
    let one = at_the_same_time(|d, id| correct(d, id, 2, "Hublot est livré."), |d, id| correct(d, id, 2, "Cygne est livré."));
    let second = |text: &str| always(&["1 Bonjour Camille.", text, "3 On livre mardi."])[0].clone();
    assert_eq!(one[..2], [second("2 Cygne est livré."), second("2 Cygne est livré.")]);
    assert_eq!(one[2..], [second("2 Hublot est livré."), second("2 Hublot est livré.")]);
}

#[test]
fn a_correction_taken_back_is_taken_back_everywhere() {
    let (a, b, id, there) = shared();
    correct(&a, &id, 2, "Hublot est livré.");
    sync(&a, &b);
    let original = |d: &Db, id: &str| d.get_segment(sentence(d, id, 2)).unwrap().unwrap().original_text;
    assert_eq!(original(&b, &there).as_deref(), Some("Hublot est prêt."));
    ignore(b.edit_segment_text(sentence(&b, &there, 2), None).unwrap());
    sync(&a, &b);
    assert_eq!(alike(&a, &id, &b)[1], "2 Hublot est prêt.");
    assert_eq!((original(&a, &id), original(&b, &there)), (None, None));
}

/// The voices are told apart again, on one of them.
#[test]
fn a_sentence_is_said_by_the_same_person_everywhere() {
    let (a, b, id, there) = shared();
    let row = sentence(&b, &there, 2);
    a.set_segment_speaker(sentence(&a, &id, 2), "Eux-2").unwrap();
    correct(&b, &there, 2, "Hublot est livré.");
    sync(&a, &b);
    alike(&a, &id, &b);
    for d in [&a, &b] {
        assert_eq!(column(d, "SELECT speaker || ': ' || text FROM segments WHERE seq=2"), ["Eux-2: Hublot est livré."]);
    }
    assert_eq!(sentence(&b, &there, 2), row);
}

#[test]
fn an_aside_marked_afterwards_is_one_everywhere() {
    let (a, b, id, there) = shared();
    summarize(&b, &there, "# Point", &["Livrer"], &["Camille: Relire"]);
    ignore(b.create_extract(&there, &[sentence(&b, &there, 2)], Some("Hublot")).unwrap());
    sync(&a, &b);
    hide(&a, &id, 2);
    sync(&a, &b);
    assert_eq!(alike(&a, &id, &b), ["1 Bonjour Camille.", "3 On livre mardi."]);
    // It is an aside there too: not deleted, and in nothing that is told.
    assert_eq!(count(&b, "segments"), 3);
    for d in [&a, &b] {
        assert!(!serde_json::to_string(&d.all()).unwrap().contains("Hublot est prêt."));
    }
    // An echo as well.
    a.mark_echo(sentence(&a, &id, 3)).unwrap();
    sync(&a, &b);
    assert_eq!(alike(&a, &id, &b), ["1 Bonjour Camille."]);
    assert_eq!(column(&b, "SELECT text FROM segments WHERE private=1 ORDER BY seq"), ["Hublot est prêt.", "On livre mardi."]);
}

#[test]
fn an_aside_stays_one_whatever_another_computer_does_at_the_same_time() {
    let hide = |d: &Db, id: &str| hide(d, id, 2);
    let left = ["1 Bonjour Camille.", "3 On livre mardi."];
    assert_eq!(at_the_same_time(hide, |d, id| correct(d, id, 2, "Hublot est livré.")), always(&left));
    assert_eq!(at_the_same_time(hide, |d, id| correct(d, id, 1, "Bonsoir.")), always(&["1 Bonsoir.", "3 On livre mardi."]));
    assert_eq!(at_the_same_time(hide, |d, id| delete(d, id, 1)), always(&["3 On livre mardi."]));
    assert_eq!(at_the_same_time(hide, |d, id| delete(d, id, 2)), always(&left));
    assert_eq!(at_the_same_time(hide, |d, id| understand(d, id, 2, "Le hublot est prêt.")), always(&left));
    let understood_and_corrected = |d: &Db, id: &str| {
        understand(d, id, 2, "Le hublot est prêt.");
        correct(d, id, 2, "Le hublot est livré.");
    };
    assert_eq!(at_the_same_time(hide, understood_and_corrected), always(&left));
    // Another sentence understood otherwise is so when that is the later of the two.
    let read = at_the_same_time(hide, |d, id| understand(d, id, 1, "Bonjour, Camille !"));
    assert_eq!(read, [["1 Bonjour, Camille !", left[1]], ["1 Bonjour, Camille !", left[1]], left, left]);
    assert_eq!(at_the_same_time(hide, |d, id| resume(d, id, &["On reprend."])), always(&[left[0], left[1], "4 On reprend."]));
    assert_eq!(at_the_same_time(hide, hide), always(&left));
}

#[test]
fn a_deleted_sentence_comes_back_only_for_what_was_typed_in_it_since() {
    let left = ["1 Bonjour Camille.", "3 On livre mardi."];
    let delete_2 = |d: &Db, id: &str| delete(d, id, 2);
    assert_eq!(at_the_same_time(delete_2, |d, id| delete(d, id, 3)), always(&["1 Bonjour Camille."]));
    assert_eq!(at_the_same_time(delete_2, |d, id| correct(d, id, 1, "Bonsoir.")), always(&["1 Bonsoir.", "3 On livre mardi."]));
    assert_eq!(at_the_same_time(delete_2, |d, id| resume(d, id, &["On reprend."])), always(&[left[0], left[1], "4 On reprend."]));
    assert_eq!(at_the_same_time(delete_2, |d, id| understand(d, id, 2, "Le hublot est prêt.")).len(), 4);
    // Of a deletion and a correction, the later one.
    let both = at_the_same_time(delete_2, |d, id| correct(d, id, 2, "Hublot est livré."));
    let corrected = ["1 Bonjour Camille.", "2 Hublot est livré.", "3 On livre mardi."];
    assert_eq!(both[..2], [corrected.map(String::from), corrected.map(String::from)]);
    assert_eq!(both[2..], [left.map(String::from), left.map(String::from)]);
}

#[test]
fn a_deletion_received_is_said_as_it_was_given() {
    let (a, b, id, there) = shared();
    let change = change_of(&a, &id, 2);
    delete(&a, &id, 2);
    capture(&a);
    let given = value(&a, Kind::Meeting, &id, &change);
    assert_eq!(given, json!({"cut": true}));
    b.read(&a);
    assert_eq!((transcript(&b, &there).len(), value(&b, Kind::Meeting, &there, &change)), (2, given));
    assert!(unnoticed(&b).is_empty());
}

#[test]
fn a_correction_taken_back_does_not_bring_a_deleted_sentence_back() {
    for deletion_first in [true, false] {
        let (a, b, id, there) = shared();
        correct(&a, &id, 2, "Hublot est livré.");
        sync(&a, &b);
        let take_back = |db: &Db, id: &str| {
            ignore(db.edit_segment_text(sentence(db, id, 2), None).unwrap());
            resume(db, id, &["On reprend."]);
        };
        apart([(&b, &there, &|db, id| delete(db, id, 2)), (&a, &id, &take_back)], !deletion_first);
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!(alike(&a, &id, &b), ["1 Bonjour Camille.", "3 On livre mardi.", "4 On reprend."], "{deletion_first}");
    }
}

#[test]
fn a_correction_that_says_what_was_understood_since_is_no_longer_one() {
    for corrected_first in [true, false] {
        let (a, b, id, there) = shared();
        let text = "Le hublot est prêt.";
        apart([(&a, &id, &|db, id| correct(db, id, 2, text)), (&b, &there, &|db, id| understand(db, id, 2, text))], !corrected_first);
        b.read(&a);
        assert_eq!(b.waiting(), Vec::<String>::new(), "{corrected_first}");
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!(alike(&a, &id, &b)[1], "2 Le hublot est prêt.", "{corrected_first}");
        for d in [&a, &b] {
            assert_eq!(column(d, "SELECT count(*) FROM segments WHERE original_text IS NOT NULL"), ["0"], "{corrected_first}");
        }
    }
}

#[test]
fn a_meeting_resumed_on_two_computers_has_what_was_said_on_both() {
    let elsewhere = |d: &Db, id: &str| {
        resume(d, id, &["Un là."]);
        run(d, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE text='Un là.'", &[]);
    };
    let read = at_the_same_time(|d, id| resume(d, id, &["Un ici.", "Deux ici."]), elsewhere);
    for said in read {
        let mut texts: Vec<&str> = said.iter().map(|s| s.split_once(' ').unwrap().1).collect();
        texts.sort_unstable();
        assert_eq!(texts, ["Bonjour Camille.", "Deux ici.", "Hublot est prêt.", "On livre mardi.", "Un ici.", "Un là."]);
        let numbers: std::collections::BTreeSet<&str> = said.iter().map(|s| s.split_once(' ').unwrap().0).collect();
        assert_eq!(numbers.len(), 6);
    }
}

/// Both went on with the meeting, and what each said is put together: but for what one of them deleted meanwhile, that goes
/// as soon as the other hears of it, and never comes back.
#[test]
fn a_sentence_deleted_where_the_meeting_was_resumed_goes_where_it_was_resumed_too() {
    let elsewhere = |d: &Db, id: &str| {
        resume(d, id, &["Un là."]);
        run(d, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE text='Un là.'", &[]);
    };
    let here = |d: &Db, id: &str| {
        delete(d, id, 2);
        resume(d, id, &["Un ici."]);
    };
    let shows = |d: &Db| texts(d, "SELECT text FROM segments WHERE private = 0 ORDER BY text");
    for (here_is_first, a_is_read_first) in [(true, true), (true, false), (false, true), (false, false)] {
        let (a, b, id, there) = shared();
        apart([(&a, &id, &here), (&b, &there, &elsewhere)], !here_is_first);
        for a_is_read in [a_is_read_first, !a_is_read_first] {
            let (from, to) = if a_is_read { (&a, &b) } else { (&b, &a) };
            to.read(from);
            assert!(!shows(to).contains(&"Hublot est prêt.".to_string()));
        }
        sync(&a, &b);
        alike(&a, &id, &b);
        assert_eq!(shows(&a), ["Bonjour Camille.", "On livre mardi.", "Un ici.", "Un là."]);
    }
}

#[test]
fn a_correction_stays_on_a_sentence_understood_otherwise_since() {
    let read = at_the_same_time(|d, id| correct(d, id, 2, "Hublot est livré."), |d, id| understand(d, id, 2, "Le hublot est prêt."));
    assert_eq!(read, always(&["1 Bonjour Camille.", "2 Hublot est livré.", "3 On livre mardi."]));

    // Known already when the transcript is made again.
    let (a, b, id, there) = shared();
    correct(&a, &id, 2, "Hublot est livré.");
    correct(&a, &id, 3, "On livre jeudi.");
    sync(&a, &b);
    understand(&b, &there, 1, "Bonjour, Camille !");
    understand(&b, &there, 2, "Le hublot est prêt.");
    sync(&a, &b);
    assert_eq!(alike(&a, &id, &b), ["1 Bonjour, Camille !", "2 Hublot est livré.", "3 On livre jeudi."]);
}

/// Three computers that have the same meeting, and its row on each.
fn shared_by_three() -> [(Device, String); 3] {
    let (a, b, id, there) = shared();
    let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
    sync(&a, &c);
    let third = c.meeting_of(&a, &id);
    [(a, id), (b, there), (c, third)]
}

/// The three read each other until none has anything left to say: how they read the meeting.
fn all_alike(devices: &[(Device, String); 3]) -> Vec<String> {
    for round in 0.. {
        let before = devices.each_ref().map(|(d, _)| d.seq());
        for (to, from) in [(0, 1), (1, 2), (2, 0), (1, 0), (2, 1), (0, 2)] {
            devices[to].0.read(&devices[from].0);
        }
        if devices.each_ref().map(|(d, _)| d.seq()) == before {
            break;
        }
        assert!(round < 8, "they never agree");
    }
    let [first, second, third] = devices.each_ref().map(|(d, id)| (transcript(d, id), d.all()));
    assert_eq!(first, second);
    assert_eq!(first, third);
    first.0
}

/// The one who deleted the meeting had read what was said last on the third computer, not what was said on the second.
#[test]
fn what_was_said_where_nobody_had_read_it_brings_a_deleted_meeting_back() {
    for deletion_first in [true, false] {
        let devices = shared_by_three();
        let [(a, id), (b, there), (c, third)] = &devices;
        resume(b, there, &["Un là."]);
        capture(b);
        later();
        resume(c, third, &["Un ici."]);
        run(c, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE text='Un ici.'", &[]);
        a.read(c);
        later();
        ignore(a.trash_meeting(id).unwrap());
        ignore(a.delete_trashed_meetings(FromTrash::One(id)).unwrap());
        for from in if deletion_first { [a, c] } else { [c, a] } {
            b.read(from);
        }
        let read = all_alike(&devices);
        let texts: Vec<&str> = read.iter().map(|s| s.split_once(' ').unwrap().1).collect();
        assert_eq!(texts, ["Bonjour Camille.", "Hublot est prêt.", "On livre mardi.", "Un là.", "Un ici."], "{deletion_first}");
    }
}

/// A meeting goes from a computer that hears it was deleted for good, then comes back to it: whoever deleted it had not
/// seen what was changed on the third one. What was said is there again, with what quotes it, and stays on the others.
#[test]
fn a_meeting_that_comes_back_where_it_had_gone_has_what_was_said() {
    let devices = shared_by_three();
    let [(a, id), (b, there), (c, third)] = &devices;
    summarize(a, id, "# Point", &["Livrer"], &["Camille: Relire"]);
    ignore(a.create_extract(id, &[sentence(a, id, 2)], None).unwrap());
    let said = all_alike(&devices);
    let quotes = quoted(a, id);
    assert_eq!((said.len(), quotes.len()), (3, 3));
    c.rename_meeting(third, "Point de décembre").unwrap();
    ignore(a.trash_meeting(id).unwrap());
    ignore(a.delete_trashed_meetings(FromTrash::One(id)).unwrap());
    b.read(a);
    assert_eq!(count(b, "meetings"), 0);
    a.read(c);
    b.read(a);
    assert_eq!((transcript(b, there), quoted(b, there)), (said.clone(), quotes.clone()));
    assert_eq!(all_alike(&devices), said);
    for (d, id) in &devices {
        assert_eq!(quoted(d, id), quotes);
    }
}

/// The three go on with the meeting at the same time, and each corrects what it heard: it has the same number everywhere.
#[test]
fn what_three_computers_corrected_in_what_each_heard_stays() {
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let devices = shared_by_three();
        for i in order {
            let (d, id) = &devices[i];
            resume(d, id, &[&format!("Entendu par {i}.")]);
            run(d, &format!("UPDATE segments SET t0=t0+{i}, t1=t1+{i} WHERE seq=4"), &[]);
            correct(d, id, 4, &format!("Celle de {i}."));
            capture(d);
            later();
        }
        // Two of them put theirs together before the third hears of it.
        devices[order[1]].0.read(&devices[order[0]].0);
        let read = all_alike(&devices);
        let mut texts: Vec<&str> = read.iter().skip(3).map(|s| s.split_once(' ').unwrap().1).collect();
        texts.sort_unstable();
        assert_eq!(texts, ["Celle de 0.", "Celle de 1.", "Celle de 2."], "{order:?}");
    }
}

/// The last of the three also puts the meeting in a project: each of the two others puts what it heard with that, before
/// it hears of the other. Neither says its transcript is the one of who moved the meeting.
#[test]
fn what_three_computers_heard_stays_when_one_of_them_moved_the_meeting() {
    let devices = shared_by_three();
    let p = project(&devices[2].0, "Cygne", "");
    for (i, (d, id)) in devices.iter().enumerate() {
        resume(d, id, &[&format!("Entendu par {i}.")]);
        run(d, &format!("UPDATE segments SET t0=t0+{i}, t1=t1+{i} WHERE seq=4"), &[]);
        if i == 2 {
            ignore(d.attach_meeting(id, Some(p)).unwrap());
        }
        capture(d);
        later();
    }
    devices[0].0.read(&devices[2].0);
    devices[1].0.read(&devices[2].0);
    let read = all_alike(&devices);
    let mut texts: Vec<&str> = read.iter().skip(3).map(|s| s.split_once(' ').unwrap().1).collect();
    texts.sort_unstable();
    assert_eq!(texts, ["Entendu par 0.", "Entendu par 1.", "Entendu par 2."]);
    for (d, _) in &devices {
        assert_eq!(count(d, "meetings WHERE project_id IS NOT NULL"), 1);
    }
}

/// A sentence takes another number, on a computer that hears at the same time that the meeting is in a project: the
/// correction it had under the former one was not taken back when the meeting moved.
#[test]
fn a_correction_typed_before_the_meeting_moved_stays_on_a_sentence_that_takes_another_number() {
    let devices = shared_by_three();
    let [(a, id), (b, there), (c, third)] = &devices;
    resume(a, id, &["Un ici."]);
    correct(a, id, 4, "Un, ici.");
    c.read(a);
    later();
    correct(c, third, 4, "Un vrai ici.");
    capture(c);
    later();
    resume(b, there, &["Un là."]);
    run(b, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE seq=4", &[]);
    ignore(b.attach_meeting(there, Some(project(b, "Cygne", ""))).unwrap());
    a.read(b);
    assert_eq!(transcript(a, id)[3..], ["5 Un, ici.", "4 Un là."]);
    let read = all_alike(&devices);
    assert_eq!(read[3..], ["5 Un vrai ici.", "4 Un là."]);
}

/// Both computers go on with the meeting at once. The one that hears of it first gives the sentence of the other another
/// number; what is done to it meanwhile on the other, under the former one, is done to that sentence and to no other.
#[test]
fn what_is_done_to_a_sentence_stays_when_it_takes_another_number_meanwhile() {
    let acts: [(&str, Act<'_>, Option<&str>); 4] = [
        ("corrected", &|d, id| correct(d, id, 4, "Un vrai ici."), Some("Un vrai ici.")),
        ("not corrected any more", &|d, id| ignore(d.edit_segment_text(sentence(d, id, 4), None).unwrap()), Some("Un ici.")),
        ("hidden", &|d, id| hide(d, id, 4), None),
        ("deleted", &|d, id| delete(d, id, 4), None),
    ];
    for (what, act, expected) in acts {
        for other_is_corrected in [false, true] {
            let (a, b, id, there) = shared();
            resume(&a, &id, &["Un ici."]);
            correct(&a, &id, 4, "Un, ici.");
            capture(&a);
            later();
            resume(&b, &there, &["Un là."]);
            run(&b, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE seq=4", &[]);
            if other_is_corrected {
                correct(&b, &there, 4, "Un, là.");
            }
            b.read(&a);
            act(&a, &id);
            for _ in 0..2 {
                sync(&a, &b);
            }
            let read = alike(&a, &id, &b);
            let mut texts: Vec<&str> = read.iter().skip(3).map(|s| s.split_once(' ').unwrap().1).collect();
            texts.sort_unstable();
            let mut all: Vec<&str> = expected.into_iter().chain([if other_is_corrected { "Un, là." } else { "Un là." }]).collect();
            all.sort_unstable();
            assert_eq!(texts, all, "{what} {other_is_corrected}");
            assert_eq!((a.waiting(), b.waiting()), (Vec::new(), Vec::new()), "{what} {other_is_corrected}");
        }
    }
}

/// What is said next has the number of a sentence deleted just before: it stays deleted all the same, whatever another
/// computer does to the transcript meanwhile.
#[test]
fn a_sentence_whose_number_is_given_again_at_once_stays_deleted() {
    let instead_of_the_last = |d: &Db, id: &str| {
        delete(d, id, 3);
        resume(d, id, &["On reprend."]);
        run(d, "UPDATE segments SET t0=t0+60, t1=t1+60 WHERE text='On reprend.'", &[]);
    };
    let meanwhile: [Act<'_>; 2] = [&|d, id| understand(d, id, 1, "Bonjour, Camille !"), &|d, id| resume(d, id, &["Un là."])];
    for (i, act) in meanwhile.into_iter().enumerate() {
        for read in at_the_same_time(instead_of_the_last, act) {
            let texts: Vec<&str> = read.iter().map(|s| s.split_once(' ').unwrap().1).collect();
            assert!(!texts.contains(&"On livre mardi.") && texts.contains(&"On reprend."), "{i}: {texts:?}");
            assert_eq!(texts.contains(&"Un là."), i == 1, "{texts:?}");
        }
    }
}

/// The meeting is confidential on the second computer alone, where its user typed something since: what is said on the first one
/// still arrives there. What they take out of it does not come back with what is said next, and nobody hears of it.
#[test]
fn what_is_taken_out_where_the_meeting_is_confidential_does_not_come_back_with_what_is_said_next() {
    for take_out in [delete, hide] {
        let (a, b, id, there) = shared();
        b.set_confidential(&there, true).unwrap();
        sync(&a, &b);
        line(&b, &there, "Une ligne");
        a.set_confidential(&id, false).unwrap();
        resume(&a, &id, &["Zoé arrive."]);
        sync(&a, &b);
        assert_eq!(transcript(&b, &there), ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre mardi.", "4 Zoé arrive."]);
        take_out(&b, &there, 4);
        resume(&a, &id, &["On commence."]);
        sync(&a, &b);
        assert_eq!(transcript(&b, &there), ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre mardi.", "5 On commence."]);
        assert_eq!(transcript(&a, &id).len(), 5);
        assert!(b.get_meeting(&there).unwrap().unwrap().confidential);
    }
}

/// The same for a meeting that is confidential as soon as it arrives, in a project that is on the second computer alone.
#[test]
fn what_is_taken_out_of_a_meeting_that_came_into_a_confidential_project_does_not_come_back() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "Public");
    sync(&a, &b);
    let project_there = b.same(&a, Kind::Project, p);
    lock_project(&b, project_there, true);
    sync(&a, &b);
    b.update_project(project_there, "Cygne", Some("Contexte caché ici"), None, None).unwrap();
    lock_project(&a, p, false);
    let id = meeting(&a, "Point", &SAID);
    ignore(a.attach_meeting(&id, Some(p)).unwrap());
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    assert!(b.get_meeting(&there).unwrap().unwrap().confidential);
    delete(&b, &there, 2);
    // The lock it took there reached the first computer, whose user takes it off.
    a.set_confidential(&id, false).unwrap();
    resume(&a, &id, &["Zoé arrive."]);
    sync(&a, &b);
    assert_eq!(transcript(&b, &there), ["1 Bonjour Camille.", "3 On livre mardi.", "4 Zoé arrive."]);
    assert_eq!(transcript(&a, &id).len(), 4);
    assert!(b.get_meeting(&there).unwrap().unwrap().confidential);
}

/// The same, where the retention deleted the transcript: what is said next is not there to be seen, and nothing says that it was
/// taken out once the meeting is no longer confidential there.
#[test]
fn what_is_said_where_the_retention_left_nothing_of_a_confidential_meeting_is_deleted_nowhere() {
    let (a, b, id, there) = shared();
    b.set_confidential(&there, true).unwrap();
    sync(&a, &b);
    line(&b, &there, "Une ligne");
    a.set_confidential(&id, false).unwrap();
    purge(&b);
    resume(&a, &id, &["Zoé arrive."]);
    sync(&a, &b);
    b.set_confidential(&there, false).unwrap();
    sync(&a, &b);
    assert_eq!(transcript(&a, &id), ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre mardi.", "4 Zoé arrive."]);
    assert_eq!(transcript(&b, &there), [""; 0]);
}

/// The meeting goes on here while another computer goes on with it too, then deletes it for good: nobody there ever read
/// what is said here. All of it is heard of once the meeting is over, whichever clock is ahead.
#[test]
fn what_is_said_here_keeps_a_meeting_another_computer_went_on_with_then_deleted() {
    for is_behind in [false, true] {
        let (a, b, id, there) = shared();
        a.reopen_meeting(&id).unwrap();
        say(&a, &id, "Un ici.");
        a.set_meeting_context(&id, "Contexte d'ici.", None).unwrap();
        resume(&b, &there, &["Un là."]);
        run(&b, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE seq=4", &[]);
        b.set_meeting_context(&there, "Contexte de là.", None).unwrap();
        a.read(&b);
        later();
        ignore(b.trash_meeting(&there).unwrap());
        ignore(b.delete_trashed_meetings(FromTrash::One(&there)).unwrap());
        a.read(&b);
        a.end_meeting(&id, END).unwrap();
        a.set_meeting_status(&id, "done").unwrap();
        if is_behind {
            run(&a, "UPDATE sync_dirty SET at = at - 5000 WHERE at > 0", &[]);
        }
        for _ in 0..2 {
            sync(&a, &b);
        }
        assert_eq!(alike(&a, &id, &b)[3], "4 Un ici.", "{is_behind}");
        let back = b.meeting_of(&a, &id);
        for (d, id) in [(&a, &id), (&b, &back)] {
            assert_eq!(d.meeting_context(id).unwrap().text, "Contexte d'ici.", "{is_behind}");
        }
    }
}

/// It hears of what the other one said, then of the deletion, while it writes the summary again, which fails: nothing was
/// said there that whoever deleted the meeting had not read.
#[test]
fn a_meeting_deleted_by_who_had_read_all_that_was_said_goes_though_it_was_not_finished_then() {
    let devices = shared_by_three();
    let [(a, id), (b, there), (c, third)] = &devices;
    resume(b, there, &["Un ici."]);
    b.set_meeting_context(there, "Contexte d'ici.", None).unwrap();
    resume(c, third, &["Un là."]);
    c.set_meeting_context(third, "Contexte de là.", None).unwrap();
    a.read(b);
    a.read(c);
    b.set_meeting_status(there, "live").unwrap();
    b.read(c);
    ignore(a.trash_meeting(id).unwrap());
    ignore(a.delete_trashed_meetings(FromTrash::One(id)).unwrap());
    b.read(a);
    b.set_meeting_status(there, "done").unwrap();
    for (one, other) in [(a, b), (b, c), (a, c), (a, b)] {
        sync(one, other);
    }
    for (d, _) in &devices {
        assert_eq!(count(d, "meetings"), 0);
    }
}

/// A computer that still shows the former correction hears of the later one together with the sentence as another one
/// understood it: what arrived while it was listening to the meeting is written at once.
#[test]
fn the_later_correction_of_a_sentence_understood_otherwise_meanwhile_stays() {
    for case in 0..8 {
        let [corrected_first, read_first, taken_back] = [1, 2, 4].map(|bit| case & bit != 0);
        let devices = shared_by_three();
        let [(a, id), (b, there), (c, third)] = &devices;
        correct(a, id, 2, "Hublot est livré.");
        b.read(a);
        b.reopen_meeting(there).unwrap();
        let correct_again = || {
            if taken_back {
                ignore(a.edit_segment_text(sentence(a, id, 2), None).unwrap());
            } else {
                correct(a, id, 2, "Hublot est livré, enfin.");
            }
            capture(a);
            later();
        };
        if corrected_first {
            correct_again();
        }
        understand(c, third, 2, "Le hublot est prêt.");
        capture(c);
        later();
        if !corrected_first {
            correct_again();
        }
        for from in if read_first { [a, c] } else { [c, a] } {
            b.read(from);
        }
        assert_eq!(transcript(b, there)[1], "2 Hublot est livré.", "case {case}");
        b.end_meeting(there, END).unwrap();
        b.set_meeting_status(there, "done").unwrap();
        let second = if taken_back { "2 Le hublot est prêt." } else { "2 Hublot est livré, enfin." };
        assert_eq!(all_alike(&devices), ["1 Bonjour Camille.", second, "3 On livre mardi."], "case {case}");
    }
}

/// The same sentence is corrected on one computer, understood otherwise on another and corrected there: the later correction
/// stays, though it was made on the other words, and whichever computer hears of the other first.
#[test]
fn the_later_of_two_corrections_of_a_sentence_understood_otherwise_on_one_of_two_computers_stays() {
    let otherwise = |d: &Db, id: &str| {
        understand(d, id, 2, "Le hublot est prêt.");
        correct(d, id, 2, "Le hublot est livré.");
    };
    let read = at_the_same_time(|d, id| correct(d, id, 2, "Hublot est livré, enfin."), otherwise);
    let expected = ["2 Le hublot est livré.", "2 Le hublot est livré.", "2 Hublot est livré, enfin.", "2 Hublot est livré, enfin."];
    assert_eq!(read.iter().map(|all| all[1].as_str()).collect::<Vec<_>>(), expected);
}

#[test]
fn a_sentence_understood_otherwise_then_hidden_is_hidden_where_it_was_corrected() {
    for case in 0..8 {
        let [hidden_last, put_together_first, first_text_stays] = [1, 2, 4].map(|bit| case & bit != 0);
        let devices = shared_by_three();
        let [(a, id), (b, there), (c, third)] = &devices;
        let correct_it = || {
            correct(a, id, 2, "Hublot est livré.");
            capture(a);
            later();
        };
        if hidden_last {
            correct_it();
        }
        understand(b, there, 2, "Le hublot est prêt.");
        c.read(b);
        if first_text_stays {
            // The transcript that has it as it was understood first is the later one.
            delete(a, id, 1);
        }
        if put_together_first {
            b.read(a);
            a.read(b);
        }
        hide(c, third, 2);
        capture(c);
        later();
        if !hidden_last {
            correct_it();
        }
        let left = if first_text_stays { &["3 On livre mardi."][..] } else { &["1 Bonjour Camille.", "3 On livre mardi."] };
        assert_eq!(all_alike(&devices), left, "case {case}");
        // The one who hid it still has it as it was read there.
        assert_eq!(column(c, "SELECT text FROM segments WHERE private=1"), ["Le hublot est prêt."], "case {case}");
    }
}

/// The sentences each passage and each action of the meeting quote.
fn quoted(db: &Db, id: &str) -> Vec<String> {
    let extracts = db.extracts(&ExtractFilter { meeting_id: Some(id), ..Default::default() }).unwrap();
    let mut all: Vec<String> = extracts.iter().flat_map(|e| e.sentences.iter().map(|s| s.text.clone())).collect();
    let sql = "SELECT s.text FROM action_sources x JOIN segments s ON s.id = x.segment_id \
               UNION ALL SELECT s.text FROM chapters c JOIN segments s ON s.id = c.segment_id";
    all.extend(column(db, sql));
    all
}

/// The passages kept of the meeting: their title, and the sentences they show.
fn passages(db: &Db, id: &str) -> Vec<String> {
    let all = db.extracts(&ExtractFilter { meeting_id: Some(id), ..Default::default() }).unwrap();
    let text = |e: &crate::model::Extract| e.sentences.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
    let mut passages: Vec<_> = all.iter().map(|e| format!("{}: {}", e.title.as_deref().unwrap_or_default(), text(e))).collect();
    passages.sort();
    passages
}

#[test]
fn a_passage_whose_sentences_went_shows_no_other() {
    let (a, b, id, there) = shared();
    for (seq, title) in [(2, "Le hublot"), (3, "La livraison")] {
        ignore(a.create_extract(&id, &[sentence(&a, &id, seq)], Some(title)).unwrap());
    }
    capture(&a);
    // Meanwhile, they go on the other computer. A third one never had them: when the meeting is listened to
    // again there, what is said takes their numbers.
    hide(&b, &there, 2);
    delete(&b, &there, 3);
    let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
    c.read(&b);
    let third = c.meeting_of(&b, &there);
    resume(&c, &third, &["On reprend.", "On termine."]);
    run(&c, "UPDATE segments SET t0=t0+300, t1=t1+300 WHERE seq > 1", &[]);
    let devices = [(a, id), (b, there), (c, third)];
    assert_eq!(all_alike(&devices), ["1 Bonjour Camille.", "2 On reprend.", "3 On termine."]);
    for (d, id) in &devices {
        assert_eq!(passages(d, id), ["La livraison: ", "Le hublot: "]);
    }
}

#[test]
fn a_passage_does_not_follow_the_number_of_its_sentence_to_another_one() {
    // The last sentence is deleted on one computer, and what is said there once the meeting is listened to
    // again takes its number. Meanwhile the other one made a passage of it, and a chapter.
    let quote = |db: &Db, id: &str| {
        ignore(db.create_extract(id, &[sentence(db, id, 3)], Some("La livraison")).unwrap());
        run(db, "INSERT INTO chapters (meeting_id, segment_id, title) VALUES (?1, ?2, 'Livrer')", &[&id, &sentence(db, id, 3)]);
    };
    let resume_without = |db: &Db, id: &str| {
        delete(db, id, 3);
        resume(db, id, &["On reprend."]);
        run(db, "UPDATE segments SET ts='2026-12-01T09:42:00+01:00', t0=t0+60, t1=t1+60 WHERE text='On reprend.'", &[]);
    };
    for quoted_first in [true, false] {
        let (a, b, id, there) = shared();
        apart([(&a, &id, &quote), (&b, &there, &resume_without)], !quoted_first);
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!(alike(&a, &id, &b), ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On reprend."]);
        for (d, id) in [(&a, &id), (&b, &there)] {
            assert_eq!(passages(d, id), ["La livraison: "]);
            assert_eq!(count(d, "chapters"), 0);
        }
    }
}

#[test]
fn a_passage_does_not_show_what_was_said_right_after_its_sentence_was_deleted() {
    let devices = shared_by_three();
    let [(a, id), (b, there), (c, third)] = &devices;
    ignore(a.create_extract(id, &[sentence(a, id, 3)], Some("La livraison")).unwrap());
    // Deleted on the two others; listened to again at once on one of them, what is said has its number.
    delete(b, there, 3);
    delete(c, third, 3);
    resume(c, third, &["On reprend."]);
    run(c, "UPDATE segments SET ts='2026-12-01T09:30:24+01:00', t0=24, t1=26 WHERE text='On reprend.'", &[]);
    c.read(b);
    a.read(c);
    assert_eq!((transcript(a, id)[2].as_str(), passages(a, id)), ("3 On reprend.", vec!["La livraison: ".to_string()]));
    assert_eq!(all_alike(&devices), ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On reprend."]);
}

#[test]
fn a_passage_of_a_sentence_that_is_not_here_yet_waits_for_it() {
    // Both went on with the meeting; one of them made a passage of what was said there.
    let kept = |db: &Db, id: &str| {
        resume(db, id, &["Hublot part lundi."]);
        run(db, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE seq=4", &[]);
        ignore(db.create_extract(id, &[sentence(db, id, 4)], Some("Le départ")).unwrap());
    };
    for reversed in [false, true] {
        let (a, b, id, there) = shared();
        apart([(&a, &id, &kept), (&b, &there, &|db, id| resume(db, id, &["Tout est dit."]))], reversed);
        b.read(&a);
        // Not one that shows nothing, nor what was said there under the same number.
        assert!(passages(&b, &there).iter().all(|p| p == "Le départ: Hublot part lundi."), "{:?}", passages(&b, &there));
        sync(&a, &b);
        sync(&a, &b);
        alike(&a, &id, &b);
        for (d, id) in [(&a, &id), (&b, &there)] {
            assert_eq!(passages(d, id), ["Le départ: Hublot part lundi."], "{reversed}");
        }
    }
}

/// Both went on with the meeting, and one of them quotes what was said there, whose number is that of another sentence
/// on the other.
#[test]
fn what_quotes_a_sentence_never_shows_what_was_said_elsewhere_under_its_number() {
    let quote = |db: &Db, id: &str| {
        resume(db, id, &["Hublot part lundi."]);
        run(db, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE seq=4", &[]);
        let it = sentence(db, id, 4);
        summarize(db, id, "# Point", &[], &["Camille: Partir"]);
        run(db, "UPDATE action_sources SET segment_id=?1", &[&it]);
        run(db, "UPDATE chapters SET segment_id=?1", &[&it]);
        ignore(db.create_extract(id, &[it], Some("Le départ")).unwrap());
    };
    let other = |db: &Db, id: &str| resume(db, id, &["Tout est dit."]);
    let right = ["Hublot part lundi."; 3];
    let only_right = |d: &Device, id: &str, when: &str| {
        let shown = quoted(d, id);
        assert!(shown.iter().all(|text| text == right[0]), "{when}: {shown:?}");
    };
    let finish = |db: &Db, id: &str| {
        db.end_meeting(id, "2026-12-01T10:50:00+01:00").unwrap();
        db.set_meeting_status(id, "done").unwrap();
    };

    // It is listened to again where it is quoted, and what was said is not told yet.
    let (a, b, id, there) = shared();
    apart([(&b, &there, &other), (&a, &id, &quote)], false);
    listen_again(&a, &id);
    say(&a, &id, "Autre chose.");
    b.read(&a);
    only_right(&b, &there, "told by one that listens");
    finish(&a, &id);
    sync(&a, &b);
    sync(&a, &b);
    alike(&a, &id, &b);
    assert_eq!(quoted(&b, &there), right);

    // It is listened to where the quotes arrive, with the transcript they were made in: that one gives way.
    let (a, b, id, there) = shared();
    quote(&a, &id);
    listen_again(&b, &there);
    say(&b, &there, "Tout est dit.");
    b.read(&a);
    finish(&b, &there);
    b.read(&a);
    only_right(&b, &there, "read by one that listens");
    sync(&a, &b);
    alike(&a, &id, &b);
    assert_eq!(quoted(&b, &there), right);

    // A third computer has them from the one where it is not that sentence, then reads the first, listened to since.
    let devices = shared_by_three();
    let [(a, id), (b, there), (c, third)] = &devices;
    apart([(a, id, &quote), (b, there, &other)], false);
    b.read(a);
    c.read(b);
    only_right(c, third, "told by another");
    later();
    resume(a, id, &["Et voilà."]);
    c.read(a);
    only_right(c, third, "once both are put together");
    all_alike(&devices);
    assert_eq!(quoted(c, third), right);
}

/// Two computers went on with the meeting, and one of them quotes what was said there. The other one, that was still
/// listening, puts the two together: what is quoted has another number then, and it may be the only one left to say so.
#[test]
fn what_quotes_a_sentence_finds_it_under_the_number_it_has_here() {
    let (a, b, id, there) = shared();
    resume(&a, &id, &["Hublot part lundi."]);
    run(&a, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE seq=4", &[]);
    let it = sentence(&a, &id, 4);
    summarize(&a, &id, "# Point", &["Partir lundi"], &["Camille: Partir"]);
    for table in ["action_sources", "decision_sources", "chapters"] {
        run(&a, &format!("UPDATE {table} SET segment_id=?1"), &[&it]);
    }
    ignore(a.create_extract(&id, &[it], Some("Le départ")).unwrap());
    let of_decisions = "SELECT s.text FROM decision_sources x JOIN segments s ON s.id = x.segment_id";
    let quoted = |d: &Device, id: &str| [quoted(d, id), column(d, of_decisions)].concat();
    let right = ["Hublot part lundi."; 4];

    listen_again(&b, &there);
    say(&b, &there, "Tout est dit.");
    b.read(&a);
    b.end_meeting(&there, "2026-12-01T10:50:00+01:00").unwrap();
    b.set_meeting_status(&there, "done").unwrap();
    b.read(&a);
    assert_eq!(transcript(&b, &there)[3..], ["4 Tout est dit.", "5 Hublot part lundi."]);
    assert_eq!((quoted(&b, &there), b.waiting()), (right.map(String::from).to_vec(), Vec::new()));

    // So does a third one, that hears of it from there alone; and where it was quoted, nothing changes.
    let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
    c.read(&b);
    assert_eq!((quoted(&c, &c.meeting_of(&b, &there)), c.waiting()), (right.map(String::from).to_vec(), Vec::new()));
    sync(&a, &b);
    alike(&a, &id, &b);
    assert_eq!(quoted(&a, &id), right);
}

#[test]
fn what_quotes_one_of_two_sentences_said_at_the_same_moment_never_shows_the_other() {
    let (a, b, id, there) = shared();
    resume(&a, &id, &["Hublot part lundi.", "Et Cygne mardi."]);
    run(&a, "UPDATE segments SET ts='2026-12-01T09:42:00+01:00', t0=60, t1=62 WHERE seq > 3", &[]);
    ignore(a.create_extract(&id, &[sentence(&a, &id, 4)], Some("Le départ")).unwrap());
    listen_again(&b, &there);
    say(&b, &there, "Tout est dit.");
    b.read(&a);
    b.end_meeting(&there, "2026-12-01T10:50:00+01:00").unwrap();
    b.set_meeting_status(&there, "done").unwrap();
    b.read(&a);
    // Nothing says which of the two it is there, until the computer that has it says it again.
    assert_eq!(transcript(&b, &there)[3..], ["4 Tout est dit.", "5 Et Cygne mardi.", "6 Hublot part lundi."]);
    assert_eq!(passages(&b, &there), Vec::<String>::new());
    sync(&a, &b);
    alike(&a, &id, &b);
    for (d, id) in [(&a, &id), (&b, &there)] {
        assert_eq!(passages(d, id), ["Le départ: Hublot part lundi."]);
    }
}

/// What quotes a sentence points to its row. Under its number, only a text without times is said otherwise: anything else is
/// another sentence, even when whoever took the first one out does not say so.
#[test]
fn only_a_sentence_without_a_moment_takes_the_row_of_what_was_said_under_its_number() {
    let (a, _b, id, _) = shared();
    let places = |change: &dyn Fn(&mut Sentence)| {
        let rows = a.with(|c| sentences::rows(c, &id)).unwrap();
        let mut all: Vec<Sentence> = rows.iter().map(|r| r.sentence.clone()).collect();
        change(all.last_mut().unwrap());
        sentences::places(&all, &rows, |_| false)
    };
    let otherwise = |s: &mut Sentence| s.text = "On livre jeudi.".into();
    assert_eq!(places(&otherwise), [Some(0), Some(1), Some(2)]);
    assert_eq!(places(&|s| (s.start, s.end) = (Some(60_000), Some(62_000))), [Some(0), Some(1), None]);
    without_times(&a);
    assert_eq!(places(&otherwise), [Some(0), Some(1), Some(2)]);
}

#[test]
fn a_very_long_sentence_is_quoted_as_any_other() {
    // Longer than what is told of one.
    let long = "Hublot est prêt. ".repeat(1_500);
    let a = Db::open_in_memory().unwrap();
    let id = meeting(&a, "Point", &["Bonjour Camille.", &long]);
    let (a, b) = (Device::of(a, 1, false), Device::of(Db::open_in_memory().unwrap(), 2, true));
    ignore(a.create_extract(&id, &[sentence(&a, &id, 2)], Some("Le hublot")).unwrap());
    sync(&a, &b);
    ignore(b.rename_extract(column(&b, "SELECT id FROM extracts")[0].parse().unwrap(), Some("Tout prêt")).unwrap());
    sync(&a, &b);
    assert_eq!((passages(&a, &id), a.waiting()), (vec![format!("Tout prêt: {long}")], Vec::new()));
}

#[test]
fn a_passage_of_an_aside_does_not_show_until_its_computer_says_what_is_left_of_it() {
    let (a, b, id, there) = shared();
    ignore(a.create_extract(&id, &[sentence(&a, &id, 2)], Some("Le hublot")).unwrap());
    hide(&b, &there, 2);
    b.read(&a);
    assert_eq!(passages(&b, &there), Vec::<String>::new());
    sync(&a, &b);
    alike(&a, &id, &b);
    assert_eq!((passages(&a, &id), passages(&b, &there)), (vec!["Le hublot: ".into()], vec!["Le hublot: ".into()]));
}

#[test]
fn a_passage_goes_and_comes_back_with_its_sentence() {
    let (a, b, id, there) = shared();
    ignore(a.create_extract(&id, &[sentence(&a, &id, 2)], Some("Le hublot")).unwrap());
    sync(&a, &b);
    // Deleted on one computer, then corrected on the other, which does not know.
    delete(&b, &there, 2);
    capture(&b);
    assert_eq!(passages(&b, &there), ["Le hublot: "]);
    later();
    correct(&a, &id, 2, "Hublot est livré.");
    sync(&a, &b);
    alike(&a, &id, &b);
    for (d, id) in [(&a, &id), (&b, &there)] {
        assert_eq!(passages(d, id), ["Le hublot: Hublot est livré."]);
    }
    // It is one passage for both again.
    let extract = b.extracts(&ExtractFilter::default()).unwrap()[0].id;
    ignore(b.rename_extract(extract, Some("Livraison")).unwrap());
    sync(&a, &b);
    assert_eq!(passages(&a, &id), ["Livraison: Hublot est livré."]);
    alike(&a, &id, &b);
}

/// As when a file is imported again and has a sentence more at the start: the others are numbered one further.
fn one_more_at_the_start(db: &Db, id: &str) {
    run(db, "UPDATE segments SET seq=seq+1", &[]);
    run(
        db,
        "INSERT INTO segments (meeting_id, seq, ts, t0, t1, channel, speaker, text) \
         VALUES (?1, 1, '2026-12-01T09:29:50+01:00', 0.0, 0.1, 'me', 'Moi', 'On se retrouve.')",
        &[&id],
    );
}

#[test]
fn a_file_imported_again_renumbers_its_sentences_and_what_quotes_them_follows() {
    let (a, b, id, there) = shared();
    summarize(&a, &id, "# Point", &[], &["Camille: Relire"]);
    ignore(a.create_extract(&id, &[sentence(&a, &id, 3)], None).unwrap());
    correct(&a, &id, 3, "On livre jeudi.");
    correct(&b, &there, 2, "Hublot est livré.");
    sync(&a, &b);
    let expected = ["On livre jeudi.", "Bonjour Camille.", "Bonjour Camille."];
    assert_eq!((quoted(&a, &id), quoted(&b, &there)), (expected.map(String::from).into(), expected.map(String::from).into()));
    let rows = |d: &Db| column(d, "SELECT id || ' ' || text FROM segments ORDER BY id");
    let before = rows(&b);

    one_more_at_the_start(&a, &id);
    sync(&a, &b);
    let read = alike(&a, &id, &b);
    assert_eq!(read, ["1 On se retrouve.", "2 Bonjour Camille.", "3 Hublot est livré.", "4 On livre jeudi."]);
    // Those that were there kept their rows.
    assert_eq!(rows(&b)[..3], before);
    assert_eq!((quoted(&a, &id), quoted(&b, &there)), (expected.map(String::from).into(), expected.map(String::from).into()));
}

#[test]
fn a_file_imported_again_while_the_meeting_goes_on_elsewhere_loses_no_correction() {
    for reversed in [false, true] {
        let (a, b, id, there) = shared();
        correct(&a, &id, 2, "Hublot est livré.");
        sync(&a, &b);
        let resumed = |db: &Db, id: &str| {
            resume(db, id, &["Un là."]);
            run(db, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE text='Un là.'", &[]);
        };
        apart([(&a, &id, &one_more_at_the_start), (&b, &there, &resumed)], reversed);
        sync(&a, &b);
        sync(&a, &b);
        let read = alike(&a, &id, &b);
        let mut texts: Vec<&str> = read.iter().map(|s| s.split_once(' ').unwrap().1).collect();
        texts.sort_unstable();
        assert_eq!(texts, ["Bonjour Camille.", "Hublot est livré.", "On livre mardi.", "On se retrouve.", "Un là."], "{reversed}");
    }
}

#[test]
fn a_file_imported_again_says_a_sentence_otherwise_and_what_quotes_it_follows() {
    for has_times in [true, false] {
        let (a, b, id, there) = if has_times { shared() } else { shared_without_times() };
        ignore(b.create_extract(&there, &[sentence(&b, &there, 2)], Some("La deuxième")).unwrap());
        sync(&a, &b);
        let row = sentence(&b, &there, 2);
        run(&a, "UPDATE segments SET text='Une autre.', t0=t0+0.3, t1=t1+0.3 WHERE seq=2", &[]);
        sync(&a, &b);
        assert_eq!(alike(&a, &id, &b)[1], "2 Une autre.", "{has_times}");
        // Another moment is another sentence; without one, it is what the file says there now.
        assert_eq!(sentence(&b, &there, 2) == row, !has_times);
        for (d, id) in [(&a, &id), (&b, &there)] {
            assert_eq!(passages(d, id), ["La deuxième: Une autre."], "{has_times}");
        }
    }
}

/// The sentences of a text without times are named after their numbers: a correction typed elsewhere stays when the file
/// that is imported again gives them others.
#[test]
fn a_text_without_times_imported_again_loses_no_correction_typed_elsewhere() {
    for reversed in [false, true] {
        let (a, b, id, there) = shared_without_times();
        apart([(&a, &id, &one_more_at_the_start), (&b, &there, &|db, id| correct(db, id, 2, "Peut-être bien."))], reversed);
        sync(&a, &b);
        sync(&a, &b);
        let read = alike(&a, &id, &b);
        let mut texts: Vec<&str> = read.iter().map(|s| s.split_once(' ').unwrap().1).collect();
        texts.sort_unstable();
        assert_eq!(texts, ["Non.", "On se retrouve.", "Oui.", "Peut-être bien."], "{reversed}");
    }
}

/// As a file of subtitles may have them: two people who speak at once.
#[test]
fn of_two_sentences_said_at_the_same_moment_neither_takes_what_was_changed_in_the_other() {
    // Nothing but its number tells the second from the first when they end at once too.
    let said_at_once = |end: &str| {
        let (a, b) = pair();
        let id = meeting(&a, "Point", &SAID);
        run(&a, &format!("UPDATE segments SET ts='2026-12-01T09:30:10+01:00', t0=10, t1={end} WHERE seq > 1"), &[]);
        sync(&a, &b);
        let there = b.meeting_of(&a, &id);
        (a, b, id, there)
    };
    for end in ["11 + seq", "14"] {
        let (a, b, id, there) = said_at_once(end);
        correct(&a, &id, 2, "Hublot est livré.");
        sync(&a, &b);
        assert_eq!(alike(&a, &id, &b), ["1 Bonjour Camille.", "2 Hublot est livré.", "3 On livre mardi."], "{end}");
        correct(&b, &there, 3, "On livre jeudi.");
        correct(&a, &id, 1, "Bonsoir.");
        sync(&a, &b);
        // What is changed in the second is not told then, and stays where it was typed.
        let elsewhere = if end == "14" { "3 On livre mardi." } else { "3 On livre jeudi." };
        assert_eq!(transcript(&a, &id), ["1 Bonsoir.", "2 Hublot est livré.", elsewhere]);
        assert_eq!(transcript(&b, &there), ["1 Bonsoir.", "2 Hublot est livré.", "3 On livre jeudi."]);
        for seq in [2, 3] {
            let (a, b, id, there) = said_at_once(end);
            delete(&a, &id, seq);
            correct(&b, &there, 1, "Bonsoir.");
            sync(&a, &b);
            let left = if seq == 2 { "3 On livre mardi." } else { "2 Hublot est prêt." };
            assert_eq!(alike(&a, &id, &b), ["1 Bonsoir.", left], "{end}");
        }
    }
}

#[test]
fn of_two_sentences_said_at_the_same_moment_only_the_aside_is_hidden() {
    for aside in [2, 3] {
        let (a, b) = pair();
        let id = meeting(&a, "Point", &SAID);
        run(&a, "UPDATE segments SET ts='2026-12-01T09:30:10+01:00', t0=10, t1=14 WHERE seq > 1", &[]);
        sync(&a, &b);
        let there = b.meeting_of(&a, &id);
        hide(&b, &there, aside);
        sync(&a, &b);
        // Whatever their numbers become.
        run(&a, "UPDATE segments SET seq=seq+10", &[]);
        capture(&a);
        sync(&a, &b);
        let left = if aside == 2 { "13 On livre mardi." } else { "12 Hublot est prêt." };
        assert_eq!(alike(&a, &id, &b), ["11 Bonjour Camille.", left]);
        assert_eq!(column(&b, "SELECT text FROM segments WHERE private=1"), [SAID[usize::try_from(aside).unwrap() - 1]]);
    }
}

#[test]
fn an_aside_numbered_and_understood_otherwise_elsewhere_stays_one() {
    for aside_first in [true, false] {
        let (a, b, id, there) = shared();
        let imported_again = |db: &Db, id: &str| {
            understand(db, id, 2, "Le hublot est prêt.");
            one_more_at_the_start(db, id);
        };
        apart([(&b, &there, &|db, id| hide(db, id, 2)), (&a, &id, &imported_again)], !aside_first);
        sync(&a, &b);
        sync(&a, &b);
        let read = alike(&a, &id, &b);
        let mut texts: Vec<&str> = read.iter().map(|s| s.split_once(' ').unwrap().1).collect();
        texts.sort_unstable();
        assert_eq!(texts, ["Bonjour Camille.", "On livre mardi.", "On se retrouve."], "{aside_first}");
        for d in [&a, &b] {
            assert_eq!(column(d, "SELECT count(*) FROM segments WHERE private=1"), ["1"], "{aside_first}");
        }
    }
}

#[test]
fn an_aside_of_a_text_without_times_stays_one_when_it_gets_another_number_elsewhere() {
    for aside_first in [true, false] {
        let (a, b, id, there) = shared_without_times();
        apart([(&b, &there, &|db, id| hide(db, id, 2)), (&a, &id, &one_more_at_the_start)], !aside_first);
        sync(&a, &b);
        sync(&a, &b);
        let read = alike(&a, &id, &b);
        let mut texts: Vec<&str> = read.iter().map(|s| s.split_once(' ').unwrap().1).collect();
        texts.sort_unstable();
        assert_eq!(texts, ["Non.", "On se retrouve.", "Oui."], "{aside_first}");
        for d in [&a, &b] {
            assert_eq!(column(d, "SELECT text FROM segments WHERE private=1"), ["Peut-être."], "{aside_first}");
        }
    }
}

#[test]
fn an_aside_is_one_as_soon_as_it_is_read_whatever_was_said_meanwhile() {
    let (a, b, id, there) = shared();
    hide(&a, &id, 2);
    capture(&a);
    later();
    resume(&b, &there, &["On reprend."]);
    b.read(&a);
    assert_eq!(transcript(&b, &there), ["1 Bonjour Camille.", "3 On livre mardi.", "4 On reprend."]);
}

#[test]
fn a_deleted_sentence_does_not_come_back_with_the_file_imported_again() {
    for has_times in [true, false] {
        let (a, b, id, there) = if has_times { shared() } else { shared_without_times() };
        run(&a, "CREATE TEMP TABLE file AS SELECT * FROM segments", &[]);
        delete(&a, &id, 2);
        sync(&a, &b);
        let left = transcript(&b, &there);
        assert_eq!(left.len(), 2);
        run(&a, "INSERT INTO segments SELECT * FROM file WHERE seq=2", &[]);
        sync(&a, &b);
        assert_eq!(alike(&a, &id, &b), left, "{has_times}");
        // One typed in since does.
        run(&a, "INSERT INTO segments SELECT * FROM file WHERE seq=2", &[]);
        correct(&a, &id, 2, "On garde celle-ci.");
        sync(&a, &b);
        assert_eq!(alike(&a, &id, &b), [&left[0], "2 On garde celle-ci.", &left[1]], "{has_times}");
    }
}

#[test]
fn a_passage_of_an_aside_does_not_show_what_was_said_elsewhere_under_its_number() {
    let devices = shared_by_three();
    let [(a, id), (b, there), (c, third)] = &devices;
    [a, b, c].iter().for_each(|d| without_times(d));
    all_alike(&devices);
    ignore(c.create_extract(third, &[sentence(c, third, 3)], Some("La réponse")).unwrap());
    apart([(b, there, &|db, id| hide(db, id, 3)), (a, id, &say_instead_of_the_last)], false);
    sync(a, b);
    c.read(a);
    assert_eq!((transcript(c, third)[2].as_str(), passages(c, third)), ("3 On verra.", vec!["La réponse: ".to_string()]));
    all_alike(&devices);
}

/// The retention of `db` deletes the sentences of every meeting.
fn purge(db: &Db) {
    assert!(db.purge_transcripts_before("2027-01-01T00:00:00+01:00").unwrap() > 0);
}

#[test]
fn a_retention_deletes_nothing_elsewhere() {
    let (a, b, id, there) = shared();
    summarize(&a, &id, "# Point", &["Livrer"], &["Camille: Relire"]);
    ignore(a.create_extract(&id, &[sentence(&a, &id, 2)], None).unwrap());
    correct(&a, &id, 1, "Bonjour à tous.");
    line(&a, &id, "Une ligne");
    sync(&a, &b);
    let whole = ["1 Bonjour à tous.", "2 Hublot est prêt.", "3 On livre mardi."];
    purge(&a);
    sync(&a, &b);
    assert_eq!((transcript(&a, &id), transcript(&b, &there)), (vec![], whole.map(String::from).into()));
    assert_eq!((quoted(&a, &id), quoted(&b, &there).len()), (vec![], 3));

    // What each does next goes to the other, but for the sentences.
    correct(&b, &there, 3, "On livre jeudi.");
    summarize(&b, &there, "# Point\n\nRelire, prévenir.", &["Livrer"], &["Camille: Relire", "Paul: Prévenir"]);
    let relire = action(&a, &id, "Relire");
    a.set_action_status(relire, "done").unwrap();
    a.rename_meeting(&id, "Point du port").unwrap();
    sync(&a, &b);
    assert_eq!((transcript(&a, &id), transcript(&b, &there)[2].as_str()), (vec![], "3 On livre jeudi."));
    assert_eq!(column(&a, "SELECT count(*) FROM sync_objects WHERE pending=1"), ["0"], "nothing waits for them");
    for (d, id) in [(&a, &id), (&b, &there)] {
        assert_eq!(actions(d, id), ["*Camille: Relire", "Paul: Prévenir"]);
        assert_eq!(d.get_meeting(id).unwrap().unwrap().title.as_deref(), Some("Point du port"));
        assert_eq!(lines(d, id), ["Une ligne"]);
    }
    assert_eq!(quoted(&b, &there).len(), 4);
    let (from_a, from_b) = (a.seq(), b.seq());
    sync(&a, &b);
    assert_eq!((a.seq(), b.seq()), (from_a, from_b));
    // Nor does what is said there since bring anything back here.
    resume(&b, &there, &["On reprend."]);
    sync(&a, &b);
    assert_eq!((count(&a, "segments"), transcript(&b, &there).len()), (0, 4));
    delete(&b, &there, 4);
    sync(&a, &b);

    // A third computer has it whole, whichever it reads first.
    for first in [&a, &b] {
        let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
        c.read(first);
        c.read(&a);
        c.read(&b);
        assert_eq!(transcript(&c, &c.meeting_of(&a, &id)), ["1 Bonjour à tous.", "2 Hublot est prêt.", "3 On livre jeudi."]);
        assert_eq!(quoted(&c, &c.meeting_of(&a, &id)).len(), 4);
    }
}

#[test]
fn what_is_said_once_the_retention_has_passed_stays_on_its_computer() {
    let (a, b, id, there) = shared();
    summarize(&a, &id, "# Point", &["Livrer"], &["Camille: Relire"]);
    sync(&a, &b);
    let quoted_there = quoted(&b, &there);
    purge(&a);
    sync(&a, &b);
    // Listened to again, or its file imported again: the others keep what they have.
    resume(&a, &id, &["Une phrase de plus.", "Et une autre."]);
    correct(&a, &id, 2, "Et une dernière.");
    ignore(a.create_extract(&id, &[sentence(&a, &id, 1)], Some("Ici")).unwrap());
    summarize(&a, &id, "# Point\n\nRelire.", &["Livrer"], &["Camille: Relire"]);
    sync(&a, &b);
    assert_eq!(transcript(&a, &id), ["1 Une phrase de plus.", "2 Et une dernière."]);
    assert_eq!(transcript(&b, &there), ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre mardi."]);
    assert_eq!(quoted(&b, &there), quoted_there);
    assert_eq!(b.get_report(&there).unwrap().unwrap().markdown, "# Point\n\nRelire.");
    let told = serde_json::to_string(&a.all()).unwrap();
    assert!(!told.contains("Une phrase de plus.") && !told.contains("Et une"));
    let known = a.with(|c| Ok(super::objects::by_local(c, Kind::Meeting, &id).unwrap())).unwrap().unwrap();
    assert!(known.state.m.is_empty(), "nothing is remembered of them");
    // What is changed there still comes, but for the sentences.
    correct(&b, &there, 1, "Bonsoir.");
    b.rename_meeting(&there, "Point du port").unwrap();
    sync(&a, &b);
    assert_eq!(transcript(&a, &id), ["1 Une phrase de plus.", "2 Et une dernière."]);
    assert_eq!(a.get_meeting(&id).unwrap().unwrap().title.as_deref(), Some("Point du port"));
}

#[test]
fn a_transcript_that_arrives_past_the_retention_goes_with_the_next_purge() {
    let (a, b, id, there) = shared();
    // The retention of this computer runs every six hours.
    purge(&b);
    sync(&a, &b);
    assert_eq!((transcript(&a, &id).len(), transcript(&b, &there)), (3, vec![]));
    assert_eq!(column(&b, "SELECT count(*) FROM segments"), ["0"]);
    correct(&a, &id, 1, "Bonsoir.");
    hide(&a, &id, 2);
    sync(&a, &b);
    assert_eq!(transcript(&b, &there), Vec::<String>::new());
    assert_eq!(transcript(&a, &id), ["1 Bonsoir.", "3 On livre mardi."]);
}

#[test]
fn a_transcript_without_times_is_put_together_all_the_same() {
    // As some imported files have it.
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Oui.", "Oui.", "Non."]);
    run(&a, "UPDATE segments SET t0=NULL, t1=NULL, ts='2026-12-01T09:30:00+01:00'", &[]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    let [first, last] = [1, 3].map(|seq| change_of(&b, &there, seq));
    correct(&a, &id, 2, "Oui, oui.");
    capture(&a);
    later();
    delete(&b, &there, 1);
    sync(&a, &b);
    assert_eq!(alike(&a, &id, &b), ["2 Oui, oui.", "3 Non."]);
    assert_eq!(value(&b, Kind::Meeting, &there, &first), json!({"cut": true}));
    assert_eq!(value(&b, Kind::Meeting, &there, &last), Value::Null);
}

/// Two devices that have the same meeting, whose sentences say nothing of when they were said.
fn shared_without_times() -> (Device, Device, String, String) {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Oui.", "Peut-être.", "Non."]);
    without_times(&a);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    (a, b, id, there)
}

pub(super) fn without_times(db: &Db) {
    run(db, "UPDATE segments SET t0=NULL, t1=NULL, ts='2026-12-01T09:30:00+01:00'", &[]);
}

/// The last sentence goes, and another one, said since, has its number.
fn say_instead_of_the_last(db: &Db, id: &str) {
    delete(db, id, 3);
    resume(db, id, &["On verra."]);
    without_times(db);
}

#[test]
fn what_is_said_since_is_not_hidden_with_the_aside_whose_number_it_has() {
    for aside_first in [true, false] {
        let (a, b, id, there) = shared_without_times();
        apart([(&b, &there, &|db, id| hide(db, id, 3)), (&a, &id, &say_instead_of_the_last)], !aside_first);
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!(alike(&a, &id, &b), ["1 Oui.", "2 Peut-être.", "3 On verra."], "{aside_first}");
        assert_eq!(column(&b, "SELECT text FROM segments WHERE private=1"), ["Non."], "{aside_first}");
    }
}

#[test]
fn what_is_said_elsewhere_is_not_hidden_with_an_aside_nobody_knows_of() {
    let (b, a) = pair();
    let there = meeting(&b, "Point", &["Oui.", "Peut-être.", "Non."]);
    without_times(&b);
    hide(&b, &there, 3);
    sync(&b, &a);
    let id = a.meeting_of(&b, &there);
    assert_eq!(transcript(&a, &id), ["1 Oui.", "2 Peut-être."]);
    // The next one said there has the number of the aside.
    resume(&a, &id, &["On verra."]);
    without_times(&a);
    sync(&a, &b);
    assert_eq!(alike(&a, &id, &b), ["1 Oui.", "2 Peut-être.", "3 On verra."]);
    assert_eq!(column(&b, "SELECT text FROM segments WHERE private=1"), ["Non."]);
}

/// The transcript on screen is read again when a sentence of it changed elsewhere, and only then.
#[test]
fn a_transcript_whose_sentences_changed_is_told() {
    let (a, b, id, there) = shared();
    let told = || b.told().into_iter().flat_map(|done| done.transcripts).collect::<Vec<_>>();
    assert!(told().is_empty(), "a meeting that has just come is on no screen");
    let changes: [(&str, Act<'_>); 5] = [
        ("corrected", &|d, id| correct(d, id, 2, "Hublot est livré.")),
        ("as it was transcribed", &|d, id| ignore(d.edit_segment_text(sentence(d, id, 2), None).unwrap())),
        ("an aside", &|d, id| hide(d, id, 1)),
        ("deleted", &|d, id| delete(d, id, 2)),
        ("listened to again", &|d, id| resume(d, id, &["On livre jeudi."])),
    ];
    for (what, change) in changes {
        change(&a, &id);
        sync(&a, &b);
        assert_eq!(told(), std::slice::from_ref(&there), "{what}");
    }
    let others: [(&str, Act<'_>); 3] = [
        ("renamed", &|d, id| d.rename_meeting(id, "Point de mai").unwrap()),
        ("a line of the notepad", &|d, id| ignore(line(d, id, "Prévenir Inès"))),
        ("summarized", &|d, id| summarize(d, id, "# Point", &["Livrer"], &["Camille: Relire"])),
    ];
    for (what, other) in others {
        other(&a, &id);
        sync(&a, &b);
        assert!(told().is_empty(), "{what}");
    }
    assert_eq!(alike(&a, &id, &b), ["3 On livre mardi.", "4 On livre jeudi."]);
}

/// Whoever deleted the meeting had seen a later transcript of it, not what was said meanwhile on a third computer. That one was
/// writing its summary when it heard of both, that waited together.
#[test]
fn what_was_said_here_brings_back_a_meeting_deleted_with_a_later_transcript() {
    let mut devices = shared_by_three();
    let [(a, id), (b, there), (c, third)] = &devices;
    resume(b, there, &["Un là."]);
    run(b, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE text='Un là.'", &[]);
    capture(b);
    later();
    resume(a, id, &["Un ici."]);
    b.set_meeting_status(there, "processing").unwrap();
    ignore(b.enqueue_job(JobKind::Report, Some(there), &json!({})).unwrap());
    let job = b.claim_job(&[JobKind::Report]).unwrap().unwrap();
    b.read(a);
    c.read(a);
    ignore(c.delete_meeting(third).unwrap());
    b.read(c);
    assert_eq!(transcript(b, there), ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre mardi.", "4 Un là."]);
    assert!(b.finish_job(&job, "done", None).unwrap());
    b.set_meeting_status(there, "done").unwrap();
    b.read(a);
    c.read(b);
    devices[2].1 = devices[2].0.meeting_of(&devices[1].0, &devices[1].1);
    let all = ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre mardi.", "4 Un ici.", "5 Un là."];
    assert_eq!(all_alike(&devices), all);
}

/// Does `one` on a computer and `other` on another, that have the meeting `make` made and do not know of each other: in both
/// orders, whichever is read first. The two, and its row on each.
fn meanwhile(make: Act<'_>, one: Act<'_>, other: Act<'_>) -> Vec<[(Device, String); 2]> {
    let mut all = Vec::new();
    for (one_is_first, a_is_read_first) in [(true, true), (true, false), (false, true), (false, false)] {
        let (a, b, id, there) = shared();
        make(&a, &id);
        sync(&a, &b);
        apart([(&a, &id, one), (&b, &there, other)], !one_is_first);
        if a_is_read_first {
            b.read(&a);
        } else {
            a.read(&b);
        }
        sync(&a, &b);
        sync(&a, &b);
        ignore(alike(&a, &id, &b));
        all.push([(a, id), (b, there)]);
    }
    all
}

/// Nobody typed what is left of a passage: its title, or that it is over, is what its user says.
#[test]
fn what_the_user_does_to_a_passage_stays_whatever_becomes_of_its_sentences_meanwhile() {
    let extract = |d: &Db| d.extracts(&ExtractFilter::default()).unwrap()[0].id;
    let keep: Act<'_> = &|d, id| {
        ignore(d.create_extract(id, &[sentence(d, id, 2), sentence(d, id, 3)], Some("Le hublot")).unwrap());
    };
    let goes: [(Act<'_>, &str); 5] = [
        (&|d, id| delete(d, id, 3), "Hublot est prêt."),
        (&|d, id| hide(d, id, 3), "Hublot est prêt."),
        (
            &|d, id| {
                delete(d, id, 3);
                capture(d);
                delete(d, id, 2);
            },
            "",
        ),
        (&|d, id| correct(d, id, 3, "On livre jeudi."), "Hublot est prêt. On livre jeudi."),
        (&|d, id| resume(d, id, &["Entendu."]), "Hublot est prêt. On livre mardi."),
    ];
    for (goes, left) in goes {
        let rename: Act<'_> = &|d, _| ignore(d.rename_extract(extract(d), Some("Livraison")).unwrap());
        for (d, id) in meanwhile(keep, rename, goes).iter().flatten() {
            assert_eq!(passages(d, id), [format!("Livraison: {left}")]);
        }
        let forget: Act<'_> = &|d, _| ignore(d.delete_extract(extract(d)).unwrap());
        for (d, id) in meanwhile(keep, forget, goes).iter().flatten() {
            assert_eq!(passages(d, id), Vec::<String>::new(), "{left}");
        }
    }
}

/// Its only sentence was deleted before the copy: a passage that shows nothing is told to nobody. Once a third computer brings
/// that sentence, both copies tell of it, and nobody typed anything then.
#[test]
fn a_passage_that_shows_something_again_is_called_as_its_user_called_it_last() {
    let before = |db: &Db| {
        let id = meeting(db, "Point", &SAID);
        ignore(db.create_extract(&id, &[sentence(db, &id, 3)], Some("Le hublot")).unwrap());
        run(db, "UPDATE extracts SET created_at='2026-12-01T11:00:00+01:00', updated_at='2026-12-01T11:00:00+01:00'", &[]);
        delete(db, &id, 3);
        id
    };
    for (renamed_on, read_last) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let (a, b, id, _dir) = copied(before, |_, _| {}, |_, _| {});
        sync(&a, &b);
        let copies = [&a, &b];
        let passage = copies[renamed_on].extracts(&ExtractFilter::default()).unwrap()[0].id;
        ignore(copies[renamed_on].rename_extract(passage, Some("La livraison")).unwrap());
        copies.iter().for_each(|d| capture(d));
        let third = Db::open_in_memory().unwrap();
        ignore(meeting(&third, "Point", &SAID));
        let c = Device::of(third, 3, true);
        c.read(&a);
        for at in [1 - read_last, read_last] {
            copies[at].read(&c);
            later();
        }
        sync(&a, &b);
        assert_eq!(alike(&a, &id, &b), ["1 Bonjour Camille.", "2 Hublot est prêt.", "3 On livre mardi."]);
        for d in copies {
            assert_eq!(passages(d, &d.meeting_of(&a, &id)), ["La livraison: On livre mardi."], "{renamed_on} {read_last}");
        }
    }
}

/// Nobody wrote what is left of the chapters and of the sources of the summary before.
#[test]
fn what_the_last_summary_quotes_stays_when_a_sentence_of_the_one_before_goes_meanwhile() {
    let write = |d: &Db, id: &str, markdown: &str, seq: i64| {
        summarize(d, id, markdown, &["Livrer"], &["Camille: Relire"]);
        let from = sentence(d, id, seq);
        for table in ["chapters", "action_sources", "decision_sources"] {
            run(d, &format!("UPDATE {table} SET segment_id=?1"), &[&from]);
        }
    };
    let quoted = |d: &Db| {
        let of = |table: &str| column(d, &format!("SELECT s.text FROM {table} x JOIN segments s ON s.id = x.segment_id"));
        ["chapters", "action_sources", "decision_sources"].map(of).concat()
    };
    let goes: [Act<'_>; 2] = [&|d, id| delete(d, id, 1), &|d, id| hide(d, id, 1)];
    for goes in goes {
        for (d, _) in meanwhile(&|d, id| write(d, id, "# Point", 1), &|d, id| write(d, id, "# Relu", 2), goes).iter().flatten() {
            assert_eq!(quoted(d), ["Hublot est prêt."; 3]);
        }
    }
}

/// Nor is it as recent as what was done to the meeting with the deletion of the sentence, which nobody else knows of what
/// quotes it.
#[test]
fn what_a_deleted_sentence_takes_away_is_no_later_when_its_meeting_moved_at_once() {
    let quote = ["chapters", "decision_sources"];
    let from = |d: &Db, id: &str, seq: i64| {
        for table in quote {
            run(d, &format!("UPDATE {table} SET segment_id=?1"), &[&sentence(d, id, seq)]);
        }
    };
    let quoted = |d: &Db| quote.map(|table| column(d, &format!("SELECT s.text FROM {table} x JOIN segments s ON s.id = x.segment_id")));
    for from_the_other_first in [true, false] {
        let devices = shared_by_three();
        let [(a, id), (b, there), (c, third)] = &devices;
        summarize(a, id, "# Point", &["Livrer"], &[]);
        from(a, id, 3);
        let kept = [2, 3].map(|seq| sentence(a, id, seq));
        ignore(a.create_extract(id, &kept, Some("Le hublot")).unwrap());
        c.read(a);
        later();
        // Called otherwise, and drawn from another sentence, where that one is not deleted yet.
        let passage = c.extracts(&ExtractFilter::default()).unwrap()[0].id;
        ignore(c.rename_extract(passage, Some("Livraison")).unwrap());
        summarize(c, third, "# Relu", &["Livrer"], &[]);
        from(c, third, 2);
        capture(c);
        later();
        delete(b, there, 3);
        ignore(b.attach_meeting(there, Some(project(b, "Cygne", ""))).unwrap());
        for other in if from_the_other_first { [c, b] } else { [b, c] } {
            a.read(other);
        }
        assert_eq!(all_alike(&devices), ["1 Bonjour Camille.", "2 Hublot est prêt."]);
        for (d, id) in &devices {
            let read = (passages(d, id), quoted(d), d.get_meeting(id).unwrap().unwrap().project_id.is_some());
            let right = (vec!["Livraison: Hublot est prêt.".to_string()], quote.map(|_| vec!["Hublot est prêt.".to_string()]), true);
            assert_eq!(read, right, "{from_the_other_first}");
        }
    }
}

/// Whoever deleted the meeting had seen all that anyone did in it.
#[test]
fn what_is_left_of_a_passage_does_not_bring_back_a_meeting_deleted_since() {
    for (kept_on, deleted_on) in [(1, 2), (2, 1)] {
        let devices = shared_by_three();
        let [(a, id), (b, there), (c, third)] = [&devices[0], &devices[kept_on], &devices[deleted_on]].map(|(d, id)| (d, id));
        ignore(b.create_extract(there, &[sentence(b, there, 2), sentence(b, there, 3)], Some("Le hublot")).unwrap());
        c.read(b);
        later();
        // By who has not heard of the passage.
        for seq in [3, 2] {
            delete(a, id, seq);
            b.read(a);
            c.read(a);
        }
        capture(b);
        later();
        ignore(c.delete_meeting(third).unwrap());
        for _ in 0..3 {
            sync(c, b);
            sync(b, a);
            sync(a, c);
        }
        assert_eq!([a, b, c].map(|d| count(d, "meetings")), [0; 3]);
    }
}
