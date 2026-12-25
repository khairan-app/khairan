#![cfg(test)]
//! A linked folder kept in step both ways through `Core`: a temporary vault next to an in-memory
//! database, made-up notes of the project « Cygne ».

use super::disk::probe;
use super::format::parse_file;
use super::plan::Scope;
use crate::Db;
use crate::core::{Core, MemoConflict, MemoInput};
use crate::events::CoreEvent;
use crate::model::*;
use std::path::{Path, PathBuf};

struct Vault {
    core: Core,
    project: i64,
    link: i64,
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn note(core: &Core, title: &str, body: &str, project: i64) -> i64 {
    let input = MemoInput { title: Some(title.into()), body: Some(body.into()), project_id: Some(Some(project)), ..Default::default() };
    core.create_memo(input).unwrap().id
}

/// Project « Cygne » with two notes, linked to an empty vault (not synced yet).
fn vault() -> Vault {
    let core = core();
    let project = core.create_project("Cygne").unwrap().project.id;
    note(&core, "Budget", "Trois postes à revoir.\n", project);
    note(&core, "Recette", "Liste des tests.\n", project);
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&root).unwrap();
    let link = core.db().insert_sync_link(&root.to_string_lossy(), Some(project), None).unwrap();
    Vault { core, project, link, _dir: dir, root }
}

impl Vault {
    fn pass(&self) -> super::run::PassReport {
        self.core.reconcile_link(self.link, &Scope::All).unwrap()
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn put(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// Rewrites the body of a synced file, its front matter kept.
    fn edit_body(&self, rel: &str, body: &str) {
        let text = self.read(rel);
        let end = text[4..].find("\n---\n").unwrap() + 4 + 5;
        // A later modification time than the one synced, whatever the clock's resolution.
        std::thread::sleep(std::time::Duration::from_millis(20));
        self.put(rel, &format!("{}{body}", &text[..end]));
    }

    fn files(&self) -> Vec<String> {
        let mut out = Vec::new();
        collect(&self.root, &self.root, &mut out);
        out.sort();
        out
    }

    fn notes(&self) -> Vec<MemoSummary> {
        let f = MemoFilter { project_id: Some(self.project), limit: Some(200), ..Default::default() };
        let mut v = self.core.list_memo_summaries(&f).unwrap().memos;
        v.sort_by_key(|m| m.id);
        v
    }

    fn by_title(&self, title: &str) -> Memo {
        let id = self.notes().into_iter().find(|m| m.title == title).unwrap_or_else(|| panic!("no note {title}")).id;
        self.core.memo(id).unwrap()
    }

    fn link_row(&self) -> crate::db::memo_sync::LinkRow {
        self.core.db().sync_link(self.link).unwrap().unwrap()
    }
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        if e.file_type().unwrap().is_dir() {
            collect(root, &p, out);
        } else {
            out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

fn mtime(p: &Path) -> std::time::SystemTime {
    std::fs::metadata(p).unwrap().modified().unwrap()
}

#[test]
fn a_linked_project_writes_each_note_and_reads_each_file() {
    let v = vault();
    v.put("Idées.md", "# Idées\nTrois pistes pour le prototype.\n");
    let r = v.pass();
    assert_eq!((r.wrote, r.imported), (2, 1));
    assert_eq!(v.files(), vec!["Budget.md", "Idées.md", "Recette.md"]);
    let titles: Vec<String> = v.notes().into_iter().map(|m| m.title).collect();
    assert_eq!(titles, vec!["Budget", "Recette", "Idées"]);
    for f in v.files() {
        assert!(parse_file(v.read(&f).as_bytes()).uid.is_some(), "{f}");
    }
    // The imported file keeps its text; only its id was added.
    let idees = v.read("Idées.md");
    assert!(idees.ends_with("---\n# Idées\nTrois pistes pour le prototype.\n"), "{idees}");
    assert_eq!(v.by_title("Idées").body, "# Idées\nTrois pistes pour le prototype.\n");
    assert_eq!(v.link_row().state, MemoSyncState::Active);
    assert!(v.read("Budget.md").ends_with("---\nTrois postes à revoir.\n"));
}

#[test]
fn round_trip_changes_nothing() {
    let v = vault();
    v.put("Idées.md", "Trois pistes.\n");
    v.pass();
    let before: Vec<_> = v.files().iter().map(|f| (f.clone(), v.read(f), mtime(&v.root.join(f)))).collect();
    let notes = v.notes();
    let r = v.pass();
    assert_eq!((r.wrote, r.applied, r.imported, r.trashed), (0, 0, 0, 0));
    let after: Vec<_> = v.files().iter().map(|f| (f.clone(), v.read(f), mtime(&v.root.join(f)))).collect();
    assert_eq!(before, after);
    assert_eq!(v.notes(), notes);
}

#[test]
fn a_rename_in_khairan_renames_the_file_and_back_on_disk() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    v.core.update_memo(id, MemoInput { title: Some("Budget Q3".into()), ..Default::default() }).unwrap();
    v.pass();
    assert_eq!(v.files(), vec!["Budget Q3.md", "Recette.md"]);
    std::fs::rename(v.root.join("Budget Q3.md"), v.root.join("Budget T4.md")).unwrap();
    let r = v.pass();
    assert_eq!(r.trashed, 0);
    assert_eq!(v.core.memo(id).unwrap().title, "Budget T4");
    assert_eq!(v.files(), vec!["Budget T4.md", "Recette.md"]);
    assert_eq!(v.pass().wrote, 0, "settled");
}

#[test]
fn a_move_between_folders_moves_the_file_and_a_moved_file_moves_the_note() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    let lectures = v.core.create_memo_folder("Lectures", None, Some(v.project)).unwrap().id;
    v.core.move_memo(id, Some(lectures), None).unwrap();
    v.pass();
    assert_eq!(v.files(), vec!["Lectures/Budget.md", "Recette.md"]);
    std::fs::create_dir_all(v.root.join("Archives")).unwrap();
    std::fs::rename(v.root.join("Lectures/Budget.md"), v.root.join("Archives/Budget.md")).unwrap();
    v.pass();
    let folder = v.core.memo(id).unwrap().folder_id.unwrap();
    assert_eq!(v.core.db().memo_folder(folder).unwrap().unwrap().name, "Archives");
    assert_eq!(v.files(), vec!["Archives/Budget.md", "Recette.md"]);
    assert_eq!(v.pass().wrote, 0, "settled");
}

#[test]
fn a_trashed_note_goes_to_the_vault_trash_and_restoring_writes_it_back() {
    let v = vault();
    std::fs::create_dir_all(v.root.join(".obsidian")).unwrap();
    std::fs::create_dir_all(v.root.join(".trash")).unwrap();
    v.pass();
    let id = v.by_title("Budget").id;
    v.core.delete_memo(id).unwrap();
    v.pass();
    assert_eq!(v.files(), vec![".trash/Budget.md", "Recette.md"]);
    v.core.restore_memo(id).unwrap();
    v.pass();
    assert!(v.files().contains(&"Budget.md".to_string()), "{:?}", v.files());
    assert!(v.read("Budget.md").contains("Trois postes à revoir."));
}

#[test]
fn a_deleted_file_sends_its_note_to_the_trash() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    std::fs::remove_file(v.root.join("Budget.md")).unwrap();
    let r = v.pass();
    assert_eq!(r.trashed, 1);
    let trash = v.core.list_trashed_memos(None, None).unwrap();
    assert!(trash.memos.iter().any(|m| m.id == id));
}

#[test]
fn an_edit_on_both_sides_keeps_both() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    v.core.update_memo(id, MemoInput { body: Some("Version de Khairan.\n".into()), ..Default::default() }).unwrap();
    v.edit_body("Budget.md", "Version du disque.\n");
    let r = v.pass();
    assert_eq!(r.conflicts.len(), 1);
    assert_eq!(v.core.memo(id).unwrap().body, "Version de Khairan.\n");
    let copy = v.core.memo(r.conflicts[0].1).unwrap();
    assert!(copy.title.starts_with("Budget (conflit 2"), "{}", copy.title);
    assert_eq!(copy.body, "Version du disque.\n");
    assert_eq!(copy.project_id, Some(v.project));
    assert!(v.read("Budget.md").ends_with("Version de Khairan.\n"));
    // The copy gets its own file at the next pass, and counts as a conflict until it is dealt with.
    v.pass();
    assert_eq!(v.files().len(), 3, "{:?}", v.files());
    assert_eq!(v.core.db().sync_conflicts(v.link).unwrap(), 1);
}

