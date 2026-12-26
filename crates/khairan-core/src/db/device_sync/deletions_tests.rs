//! What is deleted for good on one device, and what that does on the others.

use super::deletions::HeldItem;
use super::meeting_testing::{decision, line, meeting, summarize};
use super::testing::*;
use crate::db::Db;
use crate::db::memos::MemoChange;
use crate::device_sync::exchange::{ANSWER_BYTES, Engine, LeftOut, PAGE_OBJECTS, Source};
use crate::device_sync::state::Kind;
use crate::model::ReplacedDecision;
use std::time::Duration;

/// Two devices that have the same `n` notes, with their ids on each.
fn with_notes(n: usize) -> (Device, Device, Vec<i64>, Vec<i64>) {
    let (a, b) = pair();
    let here: Vec<i64> = (0..n).map(|i| note(&a, &format!("Note {i:02}"), "Une ligne")).collect();
    sync(&a, &b);
    let there = here.iter().map(|&id| b.same(&a, Kind::Note, id)).collect();
    (a, b, here, there)
}

#[test]
fn a_few_deletions_go_everywhere() {
    let (a, b, here, there) = with_notes(8);
    for &id in &here[..5] {
        erase(&a, id);
    }
    b.told();
    sync(&a, &b);
    assert_eq!(titles(&b), ["Note 05", "Note 06", "Note 07"]);
    assert_eq!(b.sync_held().unwrap(), None);
    let gone: Vec<i64> = b.told().iter().flat_map(|done| done.notes_gone.clone()).collect();
    assert_eq!(gone, there[..5]);
    // They do not come again, even from a device that has not heard of it.
    let c = Device::joining(3);
    sync(&b, &c);
    sync(&a, &c);
    assert_eq!((titles(&a), titles(&c)), (titles(&b), titles(&b)));
    // Neither from the trash that is emptied, however many.
    let (a, b, here, _) = with_notes(30);
    for &id in &here {
        ignore(a.trash_memo(id).unwrap());
    }
    sync(&a, &b);
    ignore(a.empty_memo_trash().unwrap());
    sync(&a, &b);
    assert_eq!((count(&b, "memos"), b.sync_held().unwrap()), (0, None));
}

