//! What takes a meeting away, from one device to the others: its lock, the trash, its deletion, and what its
//! project had drawn from it. Made-up data only.

use super::apply::Applied;
use super::capture::Captured;
use super::deletions::Held;
use super::joining_tests::copied;
use super::meeting_apply_tests::full;
use super::meeting_testing::*;
use super::objects;
use super::testing::*;
use crate::db::memos::MemoChange;
use crate::db::{Db, ExtractFilter, FromTrash, Withdrawn};
use crate::device_sync::exchange::{ANSWER_BYTES, Engine, PAGE_OBJECTS};
use crate::device_sync::state::{Kind, SECRET};
use crate::device_sync::wire::Want;
use crate::model::{CheckStatus, JobKind, ReplacedDecision};
use serde_json::json;
use std::time::Duration;

fn is_confidential(db: &Db, id: &str) -> bool {
    db.get_meeting(id).unwrap().unwrap().confidential
}

/// Two meetings of a project, each with an action whose check says « En cours », and the status the project
/// drew from them. The second one replaced the decision of the first.
fn checked_project(db: &Db) -> (i64, [String; 2]) {
    let p = project(db, "Cygne", "");
    let meetings = ["Point", "Suite"].map(|title| {
        let id = meeting(db, title, &["Bonjour.", "Hublot est prêt."]);
        ignore(db.attach_meeting(&id, Some(p)).unwrap());
        summarize(db, &id, "# Résumé", &["Livrer"], &["Camille: Relire"]);
        id
    });
    let replaced = ReplacedDecision { id: decision(db, &meetings[0], "Livrer"), by: "Livrer mardi".into() };
    db.set_replaced_decisions(&meetings[1], &[replaced]).unwrap();
    derive(db, p, &meetings);
    (p, meetings)
}

/// The agent checks the actions of the meetings and writes the status of their project `p`.
fn derive(db: &Db, p: i64, meetings: &[String]) {
    derive_as(db, p, meetings, "En cours", "Tout avance");
}

fn derive_as(db: &Db, p: i64, meetings: &[String], check: &str, status: &str) {
    for id in meetings {
        ignore(db.set_action_check(action(db, id, "Relire"), Some((CheckStatus::InProgress, check, None))).unwrap());
    }
    db.save_project_status(p, status, None).unwrap();
}

/// What the project `p` drew from its meetings: its status, and what the checks say.
fn drawn(db: &Db, p: i64) -> Vec<String> {
    let mut all = column(db, &format!("SELECT markdown FROM project_status WHERE project_id={p} AND markdown <> ''"));
    all.extend(column(db, "SELECT check_evidence FROM actions WHERE check_evidence IS NOT NULL"));
    all
}

#[test]
fn a_lock_that_took_away_what_a_project_drew_comes_off_from_any_device() {
    for (locks, unlocks) in [(0, 1), (1, 0), (0, 0), (1, 1)] {
        let (a, b) = pair();
        let (p, meetings) = checked_project(&a);
        sync(&a, &b);
        let there = meetings.each_ref().map(|id| b.meeting_of(&a, id));
        let on = [(&a, p, &meetings), (&b, b.same(&a, Kind::Project, p), &there)];
        assert_eq!(drawn(&b, on[1].1), ["Tout avance", "En cours", "En cours"]);

        // A meeting alone.
        let (d, _, ids) = on[locks];
        d.set_confidential(&ids[0], true).unwrap();
        sync(&a, &b);
        for (d, p, ids) in on {
            assert!(is_confidential(d, &ids[0]) && !is_confidential(d, &ids[1]));
            assert_eq!(drawn(d, p), Vec::<String>::new());
        }
        let (d, _, ids) = on[unlocks];
        d.set_confidential(&ids[0], false).unwrap();
        sync(&a, &b);
        for (d, _, ids) in on {
            assert!(!is_confidential(d, &ids[0]), "locked by {locks}, unlocked by {unlocks}");
        }
        assert_eq!(a.all(), b.all());

        // The whole project.
        let (d, p, ids) = on[locks];
        derive(d, p, ids);
        sync(&a, &b);
        later();
        lock_project(d, p, true);
        sync(&a, &b);
        for (d, p, ids) in on {
            assert!(d.get_project(p).unwrap().unwrap().confidential && ids.iter().all(|id| is_confidential(d, id)));
            assert_eq!(drawn(d, p), Vec::<String>::new());
        }
        let (d, p, ids) = on[unlocks];
        lock_project(d, p, false);
        ids.iter().for_each(|id| d.set_confidential(id, false).unwrap());
        sync(&a, &b);
        for (d, p, ids) in on {
            let project = d.get_project(p).unwrap().unwrap().confidential;
            assert!(!project && ids.iter().all(|id| !is_confidential(d, id)), "locked by {locks}, unlocked by {unlocks}");
        }
        assert_eq!(a.all(), b.all());
        assert_eq!(a.shown(), b.shown());
    }
}

#[test]
fn a_decision_stays_replaced_where_the_meeting_that_replaced_it_is_locked_too() {
    // The meeting that replaced it is read before the other, or after.
    for made_first in [false, true] {
        let (a, b) = pair();
        let mut meetings = ["Point", "Suite"].map(|title| meeting(&a, title, &["Bonjour."]));
        if made_first {
            meetings.reverse();
        }
        let [old, next] = &meetings;
        summarize(&a, old, "# Point", &["Livrer mardi"], &[]);
        let replaced = ReplacedDecision { id: decision(&a, old, "Livrer mardi"), by: "Livrer vendredi".into() };
        a.set_replaced_decisions(next, &[replaced]).unwrap();
        sync(&a, &b);
        let there = b.meeting_of(&a, old);
        let by = |d: &Db, id: &str| d.decisions(id).unwrap()[0].replaced_by.clone();
        for confidential in [true, false] {
            a.set_confidential(next, confidential).unwrap();
            sync(&a, &b);
            assert_eq!(is_confidential(&b, &b.meeting_of(&a, next)), confidential);
            let both = [by(&a, old), by(&b, &there)];
            assert_eq!(both, [Some("Livrer vendredi".to_string()), Some("Livrer vendredi".into())], "{made_first} {confidential}");
        }
    }
}

/// Whether the devices tell each other something that holds `word`.
fn tells(d: &Device, word: &str) -> bool {
    d.all().values().any(|value| value.to_string().contains(word))
}

/// What another meeting replaced in a decision, whoever says so, quotes that meeting: it goes no further once that one is
/// known to be confidential, or gone.
#[test]
fn what_a_withdrawn_meeting_had_replaced_is_told_no_further_by_who_knows_it_is() {
    let ways: [(&str, Delete); 2] = [("locked", |d, id| d.set_confidential(id, true).unwrap()), ("deleted", erase_meeting)];
    for (what, withdraw) in ways {
        let (a, b) = pair();
        let [old, next] = ["Point", "Suite"].map(|title| meeting(&a, title, &["Bonjour."]));
        summarize(&a, &old, "# Point", &["Livrer mardi"], &[]);
        sync(&a, &b);
        let c = third(&a, &b);
        let [old_there, next_there] = [&old, &next].map(|id| b.meeting_of(&a, id));
        withdraw(&b, &next_there);
        capture(&b);
        // Written by one that has not heard of it.
        later();
        let replaced = ReplacedDecision { id: decision(&a, &old, "Livrer mardi"), by: "Livrer vendredi".into() };
        a.set_replaced_decisions(&next, &[replaced]).unwrap();
        b.read(&a);
        assert_eq!((b.waiting(), tells(&b, "vendredi")), (vec![], false), "{what}");
        c.read(&b);
        assert!(!tells(&c, "vendredi"), "{what}");
        // The one that said so hears of it: they all say the same.
        sync(&a, &b);
        sync(&b, &c);
        for d in [&a, &b, &c] {
            assert_eq!((d.waiting(), tells(d, "vendredi")), (vec![], false), "{what}");
        }
        assert_eq!(of_meetings(&a), of_meetings(&b), "{what}");
        assert_eq!(of_meetings(&b), of_meetings(&c), "{what}");
        if what == "locked" {
            // Its user still sees what replaced the decision, and the others too once that is public again.
            let by = |d: &Db, id: &str| d.decisions(id).unwrap()[0].replaced_by.clone();
            assert_eq!([by(&a, &old), by(&b, &old_there)], [Some("Livrer vendredi".to_string()), Some("Livrer vendredi".into())]);
            b.set_confidential(&next_there, false).unwrap();
            sync(&a, &b);
            sync(&b, &c);
            for (d, id) in [(&a, &old), (&b, &old_there), (&c, &c.meeting_of(&a, &old))] {
                assert_eq!((by(d, id).as_deref(), d.waiting(), tells(d, "vendredi")), (Some("Livrer vendredi"), vec![], true));
            }
        }
    }
}

/// A computer that joined since knows the lock of the meeting, and nothing else of it.
#[test]
fn what_a_meeting_that_never_came_had_replaced_is_told_no_further_once_it_is_known_to_be_confidential() {
    let (a, b) = pair();
    let [old, next] = ["Point", "Suite"].map(|title| meeting(&a, title, &["Bonjour."]));
    summarize(&a, &old, "# Point", &["Livrer mardi"], &[]);
    sync(&a, &b);
    b.set_confidential(&b.meeting_of(&a, &next), true).unwrap();
    capture(&b);
    later();
    let replaced = ReplacedDecision { id: decision(&a, &old, "Livrer mardi"), by: "Livrer vendredi".into() };
    a.set_replaced_decisions(&next, &[replaced]).unwrap();
    let c = Device::joining(3);
    let told = a.name(&old);
    // Nothing is known of the other meeting yet: it may come.
    c.read_only(&a, |want| want.u == told);
    assert_eq!((c.waiting().len(), tells(&c, "vendredi")), (1, true));
    c.read(&b);
    assert_eq!((c.waiting(), tells(&c, "vendredi")), (vec![], false));
    // The one that said so has heard of the lock, and told others it was over, when it comes off: it says it again.
    a.read(&b);
    capture(&a);
    b.set_confidential(&b.meeting_of(&a, &next), false).unwrap();
    for (to, from) in [(&a, &b), (&b, &a), (&c, &a), (&c, &b), (&a, &c), (&b, &c)] {
        to.read(from);
    }
    for d in [&a, &b, &c] {
        assert_eq!((d.waiting(), tells(d, "vendredi")), (vec![], true));
    }
}

/// Whoever had heard of it from another computer, and says so in its files, is to write them again.
#[test]
fn what_a_withdrawn_meeting_had_replaced_is_said_too_much_by_who_said_it() {
    let (a, b) = pair();
    let [old, next] = ["Point", "Suite"].map(|title| meeting(&a, title, &["Bonjour."]));
    summarize(&a, &old, "# Point", &["Livrer mardi"], &[]);
    sync(&a, &b);
    let c = third(&a, &b);
    b.set_confidential(&b.meeting_of(&a, &next), true).unwrap();
    capture(&b);
    later();
    let replaced = ReplacedDecision { id: decision(&a, &old, "Livrer mardi"), by: "Livrer vendredi".into() };
    a.set_replaced_decisions(&next, &[replaced]).unwrap();
    let told = a.name(&old);
    assert!(!takes_back(&c, &|| c.read_only(&a, |want| want.u == told)));
    assert!(tells(&c, "vendredi"));
    b.read(&a);
    // Of the lock, that says so too, nothing is heard yet.
    assert!(takes_back(&c, &|| c.read_only(&b, |want| want.u == told)));
    assert!(!tells(&c, "vendredi"));
}

/// What `to` still waits for of the meeting named `uid`, once it has read it on `from`: the last part of each path.
fn waits(to: &Device, from: &Device, uid: &str) -> Vec<String> {
    to.read_only(from, |want| want.u == uid);
    let mut all: Vec<String> = to.waiting().iter().filter_map(|path| Some(path.rsplit_once('/')?.1.to_string())).collect();
    all.sort();
    all
}

/// What this computer cannot show of an action or a decision yet is no longer waited for once that is gone.
#[test]
fn what_waits_to_be_said_of_an_item_goes_with_it() {
    let (a, b) = pair();
    let [old, next] = ["Point", "Suite"].map(|title| meeting(&a, title, &["Bonjour."]));
    sync(&a, &b);
    let there = b.meeting_of(&a, &old);
    hide(&b, &there, 1);
    // Said in the aside, and replaced in a meeting never heard of.
    erase_meeting(&b, &b.meeting_of(&a, &next));
    b.engine.finish().unwrap();
    summarize(&a, &old, "# Point", &["Livrer mardi"], &["Camille: Relire le devis"]);
    let replaced = ReplacedDecision { id: decision(&a, &old, "Livrer mardi"), by: "Livrer vendredi".into() };
    let last = meeting(&a, "Fin", &["Au revoir."]);
    a.set_replaced_decisions(&last, &[replaced]).unwrap();
    let told = a.name(&old);
    assert_eq!(waits(&b, &a, &told), ["from", "from", "replaced"]);
    summarize(&a, &old, "# Relu", &[], &[]);
    assert_eq!(waits(&b, &a, &told), Vec::<String>::new());
    assert!(!b.all().keys().any(|path| ["/from", "/replaced"].iter().any(|part| path.ends_with(part))), "{:?}", b.all());
}