/// Nothing is kept beside the note then, and what the rest of the file says is seen to.
#[test]
fn the_same_text_typed_on_both_sides_is_no_conflict() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    let of_the_file = || parse_file(v.read("Budget.md").as_bytes());
    let uid = of_the_file().uid;
    // The note takes `text` and `tags`, and its file the same text, after its head as `edit` makes it.
    let both = |text: &str, tags: &[&str], edit: &dyn Fn(&str) -> String| {
        let file = v.read("Budget.md");
        v.core.update_memo(id, MemoInput { body: Some(text.into()), ..Default::default() }).unwrap();
        v.core.set_memo_tags(id, &tags.iter().map(|tag| (*tag).to_string()).collect::<Vec<_>>()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        v.put("Budget.md", &format!("{}\n---\n{text}", edit(&file[..file[4..].find("\n---\n").unwrap() + 4])));
        let r = v.pass();
        let memo = v.core.memo(id).unwrap();
        assert_eq!((r.conflicts.len(), v.notes().len(), memo.title.as_str(), memo.body.as_str()), (0, 2, "Budget", text));
        assert_eq!((v.pass().wrote, of_the_file().body.as_str(), of_the_file().uid), (0, text, uid.clone()));
        (r.wrote, memo.tags, of_the_file().tags)
    };
    let tags = |tags: &[&str]| tags.iter().map(|tag| (*tag).to_string()).collect::<Vec<_>>();
    assert_eq!(both("Quatre postes.\n", &[], &str::to_string), (0, vec![], vec![]), "the file is as the note is");
    // A tag that only the note has, then one that only its file has.
    let one = tags(&["Suivi"]);
    assert_eq!(both("Cinq postes.\n", &["Suivi"], &str::to_string), (1, one.clone(), one));
    let two = tags(&["Relance", "Suivi"]);
    assert_eq!(both("Six postes.\n", &["Suivi"], &|head| format!("{head}\n  - Relance")), (1, two.clone(), two));
    // Another title, then no id any more.
    both("Sept postes.\n", &["Relance", "Suivi"], &|head| format!("{head}\ntitle: Devis"));
    assert_eq!(of_the_file().title.as_deref(), Some("Budget"));
    let without_id = |head: &str| head.lines().filter(|line| !line.starts_with("khairan_id")).collect::<Vec<_>>().join("\n");
    both("Huit postes.\n", &["Relance", "Suivi"], &without_id);
}

/// The devices of the user exchange nothing: a text that the note once had is as good as any other.
#[test]
fn a_folder_linked_again_keeps_the_text_of_a_file_that_its_note_no_longer_has() {
    let v = vault();
    let id = v.by_title("Budget").id;
    v.core.db().with(|c| c.execute("UPDATE memos SET created_at='2026-01-12T09:00:00+01:00'", [])).unwrap();
    v.pass();
    v.core.unlink_memo_folder(v.link).unwrap();
    v.core.update_memo(id, MemoInput { body: Some("Quatre postes.\n".into()), ..Default::default() }).unwrap();
    assert_eq!(v.core.memo_versions(id).unwrap().len(), 1);
    let link = v.core.db().insert_sync_link(&v.root.to_string_lossy(), Some(v.project), None).unwrap();
    let r = v.core.reconcile_link(link, &Scope::All).unwrap();
    let kept = r.conflicts.iter().map(|(_, copy)| v.core.memo(*copy).unwrap().body).collect::<Vec<_>>();
    assert_eq!((kept, v.core.memo(id).unwrap().body.as_str()), (vec!["Trois postes à revoir.\n".to_string()], "Quatre postes.\n"));
}

