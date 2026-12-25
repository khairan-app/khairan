//! The rules that say which computer keeps a folder of Markdown files, each by itself, where the whole that `mirrors_tests` and
//! `claims_tests` look at would not show that one is not followed.

use super::claims_tests::taken;
use super::mirrors::{Mirror, Written};
use super::mirrors_taking_tests::with_an_image;
use super::mirrors_tests::*;
use super::testing::*;
use crate::db::Db;
use crate::db::rows::utc_in;
use crate::device_sync::state::Kind;
use crate::model::MemoSyncState::{Active, PausedConfidential, PausedElsewhere, Syncing};
use serde_json::json;

/// A note that no device here has.
const FAR: &str = "0f6d1a7e-52c4-4c0b-9a37-8a1f4f0b6c21";

/// Two computers that share a folder, left to the first one by the second.
fn shared() -> (Computer, Computer, Vault, [i64; 2]) {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let links = [a.links(&vault, there, 1), b.links(&vault, here, 2)];
    a.pass(links[0]);
    hear(&a, &b);
    assert_eq!(b.pass(links[1]), PausedElsewhere);
    (a, b, vault, links)
}

/// What `what` is for the link `link`.
fn of_link(db: &Db, link: i64, what: &str) -> String {
    column(db, &format!("SELECT coalesce({what}, '') FROM memo_sync_links WHERE id = {link}")).remove(0)
}

/// The project or the folder of notes that the link `link` is of.
fn root(db: &Db, link: i64) -> String {
    of_link(db, link, "coalesce((SELECT name FROM projects WHERE id = project_id), (SELECT name FROM memo_folders WHERE id = folder_id))")
}

fn id_of_project(db: &Db, name: &str) -> i64 {
    db.with(|c| c.query_row("SELECT id FROM projects WHERE name=?1", [name], |r| r.get(0))).unwrap()
}

fn said(c: &Computer) -> Vec<Mirror> {
    serde_json::from_str(&c.says()).unwrap()
}

/// What `c` heard that `other` keeps.
fn heard(c: &Computer, other: &Computer) -> Vec<Mirror> {
    serde_json::from_str(&column(c, &format!("SELECT mirrors FROM sync_devices WHERE id = '{}'", other.id)).remove(0)).unwrap()
}

/// Before the group is known, `b` is a computer like any other.
fn before_it_joins(b: &Computer, does: impl FnOnce()) {
    run(b, "UPDATE sync_state SET mode=''", &[]);
    does();
    run(b, "UPDATE sync_state SET mode='joining'", &[]);
}

/// Of a folder of notes that the first computer keeps, a note at the root of its project is not.
#[test]
fn a_folder_of_notes_does_not_hold_what_is_beside_it() {
    let (a, b, [there, _]) = two();
    let devis = a.create_memo_folder("Devis", None, Some(there)).unwrap();
    note_in(&a, "Lot 1", "La charpente.", Some(there), Some(devis));
    let (vault, whole, brought) = (Vault::new(), Vault::new(), Vault::new());
    a.pass(a.links_to(&vault, (None, Some(devis)), 1));
    hear(&a, &b);
    let elsewhere = b.links(&whole, b.same(&a, Kind::Project, there), 2);
    assert_eq!(b.pass(elsewhere), Active);
    let budget = whole.holds()["Budget.md"].0.clone();
    b.core.unlink_memo_folder(elsewhere).unwrap();
    brought.puts("Budget.md", &budget);
    let lb = b.links(&brought, project(&b, "Hublot", ""), 3);
    assert_eq!(b.pass(lb), Active);
    assert_eq!(b.notes(), ["Cygne/Budget", "Cygne/Devis/Lot 1", "Hublot/Budget"]);
}

/// The two others did not hear of each other yet: it is left to the one that will go on.
#[test]
fn a_third_computer_leaves_the_folder_to_the_one_that_has_it_for_longer() {
    for (day_a, day_b) in [(1, 2), (2, 1)] {
        let (a, b, [there, here]) = two();
        let (c, vault) = (Computer::joining(3), Vault::new());
        sync(&a, &c);
        a.pass(a.links(&vault, there, day_a));
        b.pass(b.links(&vault, here, day_b));
        for one in [&a, &b] {
            one.settles();
            sync(one, &c);
        }
        let lc = c.links(&vault, c.same(&a, Kind::Project, there), 3);
        assert_eq!(c.pass(lc), PausedElsewhere);
        let first = if day_a < day_b { &a } else { &b };
        assert_eq!(of_link(&c, lc, "left_to ->> 'device'"), first.id.to_string());
    }
}