/// The same, said by a computer that had not heard it was gone: whoever took it away says nothing of that.
#[test]
fn what_is_said_of_an_item_gone_meanwhile_is_waited_for_by_nobody() {
    let (a, b) = pair();
    let old = meeting(&a, "Point", &["Bonjour."]);
    summarize(&a, &old, "# Point", &["Livrer mardi"], &["Camille: Relire le devis"]);
    sync(&a, &b);
    let c = third(&a, &b);
    let there = c.meeting_of(&a, &old);
    summarize(&a, &old, "# Relu", &[], &[]);
    capture(&a);
    later();
    // Checked by a later version of the app, and replaced in a meeting the others have not heard of.
    ignore(c.set_action_check(action(&c, &there, "Relire le devis"), Some((CheckStatus::InProgress, "En cours", None))).unwrap());
    run(&c, "UPDATE actions SET check_status='blocked'", &[]);
    let replaced = ReplacedDecision { id: decision(&c, &there, "Livrer mardi"), by: "Livrer vendredi".into() };
    c.set_replaced_decisions(&meeting(&c, "Suite", &["On change."]), &[replaced]).unwrap();
    let told = a.name(&old);
    assert_eq!(waits(&b, &c, &told), ["check", "replaced"]);
    assert_eq!(waits(&b, &a, &told), Vec::<String>::new());
    for (one, other) in [(&b, &c), (&a, &c), (&a, &b), (&b, &c)] {
        sync(one, other);
    }
    for d in [&a, &b, &c] {
        assert_eq!((d.all(), d.waiting()), (a.all(), vec![]));
        assert_eq!((count(d, "actions"), count(d, "decisions")), (0, 0));
    }
}

/// The meeting that replaced the decision, deleted for good, comes back in the same reading, before the other or after.
#[test]
fn what_replaced_a_decision_stays_when_its_meeting_comes_back() {
    for made_first in [false, true] {
        let (a, b) = pair();
        let mut meetings = ["Point", "Suite"].map(|title| meeting(&a, title, &["Bonjour."]));
        if made_first {
            meetings.reverse();
        }
        let [old, next] = &meetings;
        summarize(&a, old, "# Point", &["Livrer mardi"], &[]);
        sync(&a, &b);
        erase_meeting(&b, &b.meeting_of(&a, next));
        capture(&b);
        // One that has not heard of it goes on with both.
        later();
        let replaced = ReplacedDecision { id: decision(&a, old, "Livrer mardi"), by: "Livrer vendredi".into() };
        a.set_replaced_decisions(next, &[replaced]).unwrap();
        a.rename_meeting(next, "Suite et fin").unwrap();
        b.read(&a);
        assert!(b.try_meeting_of(&a, next).is_some(), "{made_first}");
        let by = b.decisions(&b.meeting_of(&a, old)).unwrap()[0].replaced_by.clone();
        assert_eq!((by.as_deref(), b.waiting(), tells(&b, "vendredi")), (Some("Livrer vendredi"), vec![], true), "{made_first}");
    }
}

/// What was drawn from something by a computer that had not heard it was withdrawn is over once it has: it is to go from the
/// files of the others too, though they had taken back what they said long before.
#[test]
fn what_was_drawn_from_something_withdrawn_is_said_too_much_everywhere_once_it_is_over() {
    // The lock of the project is that of the meeting itself.
    for (what, withdraw) in &WITHDRAWS[1..] {
        let (a, b, p, meetings, read) = quoting_a_note();
        let c = third(&a, &b);
        withdraw(&b, b.same(&a, Kind::Project, p), &meetings.each_ref().map(|id| b.meeting_of(&a, id)), b.same(&a, Kind::Note, read));
        c.read(&b);
        later();
        // Not from it, or said again: nothing goes.
        assert!(
            !takes_back(&c, &|| {
                derive_as(&a, p, &meetings[..1], "Presque", "Tout est presque prêt");
                c.read(&a);
            }),
            "{what}"
        );
        let quotes = |markdown: &str| format!("# Relu\n\n{markdown}\n\n## {}\n\nVu dans une note.\n", crate::correlate::SECTION);
        assert!(
            !takes_back(&c, &|| {
                ignore(a.edit_report(&meetings[0], &quotes("Le point relu.")).unwrap());
                c.read(&a);
            }),
            "{what}"
        );
        a.read(&b);
        assert!(takes_back(&c, &|| c.read(&a)), "{what}");
    }
}

/// The same when it had been drawn before that, and a third computer only heard of it afterwards: the status of the project, or
/// what a meeting says of the note.
#[test]
fn what_was_drawn_from_something_withdrawn_since_is_said_too_much_once_it_is_over() {
    for ((what, withdraw), is_the_status) in WITHDRAWS[1..].iter().zip([true, true, false, false]) {
        let (a, b) = pair();
        let p = project(&a, "Cygne", "");
        let meetings = ["Point", "Suite"].map(|title| {
            let id = meeting(&a, title, &["Bonjour."]);
            ignore(a.attach_meeting(&id, Some(p)).unwrap());
            summarize(&a, &id, "# Point", &["Livrer"], &["Camille: Relire"]);
            id
        });
        sync(&a, &b);
        let c = third(&a, &b);
        derive(&a, p, &meetings);
        let read = quote_a_note(&a, &meetings[0]);
        let note = a.uid(Kind::Note, read);
        b.read_only(&a, |want| want.u == note);
        withdraw(&b, b.same(&a, Kind::Project, p), &meetings.each_ref().map(|id| b.meeting_of(&a, id)), b.same(&a, Kind::Note, read));
        c.read(&b);
        c.read(&a);
        assert!(!drawn(&c, c.same(&a, Kind::Project, p)).is_empty(), "{what}");
        a.read(&b);
        let told = if is_the_status { a.uid(Kind::Project, p) } else { a.name(&meetings[0]) };
        assert!(takes_back(&c, &|| c.read_only(&a, |want| want.u == told)), "{what}");
        c.read(&a);
        assert_eq!(a.all(), c.all(), "{what}");
    }
}

/// What follows from the lock of a meeting is as old as it is, not what the user does next.
#[test]
fn what_is_written_after_a_lock_came_was_not_written_with_it() {
    let (a, b) = pair();
    let [locked, id] = ["Paie", "Point"].map(|title| meeting(&a, title, &["Bonjour."]));
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    a.set_confidential(&locked, true).unwrap();
    sync(&a, &b);
    let rename = |title: &'static str| move |d: &Db, id: &str| d.rename_meeting(id, title).unwrap();
    apart([(&a, &id, &rename("Bilan")), (&b, &there, &rename("Retour"))], false);
    sync(&a, &b);
    let title = |d: &Db, id: &str| d.get_meeting(id).unwrap().unwrap().title.unwrap();
    assert_eq!([title(&a, &id), title(&b, &there)], ["Retour", "Retour"]);
    assert_eq!(a.all(), b.all());
}

/// The passages kept of the meeting `id`.
fn extracts(db: &Db, id: &str) -> usize {
    db.extracts(&ExtractFilter { meeting_id: Some(id), ..Default::default() }).unwrap().len()
}

/// What the transactions of `d` withdrew since the last time.
fn withdrawn(d: &Device) -> Vec<Withdrawn> {
    d.told().into_iter().flat_map(|done| done.withdrawn).collect()
}

#[test]
fn a_lock_received_takes_away_all_a_lock_of_the_user_does() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour.", "Hublot est prêt."]);
    ignore(a.attach_meeting(&id, Some(project(&a, "Cygne", ""))).unwrap());
    summarize(&a, &id, "# Point", &["Livrer"], &["Camille: Relire"]);
    ignore(a.create_extract(&id, &[sentence(&a, &id, 1)], None).unwrap());
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    let cites = note(&b, "Cite", &format!("Voir [Point](steno:meeting/{there})"));
    assert_eq!((extracts(&b, &there), b.chapters(&there).unwrap().len(), is_secret(&b, cites)), (1, 1, false));
    ignore(b.keep_meeting_audio(&there).unwrap());
    ignore(b.enqueue_job(JobKind::Correlate, Some(&there), &json!({})).unwrap());
    b.told();

    a.set_confidential(&id, true).unwrap();
    sync(&a, &b);
    assert!(is_confidential(&b, &there) && is_secret(&b, cites));
    assert_eq!((extracts(&b, &there), b.chapters(&there).unwrap().len()), (0, 0));
    assert_eq!((count(&b, "meeting_audio"), column(&b, "SELECT status FROM jobs")), (0, vec!["cancelled".into()]));
    // For the core to stop what runs, and to delete the audio it kept; and for the screens to show the note and the
    // project as they are now.
    let all = b.told();
    let is_all = |done: &Applied| {
        let locked = done.withdrawn.iter().any(|w| w.confidential == [there.clone()] && w.memos == [cites] && w.notes_rev_raised);
        locked && done.notes.contains(&cites) && done.projects
    };
    assert!(all.iter().any(is_all), "{all:?}");
    assert_eq!(a.all(), b.all());

    // Public again, it has what it had, but for what the lock deleted.
    b.set_confidential(&there, false).unwrap();
    sync(&a, &b);
    assert!(!is_confidential(&a, &id));
    assert_eq!((transcript(&a, &id).len(), actions(&a, &id).len(), extracts(&a, &id)), (2, 1, 0));
    assert_eq!(a.shown(), b.shown());
}

#[test]
fn a_confidential_meeting_never_told_is_not_told_once_there_is_a_group() {
    let (a, b) = pair();
    let secret = meeting(&a, "Paie", &["Un montant."]);
    a.set_confidential(&secret, true).unwrap();
    summarize_locally(&a, &secret);
    sync(&a, &b);
    assert_eq!(count(&b, "meetings"), 0);
    assert!(a.all().keys().all(|path| !path.starts_with("meeting ")));
    a.set_confidential(&secret, false).unwrap();
    sync(&a, &b);
    assert_eq!(transcript(&b, &b.meeting_of(&a, &secret)), ["1 Un montant."]);
}

/// The AI of the computer writes the summary of a confidential meeting.
fn summarize_locally(db: &Db, id: &str) {
    ignore(db.save_report(id, "# Écrit ici", Some("local"), None, false).unwrap());
}

#[test]
fn what_was_said_or_typed_under_a_lock_is_made_public_by_its_author_only() {
    type Act = fn(&Db, &str);
    let acts: [(&str, Act); 9] = [
        ("a line", |d, id| ignore(line(d, id, "Tapé sous le verrou"))),
        ("a line that cites the meeting", |d, id| ignore(line(d, id, &format!("Tapé sous le verrou, voir [ici](steno:meeting/{id})")))),
        ("a line that cites it now", |d, id| {
            d.update_note(d.notes(id).unwrap()[0].id, &format!("Tapé sous le verrou, voir [ici](steno:meeting/{id})")).unwrap();
        }),
        ("a line changed", |d, id| d.update_note(d.notes(id).unwrap()[0].id, "Tapé sous le verrou").unwrap()),
        ("a correction", |d, id| correct(d, id, 1, "Tapé sous le verrou")),
        ("a context", |d, id| d.set_meeting_context(id, "Tapé sous le verrou", None).unwrap()),
        ("an action", |d, id| ignore(d.add_action(id, None, "Tapé sous le verrou", None).unwrap())),
        ("a sentence", |d, id| ignore(say(d, id, "Tapé sous le verrou"))),
        ("a title", |d, id| d.rename_meeting(id, "Tapé sous le verrou").unwrap()),
    ];
    for (what, act) in acts {
        let (a, b) = pair();
        let id = meeting(&a, "Point", &["Bonjour."]);
        line(&a, &id, "Une ligne");
        sync(&a, &b);
        let there = b.meeting_of(&a, &id);
        a.set_confidential(&id, true).unwrap();
        sync(&a, &b);
        act(&b, &there);
        sync(&a, &b);
        a.set_confidential(&id, false).unwrap();
        sync(&a, &b);
        let says = |d: &Device| serde_json::to_string(&d.all()).unwrap().contains("Tapé sous le verrou");
        assert!(!is_confidential(&a, &id) && is_confidential(&b, &there), "{what}");
        assert!(!says(&a) && !says(&b), "{what}");
        // What the other writes still comes.
        line(&a, &id, "Une autre ligne");
        sync(&a, &b);
        assert!(lines(&b, &there).contains(&"Une autre ligne".to_string()) && !says(&b), "{what}");
        b.set_confidential(&there, false).unwrap();
        sync(&a, &b);
        assert!(!is_confidential(&b, &there) && says(&a), "{what}");
        assert_eq!(a.all(), b.all(), "{what}");
        assert_eq!(a.shown(), b.shown(), "{what}");
    }
}

