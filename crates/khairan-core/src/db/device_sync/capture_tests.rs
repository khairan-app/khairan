use super::ids;
use super::objects::{self, Known};
use super::testing::*;
use crate::db::Db;
use crate::db::memo_files::NewMemoFile;
use crate::db::memos::MemoChange;
use crate::device_sync::stamp::{DeviceId, STEP, Stamp};
use crate::device_sync::state::Kind;
use crate::model::ProjectSettings;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::Duration;

fn ignore<T>(_: T) {}

/// What the device knows of the object `id`, `None` when it never told the others anything about it.
fn known(db: &Db, kind: Kind, id: i64) -> Option<Known> {
    db.with(|c| Ok(objects::by_local(c, kind, &id.to_string()).unwrap())).unwrap().filter(|k| !k.state.is_blank())
}

fn note_state(db: &Db, id: i64) -> Known {
    known(db, Kind::Note, id).unwrap()
}

/// The stamps of its values.
fn stamps(k: &Known, paths: &[&str]) -> Vec<Stamp> {
    paths.iter().map(|p| k.state.f[*p].s).collect()
}

/// The paths of the values the other devices are told of.
fn told(k: &Known) -> Vec<&str> {
    k.state.f.iter().filter(|(_, f)| !f.x && !f.p && !f.h.is_none()).map(|(p, _)| p.as_str()).collect()
}

/// The number of the last change told, and what `write` adds to it.
fn news(db: &Db, write: impl FnOnce(&Db)) -> u64 {
    let last = || texts(db, "SELECT seq FROM sync_state")[0].parse::<u64>().unwrap();
    capture(db);
    let before = last();
    write(db);
    capture(db);
    last() - before
}

#[test]
fn a_new_note_is_told_whole_with_one_stamp() {
    let db = synced(1);
    let n = note(&db, "Budget", "Deux lignes\nen tout");
    db.set_memo_tags(n, &["À relire".into()]).unwrap();
    capture(&db);
    let k = note_state(&db, n);
    assert_eq!(told(&k), ["body", "created", "source", "tags/à relire", "title", "updated"]);
    let all: BTreeSet<Stamp> = k.state.f.values().map(|f| f.s).collect();
    assert_eq!(all.len(), 1);
    assert_eq!(all.first().unwrap().device, device(1));
    assert_eq!(value(&db, Kind::Note, n, "title"), json!("Budget"));
    assert_eq!(value(&db, Kind::Note, n, "body"), json!("Deux lignes\nen tout"));
    assert_eq!(value(&db, Kind::Note, n, "tags/à relire"), json!("À relire"));
    assert!(value(&db, Kind::Note, n, "created").as_str().unwrap().ends_with('Z'));
    assert_eq!(dirty(&db), Vec::<String>::new());
}

#[test]
fn what_is_read_later_was_given_when_it_was_written() {
    let db = synced(1);
    let now = || u64::try_from(jiff::Timestamp::now().as_millisecond()).unwrap();
    let pause = || std::thread::sleep(Duration::from_millis(20));
    let given = |id: i64, path: &str| note_state(&db, id).state.f[path].s.clock >> 16;
    let (n, other) = (note(&db, "Budget", "Une ligne"), note(&db, "Reste", "Une ligne"));
    let first = now();
    pause();
    write(&db, other, "Deux lignes");
    let second = now();
    pause();
    capture(&db);
    assert!(given(n, "body") <= first);
    assert!(first < given(other, "body") && given(other, "body") <= second);
    // Never before what it replaces, whatever the computer's clock says.
    let before = note_state(&db, n).state.f["body"].s;
    write(&db, n, "Trois lignes");
    run(&db, "UPDATE sync_dirty SET at=1000", &[]);
    capture(&db);
    assert_eq!(note_state(&db, n).state.f["body"].s, Stamp { clock: before.clock + STEP, ..before });
    // Nor after now.
    write(&db, n, "Quatre lignes");
    run(&db, "UPDATE sync_dirty SET at=at + 86400000", &[]);
    capture(&db);
    assert!(given(n, "body") <= now());
}