/// Two of them took it from this one while it was off: the last one has it, whichever is read first.
#[test]
fn the_last_one_that_took_the_folder_has_it() {
    let (a, b, [there, _]) = two();
    let c = Computer::joining(3);
    sync(&a, &c);
    for (day_b, day_c) in [(3, 4), (4, 3)] {
        let vault = Vault::new();
        let la = a.links(&vault, there, 1);
        assert_eq!(a.pass(la), Active);
        for (one, day) in [(&b, day_b), (&c, day_c)] {
            let word = json!({ "of": a.uid(Kind::Project, there), "since": on(day), "from": [a.id.to_string()] });
            vault.puts(&format!(".khairan/{}.json", one.id), &word.to_string());
        }
        assert_eq!(a.pass(la), PausedElsewhere);
        let last = if day_b > day_c { &b } else { &c };
        assert_eq!(of_link(&a, la, "left_to ->> 'device'"), last.id.to_string());
        a.core.unlink_memo_folder(la).unwrap();
    }
}

/// Of a folder that is taken back, what the one that had it said of a third device does not count more than what the user
/// said here: that one keeps the same notes in another folder. What the user says of the third device itself does.
#[test]
fn another_folder_is_not_taken_with_the_one_that_is() {
    let (a, b, _vault, [_, lb]) = shared();
    let third = json!(["00000003"]).to_string();
    run(&b, "UPDATE sync_devices SET mirrors=json_set(mirrors, '$[0].from', json(?2)) WHERE id=?1", &[&a.id.to_string(), &third]);
    run(&b, "UPDATE memo_sync_links SET apart_from=?1", &[&third]);
    b.sync_keep_folder(lb, false).unwrap();
    let taken = json!([a.id.to_string()]).to_string();
    assert_eq!((of_link(&b, lb, "took_from"), of_link(&b, lb, "apart_from")), (taken, third));
}

/// Theirs are two folders: whom the other device took its own from says nothing of this one.
#[test]
fn a_folder_said_to_be_another_one_is_beside_that_of_the_device_that_was_named() {
    let (a, b, _vault, [_, lb]) = shared();
    let third = json!(["00000003"]).to_string();
    run(&b, "UPDATE sync_devices SET mirrors=json_set(mirrors, '$[0].from', json(?2)) WHERE id=?1", &[&a.id.to_string(), &third]);
    b.sync_keep_folder(lb, true).unwrap();
    let beside = json!([a.id.to_string()]).to_string();
    assert_eq!((of_link(&b, lb, "took_from"), of_link(&b, lb, "apart_from")), ("[]".into(), beside));
}

/// One says it took it from the other, which says theirs are two folders: the last word of the user is what counts, whichever
/// computer it was said on.
#[test]
fn a_folder_taken_then_said_to_be_another_one_is_kept_by_both() {
    let (a, b, _vault, [la, lb]) = taken();
    assert_eq!((a.pass(la), b.pass(lb)), (PausedElsewhere, Active));
    a.sync_keep_folder(la, false).unwrap();
    assert_eq!(a.pass(la), Active);
    a.settles();
    hear(&a, &b);
    assert_eq!(b.pass(lb), PausedElsewhere);
    b.sync_keep_folder(lb, true).unwrap();
    let both = [of_link(&b, lb, "took_from"), of_link(&b, lb, "apart_from")];
    assert_eq!(both, ["[]".to_string(), json!([a.id.to_string()]).to_string()]);
    b.settles();
    hear(&a, &b);
    a.settles();
    assert_eq!((a.shows(la).0, b.pass(lb)), (Active, Active));
}

/// The user took the second computer out of the group.
#[test]
fn a_computer_that_left_the_group_has_no_say_in_the_folder() {
    let (a, b, _vault, [la, _]) = taken();
    assert!(a.sync_remove_device(b.id).unwrap());
    assert_eq!((a.pass(la), a.shows(la)), (Active, (Active, None)));
    let (a, b, _vault, [la, _]) = taken();
    assert_eq!((a.pass(la), a.shows(la).1), (PausedElsewhere, Some("Ordinateur 2".into())));
    assert!(a.sync_remove_device(b.id).unwrap());
    assert_eq!(a.shows(la), (PausedElsewhere, None));
}

