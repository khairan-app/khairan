//! A computer that reads the group for the first time, or was put back to an older copy.

use super::objects::Mode;
use super::testing::*;
use crate::db::Db;
use crate::device_sync::exchange::Engine;
use crate::device_sync::state::Kind;
use crate::model::ProjectSettings;

fn keeping(days: Option<i64>) -> ProjectSettings {
    ProjectSettings { retention_days: days, ..Default::default() }
}

fn retention(db: &Db, id: i64) -> Option<i64> {
    db.get_project(id).unwrap().unwrap().retention_days
}

#[test]
fn nothing_of_a_computer_is_told_before_it_has_read_the_group() {
    let a = Device::first(1);
    note(&a, "Du premier", "Une ligne");
    let b = Device::joining(2);
    let own = note(&b, "Du second", "Une ligne");
    let told = |d: &Device| d.engine.changes(device(9), None, 500).unwrap().objects.iter().map(|h| h.k).collect::<Vec<_>>();
    assert_eq!(told(&b), [Kind::Device]);
    a.read(&b);
    assert_eq!(titles(&a), ["Du premier"]);
    assert_eq!(b.device_sync_state().unwrap().unwrap().mode, Mode::Joining);
    b.read(&a);
    assert_eq!(b.device_sync_state().unwrap().unwrap().mode, Mode::Steady);
    a.read(&b);
    assert_eq!(
        (titles(&a), titles(&b)),
        (vec!["Du premier".to_string(), "Du second".into()], vec!["Du premier".to_string(), "Du second".into()])
    );
    assert_eq!(b.find(Kind::Note, &b.uid(Kind::Note, own)), Some(own));
}

#[test]
fn a_project_and_its_folders_called_the_same_are_joined() {
    let a = Device::first(1);
    let p = project(&a, "Cygne", "Le site du port");
    let f = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    note_in(&a, "Du premier", "Une ligne", Some(p), Some(f));

    let b = Device::joining(2);
    let there = project(&b, " cygne ", "Notes du second");
    let folder_there = b.create_memo_folder("ateliers", None, Some(there)).unwrap();
    let other = b.create_memo_folder("Mars", Some(folder_there), Some(there)).unwrap();
    let n = note_in(&b, "Du second", "Une ligne", Some(there), Some(other));
    sync(&a, &b);

    assert_eq!((count(&a, "projects"), count(&b, "projects")), (1, 1));
    assert_eq!((count(&a, "memo_folders"), count(&b, "memo_folders")), (2, 2));
    assert_eq!(b.same(&a, Kind::Project, p), there);
    assert_eq!(b.same(&a, Kind::Folder, f), folder_there);
    // The group's name and context stay; the other context is a document of the project.
    for (d, id) in [(&a, p), (&b, there)] {
        let found = d.get_project(id).unwrap().unwrap();
        assert_eq!((found.name.as_str(), found.context.as_str()), ("Cygne", "Le site du port"));
        assert_eq!(column(d, "SELECT text FROM project_files"), ["Notes du second"]);
    }
    assert_eq!(a.memo(a.same(&b, Kind::Note, n)).unwrap().unwrap().project_id, Some(p));
    assert_eq!(a.all(), b.all());
}

#[test]
fn projects_that_may_not_be_the_same_stay_apart() {
    let a = Device::first(1);
    for name in ["Hublot", "Brindille", "Cygne"] {
        project(&a, name, "");
    }
    let b = Device::joining(2);
    let secret = project(&b, "Hublot", "Caché");
    lock_project(&b, secret, true);
    let archived = project(&b, "Brindille", "");
    b.set_project_archived(archived, true).unwrap();
    project(&b, "Cygne", "Un");
    project(&b, "cygne", "Deux");
    sync(&a, &b);
    assert_eq!(count(&b, "projects"), 7);
    // The confidential one was not told.
    assert_eq!(count(&a, "projects"), 6);
    assert_eq!(b.get_project(secret).unwrap().unwrap().context, "Caché");
}

