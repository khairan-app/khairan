#![cfg(test)]
//! Live detection of disk changes: the settle and grace rules on stats built by hand, then polls
//! of a temporary vault linked to the made-up project « Cygne » (at chosen instants, no loop), then
//! the background loop on a paused clock.

use super::disk::probe;
use super::plan::{DiskStat, DiskView, Scope};
use super::poll::{DELETE_GRACE, DELETE_MAX_WAIT, LinkPoll, POLL_INTERVAL, Polled, Polls, TRASH_WINDOW, poll_links};
use super::worker::STARTUP_DELAY;
use crate::Db;
use crate::core::{Core, MemoInput};
use crate::events::CoreEvent;
use crate::model::MemoSyncState;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::time::Instant;

// ------------------------------------------------------------------ The rules, on stats

/// A wall clock far behind every modification time: no file is old enough to settle by its age.
const NO_AGE: i64 = 0;

fn view(files: &[(&str, u64, i64)]) -> DiskView {
    let stats = files.iter().map(|(p, size, mtime)| DiskStat { rel_path: (*p).into(), size: *size, mtime_ns: *mtime }).collect();
    DiskView { stats, complete: true, ..Default::default() }
}

fn indexed(files: &[(&str, u64, i64)]) -> LinkPoll {
    let mut l = LinkPoll::default();
    l.set_index(files.iter().map(|(p, s, m)| ((*p).to_string(), Some(i64::try_from(*s).unwrap()), Some(*m))).collect());
    l
}

