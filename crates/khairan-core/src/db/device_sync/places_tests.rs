//! Where a folder or a note goes when what it was put in is gone, or is in itself.

use super::testing::*;
use crate::db::Db;
use crate::db::memos::MemoChange;
use crate::device_sync::exchange::Engine;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{Object, Want};

/// Puts the folder `id` in `parent`, or at the root of `project`.
fn move_folder(db: &Db, id: i64, parent: Option<i64>, project: Option<i64>) {
    ignore(db.move_memo_folder(id, parent, project, None).unwrap());
}

fn put_in(db: &Db, note: i64, folder: i64) {
    ignore(db.update_memo(note, &MemoChange { folder_id: Some(Some(folder)), ..Default::default() }).unwrap());
}

/// Each folder and note out of the trash, with what it is in.
fn tree(db: &Db) -> Vec<String> {
    column(
        db,
        "SELECT x.name || ' < ' || coalesce(f.name || ' < ', '') || coalesce(p.name, '-') FROM \
         (SELECT name, parent_id AS folder, project_id AS project FROM memo_folders \
          UNION ALL SELECT title, folder_id, project_id FROM memos WHERE deleted_at IS NULL) x \
         LEFT JOIN memo_folders f ON f.id = x.folder LEFT JOIN projects p ON p.id = x.project ORDER BY 1",
    )
}

/// Every device shows what the group knows, and it is the same everywhere.
fn agree(devices: &[&Device]) {
    for d in devices {
        assert_eq!((tree(d), d.shown()), (tree(devices[0]), devices[0].shown()));
        assert_eq!(count(d, "sync_objects WHERE pending = 1"), 0);
        assert_eq!(d.all(), d.shown());
    }
}

/// The object `id` as `d` gives it, whole.
fn given(d: &Device, kind: Kind, id: i64) -> Object {
    let uid = d.uid(kind, id);
    let known = d.engine.changes(device(99), None, 1_000).unwrap().objects.into_iter().find(|h| h.u == uid).unwrap();
    let want = Want { k: kind, u: uid, all: true, p: known.f.keys().cloned().collect() };
    d.engine.values(&[want], usize::MAX).unwrap().remove(0)
}

#[test]
fn folders_moved_into_each_other_are_at_the_same_place_on_a_device_that_comes_later() {
    // Which of the two leaves the other depends on their names, drawn at random.
    for _ in 0..4 {
        let (a, b) = pair();
        let (p, q) = (project(&a, "Cygne", ""), project(&a, "Brindille", ""));
        let clients = a.create_memo_folder("Clients", None, Some(p)).unwrap();
        let ateliers = a.create_memo_folder("Ateliers", None, Some(q)).unwrap();
        note_in(&a, "Budget", "Une ligne", Some(p), Some(clients));
        note_in(&a, "Planning", "Une ligne", Some(q), Some(ateliers));
        sync(&a, &b);
        let there = |id| b.same(&a, Kind::Folder, id);
        let (clients_there, ateliers_there) = (there(clients), there(ateliers));
        move_folder(&a, clients, Some(ateliers), None);
        move_folder(&b, ateliers_there, Some(clients_there), None);
        sync(&a, &b);
        sync(&a, &b);
        agree(&[&a, &b]);
        // One of the two is in the other.
        assert_eq!(count(&a, "memo_folders WHERE parent_id IS NULL"), 1);
        let c = Device::joining(3);
        sync(&a, &c);
        sync(&a, &b);
        agree(&[&a, &b, &c]);
    }
}

#[test]
fn folders_moved_into_each_other_come_to_a_device_that_has_neither() {
    let (a, b) = pair();
    let [one, two, three] = ["Un", "Deux", "Trois"].map(|name| a.create_memo_folder(name, None, None).unwrap());
    note_in(&a, "Budget", "Une ligne", None, Some(one));
    sync(&a, &b);
    let there = |id| b.same(&a, Kind::Folder, id);
    move_folder(&a, one, Some(two), None);
    move_folder(&a, two, Some(three), None);
    move_folder(&b, there(three), Some(there(one)), None);
    // Read from one and from the other before they have met, whichever comes last.
    let all = [given(&a, Kind::Folder, one), given(&a, Kind::Folder, two), given(&b, Kind::Folder, there(three))];
    let [c, _, _] = [0, 1, 2].map(|first| {
        let c = Device::joining(3);
        let mut all = all.clone();
        all.rotate_left(first);
        c.sync_apply(&all, "fr", &mut |_| {}).unwrap();
        assert_eq!((count(&c, "memo_folders"), count(&c, "memo_folders WHERE parent_id IS NULL")), (3, 1));
        c
    });
    for _ in 0..2 {
        sync(&a, &b);
        sync(&a, &c);
    }
    agree(&[&a, &b, &c]);
    assert_eq!(count(&c, "memo_folders WHERE parent_id IS NULL"), 1);
}

