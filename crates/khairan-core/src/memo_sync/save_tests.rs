#![cfg(test)]
//! A save's pass (`Scope::Notes`, #1386): what it looks at on disk, and when it gives way to the
//! pass that looks at the whole folder. Made-up notes of the project « Cygne ».

use super::disk::probe;
use super::plan::Scope;
use super::run::PassReport;
use crate::Db;
use crate::core::{Core, MemoInput};
use crate::model::*;
use std::path::PathBuf;

struct Vault {
    core: Core,
    project: i64,
    link: i64,
    budget: i64,
    recette: i64,
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn png() -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n".as_slice(), &[1; 40]].concat()
}

/// Project « Cygne » with the notes « Budget » and « Recette », and the files of `others` (written by
/// another tool, imported), linked to a vault and synced.
fn vault_with(others: &[&str]) -> Vault {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let project = core.create_project("Cygne").unwrap().project.id;
    let note = |title: &str| {
        let input =
            MemoInput { title: Some(title.into()), body: Some("Texte.\n".into()), project_id: Some(Some(project)), ..Default::default() };
        core.create_memo(input).unwrap().id
    };
    let (budget, recette) = (note("Budget"), note("Recette"));
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&root).unwrap();
    let link = core.db().insert_sync_link(&root.to_string_lossy(), Some(project), None).unwrap();
    let v = Vault { core, project, link, budget, recette, _dir: dir, root };
    for rel in others {
        v.put(rel, "Autre.\n");
    }
    v.full();
    v
}

fn vault() -> Vault {
    vault_with(&[])
}

impl Vault {
    fn full(&self) -> PassReport {
        self.core.reconcile_link(self.link, &Scope::All).unwrap()
    }

    /// The pass a save of the note `id` makes, and how many times it walked the whole folder.
    fn save_pass(&self, id: i64) -> (PassReport, usize) {
        let walks = probe::walks(&self.root);
        let report = self.core.reconcile_link(self.link, &Scope::Notes(vec![id])).unwrap();
        (report, probe::walks(&self.root) - walks)
    }

    fn write(&self, id: i64, body: &str) {
        self.core.update_memo(id, MemoInput { body: Some(body.into()), ..Default::default() }).unwrap();
    }

    fn title(&self, id: i64, title: &str) {
        self.core.update_memo(id, MemoInput { title: Some(title.into()), ..Default::default() }).unwrap();
    }

