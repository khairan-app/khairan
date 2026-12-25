//! The documents of projects merged on one device, or on two.

use super::testing::*;
use crate::db::Db;
use crate::device_sync::state::Kind;

/// Every document, with the name of its project.
fn docs(db: &Db) -> Vec<String> {
    column(db, "SELECT p.name || ' / ' || f.name FROM project_files f JOIN projects p ON p.id = f.project_id ORDER BY 1")
}

fn delete_docs(db: &Db, project: &str, how_many: usize) {
    let sql = format!("SELECT f.id FROM project_files f JOIN projects p ON p.id = f.project_id WHERE p.name = '{project}' ORDER BY f.id");
    for id in column(db, &sql).into_iter().take(how_many) {
        ignore(db.delete_project_file(id.parse().unwrap()).unwrap());
    }
}

/// Twice: the first exchange may bring something back, which the second one tells.
fn meet(a: &Device, b: &Device) {
    sync(a, b);
    sync(a, b);
    assert_eq!(docs(a), docs(b));
    assert_eq!(a.shown(), b.shown());
    for d in [a, b] {
        assert_eq!(d.shown(), d.all());
    }
}

/// Two computers, each with Cygne, which has a document, and Brindille: their ids on the first one.
fn two_projects() -> (Device, Device, i64, i64) {
    let (a, b) = pair();
    let (cygne, brindille) = (project(&a, "Cygne", "Un"), project(&a, "Brindille", "Deux"));
    a.add_project_file(cygne, "cadrage.md", "md", 12, "Objectif du site", false).unwrap();
    sync(&a, &b);
    (a, b, cygne, brindille)
}

/// Cygne is merged into Brindille on the first computer, and changed meanwhile on the second one: it is back.
fn merged_and_back() -> (Device, Device, i64, i64) {
    let (a, b, cygne, brindille) = two_projects();
    let there = b.same(&a, Kind::Project, cygne);
    ignore(a.merge_projects(cygne, brindille).unwrap());
    b.update_project(there, "Cygne", Some("Un, corrigé"), None, None).unwrap();
    meet(&a, &b);
    assert_eq!(docs(&a), ["Brindille / cadrage.md", "Cygne / cadrage.md"]);
    let back = a.same(&b, Kind::Project, there);
    (a, b, back, brindille)
}

#[test]
fn a_document_of_a_merged_project_that_is_back_is_deleted_from_one_of_the_two_only() {
    for (first, from, left) in
        [(true, "Cygne", "Brindille"), (true, "Brindille", "Cygne"), (false, "Cygne", "Brindille"), (false, "Brindille", "Cygne")]
    {
        let (a, b, ..) = merged_and_back();
        delete_docs(if first { &a } else { &b }, from, 1);
        meet(&a, &b);
        assert_eq!(docs(&a), [format!("{left} / cadrage.md")], "deleted from {from}, on the first: {first}");
    }
}

#[test]
fn a_project_merged_again_once_it_is_back_brings_its_document_again() {
    let (a, b, cygne, brindille) = merged_and_back();
    ignore(a.merge_projects(cygne, brindille).unwrap());
    meet(&a, &b);
    assert_eq!(docs(&a), ["Brindille / cadrage.md", "Brindille / cadrage.md"]);
    delete_docs(&b, "Brindille", 1);
    meet(&a, &b);
    assert_eq!(docs(&a), ["Brindille / cadrage.md"]);
}

#[test]
fn a_document_has_the_name_of_its_file_whatever_that_is() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "Un");
    for name in ["Plan\ndu site.md".to_string(), format!("{}.md", "n".repeat(600))] {
        a.add_project_file(p, &name, "md", 12, "Objectif du site", false).unwrap();
    }
    sync(&a, &b);
    let [plan, endless] = &docs(&b)[..] else { panic!("{:?}", docs(&b)) };
    assert_eq!(plan, "Cygne / Plan du site.md");
    assert!(endless.ends_with("nn…"), "{endless}");
    assert_eq!(a.shown(), b.shown());
}

#[test]
fn a_project_merged_on_two_computers_brings_its_documents_once() {
    let (a, b, cygne, brindille) = two_projects();
    let there = |id| b.same(&a, Kind::Project, id);
    let (cygne_there, brindille_there) = (there(cygne), there(brindille));
    ignore(a.merge_projects(cygne, brindille).unwrap());
    ignore(b.merge_projects(cygne_there, brindille_there).unwrap());
    meet(&a, &b);
    assert_eq!(docs(&a), ["Brindille / cadrage.md"]);
    assert_eq!(count(&a, "projects"), 1);
}
