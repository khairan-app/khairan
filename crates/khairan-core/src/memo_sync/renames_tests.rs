#![cfg(test)]
//! The wikilinks of a linked folder follow the notes renamed in Khairan (#1279): what is written in
//! the notes that cite them, when, and what waits for the user. Made-up notes of « Cygne ».

use super::plan::Scope;
use super::renames::MAX_UNASKED;
use crate::Db;
use crate::core::{Core, MemoInput};
use crate::events::CoreEvent;
use crate::model::*;
use std::path::PathBuf;
use std::time::Duration;

struct Vault {
    core: Core,
    project: i64,
    link: i64,
    _dir: tempfile::TempDir,
    root: PathBuf,
}

/// Project « Cygne » linked to a vault holding `files`, synced once.
fn vault(files: &[(&str, &str)]) -> Vault {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let project = core.create_project("Cygne").unwrap().project.id;
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&root).unwrap();
    let link = core.db().insert_sync_link(&root.to_string_lossy(), Some(project), None).unwrap();
    let v = Vault { core, project, link, _dir: dir, root };
    for (rel, text) in files {
        v.put(rel, text);
    }
    v.pass();
    v
}

impl Vault {
    fn put(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn pass(&self) {
        self.core.reconcile_link(self.link, &Scope::All).unwrap();
    }

    /// The note of the file `rel`.
    fn id(&self, rel: &str) -> i64 {
        self.core.db().synced_paths(self.link).unwrap().into_iter().find(|(_, p)| p == rel).unwrap_or_else(|| panic!("no file {rel}")).0
    }

    fn body(&self, id: i64) -> String {
        self.core.db().memo(id).unwrap().unwrap().body
    }

    fn retitle(&self, id: i64, title: &str) {
        self.core.update_memo(id, MemoInput { title: Some(title.into()), ..Default::default() }).unwrap();
        self.pass();
    }

    /// As if every file had had its name for long.
    fn age(&self) {
        self.sql("UPDATE memo_sync_files SET named_at = named_at - 3600");
    }

    fn sql(&self, sql: &str) {
        self.core.db().with(|c| c.execute_batch(sql)).unwrap();
    }

    fn settle(&self) {
        self.core.settle_renames(Duration::ZERO);
    }

    fn view(&self) -> MemoSyncLink {
        self.core.list_memo_sync_links().unwrap().remove(0)
    }

    /// Rows still waiting, asked or not.
    fn waiting(&self) -> i64 {
        self.core.db().with(|c| c.query_row("SELECT count(*) FROM memo_wikilink_renames", [], |r| r.get(0))).unwrap()
    }
}

#[test]
fn a_renamed_note_keeps_its_wikilinks() {
    let v = vault(&[
        ("Budget.md", "Trois postes.\n"),
        (
            "Journal.md",
            "Voir [[Budget]], [[budget#Postes|les postes]], [[Budget.md]] et `[[Budget]]`.\n| a [[Budget\\|b]] |\n[[Recette]]\n",
        ),
        ("Recette.md", "Rien ici.\n"),
    ]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    let before = v.core.db().memo(journal).unwrap().unwrap();
    v.retitle(budget, "Budget 2027");
    assert_eq!(v.body(journal), before.body, "nothing written before the title has settled");
    v.settle();
    let want = "Voir [[Budget 2027]], [[Budget 2027#Postes|les postes]], [[Budget 2027]] et `[[Budget]]`.\n| a [[Budget 2027\\|b]] |\n[[Recette]]\n";
    let after = v.core.db().memo(journal).unwrap().unwrap();
    assert_eq!(after.body, want);
    assert_eq!(after.updated_at, before.updated_at, "the user did not edit that note");
    assert!(after.revision > before.revision, "an editor open on the old text cannot write over it");
    assert_eq!(v.waiting(), 0);
    v.pass();
    assert!(std::fs::read_to_string(v.root.join("Journal.md")).unwrap().contains(want), "its file follows");
    let cites = v.core.list_backlinks(&LinkRef { kind: LinkKind::Note, target: budget.to_string() }, None, None).unwrap();
    assert_eq!(cites.backlinks.iter().map(|b| b.memo_id).collect::<Vec<_>>(), [journal]);
}

#[test]
fn a_title_typed_in_several_saves_is_written_once_settled() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    let revision = v.core.db().memo(journal).unwrap().unwrap().revision;
    for title in ["Bud", "Plan", "Plan de l’année"] {
        v.retitle(budget, title);
        v.core.settle_renames(Duration::from_secs(3600));
        assert_eq!(v.body(journal), "[[Budget]]\n");
    }
    v.settle();
    assert_eq!(v.body(journal), "[[Plan de l’année]]\n");
    assert_eq!(v.core.db().memo(journal).unwrap().unwrap().revision, revision + 1, "written once");
}

#[test]
fn a_citing_note_being_typed_in_waits() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n"), ("Suivi.md", "[[Budget]]\n")]);
    let (budget, journal, suivi) = (v.id("Budget.md"), v.id("Journal.md"), v.id("Suivi.md"));
    v.retitle(budget, "Plan");
    v.core.update_memo(journal, MemoInput { body: Some("[[Budget]] et".into()), ..Default::default() }).unwrap();
    // Renamed a minute ago, typed in just now; the other note was left alone since.
    let db = v.core.db();
    db.with(|c| c.execute("UPDATE memo_wikilink_renames SET renamed_at='2026-01-05T09:00:00+01:00'", [])).unwrap();
    db.with(|c| c.execute("UPDATE memos SET updated_at='2026-01-05T09:00:00+01:00' WHERE id=?1", [suivi])).unwrap();
    v.core.settle_renames(Duration::from_secs(60));
    assert_eq!((v.body(journal).as_str(), v.body(suivi).as_str()), ("[[Budget]] et", "[[Plan]]\n"));
    assert_eq!(v.waiting(), 1);
    v.settle();
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("[[Plan]] et", 0));
}

