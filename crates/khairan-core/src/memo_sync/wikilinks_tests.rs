#![cfg(test)]
//! Wikilinks in the notes of a linked folder (#1276): which note a name means, who names a note, and
//! the text left as typed on both sides. Made-up notes of the project « Cygne ».

use super::plan::Scope;
use crate::Db;
use crate::core::{Core, MemoInput};
use crate::model::*;
use std::collections::HashMap;
use std::path::PathBuf;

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

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn pass(&self) -> super::run::PassReport {
        self.core.reconcile_link(self.link, &Scope::All).unwrap()
    }

    /// The note of the file `rel`.
    fn id(&self, rel: &str) -> i64 {
        self.ids(self.link)[rel]
    }

    /// The note of each file of the link `link`.
    fn ids(&self, link: i64) -> HashMap<String, i64> {
        let paths = self.core.db().synced_paths(link).unwrap();
        HashMap::from_iter(paths.iter().map(|(id, p)| (p.clone(), *id)))
    }

    fn body(&self, id: i64) -> String {
        self.core.db().memo(id).unwrap().unwrap().body
    }

    fn means(&self, from: i64, name: &str) -> Option<i64> {
        let got = self.core.resolve_wikilinks(from, &[name.to_string()]).unwrap().remove(0)?;
        assert_eq!((got.kind, got.status, got.confidential), (LinkKind::Note, LinkStatus::Found, false));
        Some(got.target.parse().unwrap())
    }

    /// The notes citing `id`: each with its snippet.
    fn cited_by(&self, id: i64) -> Vec<(i64, String)> {
        let page = self.core.list_backlinks(&LinkRef { kind: LinkKind::Note, target: id.to_string() }, None, None).unwrap();
        assert_eq!(usize::try_from(page.total).unwrap(), page.backlinks.len());
        let mut v: Vec<_> = page.backlinks.into_iter().map(|b| (b.memo_id, b.snippet)).collect();
        v.sort();
        v
    }
}

#[test]
fn a_name_means_the_only_note_of_that_name() {
    let v = vault(&[
        ("Budget.md", "Trois postes.\n"),
        ("Points/Recette.md", "Liste des tests.\n"),
        ("Points/Réunion d’équipe.markdown", "Notes.\n"),
        ("Journal.md", "Voir [[Budget]] et [[Recette|la recette]].\n"),
    ]);
    let (budget, recette, journal) = (v.id("Budget.md"), v.id("Points/Recette.md"), v.id("Journal.md"));
    assert_eq!(v.means(journal, "Budget"), Some(budget));
    assert_eq!(v.means(journal, "budget"), Some(budget), "case aside");
    assert_eq!(v.means(journal, "Recette"), Some(recette));
    assert_eq!(v.means(journal, "Points/Recette"), Some(recette));
    // The decomposed form of « é », as macOS may write it.
    assert_eq!(v.means(journal, "Re\u{301}union d’e\u{301}quipe"), Some(v.id("Points/Réunion d’équipe.markdown")));
    for text in ["Budgets", "Bud", "Autres/Recette", "oints/Recette", "../Budget", "", "/", "Points/"] {
        assert_eq!(v.means(journal, text), None, "{text:?}");
    }
    // In the order asked, repeats included.
    let names = ["Recette", "Inconnu", "Budget", "Recette"].map(String::from);
    let got: Vec<Option<String>> = v.core.resolve_wikilinks(journal, &names).unwrap().into_iter().map(|r| r.map(|r| r.target)).collect();
    assert_eq!(got, [Some(recette.to_string()), None, Some(budget.to_string()), Some(recette.to_string())]);
    assert!(v.core.resolve_wikilinks(journal, &vec!["Budget".to_string(); 501]).is_err());
}

#[test]
fn a_name_several_notes_share_stays_text_unless_its_folder_tells() {
    let v = vault(&[
        ("Budget.md", "a\n"),
        ("2026/Budget.md", "b\n"),
        ("2026/Point.md", "c\n"),
        ("2027/Point.md", "d\n"),
        ("Archives/2027/Point.md", "e\n"),
        ("Journal.md", "f\n"),
    ]);
    let journal = v.id("Journal.md");
    assert_eq!(v.means(journal, "Point"), None);
    assert_eq!(v.means(journal, "2026/Point"), Some(v.id("2026/Point.md")));
    // The path from the linked folder wins over the end of a longer one.
    assert_eq!(v.means(journal, "2027/Point"), Some(v.id("2027/Point.md")));
    assert_eq!(v.means(journal, "Archives/2027/Point"), Some(v.id("Archives/2027/Point.md")));
    assert_eq!(v.means(journal, "Budget"), Some(v.id("Budget.md")));
}