#[test]
fn a_change_gives_again_only_what_it_changed() {
    let db = synced(1);
    let n = note(&db, "Budget", "Une ligne");
    capture(&db);
    let before = note_state(&db, n);
    run(&db, "UPDATE memos SET updated_at='2026-01-02T03:04:05+01:00' WHERE id=?1", &[&n]);
    capture(&db);
    let first = note_state(&db, n);
    assert_eq!(news(&db, |db| ignore(db.update_memo(n, &MemoChange { title: Some("Budget 2026"), ..Default::default() }).unwrap())), 1);
    let after = note_state(&db, n);
    let changed: Vec<&str> = after.state.f.iter().filter(|(p, f)| first.state.f[*p].s != f.s).map(|(p, _)| p.as_str()).collect();
    assert_eq!(changed, ["title", "updated"]);
    assert_eq!(stamps(&after, &["title"]), stamps(&after, &["updated"]));
    assert!(after.state.f["title"].s > before.state.f["title"].s && after.seq > before.seq);
    // Written the same again: nothing to tell.
    assert_eq!(news(&db, |db| run(db, "UPDATE memos SET title=title, updated_at=updated_at", &[])), 0);
    // A value taken away is told as such.
    assert_eq!(news(&db, |db| ignore(db.update_memo(n, &MemoChange { title: Some(""), ..Default::default() }).unwrap())), 1);
    assert!(note_state(&db, n).state.f["title"].h.is_none());
}

#[test]
fn what_was_there_before_keeps_its_own_instant() {
    let db = Db::open_in_memory().unwrap();
    let p = db.insert_project("Cygne").unwrap();
    let n = note(&db, "Budget", "Une ligne");
    db.set_memo_pinned(n, true).unwrap();
    run(
        &db,
        "UPDATE memos SET created_at='2026-01-02T03:04:05+01:00', updated_at='2026-03-04T05:06:07+01:00', pinned_at='2026-02-03T04:05:06Z'",
        &[],
    );
    run(&db, "UPDATE projects SET created_at='2025-01-01T00:00:00Z', updated_at='2025-02-02T00:00:00Z'", &[]);
    turn_on(&db, 1);
    // Typed since: the instant it was typed at, like the rest.
    let typed = note(&db, "Hublot", "");
    capture(&db);
    let before = |at: &str| Stamp::before(khairan_protocol::parse_rfc3339(at).unwrap().timestamp().as_millisecond(), 0);
    let updated = before("2026-03-04T05:06:07+01:00");
    let state = note_state(&db, n);
    assert_eq!(
        stamps(&state, &["title", "body", "updated", "created", "pinned"]),
        [updated, updated.of_text(&state.state.f["body"].h), updated, before("2026-01-02T03:04:05+01:00"), before("2026-02-03T04:05:06Z")]
    );
    let project = known(&db, Kind::Project, p).unwrap();
    assert_eq!(stamps(&project, &["name", "created"]), [before("2025-02-02T00:00:00Z"), before("2025-01-01T00:00:00Z")]);
    assert_eq!(note_state(&db, typed).state.f["title"].s.device, device(1));
    // Changed later, it takes a stamp of now.
    db.update_memo(n, &MemoChange { body: Some("Deux"), ..Default::default() }).unwrap();
    capture(&db);
    let after = note_state(&db, n);
    assert_eq!((after.state.f["body"].s.device, after.state.f["title"].s.device), (device(1), DeviceId::BEFORE));
}

