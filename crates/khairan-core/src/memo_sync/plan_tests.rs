#![cfg(test)]
//! The reconcile planner: one test per rule (pure: snapshots and disk views built by hand, made-up
//! titles).

use super::format::DiskNote;
use super::plan::*;
use crate::db::memo_sync::{LinkRow, ScopeNote, SyncRow};
use crate::model::{MemoFolder, MemoSyncState};

const LINK: i64 = 1;

fn uid(n: i64) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

fn link() -> LinkRow {
    LinkRow {
        id: LINK,
        project_id: Some(7),
        folder_id: None,
        dir: "/home/demo/Coffre".into(),
        state: MemoSyncState::Active,
        pending_deletions: 0,
        last_sync_at: Some("2026-03-12T10:00:00+01:00".into()),
        last_error: None,
        file_errors: vec![],
    }
}

fn note(id: i64, title: &str, revision: i64) -> ScopeNote {
    ScopeNote {
        id,
        uid: Some(uid(id)),
        revision,
        title: title.into(),
        display_title: title.into(),
        folder_id: None,
        secret: false,
        deleted: false,
        gone: false,
        updated_at: "2026-03-12T10:00:00+01:00".into(),
    }
}

fn row(memo: i64, rel: &str, revision: i64, title: &str) -> SyncRow {
    SyncRow {
        memo_id: memo,
        link_id: LINK,
        rel_path: Some(rel.into()),
        disk_sha256: Some(format!("sha-{rel}")),
        disk_size: Some(100),
        disk_mtime_ns: Some(1),
        note_sha256: Some("n".into()),
        synced_revision: revision,
        synced_title: title.into(),
        ..Default::default()
    }
}

fn stat(rel: &str) -> DiskStat {
    DiskStat { rel_path: rel.into(), size: 100, mtime_ns: 1 }
}

fn changed(rel: &str) -> DiskStat {
    DiskStat { rel_path: rel.into(), size: 120, mtime_ns: 2 }
}

fn read(rel: &str, sha: &str, id: Option<i64>, body: &str) -> ReadFile {
    ReadFile {
        rel_path: rel.into(),
        sha256: sha.into(),
        note: Ok(DiskNote { uid: id.map(uid), body: body.into(), has_front_matter: id.is_some(), ..Default::default() }),
    }
}

fn snapshot(notes: Vec<ScopeNote>, rows: Vec<SyncRow>) -> Snapshot {
    Snapshot {
        link: link(),
        notes,
        rows,
        folders: vec![],
        elsewhere: Default::default(),
        origins: Default::default(),
        deletions_confirmed: false,
        recently_trashed: 0,
    }
}

fn view(stats: Vec<DiskStat>) -> DiskView {
    DiskView { stats, complete: true, ..Default::default() }
}

/// A linked project of `n` notes, each with its file, all in step.
fn fixture(n: i64) -> (Snapshot, DiskView) {
    let notes = (1..=n).map(|i| note(i, &format!("Note {i}"), 1)).collect();
    let rows = (1..=n).map(|i| row(i, &format!("Note {i}.md"), 1, &format!("Note {i}"))).collect();
    let stats = (1..=n).map(|i| stat(&format!("Note {i}.md"))).collect();
    (snapshot(notes, rows), view(stats))
}

fn trashes(p: &Plan) -> usize {
    p.actions.iter().filter(|a| matches!(a, Action::Trash { .. })).count()
}

#[test]
fn nothing_changed_plans_nothing() {
    let (s, d) = fixture(3);
    assert!(files_to_read(&s, &d, &Scope::All).is_empty());
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(p.actions, vec![]);
    assert_eq!(p.pause, None);
}

#[test]
fn a_saved_note_is_written_and_nothing_else() {
    let (mut s, d) = fixture(3);
    s.notes[1].revision = 2;
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(p.actions, vec![Action::Write { memo: 2, rel_path: "Note 2.md".into() }]);
    // The same through a pass for that note only.
    assert_eq!(plan(&s, &d, &[], &Scope::Notes(vec![2])).actions, p.actions);
    assert_eq!(plan(&s, &d, &[], &Scope::Notes(vec![1])).actions, vec![]);
}