/// On Windows, the clock of SQLite moves by steps of 16 ms and the one that dates the notes does not: a note saved just now may
/// be dated of the second to come.
#[test]
fn a_citing_note_typed_in_at_this_very_moment_waits_too() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    v.retitle(budget, "Plan");
    v.sql("UPDATE memo_wikilink_renames SET renamed_at = '2026-01-05T09:00:00+01:00'");
    let just_now = "UPDATE memos SET updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '+1 second')";
    v.sql(just_now);
    v.core.settle_renames(Duration::from_secs(60));
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("[[Budget]]\n", 1));
    // Nothing waits when all of it is to be written now.
    v.sql(just_now);
    v.settle();
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("[[Plan]]\n", 0));
}

#[test]
fn a_note_that_takes_its_name_back_changes_nothing() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    let before = v.core.db().memo(journal).unwrap().unwrap();
    v.retitle(budget, "Plan");
    v.retitle(budget, "Budget");
    v.settle();
    let after = v.core.db().memo(journal).unwrap().unwrap();
    assert_eq!((after.body, after.revision), (before.body, before.revision));
    assert_eq!(v.waiting(), 0);
    // Case only: the link still means the note.
    v.retitle(budget, "BUDGET");
    assert_eq!(v.waiting(), 0);
}

#[test]
fn a_new_name_several_notes_share_takes_its_folder() {
    let v = vault(&[("Points/Bilan.md", "a\n"), ("Archives/Plan.md", "b\n"), ("Journal.md", "[[Bilan]] [[Points/Bilan|le bilan]]\n")]);
    let (bilan, journal) = (v.id("Points/Bilan.md"), v.id("Journal.md"));
    v.retitle(bilan, "Plan");
    v.settle();
    assert_eq!(v.body(journal), "[[Points/Plan]] [[Points/Plan|le bilan]]\n");
    // A name typed with its folder keeps it.
    v.age();
    v.retitle(bilan, "Synthèse");
    v.settle();
    assert_eq!(v.body(journal), "[[Points/Synthèse]] [[Points/Synthèse|le bilan]]\n");
}

#[test]
fn the_notes_of_a_renamed_folder_keep_the_wikilinks_that_named_it() {
    let v = vault(&[("Points/Bilan.md", "a\n"), ("Journal.md", "[[Bilan]] [[Points/Bilan]]\n")]);
    let journal = v.id("Journal.md");
    let folder = v.core.memo_folder_tree().unwrap().folders.into_iter().find(|f| f.name == "Points").unwrap().id;
    v.core.rename_memo_folder(folder, "Réunions").unwrap();
    v.pass();
    v.id("Réunions/Bilan.md");
    v.settle();
    assert_eq!(v.body(journal), "[[Bilan]] [[Réunions/Bilan]]\n");
}

#[test]
fn a_name_another_note_takes_over_still_follows_the_renamed_one() {
    let v = vault(&[("Modèle.md", "a\n"), ("Journal.md", "[[Modèle]]\n")]);
    let (model, journal) = (v.id("Modèle.md"), v.id("Journal.md"));
    v.retitle(model, "Point du 12");
    v.put("Modèle.md", "Un nouveau modèle.\n");
    v.put("Suivant.md", "Voir [[Modèle]].\n");
    v.pass();
    v.settle();
    assert_eq!(v.body(journal), "[[Point du 12]]\n");
    assert_eq!(v.body(v.id("Suivant.md")), "Voir [[Modèle]].\n", "written after the rename: it means the new note");
}