#[test]
fn what_nobody_would_look_for_elsewhere_is_never_told() {
    let db = synced(1);
    let secret = db.insert_project("Hublot").unwrap();
    ignore(db.set_project_settings(secret, &ProjectSettings { confidential: true, ..Default::default() }).unwrap());
    let folder = db.create_memo_folder("Lectures", None, Some(secret)).unwrap();
    let blank = note(&db, "", "  \n");
    let thrown = note(&db, "Brouillon", "");
    db.trash_memo(thrown).unwrap();
    let locked = note(&db, "Paie", "Rien");
    db.set_memo_confidential(locked, true).unwrap();
    let inside = note_in(&db, "Point", "", Some(secret), None);
    capture(&db);
    for id in [blank, thrown, locked, inside] {
        assert!(known(&db, Kind::Note, id).is_none(), "{id}");
    }
    assert!(known(&db, Kind::Project, secret).is_none() && known(&db, Kind::Folder, folder).is_none());
    assert_eq!(texts(&db, "SELECT count(*) FROM sync_objects WHERE state <> '{}' AND kind <> 'device'"), ["0"]);
    // Something is typed in the first one: it is told from then on, even emptied.
    db.update_memo(blank, &MemoChange { body: Some("Un"), ..Default::default() }).unwrap();
    capture(&db);
    assert_eq!(news(&db, |db| ignore(db.update_memo(blank, &MemoChange { body: Some(""), ..Default::default() }).unwrap())), 1);
    // The project is public again: so is its folder, not the note that was made confidential with it.
    ignore(db.set_project_settings(secret, &ProjectSettings::default()).unwrap());
    capture(&db);
    assert!(known(&db, Kind::Project, secret).is_some() && known(&db, Kind::Folder, folder).is_some());
    assert!(known(&db, Kind::Note, inside).is_none());
}

#[test]
fn a_lock_is_told_and_what_is_typed_under_it_only_once_it_is_off() {
    let db = synced(1);
    let n = note(&db, "Budget", "Une ligne");
    capture(&db);
    let before = note_state(&db, n);
    let lock = |on: bool| db.set_memo_confidential(n, on).unwrap();
    lock(true);
    capture(&db);
    let locked = note_state(&db, n);
    let changed: Vec<&str> =
        locked.state.f.iter().filter(|(p, f)| before.state.f.get(*p).is_none_or(|b| b.s != f.s)).map(|(p, _)| p.as_str()).collect();
    assert_eq!(changed, ["secret"]);
    assert!(locked.seq > before.seq);
    assert_eq!(news(&db, |db| ignore(db.update_memo(n, &MemoChange { body: Some("Le montant"), ..Default::default() }).unwrap())), 0);
    let typed = note_state(&db, n);
    assert!(typed.state.f["body"].p && typed.state.has_private());
    assert!(!told(&typed).contains(&"body"));
    assert_eq!(news(&db, |_| lock(false)), 1);
    let open = note_state(&db, n);
    assert!(!open.state.has_private() && told(&open).contains(&"body"));
    assert!(open.state.f["secret"].h.is_none());
}

#[test]
fn the_trash_and_a_deletion_for_good_are_told() {
    let db = synced(1);
    let (n, never) = (note(&db, "Budget", "Une ligne"), note(&db, "", ""));
    capture(&db);
    assert_eq!(news(&db, |db| ignore(db.trash_memo(n).unwrap())), 1);
    let trashed = note_state(&db, n);
    // It says what it was thrown away with.
    let with = trashed.state.f["trashed"].o.clone().unwrap();
    assert!(with.covers("body", trashed.state.f["body"].s) && !trashed.state.is_missed(Kind::Note));
    let uid = trashed.uid.clone();
    assert_eq!(news(&db, |db| [n, never].into_iter().for_each(|id| ignore(db.delete_memo(id).unwrap()))), 1);
    let gone = db.with(|c| Ok(objects::by_uid(c, Kind::Note, &uid).unwrap())).unwrap().unwrap();
    assert!(gone.state.is_dead() && gone.state.f.is_empty() && !gone.here && !gone.gone);
    assert!(gone.state.d.unwrap().seen.covers("trashed", trashed.state.f["trashed"].s));
    assert_eq!(news(&db, |_| ()), 0);
}