/// The user put back, in a folder, a file that the note had before it was confidential.
#[test]
fn a_file_that_names_a_confidential_note_does_not_stay() {
    let v = vault();
    v.pass();
    let other = v.core.create_project("Hublot").unwrap().project.id;
    let secret = note(&v.core, "Salaires", "Une ligne.\n", other);
    let uid = v.core.db().ensure_memo_uid(secret).unwrap();
    v.core.update_memo(secret, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    v.put("Salaires.md", &format!("---\nkhairan_id: {uid}\n---\nDeux lignes.\n"));
    v.pass();
    let made = v.by_title("Salaires");
    assert_eq!((made.confidential, made.body.as_str(), v.files()), (true, "Deux lignes.\n", vec!["Budget.md".into(), "Recette.md".into()]));
    assert_eq!(v.core.memo(secret).unwrap().body, "Une ligne.\n");
}

/// The computer was turned off right after a pass gave a file its new name: its row still has the one before.
#[test]
fn the_name_that_a_title_gives_a_file_is_not_another_title() {
    // Left as it is, or called otherwise by the user since.
    for (renamed, title) in [(None, "Budget : 2026/2027"), (Some("Lots.md"), "Lots")] {
        let v = vault();
        let id = v.by_title("Budget").id;
        v.core.update_memo(id, MemoInput { title: Some("Budget : 2026/2027".into()), ..Default::default() }).unwrap();
        v.pass();
        let file = v.files().remove(0);
        assert_ne!(file, "Budget : 2026/2027.md");
        let as_before = "UPDATE memo_sync_files SET rel_path='Budget.md', synced_title='Budget' WHERE memo_id=?1";
        v.core.db().with(|c| c.execute(as_before, [id])).unwrap();
        if let Some(name) = renamed {
            std::fs::rename(v.root.join(&file), v.root.join(name)).unwrap();
        }
        v.pass();
        assert_eq!((v.core.memo(id).unwrap().title.as_str(), v.files().remove(0)), (title, renamed.map_or(file, String::from)));
    }
}

#[test]
fn a_note_renamed_while_its_file_is_written_in_gives_it_its_new_name() {
    // The text of the file is another one, or what the note says by now; the file is where it was, or in another folder (it
    // comes back beside its note); and it is written in once more, or not.
    let texts = [("Version du disque.\n", 3), ("Version de Khairan.\n", 2)];
    for ((typed, notes), dir, again) in texts.into_iter().flat_map(|t| [(t, "", false), (t, "Mai/", false), (t, "", true)]) {
        let v = vault();
        v.pass();
        let id = v.by_title("Budget").id;
        let change = MemoInput { title: Some("Budget de mai".into()), body: Some("Version de Khairan.\n".into()), ..Default::default() };
        v.core.update_memo(id, change).unwrap();
        v.edit_body("Budget.md", typed);
        let file = format!("{dir}Budget.md");
        std::fs::create_dir_all(v.root.join(dir)).unwrap();
        std::fs::rename(v.root.join("Budget.md"), v.root.join(&file)).unwrap();
        assert_eq!(v.pass().conflicts.len(), notes - 2);
        if again {
            v.edit_body(&file, "Version de Khairan, relue.\n");
            v.pass();
        }
        v.pass();
        let files = v.files();
        assert!(files.contains(&"Budget de mai.md".to_string()) && !files.contains(&file), "{files:?}");
        assert!(v.read("Budget de mai.md").ends_with(if again { "Version de Khairan, relue.\n" } else { "Version de Khairan.\n" }));
        assert_eq!((v.pass().wrote, v.files(), v.notes().len()), (0, files, notes));
        assert_eq!(v.core.memo(id).unwrap().title, "Budget de mai");
    }
}

#[test]
fn a_note_renamed_while_a_pass_goes_on_gives_its_file_its_new_name() {
    // The pass gives the file of « Budg » a name, for the first time or not, while the user finishes the title.
    for is_new in [true, false] {
        let v = vault();
        let id = v.by_title("Budget").id;
        let titled = |title: &str| MemoInput { title: Some(title.into()), ..Default::default() };
        if !is_new {
            v.pass();
        }
        v.core.update_memo(id, titled("Budg")).unwrap();
        let (core, done) = (v.core.clone(), std::sync::Once::new());
        probe::on_walk(&v.root, move || {
            done.call_once(|| drop(core.update_memo(id, titled("Budget de mai")).unwrap()));
        });
        v.pass();
        assert_eq!(v.files(), vec!["Budg.md", "Recette.md"]);
        v.pass();
        assert_eq!(v.files(), vec!["Budget de mai.md", "Recette.md"], "{is_new}");
        assert_eq!((v.pass().wrote, v.core.memo(id).unwrap().title.as_str()), (0, "Budget de mai"));
    }
}

/// It is the one that the user gave it: nothing says that a device did.
#[test]
fn a_file_renamed_while_its_folder_was_not_linked_keeps_its_name() {
    let v = vault();
    v.pass();
    v.core.unlink_memo_folder(v.link).unwrap();
    std::fs::rename(v.root.join("Budget.md"), v.root.join("Chiffres.md")).unwrap();
    let link = v.core.db().insert_sync_link(&v.root.to_string_lossy(), Some(v.project), None).unwrap();
    for _ in 0..2 {
        assert!(!v.core.reconcile_link(link, &Scope::All).unwrap().needs_full);
        assert_eq!((v.files(), v.notes().len()), (vec!["Chiffres.md".to_string(), "Recette.md".into()], 2));
        assert_eq!(v.by_title("Budget").body, "Trois postes à revoir.\n");
    }
}

/// A file that says the title of its note may have any name: the one that the user gives it stays, though the note gets
/// another title at the same time, which stays too. The title is changed there as in Khairan.
#[test]
fn a_file_that_says_its_title_keeps_the_name_that_the_user_gives_it() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    v.put("Budget.md", &v.read("Budget.md").replacen("\n---\n", "\ntitle: Budget\n---\n", 1));
    v.pass();
    v.core.update_memo(id, MemoInput { title: Some("Budget de mai".into()), ..Default::default() }).unwrap();
    std::fs::rename(v.root.join("Budget.md"), v.root.join("Chiffres.md")).unwrap();
    for _ in 0..3 {
        v.pass();
        assert_eq!(
            (v.files(), v.core.memo(id).unwrap().title.as_str()),
            (vec!["Chiffres.md".to_string(), "Recette.md".into()], "Budget de mai")
        );
    }
    assert_eq!(parse_file(v.read("Chiffres.md").as_bytes()).title.as_deref(), Some("Budget de mai"));
    v.put("Chiffres.md", &v.read("Chiffres.md").replacen("Budget de mai", "Budget de juin", 1));
    v.pass();
    assert_eq!((v.files().remove(0).as_str(), v.core.memo(id).unwrap().title.as_str()), ("Chiffres.md", "Budget de juin"));
}