#[test]
fn a_renamed_note_moves_its_file() {
    let mut s = snapshot(vec![note(1, "Budget Q3", 2)], vec![row(1, "Budget.md", 1, "Budget")]);
    s.notes[0].revision = 2;
    let d = view(vec![stat("Budget.md")]);
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(
        p.actions,
        vec![
            Action::Move { memo: 1, from: "Budget.md".into(), to: "Budget Q3.md".into() },
            Action::Write { memo: 1, rel_path: "Budget Q3.md".into() }
        ]
    );
}

#[test]
fn a_note_whose_title_is_unchanged_keeps_its_users_file_name() {
    let s = snapshot(vec![note(1, "Budget Q3", 2)], vec![row(1, "budget-q3.md", 1, "Budget Q3")]);
    let d = view(vec![stat("budget-q3.md")]);
    assert_eq!(plan(&s, &d, &[], &Scope::All).actions, vec![Action::Write { memo: 1, rel_path: "budget-q3.md".into() }]);
}

#[test]
fn a_file_renamed_on_disk_keeps_its_note() {
    let s = snapshot(vec![note(1, "Budget", 1)], vec![row(1, "Budget.md", 1, "Budget")]);
    let d = view(vec![stat("Notes/Budget Q3.md")]);
    assert_eq!(files_to_read(&s, &d, &Scope::All), vec!["Notes/Budget Q3.md".to_string()]);
    let r = read("Notes/Budget Q3.md", "sha-Budget.md", Some(1), "x");
    let p = plan(&s, &d, &[r], &Scope::All);
    assert_eq!(
        p.actions,
        vec![
            Action::ApplyDisk { memo: 1, rel_path: "Notes/Budget Q3.md".into(), base_revision: 1 },
            Action::MoveNote { memo: 1, dir: "Notes".into() }
        ]
    );
    assert_eq!(trashes(&p), 0);
}

#[test]
fn both_sides_changed_is_a_conflict() {
    let (mut s, mut d) = fixture(2);
    s.notes[0].revision = 2;
    d.stats[0] = changed("Note 1.md");
    assert_eq!(files_to_read(&s, &d, &Scope::All), vec!["Note 1.md".to_string()]);
    let r = read("Note 1.md", "new", Some(1), "disque");
    assert_eq!(plan(&s, &d, &[r], &Scope::All).actions, vec![Action::Conflict { memo: 1, rel_path: "Note 1.md".into() }]);
    // A file touched but not changed is no edit.
    let r = read("Note 1.md", "sha-Note 1.md", Some(1), "disque");
    assert_eq!(plan(&s, &d, &[r], &Scope::All).actions, vec![Action::Write { memo: 1, rel_path: "Note 1.md".into() }]);
}

#[test]
fn a_disk_edit_alone_is_applied() {
    let (s, mut d) = fixture(2);
    d.stats[1] = changed("Note 2.md");
    let r = read("Note 2.md", "new", Some(2), "disque");
    assert_eq!(
        plan(&s, &d, &[r], &Scope::All).actions,
        vec![Action::ApplyDisk { memo: 2, rel_path: "Note 2.md".into(), base_revision: 1 }]
    );
}

#[test]
fn a_trashed_note_removes_its_unchanged_file() {
    let (mut s, d) = fixture(2);
    s.notes[0].deleted = true;
    s.notes[0].revision = 2;
    assert_eq!(
        plan(&s, &d, &[], &Scope::All).actions,
        vec![Action::Remove { memo: 1, rel_path: "Note 1.md".into(), to_trash: true, keep_row: true }]
    );
}

#[test]
fn a_disk_edit_wins_over_a_trash_in_khairan() {
    let (mut s, mut d) = fixture(2);
    s.notes[0].deleted = true;
    s.notes[0].revision = 2;
    d.stats[0] = changed("Note 1.md");
    let r = read("Note 1.md", "new", Some(1), "disque");
    assert_eq!(plan(&s, &d, &[r], &Scope::All).actions, vec![Action::Restore { memo: 1, rel_path: "Note 1.md".into(), apply_disk: true }]);
}