#[test]
fn what_was_typed_under_a_lock_stays_confidential_when_something_else_replaces_it() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    line(&a, &id, "Une ligne");
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    a.set_confidential(&id, true).unwrap();
    sync(&a, &b);
    // On the second computer, under the lock; then on the first, once it is public again.
    let act = |d: &Db, id: &str, text: &str| {
        d.update_note(d.notes(id).unwrap()[0].id, text).unwrap();
        d.set_meeting_context(id, text, None).unwrap();
        say(d, id, text);
    };
    act(&b, &there, "Caché ici");
    // Not at the same moment as the other one: it would be the same sentence, understood otherwise.
    run(&b, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE text='Caché ici'", &[]);
    capture(&b);
    later();
    a.set_confidential(&id, false).unwrap();
    act(&a, &id, "Écrit après");
    sync(&a, &b);
    sync(&a, &b);
    assert!(is_confidential(&b, &there) && !is_confidential(&a, &id));
    assert_eq!((lines(&a, &id), transcript(&a, &id)), (vec!["Écrit après".into()], vec!["1 Bonjour.".into(), "2 Écrit après".into()]));
    assert!(!serde_json::to_string(&b.all()).unwrap().contains("Caché ici"));
    let mut both = lines(&b, &there);
    both.sort();
    assert_eq!(both, ["Caché ici", "Écrit après"]);
    assert_eq!(column(&b, "SELECT text FROM context_files"), ["Caché ici"]);
    assert_eq!(transcript(&b, &there).len(), 3);
    // Its user makes it public: the other has it all.
    b.set_confidential(&there, false).unwrap();
    sync(&a, &b);
    let mut both = lines(&a, &id);
    both.sort();
    assert_eq!(both, ["Caché ici", "Écrit après"]);
    assert_eq!((transcript(&a, &id).len(), column(&a, "SELECT text FROM context_files")), (3, vec!["Caché ici".into()]));
    assert_eq!(a.all(), b.all());
}

#[test]
fn what_was_said_under_a_lock_stays_confidential_when_something_else_was_said_elsewhere_since() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    a.set_confidential(&id, true).unwrap();
    sync(&a, &b);
    // Nothing else is written: only the transcripts say that something was said under the lock.
    say(&b, &there, "Entre nous.");
    run(&b, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE seq=2", &[]);
    capture(&b);
    later();
    a.set_confidential(&id, false).unwrap();
    say(&a, &id, "On reprend.");
    sync(&a, &b);
    sync(&a, &b);
    assert!(is_confidential(&b, &there) && !is_confidential(&a, &id));
    assert_eq!((transcript(&a, &id), transcript(&b, &there).len()), (vec!["1 Bonjour.".into(), "2 On reprend.".into()], 3));
    b.set_confidential(&there, false).unwrap();
    sync(&a, &b);
    assert_eq!((transcript(&a, &id).len(), is_confidential(&b, &there)), (3, false));
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_line_held_back_by_what_it_cites_is_neither_lost_nor_a_reason_to_stay_locked() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    line(&a, &id, "Une ligne");
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    // Typed in a public meeting: what they cite is confidential.
    let pay = note(&b, "Paie", "Un montant");
    lock(&b, pay, true);
    b.update_note(b.notes(&there).unwrap()[0].id, &format!("Une ligne, selon [Paie](steno:note/{pay})")).unwrap();
    // Two lines of the same second.
    line_at(&b, &there, &format!("Voir [Paie](steno:note/{pay})"), "2026-12-01T08:40:00Z");
    line_at(&a, &id, "Écrite ailleurs", "2026-12-01T08:40:00Z");
    let held_back = |a: &Device, b: &Device| {
        assert_eq!(lines(a, &id), ["Une ligne", "Écrite ailleurs"]);
        let of_b =
            [format!("Une ligne, selon [Paie](steno:note/{pay})"), format!("Voir [Paie](steno:note/{pay})"), "Écrite ailleurs".into()];
        assert_eq!(lines(b, &there), of_b);
    };
    sync(&a, &b);
    held_back(&a, &b);
    for on in [true, false] {
        a.set_confidential(&id, on).unwrap();
        sync(&a, &b);
        assert_eq!(is_confidential(&b, &there), on);
        held_back(&a, &b);
    }
    // Told once they may leave, when the meeting changes next.
    lock(&b, pay, false);
    ignore(b.set_meeting_tags(&there, &["Relu".into()]).unwrap());
    sync(&a, &b);
    assert_eq!(lines(&a, &id).len(), 3);
    assert_eq!(a.all(), b.all());
    assert_eq!(a.shown(), b.shown());
}

/// The first line of the meeting `id` says `text`, whose `{pay}` is the note `pay`, or is deleted (`""`).
fn say_in_the_line(d: &Db, id: &str, pay: i64, text: &str) {
    let first = d.notes(id).unwrap()[0].clone();
    let text = text.replace("{pay}", &pay.to_string());
    match text.as_str() {
        "" => d.delete_note(first.id).unwrap(),
        text if text == first.text => {}
        text => d.update_note(first.id, text).unwrap(),
    }
}

/// What a line cites became confidential on one computer; the other one, which has not heard of it, changes the line. Each
/// shows the line as it is now, and what only one of them knew is told once what it cites is public again.
#[test]
fn what_another_computer_does_to_a_line_held_back_here_is_done_here_too() {
    const OLD: &str = "Voir [Paie](steno:note/{pay})";
    const MARCH: &str = "Voir la [Paie](steno:note/{pay}) de mars";
    const LATER: &str = "Voir plus tard";
    const TYPED: &str = "Voir [Paie](steno:note/{pay}), 1234";
    // What the other computer makes of the line, what the user made of it here before, what is here then, and what is on both in
    // the end. What still cites the note waits, unless this computer hears of it before the other one hears of the lock.
    let cases: [(&str, &str, &[&str], &[&str]); 13] = [
        (OLD, OLD, &[OLD], &[OLD]),
        (OLD, TYPED, &[TYPED], &[TYPED]),
        (OLD, "", &[], &[]),
        (MARCH, MARCH, &[MARCH], &[MARCH]),
        (MARCH, OLD, &[OLD], &[MARCH]),
        (MARCH, TYPED, &[TYPED], &[MARCH, TYPED]),
        (MARCH, "", &[], &[MARCH]),
        (LATER, OLD, &[LATER], &[LATER]),
        (LATER, TYPED, &[LATER, TYPED], &[LATER, TYPED]),
        (LATER, "", &[LATER], &[LATER]),
        ("", OLD, &[], &[]),
        ("", TYPED, &[TYPED], &[TYPED]),
        ("", "", &[], &[]),
    ];
    for ((there_is, here_is, meanwhile, in_the_end), heard_first) in cases.into_iter().flat_map(|case| [(case, false), (case, true)]) {
        let what = format!("{there_is:?} there, {here_is:?} here, heard first: {heard_first}");
        let (a, b) = pair();
        let id = meeting(&a, "Point", &["Bonjour."]);
        let pay = note(&a, "Paie", "Un montant");
        line(&a, &id, &OLD.replace("{pay}", &pay.to_string()));
        sync(&a, &b);
        let (there, pay_there) = (b.meeting_of(&a, &id), b.same(&a, Kind::Note, pay));
        lock(&a, pay, true);
        // The meeting is read again, for whatever reason.
        ignore(a.set_meeting_tags(&id, &["Relu".into()]).unwrap());
        capture(&a);
        say_in_the_line(&a, &id, pay, here_is);
        capture(&a);
        later();
        say_in_the_line(&b, &there, pay_there, there_is);
        if heard_first {
            a.read(&b);
        }
        sync(&a, &b);
        let of = |pay: i64, all: &[&str]| all.iter().map(|text| text.replace("{pay}", &pay.to_string())).collect::<Vec<_>>();
        assert_eq!(lines(&a, &id), of(pay, if heard_first { in_the_end } else { meanwhile }), "{what}");
        assert!(!tells(&b, "1234"), "{what}");
        lock(&a, pay, false);
        sync(&a, &b);
        assert_eq!((lines(&a, &id), lines(&b, &there)), (of(pay, in_the_end), of(pay_there, in_the_end)), "{what}");
        assert_eq!(a.all(), b.all(), "{what}");
        assert_eq!((a.waiting(), b.waiting()), (vec![], vec![]), "{what}");
    }
}

/// It stays here for what it cites, and does not wait for anything: the user of this computer does with it what they want.
#[test]
fn a_line_that_came_with_something_confidential_here_may_be_deleted_here() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    let pay = note(&a, "Paie", "Un montant");
    sync(&a, &b);
    let (there, pay_there) = (b.meeting_of(&a, &id), b.same(&a, Kind::Note, pay));
    lock(&a, pay, true);
    for text in ["Voir", "Revoir"] {
        line(&b, &there, &format!("{text} [Paie](steno:note/{pay_there})"));
    }
    a.read(&b);
    assert_eq!((lines(&a, &id).len(), a.waiting()), (2, vec![]));
    say_in_the_line(&a, &id, pay, "");
    sync(&a, &b);
    let left = |pay: i64| [format!("Revoir [Paie](steno:note/{pay})")];
    assert_eq!((lines(&a, &id), lines(&b, &there)), (left(pay).to_vec(), left(pay_there).to_vec()));
    lock(&a, pay, false);
    sync(&a, &b);
    assert_eq!((lines(&a, &id), lines(&b, &there)), (left(pay).to_vec(), left(pay_there).to_vec()));
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_meeting_moved_to_a_confidential_project_is_confidential_everywhere() {
    let (a, b) = pair();
    let (open, secret) = (project(&a, "Cygne", ""), project(&a, "Hublot", ""));
    let id = meeting(&a, "Point", &["Bonjour."]);
    ignore(a.attach_meeting(&id, Some(open)).unwrap());
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    lock_project(&a, secret, true);
    sync(&a, &b);
    ignore(a.attach_meeting(&id, Some(secret)).unwrap());
    sync(&a, &b);
    // Where it went is only told once it is public again, as all that is done under a lock.
    let project_of = |d: &Db, id: &str| d.get_meeting(id).unwrap().unwrap().project_id.map(|p| d.get_project(p).unwrap().unwrap().name);
    assert_eq!((project_of(&b, &there).as_deref(), is_confidential(&b, &there)), (Some("Cygne"), true));
    assert_eq!(project_of(&a, &id).as_deref(), Some("Hublot"));
    // The lock of a project comes to the meetings the other device put in it meanwhile.
    let other = meeting(&b, "Suite", &["Bonsoir."]);
    let open_there = b.same(&a, Kind::Project, open);
    ignore(b.attach_meeting(&other, Some(open_there)).unwrap());
    lock_project(&a, open, true);
    sync(&a, &b);
    assert!(is_confidential(&b, &other));
    assert!(a.try_meeting_of(&b, &other).is_none_or(|id| is_confidential(&a, &id)));
}

/// What was said of it before counts for no more once a confidential project has reached it, though that is public again.
#[test]
fn a_meeting_that_was_made_public_before_a_confidential_project_reached_it_stays_confidential() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let c = third(&a, &b);
    for confidential in [true, false] {
        c.set_confidential(&c.meeting_of(&a, &id), confidential).unwrap();
        capture(&c);
    }
    later();
    // Put in the project by a computer that has not heard of its lock.
    ignore(b.attach_meeting(&b.meeting_of(&a, &id), Some(b.same(&a, Kind::Project, p))).unwrap());
    capture(&b);
    lock_project(&a, p, true);
    a.read(&b);
    assert!(is_confidential(&a, &id));
    lock_project(&a, p, false);
    a.read(&c);
    sync(&a, &b);
    sync(&b, &c);
    sync(&c, &a);
    for d in [&a, &b, &c] {
        let is_open = d.get_project(d.same(&a, Kind::Project, p)).unwrap().is_some_and(|project| !project.confidential);
        assert!(is_open && is_confidential(d, &d.meeting_of(&a, &id)));
    }
}

#[test]
fn a_meeting_put_elsewhere_in_a_project_confidential_here_is_confidential_at_once() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    lock_project(&b, b.same(&a, Kind::Project, p), true);
    // Where nobody has heard of the lock.
    ignore(a.attach_meeting(&id, Some(p)).unwrap());
    b.told();
    b.read(&a);
    assert!(is_confidential(&b, &there));
    assert!(withdrawn(&b).iter().any(|w| w.confidential == [there.clone()]));
    sync(&a, &b);
    assert!(is_confidential(&a, &id));
}