/// The group heard that the second one had left the folder, not yet that it took it back.
#[test]
fn who_keeps_the_folder_is_read_in_it_before_the_group_hears() {
    let (a, b, _vault, [la, lb]) = shared();
    hear(&a, &b);
    assert_eq!(heard(&a, &b), []);
    b.core.resume_memo_sync(lb, None, false).unwrap();
    // Longer after than this test takes.
    run(&b, "UPDATE memo_sync_links SET kept_since=?1", &[&utc_in(5)]);
    assert_eq!(b.pass(lb), Active);
    assert_eq!((a.pass(la), a.shows(la)), (PausedElsewhere, (PausedElsewhere, Some("Ordinateur 2".into()))));
    // Nor does it name one that is of the group no more.
    assert!(a.sync_remove_device(b.id).unwrap());
    assert_eq!(a.shows(la), (PausedElsewhere, None));
}

/// What is left there says who has it, and not what it wrote.
#[test]
fn neither_a_copy_nor_its_note_is_named_in_the_folder() {
    let vault = Vault::new();
    let (_a, b, _, [_, lb]) = with_an_image(&vault);
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(b.pass(lb), Active);
    b.settles();
    assert!(b.says().contains("plan.png"));
    let word = std::fs::read_to_string(vault.root.join(".khairan").join(format!("{}.json", b.id))).unwrap();
    assert!(word.contains("since") && !word.contains("plan.png") && !word.contains("wrote"), "{word}");
}

/// Neither its name nor that of its image: whether this device wrote it there, or the one that had the folder before.
#[test]
fn the_copies_of_a_confidential_note_are_not_told() {
    let vault = Vault::new();
    let (a, b, _, [_, lb]) = with_an_image(&vault);
    b.sync_keep_folder(lb, false).unwrap();
    for c in [&a, &b] {
        let budget = c.note("Budget");
        let names = [c.uid(Kind::Note, budget), "plan.png".to_string()];
        let told = |c: &Computer| names.iter().map(|name| c.says().contains(name)).collect::<Vec<_>>();
        c.settles();
        assert_eq!(told(c), [true, true]);
        lock(c, budget, true);
        c.settles();
        assert_eq!(told(c), [false, false]);
        assert_eq!(said(c).len(), 1, "the folder is kept still");
    }
}

/// Its note did not come yet: whoever takes the folder next is to know that the user did not put that file there.
#[test]
fn the_copy_of_a_note_that_is_not_here_is_told_again() {
    let (a, b, _vault, [_, lb]) = shared();
    let copy = json!([{ "of": FAR, "at": "attachments/coupe.png", "is": "0".repeat(64) }]);
    let said = "UPDATE sync_devices SET mirrors=json_set(mirrors, '$[0].wrote', json(?2)) WHERE id=?1";
    run(&b, said, &[&a.id.to_string(), &copy.to_string()]);
    b.sync_keep_folder(lb, false).unwrap();
    assert!(b.says().contains(FAR));
}

/// Taken again before its first pass ended: what the others had written there is still to be settled.
#[test]
fn the_copies_of_the_others_are_known_until_the_first_pass_ends() {
    let vault = Vault::new();
    let (a, b, _, [_, lb]) = with_an_image(&vault);
    b.sync_keep_folder(lb, false).unwrap();
    let there = b.sync_copies_there(lb).unwrap();
    assert_eq!(there.iter().map(|w| w.at.as_str()).collect::<Vec<_>>(), ["attachments/plan.png"]);
    run(&b, "UPDATE sync_devices SET mirrors=json_remove(mirrors, '$[0].wrote') WHERE id=?1", &[&a.id.to_string()]);
    b.sync_keep_folder(lb, false).unwrap();
    assert_eq!(b.sync_copies_there(lb).unwrap(), there);
    assert_eq!(b.pass(lb), Active);
    assert_eq!(b.sync_copies_there(lb).unwrap(), []);
}

