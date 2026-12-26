//! What a computer leaves in a folder of Markdown files that it took from another one: that one reads it there when it comes
//! back, the files with it, before it hears anything from the group.

use super::mirrors_taking_tests::described;
use super::mirrors_tests::*;
use super::testing::*;
use crate::db::memos::MemoChange;
use crate::model::MemoSyncState::{Active, PausedElsewhere};

/// Two computers that share a folder: the second one just took it from the first, that did not hear of it.
pub(super) fn taken() -> (Computer, Computer, Vault, [i64; 2]) {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let links = [a.links(&vault, there, 1), b.links(&vault, here, 2)];
    a.pass(links[0]);
    b.pass(links[1]);
    hear(&a, &b);
    assert_eq!(b.pass(links[1]), PausedElsewhere);
    b.core.resume_memo_sync(links[1], None, false).unwrap();
    assert_eq!(b.pass(links[1]), Active);
    (a, b, vault, links)
}

/// The names of the files left there.
fn left(vault: &Vault) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(vault.root.join(".khairan")) else { return Vec::new() };
    let mut names: Vec<String> = dir.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn id_of(c: &Computer) -> String {
    column(c, "SELECT device FROM sync_state").remove(0)
}

fn retitle(c: &Computer, note: i64, title: &str) {
    c.update_memo(note, &MemoChange { title: Some(title), ..Default::default() }).unwrap();
}

#[test]
fn the_first_computer_reads_in_the_folder_that_another_one_has_it() {
    let (a, b, vault, [la, lb]) = taken();
    assert_eq!(left(&vault), [format!("{}.json", id_of(&b))]);
    // The user goes on at the second one.
    let here = b.note("Budget");
    retitle(&b, here, "Budget : 2026/2027");
    note_in(&b, "Plan", "Une ligne.", None, None);
    let project = b.with(|c| c.query_row("SELECT project_id FROM memos WHERE id=?1", [here], |r| r.get(0))).unwrap();
    note_in(&b, "Relevé", "Deux lignes.", project, None);
    assert_eq!(b.pass(lb), Active);

    let (files, notes) = (vault.holds(), described(&a));
    assert_eq!(a.pass(la), PausedElsewhere, "it did not hear of it");
    assert_eq!(a.says(), "[]");
    assert!(vault.holds() == files, "not one file is touched");
    assert_eq!(described(&a), notes, "nor a note");
    assert_eq!(a.shows(la), (PausedElsewhere, Some("Ordinateur 2".into())));
    assert_eq!(a.settles().elsewhere, [(la, Some("Ordinateur 2".into()))]);
    // Then it hears of it: nothing more.
    sync(&a, &b);
    assert_eq!(a.shows(la), (PausedElsewhere, Some("Ordinateur 2".into())));
    assert_eq!((a.pass(la), b.pass(lb)), (PausedElsewhere, Active));
    assert_eq!(a.shown(), b.shown());
    assert_eq!(a.notes(), ["Cygne/Budget : 2026/2027", "Cygne/Relevé", "Plan"]);
}

/// Whether the one that has the folder is still there or not, the user has the last word.
#[test]
fn what_is_left_in_the_folder_does_not_come_after_what_the_user_says() {
    let (a, b, vault, [la, lb]) = taken();
    assert_eq!(a.pass(la), PausedElsewhere);
    a.core.resume_memo_sync(la, None, false).unwrap();
    assert_eq!(a.pass(la), Active);
    assert_eq!(a.pass(la), Active);
    let mut both = [id_of(&a), id_of(&b)].map(|id| format!("{id}.json"));
    both.sort();
    assert_eq!(left(&vault), both, "nobody touches what another one left");
    assert_eq!((b.pass(lb), b.shows(lb)), (PausedElsewhere, (PausedElsewhere, Some("Ordinateur 1".into()))));
    sync(&a, &b);
    assert_eq!((a.pass(la), b.pass(lb)), (Active, PausedElsewhere));
}