#[test]
fn a_lot_of_deletions_waits_for_the_users_answer() {
    for delete in [false, true] {
        let (a, b, here, there) = with_notes(30);
        for &id in &here[..25] {
            erase(&a, id);
        }
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!(titles(&b).len(), 30);
        assert_eq!(b.sync_held().unwrap().map(|h| (h.notes, h.meetings)), Some((25, 0)));
        // What was written in one of them meanwhile brings it back whatever the answer.
        write(&b, there[0], "Une ligne de plus");
        b.sync_answer(delete, "fr", &mut |_| {}).unwrap();
        assert_eq!(b.sync_held().unwrap(), None);
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!(titles(&b).len(), if delete { 6 } else { 30 });
        assert_eq!(titles(&a), titles(&b));
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn what_waits_to_go_is_told_as_deleted_and_nothing_else() {
    let (a, b, here, there) = with_notes(30);
    // A third device was told of them all, and asks for them a moment later.
    let c = Device::joining(3);
    let wants = c.engine.missing(&b.engine.changes(c.id, None, PAGE_OBJECTS).unwrap()).unwrap();
    for &id in &here[..25] {
        erase(&a, id);
    }
    b.read(&a);
    // What is written in it that whoever deleted it had not seen brings a note back.
    write(&b, there[0], "Une ligne de plus");
    assert_eq!(b.sync_held().unwrap().map(|held| held.notes), Some(25));
    let page = b.engine.changes(a.id, None, PAGE_OBJECTS).unwrap().objects;
    let file = b.space_batch(0, PAGE_OBJECTS, ANSWER_BYTES, Duration::MAX).unwrap().objects;
    let given = b.engine.values(&wants, ANSWER_BYTES).unwrap();
    let told = page.iter().filter(|o| o.k == Kind::Note).map(|o| (o.d.is_some(), !o.f.is_empty()));
    let in_a_file = file.iter().filter(|(o, _)| o.k == Kind::Note).map(|(o, _)| (o.d.is_some(), !o.f.is_empty()));
    let given = given.iter().filter(|o| o.k == Kind::Note).map(|o| (o.d.is_some(), !o.f.is_empty()));
    for said in [told.collect::<Vec<_>>(), in_a_file.collect(), given.collect()] {
        let count = |what| said.iter().filter(|said| **said == what).count();
        // Deleted, deleted and written since, there.
        assert_eq!((count((true, false)), count((true, true)), count((false, true))), (24, 1, 5));
    }
    // That third device, that comes meanwhile, has them all once the user keeps them.
    sync(&b, &c);
    assert_eq!(titles(&c).len(), 6);
    b.sync_answer(false, "fr", &mut |_| {}).unwrap();
    sync(&b, &c);
    sync(&a, &b);
    assert_eq!([&a, &b, &c].map(|d| titles(d).len()), [30, 30, 30]);
    assert_eq!((a.all(), c.all()), (b.all(), b.all()));
}

#[test]
fn what_waits_for_the_users_answer_is_listed_as_it_is_counted() {
    let (a, b) = pair();
    let mut notes: Vec<i64> = (0..23).map(|i| note(&a, &format!("Note {i:02}"), "Une ligne")).collect();
    let (bare, secret) = (note(&a, "", "Sans titre\nla suite"), note(&a, "", "Un secret"));
    notes.extend([bare, secret]);
    let (p, f) = (project(&a, "Cygne", ""), a.create_memo_folder("Ateliers", None, None).unwrap());
    let held = meeting(&a, "Cadrage Cygne", &["On garde le jeudi."]);
    let thrown = note(&a, "Brouillon", "Déjà à la corbeille");
    lock(&a, secret, true);
    // Locked after it was exchanged: the other computer has it, and its deletion is told.
    lock(&a, secret, false);
    sync(&a, &b);
    lock(&a, secret, true);
    ignore(a.trash_memo(thrown).unwrap());
    sync(&a, &b);
    assert_eq!(b.sync_held_items().unwrap(), []);
    let [seventh, secret, held_there, f_there, p_there] = [
        b.same(&a, Kind::Note, notes[7]).to_string(),
        b.same(&a, Kind::Note, secret).to_string(),
        b.meeting_of(&a, &held),
        b.same(&a, Kind::Folder, f).to_string(),
        b.same(&a, Kind::Project, p).to_string(),
    ];
    for &id in notes.iter().chain([&thrown]) {
        erase(&a, id);
    }
    ignore(a.delete_meeting(&held).unwrap());
    ignore(a.delete_memo_folder(f).unwrap());
    ignore(a.delete_project(p, false).unwrap());
    b.read(&a);
    let count = b.sync_held().unwrap().unwrap();
    assert_eq!((count.notes, count.meetings, count.projects, count.folders), (25, 1, 1, 1));
    run(&b, "UPDATE memos SET updated_at='2026-12-01T08:00:00Z'", &[]);
    // Ten to ten in Paris is before five to nine in London.
    run(&b, "UPDATE memos SET updated_at='2026-12-01T09:50:00+01:00' WHERE title='Note 07'", &[]);
    run(&b, "UPDATE meetings SET started_at='2026-12-01T08:55:00Z'", &[]);
    let items = b.sync_held_items().unwrap();
    let named = |kind, id: &str, title: &str, at: Option<&str>, confidential| HeldItem {
        kind,
        id: id.into(),
        title: title.into(),
        at: at.map(Into::into),
        confidential,
    };
    assert_eq!(items.len(), 28);
    assert_eq!(items[0], named(Kind::Meeting, &held_there, "Cadrage Cygne", Some("2026-12-01T08:55:00Z"), false));
    assert_eq!(items[1], named(Kind::Note, &seventh, "Note 07", Some("2026-12-01T09:50:00+01:00"), false));
    assert_eq!(items[26], named(Kind::Folder, &f_there, "Ateliers", None, false));
    assert_eq!(items[27], named(Kind::Project, &p_there, "Cygne", None, false));
    // One without a title says its first line, but not a confidential one.
    assert!(items.iter().any(|item| item.title == "Sans titre"));
    assert!(items.contains(&named(Kind::Note, &secret, "", Some("2026-12-01T08:00:00Z"), true)));
    b.sync_answer(false, "fr", &mut |_| {}).unwrap();
    assert_eq!(b.sync_held_items().unwrap(), []);
}

#[test]
fn a_note_of_the_trash_stays_there_when_the_user_keeps_what_was_deleted_elsewhere() {
    let (a, b, here, _) = with_notes(30);
    let f = a.create_memo_folder("Ateliers", None, None).unwrap();
    let n = note_in(&a, "Brouillon", "Une ligne", None, Some(f));
    sync(&a, &b);
    ignore(b.trash_memo(b.same(&a, Kind::Note, n)).unwrap());
    for &id in here[..25].iter().chain([&n]) {
        erase(&a, id);
    }
    b.read(&a);
    assert_eq!(b.sync_held().unwrap().map(|held| held.notes), Some(25));
    // It is somewhere else since, which whoever deleted it had not seen.
    ignore(b.delete_memo_folder(b.same(&a, Kind::Folder, f)).unwrap());
    b.sync_answer(false, "fr", &mut |_| {}).unwrap();
    assert!(unnoticed(&b).is_empty(), "{:?}", unnoticed(&b));
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!(titles(d).len(), 30);
        assert_eq!(column(d, "SELECT title FROM memos WHERE deleted_at IS NOT NULL"), ["Brouillon"]);
    }
}

/// What the user keeps is as old as it was: what a third device made of it meanwhile, that whoever deleted it had not seen,
/// stays. Nor is it opened, or left in the trash where only that had been heard.
#[test]
fn what_the_user_keeps_does_not_undo_what_another_device_changed_meanwhile() {
    let (a, b, here, _) = with_notes(30);
    let [renamed, written, secret, thrown, ours] = [here[0], here[1], here[2], here[3], here[4]];
    for on in [true, false] {
        lock(&a, secret, on);
        sync(&a, &b);
    }
    let c = Device::joining(3);
    sync(&a, &c);
    let of = |d: &Device, id: i64| d.same(&a, Kind::Note, id);
    // The first computer writes in one, and throws one away: only the third one hears of that before they are deleted.
    write(&a, ours, "Écrit avant la suppression");
    ignore(a.trash_memo(thrown).unwrap());
    sync(&a, &c);
    let there = [renamed, written, secret, thrown, ours].map(|id| of(&c, id));
    let kept = [renamed, written, secret, thrown, ours].map(|id| of(&b, id));
    for &id in &here[..25] {
        erase(&a, id);
    }
    ignore(c.update_memo(there[0], &MemoChange { title: Some("Corrigé"), ..Default::default() }).unwrap());
    write(&c, there[1], "Écrit entre-temps");
    lock(&c, there[2], true);

    b.read(&a);
    assert_eq!(b.sync_held().unwrap().map(|held| held.notes), Some(25));
    b.sync_answer(false, "fr", &mut |_| {}).unwrap();
    sync(&b, &c);
    sync(&a, &b);
    for (d, ids) in [(&b, kept), (&c, there)] {
        assert_eq!(text_of(d, ids[0]).0, "Corrigé");
        assert_eq!(text_of(d, ids[1]).1, "Écrit entre-temps");
        assert!(is_secret(d, ids[2]));
        assert_eq!(text_of(d, ids[4]).1, "Écrit avant la suppression");
        assert_eq!((titles(d).len(), count(d, "memos WHERE deleted_at IS NOT NULL")), (30, 0));
    }
    // What was locked meanwhile is not even mentioned where it is gone.
    assert_eq!(titles(&a).len(), 29);
    assert!(unnoticed(&b).is_empty() && unnoticed(&c).is_empty());
}

#[test]
fn a_note_written_elsewhere_survives_its_deletion() {
    let (a, b, here, there) = with_notes(2);
    write(&b, there[0], "Écrit entre-temps");
    erase(&a, here[0]);
    erase(&a, here[1]);
    sync(&a, &b);
    assert_eq!((titles(&a), titles(&b)), (vec!["Note 00".to_string()], vec!["Note 00".to_string()]));
    let back = a.same(&b, Kind::Note, there[0]);
    assert_eq!(text_of(&a, back).1, "Écrit entre-temps");
    assert_eq!(a.all(), b.all());
}

/// A later meeting that replaced a decision of one deleted elsewhere is no reason for that one to come back: neither when it
/// says so for the first time, nor when its own decision is worded otherwise. With another one, that comes back too.
#[test]
fn what_a_later_meeting_says_of_a_deleted_one_does_not_bring_it_back() {
    let old_and_new = |d: &Db| {
        let decided = "SELECT m.title || ': ' || d.text || coalesce(', then ' || d.replaced_by, '') FROM decisions d \
                       JOIN meetings m ON m.id = d.meeting_id ORDER BY m.title";
        column(d, decided)
    };
    for (said_before, wrote_a_line) in [(true, false), (false, false), (true, true)] {
        let (a, b) = pair();
        let [old, next] = [("Point", "Livrer mardi"), ("Suite", "Livrer vendredi")].map(|(title, decided)| {
            let id = meeting(&a, title, &["Bonjour."]);
            summarize(&a, &id, "# Compte rendu", &[decided], &[]);
            id
        });
        let replace = |d: &Db, old: &str, next: &str| {
            let replaced = ReplacedDecision { id: decision(d, old, "Livrer mardi"), by: "Livrer vendredi".into() };
            d.set_replaced_decisions(next, &[replaced]).unwrap();
        };
        if said_before {
            replace(&a, &old, &next);
        }
        sync(&a, &b);
        let [there, later] = [&old, &next].map(|id| b.meeting_of(&a, id));
        ignore(a.delete_meeting(&old).unwrap());
        if said_before {
            assert!(b.update_decision(decision(&b, &later, "Livrer vendredi"), "Livrer jeudi").unwrap());
        } else {
            replace(&b, &there, &later);
        }
        if wrote_a_line {
            line(&b, &there, "Voir les horaires");
        }
        sync(&a, &b);
        let left: &[&str] = match (said_before, wrote_a_line) {
            (_, true) => &["Point: Livrer mardi, then Livrer jeudi", "Suite: Livrer jeudi"],
            (true, false) => &["Suite: Livrer jeudi"],
            (false, false) => &["Suite: Livrer vendredi"],
        };
        for (name, d) in [("a", &a), ("b", &b)] {
            assert_eq!(old_and_new(d), left, "on {name}, said before: {said_before}, and a line: {wrote_a_line}");
        }
    }
}

#[test]
fn a_note_in_the_trash_here_goes_when_it_is_deleted_for_good_elsewhere() {
    for told_first in [false, true] {
        let (a, b, here, there) = with_notes(2);
        erase(&a, here[0]);
        ignore(b.trash_memo(there[0]).unwrap());
        if told_first {
            a.read(&b);
        }
        sync(&a, &b);
        assert_eq!((notes(&a), notes(&b)), (vec![here[1]], vec![there[1]]));
        assert_eq!(a.all(), b.all());
        // Nobody asks for it again.
        let seqs = (a.seq(), b.seq());
        sync(&a, &b);
        assert_eq!((a.seq(), b.seq()), seqs);
    }
}

#[test]
fn a_note_that_came_back_goes_to_the_trash_like_any_other() {
    let (a, b, here, there) = with_notes(1);
    ignore(a.trash_memo(here[0]).unwrap());
    sync(&a, &b);
    ignore(a.permanently_delete_memo(here[0]).unwrap());
    ignore(b.restore_memo(there[0]).unwrap());
    sync(&a, &b);
    assert_eq!((titles(&a), titles(&b)), (vec!["Note 00".to_string()], vec!["Note 00".to_string()]));
    ignore(b.trash_memo(there[0]).unwrap());
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!((notes(&a).len(), notes(&b).len()), (1, 1));
    assert!(titles(&a).is_empty() && titles(&b).is_empty());
    assert_eq!(a.all(), b.all());
}

#[test]
fn what_was_put_in_a_folder_deleted_elsewhere_goes_to_its_project() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let f = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    let old = note_in(&a, "Ancienne", "Une ligne", Some(p), Some(f));
    sync(&a, &b);
    let (there, project_there) = (b.same(&a, Kind::Folder, f), b.same(&a, Kind::Project, p));
    let new = note_in(&b, "Nouvelle", "Une ligne", Some(project_there), Some(there));
    let sub = b.create_memo_folder("Mars", Some(there), Some(project_there)).unwrap();
    ignore(a.delete_memo_folder(f).unwrap());
    sync(&a, &b);
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!(column(d, "SELECT name FROM memo_folders"), ["Mars"]);
        assert_eq!(column(d, "SELECT count(*) FROM memo_folders WHERE parent_id IS NULL AND project_id IS NOT NULL"), ["1"]);
        let id = d.same(&b, Kind::Note, new);
        let found = d.memo(id).unwrap().unwrap();
        assert_eq!((found.folder_id, found.project_id), (None, Some(d.same(&a, Kind::Project, p))));
        // Its notes of then went to the trash with it.
        assert!(d.memo(d.same(&a, Kind::Note, old)).unwrap().is_none());
    }
    assert!(b.memo_folder(sub).unwrap().is_some());
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_project_deleted_elsewhere_leaves_its_notes() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "Le site du port");
    let f = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    let n = note_in(&a, "Budget", "Une ligne", Some(p), Some(f));
    sync(&a, &b);
    b.told();
    ignore(a.delete_project(p, false).unwrap());
    sync(&a, &b);
    assert_eq!((count(&a, "projects"), count(&b, "projects")), (0, 0));
    assert!(b.told().iter().any(|done| done.projects));
    let there = b.memo(b.same(&a, Kind::Note, n)).unwrap().unwrap();
    assert_eq!(there.project_id, None);
    assert_eq!(b.memo_folder(there.folder_id.unwrap()).unwrap().unwrap().project_id, None);
    assert_eq!(a.all(), b.all());

    // Its context written elsewhere meanwhile, it comes back.
    let p = project(&a, "Hublot", "Au départ");
    sync(&a, &b);
    let there = b.same(&a, Kind::Project, p);
    b.update_project(there, "Hublot", Some("Écrit entre-temps"), None, None).unwrap();
    ignore(a.delete_project(p, false).unwrap());
    sync(&a, &b);
    assert_eq!(column(&a, "SELECT name || ' : ' || context FROM projects"), ["Hublot : Écrit entre-temps"]);
    assert_eq!(a.all(), b.all());
}

