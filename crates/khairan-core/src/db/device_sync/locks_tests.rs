//! What a lock holds back: never destroyed by whoever did not hear of it, and told once the lock is off.

use super::testing::*;
use crate::db::Db;
use crate::db::memos::MemoChange;
use crate::device_sync::exchange::{ANSWER_BYTES, Engine, PAGE_OBJECTS, Source};
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{Place, Want};
use std::time::Duration;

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
fn a_text_nobody_had_read_when_the_lock_came_stays_here_like_one_typed_under_it() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Public");
    sync(&a, &b);
    let m = b.same(&a, Kind::Note, n);
    write(&b, m, "Tapé en clair, lu par personne");
    capture(&b);
    lock(&b, m, true);
    sync(&a, &b);
    // Made public there: its user has not seen what else there is.
    lock(&a, n, false);
    sync(&a, &b);
    assert_eq!((is_secret(&b, m), text_of(&a, n).1.as_str()), (true, "Public"));
    lock(&b, m, false);
    sync(&a, &b);
    assert_eq!(text_of(&a, n).1, "Tapé en clair, lu par personne");
    assert_eq!(a.all(), b.all());

    // Read before the lock, there is nothing else.
    lock(&b, m, true);
    sync(&a, &b);
    lock(&a, n, false);
    sync(&a, &b);
    assert_eq!((is_secret(&a, n), is_secret(&b, m)), (false, false));
}

#[test]
fn a_text_typed_while_another_device_was_answered_is_not_taken_for_told() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Public");
    sync(&a, &b);
    let m = b.same(&a, Kind::Note, n);
    note(&b, "Courses", "Du pain");
    capture(&b);
    // After what is new was taken in, and before the page that tells it.
    write(&b, m, "Tapé pendant l'échange");
    std::thread::sleep(Duration::from_millis(5));
    b.sync_changes(a.id, a.engine.read_so_far(Source::Direct(b.id)).unwrap().as_ref(), PAGE_OBJECTS).unwrap();
    capture(&b);
    lock(&b, m, true);
    sync(&a, &b);
    lock(&a, n, false);
    sync(&a, &b);
    assert_eq!((is_secret(&b, m), text_of(&a, n).1.as_str()), (true, "Public"));
    lock(&b, m, false);
    sync(&a, &b);
    assert_eq!(text_of(&a, n).1, "Tapé pendant l'échange");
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

/// A third device that has not heard of the lock still tells of the folders: their project is then known to be
/// confidential, and is not here.
#[test]
fn a_folder_that_waits_for_a_confidential_project_is_told_to_nobody() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "Public");
    let f = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    a.create_memo_folder("Mars", Some(f), Some(p)).unwrap();
    let page = a.engine.changes(b.id, None, PAGE_OBJECTS).unwrap();
    let wants: Vec<Want> = b.engine.missing(&page).unwrap().into_iter().filter(|want| want.k == Kind::Folder).collect();
    let told = a.engine.values(&wants, ANSWER_BYTES).unwrap();
    assert_eq!(told.len(), 2);
    lock_project(&a, p, true);
    sync(&a, &b);
    b.engine.apply(&told).unwrap();
    b.engine.finish().unwrap();
    assert_eq!((count(&b, "projects"), count(&b, "memo_folders"), count(&b, "sync_waits")), (0, 0, 2));

    let said = |since: u64| {
        let since = Place { epoch: b.sync_place().unwrap().epoch, next: since };
        let page = b.engine.changes(a.id, Some(&since), PAGE_OBJECTS).unwrap().objects;
        let batch = b.space_batch(since.next, 100, 1 << 20, Duration::MAX).unwrap().objects;
        let direct = page.iter().filter(|o| o.k == Kind::Folder).count();
        (direct, batch.iter().filter(|(o, _)| o.k == Kind::Folder).count())
    };
    assert_eq!(said(0), (0, 0));
    // Held back, they are no news each time what waits is tried again: the devices would never stop reading each other.
    let before = b.seq();
    b.engine.finish().unwrap();
    assert_eq!(b.seq(), before);
    // Once it is public, they are there, and told to whoever had read this device before.
    lock_project(&a, p, false);
    sync(&a, &b);
    assert_eq!(folders(&b), ["Ateliers", "Mars"]);
    assert_eq!(said(before), (2, 2));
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
    let page = a.engine.changes(b.id, b.engine.read_so_far(Source::Direct(a.id)).unwrap().as_ref(), PAGE_OBJECTS).unwrap();
    let wants = b.engine.missing(&page).unwrap();
    run(&a, "UPDATE memos SET confidential=1 WHERE id=?1", &[&n]);
    forget_dirty(&a);
    let given = a.engine.values(&wants, ANSWER_BYTES).unwrap();
    assert!(given.iter().all(|o| !o.f.contains_key("body")));
    b.engine.apply(&given).unwrap();
    b.engine.set_read(Source::Direct(a.id), &Place { epoch: page.epoch, next: page.next }).unwrap();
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