#[test]
fn a_file_keeps_the_name_that_its_note_gives_it_under_another_title() {
    // « Budget: » and « Budget » give the same one, which another note has.
    let v = vault();
    v.pass();
    let id = note(&v.core, "Budget", "Le second.\n", v.project);
    v.pass();
    assert_eq!(v.files(), vec!["Budget (2).md", "Budget.md", "Recette.md"]);
    v.core.update_memo(id, MemoInput { title: Some("Budget:".into()), ..Default::default() }).unwrap();
    v.pass();
    let first = v.notes().into_iter().find(|n| n.title == "Budget").unwrap().id;
    v.core.delete_memo(first).unwrap();
    v.pass();
    assert_eq!(v.files(), vec!["Budget (2).md", "Recette.md"]);
    assert_eq!(v.pass().wrote, 0);
}

#[test]
fn a_confidential_note_is_never_written() {
    let v = vault();
    let input = MemoInput {
        title: Some("Salaires".into()),
        body: Some("Grille confidentielle.\n".into()),
        project_id: Some(Some(v.project)),
        confidential: Some(true),
        ..Default::default()
    };
    v.core.create_memo(input).unwrap();
    v.pass();
    assert_eq!(v.files(), vec!["Budget.md", "Recette.md"]);
    for f in v.files() {
        assert!(!v.read(&f).contains("Grille"));
    }
}