fn ready(p: &Polled) -> Vec<&str> {
    p.ready.iter().map(String::as_str).collect()
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

#[test]
fn nothing_changed_is_nothing_to_do() {
    let mut l = indexed(&[("Budget.md", 100, 1), ("Recette.md", 80, 1)]);
    let p = l.poll(&view(&[("Budget.md", 100, 1), ("Recette.md", 80, 1)]), Instant::now(), NO_AGE);
    assert_eq!(p, Polled::default());
}

#[test]
fn a_change_is_ready_once_the_same_on_two_polls() {
    let t0 = Instant::now();
    let mut l = indexed(&[("Budget.md", 100, 1)]);
    let d = view(&[("Budget.md", 120, 2)]);
    assert!(l.poll(&d, t0, NO_AGE).ready.is_empty(), "seen once: it may still be written");
    assert_eq!(ready(&l.poll(&d, t0 + POLL_INTERVAL, NO_AGE)), vec!["Budget.md"]);
}

#[test]
fn a_change_older_than_a_second_is_ready_at_once() {
    let mtime = 1_000_000_000_000;
    let mut l = indexed(&[("Budget.md", 100, 1)]);
    let d = view(&[("Budget.md", 120, mtime)]);
    assert!(l.poll(&d, Instant::now(), mtime + 500_000_000).ready.is_empty(), "half a second old");
    let mut l = indexed(&[("Budget.md", 100, 1)]);
    assert_eq!(ready(&l.poll(&d, Instant::now(), mtime + 2_000_000_000)), vec!["Budget.md"]);
    // A modification time ahead of the clock (another computer's) settles by two polls only.
    let mut l = indexed(&[("Budget.md", 100, 1)]);
    assert!(l.poll(&d, Instant::now(), mtime - 2_000_000_000).ready.is_empty());
}

#[test]
fn a_file_still_changing_is_never_ready() {
    let t0 = Instant::now();
    let mut l = LinkPoll::default();
    l.set_index(vec![]);
    for (i, size) in [100u64, 200, 300].into_iter().enumerate() {
        let at = t0 + POLL_INTERVAL * u32::try_from(i).unwrap();
        let p = l.poll(&view(&[("Compte rendu.md", size, i64::try_from(size).unwrap())]), at, NO_AGE);
        assert!(p.ready.is_empty(), "poll {i}");
    }
    let p = l.poll(&view(&[("Compte rendu.md", 300, 300)]), t0 + POLL_INTERVAL * 3, NO_AGE);
    assert_eq!(ready(&p), vec!["Compte rendu.md"]);
}

#[test]
fn a_file_gone_is_removed_after_its_grace() {
    let t0 = Instant::now();
    let mut l = indexed(&[("Budget.md", 100, 1), ("Recette.md", 80, 1)]);
    let d = view(&[("Recette.md", 80, 1)]);
    let p = l.poll(&d, t0, NO_AGE);
    assert_eq!((p.ready.len(), p.gone_later.clone()), (0, vec!["Budget.md".to_string()]));
    assert!(l.poll(&d, t0 + DELETE_GRACE - Duration::from_millis(1), NO_AGE).ready.is_empty());
    assert_eq!(ready(&l.poll(&d, t0 + DELETE_GRACE, NO_AGE)), vec!["Budget.md"]);
}

#[test]
fn a_file_back_within_its_grace_is_a_change_not_a_removal() {
    let t0 = Instant::now();
    let files = [("Budget.md", 100, 1), ("Recette.md", 80, 1)];
    let mut l = indexed(&files);
    let without = view(&[("Recette.md", 80, 1)]);
    assert_eq!(l.poll(&without, t0, NO_AGE).gone_later, vec!["Budget.md".to_string()]);
    // Written again (an editor that deletes then writes): a change, read once settled.
    let back = view(&[("Budget.md", 130, 3), ("Recette.md", 80, 1)]);
    assert_eq!(l.poll(&back, t0 + POLL_INTERVAL, NO_AGE), Polled::default());
    assert_eq!(l.poll(&back, t0 + POLL_INTERVAL * 2, NO_AGE).ready, vec!["Budget.md".to_string()]);
    // Back as it was: nothing at all.
    let mut l = indexed(&files);
    l.poll(&without, t0, NO_AGE);
    assert_eq!(l.poll(&view(&files), t0 + POLL_INTERVAL, NO_AGE), Polled::default());
    assert_eq!(l.poll(&view(&files), t0 + POLL_INTERVAL * 2, NO_AGE), Polled::default());
}

#[test]
fn an_incomplete_walk_counts_no_file_gone() {
    let t0 = Instant::now();
    let mut l = indexed(&[("Budget.md", 100, 1), ("Recette.md", 80, 1)]);
    let mut d = view(&[("Recette.md", 80, 1)]);
    d.complete = false;
    for i in 0..10 {
        assert_eq!(l.poll(&d, t0 + POLL_INTERVAL * i, NO_AGE), Polled::default());
    }
}

#[test]
fn files_still_changing_hold_the_removals_back() {
    let t0 = Instant::now();
    let mut l = indexed(&[("Budget.md", 100, 1)]);
    let mut size = 10;
    let mut at = t0;
    // Budget.md gone while another file keeps being written: maybe its new name, still written.
    while at.duration_since(t0) < DELETE_MAX_WAIT {
        size += 10;
        let p = l.poll(&view(&[("Brouillon.md", size, i64::try_from(size).unwrap())]), at, NO_AGE);
        assert!(p.ready.is_empty(), "{:?}", at.duration_since(t0));
        assert_eq!(p.gone_later, vec!["Budget.md".to_string()]);
        at += POLL_INTERVAL;
    }
    let p = l.poll(&view(&[("Brouillon.md", size + 10, 1)]), at, NO_AGE);
    assert_eq!(ready(&p), vec!["Budget.md"], "held back {DELETE_MAX_WAIT:?} at most");
}

#[test]
fn a_file_a_pass_could_not_sync_is_not_read_again_until_it_changes() {
    let t0 = Instant::now();
    let mut polls = Polls::default();
    polls.link(1).set_index(vec![]);
    let big = DiskStat { rel_path: "Énorme.md".into(), size: 3_000_000, mtime_ns: 5 };
    polls.passed(1, std::slice::from_ref(&big), t0);
    polls.link(1).set_index(vec![]);
    let d = view(&[("Énorme.md", 3_000_000, 5)]);
    for i in 0..3 {
        assert_eq!(polls.link(1).poll(&d, t0 + POLL_INTERVAL * i, NO_AGE), Polled::default());
    }
    let d = view(&[("Énorme.md", 2_000, 6)]);
    assert!(polls.link(1).poll(&d, t0 + POLL_INTERVAL * 3, NO_AGE).ready.is_empty());
    assert_eq!(ready(&polls.link(1).poll(&d, t0 + POLL_INTERVAL * 4, NO_AGE)), vec!["Énorme.md"]);
}

#[test]
fn a_missing_folder_is_told() {
    let mut l = indexed(&[("Budget.md", 100, 1)]);
    let p = l.poll(&DiskView { root_missing: true, ..Default::default() }, Instant::now(), NO_AGE);
    assert!(p.root_missing && p.ready.is_empty() && p.gone_later.is_empty());
}

// ------------------------------------------------------------------ Polls of a linked folder

struct Vault {
    core: Core,
    project: i64,
    budget: i64,
    link: i64,
    _dir: tempfile::TempDir,
    root: PathBuf,
    t0: Instant,
    walks: Arc<AtomicUsize>,
}

fn note(core: &Core, title: &str, body: &str, project: i64) -> i64 {
    let input = MemoInput { title: Some(title.into()), body: Some(body.into()), project_id: Some(Some(project)), ..Default::default() };
    core.create_memo(input).unwrap().id
}

/// Project « Cygne » with « Budget », « Recette » and `more` other notes, linked to a vault and
/// synced once.
fn vault_with(more: usize) -> Vault {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let project = core.create_project("Cygne").unwrap().project.id;
    let budget = note(&core, "Budget", "Trois postes à revoir.\n", project);
    note(&core, "Recette", "Liste des tests.\n", project);
    for i in 0..more {
        note(&core, &format!("Point {i}"), &format!("Sujet {i} de la semaine.\n"), project);
    }
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&root).unwrap();
    let link = core.db().insert_sync_link(&root.to_string_lossy(), Some(project), None).unwrap();
    core.reconcile_link(link, &Scope::All).unwrap();
    let walks = Arc::new(AtomicUsize::new(0));
    let counter = walks.clone();
    probe::on_walk(&root, move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    Vault { core, project, budget, link, _dir: dir, root, t0: Instant::now(), walks }
}

fn vault() -> Vault {
    vault_with(0)
}

impl Vault {
    /// One poll `after` the vault's start, no file old enough to settle by its age.
    fn poll(&self, after: Duration) -> usize {
        let at = self.t0 + after;
        poll_links(&self.core, &|| (at, NO_AGE)).1
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn put(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// The synced file `rel` with another body, its front matter kept.
    fn with_body(&self, rel: &str, body: &str) -> String {
        let text = self.read(rel);
        let end = text[4..].find("\n---\n").unwrap() + 4 + 5;
        format!("{}{body}", &text[..end])
    }

    fn body(&self, id: i64) -> String {
        self.core.memo(id).unwrap().body
    }

    fn reads(&self) -> usize {
        probe::reads(&self.root)
    }

    fn link_row(&self) -> crate::db::memo_sync::LinkRow {
        self.core.db().sync_link(self.link).unwrap().unwrap()
    }

    fn trashed(&self) -> usize {
        self.core.list_trashed_memos(None, None).unwrap().memos.len()
    }

    fn titles(&self) -> Vec<String> {
        let f = crate::model::MemoFilter { project_id: Some(self.project), limit: Some(500), ..Default::default() };
        let mut v: Vec<String> = self.core.list_memo_summaries(&f).unwrap().memos.into_iter().map(|m| m.title).collect();
        v.sort();
        v
    }
}

#[test]
fn an_edit_on_disk_reaches_the_note_once_settled() {
    let v = vault();
    v.put("Budget.md", &v.with_body("Budget.md", "Trois postes à revoir, puis un quatrième.\n"));
    let reads = v.reads();
    assert_eq!(v.poll(secs(0)), 0);
    assert_eq!(v.reads(), reads, "not read while it may still be written");
    assert_eq!(v.body(v.budget), "Trois postes à revoir.\n");
    assert_eq!(v.poll(POLL_INTERVAL), 1);
    assert_eq!(v.body(v.budget), "Trois postes à revoir, puis un quatrième.\n");
}

#[test]
fn an_edit_made_over_a_second_ago_is_applied_at_the_first_poll() {
    let v = vault();
    v.put("Budget.md", &v.with_body("Budget.md", "Modifié dans l'éditeur.\n"));
    assert_eq!(poll_links(&v.core, &|| (v.t0, i64::MAX)).1, 1);
    assert_eq!(v.body(v.budget), "Modifié dans l'éditeur.\n");
}

#[test]
fn a_new_file_becomes_a_note_with_its_id_written_back() {
    let v = vault();
    v.put("Idées.md", "Trois pistes pour le prototype.\n");
    v.poll(secs(0));
    assert_eq!(v.poll(POLL_INTERVAL), 1);
    assert!(v.titles().contains(&"Idées".to_string()));
    let text = v.read("Idées.md");
    assert!(super::format::parse_file(text.as_bytes()).uid.is_some(), "{text}");
    // Its id written back is Khairan's own write: no change seen after it.
    let reads = v.reads();
    for i in 2..5 {
        assert_eq!(v.poll(POLL_INTERVAL * i), 0);
    }
    assert_eq!(v.reads(), reads);
}

#[test]
fn a_file_written_in_chunks_is_read_once_after_it_settles() {
    let v = vault();
    let reads = v.reads();
    let last_sync = v.link_row().last_sync_at;
    let chunks = ["# Compte rendu\n", "Premier point : le budget.\n", "Second point : la recette.\n"];
    let mut text = String::new();
    for (i, chunk) in chunks.iter().enumerate() {
        text.push_str(chunk);
        v.put("Compte rendu.md", &text);
        assert_eq!(v.poll(POLL_INTERVAL * u32::try_from(i).unwrap()), 0, "chunk {i}");
    }
    assert_eq!(v.reads(), reads, "never read while it grows");
    assert_eq!(v.link_row().last_sync_at, last_sync, "no pass while it grows");
    assert_eq!(v.poll(POLL_INTERVAL * 3), 1);
    let id = v.core.list_memo_summaries(&Default::default()).unwrap().memos.into_iter().find(|m| m.title == "Compte rendu").unwrap().id;
    assert_eq!(v.body(id), text);
    assert_eq!(v.titles().iter().filter(|t| t.starts_with("Compte rendu")).count(), 1, "one note");
}

#[test]
fn a_save_by_deleting_then_writing_is_an_edit_not_a_deletion() {
    let v = vault();
    let edited = v.with_body("Budget.md", "Réécrit par l'éditeur.\n");
    std::fs::remove_file(v.root.join("Budget.md")).unwrap();
    assert_eq!(v.poll(secs(0)), 0, "gone, within its grace");
    v.put("Budget.md", &edited);
    assert_eq!(v.poll(POLL_INTERVAL), 0, "back, still settling");
    assert_eq!(v.poll(POLL_INTERVAL * 2), 1);
    assert_eq!(v.body(v.budget), "Réécrit par l'éditeur.\n");
    // Then saved by writing a temporary file renamed over it (not Markdown: never looked at).
    let edited = v.with_body("Budget.md", "Enregistré par renommage, plus long.\n");
    std::fs::write(v.root.join("Budget.md.tmp"), edited).unwrap();
    std::fs::rename(v.root.join("Budget.md.tmp"), v.root.join("Budget.md")).unwrap();
    v.poll(POLL_INTERVAL * 3);
    assert_eq!(v.poll(POLL_INTERVAL * 4), 1);
    assert_eq!(v.body(v.budget), "Enregistré par renommage, plus long.\n");
    assert_eq!(v.trashed(), 0, "never trashed then restored");
}

#[test]
fn a_file_renamed_on_disk_renames_its_note() {
    let v = vault();
    std::fs::rename(v.root.join("Budget.md"), v.root.join("Budget 2027.md")).unwrap();
    v.poll(secs(0));
    assert_eq!(v.poll(POLL_INTERVAL), 2, "the new name and the old one, together");
    assert_eq!(v.core.memo(v.budget).unwrap().title, "Budget 2027");
    assert_eq!(v.trashed(), 0);
    assert_eq!(v.titles(), vec!["Budget 2027", "Recette"]);
}

#[test]
fn a_deletion_is_applied_after_its_grace() {
    let v = vault();
    std::fs::remove_file(v.root.join("Recette.md")).unwrap();
    assert_eq!(v.poll(secs(0)), 0);
    assert_eq!(v.trashed(), 0);
    assert_eq!(v.poll(POLL_INTERVAL), 1);
    assert_eq!(v.trashed(), 1);
    assert_eq!(v.titles(), vec!["Budget"]);
}

fn notifications(rx: &mut tokio::sync::broadcast::Receiver<CoreEvent>) -> Vec<String> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .filter_map(|e| match e {
            CoreEvent::Notify { body, .. } => Some(body),
            _ => None,
        })
        .collect()
}

#[test]
fn a_git_checkout_removing_thirty_files_pauses() {
    let v = vault_with(98);
    let mut rx = v.core.subscribe();
    for i in 0..30 {
        std::fs::remove_file(v.root.join(format!("Point {i}.md"))).unwrap();
    }
    v.poll(secs(0));
    v.poll(POLL_INTERVAL);
    let link = v.link_row();
    assert_eq!((link.state, link.pending_deletions), (MemoSyncState::PausedDeletions, 30));
    assert_eq!(v.trashed(), 0, "no trash storm");
    assert_eq!(v.titles().len(), 100);
    assert!(notifications(&mut rx).iter().any(|b| b.contains("30")), "the user is asked");
    // Paused: the folder is not walked again until the user chooses.
    let walks = v.walks.load(Ordering::SeqCst);
    v.poll(POLL_INTERVAL * 2);
    assert_eq!(v.walks.load(Ordering::SeqCst), walks);
}

#[test]
fn a_git_checkout_swapping_many_files_pauses_and_changes_nothing() {
    let v = vault_with(98);
    for i in 0..30 {
        std::fs::remove_file(v.root.join(format!("Point {i}.md"))).unwrap();
        v.put(&format!("Autre branche {i}.md"), &format!("Note {i} de l'autre branche.\n"));
    }
    for i in 30..40 {
        let rel = format!("Point {i}.md");
        v.put(&rel, &v.with_body(&rel, "Modifié sur l'autre branche, plus long.\n"));
    }
    v.poll(secs(0));
    v.poll(POLL_INTERVAL);
    assert_eq!(v.link_row().state, MemoSyncState::PausedDeletions);
    assert_eq!(v.trashed(), 0);
    let titles = v.titles();
    assert_eq!(titles.len(), 100, "nothing imported either");
    assert!(!titles.iter().any(|t| t.starts_with("Autre branche")));
}

#[test]
fn a_removal_spread_over_two_polls_counts_as_one() {
    let v = vault_with(98);
    for i in 0..15 {
        std::fs::remove_file(v.root.join(format!("Point {i}.md"))).unwrap();
    }
    v.poll(secs(0));
    for i in 15..30 {
        std::fs::remove_file(v.root.join(format!("Point {i}.md"))).unwrap();
    }
    v.poll(POLL_INTERVAL);
    let link = v.link_row();
    assert_eq!((link.state, link.pending_deletions), (MemoSyncState::PausedDeletions, 30));
    assert_eq!(v.trashed(), 0);
}

#[test]
fn own_writes_are_not_seen_as_changes() {
    let v = vault();
    // Polled already: what it knows of the folder is from before the sync's writes.
    assert_eq!(v.poll(secs(0)), 0);
    // Saved, renamed and trashed in Khairan, each written to the folder by the sync.
    v.core.update_memo(v.budget, MemoInput { body: Some("Écrit par Khairan.\n".into()), ..Default::default() }).unwrap();
    v.core.reconcile_link(v.link, &Scope::Notes(vec![v.budget])).unwrap();
    v.core.update_memo(v.budget, MemoInput { title: Some("Budget révisé".into()), ..Default::default() }).unwrap();
    v.core.reconcile_link(v.link, &Scope::Notes(vec![v.budget])).unwrap();
    let recette = v.core.list_memo_summaries(&Default::default()).unwrap().memos.into_iter().find(|m| m.title == "Recette").unwrap().id;
    v.core.delete_memo(recette).unwrap();
    v.core.reconcile_link(v.link, &Scope::Notes(vec![recette])).unwrap();
    assert!(v.read("Budget révisé.md").ends_with("---\nÉcrit par Khairan.\n"));
    assert!(!v.root.join("Recette.md").exists());
    let reads = v.reads();
    let last_sync = v.link_row().last_sync_at;
    for i in 1..5 {
        assert_eq!(v.poll(POLL_INTERVAL * i), 0, "poll {i}");
    }
    assert_eq!(v.reads(), reads, "no file read");
    assert_eq!(v.link_row().last_sync_at, last_sync, "no pass");
}

#[test]
fn a_poll_without_change_reads_no_file_and_touches_no_db() {
    let v = vault_with(20);
    let reads = v.reads();
    let link = v.link_row();
    let notes = v.core.list_memo_summaries(&Default::default()).unwrap().memos;
    let walks = v.walks.load(Ordering::SeqCst);
    for i in 0..5 {
        assert_eq!(v.poll(POLL_INTERVAL * i), 0);
    }
    assert_eq!(v.walks.load(Ordering::SeqCst), walks + 5, "walked at each poll");
    assert_eq!(v.reads(), reads);
    assert_eq!(v.link_row(), link);
    assert_eq!(v.core.list_memo_summaries(&Default::default()).unwrap().memos, notes);
}

#[test]
fn a_poll_holds_no_connection_while_walking() {
    let v = vault();
    let db = v.core.db().clone();
    let held = Arc::new(AtomicBool::new(false));
    let walks = Arc::new(AtomicUsize::new(0));
    let (h, w) = (held.clone(), walks.clone());
    probe::on_walk(&v.root, move || {
        w.fetch_add(1, Ordering::SeqCst);
        if !db.connection_free() {
            h.store(true, Ordering::SeqCst);
        }
    });
    v.put("Budget.md", &v.with_body("Budget.md", "Modifié pendant que Khairan tourne.\n"));
    v.poll(secs(0));
    assert_eq!(v.poll(POLL_INTERVAL), 1);
    // Two polls and the pass they started: three walks, none with the connection held.
    assert_eq!(walks.load(Ordering::SeqCst), 3);
    assert!(!held.load(Ordering::SeqCst));
}

#[test]
fn a_paused_link_is_not_polled() {
    let v = vault();
    v.core.db().set_sync_link_state(v.link, MemoSyncState::PausedDeletions, 3, None, &[]).unwrap();
    v.put("Budget.md", &v.with_body("Budget.md", "Modifié pendant la pause.\n"));
    let walks = v.walks.load(Ordering::SeqCst);
    for i in 0..3 {
        assert_eq!(v.poll(POLL_INTERVAL * i), 0);
    }
    assert_eq!(v.walks.load(Ordering::SeqCst), walks, "not walked");
    assert_eq!(v.body(v.budget), "Trois postes à revoir.\n");
}

#[test]
fn a_missing_folder_is_not_polled_until_it_is_back() {
    let v = vault();
    let saved = v.read("Budget.md");
    let recette = v.read("Recette.md");
    std::fs::remove_dir_all(&v.root).unwrap();
    // Gone: a full pass is asked (it pauses the link as missing), nothing trashed.
    assert_eq!(v.poll(secs(0)), 0);
    v.core.reconcile_link(v.link, &Scope::All).unwrap();
    assert_eq!(v.link_row().state, MemoSyncState::Missing);
    let walks = v.walks.load(Ordering::SeqCst);
    for i in 1..4 {
        v.poll(POLL_INTERVAL * i);
    }
    assert_eq!(v.walks.load(Ordering::SeqCst), walks, "only its place looked at");
    assert_eq!(v.trashed(), 0);
    // Back (a drive mounted again): the poll asks a full pass, then polls it again.
    v.put("Budget.md", &saved);
    v.put("Recette.md", &recette);
    v.poll(POLL_INTERVAL * 4);
    v.core.reconcile_link(v.link, &Scope::All).unwrap();
    assert_eq!(v.link_row().state, MemoSyncState::Active);
    v.put("Budget.md", &v.with_body("Budget.md", "De retour, puis modifié.\n"));
    v.poll(POLL_INTERVAL * 5);
    assert_eq!(v.poll(POLL_INTERVAL * 6), 1);
    assert_eq!(v.body(v.budget), "De retour, puis modifié.\n");
    assert_eq!(v.trashed(), 0);
}

#[test]
fn an_unlinked_folder_is_not_polled() {
    let v = vault();
    v.poll(secs(0));
    v.core.unlink_memo_folder(v.link).unwrap();
    v.put("Budget.md", &v.with_body("Budget.md", "Modifié après avoir délié.\n"));
    let walks = v.walks.load(Ordering::SeqCst);
    for i in 1..4 {
        assert_eq!(v.poll(POLL_INTERVAL * i), 0);
    }
    assert_eq!(v.walks.load(Ordering::SeqCst), walks);
    assert_eq!(v.body(v.budget), "Trois postes à revoir.\n");
}

// ------------------------------------------------------------------ Review fixes (#1273)

/// The files of the vault, sorted.
fn md_files(v: &Vault) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(&v.root)
        .unwrap()
        .filter_map(|e| {
            let n = e.unwrap().file_name().to_string_lossy().into_owned();
            n.ends_with(".md").then_some(n)
        })
        .collect();
    files.sort();
    files
}

/// Removes `per_poll` files of a vault of 200 before each poll, until all are gone, then polls a
/// little more.
fn trickle(v: &Vault, per_poll: usize) {
    let files = md_files(v);
    let mut t = Duration::ZERO;
    for chunk in files.chunks(per_poll) {
        for f in chunk {
            std::fs::remove_file(v.root.join(f)).unwrap();
        }
        v.poll(t);
        t += POLL_INTERVAL;
        if v.link_row().state != MemoSyncState::Active {
            break;
        }
    }
    for _ in 0..3 {
        v.poll(t);
        t += POLL_INTERVAL;
    }
}

#[test]
fn a_removal_trickling_ten_files_per_poll_pauses_before_the_threshold() {
    let v = vault_with(198);
    trickle(&v, 10);
    assert_eq!(v.link_row().state, MemoSyncState::PausedDeletions);
    // More than 20 files and more than 20 % of 200 (40) pause: never more than 40 trashed.
    assert!(v.trashed() <= 40, "{} trashed", v.trashed());
    assert!(v.titles().len() >= 160);
}

#[test]
fn a_removal_trickling_fifteen_files_per_poll_pauses_before_the_threshold() {
    let v = vault_with(198);
    trickle(&v, 15);
    assert_eq!(v.link_row().state, MemoSyncState::PausedDeletions);
    assert!(v.trashed() <= 40, "{} trashed", v.trashed());
}

#[test]
fn trashes_count_for_the_guard_ten_minutes_only() {
    let t0 = Instant::now();
    let mut polls = Polls::default();
    polls.record_trashes(1, 15, t0);
    polls.record_trashes(1, 10, t0 + secs(60));
    assert_eq!(polls.recent_trashes(1, t0 + secs(120)), 25);
    assert_eq!(polls.recent_trashes(1, t0 + TRASH_WINDOW + secs(1)), 10);
    assert_eq!(polls.recent_trashes(2, t0), 0);
    polls.reset_trashes(1);
    assert_eq!(polls.recent_trashes(1, t0 + secs(120)), 0);
}

#[test]
fn a_file_its_pass_left_alone_is_not_passed_again_until_it_changes() {
    let v = vault();
    // Edited on disk while its note moved to a project that is not linked: the pass leaves it.
    let other = v.core.create_project("Héron").unwrap().project.id;
    v.put("Budget.md", &v.with_body("Budget.md", "Modifié sur le disque.\n"));
    v.core.move_memo(v.budget, None, Some(other)).unwrap();
    let counts: Vec<usize> = (0..6u32).map(|i| v.poll(POLL_INTERVAL * i)).collect();
    assert_eq!(counts, vec![0, 1, 0, 0, 0, 0], "one pass, then nothing");
    // Six polls and one pass: seven walks, never a pass every 5 s.
    assert_eq!(v.walks.load(Ordering::SeqCst), 7);
    // Changed again: passed again.
    v.put("Budget.md", &v.with_body("Budget.md", "Modifié encore une fois, plus longuement.\n"));
    v.poll(POLL_INTERVAL * 6);
    assert_eq!(v.poll(POLL_INTERVAL * 7), 1);
}

#[cfg(unix)]
#[test]
fn a_file_unreadable_for_a_moment_is_read_again_later() {
    use std::os::unix::fs::PermissionsExt;
    let v = vault();
    v.put("Idées.md", "Trois pistes pour le prototype.\n");
    let path = v.root.join("Idées.md");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&path).is_ok() {
        // Running as root reads it anyway: nothing to check then.
        return;
    }
    v.poll(secs(0));
    assert_eq!(v.poll(POLL_INTERVAL), 1);
    assert!(!v.titles().contains(&"Idées".to_string()), "unreadable: not imported");
    // Readable again, its size and time unchanged (only its permissions changed).
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    for i in 2..6 {
        assert_eq!(v.poll(POLL_INTERVAL * i), 0);
    }
    // Tried again after a while.
    v.poll(super::poll::RETRY_AFTER + POLL_INTERVAL * 2);
    assert_eq!(v.poll(super::poll::RETRY_AFTER + POLL_INTERVAL * 3), 1);
    assert!(v.titles().contains(&"Idées".to_string()));
}