#[test]
fn a_wikilink_counts_as_a_citation_with_its_line() {
    let v = vault(&[
        ("Budget.md", "Voir [[Budget]] lui-même.\n"),
        ("Points/Budget.md", "x\n"),
        ("Journal.md", "# Mars\nRelire **[[Budget#Postes|le budget]]** avec [[Équipe]].\nPuis [[budget]].\n"),
        ("Détail.md", "Le détail de [[Points/Budget]].\n"),
        ("Code.md", "`[[Budget]]`\n\n```\n[[Budget]]\n```\n"),
        ("Équipe.md", "Inès et Malo.\n"),
    ]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    assert_eq!(v.cited_by(budget), [(journal, "Relire le budget avec Équipe.".to_string())]);
    assert_eq!(v.cited_by(v.id("Points/Budget.md")), [(v.id("Détail.md"), "Le détail de Points/Budget.".to_string())]);
    assert_eq!(v.cited_by(v.id("Équipe.md")), [(journal, "Relire le budget avec Équipe.".to_string())]);

    // Named and cited by the same note: listed once.
    let both = format!("[le budget](steno:note/{budget}) ou [[Budget]]");
    v.core.update_memo(journal, MemoInput { body: Some(both), ..Default::default() }).unwrap();
    assert_eq!(v.cited_by(budget), [(journal, "le budget ou [[Budget]]".to_string())]);
    // The wikilink gone from the text, so is the citation.
    v.core.update_memo(journal, MemoInput { body: Some("Rien.".into()), ..Default::default() }).unwrap();
    assert_eq!(v.cited_by(budget), []);
}

#[test]
fn a_confidential_note_is_never_meant_and_makes_nothing_confidential() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "Voir [[Budget]].\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    v.core.update_memo(budget, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    // At once, before the pass that removes its file.
    assert_eq!(v.means(journal, "Budget"), None);
    assert_eq!(v.cited_by(budget), []);
    assert!(!v.core.db().memo(journal).unwrap().unwrap().confidential);
    v.pass();
    assert_eq!(v.means(journal, "Budget"), None);
    assert_eq!(v.cited_by(budget), []);
    assert!(!v.core.db().memo(journal).unwrap().unwrap().confidential);
    assert!(v.read("Journal.md").ends_with("Voir [[Budget]].\n"));
    // Another note of that name takes its place.
    v.put("Points/Budget.md", "b\n");
    v.pass();
    assert_eq!(v.means(journal, "Budget"), Some(v.id("Points/Budget.md")));
}

#[test]
fn a_note_in_the_trash_is_not_meant() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "Voir [[Budget]].\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    v.core.delete_memo(budget).unwrap();
    assert_eq!(v.means(journal, "Budget"), None);
    v.core.restore_memo(budget).unwrap();
    v.pass();
    assert_eq!(v.means(journal, "Budget"), Some(v.id("Budget.md")));
}

#[test]
fn only_the_notes_of_the_same_linked_folder_are_meant() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "[[Budget]] [[Dehors]]\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    let input = |title: &str, body: &str, project: Option<i64>| MemoInput {
        title: Some(title.into()),
        body: Some(body.into()),
        project_id: Some(project),
        ..Default::default()
    };
    let outside = v.core.create_memo(input("Dehors", "Voir [[Budget]].", None)).unwrap().id;
    assert_eq!(v.means(outside, "Budget"), None, "a note in no linked folder");
    assert_eq!(v.means(journal, "Dehors"), None, "a target in no linked folder");
    assert_eq!(v.cited_by(budget), [(journal, "Budget Dehors".to_string())]);
    // A note of the folder not written to it yet resolves already, and is listed.
    let new = v.core.create_memo(input("Neuve", "Voir [[Budget]].", Some(v.project))).unwrap().id;
    assert_eq!(v.means(new, "Budget"), Some(budget));
    assert_eq!(v.cited_by(budget).len(), 2);

    // Another linked folder with a note of the same name.
    let other = v.core.create_memo_folder("Veille", None, None).unwrap().id;
    let root = v.root.parent().unwrap().join("Veille");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("Budget.md"), "c\n").unwrap();
    std::fs::write(root.join("Lecture.md"), "[[Budget]]\n").unwrap();
    let link = v.core.db().insert_sync_link(&root.to_string_lossy(), None, Some(other)).unwrap();
    v.core.reconcile_link(link, &Scope::All).unwrap();
    let ids = v.ids(link);
    assert_eq!(v.means(ids["Lecture.md"], "Budget"), Some(ids["Budget.md"]));
    assert_eq!(v.cited_by(ids["Budget.md"]), [(ids["Lecture.md"], "Budget".to_string())]);
    assert_eq!(v.cited_by(budget).len(), 2);
}