#[test]
fn the_file_of_a_note_another_device_deleted_goes_unless_it_was_changed() {
    let (mut s, mut d) = fixture(3);
    s.notes[1] = ScopeNote { deleted: true, gone: true, ..note(2, "Note 2", 1) };
    let removed = vec![Action::Remove { memo: 2, rel_path: "Note 2.md".into(), to_trash: true, keep_row: false }];
    for scope in [Scope::All, Scope::Notes(vec![2]), Scope::Paths { paths: vec!["Note 2.md".into()], gone_later: vec![] }] {
        assert_eq!(plan(&s, &d, &[], &scope).actions, removed, "{scope:?}");
    }
    // Changed since: a note again, under its id. A copy of it is another one.
    d.stats[1] = changed("Note 2.md");
    d.stats.push(changed("Note 2 bis.md"));
    let files = [read("Note 2.md", "sha-2b", Some(2), "Texte"), read("Note 2 bis.md", "sha-Note 2.md", Some(2), "Texte")];
    assert_eq!(files_to_read(&s, &d, &Scope::Notes(vec![2])), ["Note 2.md"]);
    let import = |rel: &str, id: Option<i64>| Action::Import { rel_path: rel.into(), uid: id.map(uid) };
    assert_eq!(plan(&s, &d, &files[..1], &Scope::Notes(vec![2])).actions, [import("Note 2.md", Some(2))]);
    assert_eq!(plan(&s, &d, &files, &Scope::All).actions, [import("Note 2 bis.md", None), import("Note 2.md", Some(2))]);
    // Gone too: nothing is left of it, once the whole folder was seen.
    d.stats.truncate(3);
    d.stats.remove(1);
    let p = plan(&s, &d, &[], &Scope::Notes(vec![2]));
    assert_eq!((p.actions, p.needs_full), (vec![], true));
    assert_eq!(plan(&s, &DiskView { complete: false, ..d.clone() }, &[], &Scope::All).actions, []);
    assert_eq!(plan(&s, &d, &[], &Scope::All).actions, [Action::Forget { memo: 2 }]);
    // Another note's file is where it was: it is left there.
    d.stats.push(changed("Note 2.md"));
    let p = plan(&s, &d, &[read("Note 2.md", "sha-Note 3.md", Some(3), "Texte")], &Scope::All);
    assert!(p.actions.contains(&Action::Forget { memo: 2 }) && !p.actions.contains(&removed[0]), "{:?}", p.actions);
}

#[test]
fn a_folder_that_lost_the_files_of_deleted_notes_alone_is_not_missing() {
    let (mut s, mut d) = fixture(2);
    d.stats.clear();
    assert_eq!(plan(&s, &d, &[], &Scope::All).pause, Some(MemoSyncState::Missing));
    for n in &mut s.notes {
        (n.deleted, n.gone) = (true, true);
    }
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!((p.pause, p.actions.len()), (None, 2));
}

#[test]
fn a_removed_file_trashes_its_note() {
    let (s, mut d) = fixture(3);
    d.stats.remove(2);
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(p.actions, vec![Action::Trash { memo: 3 }]);
    // A note edited in Khairan meanwhile wins: its file is written again.
    let mut s = s;
    s.notes[2].revision = 2;
    assert_eq!(plan(&s, &d, &[], &Scope::All).actions, vec![Action::Write { memo: 3, rel_path: "Note 3.md".into() }]);
}

#[test]
fn a_copied_file_with_the_same_id_becomes_a_new_note() {
    let (s, mut d) = fixture(1);
    d.stats.push(stat("Note 1 copie.md"));
    let r = read("Note 1 copie.md", "sha-Note 1.md", Some(1), "x");
    let p = plan(&s, &d, &[r], &Scope::All);
    assert_eq!(p.actions, vec![Action::Import { rel_path: "Note 1 copie.md".into(), uid: None }]);
}

#[test]
fn a_new_file_is_imported_with_its_id() {
    let (s, mut d) = fixture(1);
    d.stats.push(stat("Idées.md"));
    let p = plan(&s, &d, &[read("Idées.md", "s", Some(99), "x"), read("Sans id.md", "t", None, "y")], &Scope::All);
    assert_eq!(p.actions, vec![Action::Import { rel_path: "Idées.md".into(), uid: Some(uid(99)) }]);
    // A pass for some notes never imports.
    assert!(files_to_read(&s, &d, &Scope::Notes(vec![1])).is_empty());
}