/// The one that has the folder stops keeping it.
#[test]
fn a_folder_that_nobody_keeps_any_more_is_not_said_to_be_kept() {
    let (a, b, vault, [la, lb]) = taken();
    capture(&b);
    assert_eq!(a.pass(la), PausedElsewhere);
    let there = vault.root.join(".khairan").join(format!("{}.json", id_of(&b)));
    let text = std::fs::read(&there).unwrap();
    b.core.unlink_memo_folder(lb).unwrap();
    assert_eq!(left(&vault), <[String; 0]>::default());
    assert!(!vault.root.join(".khairan").exists());
    b.settles();
    assert_eq!(a.shows(la), (PausedElsewhere, Some("Ordinateur 2".into())), "it did not hear of it");
    sync(&a, &b);
    assert_eq!(a.shows(la), (PausedElsewhere, None));
    // The cloud drive did not take it away.
    std::fs::create_dir(vault.root.join(".khairan")).unwrap();
    std::fs::write(&there, text).unwrap();
    a.core.resume_memo_sync(la, None, false).unwrap();
    assert_eq!((a.pass(la), a.pass(la)), (Active, Active));
}

/// It is there for one computer only, the one the folder was taken from.
#[test]
fn nothing_is_left_in_a_folder_that_was_taken_from_nobody() {
    let (a, b, [there, here]) = two();
    let (vault, alone) = (Vault::new(), Vault::new());
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    hear(&a, &b);
    a.pass(la);
    b.pass(lb);
    assert_eq!(left(&vault), <[String; 0]>::default());
    // Nor by a computer that exchanges nothing.
    let core = Computer::alone();
    let project = core.create_project("Cygne").unwrap().project.id;
    let link = link_in(core.db(), &alone, (Some(project), None), 1);
    run(core.db(), "UPDATE memo_sync_links SET took_from='[\"0000000b\"]' WHERE id=?1", &[&link]);
    assert_eq!(core.reconcile_link(link, &crate::memo_sync::plan::Scope::All).unwrap().state, Active);
    assert!(!alone.root.join(".khairan").exists());
}

/// Whoever can write in the folder can write there.
#[test]
fn what_no_device_of_the_group_left_is_nothing() {
    let (a, b, vault, [la, _]) = taken();
    let (ours, theirs) = (id_of(&a), id_of(&b));
    let dir = vault.root.join(".khairan");
    let path = dir.join(format!("{theirs}.json"));
    let said: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(said["from"], serde_json::json!([ours]));
    let with = |key: &str, value: serde_json::Value| {
        let mut other = said.clone();
        other[key] = value;
        serde_json::to_vec(&other).unwrap()
    };
    let nothing = [
        ("not JSON", format!("{theirs}.json"), b"{\"of\":".to_vec()),
        ("not one", format!("{theirs}.json"), b"[]".to_vec()),
        ("no project", format!("{theirs}.json"), with("of", "Cygne".into())),
        ("no instant", format!("{theirs}.json"), with("since", "demain".into())),
        ("to come", format!("{theirs}.json"), with("since", "9999-12-01T00:00:00Z".into())),
        ("before", format!("{theirs}.json"), with("since", "2025-01-01T00:00:00Z".into())),
        ("not from here", format!("{theirs}.json"), with("from", serde_json::json!(["0000000c"]))),
        ("too long", format!("{theirs}.json"), [serde_json::to_vec(&said).unwrap(), vec![b' '; 200_000]].concat()),
        ("of no device", "0000000c.json".into(), serde_json::to_vec(&said).unwrap()),
        ("its own", format!("{ours}.json"), serde_json::to_vec(&said).unwrap()),
        ("no name", "lisez-moi.json".into(), serde_json::to_vec(&said).unwrap()),
    ];
    for (what, name, text) in nothing {
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
        assert_eq!(a.pass(la), Active, "{what}");
    }
    // What a later version says there besides does not hide it.
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(&path, with("later", serde_json::json!({ "x": 1 }))).unwrap();
    assert_eq!(a.pass(la), PausedElsewhere);
}