#[test]
fn what_was_deleted_here_and_written_elsewhere_comes_back_whole() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Une ligne");
    ignore(a.set_memo_tags(n, &["À relire".into()]).unwrap());
    run(&a, "UPDATE memos SET created_at='2024-02-03T10:00:00+01:00' WHERE id=?1", &[&n]);
    sync(&a, &b);
    write(&b, b.same(&a, Kind::Note, n), "Écrit sur le second");
    erase(&a, n);
    // Read before anyone hears of the deletion.
    a.read(&b);
    assert_eq!(text_of(&a, n), ("Budget".into(), "Écrit sur le second".into()));
    // The same instant, in this computer's own time zone.
    assert_eq!(column(&a, "SELECT datetime(created_at) FROM memos"), ["2024-02-03 09:00:00"]);
    assert_eq!(column(&a, "SELECT tag FROM memo_tags"), ["À relire"]);
    sync(&a, &b);
    assert_eq!(a.all(), b.all());
    assert_eq!(titles(&b), ["Budget"]);
}

#[test]
fn what_is_deleted_while_it_is_read_comes_back_whole_the_next_time() {
    for told_meanwhile in [false, true] {
        let (a, b) = pair();
        let n = note(&a, "Budget", "Une ligne");
        sync(&a, &b);
        write(&b, b.same(&a, Kind::Note, n), "Écrit sur le second");
        let page = b.engine.changes(a.id, a.engine.read_so_far(Source::Direct(b.id)).unwrap().as_ref(), PAGE_OBJECTS).unwrap();
        let wants = a.engine.missing(&page).unwrap();
        assert!(wants.iter().all(|w| !w.p.contains(&"title".to_string())));
        let given = b.engine.values(&wants, ANSWER_BYTES).unwrap();
        erase(&a, n);
        if told_meanwhile {
            capture(&a);
        }
        let e = a.engine.apply(&given).unwrap_err();
        assert_eq!(e.downcast_ref::<LeftOut>(), Some(&LeftOut(1)));
        assert_eq!(count(&a, "memos"), 0);
        a.read(&b);
        assert_eq!(text_of(&a, n), ("Budget".into(), "Écrit sur le second".into()));
    }
}