#[test]
fn a_new_note_in_khairan_gets_a_file_whose_name_is_free() {
    let (mut s, mut d) = fixture(1);
    s.notes.push(note(2, "Idées", 1));
    s.notes[1].uid = None;
    // A file of the user's already has that name: never overwritten.
    d.stats.push(stat("Idées.md"));
    let p = plan(&s, &d, &[read("Idées.md", "s", None, "x")], &Scope::All);
    assert_eq!(
        p.actions,
        vec![Action::Import { rel_path: "Idées.md".into(), uid: None }, Action::Write { memo: 2, rel_path: "Idées (2).md".into() }]
    );
}

#[test]
fn a_confidential_note_is_never_written_and_its_file_removed() {
    let (mut s, d) = fixture(2);
    s.notes[0].secret = true;
    s.notes[0].revision = 2;
    assert_eq!(
        plan(&s, &d, &[], &Scope::All).actions,
        vec![Action::Remove { memo: 1, rel_path: "Note 1.md".into(), to_trash: false, keep_row: true }]
    );
    // Without a file: nothing, and a new confidential note gets none.
    s.rows[0].rel_path = None;
    s.notes.push(ScopeNote { secret: true, ..note(3, "Secret", 1) });
    let d = view(vec![stat("Note 2.md")]);
    assert_eq!(plan(&s, &d, &[], &Scope::All).actions, vec![]);
    // A disk edit of its file is applied, then the file removed.
    let (mut s, mut d) = fixture(1);
    s.notes[0].secret = true;
    d.stats[0] = changed("Note 1.md");
    let r = read("Note 1.md", "new", Some(1), "x");
    assert_eq!(
        plan(&s, &d, &[r], &Scope::All).actions,
        vec![
            Action::ApplyDisk { memo: 1, rel_path: "Note 1.md".into(), base_revision: 1 },
            Action::Remove { memo: 1, rel_path: "Note 1.md".into(), to_trash: false, keep_row: true }
        ]
    );
}

#[test]
fn a_truncated_walk_deletes_nothing() {
    let (s, mut d) = fixture(3);
    d.stats.truncate(1);
    d.complete = false;
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(trashes(&p), 0);
    assert_eq!(p.actions, vec![]);
}

#[test]
fn twenty_one_files_gone_out_of_a_hundred_pauses() {
    let (s, mut d) = fixture(100);
    d.stats.truncate(79);
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(p.pause, Some(MemoSyncState::PausedDeletions));
    assert_eq!(p.pending_deletions, 21);
    assert_eq!(trashes(&p), 0);
    assert!(p.actions.is_empty());
    // The user chose to trash them: the same pass goes on.
    let s = Snapshot { deletions_confirmed: true, ..s };
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(p.pause, None);
    assert_eq!(trashes(&p), 21);
}

#[test]
fn twenty_files_gone_out_of_fifty_trashes_them() {
    let (s, mut d) = fixture(50);
    d.stats.truncate(30);
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(p.pause, None);
    assert_eq!(trashes(&p), 20);
}

#[test]
fn a_missing_root_pauses_and_plans_nothing() {
    let (s, _) = fixture(3);
    let d = DiskView { root_missing: true, ..Default::default() };
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(p.pause, Some(MemoSyncState::Missing));
    assert!(p.actions.is_empty());
}

#[test]
fn a_paused_link_plans_nothing() {
    for state in [MemoSyncState::PausedConfidential, MemoSyncState::PausedDeletions, MemoSyncState::Missing] {
        let (mut s, mut d) = fixture(3);
        s.link.state = state;
        s.notes[0].revision = 2;
        d.stats.pop();
        assert!(plan(&s, &d, &[], &Scope::All).actions.is_empty(), "{state:?}");
    }
}