#[test]
fn the_folders_of_a_confidential_project_stay_here_when_it_is_deleted() {
    let (a, b) = pair();
    let p = project(&a, "Hublot", "Caché");
    lock_project(&a, p, true);
    let top = a.create_memo_folder("Rachat de Brindille", None, Some(p)).unwrap();
    let sub = a.create_memo_folder("Offres", Some(top), Some(p)).unwrap();
    a.create_memo_folder("Avocats", None, Some(p)).unwrap();
    let hidden = note_in(&a, "Offre", "Le prix proposé", Some(p), Some(sub));
    ignore(a.delete_project(p, false).unwrap());
    sync(&a, &b);
    assert_eq!((folders(&a).len(), folders(&b).len(), count(&b, "memos")), (3, 0, 0));
    a.rename_memo_folder(sub, "Offres reçues").unwrap();
    // Neither an empty note nor one in the trash says anything of them.
    note_in(&a, "", "", None, Some(sub));
    let thrown = note_in(&a, "Brouillon", "Une ligne", None, Some(sub));
    ignore(a.trash_memo(thrown).unwrap());
    sync(&a, &b);
    assert_eq!(count(&b, "memo_folders"), 0);

    // A note that may be told is in one: it is told with those it is in, and not the third.
    let n = note_in(&a, "Compte rendu", "Une ligne", None, Some(sub));
    sync(&a, &b);
    assert_eq!(folders(&b), ["Offres reçues", "Rachat de Brindille"]);
    let place = b.memo(b.same(&a, Kind::Note, n)).unwrap().unwrap().folder_id.unwrap();
    assert_eq!(folder(&b, place), ("Offres reçues".into(), Some(b.same(&a, Kind::Folder, top))));
    assert_eq!((b.find(Kind::Note, &a.uid(Kind::Note, hidden)), count(&b, "sync_waits")), (None, 0));
}

#[test]
fn a_folder_that_leaves_a_confidential_project_stays_here_as_its_notes_do() {
    let (a, b) = pair();
    let (p, q) = (project(&a, "Hublot", "Caché"), project(&a, "Cygne", "Public"));
    lock_project(&a, p, true);
    let moved = a.create_memo_folder("Rachat de Brindille", None, Some(p)).unwrap();
    let n = note_in(&a, "Offre", "Le prix proposé", Some(p), Some(moved));
    ignore(a.move_memo_folder(moved, None, Some(q), None).unwrap());
    sync(&a, &b);
    assert_eq!((count(&b, "memo_folders"), titles(&b).len()), (0, 0));
    // The user makes the note public there.
    lock(&a, n, false);
    sync(&a, &b);
    assert_eq!((folders(&b), titles(&b)), (vec!["Rachat de Brindille".to_string()], vec!["Offre".to_string()]));

    // A folder with a public note goes into one that is not told.
    let secret = project(&a, "Brindille", "Caché");
    lock_project(&a, secret, true);
    let dark = a.create_memo_folder("Juridique", None, Some(secret)).unwrap();
    ignore(a.delete_project(secret, false).unwrap());
    let open = a.create_memo_folder("Lectures", None, None).unwrap();
    note_in(&a, "Un livre", "Une ligne", None, Some(open));
    sync(&a, &b);
    assert!(!folders(&b).contains(&"Juridique".to_string()));
    ignore(a.move_memo_folder(open, Some(dark), None, None).unwrap());
    sync(&a, &b);
    assert_eq!(folder(&b, b.same(&a, Kind::Folder, open)).1, b.find(Kind::Folder, &a.uid(Kind::Folder, dark)));
    assert!(folders(&b).contains(&"Juridique".to_string()));
}