#[test]
fn a_project_is_told_with_its_documents_its_status_and_its_folders() {
    let db = synced(1);
    let p = db.insert_project("Cygne").unwrap();
    db.update_project(p, "Cygne", Some("Le contexte"), None, Some("fr")).unwrap();
    db.add_project_file(p, "plan.md", "md", 4, "Plan", false).unwrap();
    db.save_project_status(p, "Tout va bien", None).unwrap();
    let top = db.create_memo_folder("Lectures", None, Some(p)).unwrap();
    let sub = db.create_memo_folder("Romans", Some(top), None).unwrap();
    let n = note_in(&db, "Budget", "", Some(p), Some(sub));
    let loose = note_in(&db, "Point", "", Some(p), None);
    capture(&db);
    let project = known(&db, Kind::Project, p).unwrap();
    let doc = project.state.f.keys().find(|k| k.starts_with("docs/")).unwrap().clone();
    assert_eq!(told(&project), ["context", "created", doc.as_str(), "language", "name", "status"]);
    let it = value(&db, Kind::Project, p, &doc);
    assert_eq!((&it["name"], &it["text"], &it["size"], &it["truncated"]), (&json!("plan.md"), &json!("Plan"), &json!(4), &json!(false)));
    assert_eq!(value(&db, Kind::Project, p, "status")["markdown"], json!("Tout va bien"));
    let uid = |kind, id| known(&db, kind, id).unwrap().uid;
    assert_eq!(value(&db, Kind::Folder, top, "place"), json!({ "project": project.uid }));
    assert_eq!(value(&db, Kind::Folder, sub, "place"), json!({ "in": uid(Kind::Folder, top) }));
    assert_eq!(value(&db, Kind::Note, n, "place"), json!({ "in": uid(Kind::Folder, sub) }));
    assert_eq!(value(&db, Kind::Note, loose, "place"), json!({ "project": project.uid }));

    // Made confidential: its lock alone is told, and that of the notes in it.
    assert_eq!(
        news(&db, |db| ignore(db.set_project_settings(p, &ProjectSettings { confidential: true, ..Default::default() }).unwrap())),
        3
    );
    let locked = known(&db, Kind::Project, p).unwrap();
    assert_eq!(value(&db, Kind::Project, p, "secret"), Value::Bool(true));
    assert_eq!(news(&db, |db| db.update_project(p, "Hublot", Some("Autre"), None, Some("fr")).unwrap()), 0);
    assert_eq!(news(&db, |db| ignore(db.rename_memo_folder(top, "Romans").unwrap())), 0);
    assert!(known(&db, Kind::Folder, top).unwrap().state.has_private());
    // Public again: what changed under the lock is told, and the other folder too, which a device may have
    // gone past meanwhile.
    assert_eq!(news(&db, |db| ignore(db.set_project_settings(p, &ProjectSettings::default()).unwrap())), 3);
    let open = known(&db, Kind::Project, p).unwrap();
    assert!(open.state.f["name"].s > locked.state.f["name"].s);
    assert!(!known(&db, Kind::Folder, top).unwrap().state.has_private());
}

#[test]
fn an_attachment_is_told_without_its_content_and_a_recording_not_at_all() {
    let db = synced(1);
    let n = note(&db, "Budget", "");
    let attach = |name: &str, sha256: &str| {
        let f = NewMemoFile { memo_id: n, name, mime: "image/png", size: 3, sha256, text: "extrait", truncated: false };
        db.insert_memo_file(&f, || Ok(())).unwrap().id
    };
    attach("plan.png", "aa");
    attach("point.m4a", "bb");
    // A recording under another name.
    let sound = "cc".repeat(32);
    let dir = crate::paths::files_dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(&sound), b"OggS\0\x02").unwrap();
    attach("notes.dat", &sound);
    capture(&db);
    let k = note_state(&db, n);
    let files: Vec<&str> = told(&k).into_iter().filter(|p| p.starts_with("files/")).collect();
    assert_eq!(files.len(), 1);
    let it = value(&db, Kind::Note, n, files[0]);
    assert_eq!((&it["name"], &it["sha256"], &it["size"]), (&json!("plan.png"), &json!("aa"), &json!(3)));
    assert!(it.get("text").is_none() && it.get("as").is_none());
    // A note that only holds a recording has nothing to show elsewhere.
    let only = note(&db, "", "");
    let f = NewMemoFile { memo_id: only, name: "a.mp3", mime: "", size: 3, sha256: "dd", text: "", truncated: false };
    db.insert_memo_file(&f, || Ok(())).unwrap();
    capture(&db);
    assert!(known(&db, Kind::Note, only).is_none());
}