#[test]
fn the_first_pass_matches_imported_files_by_origin() {
    let mut s = snapshot(vec![ScopeNote { uid: None, ..note(5, "Budget", 1) }], vec![]);
    s.link.last_sync_at = None;
    s.origins.insert("Budget.md".into(), (5, "sha-import".into(), "2026-03-12T10:00:00+01:00".into()));
    let d = view(vec![stat("Budget.md")]);
    assert_eq!(files_to_read(&s, &d, &Scope::All), vec!["Budget.md".to_string()]);
    let r = read("Budget.md", "sha-import", None, "x");
    let p = plan(&s, &d, std::slice::from_ref(&r), &Scope::All);
    assert_eq!(p.actions, vec![Action::Adopt { memo: 5, rel_path: "Budget.md".into() }]);
    // Only the file changed since: applied.
    let r2 = read("Budget.md", "sha-later", None, "x");
    assert_eq!(
        plan(&s, &d, &[r2], &Scope::All).actions,
        vec![Action::ApplyDisk { memo: 5, rel_path: "Budget.md".into(), base_revision: 1 }]
    );
    // Only the note changed since: its id, then its text.
    s.notes[0].updated_at = "2026-03-13T10:00:00+01:00".into();
    assert_eq!(
        plan(&s, &d, &[r], &Scope::All).actions,
        vec![Action::WriteId { memo: 5, rel_path: "Budget.md".into() }, Action::Write { memo: 5, rel_path: "Budget.md".into() }]
    );
    // Not on a later pass: a new note.
    s.link.last_sync_at = Some("2026-03-12T10:00:00+01:00".into());
    let p = plan(&s, &d, &[read("Budget.md", "sha-import", None, "x")], &Scope::All);
    assert!(p.actions.contains(&Action::Import { rel_path: "Budget.md".into(), uid: None }), "{:?}", p.actions);
}

#[test]
fn an_imported_file_changed_on_both_sides_since_import_is_a_conflict() {
    let mut s = snapshot(vec![ScopeNote { uid: None, updated_at: "2026-03-13T10:00:00+01:00".into(), ..note(5, "Budget", 3) }], vec![]);
    s.link.last_sync_at = None;
    s.origins.insert("Budget.md".into(), (5, "sha-import".into(), "2026-03-12T10:00:00+01:00".into()));
    let d = view(vec![stat("Budget.md")]);
    let p = plan(&s, &d, &[read("Budget.md", "sha-later", None, "x")], &Scope::All);
    assert_eq!(p.actions, vec![Action::Conflict { memo: 5, rel_path: "Budget.md".into() }]);
}

#[test]
fn a_file_moved_from_another_link_moves_its_note() {
    let (mut s, mut d) = fixture(1);
    s.elsewhere.insert(uid(40), Elsewhere { memo: 40, link: 2, revision: 4, deleted: false, present: false });
    d.stats.push(stat("Arrivée.md"));
    let p = plan(&s, &d, &[read("Arrivée.md", "s", Some(40), "x")], &Scope::All);
    assert_eq!(
        p.actions,
        vec![
            Action::ApplyDisk { memo: 40, rel_path: "Arrivée.md".into(), base_revision: 4 },
            Action::MoveNote { memo: 40, dir: String::new() }
        ]
    );
}

#[test]
fn relinking_a_folder_matches_files_to_notes_by_id() {
    // The rows went with an earlier link; the notes and the files kept their ids.
    let (mut s, d) = fixture(2);
    s.rows.clear();
    s.link.last_sync_at = None;
    let reads: Vec<ReadFile> = (1..=2).map(|i| read(&format!("Note {i}.md"), "s", Some(i), "x")).collect();
    let p = plan(&s, &d, &reads, &Scope::All);
    assert_eq!(
        p.actions,
        vec![
            Action::ApplyDisk { memo: 1, rel_path: "Note 1.md".into(), base_revision: 1 },
            Action::ApplyDisk { memo: 2, rel_path: "Note 2.md".into(), base_revision: 1 }
        ]
    );
}

#[test]
fn a_note_that_left_the_scope_loses_its_file() {
    let (mut s, d) = fixture(2);
    s.notes.remove(1);
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(p.actions, vec![Action::Remove { memo: 2, rel_path: "Note 2.md".into(), to_trash: true, keep_row: false }]);
}

