//! What two devices type and decide of one meeting at the same time: its lines, its context, its actions and
//! its decisions. Made-up data only.

use super::meeting_testing::*;
use super::testing::*;
use crate::db::Db;
use crate::model::{CheckStatus, ReplacedDecision};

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
