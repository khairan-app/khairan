#![cfg(test)]
//! Nested note folders (#1221) through `Core`: the tree and its counts, the place rules, moves
//! between projects with their confidentiality, deletion to the trash. Invented data only.

use super::Core;
use super::memos::MemoInput;
use crate::Db;
use crate::model::*;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn project(core: &Core, name: &str, confidential: bool) -> i64 {
    let id = core.create_project(name).unwrap().project.id;
    if confidential {
        core.set_project_settings(id, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    }
    id
}

fn note(core: &Core, title: &str, folder: Option<i64>, project: Option<i64>) -> i64 {
    let input = MemoInput {
        title: Some(title.into()),
        body: Some(format!("{title} : trois écrans")),
        project_id: project.map(Some),
        ..Default::default()
    };
    core.create_memo_in(input, folder, None).unwrap().id
}

fn folder(core: &Core, name: &str, parent: Option<i64>, project: Option<i64>) -> i64 {
    core.create_memo_folder(name, parent, project).unwrap().id
}

fn listed(core: &Core, f: MemoFilter) -> Vec<i64> {
    let mut ids: Vec<i64> = core.list_memo_summaries(&MemoFilter { limit: Some(200), ..f }).unwrap().memos.iter().map(|m| m.id).collect();
    ids.sort_unstable();
    ids
}

fn memo(core: &Core, id: i64) -> Memo {
    core.memo(id).unwrap()
}

fn tree_folder(core: &Core, id: i64) -> MemoFolder {
    core.memo_folder_tree().unwrap().folders.into_iter().find(|f| f.id == id).unwrap()
}

#[test]
fn folders_nest_inside_a_project_and_outside_any() {
    let core = core();
    let cygne = project(&core, "Cygne", false);
    let reading = folder(&core, "Lectures", None, None);
    let novels = folder(&core, "Romans", Some(reading), None);
    let budget = folder(&core, "Budget", None, Some(cygne));
    let q1 = folder(&core, "T1", Some(budget), None);
    // A sub-folder takes its parent's project, given or not.
    assert_eq!(core.create_memo_folder("T2", Some(budget), Some(cygne)).unwrap().project_id, Some(cygne));
    assert_eq!(tree_folder(&core, q1).project_id, Some(cygne));
    assert_eq!(tree_folder(&core, novels).project_id, None);
    assert_eq!(core.create_memo_folder("T3", Some(budget), None).unwrap().project_id, Some(cygne));
    let err = core.create_memo_folder("X", Some(reading), Some(cygne)).unwrap_err().to_string();
    assert_eq!(err, "ce dossier n'est pas dans ce projet");

    // A note goes into a folder and its project.
    let dune = note(&core, "Dune", Some(novels), None);
    let plan = note(&core, "Plan", Some(q1), None);
    assert_eq!((memo(&core, plan).project_id, memo(&core, plan).folder_id), (Some(cygne), Some(q1)));
    assert_eq!(memo(&core, dune).folder_id, Some(novels));
    let err = core.create_memo_in(MemoInput { title: Some("x".into()), project_id: Some(None), ..Default::default() }, Some(q1), None);
    assert_eq!(err.unwrap_err().to_string(), "ce dossier n'est pas dans ce projet");
    assert_eq!(
        core.create_memo_in(MemoInput { title: Some("x".into()), ..Default::default() }, Some(9999), None).unwrap_err().to_string(),
        "dossier introuvable"
    );
}

#[test]
fn folder_names_are_one_line_without_slash_and_unique_among_siblings() {
    let core = core();
    let reading = folder(&core, "  Lectures\n ", None, None);
    assert_eq!(tree_folder(&core, reading).name, "Lectures");
    for (name, err) in [
        ("", "le nom du dossier est vide"),
        ("  \n", "le nom du dossier est vide"),
        ("a/b", "le nom d'un dossier ne contient pas de « / »"),
        ("lectures", "un dossier porte déjà ce nom ici"),
    ] {
        assert_eq!(core.create_memo_folder(name, None, None).unwrap_err().to_string(), err, "{name:?}");
    }
    let long = core.create_memo_folder(&"é".repeat(201), None, None).unwrap_err().to_string();
    assert_eq!(long, "nom du dossier trop long (plus de 200 caractères)");
    assert_eq!(crate::i18n_messages::localize("en", &long), "folder name too long (over 200 characters)");
    // The same name elsewhere is another folder: in another parent, another project.
    let cygne = project(&core, "Cygne", false);
    folder(&core, "Lectures", None, Some(cygne));
    folder(&core, "Lectures", Some(reading), None);
    // Renaming: a case change is the same folder; a sibling's name is refused.
    let other = folder(&core, "Romans", None, None);
    assert_eq!(core.rename_memo_folder(reading, "LECTURES").unwrap().name, "LECTURES");
    assert_eq!(core.rename_memo_folder(other, "lectures").unwrap_err().to_string(), "un dossier porte déjà ce nom ici");
    assert_eq!(core.rename_memo_folder(9999, "x").unwrap_err().to_string(), "dossier introuvable");
}

#[test]
fn no_cycle_no_tree_deeper_than_24_and_no_archived_project() {
    let core = core();
    let top = folder(&core, "N1", None, None);
    let mut last = top;
    for n in 2..=24 {
        last = folder(&core, &format!("N{n}"), Some(last), None);
    }
    let err = core.create_memo_folder("N25", Some(last), None).unwrap_err().to_string();
    assert_eq!(err, "dossiers trop imbriqués (24 niveaux au plus)");
    assert_eq!(crate::i18n_messages::localize("en", &err), "folders nested too deeply (24 levels at most)");
    let second = tree_folder(&core, top);
    let child = core.memo_folder_tree().unwrap().folders.into_iter().find(|f| f.parent_id == Some(second.id)).unwrap();
    assert_eq!(
        core.move_memo_folder(top, Some(child.id), None, None).unwrap_err().to_string(),
        "un dossier ne peut pas aller dans l'un de ses sous-dossiers"
    );
    assert!(core.move_memo_folder(top, Some(top), None, None).is_err());
    // A two-level folder does not fit under the 23rd level.
    let pair = folder(&core, "P", None, None);
    folder(&core, "Q", Some(pair), None);
    let n23 = core.memo_folder_tree().unwrap().folders.into_iter().find(|f| f.name == "N23").unwrap().id;
    assert_eq!(core.move_memo_folder(pair, Some(n23), None, None).unwrap_err().to_string(), "dossiers trop imbriqués (24 niveaux au plus)");
    let n22 = core.memo_folder_tree().unwrap().folders.into_iter().find(|f| f.name == "N22").unwrap().id;
    assert!(core.move_memo_folder(pair, Some(n22), None, None).is_ok());

    let archived = project(&core, "Ancien", false);
    let kept = folder(&core, "Gardé", None, Some(archived));
    core.set_project_archived(archived, true).unwrap();
    assert_eq!(core.create_memo_folder("Neuf", None, Some(archived)).unwrap_err().to_string(), "ce projet est archivé");
    assert_eq!(core.move_memo_folder(top, None, Some(archived), None).unwrap_err().to_string(), "ce projet est archivé");
    // Leaving an archived project is allowed, as for a note.
    assert!(core.move_memo_folder(kept, None, None, None).is_ok());
    assert_eq!(core.create_memo_folder("x", None, Some(9999)).unwrap_err().to_string(), "projet introuvable");
}

#[test]
fn positions_order_siblings_and_a_move_can_reorder() {
    let core = core();
    let a = folder(&core, "A", None, None);
    let b = folder(&core, "B", None, None);
    let c = folder(&core, "C", None, None);
    let order = |core: &Core| {
        core.memo_folder_tree().unwrap().folders.iter().filter(|f| f.parent_id.is_none()).map(|f| f.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(order(&core), ["A", "B", "C"]);
    core.move_memo_folder(c, None, None, Some(0)).unwrap();
    assert_eq!(order(&core), ["C", "A", "B"]);
    core.move_memo_folder(c, None, None, None).unwrap();
    assert_eq!(order(&core), ["A", "B", "C"]);
    core.move_memo_folder(a, Some(b), None, None).unwrap();
    assert_eq!(order(&core), ["B", "C"]);
    assert_eq!(tree_folder(&core, a).parent_id, Some(b));
}

#[test]
fn the_tree_counts_notes_per_folder_and_per_root() {
    let core = core();
    let cygne = project(&core, "Cygne", false);
    let secret = project(&core, "Hublot", true);
    let reading = folder(&core, "Lectures", None, None);
    let novels = folder(&core, "Romans", Some(reading), None);
    let budget = folder(&core, "Budget", None, Some(cygne));
    folder(&core, "Vide", None, None);
    note(&core, "Idée", None, None);
    note(&core, "Essai", Some(reading), None);
    note(&core, "Dune", Some(novels), None);
    let trashed = note(&core, "Fondation", Some(novels), None);
    core.delete_memo(trashed).unwrap();
    note(&core, "Plan", Some(budget), None);
    note(&core, "Racine", None, Some(cygne));
    note(&core, "Salaires", None, Some(secret));
    let tree = core.memo_folder_tree().unwrap();
    let count = |id: i64| tree.folders.iter().find(|f| f.id == id).map(|f| (f.notes, f.total)).unwrap();
    assert_eq!(count(reading), (1, 2));
    assert_eq!(count(novels), (1, 1), "a trashed note does not count");
    assert_eq!(count(budget), (1, 1));
    let root = |p: Option<i64>| tree.roots.iter().find(|r| r.project_id == p).map(|r| (r.notes, r.total)).unwrap();
    assert_eq!(root(None), (1, 3));
    assert_eq!(root(Some(cygne)), (1, 2));
    // A confidential project's notes count: the user's own tree.
    assert_eq!(root(Some(secret)), (1, 1));
    // « No project » is always there, even empty.
    assert!(core_tree_has_no_project_root());
}

fn core_tree_has_no_project_root() -> bool {
    core().memo_folder_tree().unwrap().roots == [MemoFolderRoot { project_id: None, notes: 0, total: 0 }]
}

#[test]
fn the_list_filters_by_folder_and_its_sub_folders() {
    let core = core();
    let reading = folder(&core, "Lectures", None, None);
    let novels = folder(&core, "Romans", Some(reading), None);
    let other = folder(&core, "Autre", None, None);
    let essay = note(&core, "Essai", Some(reading), None);
    let dune = note(&core, "Dune", Some(novels), None);
    note(&core, "Ailleurs", Some(other), None);
    note(&core, "Racine", None, None);
    assert_eq!(listed(&core, MemoFilter { folder_id: Some(reading), ..Default::default() }), [essay, dune]);
    assert_eq!(listed(&core, MemoFilter { folder_id: Some(novels), ..Default::default() }), [dune]);
    let page = core.list_memo_summaries(&MemoFilter { folder_id: Some(reading), ..Default::default() }).unwrap();
    assert_eq!(page.total, 2);
    assert!(page.memos.iter().all(|m| m.folder_id.is_some()));
    assert!(listed(&core, MemoFilter { folder_id: Some(9999), ..Default::default() }).is_empty());
}

#[test]
fn moving_a_note_within_its_project_leaves_its_revision_and_date() {
    let core = core();
    let cygne = project(&core, "Cygne", false);
    let budget = folder(&core, "Budget", None, Some(cygne));
    let id = note(&core, "Plan", None, Some(cygne));
    let before = memo(&core, id);
    let mut rx = core.subscribe();
    let moved = core.move_memo(id, Some(budget), None).unwrap();
    assert_eq!((moved.folder_id, moved.project_id), (Some(budget), Some(cygne)));
    assert_eq!((moved.revision, moved.updated_at.as_str()), (before.revision, before.updated_at.as_str()));
    let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).filter_map(|e| e.to_wire()).map(|(n, _)| n.to_string()).collect();
    assert_eq!(events, ["steno://memos"]);
    // Back at the project's root.
    let back = core.move_memo(id, None, Some(cygne)).unwrap();
    assert_eq!((back.folder_id, back.project_id, back.revision), (None, Some(cygne), before.revision));
    while rx.try_recv().is_ok() {}
    // Moving where it already is tells nobody.
    core.move_memo(id, None, Some(cygne)).unwrap();
    assert!(rx.try_recv().is_err());
}

#[test]
fn a_note_follows_its_folder_into_another_project_and_never_becomes_public() {
    let core = core();
    let cygne = project(&core, "Cygne", false);
    let secret = project(&core, "Hublot", true);
    let vault = folder(&core, "Coffre", None, Some(secret));
    let id = note(&core, "Plan", None, Some(cygne));
    let rev = memo(&core, id).revision;
    let moved = core.move_memo(id, Some(vault), None).unwrap();
    assert_eq!((moved.project_id, moved.folder_id, moved.confidential), (Some(secret), Some(vault), true));
    assert!(moved.revision > rev);
    // Out of the confidential project: at the root of a public one, still confidential.
    let out = core.move_memo(id, None, Some(cygne)).unwrap();
    assert_eq!((out.project_id, out.folder_id, out.confidential), (Some(cygne), None, true));
    // A project change through `update_memo` leaves the folder (it was the old project's).
    let budget = folder(&core, "Budget", None, Some(cygne));
    core.move_memo(id, Some(budget), None).unwrap();
    let up = core.update_memo(id, MemoInput { project_id: Some(None), ..Default::default() }).unwrap();
    assert_eq!((up.project_id, up.folder_id), (None, None));
    assert_eq!(core.move_memo(id, Some(9999), None).unwrap_err().to_string(), "dossier introuvable");
}

#[test]
fn a_folder_moved_into_a_confidential_project_makes_its_notes_confidential() {
    let core = core();
    let secret = project(&core, "Hublot", true);
    let cygne = project(&core, "Cygne", false);
    let reading = folder(&core, "Lectures", None, None);
    let novels = folder(&core, "Romans", Some(reading), None);
    let essay = note(&core, "Essai", Some(reading), None);
    let dune = note(&core, "Dune", Some(novels), None);
    let gone = note(&core, "Fondation", Some(novels), None);
    core.delete_memo(gone).unwrap();
    // A public note outside the folder cites one inside: it becomes confidential with it.
    let citer = core
        .create_memo(MemoInput {
            title: Some("Renvoi".into()),
            body: Some(format!("Voir [Dune](steno:note/{dune})")),
            ..Default::default()
        })
        .unwrap()
        .id;
    let bystander = note(&core, "Ailleurs", None, None);
    let job = core.db().enqueue_memo_job(JobKind::RewriteMemo, essay, &serde_json::json!({ "local": false })).unwrap();
    assert!(job.is_some());
    let rev = core.db().notes_rev().unwrap();

    let moved = core.move_memo_folder(reading, None, Some(secret), None).unwrap();
    assert_eq!((moved.project_id, moved.total), (Some(secret), 2));
    assert_eq!(tree_folder(&core, novels).project_id, Some(secret));
    for id in [essay, dune, citer] {
        assert!(memo(&core, id).confidential, "{id}");
    }
    assert_eq!(memo(&core, essay).project_id, Some(secret));
    assert!(!memo(&core, bystander).confidential);
    // The trashed note moved and turned confidential too: restored, it is in the folder, secret.
    let restored = core.restore_memo(gone).unwrap();
    assert_eq!((restored.project_id, restored.folder_id, restored.confidential), (Some(secret), Some(novels), true));
    // Its jobs were cancelled, the notes' revision went up, nothing is left to spread.
    let status: String = core.db().with(|c| c.query_row("SELECT status FROM jobs WHERE memo_id=?1", [essay], |r| r.get(0))).unwrap();
    assert_eq!(status, "cancelled");
    assert!(core.db().notes_rev().unwrap() > rev);
    assert!(core.db().spread_now().unwrap().is_empty());
    // Moved out to a public project: nothing becomes public.
    core.move_memo_folder(reading, None, Some(cygne), None).unwrap();
    for id in [essay, dune, gone, citer] {
        assert!(memo(&core, id).confidential, "{id}");
    }
    assert_eq!(memo(&core, essay).project_id, Some(cygne));
    // A folder never reaches the agent through a note it cannot read.
    assert!(core.db().public_memo_folder_paths().unwrap().is_empty());
}

#[test]
fn deleting_a_folder_trashes_its_notes_and_a_restored_note_goes_to_its_project_root() {
    let core = core();
    let cygne = project(&core, "Cygne", false);
    let budget = folder(&core, "Budget", None, Some(cygne));
    let q1 = folder(&core, "T1", Some(budget), None);
    let kept_folder = folder(&core, "Autre", None, Some(cygne));
    let plan = note(&core, "Plan", Some(budget), None);
    let detail = note(&core, "Détail", Some(q1), None);
    let secret = core
        .create_memo_in(MemoInput { title: Some("Salaires".into()), confidential: Some(true), ..Default::default() }, Some(q1), None)
        .unwrap()
        .id;
    let earlier = note(&core, "Ancien", Some(q1), None);
    core.delete_memo(earlier).unwrap();
    let elsewhere = note(&core, "Ailleurs", Some(kept_folder), None);
    let rev = core.db().notes_rev().unwrap();

    assert_eq!(core.delete_memo_folder(budget).unwrap(), 3);
    let tree = core.memo_folder_tree().unwrap();
    assert_eq!(tree.folders.iter().map(|f| f.id).collect::<Vec<_>>(), [kept_folder]);
    assert!(core.db().notes_rev().unwrap() > rev);
    let trash: Vec<i64> = core.list_trashed_memos(None, None).unwrap().memos.iter().map(|m| m.id).collect();
    for id in [plan, detail, secret, earlier] {
        assert!(trash.contains(&id), "{id}");
        assert!(core.memo(id).is_err(), "{id}");
    }
    assert_eq!(memo(&core, elsewhere).folder_id, Some(kept_folder));
    for id in [plan, earlier, secret] {
        let restored = core.restore_memo(id).unwrap();
        assert_eq!((restored.project_id, restored.folder_id), (Some(cygne), None), "{id}");
    }
    assert!(memo(&core, secret).confidential, "a confidential note stays so through the trash");
    assert_eq!(core.delete_memo_folder(budget).unwrap_err().to_string(), "dossier introuvable");
}

#[test]
fn project_deletion_and_merge_take_the_folders_with_the_notes() {
    let core = core();
    let cygne = project(&core, "Cygne", false);
    let nova = project(&core, "Nova", false);
    let atlas = project(&core, "Atlas", false);
    let budget = folder(&core, "Budget", None, Some(cygne));
    let q1 = folder(&core, "T1", Some(budget), None);
    let plan = note(&core, "Plan", Some(q1), None);
    core.merge_projects(cygne, nova).unwrap();
    assert_eq!((tree_folder(&core, budget).project_id, tree_folder(&core, q1).project_id), (Some(nova), Some(nova)));
    assert_eq!((memo(&core, plan).project_id, memo(&core, plan).folder_id), (Some(nova), Some(q1)));
    core.delete_project(nova, false).unwrap();
    core.delete_project(atlas, false).unwrap();
    assert_eq!((tree_folder(&core, budget).project_id, tree_folder(&core, q1).project_id), (None, None));
    assert_eq!((memo(&core, plan).project_id, memo(&core, plan).folder_id), (None, Some(q1)));
    // Every note's folder is one of its project's.
    let inconsistent: i64 = core
        .db()
        .with(|c| {
            c.query_row(
                "SELECT count(*) FROM memos m JOIN memo_folders f ON f.id = m.folder_id WHERE f.project_id IS NOT m.project_id",
                [],
                |r| r.get(0),
            )
        })
        .unwrap();
    assert_eq!(inconsistent, 0);
}

#[test]
fn a_duplicate_stays_in_its_folder() {
    let core = core();
    let reading = folder(&core, "Lectures", None, None);
    let id = note(&core, "Dune", Some(reading), None);
    assert_eq!(core.duplicate_memo(id).unwrap().folder_id, Some(reading));
}

#[test]
fn folder_errors_are_translated() {
    for (fr, en) in [
        ("dossier introuvable", "folder not found"),
        ("ce dossier n'est pas dans ce projet", "this folder is not in this project"),
        ("un dossier porte déjà ce nom ici", "a folder already has this name here"),
        ("un dossier ne peut pas aller dans l'un de ses sous-dossiers", "a folder cannot go into one of its own sub-folders"),
        ("le nom du dossier est vide", "the folder name is empty"),
        ("le nom d'un dossier ne contient pas de « / »", "a folder name cannot contain “/”"),
    ] {
        assert_eq!(crate::i18n_messages::localize("en", fr), en);
    }
}

/// Several notes trashed at once (#1242): one transaction, one event, the rules of a single
/// deletion for each (blank ones removed outright, confidential ones alike), unknown and
/// already-trashed ids left out, the ids checked before anything is deleted.
#[test]
fn several_notes_go_to_the_trash_at_once() {
    let core = core();
    let plan = note(&core, "Plan", None, None);
    let secret = core
        .create_memo(MemoInput { title: Some("Salaires".into()), body: Some("x".into()), confidential: Some(true), ..Default::default() })
        .unwrap()
        .id;
    let blank = note(&core, "Brouillon", None, None);
    core.update_memo(blank, MemoInput { title: Some(" ".into()), body: Some("\n".into()), ..Default::default() }).unwrap();
    let earlier = note(&core, "Ancien", None, None);
    core.delete_memo(earlier).unwrap();
    let kept = note(&core, "Ailleurs", None, None);
    let job = core.db().enqueue_memo_job(JobKind::RewriteMemo, plan, &serde_json::json!({ "local": false })).unwrap();
    assert!(job.is_some());
    core.db().delete_runtime("backups_outdated").unwrap();
    let rev = core.db().notes_rev().unwrap();
    let mut rx = core.subscribe();

    // Refused as a whole: nothing deleted.
    let too_many: Vec<i64> = (1..=i64::try_from(super::MAX_BULK_IDS).unwrap() + 1).collect();
    assert_eq!(core.delete_memos(&too_many).unwrap_err().to_string(), "trop d'éléments dans ids (plus de 1000)");
    assert_eq!(core.delete_memos(&[plan, 0]).unwrap_err().to_string(), "identifiant invalide dans ids : « 0 »");
    assert!(core.memo(plan).is_ok());
    assert!(rx.try_recv().is_err(), "a refused deletion tells nobody");

    let out = core.delete_memos(&[secret, plan, 9999, blank, earlier, plan]).unwrap();
    assert_eq!(out, MemosDeletion { trashed: vec![secret, plan], removed: vec![blank], not_found: vec![9999, earlier] });
    let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    assert_eq!(events.len(), 1, "one event for the whole deletion: {events:?}");
    let trash: Vec<i64> = core.list_trashed_memos(None, None).unwrap().memos.iter().map(|m| m.id).collect();
    for id in [secret, plan, earlier] {
        assert!(trash.contains(&id) && core.memo(id).is_err(), "{id}");
    }
    assert!(!trash.contains(&blank), "a blank note leaves nothing in the trash");
    assert!(core.memo(kept).is_ok());
    let jobs: i64 = core.db().with(|c| c.query_row("SELECT count(*) FROM jobs WHERE memo_id=?1", [plan], |r| r.get(0))).unwrap();
    assert_eq!(jobs, 0, "its jobs went with it");
    assert!(core.db().notes_rev().unwrap() > rev, "a public note with text was withdrawn");
    assert!(core.db().get_runtime("backups_outdated").unwrap().is_some(), "the blank note's earlier text leaves the backups");
    assert!(core.restore_memo(secret).unwrap().confidential, "a confidential note stays so through the trash");

    // Only confidential or blank notes: an agent could have read none of them.
    let rev = core.db().notes_rev().unwrap();
    assert_eq!(core.delete_memos(&[secret]).unwrap().trashed, [secret]);
    assert_eq!(core.db().notes_rev().unwrap(), rev);
    // Nothing found: nothing happens, nobody is told.
    let mut rx = core.subscribe();
    assert_eq!(core.delete_memos(&[secret, 9999]).unwrap().not_found, [secret, 9999]);
    assert_eq!(core.delete_memos(&[]).unwrap(), MemosDeletion::default());
    assert!(rx.try_recv().is_err());
}

/// Several notes moved at once (#1242): to a folder (its project's rules: confidentiality only
/// goes up) or a project's root, all or nothing, one event; unknown and trashed ids left out.
#[test]
fn several_notes_move_at_once_all_or_nothing() {
    let core = core();
    let cygne = project(&core, "Cygne", false);
    let vault = project(&core, "Coffre", true);
    let budget = folder(&core, "Budget", None, Some(cygne));
    let a = note(&core, "Plan", None, None);
    let b = note(&core, "Détail", Some(budget), None);
    let gone = note(&core, "Ancien", None, None);
    core.delete_memo(gone).unwrap();
    let mut rx = core.subscribe();

    let out = core.move_memos(&[a, gone, b, 9999], Some(budget), None).unwrap();
    assert_eq!(out, MemosMove { moved: vec![a, b], not_found: vec![gone, 9999] });
    assert_eq!((memo(&core, a).project_id, memo(&core, a).folder_id), (Some(cygne), Some(budget)));
    let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    assert_eq!(events.len(), 1, "{events:?}");
    // Already there: nothing changes, nobody is told.
    core.move_memos(&[a, b], Some(budget), None).unwrap();
    assert!(rx.try_recv().is_err());

    // A refused destination moves none of them.
    assert_eq!(core.move_memos(&[a, b], Some(9999), None).unwrap_err().to_string(), "dossier introuvable");
    assert_eq!(memo(&core, a).folder_id, Some(budget));
    assert!(core.move_memos(&[a, 0], None, None).is_err());

    // Into a confidential project, then out of it: confidential, and they stay so.
    core.move_memos(&[a, b], None, Some(vault)).unwrap();
    for id in [a, b] {
        let m = memo(&core, id);
        assert_eq!((m.project_id, m.folder_id, m.confidential), (Some(vault), None, true), "{id}");
    }
    core.move_memos(&[a, b], None, None).unwrap();
    for id in [a, b] {
        let m = memo(&core, id);
        assert_eq!((m.project_id, m.confidential), (None, true), "{id}");
    }
}