#[test]
fn folders_map_to_sub_folders() {
    let mut s = snapshot(vec![], vec![]);
    s.folders = vec![
        MemoFolder {
            id: 10,
            parent_id: None,
            project_id: Some(7),
            name: "Lectures".into(),
            position: 0,
            created_at: String::new(),
            notes: 0,
            total: 0,
        },
        MemoFolder {
            id: 11,
            parent_id: Some(10),
            project_id: Some(7),
            name: "Romans: 2026".into(),
            position: 0,
            created_at: String::new(),
            notes: 0,
            total: 0,
        },
    ];
    s.notes = vec![ScopeNote { folder_id: Some(11), ..note(1, "Dune", 1) }];
    let d = view(vec![]);
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!(p.actions, vec![Action::Write { memo: 1, rel_path: "Lectures/Romans 2026/Dune.md".into() }]);
    assert_eq!(p.dirs.get("Lectures/Romans 2026"), Some(&Some(11)));
    // An existing disk folder of the same name, case aside, keeps its spelling.
    let d = view(vec![stat("lectures/x.md")]);
    let p = plan(&s, &d, &[read("lectures/x.md", "s", None, "x")], &Scope::All);
    assert!(p.actions.contains(&Action::Write { memo: 1, rel_path: "lectures/Romans 2026/Dune.md".into() }), "{:?}", p.actions);
}

#[test]
fn files_to_read_skips_unchanged_stats() {
    let (s, mut d) = fixture(3);
    d.stats[1] = changed("Note 2.md");
    d.stats.push(stat("Nouveau.md"));
    assert_eq!(files_to_read(&s, &d, &Scope::All), vec!["Note 2.md".to_string(), "Nouveau.md".to_string()]);
    assert_eq!(files_to_read(&s, &d, &Scope::Notes(vec![2])), vec!["Note 2.md".to_string()]);
    assert!(files_to_read(&s, &d, &Scope::Notes(vec![1])).is_empty());
}

#[test]
fn a_pass_for_some_notes_never_trashes_and_asks_for_a_full_one() {
    let (mut s, mut d) = fixture(2);
    d.stats.remove(0);
    let p = plan(&s, &d, &[], &Scope::Notes(vec![1]));
    assert!(p.actions.is_empty());
    assert!(p.needs_full);
    s.notes[0].revision = 2;
    assert!(plan(&s, &d, &[], &Scope::Notes(vec![1])).actions.is_empty());
}

#[test]
fn a_file_that_cannot_be_read_is_listed_and_left_alone() {
    let (s, mut d) = fixture(1);
    d.stats.push(stat("Gros.md"));
    let r = ReadFile { rel_path: "Gros.md".into(), sha256: String::new(), note: Err("le fichier dépasse 1 Mo".into()) };
    let p = plan(&s, &d, &[r], &Scope::All);
    assert!(p.actions.is_empty());
    assert_eq!(p.errors.len(), 1);
    assert_eq!(p.errors[0].path, "Gros.md");
}

#[test]
fn a_disk_edit_of_a_note_made_confidential_is_applied_on_its_synced_revision() {
    // Edited in Khairan (revision 2), made confidential, then edited on disk.
    let (mut s, mut d) = fixture(1);
    s.notes[0].revision = 2;
    s.notes[0].secret = true;
    d.stats[0] = changed("Note 1.md");
    let p = plan(&s, &d, &[read("Note 1.md", "sha-new", Some(1), "x")], &Scope::All);
    assert_eq!(
        p.actions,
        vec![
            // On revision 1: the edit in Khairan since makes it a conflict when applied.
            Action::ApplyDisk { memo: 1, rel_path: "Note 1.md".into(), base_revision: 1 },
            Action::Remove { memo: 1, rel_path: "Note 1.md".into(), to_trash: false, keep_row: true },
        ]
    );
}

#[test]
fn a_file_copied_from_another_link_is_a_new_note() {
    let (mut s, mut d) = fixture(1);
    s.elsewhere.insert(uid(40), Elsewhere { memo: 40, link: 2, revision: 4, deleted: false, present: true });
    d.stats.push(stat("Copie.md"));
    let p = plan(&s, &d, &[read("Copie.md", "s", Some(40), "x")], &Scope::All);
    assert_eq!(p.actions, vec![Action::Import { rel_path: "Copie.md".into(), uid: None }]);
}