#[test]
fn a_folder_the_others_have_opens_the_private_one_it_goes_into_and_a_new_one_does_not() {
    let (a, b) = pair();
    let secret = project(&a, "Brindille", "Caché");
    lock_project(&a, secret, true);
    let dark = a.create_memo_folder("Juridique", None, Some(secret)).unwrap();
    ignore(a.delete_project(secret, false).unwrap());
    let shared = a.create_memo_folder("Lectures", None, None).unwrap();
    // It holds nothing to be told: it is as private as the one it is made in.
    let new = a.create_memo_folder("Avocats", Some(dark), None).unwrap();
    sync(&a, &b);
    a.rename_memo_folder(new, "Cabinet").unwrap();
    sync(&a, &b);
    assert_eq!((folders(&b), count(&b, "sync_waits")), (vec!["Lectures".to_string()], 0));

    ignore(a.move_memo_folder(shared, Some(dark), None, None).unwrap());
    sync(&a, &b);
    assert_eq!((folders(&b), count(&b, "sync_waits")), (vec!["Juridique".to_string(), "Lectures".to_string()], 0));
    assert_eq!(folder(&b, b.same(&a, Kind::Folder, shared)).1, b.find(Kind::Folder, &a.uid(Kind::Folder, dark)));
    note_in(&a, "Compte rendu", "Une ligne", None, Some(new));
    sync(&a, &b);
    assert_eq!(folders(&b), ["Cabinet", "Juridique", "Lectures"]);
}

#[test]
fn a_new_folder_moved_into_a_private_one_is_as_private_until_it_holds_a_note() {
    let (a, b) = pair();
    let secret = project(&a, "Brindille", "Caché");
    lock_project(&a, secret, true);
    let dark = a.create_memo_folder("Juridique", None, Some(secret)).unwrap();
    ignore(a.delete_project(secret, false).unwrap());
    sync(&a, &b);
    // Nobody has heard of it yet, nor of the one in it.
    let new = a.create_memo_folder("Avocats", None, None).unwrap();
    let inside = a.create_memo_folder("Paris", Some(new), None).unwrap();
    note_in(&a, "", "", None, Some(inside));
    ignore(a.move_memo_folder(new, Some(dark), None, None).unwrap());
    sync(&a, &b);
    assert_eq!((folders(&b), count(&b, "sync_waits")), (vec![], 0));
    note_in(&a, "Compte rendu", "Une ligne", None, Some(inside));
    sync(&a, &b);
    assert_eq!((folders(&b), count(&b, "sync_waits")), (vec!["Avocats".to_string(), "Juridique".to_string(), "Paris".to_string()], 0));
}

#[test]
fn a_folder_named_under_a_lock_stays_here_when_another_device_deletes_its_project() {
    let (a, b) = pair();
    let p = project(&a, "Hublot", "Public");
    let f = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    sync(&a, &b);
    let (q, g) = (b.same(&a, Kind::Project, p), b.same(&a, Kind::Folder, f));
    lock_project(&b, q, true);
    b.rename_memo_folder(g, "Rachat de Brindille").unwrap();
    b.create_memo_folder("Avocats", None, Some(q)).unwrap();
    sync(&a, &b);
    ignore(a.delete_project(p, false).unwrap());
    sync(&a, &b);
    assert_eq!((count(&b, "projects"), folders(&a)), (0, vec!["Ateliers".to_string()]));
    // What the other device puts in it does not open it here: only the user of this one does.
    let n = note_in(&a, "Point", "Une ligne", None, Some(f));
    sync(&a, &b);
    assert_eq!((folders(&a), folders(&b)), (vec!["Ateliers".to_string()], vec!["Avocats".to_string(), "Rachat de Brindille".to_string()]));
    write(&b, b.same(&a, Kind::Note, n), "Deux lignes");
    sync(&a, &b);
    assert_eq!(folders(&a), ["Rachat de Brindille"]);
}