/// What the others would refuse is not told: they would refuse the rest with it.
#[test]
fn no_more_is_told_than_the_others_take() {
    // A name.
    let vault = Vault::new();
    let (a, b, _, _) = with_an_image(&vault);
    for (n, name) in [(100, "y".repeat(1_000)), (200, "z".repeat(1_001))] {
        let row = "INSERT INTO memo_sync_attachments \
                   SELECT link_id, memo_id, file_id + ?1, ?2, sha256, size, mtime_ns, written, made, error, secret \
                   FROM memo_sync_attachments LIMIT 1";
        run(&a, row, &[&n, &name]);
    }
    a.settles();
    assert_eq!(said(&a)[0].wrote.iter().map(|w| w.at.len()).collect::<Vec<_>>(), ["attachments/plan.png".len(), 1_000]);
    sync(&a, &b);
    assert_eq!(heard(&b, &a), said(&a));

    // The copies of all the folders together.
    let (a, b, [there, _]) = two();
    let vaults = [Vault::new(), Vault::new()];
    let copy = |n: i32| Written { of: FAR.into(), at: format!("attachments/{n:04}.png"), is: "0".repeat(64) };
    let copies = serde_json::to_string(&(0..3_000).map(copy).collect::<Vec<_>>()).unwrap();
    for (vault, project) in vaults.iter().zip([there, project(&a, "Hublot", "")]) {
        let link = a.links(vault, project, 1);
        a.pass(link);
        run(&a, "UPDATE memo_sync_links SET copies_there=?2 WHERE id=?1", &[&link, &copies]);
    }
    a.settles();
    assert_eq!(said(&a).iter().map(|m| m.wrote.len()).collect::<Vec<_>>(), [3_000, 2_000]);
    sync(&a, &b);
    assert_eq!(heard(&b, &a), said(&a));

    // The devices that had the folder, from hand to hand: the last ones.
    let (a, b, _vault, [_, lb]) = shared();
    let before = json!((1..=100).map(|n| format!("{n:08x}")).collect::<Vec<_>>()).to_string();
    let said_from = "UPDATE sync_devices SET mirrors=json_set(mirrors, '$[0].from', json(?2)) WHERE id=?1";
    run(&b, said_from, &[&a.id.to_string(), &before]);
    b.sync_keep_folder(lb, false).unwrap();
    let from = said(&b).remove(0).from;
    assert_eq!((from.len(), from[0].as_str(), from[99].as_str()), (100, "00000002", a.id.to_string().as_str()));
    sync(&a, &b);
    assert_eq!(heard(&a, &b), said(&b));
}

/// The user has the last word on it, once the project is public again.
#[test]
fn a_folder_on_hold_since_its_project_was_confidential_stays_on_hold() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 2), b.links(&vault, here, 1));
    a.pass(la);
    b.pass(lb);
    lock_project(&a, there, true);
    assert_eq!(a.pass(la), PausedConfidential);
    lock_project(&a, there, false);
    a.settles();
    assert_eq!(a.says(), "[]");
    hear(&a, &b);
    a.settles();
    assert_eq!((a.shows(la), a.says()), ((PausedConfidential, None), "[]".into()), "though the other one has it for longer");
}

/// Two projects, two folders.
#[test]
fn a_folder_of_other_notes_is_beside_nobody_s() {
    let (a, b, [there, _]) = two();
    let (vault, own) = (Vault::new(), Vault::new());
    a.pass(a.links(&vault, there, 1));
    hear(&a, &b);
    let lb = b.links(&own, project(&b, "Hublot", ""), 2);
    assert_eq!(b.pass(lb), Active);
    b.settles();
    assert_eq!(of_link(&b, lb, "coalesce(kept_since, 'never') || took_from || apart_from"), "never[][]");
    assert_eq!(said(&b)[0].since, on(2));
}

/// The first computer keeps a folder of notes, the second one another within it, that holds nothing yet.
#[test]
fn a_folder_within_another_stays_of_what_it_was_linked_to() {
    let (a, b, [there, _]) = two();
    let devis = a.create_memo_folder("Devis", None, Some(there)).unwrap();
    let lots = a.create_memo_folder("Lots", Some(devis), Some(there)).unwrap();
    sync(&a, &b);
    let (vault, within) = (Vault::new(), Vault::new());
    a.pass(a.links_to(&vault, (None, Some(devis)), 1));
    let lb = b.links_to(&within, (None, Some(b.same(&a, Kind::Folder, lots))), 2);
    b.pass(lb);
    hear(&a, &b);
    assert_eq!((b.pass(lb), root(&b, lb)), (PausedElsewhere, "Lots".into()));
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!((b.pass(lb), root(&b, lb)), (Active, "Lots".into()));
}