#[test]
fn a_folder_in_something_the_other_devices_do_not_have_is_at_the_root_until_it_comes() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let ateliers = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    let mars = a.create_memo_folder("Mars", Some(ateliers), Some(p)).unwrap();
    let n = note_in(&a, "Planning", "Une ligne", Some(p), Some(mars));
    capture(&a);
    // Cut before the project came: what is in it waits.
    let all = [given(&a, Kind::Folder, mars), given(&a, Kind::Folder, ateliers), given(&a, Kind::Note, n)];
    b.engine.apply(&all).unwrap();
    assert_eq!(tree(&b), ["Planning < -"]);
    // Another device is read to its end, and does not have it either.
    b.engine.finish().unwrap();
    assert_eq!(tree(&b), ["Ateliers < -", "Mars < Ateliers < -", "Planning < Mars < -"]);
    sync(&a, &b);
    agree(&[&a, &b]);
    assert_eq!(tree(&b), ["Ateliers < Cygne", "Mars < Ateliers < Cygne", "Planning < Mars < Cygne"]);
}

#[test]
fn what_was_put_in_a_folder_deleted_elsewhere_is_at_one_place_for_all() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let [ateliers, mars, avril] = ["Ateliers", "Mars", "Avril"].map(|name| a.create_memo_folder(name, None, Some(p)).unwrap());
    let budget = note_in(&a, "Budget", "Une ligne", None, None);
    sync(&a, &b);
    move_folder(&a, mars, Some(ateliers), None);
    put_in(&a, budget, ateliers);
    let new = note_in(&a, "Planning", "Une ligne", Some(p), Some(ateliers));
    // What a third device does with one of them is later than its folder's end.
    let c = Device::joining(3);
    sync(&a, &c);
    put_in(&c, c.same(&a, Kind::Note, new), c.same(&a, Kind::Folder, avril));
    ignore(b.delete_memo_folder(b.same(&a, Kind::Folder, ateliers)).unwrap());
    let d = Device::joining(4);
    for _ in 0..2 {
        sync(&a, &b);
        sync(&a, &c);
        sync(&b, &d);
    }
    agree(&[&a, &b, &c, &d]);
    assert_eq!(tree(&a), ["Avril < Cygne", "Budget < Cygne", "Mars < Cygne", "Planning < Avril < Cygne"]);
}

#[test]
fn a_note_that_comes_back_in_a_folder_nobody_has_any_more_is_at_one_place_for_all() {
    let (a, b) = pair();
    let [ateliers, avril] = ["Ateliers", "Avril"].map(|name| a.create_memo_folder(name, None, None).unwrap());
    let n = note_in(&a, "Budget", "Une ligne", None, Some(avril));
    sync(&a, &b);
    let c = Device::joining(3);
    sync(&a, &c);
    // Put in a folder that is deleted elsewhere, and thrown away by a third device.
    put_in(&b, b.same(&a, Kind::Note, n), b.same(&a, Kind::Folder, ateliers));
    ignore(c.delete_memo_folder(c.same(&a, Kind::Folder, ateliers)).unwrap());
    ignore(a.trash_memo(n).unwrap());
    a.read(&c);
    a.read(&b);
    c.read(&a);
    // It is deleted for good while it is taken out of the trash. The one that had put it there hears of both
    // ends at once: it has nothing to take out of the folder.
    ignore(c.permanently_delete_memo(c.same(&a, Kind::Note, n)).unwrap());
    ignore(a.restore_memo(n).unwrap());
    b.read(&c);
    for _ in 0..2 {
        sync(&a, &b);
        sync(&a, &c);
        sync(&b, &c);
    }
    let d = Device::joining(4);
    d.read(&a);
    for device in [&a, &b, &c, &d] {
        assert_eq!(tree(device), ["Avril < -", "Budget < -"]);
    }
}