#[test]
fn a_poll_without_its_index_reports_nothing() {
    let v = vault_with(5);
    v.poll(secs(0));
    // A pass in another thread drops the index between its read and the comparison.
    let d = super::disk::walk(&v.root);
    let polls = &v.core.inner.memo_sync.polls;
    polls.lock().unwrap().passed(v.link, &[], v.t0);
    let p = polls.lock().unwrap().link(v.link).poll(&d, v.t0 + POLL_INTERVAL, i64::MAX);
    assert_eq!(p, Polled::default(), "not every file taken for new");
    assert_eq!(v.poll(POLL_INTERVAL * 2), 0);
}

#[test]
fn passes_of_one_link_never_overlap() {
    let v = vault();
    let inside = Arc::new(AtomicUsize::new(0));
    let overlapped = Arc::new(AtomicBool::new(false));
    let (i, o) = (inside.clone(), overlapped.clone());
    probe::on_walk(&v.root, move || {
        if i.fetch_add(1, Ordering::SeqCst) > 0 {
            o.store(true, Ordering::SeqCst);
        }
        std::thread::sleep(Duration::from_millis(50));
        i.fetch_sub(1, Ordering::SeqCst);
    });
    // The background loop's pass and a resume asked by the user, at once.
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| v.core.reconcile_link(v.link, &Scope::All).unwrap());
        }
    });
    assert!(!overlapped.load(Ordering::SeqCst));
}