#[test]
fn a_note_made_confidential_loses_its_file_and_warns() {
    let v = vault();
    v.pass();
    let mut events = v.core.subscribe();
    let id = v.by_title("Budget").id;
    v.core.update_memo(id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    let r = v.pass();
    assert_eq!(r.removed_secret, 1);
    assert_eq!(v.files(), vec!["Recette.md"]);
    let mut warned = false;
    while let Ok(e) = events.try_recv() {
        if let CoreEvent::Notify { body, .. } = e {
            warned |= body.contains("git");
        }
    }
    assert!(warned);
    // Never written again while it is confidential.
    v.core.update_memo(id, MemoInput { body: Some("Encore secret.\n".into()), ..Default::default() }).unwrap();
    v.pass();
    assert_eq!(v.files(), vec!["Recette.md"]);
}

/// Whatever else became of it before the next pass.
#[test]
fn the_file_of_a_confidential_note_never_goes_to_the_vault_s_trash() {
    for how in ["thrown away", "moved"] {
        let v = vault();
        std::fs::create_dir(v.root.join(".trash")).unwrap();
        v.pass();
        let id = v.by_title("Budget").id;
        if how == "thrown away" {
            v.core.update_memo(id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
            v.core.delete_memo(id).unwrap();
        } else {
            let hublot = v.core.create_project("Hublot").unwrap().project.id;
            v.core.set_project_settings(hublot, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
            v.core.move_memo(id, None, Some(hublot)).unwrap();
        }
        assert_eq!(v.pass().removed_secret, 1, "{how}");
        assert_eq!(v.files(), vec!["Recette.md"], "{how}");
        assert_eq!(std::fs::read_dir(v.root.join(".trash")).unwrap().count(), 0, "{how}");
    }
}

#[test]
fn a_project_made_confidential_pauses_and_leaves_files() {
    let v = vault();
    v.pass();
    let before: Vec<_> = v.files().iter().map(|f| (f.clone(), v.read(f))).collect();
    v.core.set_project_settings(v.project, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    let r = v.pass();
    assert_eq!(r.state, MemoSyncState::PausedConfidential);
    assert_eq!(v.link_row().state, MemoSyncState::PausedConfidential);
    let after: Vec<_> = v.files().iter().map(|f| (f.clone(), v.read(f))).collect();
    assert_eq!(before, after);
}

#[test]
fn foreign_files_are_never_touched() {
    let v = vault();
    std::fs::create_dir_all(v.root.join(".trash")).unwrap();
    let foreign = ["README.txt", ".obsidian/app.json", "autre/x.png", "autre/.cache.md"];
    for f in foreign {
        v.put(f, "contenu de l'utilisateur");
    }
    let stamp = |v: &Vault| foreign.map(|f| (v.read(f), mtime(&v.root.join(f))));
    let before = stamp(&v);
    v.pass();
    let id = v.by_title("Budget").id;
    v.core.update_memo(id, MemoInput { title: Some("Budget Q3".into()), ..Default::default() }).unwrap();
    v.pass();
    v.core.delete_memo(id).unwrap();
    v.pass();
    v.core.update_memo(v.by_title("Recette").id, MemoInput { body: Some("Autre.\n".into()), ..Default::default() }).unwrap();
    v.pass();
    assert_eq!(stamp(&v), before);
}

#[test]
fn a_missing_folder_pauses_and_trashes_nothing() {
    let v = vault();
    v.pass();
    let saved: Vec<(String, String)> = v.files().into_iter().map(|f| (f.clone(), v.read(&f))).collect();
    std::fs::remove_dir_all(&v.root).unwrap();
    let r = v.pass();
    assert_eq!(r.state, MemoSyncState::Missing);
    assert_eq!(r.trashed, 0);
    assert_eq!(v.notes().len(), 2);
    assert_eq!(v.link_row().state, MemoSyncState::Missing);
    // The folder back (a drive mounted again): the link goes on by itself.
    for (f, text) in saved {
        v.put(&f, &text);
    }
    let r = v.pass();
    assert_eq!(r.state, MemoSyncState::Active);
    assert_eq!((r.trashed, r.applied, r.imported), (0, 0, 0));
}

#[test]
fn a_new_reference_typed_on_disk_is_neutralized_and_an_old_one_kept() {
    let v = vault();
    let recette = v.by_title("Recette").id;
    let id = v.by_title("Budget").id;
    let cites = format!("Voir [Recette](steno:note/{recette}).\n");
    v.core.update_memo(id, MemoInput { body: Some(cites.clone()), ..Default::default() }).unwrap();
    v.pass();
    v.edit_body("Budget.md", &format!("{cites}Et [Point](steno:project/{}).\n", v.project));
    v.pass();
    assert_eq!(v.core.memo(id).unwrap().body, format!("{cites}Et Point.\n"));
}

#[test]
fn a_disk_edit_cannot_make_a_note_confidential() {
    let v = vault();
    let secret = v
        .core
        .create_memo(MemoInput {
            title: Some("Salaires".into()),
            body: Some("Grille.\n".into()),
            confidential: Some(true),
            ..Default::default()
        })
        .unwrap()
        .id;
    v.pass();
    let id = v.by_title("Budget").id;
    v.edit_body("Budget.md", &format!("Voir [la grille](steno:note/{secret}).\n"));
    v.pass();
    let m = v.core.memo(id).unwrap();
    assert_eq!(m.body, "Voir la grille.\n");
    assert!(!m.confidential);
    assert!(v.files().contains(&"Budget.md".to_string()));
}

#[test]
fn a_disk_edit_raises_the_revision_so_a_stale_save_conflicts() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    let rev = v.core.memo(id).unwrap().revision;
    v.edit_body("Budget.md", "Changé dans Obsidian.\n");
    assert_eq!(v.pass().applied, 1);
    let err =
        v.core.update_memo_as(id, MemoInput { body: Some("Ancienne vue".into()), ..Default::default() }, Some(rev), None).unwrap_err();
    assert!(MemoConflict::find(&err));
    assert_eq!(v.core.memo(id).unwrap().body, "Changé dans Obsidian.\n");
}

#[test]
fn linking_an_imported_folder_matches_its_notes_instead_of_duplicating() {
    let core = core();
    let project = core.create_project("Hublot").unwrap().project.id;
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let files = [
        ("Plan.md", "---\ntags: [atelier]\nstatus: brouillon\n---\n# Plan du lancement\nTrois étapes.\n"),
        ("Sous/Notes.md", "Une note sans en-tête.\n"),
    ];
    for (f, text) in files {
        std::fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
        std::fs::write(root.join(f), text).unwrap();
    }
    let req =
        crate::memo_import::MemoImportRequest { path: root.to_string_lossy().into(), project_id: Some(project), ..Default::default() };
    assert_eq!(core.import_memos(&req).unwrap().created.len(), 2);
    let link = core.db().insert_sync_link(&root.to_string_lossy(), Some(project), None).unwrap();
    let r = core.reconcile_link(link, &Scope::All).unwrap();
    assert_eq!(r.imported, 0);
    let f = MemoFilter { project_id: Some(project), limit: Some(50), ..Default::default() };
    let notes = core.list_memo_summaries(&f).unwrap().memos;
    assert_eq!(notes.len(), 2);
    for (f, text) in files {
        let now = std::fs::read_to_string(root.join(f)).unwrap();
        let uid = parse_file(now.as_bytes()).uid.unwrap();
        let without = now.replacen(&format!("khairan_id: {uid}\n"), "", 1).replacen("---\n---\n", "", 1);
        assert_eq!(without, text, "{f}");
    }
    // The note now reads as its file: its unknown keys are not in its text twice.
    let plan = notes.iter().find(|m| m.title == "Plan du lancement").unwrap();
    assert_eq!(core.memo(plan.id).unwrap().body, "# Plan du lancement\nTrois étapes.\n");
    assert_eq!(core.reconcile_link(link, &Scope::All).unwrap().wrote, 0);
}

#[test]
fn tags_with_spaces_survive_the_round_trip() {
    let v = vault();
    let id = v.by_title("Budget").id;
    v.core.set_memo_tags(id, &["Point budget".into(), "Cygne".into()]).unwrap();
    v.pass();
    assert!(v.read("Budget.md").contains("tags:\n  - \"Cygne\"\n  - \"Point budget\"\n"), "{}", v.read("Budget.md"));
    v.edit_body("Budget.md", "Nouveau texte.\n");
    v.pass();
    let m = v.core.memo(id).unwrap();
    assert_eq!(m.body, "Nouveau texte.\n");
    let mut tags = m.tags;
    tags.sort();
    assert_eq!(tags, vec!["Cygne".to_string(), "Point budget".to_string()]);
}

#[test]
fn a_file_too_large_is_listed_and_left_alone() {
    let v = vault();
    v.put("Gros.md", &"x".repeat(2 * 1024 * 1024 + 10));
    v.pass();
    let link = v.link_row();
    assert_eq!(link.file_errors.len(), 1);
    assert_eq!(link.file_errors[0].path, "Gros.md");
    assert_eq!(v.notes().len(), 2);
    assert_eq!(std::fs::metadata(v.root.join("Gros.md")).unwrap().len(), 2 * 1024 * 1024 + 10);
}

// ---------------------------------------------------------------- regressions found in review

impl Vault {
    /// A second project, « Héron », linked to a second folder next to the first, synced once.
    fn second_link(&self) -> (i64, i64, PathBuf) {
        let project = self.core.create_project("Héron").unwrap().project.id;
        let root = self.root.parent().unwrap().join("Coffre2");
        std::fs::create_dir_all(&root).unwrap();
        let link = self.core.db().insert_sync_link(&root.to_string_lossy(), Some(project), None).unwrap();
        self.core.reconcile_link(link, &Scope::All).unwrap();
        (link, project, root)
    }

    fn project_notes(&self, project: i64) -> Vec<Memo> {
        let f = MemoFilter { project_id: Some(project), limit: Some(200), ..Default::default() };
        let mut v: Vec<Memo> = self.core.list_memo_summaries(&f).unwrap().memos.iter().map(|m| self.core.memo(m.id).unwrap()).collect();
        v.sort_by_key(|m| m.id);
        v
    }
}

#[test]
fn a_disk_edit_of_a_note_made_confidential_keeps_both_texts() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    v.core.update_memo(id, MemoInput { body: Some("Version de Khairan.\n".into()), ..Default::default() }).unwrap();
    v.core.update_memo(id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    v.edit_body("Budget.md", "Version du disque.\n");
    let r = v.pass();
    assert_eq!(v.core.memo(id).unwrap().body, "Version de Khairan.\n", "the edit in Khairan is kept");
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    let copy = v.core.memo(r.conflicts[0].1).unwrap();
    assert_eq!(copy.body, "Version du disque.\n", "the file's text is kept");
    assert!(copy.confidential, "the copy of a confidential note is confidential");
    // Neither the note nor its copy is in the folder.
    assert_eq!(v.files(), vec!["Recette.md"]);
    v.pass();
    assert_eq!(v.files(), vec!["Recette.md"]);
}

#[test]
fn a_file_copied_to_another_linked_folder_becomes_a_new_note() {
    let v = vault();
    v.pass();
    let (link2, heron, root2) = v.second_link();
    let id = v.by_title("Budget").id;
    // The user copies the file to the other vault and edits the copy; the note is edited too.
    let text = v.read("Budget.md");
    std::fs::write(root2.join("Budget.md"), text.replace("Trois postes", "Copie modifiée")).unwrap();
    v.core.update_memo(id, MemoInput { body: Some("Pas encore synchronisée.\n".into()), ..Default::default() }).unwrap();
    for _ in 0..2 {
        v.core.reconcile_link(link2, &Scope::All).unwrap();
        v.pass();
    }
    let note = v.core.memo(id).unwrap();
    assert_eq!((note.project_id, note.body.as_str()), (Some(v.project), "Pas encore synchronisée.\n"));
    let copies = v.project_notes(heron);
    assert_eq!(copies.len(), 1);
    assert!(copies[0].body.starts_with("Copie modifiée"), "{:?}", copies[0].body);
    // The copy has its own id, written into its file; both folders settle.
    let in_file = parse_file(&std::fs::read(root2.join("Budget.md")).unwrap()).uid;
    assert_eq!(in_file, Some(v.core.db().ensure_memo_uid(copies[0].id).unwrap()));
    assert_ne!(in_file, Some(v.core.db().ensure_memo_uid(id).unwrap()));
    assert_eq!(v.core.reconcile_link(link2, &Scope::All).unwrap().wrote, 0);
    assert_eq!(v.pass().wrote, 0);
}

#[test]
fn a_note_moved_to_another_link_keeps_its_old_file_when_edited_there() {
    let v = vault();
    v.pass();
    let (link2, heron, root2) = v.second_link();
    let id = v.by_title("Budget").id;
    v.edit_body("Budget.md", "Modifié sur le disque, pas synchronisé.\n");
    v.core.move_memo(id, None, Some(heron)).unwrap();
    v.pass();
    v.core.reconcile_link(link2, &Scope::All).unwrap();
    v.pass();
    // The note is written to the other folder; its old file stays and becomes a note of its own.
    assert!(root2.join("Budget.md").exists());
    assert!(v.read("Budget.md").ends_with("Modifié sur le disque, pas synchronisé.\n"));
    assert_eq!(v.core.memo(id).unwrap().body, "Trois postes à revoir.\n");
    let kept = v.by_title("Budget");
    assert_ne!(kept.id, id);
    assert_eq!(kept.body, "Modifié sur le disque, pas synchronisé.\n");
}

/// Moved in Khairan just after its file was written in: the file belongs to nobody else.
#[test]
fn a_note_moved_out_of_the_link_keeps_its_old_file_when_edited_there() {
    let v = vault();
    v.pass();
    let elsewhere = v.core.create_project("Hublot").unwrap().project.id;
    let id = v.by_title("Budget").id;
    v.edit_body("Budget.md", "Modifié sur le disque, pas synchronisé.\n");
    v.core.move_memo(id, None, Some(elsewhere)).unwrap();
    v.pass();
    assert_eq!(v.core.memo(id).unwrap().body, "Trois postes à revoir.\n");
    let kept = v.by_title("Budget");
    assert_ne!(kept.id, id, "the file is a note of its own");
    assert_eq!(kept.body, "Modifié sur le disque, pas synchronisé.\n");
    assert!(v.read("Budget.md").ends_with("Modifié sur le disque, pas synchronisé.\n"));
    // What is written there next goes to that note.
    v.edit_body("Budget.md", "Modifié encore.\n");
    assert_eq!((v.pass().applied, v.by_title("Budget").body.as_str()), (1, "Modifié encore.\n"));
    assert_eq!(v.core.memo(id).unwrap().body, "Trois postes à revoir.\n");
}

/// The devices of the user exchange nothing: there too, a text that the note once had is as good as any other.
#[test]
fn a_note_moved_out_of_the_link_keeps_its_old_file_when_an_older_text_was_put_back_there() {
    let v = vault();
    let id = v.by_title("Budget").id;
    v.core.db().with(|c| c.execute("UPDATE memos SET created_at='2026-01-12T09:00:00+01:00'", [])).unwrap();
    v.core.update_memo(id, MemoInput { body: Some("Quatre postes.\n".into()), ..Default::default() }).unwrap();
    assert_eq!(v.core.memo_versions(id).unwrap().len(), 1);
    v.pass();
    v.edit_body("Budget.md", "Trois postes à revoir.\n");
    let elsewhere = v.core.create_project("Hublot").unwrap().project.id;
    v.core.move_memo(id, None, Some(elsewhere)).unwrap();
    v.pass();
    let kept = v.by_title("Budget");
    assert_eq!((kept.id == id, kept.body.as_str(), v.files().len()), (false, "Trois postes à revoir.\n", 2));
    assert_eq!(v.core.memo(id).unwrap().body, "Quatre postes.\n");
}

/// The text typed in the file stays confidential, and the file does not stay in the folder.
#[test]
fn a_confidential_note_moved_out_of_the_link_leaves_nothing_there() {
    let v = vault();
    v.pass();
    let elsewhere = v.core.create_project("Hublot").unwrap().project.id;
    let id = v.by_title("Budget").id;
    v.edit_body("Budget.md", "Modifié sur le disque, pas synchronisé.\n");
    v.core.update_memo(id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    v.core.move_memo(id, None, Some(elsewhere)).unwrap();
    let r = v.pass();
    assert_eq!((v.files(), r.removed_secret), (vec!["Recette.md".to_string()], 1));
    assert_eq!(v.core.memo(id).unwrap().body, "Trois postes à revoir.\n");
    let kept: Vec<Memo> = v.project_notes(elsewhere).into_iter().filter(|m| m.id != id).collect();
    assert_eq!(
        kept.iter().map(|m| (m.body.as_str(), m.confidential)).collect::<Vec<_>>(),
        [("Modifié sur le disque, pas synchronisé.\n", true)]
    );
    assert_eq!((v.pass().wrote, v.files()), (0, vec!["Recette.md".to_string()]));
}

#[test]
fn a_note_moved_to_another_link_unchanged_on_disk_moves_its_file() {
    let v = vault();
    v.pass();
    let (link2, heron, root2) = v.second_link();
    let id = v.by_title("Budget").id;
    v.core.move_memo(id, None, Some(heron)).unwrap();
    v.core.reconcile_link(link2, &Scope::All).unwrap();
    v.pass();
    assert!(root2.join("Budget.md").exists());
    assert_eq!(v.files(), vec!["Recette.md"]);
    assert_eq!(v.notes().len(), 1);
}

#[test]
fn a_file_named_in_another_unicode_form_is_never_overwritten() {
    let v = vault();
    let nfd = "Cafe\u{301}.md";
    v.put(nfd, "Le texte de quelqu'un.\n");
    note(&v.core, "Café", "Le texte de Khairan.\n", v.project);
    v.pass();
    let notes = v.notes();
    let theirs = notes.iter().find(|m| {
        super::format::name_key(&m.title) == super::format::name_key("Café")
            && v.core.memo(m.id).unwrap().body.starts_with("Le texte de quelqu'un")
    });
    assert!(theirs.is_some(), "the file became a note of its own: {:?}", notes.iter().map(|m| &m.title).collect::<Vec<_>>());
    let bodies: Vec<String> = v.files().iter().map(|f| v.read(f)).collect();
    assert!(bodies.iter().any(|b| b.ends_with("Le texte de quelqu'un.\n")));
    assert!(bodies.iter().any(|b| b.ends_with("Le texte de Khairan.\n")));
    // Settled: nothing trashed nor written at the next pass.
    let r = v.pass();
    assert_eq!((r.trashed, r.wrote), (0, 0), "{r:?}");
}

#[cfg(unix)]
#[test]
fn a_symlink_named_like_a_note_is_never_replaced() {
    let v = vault();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("t.md"), "dehors").unwrap();
    std::os::unix::fs::symlink(outside.path().join("t.md"), v.root.join("Budget.md")).unwrap();
    v.pass();
    assert!(std::fs::symlink_metadata(v.root.join("Budget.md")).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(outside.path().join("t.md")).unwrap(), "dehors");
    // The note took another name.
    assert!(v.read("Budget (2).md").ends_with("Trois postes à revoir.\n"));
}

#[test]
fn a_synced_file_edited_within_the_clock_resolution_is_not_overwritten() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    // Edited on disk with the same size and the same modification time (a coarse clock, or an
    // edit while the pass runs): the walk sees nothing new.
    let path = v.root.join("Budget.md");
    let before = std::fs::metadata(&path).unwrap();
    let text = v.read("Budget.md").replace("Trois postes à revoir.", "Douze postes à revoir.");
    std::fs::write(&path, &text).unwrap();
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(before.modified().unwrap()).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), before.len());
    v.core.update_memo(id, MemoInput { body: Some("Version de Khairan.\n".into()), ..Default::default() }).unwrap();
    let r = v.pass();
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert_eq!(v.core.memo(r.conflicts[0].1).unwrap().body, "Douze postes à revoir.\n");
    assert_eq!(v.core.memo(id).unwrap().body, "Version de Khairan.\n");
}