#[test]
fn wikilinks_stay_as_typed_on_both_sides() {
    let text = "Voir [[Budget|le budget]], [[Inconnu]] et ![[plan.png]].\n";
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", text)]);
    let journal = v.id("Journal.md");
    assert_eq!(v.body(journal), text);
    assert!(v.read("Journal.md").ends_with(text));
    // Saved in Khairan: the file gets the edit, its wikilinks untouched.
    v.core.update_memo(journal, MemoInput { body: Some(format!("{text}Ajout.\n")), ..Default::default() }).unwrap();
    v.pass();
    assert!(v.read("Journal.md").ends_with(&format!("{text}Ajout.\n")));
    // Edited on both sides: two notes, each with its wikilinks.
    v.core.update_memo(journal, MemoInput { body: Some(format!("{text}Ici.\n")), ..Default::default() }).unwrap();
    let file = v.read("Journal.md").replace("Ajout.", "Là-bas, [[Budget]].");
    std::thread::sleep(std::time::Duration::from_millis(20));
    v.put("Journal.md", &file);
    let report = v.pass();
    let (kept, copy) = report.conflicts[0];
    assert_eq!(kept, journal);
    assert_eq!(v.body(kept), format!("{text}Ici.\n"));
    assert_eq!(v.body(copy), format!("{text}Là-bas, [[Budget]].\n"));
    assert_eq!(v.cited_by(v.id("Budget.md")).iter().map(|(id, _)| *id).collect::<Vec<_>>(), [kept, copy]);
}

/// Renaming a note renames its file, and leaves the other notes' text alone: a name that no longer
/// means anything stays text, and means the note again once it has its name back.
#[test]
fn renaming_a_note_leaves_the_wikilinks_of_the_others() {
    let v = vault(&[("Budget.md", "a\n"), ("Journal.md", "Voir [[Budget]] et [[Budget 2027]].\n")]);
    let (budget, journal) = (v.id("Budget.md"), v.id("Journal.md"));
    let rename = |title: &str| {
        v.core.update_memo(budget, MemoInput { title: Some(title.into()), ..Default::default() }).unwrap();
        v.pass();
    };
    rename("Budget 2027");
    assert_eq!((v.means(journal, "Budget"), v.means(journal, "Budget 2027")), (None, Some(budget)));
    assert_eq!(v.cited_by(budget).len(), 1);
    assert_eq!(v.body(journal), "Voir [[Budget]] et [[Budget 2027]].\n");
    rename("Budget");
    assert_eq!((v.means(journal, "Budget"), v.means(journal, "Budget 2027")), (Some(budget), None));
}

/// The notes a database already held when it got migration 048 are indexed at its next opening, once.
#[test]
fn notes_written_before_the_index_are_indexed_at_the_next_opening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("khairan.db");
    let rows = |db: &Db| -> Vec<(i64, String, String, String)> {
        db.with(|c| {
            c.prepare("SELECT memo_id, target, stem, typed FROM memo_wikilinks ORDER BY memo_id, target")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect()
        })
        .unwrap()
    };
    let (a, want);
    {
        let core = Core::new(Db::open(&path).unwrap(), Default::default()).unwrap();
        let note = |body: &str| core.create_memo(MemoInput { body: Some(body.into()), ..Default::default() }).unwrap().id;
        a = note("[[Points/Budget|x]] [[Équipe]] [[équipe]]");
        note("rien");
        want = rows(core.db());
        core.db().with(|c| c.execute_batch("DELETE FROM memo_wikilinks; DELETE FROM runtime WHERE key='memo_wikilinks_indexed'")).unwrap();
    }
    let row = |target: &str, stem: &str, typed: &str| (a, target.to_string(), stem.to_string(), typed.to_string());
    assert_eq!(want, [row("points/budget", "budget", "Points/Budget|x"), row("équipe", "équipe", "Équipe")]);
    let db = Db::open(&path).unwrap();
    assert_eq!(rows(&db), want);
    db.with(|c| c.execute("DELETE FROM memo_wikilinks", [])).unwrap();
    drop(db);
    assert_eq!(rows(&Db::open(&path).unwrap()), []);
}