#[test]
fn the_clock_is_read_for_each_link_just_before_its_walk() {
    let v = vault();
    let hublot = v.core.create_project("Hublot").unwrap().project.id;
    note(&v.core, "Plan", "Les jalons.\n", hublot);
    let other = v._dir.path().join("Autre coffre");
    std::fs::create_dir_all(&other).unwrap();
    let other = std::fs::canonicalize(other).unwrap();
    let link = v.core.db().insert_sync_link(&other.to_string_lossy(), Some(hublot), None).unwrap();
    v.core.reconcile_link(link, &Scope::All).unwrap();
    let reads = AtomicUsize::new(0);
    let clock = || {
        reads.fetch_add(1, Ordering::SeqCst);
        (v.t0, NO_AGE)
    };
    poll_links(&v.core, &clock);
    assert_eq!(reads.load(Ordering::SeqCst), 2, "once per link walked");
}

#[test]
fn an_empty_mount_point_trashes_nothing_and_resumes_when_mounted() {
    let v = vault_with(8);
    let save = tempfile::tempdir().unwrap();
    let names = md_files(&v);
    for n in &names {
        std::fs::rename(v.root.join(n), save.path().join(n)).unwrap();
    }
    // The poll sees no file left: a full pass is asked, nothing counted gone.
    v.poll(secs(0));
    v.poll(POLL_INTERVAL);
    assert_eq!(v.trashed(), 0);
    // That full pass: missing, not ten notes to the trash.
    v.core.reconcile_link(v.link, &Scope::All).unwrap();
    assert_eq!(v.link_row().state, MemoSyncState::Missing);
    assert_eq!(v.trashed(), 0);
    for i in 2..5u32 {
        v.poll(POLL_INTERVAL * i);
    }
    // Mounted again: the next full pass finds every file in place.
    for n in &names {
        std::fs::rename(save.path().join(n), v.root.join(n)).unwrap();
    }
    v.poll(POLL_INTERVAL * 5);
    v.core.reconcile_link(v.link, &Scope::All).unwrap();
    assert_eq!(v.link_row().state, MemoSyncState::Active);
    for i in 6..9u32 {
        assert_eq!(v.poll(POLL_INTERVAL * i), 0);
    }
    assert_eq!((v.trashed(), md_files(&v).len(), v.titles().len()), (0, 10, 10));
}

