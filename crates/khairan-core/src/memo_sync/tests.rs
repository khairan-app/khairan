#![cfg(test)]
//! A linked folder kept in step both ways through `Core`: a temporary vault next to an in-memory
//! database, made-up notes of the project « Cygne ».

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

#[test]
fn a_confidential_note_is_never_written() {
    let v = vault();
    let input = MemoInput {
        title: Some("Salaires".into()),
        body: Some("Grille confidentielle.\n".into()),
        project_id: Some(Some(v.project)),
        confidential: Some(true),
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
    assert_eq!(r.removed_secret, vec![id]);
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