/// The first computer keeps a part of what it kept: it is the one that has the folder still.
#[test]
fn who_keeps_a_part_of_it_keeps_the_folder() {
    let (a, b, _vault, [la, lb]) = shared();
    let there = id_of_project(&a, "Cygne");
    let devis = a.create_memo_folder("Devis", None, Some(there)).unwrap();
    a.core.unlink_memo_folder(la).unwrap();
    let (part, other) = (Vault::new(), Vault::new());
    a.pass(a.links(&other, project(&a, "Hublot", ""), 3));
    hear(&a, &b);
    assert_eq!(b.shows(lb), (PausedElsewhere, None), "that one is of something else");
    a.pass(a.links_to(&part, (None, Some(devis)), 3));
    hear(&a, &b);
    assert_eq!(b.shows(lb), (PausedElsewhere, Some("Ordinateur 1".into())));
}

/// Files that say whose they are, in a folder that the user says is another one: it is of the project it was linked to, and its
/// first pass does not ask again.
#[test]
fn another_folder_is_of_what_it_was_linked_to() {
    let (a, b, [there, _]) = two();
    let c = Computer::joining(3);
    sync(&a, &c);
    let (vault, beside, brought) = (Vault::new(), Vault::new(), Vault::new());
    a.pass(a.links(&vault, there, 1));
    hear(&a, &c);
    // The third one keeps the same project, in a folder of its own.
    assert_eq!(c.pass(c.links(&beside, c.same(&a, Kind::Project, there), 2)), Active);
    for one in [&a, &c, &a] {
        hear(one, &b);
    }
    brought.puts("Budget.md", &vault.holds()["Budget.md"].0);
    let lb = b.links(&brought, project(&b, "Hublot", ""), 3);
    assert_eq!((b.pass(lb), root(&b, lb)), (PausedElsewhere, "Hublot".into()));
    // Met again, it does not follow notes it never held.
    run(&b, "UPDATE sync_state SET mode='joining'", &[]);
    b.sync_meet_folders("fr", &mut |_| ()).unwrap();
    run(&b, "UPDATE sync_state SET mode=''", &[]);
    assert_eq!(root(&b, lb), "Hublot");
    b.core.resume_memo_sync(lb, None, true).unwrap();
    assert_eq!((b.pass(lb), root(&b, lb)), (Active, "Hublot".into()));
    assert_eq!(b.notes(), ["Cygne/Budget", "Hublot/Budget"]);
    let apart: Vec<String> = serde_json::from_str(&of_link(&b, lb, "apart_from")).unwrap();
    assert!(apart.len() == 2 && [&a, &c].iter().all(|one| apart.contains(&one.id.to_string())), "{apart:?}");
}

/// What the first computer keeps in the folder is linked to another one here: it cannot be of the two.
#[test]
fn a_folder_does_not_follow_its_notes_to_what_another_one_has() {
    for (apart, leaves) in [(false, false), (true, false), (false, true), (true, true)] {
        let (vault, own) = (Vault::new(), Vault::new());
        let (a, b, [_, lb]) = by_a_folder(&vault, "Cygne", "Hublot");
        own.puts("Lectures.md", "Deux livres.\n");
        let mut lc = 0;
        before_it_joins(&b, || {
            lc = b.links(&own, project(&b, "Cygne", ""), 1);
            assert_eq!(b.pass(lc), Active);
        });
        sync(&a, &b);
        assert_eq!([b.shows(lb).0, b.shows(lc).0], [PausedElsewhere, Active]);
        assert_eq!([root(&b, lb), root(&b, lc)], ["Hublot", "Cygne"]);
        if leaves {
            b.stop_device_sync().unwrap();
        }
        let refused = b.core.resume_memo_sync(lb, None, apart).unwrap_err().to_string();
        assert_eq!(refused, "ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un");
        assert_eq!((b.shows(lb).0, root(&b, lb)), (PausedElsewhere, "Hublot".into()));
        // The user does what is said.
        b.core.unlink_memo_folder(lc).unwrap();
        b.core.resume_memo_sync(lb, None, apart).unwrap();
        assert_eq!((b.pass(lb), root(&b, lb)), (Active, "Cygne".into()), "apart: {apart}, left the group: {leaves}");
    }
}

