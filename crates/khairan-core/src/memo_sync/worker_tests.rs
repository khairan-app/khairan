#![cfg(test)]
//! The background loop on a paused clock: a temporary vault linked to the made-up project
//! « Cygne », the loop started by hand (`memo_sync::spawn`) with or without the heartbeat.

use super::plan::Scope;
use super::poll::POLL_INTERVAL;
use super::worker::{STARTUP_DELAY, WRITE_DEBOUNCE, WRITE_MAX_DELAY};
use crate::Db;
use crate::core::{Core, MemoInput};
use crate::events::CoreEvent;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

struct Vault {
    core: Core,
    budget: i64,
    link: i64,
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn note(core: &Core, title: &str, body: &str, project: i64) -> i64 {
    let input = MemoInput { title: Some(title.into()), body: Some(body.into()), project_id: Some(Some(project)), ..Default::default() };
    core.create_memo(input).unwrap().id
}

/// Project « Cygne » with two notes, linked to a vault and synced once.
fn vault_on(db: Db) -> Vault {
    let core = Core::new(db, Default::default()).unwrap();
    let project = core.create_project("Cygne").unwrap().project.id;
    let budget = note(&core, "Budget", "Trois postes à revoir.\n", project);
    note(&core, "Recette", "Liste des tests.\n", project);
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&root).unwrap();
    let link = core.db().insert_sync_link(&root.to_string_lossy(), Some(project), None).unwrap();
    core.reconcile_link(link, &Scope::All).unwrap();
    Vault { core, budget, link, _dir: dir, root }
}

fn vault() -> Vault {
    vault_on(Db::open_in_memory().unwrap())
}

impl Vault {
    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn mtime(&self, rel: &str) -> std::time::SystemTime {
        std::fs::metadata(self.root.join(rel)).unwrap().modified().unwrap()
    }

    fn save(&self, body: &str) {
        self.core.update_memo(self.budget, MemoInput { body: Some(body.into()), ..Default::default() }).unwrap();
    }

    /// The Markdown files of the vault, in order.
    fn files(&self) -> Vec<String> {
        let entries = std::fs::read_dir(&self.root).unwrap();
        let mut names: Vec<String> =
            entries.map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".md")).collect();
        names.sort();
        names
    }

    /// The note « Budget » is renamed « Budget de mai » and written in, and its file too, that keeps its name meanwhile.
    fn write_on_both_sides(&self, in_the_file: &str) {
        let text = self.read("Budget.md").replace("Trois postes à revoir.", in_the_file);
        std::fs::write(self.root.join("Budget.md"), text).unwrap();
        self.rename_note();
    }

    fn rename_note(&self) {
        let input = MemoInput { title: Some("Budget de mai".into()), body: Some("Écrit dans Khairan.\n".into()), ..Default::default() };
        self.core.update_memo(self.budget, input).unwrap();
    }

    /// Starts the loop, this process owning the heartbeat or not, and lets the start-up check run.
    async fn start(&self, owner: bool) {
        self.core.inner.owns_heartbeat.store(owner, Ordering::SeqCst);
        super::spawn(self.core.inner.clone());
        tokio::time::sleep(STARTUP_DELAY + Duration::from_millis(100)).await;
    }
}

/// The `steno://memo-sync` events received so far.
fn sync_events(rx: &mut tokio::sync::broadcast::Receiver<CoreEvent>) -> usize {
    let mut n = 0;
    while let Ok(e) = rx.try_recv() {
        n += usize::from(matches!(e, CoreEvent::MemoSync(_)));
    }
    n
}