#[test]
fn what_was_put_in_a_project_deleted_elsewhere_is_in_none_for_all() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let ateliers = a.create_memo_folder("Ateliers", None, None).unwrap();
    sync(&a, &b);
    move_folder(&a, ateliers, None, Some(p));
    note_in(&a, "Budget", "Une ligne", Some(p), None);
    note_in(&a, "Planning", "Une ligne", Some(p), Some(ateliers));
    let c = Device::joining(3);
    sync(&a, &c);
    ignore(b.delete_project(b.same(&a, Kind::Project, p), false).unwrap());
    for _ in 0..2 {
        sync(&a, &b);
        sync(&b, &c);
    }
    agree(&[&a, &b, &c]);
    assert_eq!(tree(&a), ["Ateliers < -", "Budget < -", "Planning < Ateliers < -"]);
}

#[test]
fn what_is_in_a_deleted_project_that_only_a_lock_came_to_since_does_not_wait_for_it() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let ateliers = a.create_memo_folder("Ateliers", None, None).unwrap();
    sync(&a, &b);
    let c = Device::joining(3);
    sync(&a, &c);
    // At the same time, three computers put the folder in the project, delete this one, and make it confidential.
    move_folder(&a, ateliers, None, Some(p));
    ignore(b.delete_project(b.same(&a, Kind::Project, p), false).unwrap());
    let confidential = c.same(&a, Kind::Project, p);
    lock_project(&c, confidential, true);
    b.read(&a);
    b.read(&c);
    // The one that made it confidential keeps it to itself: a computer that comes then has nothing to wait for.
    let d = Device::joining(4);
    sync(&b, &d);
    for device in [&b, &d] {
        assert_eq!(tree(device), ["Ateliers < -"]);
    }
    lock_project(&c, confidential, false);
    for _ in 0..2 {
        sync(&c, &b);
        sync(&b, &d);
    }
    agree(&[&b, &c, &d]);
    assert_eq!(tree(&d), ["Ateliers < Cygne"]);
}

#[test]
fn folders_that_would_be_too_deep_together_are_at_one_place_for_all() {
    use crate::db::memo_folders::MAX_FOLDER_DEPTH;
    let (a, b) = pair();
    let mut last = None;
    for level in 1..MAX_FOLDER_DEPTH {
        last = Some(a.create_memo_folder(&format!("Niveau {level}"), last, None).unwrap());
    }
    let [top, sub] = ["Ateliers", "Mars"].map(|name| a.create_memo_folder(name, None, None).unwrap());
    sync(&a, &b);
    let there = |id| b.same(&a, Kind::Folder, id);
    move_folder(&a, top, last, None);
    move_folder(&b, there(sub), Some(there(top)), None);
    sync(&a, &b);
    let c = Device::joining(3);
    sync(&b, &c);
    sync(&a, &b);
    sync(&a, &c);
    agree(&[&a, &b, &c]);
}

#[test]
fn a_folder_joined_to_another_of_its_name_leaves_its_own_to_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::first(1);
    note_in(&a, "Du premier", "Une ligne", None, Some(a.create_memo_folder("Ateliers", None, None).unwrap()));
    let own = Db::open(&dir.path().join("2.db")).unwrap();
    let ateliers = own.create_memo_folder("Ateliers", None, None).unwrap();
    note_in(&own, "Du second", "Une ligne", None, Some(ateliers));
    own.backup_to(&dir.path().join("3.db")).unwrap();
    let b = Device::of(own, 2, true);
    sync(&a, &b);
    assert_eq!(tree(&b), ["Ateliers < -", "Du premier < Ateliers < -", "Du second < Ateliers < -"]);
    // A copy of the second one, where the folder was called something else since.
    let copy = Db::open(&dir.path().join("3.db")).unwrap();
    copy.rename_memo_folder(ateliers, "Clients").unwrap();
    note_in(&copy, "De la copie", "Une ligne", None, Some(ateliers));
    let c = Device::of(copy, 3, true);
    for _ in 0..2 {
        sync(&a, &c);
        sync(&a, &b);
    }
    agree(&[&a, &b, &c]);
    assert_eq!(a.sync_held().unwrap(), None);
    assert!(tree(&b).contains(&"De la copie < Clients < -".to_string()), "{:?}", tree(&b));
}