/// It is as old as what put it there: whoever made both public since had seen it.
#[test]
fn a_meeting_that_a_confidential_project_reaches_late_does_not_close_it_again() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let c = third(&a, &b);
    let there = b.meeting_of(&a, &id);
    lock_project(&b, b.same(&a, Kind::Project, p), true);
    capture(&b);
    later();
    // Where nobody has heard of the lock.
    ignore(a.attach_meeting(&id, Some(p)).unwrap());
    c.read(&a);
    a.read(&b);
    assert!(is_confidential(&a, &id));
    capture(&a);
    later();
    lock_project(&a, p, false);
    a.set_confidential(&id, false).unwrap();
    capture(&a);
    later();
    // The third computer has heard of the meeting in the project, and of nothing else.
    b.read(&c);
    assert!(is_confidential(&b, &there));
    for _ in 0..2 {
        sync(&a, &b);
        sync(&b, &c);
    }
    for d in [&a, &b, &c] {
        let project = d.get_project(d.same(&a, Kind::Project, p)).unwrap().unwrap();
        assert!(!project.confidential && !is_confidential(d, &d.meeting_of(&a, &id)));
    }
}

#[test]
fn a_meeting_made_public_elsewhere_stays_confidential_while_its_project_is_here() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let id = meeting(&a, "Point", &["Bonjour."]);
    ignore(a.attach_meeting(&id, Some(p)).unwrap());
    sync(&a, &b);
    a.set_confidential(&id, true).unwrap();
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    lock_project(&b, b.same(&a, Kind::Project, p), true);
    // Where nobody has heard of the lock of the project.
    a.set_confidential(&id, false).unwrap();
    b.read(&a);
    assert!(is_confidential(&b, &there));
    sync(&a, &b);
    assert!(is_confidential(&a, &id) && is_confidential(&b, &there));
}

/// Whatever still quotes it on the computer that locked it: the check of its action, what another meeting replaced in it.
#[test]
fn of_a_confidential_meeting_only_the_lock_and_the_end_of_what_quoted_it_are_given() {
    let (a, b) = pair();
    let id = full(&a);
    ignore(a.attach_meeting(&id, None).unwrap());
    ignore(a.set_action_check(action(&a, &id, "Relire"), Some((CheckStatus::InProgress, "En cours", None))).unwrap());
    let next = meeting(&a, "Suite", &["On change."]);
    let replaced = ReplacedDecision { id: decision(&a, &id, "Livrer mardi"), by: "Livrer vendredi".into() };
    a.set_replaced_decisions(&next, &[replaced]).unwrap();
    sync(&a, &b);
    let (u, had) = (a.name(&id), paths(&a, &id, ""));
    assert!(["/check", "/replaced"].iter().all(|part| had.iter().any(|path| path.ends_with(part))), "{had:?}");

    a.set_confidential(&id, true).unwrap();
    let page = a.engine.changes(b.id, None, PAGE_OBJECTS).unwrap();
    let announced = page.objects.into_iter().find(|o| o.u == u).unwrap().f;
    // Asked for all it had, as by a device that has not heard of the lock.
    let want = Want { k: Kind::Meeting, u, all: true, p: had.iter().cloned().chain(["secret".into()]).collect() };
    let given = a.engine.values(&[want], ANSWER_BYTES).unwrap().remove(0).f;
    assert_eq!(given.keys().collect::<Vec<_>>(), announced.keys().collect::<Vec<_>>());
    let (lock, ended): (Vec<_>, Vec<_>) = given.into_iter().partition(|(path, _)| path == "secret");
    assert_eq!(lock.iter().map(|(_, f)| &f.v).collect::<Vec<_>>(), [&json!(true)]);
    assert!(ended.iter().all(|(_, f)| f.v.is_null()), "{ended:?}");
    let groups: Vec<&str> = ended.iter().map(|(path, _)| path.split('/').next().unwrap()).collect();
    assert_eq!(groups, ["chapters", "extracts"]);
}

#[test]
fn a_passage_made_while_its_meeting_is_locked_elsewhere_goes_with_the_lock() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    b.set_confidential(&there, true).unwrap();
    capture(&b);
    later();
    ignore(a.create_extract(&id, &[sentence(&a, &id, 1)], None).unwrap());
    b.read(&a);
    assert_eq!(extracts(&b, &there), 0, "no passage is kept of what is confidential");
    sync(&a, &b);
    assert!(is_confidential(&a, &id));
    assert_eq!((extracts(&a, &id), extracts(&b, &there)), (0, 0));
}

/// Nobody else has the passage: that it is over follows from the lock, as where the user locked the meeting.
#[test]
fn what_a_received_lock_deletes_is_over_since_that_lock() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    ignore(b.create_extract(&there, &[sentence(&b, &there, 1)], None).unwrap());
    capture(&b);
    let known = || b.with(|c| Ok(objects::by_local(c, Kind::Meeting, &there).unwrap().unwrap().state.f)).unwrap();
    let passage = known().into_keys().find(|path| path.starts_with("extracts/")).unwrap();
    later();
    a.set_confidential(&id, true).unwrap();
    b.read(&a);
    let known = known();
    assert_eq!(extracts(&b, &there), 0);
    assert!(known[&passage].h.is_none() && known[&passage].s.only_follows());
    assert_eq!(known[&passage].s.origin(), known[SECRET].s);
}

/// While it was in the trash, its project became confidential here, and the note that cites it is not.
#[test]
fn a_confidential_meeting_taken_out_of_the_trash_elsewhere_makes_the_notes_that_cite_it_confidential() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let id = meeting(&a, "Point", &["Bonjour."]);
    ignore(a.attach_meeting(&id, Some(p)).unwrap());
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    ignore(a.trash_meeting(&id).unwrap());
    sync(&a, &b);
    lock_project(&b, b.same(&a, Kind::Project, p), true);
    let cites = note(&b, "Cite", &format!("Voir [Point](steno:meeting/{there})"));
    run(&b, "UPDATE memo_links SET confidential=0", &[]);
    run(&b, "UPDATE memos SET confidential=0", &[]);
    ignore(a.restore_meetings(std::slice::from_ref(&id)).unwrap());
    b.told();
    b.read(&a);
    assert!(b.get_meeting(&there).unwrap().is_some_and(|m| m.confidential) && is_secret(&b, cites));
    // The interface shows the note as it is now, and the core stops the runs that could read it.
    let told = b.told();
    assert!(told.iter().any(|done| done.notes.contains(&cites)));
    assert!(told.iter().flat_map(|done| &done.withdrawn).any(|w| w.memos == [cites] && w.notes_rev_raised));
}

#[test]
fn a_meeting_thrown_away_is_so_everywhere_and_comes_back_everywhere() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    summarize(&a, &id, "# Point", &[], &["Camille: Relire"]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    b.told();
    ignore(a.trash_meeting(&id).unwrap());
    sync(&a, &b);
    assert!(b.get_meeting(&there).unwrap().is_none());
    assert_eq!(count(&b, "meetings"), 1);
    assert!(withdrawn(&b).iter().any(|w| w.trashed == [there.clone()]));
    assert_eq!(a.shown(), b.shown());
    // In the trash, it goes on being the same everywhere.
    ignore(a.restore_meetings(std::slice::from_ref(&id)).unwrap());
    a.set_action_status(action(&a, &id, "Relire"), "done").unwrap();
    ignore(a.trash_meeting(&id).unwrap());
    sync(&a, &b);
    assert_eq!(column(&b, "SELECT status FROM actions"), ["done"]);
    ignore(b.restore_meetings(std::slice::from_ref(&there)).unwrap());
    sync(&a, &b);
    assert_eq!((actions(&a, &id), transcript(&a, &id).len()), (vec!["*Camille: Relire".to_string()], 1));
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_meeting_written_to_while_it_was_thrown_away_elsewhere_comes_back() {
    type Act = fn(&Db, &str);
    let acts: [(&str, bool, Act); 10] = [
        ("a line", true, |d, id| ignore(line(d, id, "Une ligne"))),
        ("a correction", true, |d, id| correct(d, id, 1, "Bonsoir.")),
        ("a context", true, |d, id| d.set_meeting_context(id, "Le site du port", None).unwrap()),
        ("an action", true, |d, id| ignore(d.add_action(id, None, "Commander", None).unwrap())),
        ("a decision", true, |d, id| ignore(d.update_decision(decision(d, id, "Livrer"), "Livrer mardi").unwrap())),
        ("a summary", true, |d, id| summarize(d, id, "# Encore", &["Livrer"], &["Camille: Relire"])),
        // Nothing the user would look for in the trash.
        ("a tag", false, |d, id| ignore(d.set_meeting_tags(id, &["Relu".into()]).unwrap())),
        ("a title", false, |d, id| d.rename_meeting(id, "Autre").unwrap()),
        ("a tick", false, |d, id| d.set_action_status(action(d, id, "Relire"), "done").unwrap()),
        ("a check", false, |d, id| {
            ignore(d.set_action_check(action(d, id, "Relire"), Some((CheckStatus::Done, "Relu", None))).unwrap());
        }),
    ];
    for (what, comes_back, act) in acts {
        for thrown_first in [true, false] {
            let (a, b) = pair();
            let id = meeting(&a, "Point", &["Bonjour."]);
            summarize(&a, &id, "# Point", &["Livrer"], &["Camille: Relire"]);
            sync(&a, &b);
            let there = b.meeting_of(&a, &id);
            let throw = || {
                ignore(a.trash_meeting(&id).unwrap());
                capture(&a);
            };
            if thrown_first {
                throw();
                later();
            }
            act(&b, &there);
            capture(&b);
            later();
            if !thrown_first {
                throw();
            }
            sync(&a, &b);
            sync(&a, &b);
            let seen = [a.get_meeting(&id).unwrap().is_some(), b.get_meeting(&there).unwrap().is_some()];
            assert_eq!(seen, [comes_back; 2], "{what}, thrown away first: {thrown_first}");
            assert_eq!(a.all(), b.all(), "{what}");
        }
    }
}

/// The user deletes the meeting `id` for good.
fn erase_meeting(db: &Db, id: &str) {
    ignore(db.trash_meeting(id).unwrap());
    ignore(db.delete_trashed_meetings(FromTrash::One(id)).unwrap());
}

#[test]
fn a_meeting_deleted_for_good_goes_everywhere() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    run(&b, "UPDATE meetings SET agent_provider='claude', agent_session_id='session-1' WHERE id=?1", &[&there]);
    sync(&a, &b);
    b.told();
    erase_meeting(&a, &id);
    sync(&a, &b);
    assert_eq!((count(&a, "meetings"), count(&b, "meetings"), count(&b, "segments")), (0, 0, 0));
    // For the core to forget the session of its agent, and the rest of the runs.
    let told = b.told();
    let gone: Vec<_> = told.iter().flat_map(|done| &done.meetings_gone).collect();
    assert_eq!(gone.iter().map(|run| (run.id.as_str(), run.session_id.as_deref())).collect::<Vec<_>>(), [(&*there, Some("session-1"))]);
    assert!(told.iter().any(|done| done.withdrawn.iter().any(|w| w.deleted == [there.clone()])));
    assert!(!told.iter().any(|done| done.meetings.contains(&there)));
    // Another meeting may have the same id: it is another meeting.
    let again = meeting(&a, "Point", &["Bonsoir."]);
    assert_eq!(again, id);
    sync(&a, &b);
    assert_eq!(transcript(&b, &b.meeting_of(&a, &again)), ["1 Bonsoir."]);
    assert_eq!(a.all(), b.all());
}

/// Each of the two reads the other until neither has anything left to say.
fn all_told(a: &Device, b: &Device) {
    for round in 0.. {
        let before = (a.seq(), b.seq());
        sync(a, b);
        if (a.seq(), b.seq()) == before {
            return;
        }
        assert!(round < 8, "they never agree");
    }
}

/// The agent wrote, on the other computer, what whoever deleted the rest had not read: that is over with it. The one that
/// deleted reads first, then the other.
#[test]
fn what_the_agent_wrote_elsewhere_does_not_keep_what_was_deleted() {
    type Delete = fn(&Db, i64, &[String; 2]);
    let deletes: [(&str, Delete, [i64; 2]); 2] = [
        ("the project", |d, p, _| ignore(d.delete_project(p, false).unwrap()), [0, 2]),
        ("its meetings", |d, _, ids| ids.iter().for_each(|id| erase_meeting(d, id)), [1, 0]),
    ];
    for (what, delete, left) in deletes {
        for reads_first in [true, false] {
            let (a, b) = pair();
            let (p, meetings) = checked_project(&a);
            sync(&a, &b);
            later();
            let there = meetings.each_ref().map(|id| b.meeting_of(&a, id));
            derive_as(&b, b.same(&a, Kind::Project, p), &there, "Fini", "Presque tout est fait");
            capture(&b);
            later();
            delete(&a, p, &meetings);
            if reads_first {
                a.read(&b);
                assert_eq!([count(&a, "projects"), count(&a, "meetings")], left, "{what}");
            }
            all_told(&b, &a);
            for d in [&a, &b] {
                assert_eq!([count(d, "projects"), count(d, "meetings")], left, "{what}, the one that deleted first: {reads_first}");
            }
            assert_eq!(a.all(), b.all());
        }
    }
}