#[test]
fn a_file_renamed_on_disk_changes_no_other_note() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let journal = v.id("Journal.md");
    std::fs::rename(v.root.join("Budget.md"), v.root.join("Plan.md")).unwrap();
    v.pass();
    v.settle();
    assert_eq!(v.body(journal), "[[Budget]]\n");
    assert_eq!(v.waiting(), 0);
}

#[test]
fn a_citing_note_edited_on_both_sides_keeps_both_texts() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    v.retitle(budget, "Plan");
    v.settle();
    // Edited in Obsidian before the note's file was written again.
    let text = std::fs::read_to_string(v.root.join("Journal.md")).unwrap().replace("[[Budget]]", "[[Budget]] et la suite");
    v.put("Journal.md", &text);
    v.pass();
    assert_eq!(v.body(journal), "[[Plan]]\n");
    let copy = v
        .core
        .list_memos(&MemoFilter::default())
        .unwrap()
        .into_iter()
        .find(|m| m.title.contains("conflit"))
        .expect("the file's version is kept");
    assert_eq!(copy.body, "[[Budget]] et la suite\n");
}

#[test]
fn a_note_that_became_confidential_gives_its_new_name_to_nobody() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    v.retitle(budget, "Entretien annuel");
    v.core.update_memo(budget, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    v.settle();
    assert_eq!(v.body(journal), "[[Budget]]\n");
    assert_eq!(v.waiting(), 0);
}

/// « Budget » and `n` notes citing it.
fn cited_by(n: usize) -> (Vault, i64) {
    let citers: Vec<(String, String)> = (0..n).map(|k| (format!("Point {k:02}.md"), format!("Point {k}, voir [[Budget]].\n"))).collect();
    let mut files: Vec<(&str, &str)> = citers.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    files.push(("Budget.md", "Trois postes.\n"));
    let v = vault(&files);
    let budget = v.id("Budget.md");
    (v, budget)
}

#[test]
fn many_citing_notes_wait_for_the_user() {
    let (v, budget) = cited_by(MAX_UNASKED + 1);
    let mut events = v.core.subscribe();
    v.retitle(budget, "Plan");
    v.settle();
    let first = v.id("Point 00.md");
    assert_eq!(v.body(first), "Point 0, voir [[Budget]].\n");
    assert_eq!(v.view().pending_wikilinks, Some(PendingWikilinks { notes: 11, renamed: 1, title: "Plan".into() }));
    let mut notified = Vec::new();
    while let Ok(e) = events.try_recv() {
        if let CoreEvent::Notify { body, .. } = e {
            notified.push(body);
        }
    }
    assert_eq!(notified.len(), 1, "{notified:?}");
    assert!(notified[0].contains("Plan") && notified[0].contains("11"), "{notified:?}");
    // Asked once.
    v.settle();
    assert!(!std::iter::from_fn(|| events.try_recv().ok()).any(|e| matches!(e, CoreEvent::Notify { .. })));

    let done = v.core.update_renamed_wikilinks(v.link, true).unwrap();
    assert_eq!(done.pending_wikilinks, None);
    for k in 0..=MAX_UNASKED {
        assert_eq!(v.body(v.id(&format!("Point {k:02}.md"))), format!("Point {k}, voir [[Plan]].\n"));
    }
    assert_eq!(v.waiting(), 0);
    assert!(v.core.update_renamed_wikilinks(v.link + 1, true).is_err());
}

#[test]
fn links_left_as_they_are_are_not_asked_again() {
    let (v, budget) = cited_by(MAX_UNASKED + 1);
    v.retitle(budget, "Plan");
    v.settle();
    assert_eq!(v.core.update_renamed_wikilinks(v.link, false).unwrap().pending_wikilinks, None);
    v.settle();
    assert_eq!(v.view().pending_wikilinks, None);
    assert_eq!(v.body(v.id("Point 00.md")), "Point 0, voir [[Budget]].\n");
}

#[test]
fn ten_citing_notes_are_changed_without_asking() {
    let (v, budget) = cited_by(MAX_UNASKED);
    v.retitle(budget, "Plan");
    v.settle();
    assert_eq!(v.view().pending_wikilinks, None);
    assert_eq!(v.body(v.id("Point 09.md")), "Point 9, voir [[Plan]].\n");
}