#[test]
fn a_case_only_rename_in_khairan_sticks() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    v.core.update_memo(id, MemoInput { title: Some("budget".into()), ..Default::default() }).unwrap();
    v.pass();
    assert!(v.link_row().file_errors.is_empty(), "{:?}", v.link_row().file_errors);
    v.pass();
    assert_eq!(v.core.memo(id).unwrap().title, "budget");
    assert_eq!(v.files(), vec!["Recette.md", "budget.md"]);
}

#[test]
fn a_leftover_temporary_file_is_removed_at_the_next_pass() {
    let v = vault();
    v.pass();
    v.put(".Budget.md.khairan-tmp", "à moitié écrit");
    v.pass();
    assert!(!v.root.join(".Budget.md.khairan-tmp").exists());
}

/// Files another tool wrote in « Carnet », none with an id: their text by name.
fn foreign_files(v: &Vault, n: usize) -> Vec<(String, String)> {
    let files: Vec<(String, String)> =
        (0..n).map(|i| (format!("Carnet/Point {i}.md"), format!("---\naliases: [P{i}]\n---\nPoint {i} sur la recette.\n"))).collect();
    for (rel, text) in &files {
        v.put(rel, text);
    }
    files
}

#[test]
fn linking_a_folder_writes_every_id_back_over_several_batches() {
    let v = vault();
    // More files than one batch of ids written back and of notes inserted (3 and 2 in the tests).
    let files = foreign_files(&v, 8);
    let r = v.pass();
    assert_eq!((r.imported, r.wrote), (8, 2));
    let mut uids = std::collections::HashSet::new();
    for (rel, text) in &files {
        let now = v.read(rel);
        let uid = parse_file(now.as_bytes()).uid.unwrap();
        // Only the id was added, first in the front matter; the other tool's keys stay.
        assert_eq!(now.replacen(&format!("khairan_id: {uid}\n"), "", 1), *text, "{rel}");
        let stem = rel.trim_start_matches("Carnet/").trim_end_matches(".md");
        assert_eq!(v.core.db().ensure_memo_uid(v.by_title(stem).id).unwrap(), uid);
        assert!(uids.insert(uid));
    }
    // No temporary file left, and the next pass finds nothing to do.
    assert!(v.files().iter().all(|f| !f.contains(".khairan-tmp")));
    let reads = probe::reads(&v.root);
    let again = v.pass();
    assert_eq!((again.wrote, again.imported, again.applied), (0, 0, 0));
    assert_eq!(probe::reads(&v.root), reads, "no file read again");
}