/// A passage was kept elsewhere of a meeting that was locked, then deleted for good, by a computer that had not heard of it.
/// The lock deletes it, even one kept since: nothing is missed, and a third computer that still has it hears that it is over.
#[test]
fn a_passage_the_lock_deleted_does_not_bring_back_the_meeting_deleted_since() {
    for kept_since in [false, true] {
        for order in [[0, 1], [1, 0]] {
            let (a, b) = pair();
            let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
            let id = meeting(&a, "Point", &["Bonjour.", "Hublot est prêt."]);
            sync(&a, &b);
            sync(&a, &c);
            let there = b.meeting_of(&a, &id);
            let locks = || {
                later();
                a.set_confidential(&id, true).unwrap();
                capture(&a);
            };
            if kept_since {
                locks();
            }
            later();
            ignore(b.create_extract(&there, &[sentence(&b, &there, 2)], Some("Hublot")).unwrap());
            c.read(&b);
            if !kept_since {
                locks();
            }
            later();
            b.read(&a);
            assert_eq!(extracts(&b, &there), 0);
            later();
            erase_meeting(&a, &id);
            b.read(&a);
            assert_eq!(count(&b, "meetings"), 0, "{kept_since}");
            // Neither the lock nor the deletion got there yet.
            for i in order {
                if i == 0 { a.read(&c) } else { b.read(&c) }
            }
            for _ in 0..4 {
                for (to, from) in [(&a, &b), (&b, &c), (&c, &a), (&b, &a), (&c, &b), (&a, &c)] {
                    to.read(from);
                }
            }
            for d in [&a, &b, &c] {
                assert_eq!(count(d, "meetings"), 0, "{kept_since} {order:?}");
            }
        }
    }
}

/// The other way round: it had stayed for that passage, and goes with it once the lock, its project's, is heard of.
#[test]
fn a_meeting_that_stayed_for_a_passage_goes_once_a_lock_older_than_its_deletion_takes_it() {
    let (a, b) = pair();
    let (p, [id, other]) = checked_project(&a);
    sync(&a, &b);
    let (there, named) = (b.meeting_of(&a, &id), a.name(&id));
    later();
    ignore(b.create_extract(&there, &[sentence(&b, &there, 2)], Some("Hublot")).unwrap());
    capture(&b);
    later();
    lock_project(&a, p, true);
    capture(&a);
    later();
    erase_meeting(&a, &id);
    b.read_only(&a, |want| want.u == named);
    assert_eq!((count(&b, "meetings"), extracts(&b, &there)), (2, 1));
    b.read(&a);
    all_told(&a, &b);
    for d in [&a, &b] {
        assert_eq!((count(d, "meetings"), count(d, "sync_objects WHERE dying=1")), (1, 0));
    }
    assert!(is_confidential(&b, &b.meeting_of(&a, &other)));
}

/// A summary had said a decision and an action, and the next one left them out: whoever deletes the meeting only heard that
/// they were over. Where they still are, with the sentences they come from, they go with it.
#[test]
fn what_a_summary_left_out_does_not_keep_the_meeting_where_nobody_heard_so() {
    let (a, b) = pair();
    let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
    let id = meeting(&b, "Point", &["Bonjour.", "Hublot est prêt."]);
    sync(&a, &b);
    summarize(&b, &id, "# Point", &["Livrer mardi"], &["Camille: Relire"]);
    c.read(&b);
    later();
    summarize(&b, &id, "# Tout autre chose", &[], &[]);
    a.read(&b);
    erase_meeting(&a, &a.meeting_of(&b, &id));
    c.read(&a);
    b.read(&a);
    for (to, from) in [(&a, &c), (&b, &c), (&c, &b), (&a, &b)] {
        to.read(from);
    }
    assert_eq!([&a, &b, &c].map(|d| count(d, "meetings")), [0; 3]);
}

/// Nobody locked the meeting: that only follows from the lock of its project, and is as old.
#[test]
fn the_lock_a_meeting_gets_from_its_project_is_as_old_as_that_one() {
    let (a, b) = pair();
    let (p, [id, _]) = checked_project(&a);
    sync(&a, &b);
    lock_project(&a, p, true);
    b.read_only(&a, |want| want.k == Kind::Project);
    capture(&b);
    let there = b.meeting_of(&a, &id);
    let locked = |kind, id: &str| b.with(|c| Ok(objects::by_local(c, kind, id).unwrap().unwrap().state.f[SECRET].s)).unwrap();
    let (project, meeting) = (locked(Kind::Project, &b.same(&a, Kind::Project, p).to_string()), locked(Kind::Meeting, &there));
    assert!(is_confidential(&b, &there));
    assert_eq!((meeting.only_follows(), meeting.origin()), (true, project));
}

/// Nor does it keep one that was deleted for good by someone who had not heard of it, whichever comes first.
#[test]
fn a_meeting_that_only_the_lock_of_its_project_reached_goes_with_its_deletion() {
    for lock_first in [true, false] {
        let (a, b) = pair();
        let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
        let p = project(&a, "Cygne", "");
        sync(&a, &b);
        sync(&a, &c);
        let id = meeting(&b, "Point", &["Bonjour.", "Hublot est prêt."]);
        ignore(b.attach_meeting(&id, Some(b.same(&a, Kind::Project, p))).unwrap());
        // The one that locks the project never had the meeting.
        c.read(&b);
        later();
        lock_project(&a, p, true);
        capture(&a);
        later();
        erase_meeting(&b, &id);
        let order = if lock_first { [&a, &b] } else { [&b, &a] };
        for from in order {
            c.read(from);
        }
        assert_eq!(count(&c, "meetings"), 0, "{lock_first}");
        for (to, from) in [(&a, &c), (&b, &a), (&b, &c), (&c, &a), (&c, &b), (&a, &b)] {
            to.read(from);
        }
        for d in [&a, &b, &c] {
            assert_eq!((count(d, "meetings"), count(d, "projects WHERE confidential=1")), (0, 1), "{lock_first}");
        }
    }
}

/// A meeting deleted for good came back for a passage kept elsewhere, and for nothing else: what becomes of that passage
/// since does not delete it.
#[test]
fn a_meeting_that_came_back_for_a_passage_stays_without_it() {
    type End = fn(&Db, &str);
    let ends: [(&str, End); 2] = [
        ("its user deletes it", |d, id| {
            let passage: i64 = d.with(|c| c.query_row("SELECT id FROM extracts WHERE meeting_id=?1", [id], |r| r.get(0))).unwrap();
            ignore(d.delete_extract(passage).unwrap());
        }),
        ("a lock", |d, id| d.set_confidential(id, true).unwrap()),
    ];
    for (what, end) in ends {
        for on_the_first in [true, false] {
            let (a, b) = pair();
            let id = meeting(&a, "Point", &["Bonjour.", "Hublot est prêt."]);
            sync(&a, &b);
            let there = b.meeting_of(&a, &id);
            later();
            ignore(b.create_extract(&there, &[sentence(&b, &there, 2)], Some("Hublot")).unwrap());
            capture(&b);
            later();
            erase_meeting(&a, &id);
            all_told(&a, &b);
            let back = a.meeting_of(&b, &there);
            assert_eq!([extracts(&a, &back), extracts(&b, &there)], [1, 1], "{what}");
            later();
            let (d, id) = if on_the_first { (&a, &back) } else { (&b, &there) };
            end(d, id);
            all_told(&a, &b);
            for (d, id) in [(&a, &back), (&b, &there)] {
                assert_eq!((count(d, "live_meetings"), extracts(d, id)), (1, 0), "{what}, {on_the_first}");
            }
        }
    }
}

/// What a lock deletes, that whoever locked the meeting did not know of, went when the lock was put: a computer that hears of
/// it late takes nothing of what was written since the meeting was unlocked.
#[test]
fn what_a_lock_deletes_went_with_it_however_late_it_is_heard_of() {
    let (a, b) = pair();
    let c = Device::of(Db::open_in_memory().unwrap(), 3, true);
    let chapter = |d: &Device, id: &str, title: &str| {
        run(d, "INSERT INTO chapters (meeting_id, segment_id, title) VALUES (?1, ?2, ?3)", &[&id, &sentence(d, id, 2), &title]);
    };
    let titles = |d: &Device| column(d, "SELECT title FROM chapters");
    let id = meeting(&a, "Point", &["Bonjour.", "Hublot est prêt."]);
    sync(&a, &b);
    let on_b = b.meeting_of(&a, &id);
    later();
    chapter(&b, &on_b, "Hublot");
    c.read(&b);
    let on_c = c.meeting_of(&a, &id);
    assert_eq!((titles(&a), titles(&c)), (vec![], vec!["Hublot".into()]));
    later();
    a.set_confidential(&id, true).unwrap();
    c.read(&a);
    assert_eq!((titles(&c), is_confidential(&c, &on_c)), (vec![], true));
    later();
    c.set_confidential(&on_c, false).unwrap();
    chapter(&c, &on_c, "Livrer Hublot");
    capture(&c);
    later();
    b.read(&a);
    assert_eq!((titles(&b), is_confidential(&b, &on_b)), (vec![], true));
    for (to, from) in [(&b, &c), (&a, &b), (&a, &c), (&c, &a), (&c, &b), (&b, &a)] {
        to.read(from);
    }
    for d in [&a, &b, &c] {
        assert_eq!(titles(d), ["Livrer Hublot"]);
    }
}

#[test]
fn a_meeting_deleted_elsewhere_stays_in_the_trash_with_the_lines_that_never_left() {
    type Hold = fn(&Db, &str);
    let holds: [(&str, Hold); 2] = [
        ("a private line", |d, id| run(d, "UPDATE notes SET private=1 WHERE id=?1", &[&line(d, id, "Pour moi")])),
        ("a line that cites something confidential", |d, id| {
            let pay = note(d, "Paie", "Un montant");
            lock(d, pay, true);
            line(d, id, &format!("Pour moi, voir [Paie](steno:note/{pay})"));
        }),
    ];
    for (what, hold) in holds {
        for in_the_trash in [false, true] {
            let (a, b) = pair();
            let id = meeting(&a, "Point", &["Bonjour."]);
            line(&a, &id, "Une ligne");
            let earlier = meeting(&a, "Avant", &["Bonsoir."]);
            summarize(&a, &earlier, "# Avant", &["Livrer mardi"], &[]);
            let replaced = ReplacedDecision { id: decision(&a, &earlier, "Livrer mardi"), by: "Livrer vendredi".into() };
            a.set_replaced_decisions(&id, &[replaced]).unwrap();
            sync(&a, &b);
            let there = b.meeting_of(&a, &id);
            let stands = || {
                [(&a, earlier.clone()), (&b, b.meeting_of(&a, &earlier))].map(|(d, id)| d.decisions(&id).unwrap()[0].replaced_by.is_none())
            };
            assert_eq!(stands(), [false, false]);
            hold(&b, &there);
            sync(&a, &b);
            if in_the_trash {
                ignore(a.trash_meeting(&id).unwrap());
                sync(&a, &b);
            }
            b.told();
            ignore(a.delete_meeting(&id).unwrap());
            sync(&a, &b);
            sync(&a, &b);
            assert_eq!((count(&a, "meetings"), count(&b, "live_meetings"), count(&b, "notes")), (1, 1, 2), "{what}");
            // What it had replaced stands again, and it is read under its new name, for this computer alone.
            assert_eq!(stands(), [true, true], "{what}");
            assert_eq!(unnoticed(&b), Vec::<String>::new(), "{what} {in_the_trash}");
            let told = b.told();
            assert_eq!(told.iter().map(|done| done.meetings_gone.len()).sum::<usize>(), 0, "{what}");
            assert!(told.iter().any(|done| done.meetings.contains(&there)), "{what}");
            // Its user takes it out of the trash: a meeting like another.
            ignore(b.restore_meetings(std::slice::from_ref(&there)).unwrap());
            sync(&a, &b);
            let back = a.meeting_of(&b, &there);
            assert_eq!((lines(&a, &back), transcript(&a, &back)), (vec!["Une ligne".into()], vec!["1 Bonjour.".into()]), "{what}");
            assert_eq!(a.all(), b.all(), "{what}");
        }
    }
}

/// It has another name since: what links to it here says so when it is next told, and leads to it everywhere once it is back.
#[test]
fn what_links_to_a_meeting_that_stayed_here_alone_leads_to_it_once_it_is_back() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    let cites = note(&a, "Cite", &format!("Voir [Point](steno:meeting/{id})"));
    sync(&a, &b);
    let (there, cites_there) = (b.meeting_of(&a, &id), b.same(&a, Kind::Note, cites));
    run(&b, "UPDATE notes SET private=1 WHERE id=?1", &[&line(&b, &there, "Pour moi")]);
    sync(&a, &b);
    ignore(a.delete_meeting(&id).unwrap());
    sync(&a, &b);
    // Nobody wrote the note: it is as it was for all.
    assert_eq!((count(&a, "meetings"), count(&b, "meetings"), a.all()), (0, 1, b.all()));
    ignore(b.update_memo(cites_there, &MemoChange { title: Some("Cite encore"), ..Default::default() }).unwrap());
    ignore(b.restore_meetings(std::slice::from_ref(&there)).unwrap());
    b.rename_meeting(&there, "Suite").unwrap();
    sync(&a, &b);
    let back = a.meeting_of(&b, &there);
    assert_ne!(back, id);
    for (d, note, meeting) in [(&a, cites, &back), (&b, cites_there, &there)] {
        assert_eq!(text_of(d, note), ("Cite encore".into(), format!("Voir [Point](steno:meeting/{meeting})")));
    }
    assert_eq!(a.all(), b.all());
}

