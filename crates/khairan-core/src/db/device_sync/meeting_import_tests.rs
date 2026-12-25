//! The file of a meeting, or of a project, imported on two of the user's computers before either heard of the other.
//! Made-up data only.

use super::joining::ARCHIVED;
use super::meeting_testing::*;
use super::projects::KEEP_DAYS;
use super::snapshot::Snapshot;
use super::testing::*;
use crate::db::Db;
use crate::db::projects::NewProject;
use crate::db::shares::{ImportedProject, ProjectInto};
use crate::device_sync::stamp::Stamp;
use crate::device_sync::state::{IMPORT, PROJECT as IN_PROJECT, SECRET, TRASHED};
use crate::model::{CorrelationMode, ProjectSettings};
use crate::share::{FORMAT, ImportOptions, KIND_PROJECT, Manifest, SharedMeeting, SharedProject};
use serde_json::{Value, from_value, json};
use std::collections::BTreeMap;

/// The meeting and the project of the files.
const SHARED: &str = "a3f1c2d4-0000-4000-8000-000000000001";
const PROJECT: &str = "a3f1c2d4-0000-4000-8000-0000000000aa";

/// The files a colleague sent: the evening of the meeting, and the day after.
const FIRST: (&str, &str) = ("2026-12-01T18:00:00Z", "# Point");
const SECOND: (&str, &str) = ("2026-12-02T08:00:00Z", "# Point, relu");

/// The meeting of the files, summed up as `summary`.
fn shared(summary: &str) -> Value {
    json!({
        "share_id": SHARED, "title": "Point", "started_at": "2026-12-01T08:30:00Z", "ended_at": "2026-12-01T09:30:00Z",
        "summary": { "markdown": summary, "provider": "claude" },
        "decisions": [{ "text": "Livrer mardi" }],
        "actions": [
            { "owner": "Camille", "text": "Relire", "status": "open" },
            { "owner": "Paul", "text": "Ranger", "status": "done" },
        ],
        "segments": [
            { "ts": "2026-12-01T08:30:00Z", "t0": 0.0, "t1": 4.5, "speaker": "Camille", "text": "Bonjour." },
            { "ts": "2026-12-01T08:30:10Z", "t0": 10.0, "t1": 14.5, "speaker": "Paul", "text": "On livre mardi." },
        ],
        "notes": [{ "ts": "2026-12-01T08:31:00Z", "text": "Prévenir le port" }],
        "chapters": [{ "segment": 0, "title": "Ouverture" }],
        "tags": ["Cygne"],
    })
}

/// Imports the file of the meeting: its row.
fn import_as(db: &Db, (exported, summary): (&str, &str), options: &ImportOptions) -> String {
    import_file(db, exported, &shared(summary), options).unwrap().meeting_id
}

fn import(db: &Db) -> String {
    import_as(db, FIRST, &ImportOptions::default())
}

/// Imports the file of the project, with the meeting: its row.
fn import_project(db: &Db, confidential: bool) -> i64 {
    let manifest: Manifest = from_value(json!({
        "format": FORMAT, "version": 1, "kind": KIND_PROJECT, "exported_at": FIRST.0, "transcript": true, "meetings": [SHARED],
    }))
    .unwrap();
    let meeting: SharedMeeting = from_value(shared(FIRST.1)).unwrap();
    let settings = ProjectSettings { confidential, ..Default::default() };
    let project = NewProject { name: "Cygne", context: "Le site du port", template: Some("standard"), language: None, settings: &settings };
    let imported = ImportedProject {
        manifest: &manifest,
        project: &SharedProject { share_id: PROJECT.into(), template: Default::default() },
        meetings: vec![(&meeting, false)],
        into: ProjectInto::New(project),
        update: false,
        fallback_title: "Réunion importée",
        correlation: CorrelationMode::default(),
    };
    db.import_shared_project(&imported).unwrap().0.project_id
}

/// What it shows, but for what a confidential meeting keeps to it: each has its own, as it read it from the file, with the
/// second it did.
fn in_the_open(d: &Device) -> BTreeMap<String, Value> {
    let secret: Vec<String> = column(d, "SELECT id FROM meetings WHERE confidential=1").iter().map(|id| d.name(id)).collect();
    let stays = |path: &str| secret.iter().any(|name| path.contains(name.as_str())) && !path.ends_with(" secret");
    d.shown().into_iter().filter(|(path, _)| !stays(path)).collect()
}