#[test]
fn a_question_goes_away_with_the_name_taken_back() {
    let (v, budget) = cited_by(MAX_UNASKED + 1);
    v.retitle(budget, "Plan");
    v.settle();
    assert!(v.view().pending_wikilinks.is_some());
    v.retitle(budget, "Budget");
    assert_eq!(v.view().pending_wikilinks, None, "waits for the title to settle again");
    v.settle();
    assert_eq!((v.view().pending_wikilinks, v.waiting()), (None, 0));
    assert_eq!(v.project, v.view().project_id.unwrap());
}

#[test]
fn a_paused_link_waits() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    v.retitle(v.id("Budget.md"), "Plan");
    v.core.db().set_sync_link_state(v.link, MemoSyncState::Missing, 0, None, &[]).unwrap();
    v.settle();
    let journal = v.id("Journal.md");
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("[[Budget]]\n", 1));
    v.pass();
    v.settle();
    assert_eq!(v.body(journal), "[[Plan]]\n");
}

#[test]
fn a_name_a_title_only_passes_through_is_nobodys_link() {
    let v = vault(&[("Idées.md", "a\n"), ("Journal.md", "À écrire : [[Budget]].\n")]);
    let (ideas, journal) = (v.id("Idées.md"), v.id("Journal.md"));
    v.retitle(ideas, "Budget");
    v.retitle(ideas, "Budget des vacances");
    v.settle();
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("À écrire : [[Budget]].\n", 0));
    // Named so for a while, the note is the one meant.
    v.retitle(ideas, "Budget");
    v.age();
    v.retitle(ideas, "Vacances");
    v.settle();
    assert_eq!(v.body(journal), "À écrire : [[Vacances]].\n");
}

#[test]
fn the_links_of_an_archived_note_do_not_go_to_its_successor() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    v.retitle(budget, "Budget 2026");
    let next =
        v.core.create_memo(MemoInput { title: Some("Budget".into()), project_id: Some(Some(v.project)), ..Default::default() }).unwrap();
    v.pass();
    assert_eq!(v.id("Budget.md"), next.id);
    v.retitle(next.id, "Budget 2027");
    // Even once it had that name for long: the link was the first note's before.
    v.retitle(next.id, "Budget");
    v.age();
    v.retitle(next.id, "Budget 2028");
    v.settle();
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("[[Budget 2026]]\n", 0));
}

#[test]
fn a_question_left_about_a_deleted_note_does_not_hold_the_name() {
    let (v, budget) = cited_by(MAX_UNASKED + 1);
    v.retitle(budget, "Plan");
    v.settle();
    v.core.delete_memo(budget).unwrap();
    v.put("Budget.md", "Un autre budget.\n");
    v.pass();
    v.retitle(v.id("Budget.md"), "Budget 2027");
    v.settle();
    assert_eq!(v.view().pending_wikilinks, Some(PendingWikilinks { notes: 11, renamed: 1, title: "Budget 2027".into() }));
}

#[test]
fn a_name_removed_from_a_note_is_not_followed_when_it_is_typed_again() {
    let (v, budget) = cited_by(MAX_UNASKED + 1);
    v.retitle(budget, "Plan");
    v.settle();
    let first = v.id("Point 00.md");
    let body = |b: &str| v.core.update_memo(first, MemoInput { body: Some(b.into()), ..Default::default() }).unwrap();
    body("Rien.\n");
    assert_eq!(v.view().pending_wikilinks.unwrap().notes, 10);
    body("Le prochain : [[Budget]].\n");
    assert_eq!(v.view().pending_wikilinks.unwrap().notes, 10);
    v.core.update_renamed_wikilinks(v.link, true).unwrap();
    assert_eq!(v.body(first), "Le prochain : [[Budget]].\n");
}

#[test]
fn a_note_that_could_not_be_written_still_waits() {
    let (v, budget) = cited_by(MAX_UNASKED + 1);
    v.retitle(budget, "Plan");
    v.settle();
    let first = v.id("Point 00.md");
    let refuse =
        format!("CREATE TEMP TRIGGER refuse BEFORE UPDATE ON memos WHEN new.id={first} BEGIN SELECT RAISE(ABORT, 'disk full'); END");
    v.sql(&refuse);
    let left = v.core.update_renamed_wikilinks(v.link, true).unwrap().pending_wikilinks;
    assert_eq!(left, Some(PendingWikilinks { notes: 1, renamed: 1, title: "Plan".into() }));
    v.sql("DROP TRIGGER refuse");
    assert_eq!(v.core.update_renamed_wikilinks(v.link, true).unwrap().pending_wikilinks, None);
    assert_eq!(v.body(first), "Point 0, voir [[Plan]].\n");

    // Without a question: tried again.
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let journal = v.id("Journal.md");
    v.retitle(v.id("Budget.md"), "Plan");
    v.sql(&format!("CREATE TEMP TRIGGER refuse BEFORE UPDATE ON memos WHEN new.id={journal} BEGIN SELECT RAISE(ABORT, 'disk full'); END"));
    v.settle();
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("[[Budget]]\n", 1));
    v.sql("DROP TRIGGER refuse");
    v.settle();
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("[[Plan]]\n", 0));
}