/// The meeting whose decision it had replaced is listened to when it goes: what the others say of that decision waits.
#[test]
fn a_decision_stands_again_when_the_meeting_that_replaced_it_goes_everywhere_but_here() {
    let (a, b) = pair();
    let [old, next] = ["Point", "Suite"].map(|title| meeting(&a, title, &["Bonjour."]));
    summarize(&a, &old, "# Point", &["Livrer mardi"], &[]);
    let replaced = ReplacedDecision { id: decision(&a, &old, "Livrer mardi"), by: "Livrer vendredi".into() };
    a.set_replaced_decisions(&next, &[replaced]).unwrap();
    sync(&a, &b);
    let [old_there, next_there] = [&old, &next].map(|id| b.meeting_of(&a, id));
    run(&b, "UPDATE notes SET private=1 WHERE id=?1", &[&line(&b, &next_there, "Pour moi")]);
    listen_again(&b, &old_there);
    erase_meeting(&a, &next);
    sync(&a, &b);
    assert_eq!((count(&b, "meetings"), count(&b, "live_meetings")), (2, 1));
    b.set_meeting_status(&old_there, "done").unwrap();
    sync(&a, &b);
    sync(&a, &b);
    for (d, id) in [(&a, &old), (&b, &old_there)] {
        assert_eq!(d.decisions(id).unwrap()[0].replaced_by, None);
        assert_eq!(d.waiting(), Vec::<String>::new());
    }
    assert_eq!(a.all(), b.all());
}

/// Neither an empty line nor what everyone had read keeps it.
#[test]
fn a_meeting_deleted_elsewhere_goes_when_none_of_its_lines_stayed_here() {
    let (a, b) = pair();
    let ids = ["Point", "Suite"].map(|title| {
        let id = meeting(&a, title, &["Bonjour."]);
        summarize(&a, &id, "# Point", &[], &["Camille: Relire"]);
        line(&a, &id, &format!("Voir [Relire](steno:action/{id}/{})", action(&a, &id, "Relire")));
        id
    });
    sync(&a, &b);
    let empty = line(&b, &b.meeting_of(&a, &ids[0]), "  ");
    run(&b, "UPDATE notes SET private=1 WHERE id=?1", &[&empty]);
    // Locked, the line that names its own action cites something confidential.
    a.set_confidential(&ids[1], true).unwrap();
    sync(&a, &b);
    assert_eq!((count(&b, "notes"), column(&b, "SELECT count(*) FROM live_meetings WHERE confidential=1")), (3, vec!["1".into()]));
    for id in &ids {
        erase_meeting(&a, id);
    }
    sync(&a, &b);
    assert_eq!((count(&a, "meetings"), count(&b, "meetings")), (0, 0));
}

#[test]
fn a_meeting_written_to_elsewhere_survives_its_deletion() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    summarize(&a, &id, "# Point", &["Livrer"], &["Camille: Relire"]);
    let extract = a.create_extract(&id, &[sentence(&a, &id, 1)], None).unwrap();
    let names = |act: i64, dec: i64| {
        format!("[1](steno:meeting/{id}) [2](steno:action/{id}/{act}) [3](steno:decision/{id}/{dec}) [4](steno:extract/{extract})")
    };
    let named = names(action(&a, &id, "Relire"), decision(&a, &id, "Livrer"));
    let n = note(&a, "Suivi", &named);
    // Another one has the next numbers.
    let other = meeting(&a, "Suite", &["Bonsoir."]);
    summarize(&a, &other, "# Suite", &["Attendre"], &["Camille: Ranger"]);
    ignore(a.create_extract(&other, &[sentence(&a, &other, 1)], None).unwrap());
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    line(&b, &there, "Une ligne");
    b.rename_meeting(&there, "Point du port").unwrap();
    capture(&b);
    later();
    erase_meeting(&a, &id);
    b.read(&a);
    a.read(&b);
    sync(&a, &b);
    sync(&a, &b);
    let back = a.meeting_of(&b, &there);
    for (d, id) in [(&a, &back), (&b, &there)] {
        assert_eq!(
            (lines(d, id), transcript(d, id), actions(d, id)),
            (vec!["Une ligne".to_string()], vec!["1 Bonjour.".to_string()], vec!["Camille: Relire".to_string()])
        );
    }
    // What named it, and what is in it, still does.
    assert_eq!((back.as_str(), text_of(&a, n).1), (id.as_str(), named.clone()));
    assert_eq!(names(action(&a, &id, "Relire"), decision(&a, &id, "Livrer")), named);
    assert_eq!(a.extracts(&ExtractFilter { meeting_id: Some(&id), ..Default::default() }).unwrap()[0].id, extract);
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_lot_of_meetings_deleted_waits_for_the_users_answer() {
    for delete in [true, false] {
        let (a, b) = pair();
        let mut all: Vec<String> = (0..25).map(|n| meeting(&a, &format!("Point {n}"), &["Bonjour."])).collect();
        sync(&a, &b);
        // A few go without a word.
        erase_meeting(&a, &all.pop().unwrap());
        sync(&a, &b);
        assert_eq!((count(&b, "meetings"), b.sync_held().unwrap()), (24, None));
        for id in &all[..21] {
            erase_meeting(&a, id);
        }
        sync(&a, &b);
        assert_eq!((count(&b, "meetings"), b.sync_held().unwrap()), (24, Some(Held { meetings: 21, ..Held::default() })));
        b.sync_answer(delete, "fr", &mut |_| {}).unwrap();
        sync(&a, &b);
        let left = if delete { 3 } else { 24 };
        assert_eq!((count(&a, "meetings"), count(&b, "meetings"), b.sync_held().unwrap()), (left, left, None));
        assert_eq!(a.all(), b.all());
    }
}

/// The user listens to one of them again before they answer: that one stays.
#[test]
fn a_meeting_listened_to_again_does_not_go_with_those_the_user_lets_go() {
    let (a, b) = pair();
    let all: Vec<String> = (0..22).map(|n| meeting(&a, &format!("Point {n}"), &["Bonjour."])).collect();
    sync(&a, &b);
    let there = b.meeting_of(&a, &all[0]);
    all.iter().for_each(|id| erase_meeting(&a, id));
    sync(&a, &b);
    assert_eq!(b.sync_held().unwrap(), Some(Held { meetings: 22, ..Held::default() }));
    listen_again(&b, &there);
    b.sync_answer(true, "fr", &mut |_| {}).unwrap();
    assert_eq!(column(&b, "SELECT id FROM meetings"), [there.as_str()]);
    say(&b, &there, "On reprend.");
    stop(&b, &there);
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!((transcript(&b, &there), count(&b, "meetings")), (vec!["1 Bonjour.".into(), "2 On reprend.".into()], 1));
    assert_eq!(a.all(), b.all());
}

/// Two devices that have a project whose two meetings are checked: its number and its meetings on each.
fn checked_on_both() -> (Device, Device, [(i64, [String; 2]); 2]) {
    let (a, b) = pair();
    let (p, meetings) = checked_project(&a);
    sync(&a, &b);
    let there = (b.same(&a, Kind::Project, p), meetings.each_ref().map(|id| b.meeting_of(&a, id)));
    (a, b, [(p, meetings), there])
}

#[test]
fn what_a_project_drew_since_a_meeting_was_withdrawn_stays() {
    type Withdraw = fn(&Db, &str);
    let ways: [(&str, Withdraw); 4] = [
        ("a lock", |d, id| d.set_confidential(id, true).unwrap()),
        ("the trash", |d, id| ignore(d.trash_meeting(id).unwrap())),
        ("a deletion", erase_meeting),
        ("a move", |d, id| ignore(d.attach_meeting(id, None).unwrap())),
    ];
    for (what, withdraw) in ways {
        // Days later, the second computer hears of it all at once.
        let (a, b, [(p, meetings), (p_there, _)]) = checked_on_both();
        withdraw(&a, &meetings[0]);
        capture(&a);
        assert_eq!(drawn(&a, p), Vec::<String>::new(), "{what}");
        later();
        derive_as(&a, p, &meetings[1..], "Presque", "Tout avance sans elle");
        sync(&a, &b);
        for (d, p) in [(&a, p), (&b, p_there)] {
            assert_eq!(drawn(d, p), ["Tout avance sans elle", "Presque"], "{what}");
        }
        assert_eq!(a.all(), b.all(), "{what}");

        // What it had drawn itself, not knowing, goes: it was drawn from that meeting too. So it does where it was told.
        for told_first in [false, true] {
            let (a, b, [(p, meetings), (p_there, there)]) = checked_on_both();
            withdraw(&a, &meetings[0]);
            capture(&a);
            later();
            derive_as(&b, p_there, &there[1..], "Presque", "Ce qui fut dit dans la première");
            if told_first {
                a.read(&b);
            }
            sync(&a, &b);
            sync(&a, &b);
            for (d, p) in [(&a, p), (&b, p_there)] {
                assert_eq!(drawn(d, p), Vec::<String>::new(), "{what}, told first: {told_first}");
            }
            assert_eq!(a.all(), b.all(), "{what}, told first: {told_first}");
        }
    }
}

/// A third device that has what the first two have.
fn third(a: &Device, b: &Device) -> Device {
    let c = Device::joining(3);
    sync(a, &c);
    sync(b, &c);
    c
}

#[test]
fn what_a_project_drew_before_a_meeting_was_withdrawn_goes_with_it_whoever_wrote_it() {
    let (a, b, [(p, meetings), (p_there, _)]) = checked_on_both();
    let c = third(&a, &b);
    // Written by the first one, which the last one has not heard.
    derive_as(&a, p, &meetings, "Presque", "Tout est presque prêt");
    b.read(&a);
    assert_eq!(drawn(&b, p_there), ["Tout est presque prêt", "Presque", "Presque"]);
    later();
    let locked = a.name(&meetings[0]);
    c.set_confidential(&c.meeting_of(&a, &meetings[0]), true).unwrap();
    capture(&c);
    b.read_only(&c, |want| want.u == locked);
    assert_eq!(drawn(&b, p_there), Vec::<String>::new());
}

/// A copy of the database, made before the link, went on by itself: what it drew may come from a meeting locked since.
#[test]
fn what_a_project_drew_before_its_device_was_linked_goes_with_a_meeting_locked_earlier() {
    let dir = tempfile::tempdir().unwrap();
    let first = Db::open_in_memory().unwrap();
    let (p, meetings) = checked_project(&first);
    first.backup_to(&dir.path().join("3.db")).unwrap();
    let (a, b) = (Device::of(first, 1, false), Device::joining(2));
    sync(&a, &b);
    a.set_confidential(&meetings[0], true).unwrap();
    capture(&a);
    let copy = Db::open(&dir.path().join("3.db")).unwrap();
    copy.save_project_status(p, "Ce qui fut dit dans la première", None).unwrap();
    let in_an_hour = khairan_protocol::iso8601(&(jiff::ZonedDateTime::now() + jiff::Span::new().hours(1)));
    run(&copy, "UPDATE project_status SET updated_at=?1", &[&in_an_hour]);
    let c = Device::of(copy, 3, true);
    sync(&b, &c);
    let there = b.same(&a, Kind::Project, p);
    assert_eq!(drawn(&b, there)[0], "Ce qui fut dit dans la première");
    b.read(&a);
    assert_eq!(drawn(&b, there), Vec::<String>::new());
}

/// Its interface wrote the status again between two answers of the device it reads.
#[test]
fn what_is_drawn_while_a_reading_goes_on_does_not_outlive_the_meeting_it_comes_from() {
    let (a, b, [(p, meetings), (p_there, _)]) = checked_on_both();
    a.set_confidential(&meetings[0], true).unwrap();
    capture(&a);
    later();
    derive_as(&a, p, &meetings[1..], "Presque", "Tout avance sans elle");
    b.read_only(&a, |want| want.k == Kind::Project);
    assert_eq!(drawn(&b, p_there)[0], "Tout avance sans elle");
    b.save_project_status(p_there, "Ce qui fut dit dans la première", None).unwrap();
    b.read(&a);
    assert!(!drawn(&b, p_there).iter().any(|text| text.contains("première")), "{:?}", drawn(&b, p_there));
}