/// What the first of two computers did of the file, then the second: what `read` finds, the same on both whichever hears
/// of the other first.
fn one_after_the_other<R: PartialEq + std::fmt::Debug>(one: Act<'_>, two: Act<'_>, read: impl Fn(&Db, &str) -> R) -> R {
    let mut found = Vec::new();
    for the_first_reads_first in [true, false] {
        let (a, b) = pair();
        one(&a, "");
        capture(&a);
        later();
        two(&b, "");
        capture(&b);
        if the_first_reads_first {
            a.read(&b);
        }
        sync(&a, &b);
        assert_eq!((count(&a, "meetings"), count(&b, "meetings")), (1, 1));
        assert_eq!(in_the_open(&a), in_the_open(&b));
        for d in [&a, &b] {
            assert_eq!(d.waiting(), Vec::<String>::new());
            found.push(read(d, &column(d, "SELECT id FROM meetings")[0]));
        }
    }
    let first = found.swap_remove(0);
    assert!(found.iter().all(|other| *other == first), "{first:?} {found:?}");
    first
}

fn title(db: &Db, id: &str) -> Option<String> {
    db.get_meeting(id).unwrap().and_then(|m| m.title)
}

fn summary(db: &Db, id: &str) -> Option<String> {
    db.get_report(id).unwrap().map(|r| r.markdown)
}

#[test]
fn what_was_changed_in_an_imported_meeting_outlives_a_later_import_of_its_file() {
    let change = |d: &Db, _: &str| {
        let id = &import(d);
        later();
        d.rename_meeting(id, "Point Cygne").unwrap();
        ignore(d.edit_report(id, "# Relu").unwrap());
        ignore(d.update_decision(decision(d, id, "Livrer mardi"), "Livrer jeudi").unwrap());
        ignore(d.update_action(action(d, id, "Relire"), Some("Relire tout"), None, None).unwrap());
        d.set_action_status(action(d, id, "Ranger"), "open").unwrap();
        correct(d, id, 2, "On livre jeudi.");
        d.update_note(d.notes(id).unwrap()[0].id, "Prévenir le port avant midi").unwrap();
        run(d, "UPDATE chapters SET title='Accueil'", &[]);
    };
    let all = one_after_the_other(&change, &|d, _| ignore(import(d)), |d, id| {
        (
            (title(d, id), summary(d, id)),
            (decisions(d, id), actions(d, id)),
            (transcript(d, id), lines(d, id), column(d, "SELECT title FROM chapters")),
        )
    });
    assert_eq!(all.0, (Some("Point Cygne".into()), Some("# Relu".into())));
    assert_eq!(all.1, (vec!["Livrer jeudi".into()], vec!["Camille: Relire tout".into(), "Paul: Ranger".into()]));
    let (said, typed) = (vec!["1 Bonjour.".into(), "2 On livre jeudi.".into()], vec!["Prévenir le port avant midi".into()]);
    assert_eq!(all.2, (said, typed, vec!["Accueil".into()]));
}

#[test]
fn a_meeting_that_went_comes_back_with_a_later_import_of_its_file() {
    let goes: [Act<'_>; 2] = [&|d, _| ignore(d.delete_meeting(&import(d)).unwrap()), &|d, _| ignore(d.trash_meeting(&import(d)).unwrap())];
    for goes in goes {
        let all = one_after_the_other(goes, &|d, _| ignore(import(d)), |d, id| (title(d, id), decisions(d, id), transcript(d, id)));
        let said = vec!["1 Bonjour.".into(), "2 On livre mardi.".into()];
        assert_eq!(all, (Some("Point".into()), vec!["Livrer mardi".into()], said));
    }
}

/// It is what the user says in importing the file, not the file.
#[test]
fn whoever_imports_a_file_last_says_where_it_goes_and_that_it_is_confidential() {
    let into = |name: &'static str| {
        move |d: &Db, _: &str| {
            let project = d.insert_project(name).unwrap();
            import_as(d, FIRST, &ImportOptions { project_id: Some(project), ..Default::default() });
        }
    };
    let project = |d: &Db, _: &str| column(d, "SELECT name FROM projects JOIN meetings ON project_id=projects.id");
    assert_eq!(one_after_the_other(&into("Brindille"), &into("Hublot"), project), ["Hublot"]);
    assert_eq!(one_after_the_other(&into("Hublot"), &into("Brindille"), project), ["Brindille"]);

    let opened = |d: &Db, _: &str| {
        let id = import_as(d, FIRST, &ImportOptions { confidential: true, ..Default::default() });
        capture(d);
        d.set_confidential(&id, false).unwrap();
    };
    let secret = |d: &Db, _: &str| ignore(import_as(d, FIRST, &ImportOptions { confidential: true, ..Default::default() }));
    let is_secret = |d: &Db, id: &str| d.get_meeting(id).unwrap().unwrap().confidential;
    assert!(one_after_the_other(&opened, &secret, is_secret));
    // Nothing was typed in it here: the file says it all, and it was opened since.
    assert!(!one_after_the_other(&secret, &opened, is_secret));
}