/// The user moved notes on each side before the two knew each other: only what the group does not know joins those of the folder.
#[test]
fn what_the_group_does_not_know_joins_the_notes_of_the_folder() {
    let vault = Vault::new();
    let (a, b, [_, lb]) = by_a_folder(&vault, "Cygne", "Hublot");
    a.core.move_memo(a.note("Budget"), None, Some(project(&a, "Verger", ""))).unwrap();
    let hublot = id_of_project(&b, "Hublot");
    let [plan, old, survey] = ["Plan", "Ancien", "Relevé"].map(|title| note_in(&b, title, "Une ligne.", Some(hublot), None));
    before_it_joins(&b, || {
        assert_eq!(b.pass(lb), Active);
        b.core.move_memo(survey, None, Some(project(&b, "Potager", ""))).unwrap();
        ignore(b.trash_memo(old).unwrap());
    });
    let of = |id: i64, what: &str| column(&b, &format!("SELECT {what} FROM memos WHERE id = {id}")).remove(0);
    run(&b, "UPDATE memos SET updated_at='2026-12-03T08:00:00Z' WHERE id=?1", &[&plan]);
    b.told();
    sync(&a, &b);
    assert_eq!(b.notes(), ["Cygne/Devis/Lot 1", "Cygne/Plan", "Potager/Relevé", "Verger/Budget"]);
    assert_eq!(of(old, "project_id"), hublot.to_string(), "in the trash, it is where it was");
    assert_eq!(of(plan, "updated_at"), "2026-12-03T08:00:00Z", "nobody wrote it");
    assert!(b.told().iter().any(|out| out.notes.contains(&plan) && out.folders), "the screens are told");
    // All of them left: the folder is of what the first computer keeps, whatever is in the trash.
    assert_eq!((b.shows(lb).0, root(&b, lb)), (PausedElsewhere, "Cygne".into()));
}

/// What the second computer wrote stays where it is, and the folder with it.
#[test]
fn nothing_joins_a_project_that_is_archived_or_confidential() {
    for how in ["archived", "confidential here", "confidential there"] {
        let vault = Vault::new();
        let (a, b, [_, lb]) = by_a_folder(&vault, "Cygne", "Hublot");
        let there = id_of_project(&a, "Cygne");
        note_in(&b, "Plan", "Une ligne.", Some(id_of_project(&b, "Hublot")), None);
        before_it_joins(&b, || assert_eq!(b.pass(lb), Active));
        capture(&a);
        if how == "archived" {
            a.set_project_archived(there, true).unwrap();
        } else if how == "confidential there" {
            lock_project(&a, there, true);
        } else {
            // The very same project, since the group that both were in before.
            let here = project(&b, "Cygne", "");
            run(&b, "INSERT INTO project_shares (project_id, share_id) VALUES (?1, ?2)", &[&here, &a.uid(Kind::Project, there)]);
            lock_project(&b, here, true);
        }
        sync(&a, &b);
        // Nobody else keeps the folder of a project that is confidential there.
        let state = if how == "confidential there" { Active } else { PausedElsewhere };
        assert_eq!((b.shows(lb).0, root(&b, lb)), (state, "Hublot".into()), "{how}");
        assert!(b.notes().contains(&"Hublot/Plan".to_string()), "{how}: {:?}", b.notes());
        assert!(!is_secret(&b, b.note("Plan")), "{how}");
        if state == Active {
            assert_eq!((b.pass(lb), vault.files()), (Active, vec!["Plan.md".to_string()]), "the others are confidential");
        }
    }
}

/// When the group is met: a folder on hold stays on hold, one that never passed waits for its first pass, and one that the user
/// had this computer take, in a group it left since, is its own.
#[test]
fn which_folders_are_settled_when_the_group_is_met() {
    let vault = Vault::new();
    let (a, b, [_, lb]) = by_a_folder(&vault, "Cygne", "Hublot");
    run(&b, "UPDATE memo_sync_links SET state='paused_confidential'", &[]);
    sync(&a, &b);
    assert_eq!(b.shows(lb).0, PausedConfidential);

    let vault = Vault::new();
    let (a, b, [_, lb]) = by_a_folder(&vault, "Cygne", "Cygne");
    run(&b, "DELETE FROM memo_sync_files", &[]);
    run(&b, "UPDATE memo_sync_links SET last_sync_at=NULL, state='syncing', created_at=?1", &[&on(3)]);
    sync(&a, &b);
    assert_eq!((b.shows(lb).0, of_link(&b, lb, "apart_from").as_str()), (Syncing, "[]"));
    assert_eq!(b.pass(lb), PausedElsewhere);

    let vault = Vault::new();
    let (a, b, [la, lb]) = by_a_folder(&vault, "Cygne", "Cygne");
    run(&b, "UPDATE memo_sync_links SET took_from=?1, kept_since=?2", &[&json!([a.id.to_string()]).to_string(), &on(5)]);
    sync(&a, &b);
    assert_eq!(b.shows(lb).0, Active);
    hear(&a, &b);
    assert_eq!((a.pass(la), b.pass(lb)), (PausedElsewhere, Active));
}