/// A project deleted on one computer stays on the other for the status that one had just written of it. That status came
/// from its meetings: once they are out of the project, nothing is left to stay for.
#[test]
fn a_project_deleted_elsewhere_does_not_stay_for_a_status_that_is_over() {
    let (a, b, [(p, _), (there, _)]) = checked_on_both();
    b.save_project_status(there, "Tout est prêt", None).unwrap();
    capture(&b);
    later();
    ignore(a.delete_project(p, false).unwrap());
    sync(&a, &b);
    assert_eq!((count(&a, "projects"), count(&b, "projects")), (0, 0));
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_meeting_deleted_after_another_of_its_project_was_withdrawn_does_not_come_back() {
    for withdrawn in [0, 1] {
        let (a, b, [(_, meetings), _]) = checked_on_both();
        a.set_confidential(&meetings[withdrawn], true).unwrap();
        capture(&a);
        later();
        erase_meeting(&a, &meetings[1 - withdrawn]);
        // Both are heard of at once: that what the project drew from the first goes is no change of the
        // second, whoever deleted it knew.
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!((count(&a, "meetings"), count(&b, "meetings")), (1, 1));
        assert_eq!(a.all(), b.all());
    }
}

/// The agent put what it read in a note in the summary of the meeting `id`. The note.
fn quote_a_note(db: &Db, id: &str) -> i64 {
    let read = note(db, "Paie", "Un montant");
    let markdown = format!("# Point\n\nLe point.\n\n## {}\n\nVu dans une note.\n", crate::correlate::SECTION);
    let scope = crate::core::RunScope { notes_rev: Some(0), ..Default::default() };
    db.save_correlation(id, &scope, &markdown, ("claude", None), &[]).unwrap();
    read
}

/// What takes something from the first meeting without a word of it: the project they are in, the meeting
/// that replaced its decision, a note its summary quotes.
type Withdraws = fn(&Db, i64, &[String; 2], i64);
const WITHDRAWS: [(&str, Withdraws); 5] = [
    ("the lock of its project", |d, p, _, _| lock_project(d, p, true)),
    ("the lock of another meeting", |d, _, ids, _| d.set_confidential(&ids[1], true).unwrap()),
    ("the deletion of another meeting", |d, _, ids, _| erase_meeting(d, &ids[1])),
    ("the lock of a note", |d, _, _, read| lock(d, read, true)),
    ("the deletion of a note", |d, _, _, read| erase(d, read)),
];

/// Two devices that have a project, its two meetings and a note the summary of the first one quotes.
fn quoting_a_note() -> (Device, Device, i64, [String; 2], i64) {
    let (a, b) = pair();
    let (p, meetings) = checked_project(&a);
    let read = quote_a_note(&a, &meetings[0]);
    sync(&a, &b);
    assert_eq!(a.shown(), b.shown());
    (a, b, p, meetings, read)
}

/// What the group knows of the meetings.
fn of_meetings(d: &Device) -> Vec<(String, serde_json::Value)> {
    d.all().into_iter().filter(|(path, _)| path.starts_with("meeting ")).collect()
}

type Delete = fn(&Db, &str);
const DELETES: [(&str, Delete); 2] = [("deleted", erase_meeting), ("thrown away", |d, id| ignore(d.trash_meeting(id).unwrap()))];

#[test]
fn what_a_withdrawal_takes_from_another_meeting_does_not_bring_it_back() {
    let mut wrong = Vec::new();
    for (what, withdraw) in WITHDRAWS {
        for (how, delete) in DELETES {
            for heard_at_once in [true, false] {
                let (a, b, p, meetings, read) = quoting_a_note();
                let there = b.meeting_of(&a, &meetings[0]);
                withdraw(&a, p, &meetings, read);
                // The other computer may hear of it first, and be heard only afterwards.
                if heard_at_once {
                    capture(&a);
                } else {
                    b.read(&a);
                }
                later();
                delete(&a, &meetings[0]);
                b.read(&a);
                a.read(&b);
                let is_left = [(&a, &meetings[0]), (&b, &there)].map(|(d, id)| d.get_meeting(id).unwrap().is_some());
                sync(&a, &b);
                if is_left != [false, false] || of_meetings(&a) != of_meetings(&b) {
                    wrong.push(format!("{what}, then {how}, at once: {heard_at_once}, {is_left:?}"));
                }
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn what_a_withdrawal_takes_from_another_meeting_undoes_nothing_written_there_since() {
    let mut wrong = Vec::new();
    for (what, withdraw) in &WITHDRAWS[1..] {
        for heard_at_once in [true, false] {
            let (a, b, p, meetings, read) = quoting_a_note();
            let there = b.meeting_of(&a, &meetings[0]);
            withdraw(&a, p, &meetings, read);
            if heard_at_once {
                capture(&a);
            } else {
                b.read(&a);
            }
            later();
            ignore(a.edit_report(&meetings[0], "# Relu").unwrap());
            ignore(a.set_action_check(action(&a, &meetings[0], "Relire"), Some((CheckStatus::Done, "Relu", None))).unwrap());
            b.read(&a);
            a.read(&b);
            let read = [(&a, &meetings[0]), (&b, &there)].map(|(d, id)| {
                let checks = column(d, &format!("SELECT coalesce(check_evidence, '') FROM actions WHERE meeting_id='{id}'"));
                [d.get_report(id).unwrap().unwrap().markdown, checks.concat()]
            });
            sync(&a, &b);
            if read.iter().any(|read| *read != ["# Relu", "Relu"]) || of_meetings(&a) != of_meetings(&b) {
                wrong.push(format!("{what}, at once: {heard_at_once}, {read:?}"));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn what_an_agent_said_without_the_notes_outlives_them() {
    let (a, b) = pair();
    let unread = note(&a, "Courses", "Du pain");
    let id = meeting(&a, "Point", &["Bonjour."]);
    summarize(&a, &id, "# Point", &[], &["Camille: Relire"]);
    let markdown = format!("# Point\n\nLe point.\n\n## {}\n\nVu dans un ticket.\n", crate::correlate::SECTION);
    ignore(a.save_correlation(&id, &Default::default(), &markdown, ("claude", None), &[]).unwrap());
    ignore(a.set_action_check(action(&a, &id, "Relire"), Some((CheckStatus::InProgress, "En cours", None))).unwrap());
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    let read = |d: &Db, id: &str| {
        let check = d.actions(id).unwrap().remove(0).check.map(|c| (c.evidence, c.stale));
        let summary = d.get_report(id).unwrap().unwrap();
        (summary.markdown, summary.correlated, summary.correlation_stale, check)
    };
    let whole = (markdown, true, false, Some(("En cours".to_string(), false)));
    assert_eq!([read(&a, &id), read(&b, &there)], [whole.clone(), whole.clone()]);
    // One that no agent read for it goes to the trash, on the other computer.
    ignore(b.trash_memo(b.same(&a, Kind::Note, unread)).unwrap());
    sync(&a, &b);
    assert_eq!([read(&a, &id), read(&b, &there)], [whole.clone(), whole]);
    assert_eq!(a.all(), b.all());
}

#[test]
fn what_an_agent_said_with_the_notes_does_not_outlive_them() {
    let (a, b, id, there, read) = quoted();
    summarize(&a, &id, "# Point\n\nLe point.\n", &[], &["Camille: Relire"]);
    let read = [read, quote_a_note(&a, &id)];
    ignore(a.set_action_check(action(&a, &id, "Relire"), Some((CheckStatus::InProgress, "Vu dans une note", None))).unwrap());
    run(&a, "UPDATE actions SET check_notes_rev=?1", &[&a.notes_rev().unwrap()]);
    sync(&a, &b);
    let stale = |d: &Db, id: &str| {
        let check = d.actions(id).unwrap().remove(0).check.map(|c| c.stale);
        (d.get_report(id).unwrap().unwrap().correlation_stale, check)
    };
    assert_eq!(stale(&b, &there), (false, Some(false)));
    // At once, where it was received.
    lock(&b, b.same(&a, Kind::Note, read[0]), true);
    assert_eq!(stale(&b, &there), (true, Some(true)));
    sync(&a, &b);
    assert_eq!((stale(&a, &id), stale(&b, &there)), ((true, Some(true)), (true, Some(true))));
    let told = [(&a, &id), (&b, &there)].map(|(d, id)| (told_summary(d, id)["markdown"].clone(), paths(d, id, "actions/").len()));
    assert_eq!(told[0], told[1]);
    assert_eq!(told[0].0.as_str().map(str::trim_end), Some("# Point\n\nLe point."));
}

#[test]
fn what_an_agent_said_since_a_note_was_withdrawn_stays() {
    let (a, b, id, there, _) = quoted();
    summarize(&a, &id, "# Point\n\nLe point.\n", &[], &["Camille: Relire"]);
    let read = quote_a_note(&a, &id);
    sync(&a, &b);
    lock(&a, read, true);
    capture(&a);
    later();
    // It read those that are left. Another computer hears of that first, then of the lock.
    let markdown = format!("# Point\n\nLe point.\n\n## {}\n\nVu dans une autre.\n", crate::correlate::SECTION);
    let scope = crate::core::RunScope { notes_rev: Some(a.notes_rev().unwrap()), ..Default::default() };
    ignore(a.save_correlation(&id, &scope, &markdown, ("claude", None), &[]).unwrap());
    ignore(a.set_action_check(action(&a, &id, "Relire"), Some((CheckStatus::Done, "Vu dans une autre", None))).unwrap());
    run(&a, "UPDATE actions SET check_notes_rev=?1", &[&a.notes_rev().unwrap()]);
    b.read_only(&a, |want| want.k == Kind::Meeting);
    b.read_only(&a, |want| want.k == Kind::Note);
    let read = |d: &Db, id: &str| {
        let check = d.actions(id).unwrap().remove(0).check.map(|c| (c.evidence, c.stale));
        (d.get_report(id).unwrap().map(|r| (r.markdown, r.correlation_stale)).unwrap(), check)
    };
    let whole = ((markdown, false), Some(("Vu dans une autre".to_string(), false)));
    assert_eq!([read(&a, &id), read(&b, &there)], [whole.clone(), whole.clone()]);
    sync(&a, &b);
    assert_eq!([read(&a, &id), read(&b, &there)], [whole.clone(), whole]);
    assert_eq!(of_meetings(&a), of_meetings(&b));
}

/// The summary of the meeting `id`, as it is told.
fn told_summary(d: &Device, id: &str) -> serde_json::Value {
    d.all().remove(&format!("meeting {} summary", d.name(id))).unwrap_or_default()
}

#[test]
fn the_later_of_two_summaries_stays_when_a_note_they_quote_is_withdrawn() {
    let mut wrong = Vec::new();
    for (what, withdraw) in &WITHDRAWS[3..] {
        for (rewritten_on_its_side, heard_first) in [(true, true), (true, false), (false, true), (false, false)] {
            let (a, b, p, meetings, read) = quoting_a_note();
            let there = b.meeting_of(&a, &meetings[0]);
            // Written again on one of them, before the other hears of it.
            later();
            let rewritten = format!("# Relu\n\nLe point relu.\n\n## {}\n\nVu dans une note.\n", crate::correlate::SECTION);
            let (d, id) = if rewritten_on_its_side { (&a, &meetings[0]) } else { (&b, &there) };
            ignore(d.edit_report(id, &rewritten).unwrap());
            capture(d);
            later();
            withdraw(&a, p, &meetings, read);
            if heard_first {
                b.read(&a);
            }
            a.read(&b);
            sync(&a, &b);
            let told = [told_summary(&a, &meetings[0]), told_summary(&b, &there)];
            let is_right =
                |told: &serde_json::Value| told["markdown"].as_str().is_some_and(|text| text.trim_end() == "# Relu\n\nLe point relu.");
            if !told.iter().all(is_right) || told[0] != told[1] || of_meetings(&a) != of_meetings(&b) {
                wrong.push(format!("{what}, rewritten on its side: {rewritten_on_its_side}, heard first: {heard_first}: {told:#?}"));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Two devices that have a meeting whose summary quotes a note. The meeting on each, and the note on the first.
fn quoted() -> (Device, Device, String, String, i64) {
    let (a, b) = pair();
    let id = meeting(&a, "Hublot", &["On garde deux écrans."]);
    summarize(&a, &id, "# Point\n\nLe point.\n", &[], &[]);
    let read = quote_a_note(&a, &id);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    (a, b, id, there, read)
}

#[test]
fn a_meeting_that_went_before_it_was_heard_that_its_summary_quotes_a_note_withdrawn_does_not_come_back() {
    let mut wrong = Vec::new();
    for (what, withdraw) in &WITHDRAWS[3..] {
        for (how, delete) in DELETES {
            let (a, b, id, there, read) = quoted();
            withdraw(&a, 0, &[id.clone(), String::new()], read);
            capture(&a);
            later();
            delete(&b, &there);
            sync(&a, &b);
            let left = [(&a, &id), (&b, &there)].map(|(d, id)| d.get_meeting(id).unwrap().is_some());
            if left != [false, false] || of_meetings(&a) != of_meetings(&b) {
                wrong.push(format!("{what}, {how}: {left:?}"));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn what_a_note_withdrawn_takes_from_a_confidential_meeting_was_not_typed_under_its_lock() {
    let mut wrong = Vec::new();
    for (what, withdraw) in &WITHDRAWS[3..] {
        for opened_where_withdrawn in [true, false] {
            let (a, b, id, there, read) = quoted();
            a.set_confidential(&id, true).unwrap();
            sync(&a, &b);
            withdraw(&a, 0, &[id.clone(), String::new()], read);
            sync(&a, &b);
            later();
            let (d, here) = if opened_where_withdrawn { (&a, &id) } else { (&b, &there) };
            d.set_confidential(here, false).unwrap();
            sync(&a, &b);
            let locked = [is_confidential(&a, &id), is_confidential(&b, &there)];
            let told = [told_summary(&a, &id), told_summary(&b, &there)];
            if locked != [false, false]
                || told[0] != told[1]
                || told[0]["markdown"].as_str().map(str::trim_end) != Some("# Point\n\nLe point.")
            {
                wrong.push(format!("{what}, opened there: {opened_where_withdrawn}, locked: {locked:?}, {told:?}"));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

fn stop(db: &Db, id: &str) {
    db.end_meeting(id, "2026-12-01T10:45:00+01:00").unwrap();
    db.set_meeting_status(id, "done").unwrap();
}

#[test]
fn what_arrives_for_a_meeting_listened_to_waits_until_it_ends() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour.", "Hublot est prêt."]);
    let other = meeting(&a, "Suite", &["Bonsoir."]);
    sync(&a, &b);
    let (there, other_there) = (b.meeting_of(&a, &id), b.meeting_of(&a, &other));
    listen_again(&b, &there);
    say(&b, &there, "On reprend.");
    a.rename_meeting(&id, "Point du port").unwrap();
    correct(&a, &id, 1, "Bonjour à tous.");
    line(&a, &id, "Une ligne");
    line(&a, &other, "Une ligne ailleurs");
    let seq = b.seq();
    b.told();
    sync(&a, &b);
    // Nothing of it is written, nor told; the others are.
    assert_eq!(b.get_meeting(&there).unwrap().unwrap().title.as_deref(), Some("Point"));
    assert_eq!(transcript(&b, &there), ["1 Bonjour.", "2 Hublot est prêt.", "3 On reprend."]);
    assert_eq!((lines(&b, &there), lines(&b, &other_there)), (vec![], vec!["Une ligne ailleurs".to_string()]));
    assert!(b.told().iter().all(|done| !done.meetings.contains(&there)));
    assert_eq!(transcript(&a, &id).len(), 2);
    // Each sentence marks it, and costs nothing until it ends: the reading leaves it where it is.
    let seq = seq.max(b.seq());
    for text in ["Un.", "Deux."] {
        say(&b, &there, text);
        assert_eq!(b.capture_changes(Duration::ZERO).unwrap(), Some(Captured::default()));
        assert_eq!(dirty(&b), [format!("meeting {there}")]);
    }
    // It is asked for once.
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!(b.seq(), seq);

    stop(&b, &there);
    sync(&a, &b);
    let read = ["1 Bonjour à tous.", "2 Hublot est prêt.", "3 On reprend.", "4 Un.", "5 Deux."];
    for (d, id) in [(&a, &id), (&b, &there)] {
        assert_eq!(transcript(d, id), read);
        assert_eq!((d.get_meeting(id).unwrap().unwrap().title.as_deref(), lines(d, id)), (Some("Point du port"), vec!["Une ligne".into()]));
    }
    assert_eq!(a.all(), b.all());
    assert_eq!(a.shown(), b.shown());
    assert_eq!(b.with(|c| c.query_row("SELECT count(*) FROM sync_objects WHERE pending=1", [], |r| r.get::<_, i64>(0))).unwrap(), 0);
}

/// Another computer asks for the meeting meanwhile, and goes on without what changed in it: it has no end, for one.
#[test]
fn a_meeting_asked_for_while_it_is_listened_to_is_told_whole_once_it_ends() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    listen_again(&a, &id);
    let c = Device::joining(3);
    sync(&a, &c);
    assert_eq!(c.try_meeting_of(&a, &id), None);
    let seq = a.seq();
    sync(&a, &c);
    sync(&a, &b);
    assert_eq!(a.seq(), seq, "nothing more until it ends");
    // It ends as it was: no change of the user's says that the other one misses something.
    a.end_meeting(&id, END).unwrap();
    a.set_meeting_status(&id, "done").unwrap();
    sync(&a, &c);
    assert_eq!(transcript(&c, &c.meeting_of(&a, &id)), ["1 Bonjour."]);
    sync(&a, &b);
    assert_eq!((a.all(), a.all()), (b.all(), c.all()));
    let seq = a.seq();
    sync(&a, &c);
    assert_eq!(a.seq(), seq, "said once");
}

#[test]
fn a_lock_does_not_wait_for_the_end_of_a_meeting() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    summarize(&a, &id, "# Point", &[], &["Camille: Relire"]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    listen_again(&b, &there);
    say(&b, &there, "On reprend.");
    ignore(b.enqueue_job(JobKind::Correlate, Some(&there), &json!({})).unwrap());
    a.set_confidential(&id, true).unwrap();
    b.told();
    sync(&a, &b);
    assert!(is_confidential(&b, &there));
    assert_eq!(b.get_meeting(&there).unwrap().unwrap().status, "live", "it goes on being listened to");
    assert_eq!(column(&b, "SELECT status FROM jobs"), ["cancelled"]);
    assert!(withdrawn(&b).iter().any(|w| w.confidential == [there.clone()]));
    // Heard again, it does nothing more.
    sync(&a, &b);
    assert!(withdrawn(&b).is_empty());
    say(&b, &there, "Entre nous.");
    stop(&b, &there);
    sync(&a, &b);
    assert_eq!((transcript(&a, &id).len(), transcript(&b, &there).len()), (1, 3));
    // Said under the lock: public only where it was said.
    a.set_confidential(&id, false).unwrap();
    sync(&a, &b);
    assert!(is_confidential(&b, &there) && transcript(&a, &id).len() == 1);
    b.set_confidential(&there, false).unwrap();
    sync(&a, &b);
    assert_eq!(transcript(&a, &id).len(), 3);
    assert_eq!(a.all(), b.all());
}

/// Its user locks a meeting whose summary nobody was told of yet: another device that opens it hears nothing of what that says.
#[test]
fn what_a_summary_said_just_before_a_lock_is_made_public_by_its_author_only() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    summarize(&b, &there, "# Point", &["Livrer mardi"], &["Camille: Relire"]);
    capture(&b);
    b.set_confidential(&there, true).unwrap();
    sync(&a, &b);
    a.set_confidential(&id, false).unwrap();
    sync(&a, &b);
    let says = |d: &Device| ["Livrer mardi", "Relire"].map(|text| serde_json::to_string(&d.all()).unwrap().contains(text));
    assert_eq!((is_confidential(&b, &there), says(&a), says(&b)), (true, [false; 2], [false; 2]));
    b.set_confidential(&there, false).unwrap();
    sync(&a, &b);
    assert_eq!((decisions(&a, &id), actions(&a, &id)), (vec!["Livrer mardi".into()], vec!["Camille: Relire".into()]));
    assert_eq!(a.all(), b.all());
}

/// What was given before the lock and not told yet is no more typed under it when the meeting was listened to.
#[test]
fn a_meeting_locked_elsewhere_while_it_is_listened_to_is_opened_from_there_too() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    b.rename_meeting(&there, "Point Cygne").unwrap();
    capture(&b);
    listen_again(&b, &there);
    a.set_confidential(&id, true).unwrap();
    sync(&a, &b);
    // Nothing was said since.
    b.end_meeting(&there, END).unwrap();
    b.set_meeting_status(&there, "done").unwrap();
    sync(&a, &b);
    let title = || a.get_meeting(&id).unwrap().unwrap().title.unwrap();
    assert_eq!((is_confidential(&b, &there), title()), (true, "Point".into()));
    a.set_confidential(&id, false).unwrap();
    sync(&a, &b);
    assert_eq!((is_confidential(&b, &there), title()), (false, "Point Cygne".into()));
    assert_eq!(a.all(), b.all());
}

#[test]
fn two_things_that_wait_for_the_end_of_a_meeting_are_put_together() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    line(&a, &id, "Une ligne");
    sync(&a, &b);
    let c = Device::joining(3);
    c.read(&a);
    a.read(&c);
    let [on_b, on_c] = [&b, &c].map(|d| d.meeting_of(&a, &id));
    listen_again(&b, &on_b);
    say(&b, &on_b, "On reprend.");
    // Neither of the two others knows of the other.
    for (d, id, text) in [(&a, &id, "Écrite ici"), (&c, &on_c, "Écrite là")] {
        d.update_note(d.notes(id).unwrap()[0].id, text).unwrap();
        d.set_meeting_context(id, text, None).unwrap();
        capture(d);
        later();
    }
    b.read(&a);
    b.read(&c);
    b.read(&a);
    assert_eq!(lines(&b, &on_b), ["Une ligne"]);
    stop(&b, &on_b);
    for _ in 0..2 {
        sync(&a, &b);
        sync(&b, &c);
    }
    for (d, id) in [(&a, &id), (&b, &on_b), (&c, &on_c)] {
        let mut both = lines(d, id);
        both.sort();
        assert_eq!(both, ["Écrite ici", "Écrite là"]);
        assert_eq!(column(d, "SELECT text FROM meeting_context"), ["Écrite là"]);
        assert_eq!(column(d, "SELECT text FROM context_files"), ["Écrite ici"]);
        assert_eq!(transcript(d, id), ["1 Bonjour.", "2 On reprend."]);
    }
    assert_eq!(a.all(), b.all());
    assert_eq!(b.all(), c.all());
}

/// The others may have nothing more to say for days: what waited for the end of a meeting is there as soon as it is over, and
/// whoever asks this computer for what is new hears of the two at once. One it had not told yet too.
#[test]
fn what_waits_for_the_end_of_a_meeting_waits_for_nothing_else() {
    let known = || {
        let (a, b) = pair();
        let id = meeting(&a, "Point", &["Bonjour."]);
        sync(&a, &b);
        let there = b.meeting_of(&a, &id);
        listen_again(&b, &there);
        say(&b, &there, "On reprend.");
        line(&a, &id, "Une ligne");
        (a, b, id, there, None)
    };
    let not_told_yet = || {
        let before = |db: &Db| meeting(db, "Point", &["Bonjour."]);
        let (a, b, id, dir) = copied(before, |db, id| ignore(line(db, id, "Une ligne")), |_, _| {});
        listen_again(&b, &id);
        say(&b, &id, "On reprend.");
        (a, b, id.clone(), id, Some(dir))
    };
    for (a, b, id, there, _dir) in [known(), not_told_yet()] {
        b.read(&a);
        assert_eq!(lines(&b, &there), Vec::<String>::new());
        stop(&b, &there);
        // This computer reads nobody.
        a.read(&b);
        assert_eq!(lines(&b, &there), ["Une ligne"]);
        assert_eq!(transcript(&a, &id), ["1 Bonjour.", "2 On reprend."]);
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn a_meeting_deleted_elsewhere_while_it_is_listened_to_goes_on() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    listen_again(&b, &there);
    erase_meeting(&a, &id);
    sync(&a, &b);
    assert_eq!(transcript(&b, &there), ["1 Bonjour."]);
    assert_eq!(b.sync_held().unwrap(), None);
    say(&b, &there, "On reprend.");
    stop(&b, &there);
    sync(&a, &b);
    sync(&a, &b);
    // What was said since brings it back.
    assert_eq!(transcript(&b, &there), ["1 Bonjour.", "2 On reprend."]);
    assert_eq!(transcript(&a, &a.meeting_of(&b, &there)), ["1 Bonjour.", "2 On reprend."]);
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_meeting_whose_summary_is_being_written_waits() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    b.set_meeting_status(&there, "processing").unwrap();
    ignore(b.enqueue_job(JobKind::Report, Some(&there), &json!({})).unwrap());
    let job = b.claim_job(&[JobKind::Report]).unwrap().unwrap();
    correct(&a, &id, 1, "Bonsoir.");
    sync(&a, &b);
    assert_eq!(transcript(&b, &there), ["1 Bonjour."]);
    summarize(&b, &there, "# Point", &[], &["Camille: Relire"]);
    assert!(b.finish_job(&job, "done", None).unwrap());
    b.set_meeting_status(&there, "done").unwrap();
    sync(&a, &b);
    assert_eq!(transcript(&b, &there), ["1 Bonsoir."]);
    assert_eq!(actions(&a, &id), ["Camille: Relire"]);
    assert_eq!(a.all(), b.all());
}