#[test]
fn a_link_is_told_by_the_name_of_what_it_names() {
    let db = synced(1);
    let target = note(&db, "Budget", "");
    let n = note(&db, "Notes", &format!("Voir [Budget](steno:note/{target})"));
    capture(&db);
    let uid = db.with(|c| ids::uid_of(c, Kind::Note, &target.to_string())).unwrap().unwrap();
    assert_eq!(value(&db, Kind::Note, n, "body"), json!(format!("Voir [Budget](steno:note/~{uid})")));
    // The target goes for good: the text is the same one.
    assert_eq!(news(&db, |db| ignore(db.delete_memo(target).unwrap())), 1);
    assert_eq!(news(&db, |db| run(db, "UPDATE memo_bodies SET body=body", &[])), 0);
}

#[test]
fn a_reading_stops_when_its_time_is_over_and_goes_on_the_next_time() {
    let db = synced(1);
    for i in 0..5 {
        note(&db, &format!("Note {i}"), "");
    }
    let mut times = 0;
    while db.capture_changes(Duration::ZERO).unwrap().unwrap().left {
        times += 1;
        assert!(times < 10);
    }
    assert_eq!(times, 4);
    assert_eq!(texts(&db, "SELECT count(*) FROM sync_objects WHERE kind='note' AND state <> '{}'"), ["5"]);
    db.stop_device_sync().unwrap();
    assert_eq!(db.capture_changes(Duration::ZERO).unwrap(), None);
}

#[test]
fn while_the_group_is_first_read_only_what_it_knows_already_is_told() {
    let db = Db::open_in_memory().unwrap();
    let n = note(&db, "Budget", "");
    db.start_device_sync(super::NewSync {
        group: GROUP,
        device: device(2),
        key: "ab",
        name: "Portable",
        joining: true,
        host: None,
        host_file: None,
    })
    .unwrap();
    capture(&db);
    assert!(known(&db, Kind::Note, n).is_none());
    assert_eq!(dirty(&db), [format!("note {n}")]);
    // The device says who it is.
    assert_eq!(texts(&db, "SELECT kind || uid FROM sync_objects"), ["device00000002"]);
}

#[test]
fn a_text_that_is_not_the_one_known_is_told_as_it_is() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Une ligne");
    sync(&a, &b);
    // Written with nothing to say so.
    write(&a, n, "Deux lignes");
    forget_dirty(&a);
    let c = Device::joining(3);
    sync(&a, &c);
    sync(&a, &b);
    for d in [&b, &c] {
        assert_eq!(text_of(d, d.same(&a, Kind::Note, n)).1, "Deux lignes");
    }
}

/// What was just made is named after its number and its instant. On an older copy of the database, something else may have
/// that name already: they are two things from then on, and both are told.
#[test]
fn a_name_that_something_else_has_is_not_given_again() {
    let db = synced(1);
    let name_of = |kind, id: i64| db.with(|c| ids::uid_of(c, kind, &id.to_string())).unwrap().unwrap();
    let (n, m) = (note(&db, "Budget", "Une ligne"), note(&db, "Hublot", "Une ligne"));
    let (f, g) = (db.create_memo_folder("Ateliers", None, None).unwrap(), db.create_memo_folder("Lectures", None, None).unwrap());
    let (p, q) = (project(&db, "Cygne", "Un"), project(&db, "Brindille", "Deux"));
    let taken = [name_of(Kind::Note, n), name_of(Kind::Folder, f), name_of(Kind::Project, p)];
    run(&db, "UPDATE memos SET uid=NULL", &[]);
    run(&db, "UPDATE memos SET uid=?1 WHERE id=?2", &[&taken[0], &m]);
    run(&db, "UPDATE memo_folders SET uid=NULL", &[]);
    run(&db, "UPDATE memo_folders SET uid=?1 WHERE id=?2", &[&taken[1], &g]);
    run(&db, "UPDATE project_shares SET project_id=?1", &[&q]);
    capture(&db);
    for (kind, id, other, name) in [(Kind::Note, n, m, &taken[0]), (Kind::Folder, f, g, &taken[1]), (Kind::Project, p, q, &taken[2])] {
        assert_eq!(&known(&db, kind, other).unwrap().uid, name);
        assert_ne!(&known(&db, kind, id).unwrap().uid, name);
    }
}