    fn put(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn files(&self) -> Vec<String> {
        let mut out: Vec<String> = super::disk::walk(&self.root).stats.into_iter().map(|s| s.rel_path).collect();
        out.sort();
        out
    }

    /// An edit on disk, its front matter kept.
    fn edit(&self, rel: &str, body: &str) {
        let text = self.read(rel);
        let end = text[4..].find("\n---\n").unwrap() + 4 + 5;
        std::thread::sleep(std::time::Duration::from_millis(20));
        self.put(rel, &format!("{}{body}", &text[..end]));
    }

    fn link_row(&self) -> crate::db::memo_sync::LinkRow {
        self.core.db().sync_link(self.link).unwrap().unwrap()
    }
}

#[test]
fn a_save_looks_at_no_more_files_when_the_folder_holds_more() {
    let cost = |others: usize| {
        let names: Vec<String> = (0..others).map(|n| format!("Archives/Point {n}.md")).collect();
        let v = vault_with(&names.iter().map(String::as_str).collect::<Vec<_>>());
        v.write(v.budget, "Trois postes.\n");
        let before = (probe::looked(&v.root), probe::reads(&v.root));
        let (report, walks) = v.save_pass(v.budget);
        assert_eq!((report.wrote, walks), (1, 0), "{others} other files");
        assert!(v.read("Budget.md").ends_with("Trois postes.\n"));
        (probe::looked(&v.root) - before.0, probe::reads(&v.root) - before.1)
    };
    assert_eq!(cost(3), cost(60));
}

#[test]
fn a_new_note_a_new_title_and_a_new_folder_are_written_without_a_walk() {
    let v = vault();
    let input = MemoInput { title: Some("Idées".into()), project_id: Some(Some(v.project)), ..Default::default() };
    let ideas = v.core.create_memo(input).unwrap().id;
    assert_eq!(v.save_pass(ideas).1, 0);
    // Names that other files have, in another case too: never taken.
    v.put("budget q3.md", "À part.\n");
    v.title(v.budget, "Budget Q3");
    assert_eq!(v.save_pass(v.budget).1, 0);
    assert_eq!(v.files(), ["Budget Q3 (2).md", "Idées.md", "Recette.md", "budget q3.md"]);
    let lectures = v.core.create_memo_folder("Lectures", None, Some(v.project)).unwrap().id;
    v.core.move_memo(ideas, Some(lectures), None).unwrap();
    assert_eq!(v.save_pass(ideas).1, 0);
    assert_eq!(v.files(), ["Budget Q3 (2).md", "Lectures/Idées.md", "Recette.md", "budget q3.md"]);
    assert_eq!(v.read("budget q3.md"), "À part.\n");
    let after = v.full();
    assert_eq!((after.imported, after.trashed, after.applied), (1, 0, 0), "only the file put there by hand is news");
}

#[test]
fn a_new_title_never_takes_the_name_of_a_file_that_just_left() {
    let v = vault();
    std::fs::remove_file(v.root.join("Recette.md")).unwrap();
    v.title(v.budget, "Recette");
    assert_eq!(v.save_pass(v.budget).1, 0);
    assert_eq!(v.files(), ["Recette (2).md"]);
}

#[test]
fn a_file_edited_on_disk_is_seen_by_the_whole_pass() {
    let v = vault();
    v.edit("Budget.md", "Écrit dans l'éditeur.\n");
    v.write(v.budget, "Écrit dans Khairan.\n");
    let (report, walks) = v.save_pass(v.budget);
    assert_eq!((report.conflicts.len(), walks), (1, 1));
    assert!(v.read("Budget.md").ends_with("Écrit dans Khairan.\n"));
}

#[test]
fn a_file_gone_renamed_or_renamed_in_case_is_seen_by_the_whole_pass() {
    for to in [None, Some("Budget T4.md"), Some("budget.md")] {
        let v = vault();
        match to {
            Some(to) => std::fs::rename(v.root.join("Budget.md"), v.root.join(to)).unwrap(),
            None => std::fs::remove_file(v.root.join("Budget.md")).unwrap(),
        }
        v.write(v.budget, "Écrit dans Khairan.\n");
        let (report, walks) = v.save_pass(v.budget);
        assert_eq!(walks, 1, "{to:?}");
        if to != Some("budget.md") {
            assert!(!v.root.join("Budget.md").exists(), "{to:?}: not written beside itself");
        }
        assert!(report.needs_full, "{to:?}");
    }
}

#[test]
fn a_folder_renamed_in_case_on_disk_is_seen_by_the_whole_pass() {
    let v = vault_with(&["Lectures/Plan.md"]);
    let plan = v.core.list_memo_summaries(&Default::default()).unwrap().memos.into_iter().find(|m| m.title == "Plan").unwrap().id;
    std::fs::rename(v.root.join("Lectures"), v.root.join("lectures")).unwrap();
    v.write(plan, "Écrit dans Khairan.\n");
    assert_eq!(v.save_pass(plan).1, 1);
}

#[test]
fn the_pass_after_an_error_is_a_whole_one() {
    let v = vault();
    v.put("Trop.md", &"x".repeat(3 << 20));
    v.full();
    assert!(!v.link_row().file_errors.is_empty());
    v.write(v.budget, "Une retouche.\n");
    assert_eq!(v.save_pass(v.budget).1, 1);
    std::fs::remove_file(v.root.join("Trop.md")).unwrap();
    v.full();
    // A pass that failed outright left no word in the link.
    v.core.inner.memo_sync.pass_failed(v.link);
    v.write(v.budget, "Encore une.\n");
    assert_eq!(v.save_pass(v.budget).1, 1);
    v.write(v.budget, "Et une autre.\n");
    assert_eq!(v.save_pass(v.budget).1, 0);
}

#[test]
fn a_first_pass_a_missing_folder_and_a_shared_folder_being_taken_are_whole_passes() {
    let v = vault();
    let other = v.root.with_file_name("Ailleurs");
    std::fs::rename(&v.root, &other).unwrap();
    v.write(v.budget, "Une retouche.\n");
    assert_eq!(v.save_pass(v.budget).0.state, MemoSyncState::Missing);
    std::fs::rename(&other, &v.root).unwrap();
    v.write(v.budget, "Encore une.\n");
    assert_eq!(v.save_pass(v.budget).1, 1);
    v.core.db().set_sync_link_state(v.link, MemoSyncState::Syncing, 0, None, &[]).unwrap();
    v.write(v.budget, "Et une autre.\n");
    assert!(v.save_pass(v.budget).1 >= 1);
    // Unlinked and linked again: the first pass of a link.
    v.core.unlink_memo_folder(v.link).unwrap();
    let link = v.core.db().insert_sync_link(&v.root.to_string_lossy(), Some(v.project), None).unwrap();
    let walks = probe::walks(&v.root);
    v.core.reconcile_link(link, &Scope::Notes(vec![v.budget])).unwrap();
    assert_eq!(probe::walks(&v.root) - walks, 1);
}

#[test]
fn a_new_note_is_not_written_into_an_empty_mount_point() {
    let v = vault();
    for rel in v.files() {
        std::fs::remove_file(v.root.join(rel)).unwrap();
    }
    let input = MemoInput { title: Some("Idées".into()), project_id: Some(Some(v.project)), ..Default::default() };
    let ideas = v.core.create_memo(input).unwrap().id;
    let (report, walks) = v.save_pass(ideas);
    assert_eq!((report.state, walks), (MemoSyncState::Missing, 1));
    assert!(v.files().is_empty());
}

#[test]
fn a_note_trashed_confidential_or_moved_out_is_a_whole_pass() {
    let v = vault();
    v.core.delete_memo(v.budget).unwrap();
    assert_eq!(v.save_pass(v.budget).1, 1);
    v.core.update_memo(v.recette, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    assert_eq!(v.save_pass(v.recette).1, 1);
    let v = vault();
    let other = v.core.create_project("Héron").unwrap().project.id;
    v.core.move_memo(v.budget, None, Some(other)).unwrap();
    assert_eq!(v.save_pass(v.budget).1, 1);
    assert_eq!(v.files(), ["Recette.md"]);
}

#[test]
fn an_embed_or_an_attachment_still_to_be_taken_is_a_whole_pass() {
    let v = vault();
    std::fs::write(v.root.join("plan.png"), png()).unwrap();
    // Found by its name alone: anywhere in the folder.
    v.write(v.budget, "![[plan.png]]\n");
    let (report, walks) = v.save_pass(v.budget);
    assert_eq!((report.attached, walks >= 1), (1, true));
    // Taken: its own file is all that is looked at.
    v.write(v.budget, "Le plan : ![[plan.png]]\n");
    assert_eq!(v.save_pass(v.budget).1, 0);
    // The image changed on disk.
    std::fs::write(v.root.join("plan.png"), [png(), vec![2]].concat()).unwrap();
    v.write(v.budget, "![[plan.png]]\n");
    assert_eq!(v.save_pass(v.budget).1, 1);
    // A note with an image changes folder: what its embeds mean is looked for again.
    let lectures = v.core.create_memo_folder("Lectures", None, Some(v.project)).unwrap().id;
    v.core.move_memo(v.budget, Some(lectures), None).unwrap();
    assert!(v.save_pass(v.budget).1 >= 1);

    // An attachment added in Khairan gets its copy, then costs nothing.
    let shot = v.root.with_file_name("image.png");
    std::fs::write(&shot, [png(), vec![3]].concat()).unwrap();
    let file = v.core.add_memo_file_path(v.recette, shot.to_str().unwrap()).unwrap().id;
    v.write(v.recette, &format!("![](steno:file/{file})\n"));
    assert_eq!(v.save_pass(v.recette).1, 1);
    v.write(v.recette, &format!("Voir ![](steno:file/{file})\n"));
    assert_eq!(v.save_pass(v.recette).1, 0);
    assert!(v.read("Recette.md").contains("attachments/image.png"), "{}", v.read("Recette.md"));
    std::fs::remove_file(v.root.join("attachments/image.png")).unwrap();
    v.write(v.recette, &format!("![](steno:file/{file})\n"));
    assert_eq!(v.save_pass(v.recette).1, 1);
}

#[test]
fn the_next_poll_sees_what_changed_between_two_saves() {
    let v = vault();
    let clock = || (tokio::time::Instant::now(), super::poll::wall_ns());
    super::poll::poll_links(&v.core, &clock);
    v.write(v.budget, "Une retouche.\n");
    assert_eq!(v.save_pass(v.budget).1, 0);
    v.edit("Recette.md", "Écrit dans l'éditeur.\n");
    // Old enough to have settled.
    let f = std::fs::File::options().write(true).open(v.root.join("Recette.md")).unwrap();
    f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60)).unwrap();
    v.write(v.budget, "Encore une.\n");
    assert_eq!(v.save_pass(v.budget).1, 0);
    assert_eq!(super::poll::poll_links(&v.core, &clock).1, 1);
    assert_eq!(v.core.memo(v.recette).unwrap().body, "Écrit dans l'éditeur.\n");
}
