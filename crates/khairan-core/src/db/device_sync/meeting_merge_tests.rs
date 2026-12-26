//! What two devices type and decide of one meeting at the same time: its lines, its context, its actions and
//! its decisions. Made-up data only.

use super::meeting_testing::*;
use super::testing::*;
use crate::db::{ContinuedAction, Db, FromTrash};
use crate::model::{CheckStatus, NewAction, ReplacedDecision};

/// A meeting that two devices have, with a line, a context and a summary, and its row on each.
fn shared() -> (Device, Device, String, String) {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour Camille.", "Hublot est prêt."]);
    line(&a, &id, "Rappeler Camille");
    a.set_meeting_context(&id, "Le site du port", None).unwrap();
    summarize(&a, &id, "# Point\n\nLivrer mardi. Relire.", &["Livrer mardi"], &["Camille: Relire", "Paul: Ranger"]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    (a, b, id, there)
}

/// Runs what `one` and `other` do at the same time on two devices that have the same meeting, `one` first
/// or last, then what `read` finds, the same on both.
fn at_the_same_time<R: PartialEq + std::fmt::Debug>(
    one_is_first: bool,
    one: impl Fn(&Db, &str),
    other: impl Fn(&Db, &str),
    read: impl Fn(&Db, &str) -> R,
) -> R {
    let mut found = Vec::new();
    for a_is_read_first in [true, false] {
        let (a, b, id, there) = shared();
        apart([(&a, &id, &one), (&b, &there, &other)], !one_is_first);
        let (reader, other) = if a_is_read_first { (&b, &a) } else { (&a, &b) };
        reader.read(other);
        // What cannot be written there any more is not kept for later.
        assert_eq!(reader.waiting(), Vec::<String>::new());
        sync(&a, &b);
        assert_eq!(read(&a, &id), read(&b, &there));
        assert_eq!(a.all(), b.all());
        assert_eq!(a.shown(), b.shown());
        assert_eq!(a.waiting(), Vec::<String>::new());
        let (from_a, from_b) = (a.seq(), b.seq());
        sync(&a, &b);
        assert_eq!((a.seq(), b.seq()), (from_a, from_b), "nothing left to say");
        // A third computer that reads either has the same.
        let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
        c.read(&b);
        c.read(&a);
        found.push(read(&c, &c.meeting_of(&a, &id)));
        found.push(read(&a, &id));
    }
    let first = found.swap_remove(0);
    assert!(found.iter().all(|other| *other == first), "{first:?} {found:?}");
    first
}

fn rewrite(db: &Db, id: &str, text: &str) {
    db.update_note(db.notes(id).unwrap()[0].id, text).unwrap();
}

fn erase_line(db: &Db, id: &str) {
    db.delete_note(db.notes(id).unwrap()[0].id).unwrap();
}

/// The lines, whatever their order.
fn typed(db: &Db, id: &str) -> Vec<String> {
    let mut all = lines(db, id);
    all.sort();
    all
}

#[test]
fn a_line_changed_on_two_computers_is_two_lines() {
    for first in [true, false] {
        let read = at_the_same_time(first, |d, id| rewrite(d, id, "Rappeler Zoé"), |d, id| rewrite(d, id, "Rappeler Paul"), typed);
        assert_eq!(read, ["Rappeler Paul", "Rappeler Zoé"]);
        // Deleted on one, it is still what the other made of it.
        let read = at_the_same_time(first, erase_line, |d, id| rewrite(d, id, "Rappeler Paul"), typed);
        assert_eq!(read, ["Rappeler Paul"]);
        // Changed the same way, or deleted by both: nothing more.
        let same = |d: &Db, id: &str| rewrite(d, id, "Rappeler Zoé");
        assert_eq!(at_the_same_time(first, same, same, typed), ["Rappeler Zoé"]);
        assert_eq!(at_the_same_time(first, erase_line, erase_line, typed), Vec::<String>::new());
        // One more on each.
        let read = at_the_same_time(first, |d, id| ignore(line(d, id, "Un")), |d, id| ignore(line(d, id, "Deux")), typed);
        assert_eq!(read, ["Deux", "Rappeler Camille", "Un"]);
    }
}

#[test]
fn a_context_written_on_two_computers_is_kept_as_a_document() {
    let context = |d: &Db, id: &str| {
        let docs = d.context_texts(id).unwrap().into_iter().map(|(_, text, _)| text);
        let mut all = column(d, &format!("SELECT text FROM meeting_context WHERE meeting_id='{id}'"));
        all.extend(docs);
        all
    };
    let write = |text: &'static str| move |d: &Db, id: &str| d.set_meeting_context(id, text, Some("daily")).unwrap();
    assert_eq!(at_the_same_time(true, write("Le quai nord"), write("Le quai sud"), context), ["Le quai sud", "Le quai nord"]);
    assert_eq!(at_the_same_time(false, write("Le quai nord"), write("Le quai sud"), context), ["Le quai nord", "Le quai sud"]);
    // Emptied on one, it is still what the other wrote.
    for first in [true, false] {
        let read = at_the_same_time(first, write(""), write("Le quai sud"), context);
        assert!(read.contains(&"Le quai sud".to_string()), "{read:?}");
    }
}

#[test]
fn what_is_done_on_one_and_changed_on_the_other_are_put_together() {
    for first in [true, false] {
        let done = |d: &Db, id: &str| d.set_action_status(action(d, id, "Relire"), "done").unwrap();
        let change = |d: &Db, id: &str| {
            ignore(d.update_action(action(d, id, "Relire"), Some("Relire le devis"), Some(Some("Zoé")), Some(Some("mardi"))).unwrap());
        };
        assert_eq!(at_the_same_time(first, done, change, actions), ["*Zoé: Relire le devis", "Paul: Ranger"]);
        // Two actions of one meeting.
        let other = |d: &Db, id: &str| ignore(d.update_action(action(d, id, "Ranger"), Some("Ranger le quai"), None, None).unwrap());
        assert_eq!(at_the_same_time(first, change, other, actions), ["Zoé: Relire le devis", "Paul: Ranger le quai"]);
        // Added on each.
        let add = |text: &'static str| move |d: &Db, id: &str| ignore(d.add_action(id, Some("Zoé"), text, None).unwrap());
        let read = at_the_same_time(first, add("Commander"), add("Prévenir"), |d, id| {
            let mut all = actions(d, id);
            all.sort();
            all
        });
        assert_eq!(read, ["Camille: Relire", "Paul: Ranger", "Zoé: Commander", "Zoé: Prévenir"]);
    }
}

#[test]
fn a_decision_corrected_on_one_and_replaced_on_the_other_is_both() {
    let correct = |d: &Db, id: &str| ignore(d.update_decision(decision(d, id, "Livrer mardi"), "Livrer mercredi").unwrap());
    let replace = |d: &Db, id: &str| {
        let next = meeting(d, "Suite", &["On change."]);
        d.set_replaced_decisions(&next, &[ReplacedDecision { id: decision(d, id, "Livrer mardi"), by: "Livrer vendredi".into() }]).unwrap();
    };
    let read = |d: &Db, id: &str| d.decisions(id).unwrap().into_iter().map(|d| (d.text, d.replaced_by)).collect::<Vec<_>>();
    for first in [true, false] {
        let both = ("Livrer mercredi".to_string(), Some("Livrer vendredi".to_string()));
        assert_eq!(at_the_same_time(first, correct, replace, read), [both]);
        // Left out by another summary at the same time, it goes, with what replaced it.
        let other = |d: &Db, id: &str| summarize(d, id, "# Tout autre chose", &["Attendre"], &[]);
        assert_eq!(at_the_same_time(first, other, replace, read), [("Attendre".to_string(), None)]);
    }
}

#[test]
fn of_an_action_removed_on_one_and_changed_on_the_other_the_later_stays() {
    let removed = |d: &Db, id: &str| column(d, &format!("SELECT text FROM removed_actions WHERE meeting_id='{id}'"));
    let read = |d: &Db, id: &str| (actions(d, id), removed(d, id));
    let remove = |d: &Db, id: &str| d.remove_action(action(d, id, "Relire")).unwrap();
    let change = |d: &Db, id: &str| ignore(d.update_action(action(d, id, "Relire"), Some("Relire le devis"), None, None).unwrap());
    let (mut listed, gone) = at_the_same_time(true, remove, change, read);
    listed.sort();
    assert_eq!((listed, gone), (vec!["Camille: Relire le devis".to_string(), "Paul: Ranger".into()], vec![]));
    let one_removed = (vec!["Paul: Ranger".to_string()], vec!["Relire".to_string()]);
    assert_eq!(at_the_same_time(false, remove, change, read), one_removed);
    for first in [true, false] {
        // Ticked at the same time, it goes all the same.
        let done = |d: &Db, id: &str| d.set_action_status(action(d, id, "Relire"), "done").unwrap();
        assert_eq!(at_the_same_time(first, remove, done, read), one_removed);
        // Checked by an agent too: nobody checks it any more.
        let check = |d: &Db, id: &str| {
            ignore(d.set_action_check(action(d, id, "Relire"), Some((CheckStatus::InProgress, "En cours", None))).unwrap());
        };
        assert_eq!(at_the_same_time(first, remove, check, read), one_removed);
        assert_eq!(at_the_same_time(first, remove, remove, read), one_removed);
    }
}

/// One computer had removed it and put it back. Removed since on the other, which knew nothing of that, it is among the
/// removed ones of both, where the user may put it back.
#[test]
fn an_action_removed_after_it_was_put_back_elsewhere_is_among_the_removed_ones() {
    let (a, b, id, there) = shared();
    let removed = |d: &Db, id: &str| column(d, &format!("SELECT text FROM removed_actions WHERE meeting_id='{id}'"));
    b.remove_action(action(&b, &there, "Relire")).unwrap();
    capture(&b);
    b.restore_action(column(&b, "SELECT id FROM removed_actions")[0].parse().unwrap()).unwrap();
    capture(&b);
    later();
    a.remove_action(action(&a, &id, "Relire")).unwrap();
    sync(&a, &b);
    for (d, id) in [(&a, &id), (&b, &there)] {
        assert_eq!((actions(d, id), removed(d, id)), (vec!["Paul: Ranger".to_string()], vec!["Relire".to_string()]));
    }
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_summary_written_again_elsewhere_keeps_what_was_corrected_and_done_here() {
    let correct = |d: &Db, id: &str| {
        ignore(d.update_action(action(d, id, "Relire"), Some("Relire le devis"), None, None).unwrap());
        d.set_action_status(action(d, id, "Relire le devis"), "done").unwrap();
        ignore(d.update_decision(decision(d, id, "Livrer mardi"), "Livrer mercredi").unwrap());
        ignore(d.add_action(id, None, "Commander", None).unwrap());
        d.set_action_status(action(d, id, "Ranger"), "done").unwrap();
    };
    // The items themselves, whatever their order.
    let read = |d: &Db, id: &str| {
        let (mut decided, mut to_do) = (decisions(d, id), actions(d, id));
        decided.sort();
        to_do.sort();
        (d.get_report(id).unwrap().unwrap().markdown, decided, to_do)
    };
    for first in [true, false] {
        // It says the same: each keeps its row, its name, and what was made of it.
        let again = |d: &Db, id: &str| {
            summarize(
                d,
                id,
                "# Point\n\nOn livre mardi. Relire. Prévenir.",
                &["Livrer mardi"],
                &["Camille: Relire", "Paul: Ranger", "Zoé: Prévenir"],
            );
        };
        let (markdown, decided, to_do) = at_the_same_time(first, correct, again, read);
        assert_eq!(markdown, "# Point\n\nOn livre mardi. Relire. Prévenir.");
        assert_eq!(decided, ["Livrer mercredi"]);
        assert_eq!(to_do, ["*Camille: Relire le devis", "*Paul: Ranger", ": Commander", "Zoé: Prévenir"]);

        // It leaves out what was corrected: what the user typed stays, what was only ticked goes.
        let other = |d: &Db, id: &str| summarize(d, id, "# Tout autre chose", &["Attendre"], &["Zoé: Prévenir"]);
        let (markdown, decided, to_do) = at_the_same_time(first, correct, other, read);
        assert_eq!(markdown, "# Tout autre chose");
        assert_eq!(decided, ["Attendre", "Livrer mercredi"]);
        assert_eq!(to_do, ["*Camille: Relire le devis", ": Commander", "Zoé: Prévenir"]);
    }
}

#[test]
fn a_summary_edited_by_hand_is_replaced_by_a_later_one_and_stays_among_its_versions() {
    let edit = |d: &Db, id: &str| ignore(d.edit_report(id, "# Écrit à la main").unwrap());
    let again = |d: &Db, id: &str| summarize(d, id, "# Encore", &[], &[]);
    let versions = |d: &Db, id: &str| {
        let mut all: Vec<String> =
            d.report_versions(id).unwrap().iter().map(|v| d.get_report_version(id, v.version).unwrap().unwrap().markdown).collect();
        all.sort();
        (d.get_report(id).unwrap().unwrap().markdown, all.contains(&"# Écrit à la main".to_string()))
    };
    let (a, b, id, there) = shared();
    edit(&a, &id);
    capture(&a);
    later();
    again(&b, &there);
    sync(&a, &b);
    // Where it was written, its text can be brought back.
    assert_eq!(versions(&a, &id), ("# Encore".into(), true));
    assert_eq!(versions(&b, &there).0, "# Encore");
    assert_eq!(a.all(), b.all());
}

/// The three read each other, in the order of `pairs` (the reader first), until none has anything left to say: what
/// `read` finds, the same on all.
fn all_read<R: PartialEq + std::fmt::Debug>(devices: &[(Device, String); 3], pairs: &[(usize, usize)], read: impl Fn(&Db, &str) -> R) -> R {
    for round in 0.. {
        let before = devices.each_ref().map(|(d, _)| d.seq());
        for (to, from) in pairs.iter().chain(&[(0, 1), (1, 2), (2, 0), (1, 0), (2, 1), (0, 2)]) {
            devices[*to].0.read(&devices[*from].0);
        }
        if devices.each_ref().map(|(d, _)| d.seq()) == before {
            break;
        }
        assert!(round < 8, "they never agree");
    }
    let [first, second, third] = devices.each_ref().map(|(d, id)| (read(d, id), d.all(), d.waiting()));
    assert_eq!(first, second);
    assert_eq!(first, third);
    first.0
}

/// The actions and the decisions, with how many sentences each comes from, whether it is done or replaced, and what the
/// agent's check says of it.
fn all_said(d: &Db, id: &str) -> Vec<String> {
    let decisions = d.decisions(id).unwrap().into_iter().map(|d| {
        let sentences = d.source.map_or(0, |s| s.segment_ids.len());
        format!("{} < {sentences}, {}", d.text, d.replaced_by.as_deref().unwrap_or("-"))
    });
    let to_do = d.actions(id).unwrap().into_iter().map(|a| {
        let sentences = a.source.map_or(0, |s| s.segment_ids.len());
        format!("{} < {sentences}, {}, {}", a.text, a.status, a.check.map_or_else(|| "-".into(), |c| c.evidence))
    });
    decisions.chain(to_do).collect()
}

/// The third computer, that has not heard of what was corrected since, writes a summary that leaves it out: the one that
/// only knows of the first correction does not give that one again over the second.
#[test]
fn the_last_correction_stays_when_a_computer_that_is_behind_writes_a_summary_without_it() {
    // Who reads whom first, once the third has written its summary.
    let orders: [&[(usize, usize)]; 6] =
        [&[(0, 2)], &[(0, 2), (1, 0)], &[(1, 2), (0, 1)], &[(2, 0), (1, 2)], &[(2, 1), (0, 2)], &[(0, 2), (1, 2), (2, 0), (2, 1)]];
    for order in orders {
        let (a, b, id, there) = shared();
        let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
        sync(&a, &c);
        let third = c.meeting_of(&a, &id);
        let correct = |from: [&str; 2], to: [&str; 2]| {
            ignore(b.update_decision(decision(&b, &there, from[0]), to[0]).unwrap());
            ignore(b.update_action(action(&b, &there, from[1]), Some(to[1]), None, None).unwrap());
            capture(&b);
            later();
        };
        correct(["Livrer mardi", "Relire"], ["Livrer mercredi", "Relire le devis"]);
        a.read(&b);
        correct(["Livrer mercredi", "Relire le devis"], ["Livrer jeudi", "Relire le contrat"]);
        summarize(&c, &third, "# Tout autre chose", &["Attendre"], &["Zoé: Prévenir"]);
        capture(&c);
        let devices = [(a, id), (b, there), (c, third)];
        let (decided, to_do) = all_read(&devices, order, |d, id| (decisions(d, id), actions(d, id)));
        assert!(
            decided.contains(&"Livrer jeudi".to_string()) && !decided.contains(&"Livrer mercredi".to_string()),
            "{order:?} {decided:?}"
        );
        assert!(to_do.contains(&"Camille: Relire le contrat".to_string()) && to_do.len() == 2, "{order:?} {to_do:?}");
    }
}

/// A summary leaves out a decision and an action, and the next one says them again, on a computer that has not heard that the
/// user corrected them meanwhile. Nobody typed them again: what the user made of them stays.
#[test]
fn what_a_summary_says_again_after_another_left_it_out_undoes_no_correction_made_elsewhere() {
    for corrected_first in [true, false] {
        let (a, b, id, there) = shared();
        let correct = || {
            ignore(a.update_decision(decision(&a, &id, "Livrer mardi"), "Livrer jeudi").unwrap());
            ignore(a.update_action(action(&a, &id, "Relire"), Some("Relire le contrat"), None, None).unwrap());
            capture(&a);
            later();
        };
        if corrected_first {
            correct();
        }
        summarize(&b, &there, "# Tout autre chose", &["Attendre"], &["Zoé: Prévenir"]);
        capture(&b);
        later();
        if !corrected_first {
            correct();
        }
        summarize(&b, &there, "# Encore", &["Livrer mardi"], &["Camille: Relire"]);
        sync(&a, &b);
        sync(&a, &b);
        for (d, id) in [(&a, &id), (&b, &there)] {
            assert_eq!((decisions(d, id), actions(d, id)), (vec!["Livrer jeudi".into()], vec!["Camille: Relire le contrat".into()]));
        }
        assert_eq!(a.all(), b.all());
    }
}

/// Two computers each write a summary of the same meeting, neither having heard of the other's, and both say the same. What
/// the user made of a decision or an action of one stays, whichever was written last: nobody typed those of the other.
#[test]
fn a_first_summary_written_on_two_computers_undoes_nothing_of_what_the_user_made_of_either() {
    let said = |d: &Db, id: &str| summarize(d, id, "# Point", &["Livrer mardi"], &["Camille: Relire", "Paul: Ranger", "Zoé: Prévenir"]);
    let correct = |d: &Db, id: &str| {
        said(d, id);
        ignore(d.update_decision(decision(d, id, "Livrer mardi"), "Livrer jeudi").unwrap());
        ignore(d.update_action(action(d, id, "Relire"), Some("Relire le contrat"), None, None).unwrap());
        d.remove_action(action(d, id, "Ranger")).unwrap();
    };
    for (corrected_first, a_is_read_first) in [(true, true), (true, false), (false, true), (false, false)] {
        let (a, b) = pair();
        let id = meeting(&a, "Point", &["Bonjour Camille.", "Hublot est prêt."]);
        sync(&a, &b);
        let there = b.meeting_of(&a, &id);
        apart([(&a, &id, &correct), (&b, &there, &said)], !corrected_first);
        let (reader, other) = if a_is_read_first { (&b, &a) } else { (&a, &b) };
        reader.read(other);
        sync(&a, &b);
        sync(&a, &b);
        for (d, id) in [(&a, &id), (&b, &there)] {
            let mut to_do = actions(d, id);
            to_do.sort();
            let left = (decisions(d, id), to_do);
            let expected = (vec!["Livrer jeudi".to_string()], vec!["Camille: Relire le contrat".to_string(), "Zoé: Prévenir".into()]);
            assert_eq!(left, expected, "{corrected_first} {a_is_read_first}");
        }
        assert_eq!(a.all(), b.all());
    }
}

/// Two computers each write summaries of the same meeting, neither having heard of the other's. What the last one says is
/// there, as it says it, though the other computer had left it out since, and though the one that writes it had deleted the
/// meeting for good before, which came back.
#[test]
fn of_two_summaries_that_neither_computer_knew_the_last_one_is_whole() {
    let due = |d: &Db, id: &str, day: &str| {
        let action = NewAction { owner: Some("Camille".into()), text: "Relire".into(), due: Some(day.into()) };
        write_summary(d, id, &format!("# Pour {day}"), (&["Livrer mardi".to_string()], &[action]), &[], &opening(d, id));
    };
    let read = |d: &Db, id: &str| (decisions(d, id), column(d, &format!("SELECT due FROM actions WHERE meeting_id='{id}'")));
    let cases =
        [false, true].into_iter().flat_map(|gone| [(gone, true, true), (gone, true, false), (gone, false, true), (gone, false, false)]);
    for (had_deleted_it, left_out, a_is_read_first) in cases {
        let (a, b) = pair();
        let id = meeting(&a, "Point", &["Bonjour Camille.", "Hublot est prêt."]);
        sync(&a, &b);
        if had_deleted_it {
            let there = b.meeting_of(&a, &id);
            ignore(b.trash_meeting(&there).unwrap());
            ignore(b.delete_trashed_meetings(FromTrash::One(&there)).unwrap());
            a.rename_meeting(&id, "Point Cygne").unwrap();
            sync(&a, &b);
        }
        let there = b.meeting_of(&a, &id);
        due(&a, &id, "jeudi");
        capture(&a);
        if left_out {
            later();
            summarize(&a, &id, "# Tout autre chose", &["Attendre"], &[]);
            capture(&a);
        }
        later();
        due(&b, &there, "vendredi");
        let (reader, other) = if a_is_read_first { (&b, &a) } else { (&a, &b) };
        reader.read(other);
        sync(&a, &b);
        sync(&a, &b);
        for (d, id) in [(&a, &id), (&b, &there)] {
            let (decided, to_do) = read(d, id);
            assert!(decided.contains(&"Livrer mardi".to_string()), "{had_deleted_it} {left_out} {a_is_read_first} {decided:?}");
            assert_eq!(to_do, ["vendredi"], "{had_deleted_it} {left_out} {a_is_read_first}");
            assert_eq!(d.get_report(id).unwrap().unwrap().markdown, "# Pour vendredi");
        }
        assert_eq!(a.all(), b.all());
    }
}

/// A summary written again elsewhere, without knowing, words an action otherwise, and says more of whom it is for: what the
/// user made of it stays, whichever came first.
#[test]
fn a_summary_that_words_an_action_otherwise_elsewhere_changes_nothing_of_what_the_user_made_of_it() {
    let long = "Relire le devis du port avant la réunion";
    let first = |d: &Db, id: &str| summarize(d, id, "# Point", &["Attendre"], &[&format!("Camille: {long}")]);
    let otherwise = |d: &Db, id: &str| {
        summarize(d, id, "# Encore", &["Attendre"], &["Camille Martin: Relire le devis du port avant la grande réunion"]);
    };
    let removed = |d: &Db, id: &str| column(d, &format!("SELECT text FROM removed_actions WHERE meeting_id='{id}'"));
    for by_hand_first in [true, false] {
        let run = |by_hand: &dyn Fn(&Db, &str)| {
            let (a, b) = pair();
            let id = meeting(&a, "Point", &["Bonjour Camille."]);
            first(&a, &id);
            sync(&a, &b);
            let there = b.meeting_of(&a, &id);
            apart([(&a, &id, &by_hand), (&b, &there, &otherwise)], !by_hand_first);
            sync(&a, &b);
            sync(&a, &b);
            assert_eq!(a.all(), b.all());
            assert_eq!(a.shown(), b.shown());
            assert_eq!((actions(&a, &id), removed(&a, &id)), (actions(&b, &there), removed(&b, &there)));
            (actions(&a, &id), removed(&a, &id))
        };
        // Its words.
        let (listed, _) = run(&|d, id| ignore(d.update_action(action(d, id, long), Some("Relire le contrat"), None, None).unwrap()));
        assert_eq!(listed.len(), 1);
        assert!(listed[0].ends_with(": Relire le contrat"), "{by_hand_first} {listed:?}");
        // Whom it is for.
        let (listed, _) = run(&|d, id| ignore(d.update_action(action(d, id, long), None, Some(Some("Zoé")), None).unwrap()));
        assert!(listed[0].starts_with("Zoé: ") && listed.len() == 1, "{by_hand_first} {listed:?}");
        // That it is no action.
        let (listed, gone) = run(&|d, id| d.remove_action(action(d, id, long)).unwrap());
        assert_eq!((listed.len(), gone.len()), (0, 1), "{by_hand_first} {listed:?}");
    }
}

/// The same action corrected again on one computer, while a summary written on another one, that knows of the first
/// correction only, changes what the user left to it.
#[test]
fn a_summary_that_changes_the_rest_of_a_corrected_action_does_not_bring_an_earlier_correction_back() {
    for summary_first in [true, false] {
        let (a, b) = pair();
        let id = meeting(&a, "Point", &["Bonjour Camille."]);
        summarize(&a, &id, "# Point", &[], &["Camille: Relire le devis"]);
        ignore(a.update_action(action(&a, &id, "Relire le devis"), Some("Relire le contrat"), None, None).unwrap());
        sync(&a, &b);
        let there = b.meeting_of(&a, &id);
        let correct = |d: &Db, id: &str| {
            ignore(d.update_action(action(d, id, "Relire le contrat"), Some("Signer le contrat"), None, None).unwrap());
        };
        let again = |d: &Db, id: &str| summarize(d, id, "# Encore", &[], &["Camille Martin: Relire le devis"]);
        apart([(&a, &id, &correct), (&b, &there, &again)], summary_first);
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!(a.all(), b.all());
        let listed = actions(&a, &id);
        assert_eq!(listed, actions(&b, &there));
        assert!(listed.len() == 1 && listed[0].ends_with(": Signer le contrat"), "{summary_first} {listed:?}");
    }
}

/// The date a user set, moved by the summary of a later meeting: that is none of the user's doing, and does not undo the
/// correction of the action made elsewhere meanwhile.
#[test]
fn a_date_that_a_later_meeting_moves_does_not_undo_a_correction_made_elsewhere_meanwhile() {
    for summary_first in [true, false] {
        let (a, b) = pair();
        let [id, next] = ["Point", "Suite"].map(|title| meeting(&a, title, &["Bonjour."]));
        summarize(&a, &id, "# Point", &[], &["Camille: Relire le devis"]);
        ignore(a.update_action(action(&a, &id, "Relire le devis"), None, None, Some(Some("2026-12-10"))).unwrap());
        // Before the meeting that moves it.
        run(&a, "UPDATE actions SET due_edited_at='2026-11-30T09:00:00Z'", &[]);
        sync(&a, &b);
        let [there, next] = [&id, &next].map(|id| b.meeting_of(&a, id));
        let correct = |d: &Db, id: &str| {
            ignore(d.update_action(action(d, id, "Relire le devis"), Some("Signer le devis"), None, None).unwrap());
        };
        let moves = |d: &Db, id: &str| {
            let action = ContinuedAction { id: action(d, id, "Relire le devis"), text: "Relire le devis".into(), due: "2026-12-20".into() };
            write_summary(d, &next, "# Suite", (&[], &[]), &[action], &opening(d, &next));
            assert_eq!(texts(d, "SELECT due FROM actions"), ["2026-12-20"]);
        };
        apart([(&a, &id, &correct), (&b, &there, &moves)], summary_first);
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!(a.all(), b.all());
        for d in [&a, &b] {
            assert_eq!(texts(d, "SELECT text || ', ' || due FROM actions"), ["Signer le devis, 2026-12-10"], "{summary_first}");
        }
    }
}

/// What is said of an action or of a decision (its sentences, that it is done or replaced, what the check found) goes where
/// it goes, and stays where it stays: a summary that leaves it out elsewhere says nothing of that.
#[test]
fn what_is_said_of_a_corrected_item_stays_with_it_when_a_summary_leaves_it_out_elsewhere() {
    // What the third reads first, and who hears of its summary first. Then whether the user had corrected both
    // before all that was said of them, or after.
    let orders: [&[(usize, usize)]; 5] = [&[(0, 2)], &[(1, 2)], &[(2, 0), (0, 2)], &[(2, 1), (1, 2)], &[(0, 2), (2, 0), (1, 0), (2, 1)]];
    for (order, corrected_first) in orders.iter().flat_map(|order| [(order, true), (order, false)]) {
        let (a, b, id, there) = shared();
        let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
        let next = meeting(&a, "Suite", &["On change."]);
        sync(&a, &c);
        let third = c.meeting_of(&a, &id);
        let correct = || {
            ignore(a.update_decision(decision(&a, &id, "Livrer mardi"), "Livrer mercredi").unwrap());
            ignore(a.update_action(action(&a, &id, "Relire"), Some("Relire le devis"), None, None).unwrap());
            capture(&a);
            later();
        };
        if corrected_first {
            correct();
        }
        let first = |rows: Vec<i64>| rows[0];
        let relire = first(a.actions(&id).unwrap().iter().filter(|a| a.text.starts_with("Relire")).map(|a| a.id).collect());
        a.set_action_status(relire, "done").unwrap();
        ignore(a.set_action_check(relire, Some((CheckStatus::Done, "Vu", None))).unwrap());
        let replaced = ReplacedDecision { id: a.decisions(&id).unwrap()[0].id, by: "Livrer vendredi".into() };
        a.set_replaced_decisions(&next, &[replaced]).unwrap();
        capture(&a);
        later();
        if !corrected_first {
            // The two others know of what was said of them, not that they were corrected.
            b.read(&a);
            c.read(&a);
            correct();
        }
        summarize(&c, &third, "# Tout autre chose", &["Attendre"], &["Zoé: Prévenir"]);
        capture(&c);
        let devices = [(a, id), (b, there), (c, third)];
        let said = all_read(&devices, order, all_said);
        let mut kept: Vec<_> = said.iter().filter(|said| said.starts_with("Livrer") || said.starts_with("Relire")).cloned().collect();
        kept.sort();
        // What the check had found was of the former words.
        let found = if corrected_first { "Vu" } else { "-" };
        let expected = ["Livrer mercredi < 1, Livrer vendredi".to_string(), format!("Relire le devis < 1, done, {found}")];
        assert_eq!(kept, expected, "{order:?} {corrected_first} {said:?}");
        assert_eq!(said.len(), 4, "{order:?} {corrected_first} {said:?}");
    }
}

/// An action the user corrected on one computer after it was removed on another, neither knowing, is in the list again. That
/// only follows from the two: removed since on a third one, that has not heard of it, it is removed.
#[test]
fn an_action_put_back_in_the_list_by_a_correction_may_be_removed_again_elsewhere_meanwhile() {
    let removed = |d: &Db, id: &str| column(d, &format!("SELECT text FROM removed_actions WHERE meeting_id='{id}'"));
    for third_reads_first in [true, false] {
        let (a, b, id, there) = shared();
        let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
        sync(&a, &c);
        let third = c.meeting_of(&a, &id);
        let remove = |d: &Db, id: &str| d.remove_action(action(d, id, "Relire")).unwrap();
        let correct = |d: &Db, id: &str| ignore(d.update_action(action(d, id, "Relire"), Some("Relire le devis"), None, None).unwrap());
        apart([(&b, &there, &remove), (&a, &id, &correct), (&c, &third, &remove)], false);
        later();
        sync(&a, &b);
        sync(&a, &b);
        for (d, id) in [(&a, &id), (&b, &there)] {
            assert_eq!((actions(d, id).len(), removed(d, id).len()), (2, 0));
        }
        let first = if third_reads_first { (2, 0) } else { (0, 2) };
        let (listed, gone) = all_read(&[(a, id), (b, there), (c, third)], &[first], |d, id| (actions(d, id), removed(d, id)));
        assert_eq!((listed, gone), (vec!["Paul: Ranger".to_string()], vec!["Relire".to_string()]), "{third_reads_first}");
    }
}