#[cfg(unix)]
#[test]
fn nothing_is_read_nor_written_through_a_symbolic_link() {
    use std::os::unix::fs::symlink;
    let (a, b, vault, [la, lb]) = taken();
    let outside = Vault::new();
    let (dir, name) = (vault.root.join(".khairan"), format!("{}.json", id_of(&b)));
    let text = std::fs::read(dir.join(&name)).unwrap();
    // The file, then the folder that holds it.
    outside.puts("claim.json", "");
    std::fs::write(outside.root.join("claim.json"), &text).unwrap();
    std::fs::remove_file(dir.join(&name)).unwrap();
    symlink(outside.root.join("claim.json"), dir.join(&name)).unwrap();
    assert_eq!(a.pass(la), Active);
    // The one that left it writes it again in its place, though what it says is the same.
    assert_eq!(b.pass(lb), Active);
    assert!(std::fs::symlink_metadata(dir.join(&name)).unwrap().is_file());
    assert_eq!((std::fs::read(dir.join(&name)).unwrap(), &std::fs::read(outside.root.join("claim.json")).unwrap()), (text.clone(), &text));
    outside.puts("notes.txt", "à garder");
    std::fs::remove_dir_all(&dir).unwrap();
    symlink(&outside.root, &dir).unwrap();
    let before = outside.files();
    assert_eq!(b.pass(lb), Active);
    assert_eq!(outside.files(), before);
}

/// The third one had the folder before the two others, and was off ever since.
#[test]
fn a_folder_taken_from_the_one_that_took_it_is_taken_from_both() {
    let (a, b, vault, [la, _]) = taken();
    let c = Computer::joining(3);
    sync(&b, &c);
    let project = column(&c, "SELECT id FROM projects WHERE name='Cygne'").remove(0).parse().unwrap();
    let lc = c.links(&vault, project, 20);
    assert_eq!(c.pass(lc), PausedElsewhere);
    sync(&b, &c);
    c.core.resume_memo_sync(lc, None, false).unwrap();
    assert_eq!(c.pass(lc), Active);
    let said: serde_json::Value = serde_json::from_str(&c.says()).unwrap();
    assert_eq!(said[0]["from"], serde_json::json!([id_of(&a), id_of(&b)]));
    // It hears of the third one alone.
    sync(&a, &c);
    assert_eq!((a.pass(la), a.shows(la)), (PausedElsewhere, (PausedElsewhere, Some("Ordinateur 3".into()))));
    sync(&a, &c);
    assert_eq!(c.pass(lc), Active);
}

/// Each time it looks at the whole folder: git may have taken it away, with a change that is undone.
#[test]
fn it_is_left_there_again_when_it_is_gone() {
    let (_, b, vault, [_, lb]) = taken();
    let dir = vault.root.join(".khairan");
    let before = left(&vault);
    let written = |dir: &std::path::Path| std::fs::metadata(dir.join(&before[0])).unwrap().modified().unwrap();
    let at = written(&dir);
    b.pass(lb);
    assert_eq!(written(&dir), at, "not written over and over");
    std::fs::remove_dir_all(&dir).unwrap();
    b.pass(lb);
    assert_eq!(left(&vault), before);
    // The computer was turned off while it wrote it.
    std::fs::remove_file(dir.join(&before[0])).unwrap();
    std::fs::write(dir.join(&before[0]).with_extension("tmp"), "{\"of\":").unwrap();
    assert_eq!(b.pass(lb), Active);
    assert_eq!(left(&vault), before);
}

/// An empty folder where a drive is mounted: what would be written there would keep the drive from coming back.
#[test]
fn nothing_is_left_in_a_folder_that_is_not_the_right_one() {
    let (a, b, vault, [la, lb]) = taken();
    assert_eq!(a.pass(la), PausedElsewhere);
    sync(&a, &b);
    a.core.resume_memo_sync(la, None, false).unwrap();
    assert_eq!(a.pass(la), Active);
    sync(&a, &b);
    assert_eq!(b.pass(lb), PausedElsewhere);
    std::fs::remove_dir_all(&vault.root).unwrap();
    std::fs::create_dir(&vault.root).unwrap();
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(b.pass(lb), crate::model::MemoSyncState::Missing);
    assert_eq!(std::fs::read_dir(&vault.root).unwrap().count(), 0);
}