#[test]
fn a_link_typed_on_disk_just_before_the_rename_follows_it() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "Rien.\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    let text = std::fs::read_to_string(v.root.join("Journal.md")).unwrap().replace("Rien.", "Voir [[Budget]].");
    v.put("Journal.md", &text);
    v.put("Suivi.md", "[[Budget#Postes]]\n");
    v.retitle(budget, "Plan");
    v.settle();
    assert_eq!((v.body(journal).as_str(), v.body(v.id("Suivi.md")).as_str()), ("Voir [[Plan]].\n", "[[Plan#Postes]]\n"));
}

#[test]
fn a_citing_note_dated_in_the_future_is_written_too() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    v.sql(&format!("UPDATE memos SET updated_at='2199-01-05T09:00:00+01:00' WHERE id={journal}"));
    v.retitle(budget, "Plan");
    v.sql("UPDATE memo_wikilink_renames SET renamed_at='2026-01-05T09:00:00+01:00'");
    v.core.settle_renames(Duration::from_secs(60));
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("[[Plan]]\n", 0));
}

#[test]
fn the_question_is_about_the_notes_that_have_something_to_write() {
    let mut files: Vec<(String, String)> =
        (0..=MAX_UNASKED).map(|k| (format!("Point {k:02}.md"), "[[Budget]] [[Bilan]]\n".into())).collect();
    files.push(("Budget.md".into(), "a\n".into()));
    files.push(("Réunions/Bilan.md".into(), "b\n".into()));
    let v = vault(&files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>());
    let bilan = v.id("Réunions/Bilan.md");
    v.retitle(v.id("Budget.md"), "Plan");
    // Moved only: `[[Bilan]]` still means it.
    v.core.move_memo(bilan, None, Some(v.project)).unwrap();
    v.pass();
    v.settle();
    assert_eq!(v.id("Bilan.md"), bilan);
    assert_eq!(v.view().pending_wikilinks, Some(PendingWikilinks { notes: 11, renamed: 1, title: "Plan".into() }));
    assert_eq!(v.waiting(), 11);
    // Nothing left to write: no question.
    v.core.delete_memo(v.id("Plan.md")).unwrap();
    assert_eq!(v.view().pending_wikilinks, None);
}

#[test]
fn settling_a_link_leaves_what_waits_in_another() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]] [[Points]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    let other = v.core.create_project("Héron").unwrap().project.id;
    let away = v.root.with_file_name("Ailleurs");
    let link = v.core.db().insert_sync_link(&away.to_string_lossy(), Some(other), None).unwrap();
    v.core.db().set_sync_link_state(link, MemoSyncState::Missing, 0, None, &[]).unwrap();
    v.sql(&format!(
        "INSERT INTO memo_wikilink_renames (citer_id, target, memo_id, link_id, renamed_at) VALUES ({journal}, 'points', {budget}, {link}, '2026-01-05T09:00:00+01:00')"
    ));
    v.retitle(budget, "Plan");
    v.settle();
    assert_eq!((v.body(journal).as_str(), v.waiting()), ("[[Plan]] [[Points]]\n", 1));
}

#[test]
fn settling_at_once_takes_what_the_clock_of_sqlite_has_not_reached() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    v.retitle(v.id("Budget.md"), "Plan");
    // On Windows that clock moves by steps of 16 ms, behind the one the rename was dated by.
    v.sql("UPDATE memo_wikilink_renames SET renamed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '+1 hour')");
    v.core.settle_renames(Duration::from_secs(1));
    assert_eq!(v.waiting(), 1);
    v.settle();
    assert_eq!((v.body(v.id("Journal.md")).as_str(), v.waiting()), ("[[Plan]]\n", 0));
}

#[test]
fn a_note_renamed_while_its_file_was_gone_keeps_its_wikilinks() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    std::fs::remove_file(v.root.join("Budget.md")).unwrap();
    v.retitle(budget, "Plan");
    assert_eq!(v.id("Plan.md"), budget, "an edit beats the file's removal");
    v.settle();
    assert_eq!(v.body(journal), "[[Plan]]\n");
}