#[test]
fn two_new_files_holding_the_same_id_become_two_notes() {
    let v = vault();
    let uid = "0b9d7c1e-5a4f-4e3d-8c2b-1a0f9e8d7c6b";
    v.put("Copie A.md", &format!("---\nkhairan_id: {uid}\n---\nUn texte.\n"));
    v.put("Copie B.md", &format!("---\nkhairan_id: {uid}\n---\nUn autre texte.\n"));
    assert_eq!(v.pass().imported, 2);
    let a = parse_file(v.read("Copie A.md").as_bytes()).uid.unwrap();
    let b = parse_file(v.read("Copie B.md").as_bytes()).uid.unwrap();
    assert_eq!(a, uid, "the first keeps its id");
    assert_ne!(a, b, "the other gets one of its own");
    assert_eq!(v.core.db().ensure_memo_uid(v.by_title("Copie B").id).unwrap(), b);
    assert_eq!(v.by_title("Copie B").body, "Un autre texte.\n");
}

/// An id written back is not flushed file by file: a power cut can lose it, the file then being
/// as the other tool wrote it. The next pass finds that file by its row's path: its note is the
/// same, nothing is imported twice, no conflict copy, and the same id is written back again.
#[test]
fn an_id_written_back_and_lost_to_a_power_cut_is_written_again() {
    let v = vault();
    let files = foreign_files(&v, 5);
    v.pass();
    let before: Vec<(i64, String)> = files
        .iter()
        .map(|(rel, _)| {
            let stem = rel.trim_start_matches("Carnet/").trim_end_matches(".md");
            (v.by_title(stem).id, parse_file(v.read(rel).as_bytes()).uid.unwrap())
        })
        .collect();
    let notes = v.notes().len();
    // The renames did not reach the disk: each file is back to its text without its id.
    std::thread::sleep(std::time::Duration::from_millis(20));
    for (rel, text) in &files {
        v.put(rel, text);
    }
    let r = v.pass();
    assert_eq!((r.imported, r.conflicts.len(), r.trashed), (0, 0, 0));
    assert_eq!(v.notes().len(), notes);
    for ((rel, text), (id, uid)) in files.iter().zip(&before) {
        let now = v.read(rel);
        assert_eq!(parse_file(now.as_bytes()).uid.as_deref(), Some(uid.as_str()), "{rel}");
        assert_eq!(now.replacen(&format!("khairan_id: {uid}\n"), "", 1), *text, "{rel}");
        let stem = rel.trim_start_matches("Carnet/").trim_end_matches(".md");
        let memo = v.by_title(stem);
        assert_eq!(memo.id, *id);
        assert_eq!(memo.body, format!("Point {} sur la recette.\n", stem.trim_start_matches("Point ")));
    }
    assert_eq!(v.pass().wrote, 0);
}

