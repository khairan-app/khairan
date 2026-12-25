//! The notes a linked folder holds as Markdown files, when another device deletes them.

use super::testing::*;
use crate::core::Core;
use crate::db::Db;
use crate::device_sync::state::Kind;
use crate::memo_sync::plan::Scope;
use crate::model::MemoSyncState;
use std::path::PathBuf;

/// A group of two with the notes « Budget » and « Recette »: the second device keeps its project « Cygne »
/// in a folder of Markdown files.
struct Linked {
    a: Device,
    b: Device,
    core: Core,
    link: i64,
    root: PathBuf,
    /// « Budget » on each.
    here: i64,
    there: i64,
    _dir: tempfile::TempDir,
}

fn linked() -> Linked {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&root).unwrap();
    let cygne = core.db().insert_project("Cygne").unwrap();
    let link = core.db().insert_sync_link(&root.to_string_lossy(), Some(cygne), None).unwrap();
    let there = note_in(core.db(), "Budget", "Trois postes à revoir.", Some(cygne), None);
    note_in(core.db(), "Recette", "Une liste.", Some(cygne), None);
    let (a, b) = (Device::first(1), Device::of(core.db().clone(), 2, true));
    sync(&a, &b);
    let here = a.same(&b, Kind::Note, there);
    let l = Linked { a, b, core, link, root, here, there, _dir: dir };
    // A property of the user's own.
    l.pass(&Scope::All);
    l.change("---\n", "---\naliases: [finances]\n");
    l.pass(&Scope::All);
    assert_eq!(l.files(), ["Budget.md", "Recette.md"]);
    l
}

impl Linked {
    fn pass(&self, scope: &Scope) -> MemoSyncState {
        self.core.reconcile_link(self.link, scope).unwrap().state
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(&self.root).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// The file of « Budget ».
    fn text(&self) -> String {
        std::fs::read_to_string(self.root.join("Budget.md")).unwrap()
    }

    /// Changes it in another application.
    fn change(&self, from: &str, to: &str) {
        let text = self.text();
        assert!(text.contains(from), "{text}");
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(self.root.join("Budget.md"), text.replacen(from, to, 1)).unwrap();
    }

    fn titles(&self) -> [Vec<String>; 2] {
        sync(&self.a, &self.b);
        [titles(&self.a), titles(&self.b)]
    }
}

#[test]
fn a_note_deleted_elsewhere_goes_with_its_file() {
    for scope in [Scope::All, Scope::Notes(vec![1])] {
        let l = linked();
        assert_eq!(l.there, 1);
        let text = l.text();
        erase(&l.a, l.here);
        sync(&l.a, &l.b);
        // The folder that holds its file is still found, to be looked at.
        assert_eq!(l.core.db().sync_links_of_memos(&[l.there]).unwrap()[&l.there], [l.link]);
        assert_eq!((l.pass(&scope), l.files()), (MemoSyncState::Active, vec!["Recette.md".to_string()]));
        assert_eq!(l.titles(), [["Recette"], ["Recette"]]);
        // Put back in the folder by the user, it is a note again.
        std::fs::write(l.root.join("Budget.md"), text).unwrap();
        l.pass(&Scope::All);
        assert_eq!(l.titles(), [["Budget", "Recette"], ["Budget", "Recette"]]);
    }
}

#[test]
fn a_file_changed_since_brings_its_note_back() {
    let l = linked();
    erase(&l.a, l.here);
    l.change("Trois postes", "Quatre postes");
    sync(&l.a, &l.b);
    assert_eq!(titles(&l.b), ["Recette"]);
    l.pass(&Scope::Notes(vec![l.there]));
    assert_eq!(l.titles(), [["Budget", "Recette"], ["Budget", "Recette"]]);
    // Under its number: the links to it lead to it again.
    assert_eq!(text_of(&l.b, l.there).1.trim(), "Quatre postes à revoir.");
    assert_eq!(text_of(&l.a, l.here).1.trim(), "Quatre postes à revoir.");
    assert_eq!(l.files(), ["Budget.md", "Recette.md"]);
}

#[test]
fn a_note_that_comes_back_has_its_file_again() {
    let l = linked();
    let c = Device::joining(3);
    sync(&l.a, &c);
    let on_c = c.same(&l.a, Kind::Note, l.here);
    write(&c, on_c, "Quatre postes à revoir.");
    erase(&l.a, l.here);
    sync(&l.a, &l.b);
    assert_eq!(titles(&l.b), ["Recette"]);
    // Before the folder was looked at.
    sync(&c, &l.b);
    l.pass(&Scope::All);
    assert_eq!(l.files(), ["Budget.md", "Recette.md"]);
    let text = l.text();
    assert!(text.contains("aliases: [finances]") && text.contains("Quatre postes à revoir."), "{text}");
    assert_eq!(l.titles(), [["Budget", "Recette"], ["Budget", "Recette"]]);
}

#[test]
fn a_folder_whose_files_went_with_the_notes_is_not_missing() {
    let l = linked();
    for id in notes(&l.a) {
        erase(&l.a, id);
    }
    sync(&l.a, &l.b);
    for file in l.files() {
        std::fs::remove_file(l.root.join(file)).unwrap();
    }
    assert_eq!(l.pass(&Scope::All), MemoSyncState::Active);
    assert_eq!(l.titles(), [[""; 0], [""; 0]]);
    assert_eq!(count(&l.b, "memo_sync_gone"), 0);
}

/// A backup taken before the file of a note that had just been made was written: put back, the file is still its own.
#[test]
fn a_file_written_after_a_backup_is_the_same_note_once_it_is_put_back() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&root).unwrap();
    let open = |name: &str| Core::new(Db::open(&dir.path().join(name)).unwrap(), Default::default()).unwrap();
    let core = open("2.db");
    let cygne = core.db().insert_project("Cygne").unwrap();
    let link = core.db().insert_sync_link(&root.to_string_lossy(), Some(cygne), None).unwrap();
    let (a, b) = (Device::first(1), Device::of(core.db().clone(), 2, true));
    sync(&a, &b);
    note_in(&b, "Plan", "Une ligne", Some(cygne), None);
    b.backup_to(&dir.path().join("older.db")).unwrap();
    // The folder is looked at before the other device is told.
    core.reconcile_link(link, &Scope::All).unwrap();
    sync(&a, &b);
    drop((core, b));
    let core = open("older.db");
    let b = Device::on(core.db().clone());
    core.reconcile_link(link, &Scope::All).unwrap();
    sync(&a, &b);
    assert_eq!((titles(&a), titles(&b)), (vec!["Plan".to_string()], vec!["Plan".to_string()]));
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
}