// ------------------------------------------------------------------ The background loop

impl Vault {
    /// Starts the loop, this process owning the heartbeat or not, and lets the start-up check run.
    async fn start(&self, owner: bool) {
        self.core.inner.owns_heartbeat.store(owner, Ordering::SeqCst);
        super::spawn(self.core.inner.clone());
        tokio::time::sleep(STARTUP_DELAY + Duration::from_millis(100)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_app_picks_up_a_disk_edit_while_it_runs() {
    let v = vault();
    v.start(true).await;
    v.put("Budget.md", &v.with_body("Budget.md", "Modifié dans Obsidian.\n"));
    // One poll to see it, the next to find it settled (or the first, when it is old enough).
    tokio::time::sleep(POLL_INTERVAL * 2 + secs(1)).await;
    assert_eq!(v.body(v.budget), "Modifié dans Obsidian.\n");
    v.core.shutdown();
}

#[tokio::test(start_paused = true)]
async fn only_the_heartbeat_owner_polls() {
    let v = vault();
    v.start(false).await;
    v.put("Budget.md", &v.with_body("Budget.md", "Modifié pendant que la CLI tourne.\n"));
    let walks = v.walks.load(Ordering::SeqCst);
    tokio::time::sleep(secs(30)).await;
    assert_eq!(v.walks.load(Ordering::SeqCst), walks, "a second core never walks the folders");
    assert_eq!(v.body(v.budget), "Trois postes à revoir.\n");
    v.core.inner.owns_heartbeat.store(true, Ordering::SeqCst);
    tokio::time::sleep(POLL_INTERVAL * 3 + secs(1)).await;
    assert_eq!(v.body(v.budget), "Modifié pendant que la CLI tourne.\n");
    v.core.shutdown();
}

#[tokio::test(start_paused = true)]
async fn the_poll_stops_when_the_app_quits() {
    let v = vault();
    v.start(true).await;
    tokio::time::sleep(POLL_INTERVAL * 2).await;
    assert!(v.walks.load(Ordering::SeqCst) > 0, "polled while it ran");
    assert!(v.core.shutdown_and_wait(secs(5)).await);
    let walks = v.walks.load(Ordering::SeqCst);
    v.put("Budget.md", &v.with_body("Budget.md", "Modifié après la fermeture.\n"));
    tokio::time::sleep(secs(60)).await;
    assert_eq!(v.walks.load(Ordering::SeqCst), walks);
    assert_eq!(v.body(v.budget), "Trois postes à revoir.\n");
}