#[test]
fn a_new_note_never_takes_a_name_used_in_another_unicode_form_or_case() {
    // « Café » on disk written in NFD, « CAFÉ.md » too: a new note « Café » takes another name.
    let mut s = snapshot(vec![note(1, "Café", 1)], vec![]);
    s.link.last_sync_at = Some("2026-03-12T10:00:00+01:00".into());
    let d = view(vec![stat("Cafe\u{301}.md")]);
    let reads = [read("Cafe\u{301}.md", "s", None, "x")];
    let p = plan(&s, &d, &reads, &Scope::All);
    assert!(p.actions.contains(&Action::Write { memo: 1, rel_path: "Café (2).md".into() }), "{:?}", p.actions);
}

#[test]
fn a_light_read_keeps_what_the_plan_needs_only() {
    let mut r = read("Budget.md", "sha-b", Some(7), "Un long texte.");
    if let Ok(n) = &mut r.note {
        n.tags = vec!["budget".into()];
        n.extras = vec!["status: x".into()];
        n.title = Some("Budget".into());
    }
    let light = r.clone().light();
    assert_eq!((light.rel_path.as_str(), light.sha256.as_str()), ("Budget.md", "sha-b"));
    let n = light.note.as_ref().unwrap();
    assert_eq!(n.uid, Some(uid(7)));
    assert!(n.body.is_empty() && n.tags.is_empty() && n.extras.is_empty() && n.title.is_none());
    // The plan is the same with it.
    let (mut s, mut d) = fixture(1);
    s.rows[0].disk_sha256 = Some("old".into());
    d.stats[0] = changed("Note 1.md");
    let full = read("Note 1.md", "sha-new", Some(1), "Texte.");
    assert_eq!(plan(&s, &d, std::slice::from_ref(&full), &Scope::All), plan(&s, &d, &[full.light()], &Scope::All));
}

// ------------------------------------------------------------------ Passes of some files (live detection)

fn paths(paths: &[&str], gone_later: &[&str]) -> Scope {
    Scope::Paths {
        paths: paths.iter().map(|p| (*p).to_string()).collect(),
        gone_later: gone_later.iter().map(|p| (*p).to_string()).collect(),
    }
}

#[test]
fn a_pass_of_some_files_reads_and_plans_only_them() {
    let (mut s, mut d) = fixture(3);
    // Note 2 saved in Khairan (its own pass writes it), Note 1 and Note 3 edited on disk, Note 3
    // still being written: the pass is about Note 1 only.
    s.notes[1].revision = 2;
    d.stats[0] = changed("Note 1.md");
    d.stats[2] = changed("Note 3.md");
    d.stats.push(stat("Nouvelle.md"));
    let scope = paths(&["Note 1.md"], &[]);
    assert_eq!(files_to_read(&s, &d, &scope), vec!["Note 1.md".to_string()]);
    let r = read("Note 1.md", "sha-new", Some(1), "Modifiée.");
    let p = plan(&s, &d, &[r], &scope);
    assert_eq!(p.actions, vec![Action::ApplyDisk { memo: 1, rel_path: "Note 1.md".into(), base_revision: 1 }]);
}

#[test]
fn a_pass_of_some_files_trashes_only_the_files_gone_past_their_grace() {
    let (s, mut d) = fixture(10);
    // Note 1 and Note 2 gone, only Note 1 past its grace.
    d.stats.retain(|st| st.rel_path != "Note 1.md" && st.rel_path != "Note 2.md");
    let p = plan(&s, &d, &[], &paths(&["Note 1.md"], &["Note 2.md"]));
    assert_eq!(p.actions, vec![Action::Trash { memo: 1 }]);
    // An incomplete walk trashes nothing, even past the grace.
    d.complete = false;
    assert_eq!(plan(&s, &d, &[], &paths(&["Note 1.md"], &[])).actions, vec![]);
}