#[tokio::test(start_paused = true)]
async fn a_save_rewrites_only_that_notes_file_after_the_debounce() {
    let v = vault();
    v.start(true).await;
    let other = v.mtime("Recette.md");
    let mut rx = v.core.subscribe();
    for body in ["Un.\n", "Deux.\n", "Trois.\n"] {
        v.save(body);
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // 1.5 s after the last save (500 ms slept already, then 1 s more): not written yet.
    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert!(v.read("Budget.md").ends_with("---\nTrois postes à revoir.\n"));
    tokio::time::sleep(WRITE_DEBOUNCE - Duration::from_millis(1000)).await;
    assert!(v.read("Budget.md").ends_with("---\nTrois.\n"), "{}", v.read("Budget.md"));
    assert_eq!(v.mtime("Recette.md"), other, "the other note's file is left alone");
    assert_eq!(sync_events(&mut rx), 1, "one write");
    v.core.shutdown();
}

#[tokio::test(start_paused = true)]
async fn continuous_typing_is_written_within_ten_seconds() {
    let v = vault();
    v.start(true).await;
    // A save every second, never 2 s apart, for as long as the longest delay.
    let saves = WRITE_MAX_DELAY.as_secs();
    for i in 0..saves {
        v.save(&format!("Version {i}.\n"));
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    // Just past the longest delay after the first save, before the debounce of the last one.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let text = v.read("Budget.md");
    assert!(text.contains("Version "), "written while typing: {text}");
    v.core.shutdown();
}

#[tokio::test(start_paused = true)]
async fn a_second_core_without_the_heartbeat_does_not_sync() {
    let v = vault();
    v.start(false).await;
    v.save("Écrit à côté de l'app.\n");
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert!(v.read("Budget.md").ends_with("---\nTrois postes à revoir.\n"), "left to the heartbeat owner");
    // Once it owns the heartbeat, the save waiting in the queue is written.
    v.core.inner.owns_heartbeat.store(true, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(v.read("Budget.md").ends_with("---\nÉcrit à côté de l'app.\n"));
    v.core.shutdown();
}

/// The computer is in the user's group, and none of the others answers.
fn linked_to_others(v: &Vault) {
    use crate::db::device_sync::NewSync;
    use crate::device_sync::stamp::DeviceId;
    let device = DeviceId::parse("00000001").unwrap();
    let alone = NewSync { group: "group", device, key: "01", name: "Ordinateur 1", joining: false, host: None, host_file: None };
    v.core.db().start_device_sync(alone).unwrap();
}

/// One of them may keep the folder by now.
#[tokio::test(start_paused = true)]
async fn no_file_is_written_before_the_users_other_computers_had_time_to_answer() {
    let v = vault();
    linked_to_others(&v);
    v.start(true).await;
    v.save("Écrit au retour.\n");
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert_eq!(full_passes(&v), 0);
    assert!(v.read("Budget.md").ends_with("---\nTrois postes à revoir.\n"));
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert_eq!(full_passes(&v), 1, "not for ever: they may be off");
    assert!(v.read("Budget.md").ends_with("---\nÉcrit au retour.\n"));
    v.core.shutdown();
}

#[tokio::test(start_paused = true)]
async fn nor_when_khairan_quits_meanwhile() {
    let v = vault();
    linked_to_others(&v);
    v.start(true).await;
    v.save("Écrit au retour.\n");
    assert!(v.core.shutdown_and_wait(Duration::from_secs(5)).await);
    assert!(v.read("Budget.md").ends_with("---\nTrois postes à revoir.\n"), "written at the next start");
}

#[tokio::test(start_paused = true)]
async fn the_shutdown_writes_the_saves_still_waiting() {
    let v = vault();
    v.start(true).await;
    v.save("Juste avant de quitter.\n");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(v.core.shutdown_and_wait(Duration::from_secs(5)).await);
    assert!(v.read("Budget.md").ends_with("---\nJuste avant de quitter.\n"));
}

#[tokio::test(start_paused = true)]
async fn a_file_gone_during_a_save_pass_asks_for_a_full_pass() {
    let v = vault();
    v.start(true).await;
    // Renamed on disk, then the note saved: the pass of that note cannot tell where it went.
    std::fs::rename(v.root.join("Budget.md"), v.root.join("Budget renommé.md")).unwrap();
    v.save("Après le renommage.\n");
    tokio::time::sleep(WRITE_DEBOUNCE + Duration::from_secs(1)).await;
    // The full pass found the renamed file and wrote the saved text into it.
    assert!(!v.root.join("Budget.md").exists());
    assert!(v.read("Budget renommé.md").ends_with("---\nAprès le renommage.\n"), "{}", v.read("Budget renommé.md"));
    v.core.shutdown();
}

/// The note has its text and its new name in the vault, and the text of its file is beside it.
fn both_texts_are_there(v: &Vault) {
    let files = v.files();
    assert_eq!(files.len(), 3, "{files:?}");
    assert!(v.read("Budget de mai.md").ends_with("---\nÉcrit dans Khairan.\n"), "{files:?}");
    let copy = files.iter().find(|f| f.starts_with("Budget de mai (")).unwrap();
    assert!(v.read(copy).ends_with("---\nÉcrit dans le dossier.\n"), "{}", v.read(copy));
}

/// What a pass leaves to the next one is not left to the next start.
#[tokio::test(start_paused = true)]
async fn the_copy_of_a_conflict_gets_its_file_right_after() {
    let v = vault();
    v.start(true).await;
    v.write_on_both_sides("Écrit dans le dossier.");
    tokio::time::sleep(WRITE_DEBOUNCE + Duration::from_millis(500)).await;
    both_texts_are_there(&v);
    v.core.shutdown();
}

#[tokio::test(start_paused = true)]
async fn and_when_the_poll_finds_it() {
    let v = vault();
    v.start(true).await;
    let text = v.read("Budget.md").replace("Trois postes à revoir.", "Écrit dans le dossier.");
    std::fs::write(v.root.join("Budget.md"), text).unwrap();
    // The second poll takes the file, before the save of the note is due.
    tokio::time::sleep(POLL_INTERVAL * 2 - Duration::from_millis(1100)).await;
    v.rename_note();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    both_texts_are_there(&v);
    v.core.shutdown();
}

#[tokio::test(start_paused = true)]
async fn the_file_of_a_renamed_note_gets_its_name_though_it_was_written_in() {
    let v = vault();
    v.start(true).await;
    v.write_on_both_sides("Écrit dans Khairan.");
    tokio::time::sleep(WRITE_DEBOUNCE + Duration::from_millis(500)).await;
    assert_eq!(v.files(), ["Budget de mai.md", "Recette.md"]);
    v.core.shutdown();
}

#[test]
fn a_save_not_written_before_quit_is_written_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("khairan.db");
    let v = vault_on(Db::open(&path).unwrap());
    // Saved, then the app quits (or crashes) inside the debounce: nothing written.
    v.save("Pas encore écrite.\n");
    assert!(v.read("Budget.md").ends_with("---\nTrois postes à revoir.\n"));
    let Vault { core, link, _dir, root, .. } = v;
    drop(core);
    let core = Core::new(Db::open(&path).unwrap(), Default::default()).unwrap();
    core.reconcile_link(link, &Scope::All).unwrap();
    let text = std::fs::read_to_string(root.join("Budget.md")).unwrap();
    assert!(text.ends_with("---\nPas encore écrite.\n"), "{text}");
}

#[test]
fn sync_events_reach_only_the_main_window() {
    let v = vault();
    let link = v.core.db().sync_link(v.link).unwrap().unwrap();
    let view = v.core.memo_sync_link(&link).unwrap();
    assert_eq!(view.files, 2);
    let (name, payload) = CoreEvent::MemoSync(view).to_wire().unwrap();
    assert_eq!(name, "steno://memo-sync");
    assert_eq!(payload["state"], "active");
    // Routed to the main window only: `app/src-tauri/src/lib.rs`, `note_events_go_to_the_main_window_only`.
}

fn full_passes(v: &Vault) -> usize {
    v.core.inner.memo_sync.full_passes.load(Ordering::SeqCst)
}

#[tokio::test(start_paused = true)]
async fn meeting_changes_start_no_full_pass() {
    let v = vault();
    v.start(true).await;
    let after_start = full_passes(&v);
    assert_eq!(after_start, 1, "the start-up check");
    for _ in 0..5 {
        v.core.inner.emit(CoreEvent::MeetingsChanged);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(WRITE_MAX_DELAY + Duration::from_secs(1)).await;
    assert_eq!(full_passes(&v), after_start);
    v.core.shutdown();
}

#[tokio::test(start_paused = true)]
async fn many_changes_at_once_make_one_full_pass() {
    let v = vault();
    v.start(true).await;
    let after_start = full_passes(&v);
    for _ in 0..5 {
        v.core.inner.emit(CoreEvent::Memos(crate::events::MemosChanged::many()));
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    assert_eq!(full_passes(&v), after_start, "not while the burst goes on");
    tokio::time::sleep(WRITE_MAX_DELAY + Duration::from_secs(1)).await;
    assert_eq!(full_passes(&v), after_start + 1);
    v.core.shutdown();
}

#[tokio::test(start_paused = true)]
async fn the_syncs_own_changes_start_no_new_pass() {
    let v = vault();
    v.start(true).await;
    let after_start = full_passes(&v);
    // A file edited on disk, then a full pass asked: it changes the note and says so.
    let text = v.read("Budget.md").replace("Trois postes à revoir.", "Modifié sur le disque.");
    tokio::time::sleep(Duration::from_millis(20)).await;
    std::fs::write(v.root.join("Budget.md"), text).unwrap();
    let mut rx = v.core.subscribe();
    v.core.inner.emit(CoreEvent::Memos(crate::events::MemosChanged::many()));
    tokio::time::sleep(WRITE_MAX_DELAY + Duration::from_secs(1)).await;
    assert_eq!(v.core.memo(v.budget).unwrap().body, "Modifié sur le disque.\n");
    let many = std::iter::from_fn(|| rx.try_recv().ok()).filter(|e| matches!(e, CoreEvent::Memos(c) if c.id.is_none())).count();
    assert_eq!(many, 2, "the one asked, and the sync's own");
    tokio::time::sleep(WRITE_MAX_DELAY + Duration::from_secs(1)).await;
    assert_eq!(full_passes(&v), after_start + 1, "its own change started no other pass");
    v.core.shutdown();
}