/// What a file replaces is kept in the note's history (#1168): once when the text was typed here,
/// then as typing is, or an application that saves every few seconds would push the rest out.
#[test]
fn a_text_replaced_by_its_file_is_kept_once() {
    let v = vault();
    v.pass();
    let id = v.core.list_memos(&Default::default()).unwrap().iter().find(|m| m.title == "Budget").unwrap().id;
    let file = v.read("Budget.md");
    for n in ["Quatre", "Cinq", "Six"] {
        v.put("Budget.md", &file.replace("Trois", n));
        v.pass();
    }
    assert_eq!(v.core.memo(id).unwrap().body, "Six postes à revoir.\n");
    let versions = v.core.memo_versions(id).unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].reason, MemoVersionReason::Sync);
    assert_eq!(v.core.memo_version(id, versions[0].id).unwrap().body, "Trois postes à revoir.\n");
}

/// The file was written in meanwhile: it brings the note back, and nothing else still has what was typed here last.
#[test]
fn what_was_typed_before_the_note_was_thrown_away_is_kept() {
    let v = vault();
    v.pass();
    let id = v.by_title("Budget").id;
    let file = v.read("Budget.md");
    v.put("Budget.md", &file.replace("Trois", "Quatre"));
    v.pass();
    v.core.update_memo(id, MemoInput { body: Some("Cinq postes.\n".into()), ..Default::default() }).unwrap();
    v.core.delete_memo(id).unwrap();
    v.put("Budget.md", &file.replace("Trois", "Six"));
    v.pass();
    assert_eq!(v.core.memo(id).unwrap().body, "Six postes à revoir.\n");
    let versions = v.core.memo_versions(id).unwrap();
    let texts: Vec<String> = versions.iter().map(|version| v.core.memo_version(id, version.id).unwrap().body).collect();
    assert_eq!(texts, ["Cinq postes.\n", "Trois postes à revoir.\n"]);
}

/// #1097: an action's status is not the note's text. Ticking it rewrites no file, and a box ticked
/// in the file by another editor changes the note's text, not the action.
#[test]
fn an_actions_status_neither_rewrites_a_linked_file_nor_follows_it() {
    let v = vault();
    let db = v.core.db();
    db.insert_meeting(&Meeting {
        id: "m1".into(),
        title: Some("Point Cygne".into()),
        title_source: None,
        started_at: "2026-03-12T10:00:00+01:00".into(),
        ended_at: None,
        status: "done".into(),
        confidential: false,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id: None,
    })
    .unwrap();
    db.replace_decisions_actions("m1", &[], &[NewAction { text: "Envoyer le devis".into(), ..Default::default() }]).unwrap();
    let action = db.actions("m1").unwrap()[0].id;
    let body = format!("- [ ] [Envoyer le devis](steno:action/m1/{action})\n");
    let id = note(&v.core, "Semaine", &body, v.project);
    v.pass();
    let before = v.read("Semaine.md");
    assert!(before.ends_with(&body), "{before}");

    db.set_action_status(action, "done").unwrap();
    v.pass();
    assert_eq!(v.read("Semaine.md"), before);
    assert_eq!(v.core.memo(id).unwrap().body, body);

    db.set_action_status(action, "open").unwrap();
    v.edit_body("Semaine.md", &body.replace("[ ]", "[x]"));
    v.pass();
    assert_eq!(v.core.memo(id).unwrap().body, body.replace("[ ]", "[x]"));
    assert_eq!(db.actions("m1").unwrap()[0].status, "open");
}
