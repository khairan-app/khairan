#![cfg(test)]
//! The link commands through `Core`: refusals, unlinking, resuming after a mass deletion. Made-up
//! projects « Cygne », « Hublot » and « Brindille », temporary vaults.

use super::plan::Scope;
use crate::Db;
use crate::core::{Core, MemoInput};
use crate::events::CoreEvent;
use crate::model::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn project(core: &Core, name: &str) -> i64 {
    core.create_project(name).unwrap().project.id
}

fn note(core: &Core, title: &str, project: i64) -> i64 {
    let input = MemoInput {
        title: Some(title.into()),
        body: Some(format!("Texte de {title}.\n")),
        project_id: Some(Some(project)),
        ..Default::default()
    };
    core.create_memo(input).unwrap().id
}

/// A new empty folder on disk (canonical), kept as long as the returned guard.
fn folder(name: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = crate::paths::real_path(dir.path()).unwrap().join(name);
    std::fs::create_dir_all(&root).unwrap();
    (dir, root)
}

fn s(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

fn err(r: anyhow::Result<impl std::fmt::Debug>) -> String {
    r.unwrap_err().to_string()
}

#[test]
fn linking_a_confidential_project_is_refused() {
    let core = core();
    let cygne = project(&core, "Cygne");
    core.set_project_settings(cygne, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    let (_g, root) = folder("Coffre");
    assert_eq!(err(core.link_memo_folder(&s(&root), Some(cygne), None)), "un projet confidentiel ne peut pas être synchronisé");
    // A folder of it neither.
    let f = core.create_memo_folder("Budget", None, Some(cygne)).unwrap().id;
    assert_eq!(err(core.link_memo_folder(&s(&root), None, Some(f))), "un projet confidentiel ne peut pas être synchronisé");
    // Exactly one of a project and a folder.
    assert_eq!(err(core.link_memo_folder(&s(&root), None, None)), "choisissez un projet ou un dossier de notes à synchroniser");
    assert_eq!(err(core.link_memo_folder(&s(&root), Some(cygne), Some(f))), "choisissez un projet ou un dossier de notes à synchroniser");
    assert!(core.list_memo_sync_links().unwrap().is_empty());
}

#[test]
fn linking_inside_a_linked_folder_is_refused() {
    let core = core();
    let hublot = project(&core, "Hublot");
    let top = core.create_memo_folder("Chantier", None, Some(hublot)).unwrap().id;
    let sub = core.create_memo_folder("Devis", Some(top), None).unwrap().id;
    let (_g1, a) = folder("Coffre");
    let (_g2, b) = folder("Autre");
    let link = core.link_memo_folder(&s(&a), None, Some(top)).unwrap();
    assert_eq!(link.state, MemoSyncState::Syncing);
    let nested = "ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un";
    // Its sub-folder, its project, the folder itself.
    assert_eq!(err(core.link_memo_folder(&s(&b), None, Some(sub))), nested);
    assert_eq!(err(core.link_memo_folder(&s(&b), Some(hublot), None)), nested);
    assert_eq!(err(core.link_memo_folder(&s(&b), None, Some(top))), nested);
    // Another project is free.
    let brindille = project(&core, "Brindille");
    assert!(core.link_memo_folder(&s(&b), Some(brindille), None).is_ok());
}

#[test]
fn a_disk_folder_inside_a_linked_one_is_refused() {
    let core = core();
    let cygne = project(&core, "Cygne");
    let hublot = project(&core, "Hublot");
    let (_g, root) = folder("Coffre");
    std::fs::create_dir_all(root.join("Projets/Hublot")).unwrap();
    core.link_memo_folder(&s(&root), Some(cygne), None).unwrap();
    assert_eq!(err(core.link_memo_folder(&s(&root), Some(hublot), None)), "ce dossier est déjà synchronisé");
    assert_eq!(
        err(core.link_memo_folder(&s(&root.join("Projets/Hublot")), Some(hublot), None)),
        "ce dossier est dans un dossier déjà synchronisé, ou en contient un"
    );
    assert_eq!(
        err(core.inspect_memo_sync_folder(&s(root.parent().unwrap()))),
        "ce dossier est dans un dossier déjà synchronisé, ou en contient un"
    );
    assert_eq!(err(core.inspect_memo_sync_folder("Coffre")), "le chemin du dossier doit être absolu");
    // Khairan's data folder, a folder inside it, a folder holding it.
    let home = crate::paths::home();
    std::fs::create_dir_all(home.join("backups")).unwrap();
    for dir in [home.clone(), home.join("backups"), home.parent().unwrap().to_path_buf()] {
        assert_eq!(err(core.inspect_memo_sync_folder(&s(&dir))), "le dossier de données de Khairan ne peut pas être synchronisé");
    }
}

#[test]
fn inspecting_a_folder_counts_its_markdown_files_without_reading_them() {
    let core = core();
    let (_g, root) = folder("Coffre");
    std::fs::write(root.join("Budget.md"), "# Budget\n").unwrap();
    std::fs::create_dir_all(root.join("Archives")).unwrap();
    std::fs::write(root.join("Archives/Recette.markdown"), "Liste.\n").unwrap();
    std::fs::write(root.join("photo.png"), [0u8; 4]).unwrap();
    std::fs::create_dir_all(root.join(".obsidian")).unwrap();
    std::fs::write(root.join(".obsidian/app.md"), "{}").unwrap();
    let p = core.inspect_memo_sync_folder(&s(&root)).unwrap();
    assert_eq!(p, MemoSyncPreview { dir: s(&root), name: "Coffre".into(), git: false, notes: 2, truncated: false });
}

#[test]
fn linking_tells_the_settings_and_queues_the_first_pass() {
    let core = core();
    let cygne = project(&core, "Cygne");
    note(&core, "Budget", cygne);
    let (_g, root) = folder("Coffre");
    let mut rx = core.subscribe();
    let link = core.link_memo_folder(&s(&root), Some(cygne), None).unwrap();
    let sent = std::iter::from_fn(|| rx.try_recv().ok()).find_map(|e| match e {
        CoreEvent::MemoSync(l) => Some(l),
        _ => None,
    });
    assert_eq!(sent, Some(link.clone()));
    // Nothing written until the background pass.
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    core.reconcile_link(link.id, &Scope::All).unwrap();
    let after = core.list_memo_sync_links().unwrap();
    assert_eq!((after[0].state, after[0].files), (MemoSyncState::Active, 1));
    assert!(root.join("Budget.md").exists());
}

#[test]
fn unlinking_leaves_notes_and_files() {
    let core = core();
    let cygne = project(&core, "Cygne");
    let id = note(&core, "Budget", cygne);
    let (_g, root) = folder("Coffre");
    let link = core.link_memo_folder(&s(&root), Some(cygne), None).unwrap();
    core.reconcile_link(link.id, &Scope::All).unwrap();
    core.unlink_memo_folder(link.id).unwrap();
    assert!(core.list_memo_sync_links().unwrap().is_empty());
    assert!(root.join("Budget.md").exists());
    assert_eq!(core.memo(id).unwrap().id, id);
    assert!(core.db().sync_row(id).unwrap().is_none(), "its rows go with it");
    assert_eq!(err(core.unlink_memo_folder(link.id)), "dossier synchronisé introuvable");
    // Linked again, the file is matched to its note by its id, not imported twice.
    let again = core.link_memo_folder(&s(&root), Some(cygne), None).unwrap();
    core.reconcile_link(again.id, &Scope::All).unwrap();
    let f = MemoFilter { project_id: Some(cygne), limit: Some(50), ..Default::default() };
    assert_eq!(core.list_memo_summaries(&f).unwrap().memos.len(), 1);
}

#[test]
fn resume_after_mass_deletion_trash_and_restore() {
    let core = core();
    core.inner.owns_heartbeat.store(true, Ordering::SeqCst);
    let cygne = project(&core, "Cygne");
    for i in 1..=25 {
        note(&core, &format!("Note {i:02}"), cygne);
    }
    let (_g, root) = folder("Coffre");
    let link = core.link_memo_folder(&s(&root), Some(cygne), None).unwrap().id;
    core.reconcile_link(link, &Scope::All).unwrap();
    let gone = || {
        for i in 1..=22 {
            std::fs::remove_file(root.join(format!("Note {i:02}.md"))).unwrap();
        }
    };
    let live = || {
        let f = MemoFilter { project_id: Some(cygne), limit: Some(50), ..Default::default() };
        core.list_memo_summaries(&f).unwrap().memos.len()
    };
    gone();
    assert_eq!(core.reconcile_link(link, &Scope::All).unwrap().state, MemoSyncState::PausedDeletions);
    assert_eq!(core.list_memo_sync_links().unwrap()[0].pending_deletions, 22);
    assert_eq!(err(core.resume_memo_sync(link, None, false)), "choisissez quoi faire des fichiers disparus");
    // Restore: the files are written again from the notes.
    let back = core.resume_memo_sync(link, Some(MemoSyncDeletions::Restore), false).unwrap();
    assert_eq!((back.state, back.pending_deletions, back.files), (MemoSyncState::Active, 0, 25));
    assert_eq!(live(), 25);
    assert!(root.join("Note 01.md").exists());
    // Trash: the notes of the files gone go to the trash.
    gone();
    assert_eq!(core.reconcile_link(link, &Scope::All).unwrap().state, MemoSyncState::PausedDeletions);
    let done = core.resume_memo_sync(link, Some(MemoSyncDeletions::Trash), false).unwrap();
    assert_eq!((done.state, done.files), (MemoSyncState::Active, 3));
    assert_eq!(live(), 3);
}

#[test]
fn resuming_a_confidential_project_waits_until_it_is_public() {
    let core = core();
    core.inner.owns_heartbeat.store(true, Ordering::SeqCst);
    let cygne = project(&core, "Cygne");
    note(&core, "Budget", cygne);
    let (_g, root) = folder("Coffre");
    let link = core.link_memo_folder(&s(&root), Some(cygne), None).unwrap().id;
    core.reconcile_link(link, &Scope::All).unwrap();
    core.set_project_settings(cygne, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    assert_eq!(core.reconcile_link(link, &Scope::All).unwrap().state, MemoSyncState::PausedConfidential);
    assert_eq!(err(core.resume_memo_sync(link, None, false)), "le projet est confidentiel : rien n'est écrit dans ce dossier");
    core.set_project_settings(cygne, &ProjectSettings { confidential: false, ..Default::default() }).unwrap();
    assert_eq!(core.resume_memo_sync(link, None, false).unwrap().state, MemoSyncState::Active);
}

#[test]
fn moving_a_linked_folder_into_a_linked_project_is_refused() {
    let core = core();
    let cygne = project(&core, "Cygne");
    let hublot = project(&core, "Hublot");
    let synced = core.create_memo_folder("Synchronisé", None, Some(hublot)).unwrap().id;
    let plain = core.create_memo_folder("Simple", None, Some(hublot)).unwrap().id;
    let (_g1, a) = folder("Coffre");
    let (_g2, b) = folder("Autre");
    core.link_memo_folder(&s(&a), Some(cygne), None).unwrap();
    core.link_memo_folder(&s(&b), None, Some(synced)).unwrap();
    let nested = "ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un";
    assert_eq!(err(core.move_memo_folder(synced, None, Some(cygne), None)), nested);
    // Under a folder of the linked project neither.
    let cygne_folder = core.create_memo_folder("Lectures", None, Some(cygne)).unwrap().id;
    assert_eq!(err(core.move_memo_folder(synced, Some(cygne_folder), None, None)), nested);
    // A folder without a link goes there; the linked one moves inside its own project.
    assert!(core.move_memo_folder(plain, None, Some(cygne), None).is_ok());
    assert!(core.move_memo_folder(synced, None, Some(hublot), Some(0)).is_ok());
}

#[test]
fn deleting_a_linked_folder_drops_its_link_and_leaves_the_files() {
    let core = core();
    let hublot = project(&core, "Hublot");
    let f = core.create_memo_folder("Chantier", None, Some(hublot)).unwrap().id;
    core.create_memo_in(
        MemoInput { title: Some("Devis".into()), body: Some("Trois lignes.\n".into()), ..Default::default() },
        Some(f),
        None,
    )
    .unwrap();
    let (_g, root) = folder("Coffre");
    let link = core.link_memo_folder(&s(&root), None, Some(f)).unwrap();
    core.reconcile_link(link.id, &Scope::All).unwrap();
    assert!(root.join("Devis.md").exists());
    core.delete_memo_folder(f).unwrap();
    assert!(core.list_memo_sync_links().unwrap().is_empty());
    assert!(root.join("Devis.md").exists());
}