#[test]
fn a_file_renamed_seen_by_a_pass_of_some_files_is_a_rename() {
    let (s, mut d) = fixture(3);
    d.stats.retain(|st| st.rel_path != "Note 1.md");
    d.stats.push(stat("Budget.md"));
    let r = read("Budget.md", "sha-Note 1.md", Some(1), "x");
    // The old name past its grace, or still within it: either way a rename, never a trash.
    for scope in [paths(&["Budget.md", "Note 1.md"], &[]), paths(&["Budget.md"], &["Note 1.md"])] {
        let p = plan(&s, &d, std::slice::from_ref(&r), &scope);
        assert_eq!(p.actions, vec![Action::ApplyDisk { memo: 1, rel_path: "Budget.md".into(), base_revision: 1 }], "{scope:?}");
    }
}

#[test]
fn a_copy_seen_by_a_pass_of_some_files_becomes_a_new_note() {
    let (s, mut d) = fixture(3);
    d.stats.push(stat("Note 1 copie.md"));
    let r = read("Note 1 copie.md", "sha-Note 1.md", Some(1), "x");
    let p = plan(&s, &d, &[r], &paths(&["Note 1 copie.md"], &[]));
    assert_eq!(p.actions, vec![Action::Import { rel_path: "Note 1 copie.md".into(), uid: None }]);
}

#[test]
fn files_gone_within_their_grace_count_for_the_mass_deletion_guard() {
    // 15 files gone past their grace and 15 more within it, out of 100: one removal.
    let (s, mut d) = fixture(100);
    d.stats.truncate(70);
    let ready: Vec<String> = (71..=85).map(|i| format!("Note {i}.md")).collect();
    let later: Vec<String> = (86..=100).map(|i| format!("Note {i}.md")).collect();
    let scope = Scope::Paths { paths: ready.clone(), gone_later: later };
    let p = plan(&s, &d, &[], &scope);
    assert_eq!(p.pause, Some(MemoSyncState::PausedDeletions));
    assert_eq!(p.pending_deletions, 30);
    assert_eq!(trashes(&p), 0);
    // Alone, the 15 past their grace are trashed.
    assert_eq!(trashes(&plan(&s, &d, &[], &Scope::Paths { paths: ready, gone_later: vec![] })), 15);
    // Files within their grace and nothing to trash yet: no pause (they may be renames).
    let scope = Scope::Paths { paths: vec![], gone_later: (71..=100).map(|i| format!("Note {i}.md")).collect() };
    assert_eq!(plan(&s, &d, &[], &scope).pause, None);
}

#[test]
fn a_folder_holding_none_of_its_files_is_missing_unless_they_were_renamed() {
    // An empty mount point: missing, nothing trashed (a vault of 3, under the guard's 20 files).
    let (s, _) = fixture(3);
    let p = plan(&s, &view(vec![]), &[], &Scope::All);
    assert_eq!((p.pause, trashes(&p)), (Some(MemoSyncState::Missing), 0));
    // Every file renamed (a folder renamed in Obsidian): their ids tell, renames as usual.
    let d = view((1..=3).map(|i| stat(&format!("Carnet/Note {i}.md"))).collect());
    let reads: Vec<ReadFile> = (1..=3).map(|i| read(&format!("Carnet/Note {i}.md"), &format!("sha-Note {i}.md"), Some(i), "x")).collect();
    let p = plan(&s, &d, &reads, &Scope::All);
    assert_eq!((p.pause, trashes(&p)), (None, 0));
    // The user chose to trash them: no pause.
    let s = Snapshot { deletions_confirmed: true, ..s };
    assert_eq!(trashes(&plan(&s, &view(vec![]), &[], &Scope::All)), 3);
}

#[test]
fn notes_trashed_lately_count_for_the_mass_deletion_guard() {
    // 30 of 200 trashed in the last minutes (their rows have no file any more), 11 more gone now.
    let (mut s, mut d) = fixture(200);
    for r in s.rows.iter_mut().take(30) {
        r.rel_path = None;
    }
    d.stats.drain(0..41);
    assert_eq!(trashes(&plan(&s, &d, &[], &Scope::All)), 11, "alone, 11 of 170 is no mass deletion");
    let s = Snapshot { recently_trashed: 30, ..s };
    let p = plan(&s, &d, &[], &Scope::All);
    assert_eq!((p.pause, p.pending_deletions, trashes(&p)), (Some(MemoSyncState::PausedDeletions), 11, 0));
}