#[test]
fn the_folders_a_confidential_project_left_before_the_sync_existed_stay_here() {
    use rusqlite_migration::{M, Migrations};
    let all = crate::db::MIGRATIONS;
    let last = all.iter().position(|sql| sql.contains("CREATE TABLE sync_state")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("khairan.db");
    let mut conn = rusqlite::Connection::open(&path).unwrap();
    Migrations::new(all[..last].iter().map(|sql| M::up(sql)).collect()).to_latest(&mut conn).unwrap();
    conn.execute_batch(
        "INSERT INTO projects (id, name, created_at, confidential) VALUES (1, 'Hublot', '2026-12-01T10:00:00+01:00', 1);
         INSERT INTO memo_folders (id, parent_id, project_id, name, position, created_at) VALUES
           (1, NULL, NULL, 'Rachat', 0, '2026-12-01T10:00:00+01:00'), (2, 1, NULL, 'Offres', 0, '2026-12-01T10:00:00+01:00'),
           (3, NULL, NULL, 'Lectures', 1, '2026-12-01T10:00:00+01:00'), (4, 3, NULL, 'Mixte', 0, '2026-12-01T10:00:00+01:00'),
           (5, NULL, NULL, 'Vide', 2, '2026-12-01T10:00:00+01:00'), (6, NULL, 1, 'Du projet', 0, '2026-12-01T10:00:00+01:00');
         INSERT INTO memos (title, created_at, updated_at, folder_id, confidential, deleted_at) VALUES
           ('Offre', '2026-12-01T10:00:00+01:00', '2026-12-01T10:00:00+01:00', 2, 1, NULL),
           ('Jetée', '2026-12-01T10:00:00+01:00', '2026-12-01T10:00:00+01:00', 2, 0, '2026-12-02T10:00:00+01:00'),
           ('Un livre', '2026-12-01T10:00:00+01:00', '2026-12-01T10:00:00+01:00', 4, 0, NULL),
           ('Caché', '2026-12-01T10:00:00+01:00', '2026-12-01T10:00:00+01:00', 4, 1, NULL);",
    )
    .unwrap();
    drop(conn);
    let db = Db::open(&path).unwrap();
    assert_eq!(column(&db, "SELECT name FROM memo_folders WHERE private <> 0 ORDER BY id"), ["Rachat", "Offres"]);
}

#[test]
fn nobody_hears_of_the_copy_that_a_conflict_makes_under_a_lock() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Une ligne");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    // The text that goes to the copy names a note that comes after it: it is written again then.
    let named = note(&a, "Cygne", "Le site du port");
    write(&a, n, &format!("Voir [Cygne](steno:note/{named})"));
    capture(&a);
    std::thread::sleep(Duration::from_millis(2));
    write(&b, there, "Écrit sur le second");
    lock(&b, there, true);
    b.read(&a);
    let copy: i64 = column(&b, "SELECT id FROM memos WHERE title LIKE '%conflit%'")[0].parse().unwrap();
    assert!(is_secret(&b, copy));
    assert_eq!(text_of(&b, copy).1, format!("Voir [Cygne](steno:note/{})", b.same(&a, Kind::Note, named)));
    let of_the_copy = |d: &Device| {
        let uid = format!("note {} ", b.uid(Kind::Note, copy));
        d.all().into_keys().filter(|path| path.starts_with(&uid)).collect::<Vec<_>>()
    };
    sync(&a, &b);
    assert_eq!((of_the_copy(&a), of_the_copy(&b)), (Vec::<String>::new(), Vec::<String>::new()));
    // Until it is made public.
    lock(&b, copy, false);
    sync(&a, &b);
    assert_eq!(titles(&a).len(), 3);
    assert_eq!(of_the_copy(&a), of_the_copy(&b));
}