/// Moved out of the link in Khairan, a note is not meant any more at once, even while the link does
/// not sync (its folder on a drive that is not there).
#[test]
fn a_note_moved_out_of_the_link_is_not_meant_before_the_next_pass() {
    let v = vault(&[("Budget.md", "a\n"), ("Points/Budget.md", "b\n"), ("Journal.md", "Voir [[Budget]].\n")]);
    let (budget, other, journal) = (v.id("Budget.md"), v.id("Points/Budget.md"), v.id("Journal.md"));
    assert_eq!(v.means(journal, "Budget"), Some(budget));
    std::fs::rename(&v.root, v.root.with_extension("absent")).unwrap();
    let elsewhere = v.core.create_project("Hublot").unwrap().project.id;
    v.core.update_memo(budget, MemoInput { project_id: Some(Some(elsewhere)), ..Default::default() }).unwrap();
    assert_eq!(v.means(journal, "Budget"), Some(other), "the one left in the folder");
    assert_eq!(v.cited_by(budget), []);
    assert_eq!(v.cited_by(other).len(), 1);
    assert_eq!(v.pass().state, MemoSyncState::Missing);
    assert_eq!(v.cited_by(budget), []);
}

/// Only the file's own extension is left out.
#[test]
fn a_name_that_ends_with_md_is_not_another_file() {
    let v = vault(&[("README.md", "a\n"), ("README.md.md", "b\n"), ("Journal.md", "[[README.md]] [[README.md.md]]\n")]);
    let names: Vec<String> = crate::inbound::links::wikilinks(&v.body(v.id("Journal.md"))).into_iter().map(|w| w.name).collect();
    let got: Vec<Option<i64>> = names.iter().map(|n| v.means(v.id("Journal.md"), n)).collect();
    assert_eq!(got, [Some(v.id("README.md")), Some(v.id("README.md.md"))]);
    assert_eq!(v.cited_by(v.id("README.md")).len(), 1);
    assert_eq!(v.cited_by(v.id("README.md.md")).len(), 1);
}

#[test]
fn the_menu_gives_the_name_that_means_a_note_of_the_same_folder() {
    let v = vault(&[
        ("Budget.md", "a\n"),
        ("Points/Bilan.md", "b\n"),
        ("Archives/Bilan.md", "c\n"),
        ("Note [v2].md", "d\n"),
        ("Journal.md", "e\n"),
    ]);
    let journal = v.id("Journal.md");
    let create = |title: &str, project: Option<i64>, confidential: bool| {
        let input =
            MemoInput { title: Some(title.into()), project_id: Some(project), confidential: Some(confidential), ..Default::default() };
        v.core.create_memo(input).unwrap().id
    };
    let secret = create("Bilan secret", Some(v.project), true);
    let away = create("Bilan ailleurs", None, false);
    v.pass();
    let fresh = create("Bilan tout neuf", Some(v.project), false);
    let names = |from: Option<i64>| -> HashMap<i64, Option<String>> {
        let found = v.core.find_link_targets_for(from, "", Some(&[LinkKind::Note]), None, None).unwrap();
        found.into_iter().map(|t| (t.target.parse().unwrap(), t.wikilink)).collect()
    };
    let got = names(Some(journal));
    let of = |id: i64| got[&id].as_deref();
    assert_eq!(of(v.id("Budget.md")), Some("Budget"));
    assert_eq!(of(v.id("Points/Bilan.md")), Some("Points/Bilan"), "two files share the name");
    assert_eq!(of(v.id("Archives/Bilan.md")), Some("Archives/Bilan"));
    // Its `steno:` address: a name a wikilink cannot hold, a confidential note, another place, no file yet.
    for id in [v.id("Note [v2].md"), secret, away, fresh] {
        assert_eq!(of(id), None);
    }
    for (id, name) in got.iter().filter_map(|(id, n)| Some((*id, n.as_deref()?))) {
        assert_eq!(v.means(journal, name), Some(id), "{name}");
    }
    // From a note with no file in the folder, or none at all.
    for from in [Some(secret), Some(away), Some(999), None] {
        assert!(names(from).values().all(Option::is_none), "{from:?}");
    }
}
