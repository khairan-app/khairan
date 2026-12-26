#![cfg(test)]
//! Note templates (#1172) through `Core`: what a template keeps, its confidentiality, its place
//! apart from the notes. Invented data only.

use crate::Db;
use crate::core::{Core, MemoInput, NoteTemplate};
use crate::model::*;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn project(core: &Core, name: &str) -> i64 {
    core.create_project(name).unwrap().project.id
}

fn set_confidential(core: &Core, project: i64, on: bool) {
    core.set_project_settings(project, &ProjectSettings { confidential: on, ..Default::default() }).unwrap();
}

fn note(core: &Core, title: &str, body: &str, project: Option<i64>, confidential: bool) -> i64 {
    let input = MemoInput {
        title: Some(title.into()),
        body: Some(body.into()),
        project_id: project.map(Some),
        confidential: Some(confidential),
        ..Default::default()
    };
    core.create_memo(input).unwrap().id
}

fn own(core: &Core) -> Vec<NoteTemplate> {
    core.note_templates().unwrap().into_iter().filter(|t| !t.builtin).collect()
}

#[test]
fn a_template_keeps_the_text_the_tags_and_the_project_of_its_note() {
    let core = core();
    let cygne = project(&core, "Cygne");
    let id = note(&core, "Point hebdo", "## Fait\n\n## À faire\n", Some(cygne), false);
    core.set_memo_tags(id, &["revue".into(), "hebdo".into()]).unwrap();

    let saved = core.save_note_template(id, "  Revue de semaine ", false).unwrap();
    assert_eq!((saved.name.as_str(), saved.confidential, saved.builtin), ("Revue de semaine", false, false));
    let t = core.note_template(saved.id).unwrap();
    assert_eq!(t.body, "## Fait\n\n## À faire\n");
    assert_eq!(t.tags, ["hebdo", "revue"]);
    assert_eq!(t.project_id, Some(cygne));
    assert!(!t.confidential);
}

#[test]
fn a_name_already_used_is_refused_unless_replacing() {
    let core = core();
    let first = note(&core, "Un", "premier", None, false);
    let second = note(&core, "Deux", "second", None, false);
    let saved = core.save_note_template(first, "Hebdo", false).unwrap();

    let err = core.save_note_template(second, "HEBDO", false).unwrap_err().to_string();
    assert_eq!(err, "un modèle porte déjà ce nom");
    assert_eq!(core.note_template(saved.id).unwrap().body, "premier");

    let replaced = core.save_note_template(second, "HEBDO", true).unwrap();
    assert_eq!((replaced.id, replaced.name.as_str()), (saved.id, "HEBDO"));
    assert_eq!(core.note_template(saved.id).unwrap().body, "second");
    assert_eq!(own(&core).len(), 1);
}

#[test]
fn a_template_is_renamed_and_deleted_but_never_to_a_name_in_use() {
    let core = core();
    let id = note(&core, "Un", "texte", None, false);
    let a = core.save_note_template(id, "Alpha", false).unwrap();
    let b = core.save_note_template(id, "Bêta", false).unwrap();

    assert_eq!(core.rename_note_template(b.id, "ALPHA").unwrap_err().to_string(), "un modèle porte déjà ce nom");
    assert_eq!(core.rename_note_template(b.id, "bêta").unwrap().name, "bêta", "its own name, another case");
    assert_eq!(core.rename_note_template(b.id, "Gamma").unwrap().name, "Gamma");
    assert_eq!(core.rename_note_template(b.id, "  ").unwrap_err().to_string(), "le nom du modèle est vide");
    core.delete_note_template(a.id).unwrap();
    assert_eq!(own(&core).iter().map(|t| t.name.clone()).collect::<Vec<_>>(), ["Gamma"]);
    assert_eq!(core.note_template(a.id).unwrap_err().to_string(), "modèle introuvable");
}

#[test]
fn three_built_in_templates_come_after_the_user_s_own_and_cannot_be_changed() {
    let core = core();
    let id = note(&core, "Un", "texte", None, false);
    core.save_note_template(id, "Zèbre", false).unwrap();
    let all = core.note_templates().unwrap();
    assert_eq!(all.len(), 4);
    assert!(!all[0].builtin && all[1..].iter().all(|t| t.builtin && !t.confidential));
    assert_eq!(
        all[1..].iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        ["Entretien en tête-à-tête", "Revue de la semaine", "Fiche de lecture"]
    );
    for t in &all[1..] {
        assert!(core.note_template(t.id).unwrap().body.contains("## "), "{}", t.name);
        assert!(core.rename_note_template(t.id, "Autre").is_err());
        assert!(core.delete_note_template(t.id).is_err());
    }
    assert!(core.note_template(all[1].id).unwrap().body.contains("{date}"));
}

#[test]
fn a_template_remembers_that_its_note_was_confidential() {
    let core = core();
    // By its own switch.
    let own_switch = note(&core, "Un", "texte", None, true);
    // By its project.
    let secret = project(&core, "Merle");
    set_confidential(&core, secret, true);
    let by_project = note(&core, "Deux", "texte", Some(secret), false);
    // By what it cites.
    let citing = note(&core, "Trois", &format!("voir [Un](steno:note/{own_switch})"), None, false);
    let public = note(&core, "Quatre", "texte", None, false);

    for (id, name, confidential) in [(own_switch, "a", true), (by_project, "b", true), (citing, "c", true), (public, "d", false)] {
        let saved = core.save_note_template(id, name, false).unwrap();
        assert_eq!(saved.confidential, confidential, "{name}");
        assert_eq!(core.note_template(saved.id).unwrap().confidential, confidential, "{name}");
    }
}

