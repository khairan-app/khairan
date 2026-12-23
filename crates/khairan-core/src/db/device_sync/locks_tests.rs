//! What a lock holds back: never destroyed by whoever did not hear of it, and told once the lock is off.

use super::testing::*;
use crate::db::Db;
use crate::db::memos::MemoChange;
use crate::device_sync::exchange::{ANSWER_BYTES, Engine, PAGE_OBJECTS};
use crate::device_sync::state::Kind;

fn folders(db: &Db) -> Vec<String> {
    column(db, "SELECT name FROM memo_folders ORDER BY name")
}

/// A note of `a`, locked on `b` then written there, as `a` heard of it. Its number on each.
fn written_under_a_lock(a: &Device, b: &Device) -> (i64, i64) {
    let n = note(a, "Budget", "Public");
    sync(a, b);
    let m = b.same(a, Kind::Note, n);
    lock(b, m, true);
    write(b, m, "Tapé ici sous le verrou");
    sync(a, b);
    assert_eq!((is_secret(a, n), text_of(a, n).1.as_str()), (true, "Public"));
    (n, m)
}

#[test]
fn a_text_typed_under_a_lock_survives_a_deletion_made_elsewhere() {
    let (a, b) = pair();
    let (n, m) = written_under_a_lock(&a, &b);
    erase(&a, n);
    sync(&a, &b);
    assert_eq!((count(&a, "memos"), text_of(&b, m).1.as_str()), (0, "Tapé ici sous le verrou"));
    // Its author makes it public: it is there for everyone again.
    lock(&b, m, false);
    sync(&a, &b);
    assert_eq!(text_of(&a, a.same(&b, Kind::Note, m)).1, "Tapé ici sous le verrou");
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_text_typed_under_a_lock_stays_out_of_the_trash_where_it_was_typed() {
    let (a, b) = pair();
    let (n, m) = written_under_a_lock(&a, &b);
    ignore(a.trash_memo(n).unwrap());
    sync(&a, &b);
    assert_eq!((titles(&a), titles(&b)), (vec![], vec!["Budget".to_string()]));
    let seq = (a.seq(), b.seq());
    sync(&a, &b);
    assert_eq!((a.seq(), b.seq()), seq);
    lock(&b, m, false);
    sync(&a, &b);
    assert_eq!((titles(&a), text_of(&a, n).1.as_str()), (vec!["Budget".to_string()], "Tapé ici sous le verrou"));
    assert_eq!(a.all(), b.all());

    // Its author may throw it away: that is no change nobody had seen.
    lock(&b, m, true);
    write(&b, m, "Tapé encore");
    ignore(b.trash_memo(m).unwrap());
    sync(&a, &b);
    assert_eq!((titles(&a), titles(&b)), (vec![], vec![]));
}

#[test]
fn what_was_typed_in_a_project_under_a_lock_survives_its_deletion() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "Public");
    sync(&a, &b);
    let q = b.same(&a, Kind::Project, p);
    lock_project(&b, q, true);
    b.update_project(q, "Cygne", Some("Tapé sous le verrou"), None, None).unwrap();
    b.add_project_file(q, "notes.md", "md", 12, "Ajouté sous le verrou", false).unwrap();
    sync(&a, &b);
    ignore(a.delete_project(p, false).unwrap());
    sync(&a, &b);
    assert_eq!((count(&a, "projects"), column(&b, "SELECT context FROM projects")), (0, vec!["Tapé sous le verrou".to_string()]));
    assert_eq!(count(&b, "project_files"), 1);
}

#[test]
fn a_text_written_just_before_the_lock_survives_a_deletion_that_never_saw_it() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Public");
    sync(&a, &b);
    let m = b.same(&a, Kind::Note, n);
    write(&b, m, "Tapé en clair, lu par personne");
    capture(&b);
    lock(&b, m, true);
    sync(&a, &b);
    assert_eq!(text_of(&a, n).1, "Public");
    erase(&a, n);
    sync(&a, &b);
    assert_eq!(text_of(&b, m).1, "Tapé en clair, lu par personne");
}

#[test]
fn a_folder_held_back_by_a_lock_is_told_once_it_is_off() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "Public");
    let f = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    sync(&a, &b);
    let (q, g) = (b.same(&a, Kind::Project, p), b.same(&a, Kind::Folder, f));
    // Taken in before the lock, and read by nobody.
    let new = b.create_memo_folder("Réunions", None, Some(q)).unwrap();
    b.rename_memo_folder(g, "Ateliers 2026").unwrap();
    capture(&b);
    lock_project(&b, q, true);
    sync(&a, &b);
    assert_eq!(folders(&a), ["Ateliers"]);
    note_in(&b, "Compte rendu", "Une ligne", Some(q), Some(new));
    // Unlocked by the other device: what was made under the lock keeps it here, until its user says so.
    lock_project(&a, p, false);
    sync(&a, &b);
    lock_project(&b, q, false);
    sync(&a, &b);
    assert_eq!((folders(&a), folders(&b)), (vec!["Ateliers 2026".to_string(), "Réunions".to_string()], folders(&a)));
}

#[test]
fn a_text_held_back_by_the_lock_of_its_project_is_told_once_it_is_off() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Un");
    sync(&a, &b);
    let (m, q) = (b.same(&a, Kind::Note, n), project(&b, "Cygne", ""));
    write(&b, m, "Trois pages");
    ignore(b.update_memo(m, &MemoChange { project_id: Some(Some(q)), ..Default::default() }).unwrap());
    capture(&b);
    lock_project(&b, q, true);
    sync(&a, &b);
    lock(&a, n, false);
    sync(&a, &b);
    lock_project(&b, q, false);
    lock(&b, m, false);
    sync(&a, &b);
    assert_eq!((is_secret(&a, n), is_secret(&b, m), text_of(&a, n).1.as_str()), (false, false, "Trois pages"));
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_lock_put_while_another_device_reads_and_taken_off_at_once_loses_nothing() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Trois pages");
    // Announced to `b`; locked when it asks for the text; public again before anything else is read.
    let page = a.engine.changes(b.engine.read_so_far(a.id).unwrap().as_ref(), PAGE_OBJECTS).unwrap();
    let wants = b.engine.missing(&page).unwrap();
    run(&a, "UPDATE memos SET confidential=1 WHERE id=?1", &[&n]);
    forget_dirty(&a);
    let given = a.engine.values(&wants, ANSWER_BYTES).unwrap();
    assert!(given.iter().all(|o| !o.f.contains_key("body")));
    b.engine.apply(&given).unwrap();
    b.engine.set_read(a.id, &crate::device_sync::wire::Place { epoch: page.epoch, next: page.next }).unwrap();
    run(&a, "UPDATE memos SET confidential=0 WHERE id=?1", &[&n]);
    sync(&a, &b);
    assert_eq!(titles(&b), ["Budget"]);

    // The same with a lock put before the page.
    write(&a, n, "Quatre pages");
    capture(&a);
    run(&a, "UPDATE memos SET confidential=1 WHERE id=?1", &[&n]);
    forget_dirty(&a);
    b.read(&a);
    run(&a, "UPDATE memos SET confidential=0 WHERE id=?1", &[&n]);
    b.read(&a);
    assert_eq!(text_of(&b, b.same(&a, Kind::Note, n)).1, "Quatre pages");
}