#[test]
fn each_computer_keeps_its_own_retention_when_it_joins() {
    for (first, second) in [(Some(30), None), (None, Some(7)), (Some(30), Some(7)), (Some(30), Some(30))] {
        let a = Device::first(1);
        let p = project(&a, "Cygne", "");
        ignore(a.set_project_settings(p, &keeping(first)).unwrap());
        let b = Device::joining(2);
        let there = project(&b, "Cygne", "");
        ignore(b.set_project_settings(there, &keeping(second)).unwrap());
        sync(&a, &b);
        sync(&a, &b);
        assert_eq!((retention(&a, p), retention(&b, there)), (first, second));
        // Chosen since, it is everyone's.
        ignore(b.set_project_settings(there, &keeping(Some(90))).unwrap());
        sync(&a, &b);
        assert_eq!((retention(&a, p), retention(&b, there)), (Some(90), Some(90)));
        // A computer that did not have the project takes the group's.
        let c = Device::joining(3);
        sync(&a, &c);
        assert_eq!(retention(&c, c.same(&a, Kind::Project, p)), Some(90));
    }
}

#[test]
fn joining_deletes_nothing_without_the_users_word() {
    let dir = tempfile::tempdir().unwrap();
    let first = Db::open(&dir.path().join("1.db")).unwrap();
    let n = note(&first, "Budget", "Une ligne");
    note(&first, "Reste", "Une ligne");
    first.backup_to(&dir.path().join("2.db")).unwrap();
    let a = Device::of(first, 1, false);
    let c = Device::joining(3);
    sync(&a, &c);
    erase(&a, n);
    sync(&a, &c);
    assert_eq!(titles(&c), ["Reste"]);

    // A copy of the same database, which still has the note.
    let b = Device::of(Db::open(&dir.path().join("2.db")).unwrap(), 2, true);
    sync(&a, &b);
    assert_eq!(titles(&b), ["Budget", "Reste"]);
    assert_eq!(b.sync_held().unwrap().unwrap().notes, 1);
    b.sync_answer(false, "fr", &mut |_| {}).unwrap();
    assert_eq!(b.sync_held().unwrap(), None);
    sync(&a, &b);
    sync(&a, &c);
    assert_eq!((titles(&a), titles(&c)), (titles(&b), titles(&b)));
}

#[test]
fn a_database_put_back_to_an_older_copy_is_read_again_and_deletes_nothing_by_itself() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::first(1);
    let gone = note(&a, "Effacée depuis", "Une ligne");
    let b = Device::of(Db::open(&dir.path().join("2.db")).unwrap(), 2, true);
    sync(&a, &b);
    b.backup_to(&dir.path().join("older.db")).unwrap();

    let later = note(&b, "Écrite depuis", "Une ligne");
    let uid = b.uid(Kind::Note, later);
    sync(&a, &b);
    erase(&a, gone);
    sync(&a, &b);
    assert_eq!(titles(&b), ["Écrite depuis"]);
    drop(b);

    let b = Device::on(Db::open(&dir.path().join("older.db")).unwrap());
    let own = note(&b, "Écrite sur la copie", "Une ligne");
    b.engine.met(a.id, a.engine.read_so_far(b.id).unwrap().as_ref()).unwrap();
    assert_eq!(b.device_sync_state().unwrap().unwrap().mode, Mode::Restored);
    sync(&a, &b);
    // What the others had of it came back, what was written on the copy went to them, and what they
    // deleted meanwhile is asked about.
    assert!(b.find(Kind::Note, &uid).is_some());
    assert!(a.find(Kind::Note, &b.uid(Kind::Note, own)).is_some());
    assert_eq!(b.sync_held().unwrap().unwrap().notes, 1);
    assert_eq!(titles(&b).len(), 3);
    b.sync_answer(true, "fr", &mut |_| {}).unwrap();
    sync(&a, &b);
    assert_eq!(
        (titles(&a), titles(&b)),
        (vec!["Écrite depuis".to_string(), "Écrite sur la copie".into()], vec!["Écrite depuis".to_string(), "Écrite sur la copie".into()])
    );
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_version_that_knows_more_reads_the_others_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("2.db");
    let a = Device::first(1);
    note(&a, "Budget", "Une ligne");
    let b = Device::of(Db::open(&path).unwrap(), 2, true);
    b.read(&a);
    let read = |d: &Device| d.engine.read_so_far(a.id).unwrap();
    let before = read(&b).unwrap();
    drop(b);
    let b = Device::on(Db::open(&path).unwrap());
    assert_eq!(read(&b), Some(before));
    // As the version before this one left it.
    run(&b, "UPDATE sync_state SET level = level - 1", &[]);
    drop(b);
    let b = Device::on(Db::open(&path).unwrap());
    assert_eq!(read(&b), None);
    b.read(&a);
    assert_eq!(titles(&b), ["Budget"]);
}