/// Three devices that have the same note and the same project, with their ids on the first and on the last.
fn three() -> (Device, Device, Device, [i64; 2], [i64; 2]) {
    let (a, b) = pair();
    let (n, p) = (note(&a, "Budget", "Une ligne"), project(&a, "Hublot", "Au départ"));
    sync(&a, &b);
    let c = Device::joining(3);
    sync(&a, &c);
    sync(&b, &c);
    let there = [c.same(&a, Kind::Note, n), c.same(&a, Kind::Project, p)];
    (a, b, c, [n, p], there)
}

/// The texts of the notes, the contexts of the projects and their documents.
fn all_texts(d: &Device) -> Vec<String> {
    let mut all = column(d, "SELECT body FROM memo_bodies");
    all.extend(column(d, "SELECT context FROM projects"));
    all.extend(column(d, "SELECT text FROM project_files"));
    all
}

#[test]
fn a_text_the_deletion_never_saw_does_not_give_way_to_a_later_one_that_went_with_it() {
    // Who reads whom before all of them do. The third has written; the first has written later, and deleted; the second has
    // what the first wrote, and does not know it went. Then whether the third hears of that text before the deletion.
    let orders: [(&[(usize, usize)], bool); 4] = [
        (&[(2, 0), (2, 1)], false),
        (&[(2, 0), (0, 2), (0, 1), (1, 0)], false),
        (&[(0, 2), (0, 1), (2, 1)], true),
        (&[(1, 2), (0, 1), (2, 0)], true),
    ];
    for (order, too_early) in orders {
        let (a, b, c, [n, p], [note_there, project_there]) = three();
        write(&c, note_there, "Écrit sur le troisième");
        c.update_project(project_there, "Hublot", Some("Contexte du troisième"), None, None).unwrap();
        capture(&c);
        std::thread::sleep(Duration::from_millis(2));
        write(&a, n, "Écrit sur le premier");
        a.update_project(p, "Hublot", Some("Contexte du premier"), None, None).unwrap();
        ignore(a.trash_memo(n).unwrap());
        b.read(&a);
        a.permanently_delete_memo(n).unwrap().unwrap();
        ignore(a.delete_project(p, false).unwrap());
        let all = [&a, &b, &c];
        order.iter().for_each(|&(to, from)| all[to].read(all[from]));
        for _ in 0..2 {
            sync(&a, &c);
            sync(&b, &c);
            sync(&a, &b);
        }
        for d in all {
            let texts = all_texts(d);
            if too_early {
                // It gave way then, and was kept some other way.
                assert!(texts.iter().any(|text| text == "Écrit sur le troisième"), "{order:?}: {texts:?}");
                assert!(texts.iter().any(|text| text == "Contexte du troisième"), "{order:?}: {texts:?}");
            } else {
                // It stays where it was written, and what was deleted is over.
                assert_eq!(texts, ["Écrit sur le troisième", "Contexte du troisième"], "{order:?}");
                assert_eq!(titles(d), ["Budget"], "{order:?}");
            }
            assert_eq!((d.all(), d.shown()), (a.all(), a.all()), "{order:?}");
        }
    }
}