#[test]
fn a_template_of_a_project_made_confidential_stays_so_when_the_project_is_public_again_or_gone() {
    let core = core();
    let [public_again, gone] = ["Cygne", "Merle"].map(|name| {
        let p = project(&core, name);
        let id = note(&core, name, "texte", Some(p), false);
        let saved = core.save_note_template(id, name, false).unwrap();
        set_confidential(&core, p, true);
        assert!(core.note_template(saved.id).unwrap().confidential, "{name}");
        (p, saved.id)
    });
    set_confidential(&core, public_again.0, false);
    core.delete_project(gone.0, false).unwrap();
    for (_, id) in [public_again, gone] {
        assert!(core.note_template(id).unwrap().confidential);
    }
    assert!(own(&core).iter().all(|t| t.confidential));
}

#[test]
fn a_template_follows_its_project_merged_into_another() {
    let core = core();
    for (from, into, secret) in [("Cygne", "Merle", true), ("Héron", "Pinson", false)] {
        let (a, b) = (project(&core, from), project(&core, into));
        set_confidential(&core, b, secret);
        let id = note(&core, from, "texte", Some(a), false);
        let saved = core.save_note_template(id, from, false).unwrap();
        core.merge_projects(a, b).unwrap();
        let t = core.note_template(saved.id).unwrap();
        assert_eq!((t.project_id, t.confidential), (Some(b), secret), "{from}");
    }
}

#[test]
fn a_deleted_template_is_in_no_backup_and_replacing_one_is_as_editing_a_note() {
    let core = core();
    let outdated = || core.db().get_runtime("backups_outdated").unwrap().is_some();
    let id = note(&core, "Un", "texte", None, false);
    core.save_note_template(id, "a", false).unwrap();
    // As a note whose text is replaced: the backups are left as they are.
    core.update_memo(id, MemoInput { body: Some("autre".into()), ..Default::default() }).unwrap();
    let saved = core.save_note_template(id, "a", true).unwrap();
    assert!(!outdated());
    core.delete_note_template(saved.id).unwrap();
    assert!(outdated());
}

#[test]
fn attached_files_become_their_label_and_other_references_stay() {
    let core = core();
    let other = note(&core, "Autre", "texte", None, false);
    // The last one is still on another device.
    let body = format!(
        "![plan](steno:file/7), [devis](steno:file/8) et ![stand](steno:file/~0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f), \
         voir [Autre](steno:note/{other}) `[x](steno:file/9)`"
    );
    let id = note(&core, "Un", &body, None, false);
    let saved = core.save_note_template(id, "a", false).unwrap();
    assert_eq!(
        core.note_template(saved.id).unwrap().body,
        format!("plan, devis et stand, voir [Autre](steno:note/{other}) `[x](steno:file/9)`")
    );
}

#[test]
fn a_note_without_text_and_a_note_in_the_trash_make_no_template() {
    let core = core();
    let empty = core.create_memo(MemoInput { title: Some("Titre seul".into()), ..Default::default() }).unwrap().id;
    assert_eq!(core.save_note_template(empty, "a", false).unwrap_err().to_string(), "cette note n’a pas de texte à garder");
    let gone = note(&core, "Un", "texte", None, false);
    core.delete_memo(gone).unwrap();
    assert_eq!(core.save_note_template(gone, "a", false).unwrap_err().to_string(), "note introuvable");
    assert!(own(&core).is_empty());
}

#[test]
fn a_template_is_not_a_note_and_outlives_the_note_it_was_made_from() {
    let core = core();
    let id = note(&core, "Zibeline", "un texte introuvable", None, false);
    let saved = core.save_note_template(id, "Zibeline", false).unwrap();
    core.delete_memo(id).unwrap();
    core.empty_memo_trash().unwrap();
    assert_eq!(core.note_template(saved.id).unwrap().body, "un texte introuvable");
    assert!(core.list_memo_summaries(&MemoFilter::default()).unwrap().memos.is_empty());
    assert!(core.list_memo_summaries(&MemoFilter { query: Some("introuvable".into()), ..Default::default() }).unwrap().memos.is_empty());
}

#[test]
fn a_deleted_project_is_no_longer_the_template_s_and_an_archived_one_is_not_set() {
    let core = core();
    let cygne = project(&core, "Cygne");
    let id = note(&core, "Un", "texte", Some(cygne), false);
    let saved = core.save_note_template(id, "a", false).unwrap();
    core.db().with(|c| c.execute("UPDATE projects SET archived=1", [])).unwrap();
    assert_eq!(core.note_template(saved.id).unwrap().project_id, None);
    core.db().with(|c| c.execute("DELETE FROM projects", [])).unwrap();
    assert_eq!(core.note_template(saved.id).unwrap().project_id, None);
}

#[test]
fn delete_everything_removes_the_templates() {
    let core = core();
    let id = note(&core, "Un", "texte", None, false);
    core.save_note_template(id, "a", false).unwrap();
    core.db().delete_all().unwrap();
    assert!(own(&core).is_empty());
}