#[test]
fn nobody_hears_of_what_was_imported_as_confidential() {
    let (a, b) = pair();
    let secret = import_as(&a, FIRST, &ImportOptions { confidential: true, ..Default::default() });
    let project = import_project(&b, true);
    sync(&a, &b);
    assert!(a.all().keys().chain(b.all().keys()).all(|path| path.starts_with("device ")));
    a.set_confidential(&secret, false).unwrap();
    lock_project(&b, project, false);
    sync(&a, &b);
    assert_eq!(decisions(&a, &secret), ["Livrer mardi"]);
    assert_eq!(column(&a, "SELECT name FROM projects"), ["Cygne"]);
}

#[test]
fn of_two_files_of_a_meeting_the_one_written_last_counts() {
    let import_a = |sent: (&'static str, &'static str)| move |d: &Db, _: &str| ignore(import_as(d, sent, &ImportOptions::default()));
    for (one, two) in [(FIRST, SECOND), (SECOND, FIRST)] {
        assert_eq!(one_after_the_other(&import_a(one), &import_a(two), summary).as_deref(), Some(SECOND.1));
    }
}

#[test]
fn what_was_changed_in_an_imported_project_outlives_a_later_import_of_its_file() {
    let change = |d: &Db, _: &str| {
        let project = import_project(d, false);
        later();
        d.update_project(project, "Cygne 2", Some("Le site du port et ses quais"), Some("retro"), None).unwrap();
        lock_project(d, project, true);
        capture(d);
        lock_project(d, project, false);
    };
    let read = |d: &Db, _: &str| column(d, "SELECT name || ', ' || context || ', ' || template || ', ' || confidential FROM projects");
    let project = one_after_the_other(&change, &|d, _| ignore(import_project(d, false)), read);
    assert_eq!(project, ["Cygne 2, Le site du port et ses quais, retro, 0"]);
}

/// Its meetings are read with it, before the user changes anything in them.
#[test]
fn what_was_typed_in_a_meeting_just_imported_with_its_project_outlives_a_later_import_of_its_file() {
    let change = |d: &Db, _: &str| {
        import_project(d, false);
        later();
        d.rename_meeting(&column(d, "SELECT id FROM meetings")[0], "Point du port").unwrap();
    };
    let title = one_after_the_other(&change, &|d, _| ignore(import_project(d, false)), title);
    assert_eq!(title.as_deref(), Some("Point du port"));
}

/// Until the whole group is read, what is here is not told from it: it may be the same thing.
#[test]
fn a_project_imported_while_the_group_is_read_is_the_one_called_the_same() {
    let (a, b) = (Device::first(1), Device::joining(2));
    project(&a, "Cygne", "Le site du port");
    import_project(&b, false);
    sync(&a, &b);
    assert_eq!((count(&a, "projects"), count(&b, "projects")), (1, 1));
    assert_eq!(a.all(), b.all());
}

/// Whenever it is imported. Where it goes, whether it is confidential or kept, is for whoever imports it to say.
#[test]
fn what_a_file_says_is_as_old_as_the_file() {
    let day = |day: u32| format!("2026-12-{day:02}T09:00:00Z");
    let of = |day: i64| Some(Stamp::before(1_796_115_600_000 + (day - 1) * 86_400_000, 0));
    let file = |exported: u32, imported: u32| {
        let mut s = Snapshot::of(&day(imported), false);
        s.set_at("summary", json!("# Point"), &day(1));
        s.set_at("title", json!("Point"), &day(3));
        s.came_from_a_file(&day(exported), &day(imported));
        s
    };
    let all = |s: &Snapshot| ["summary", "title", "context"].map(|path| s.of_the_file(path));
    // What seems to be of after the file was written was in it.
    assert_eq!(all(&file(2, 4)), [of(1), of(2), of(2)]);
    // The clock of whoever wrote it was ahead.
    assert_eq!(all(&file(5, 4)), [of(1), of(3), of(4)]);
    for path in [IMPORT, IN_PROJECT, SECRET, TRASHED, ARCHIVED, KEEP_DAYS] {
        assert_eq!(file(2, 4).of_the_file(path), None, "{path}");
    }
    let mut typed = Snapshot::of(&day(4), false);
    typed.set("title", json!("Point"));
    assert_eq!(typed.of_the_file("title"), None);
}
