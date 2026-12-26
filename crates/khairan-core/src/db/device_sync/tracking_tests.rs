use super::meeting_testing::{line, meeting};
use super::testing::*;
use super::tracking;
use crate::db::Db;
use crate::db::memo_files::NewMemoFile;
use crate::db::memos::MemoChange;
use crate::device_sync::stamp::Stamp;
use crate::device_sync::state::Kind;
use crate::model::ProjectSettings;

fn attach(db: &Db, memo_id: i64, name: &str, sha256: &str) -> i64 {
    let f = NewMemoFile { memo_id, name, mime: "image/png", size: 3, sha256, text: "", truncated: false };
    db.insert_memo_file(&f, || Ok(())).unwrap().id
}

fn ignore<T>(_: T) {}

/// What `write` marks.
fn marks(db: &Db, write: impl FnOnce(&Db)) -> Vec<String> {
    forget_dirty(db);
    write(db);
    dirty(db)
}

#[test]
fn nothing_is_followed_while_the_sync_is_off() {
    let db = Db::open_in_memory().unwrap();
    let triggers = "SELECT count(*) FROM temp.sqlite_schema WHERE type = 'trigger' AND name LIKE 'steno_sync_%'";
    let id = note(&db, "Budget", "");
    db.trash_memo(id).unwrap();
    assert_eq!(texts(&db, triggers), ["0"]);
    for table in ["sync_state", "sync_objects", "sync_items", "sync_dirty", "sync_waits", "sync_devices", "sync_peers"] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
    assert_eq!(db.device_sync_state().unwrap(), None);
    turn_on(&db, 1);
    assert_ne!(texts(&db, triggers), ["0"]);
    db.stop_device_sync().unwrap();
    assert_eq!(texts(&db, triggers), ["0"]);
    note(&db, "Cygne", "");
    assert_eq!(count(&db, "sync_dirty"), 0);
}

#[test]
fn every_write_of_an_object_marks_it() {
    let db = synced(1);
    let p = db.insert_project("Cygne").unwrap();
    let f = db.create_memo_folder("Lectures", None, Some(p)).unwrap();
    let n = note(&db, "Budget", "");
    let (project, folder, me) = (format!("project {p}"), format!("folder {f}"), format!("note {n}"));
    let change = |c: MemoChange<'static>| {
        let db = &db;
        move || ignore(db.update_memo(n, &c).unwrap())
    };
    assert_eq!(marks(&db, |_| change(MemoChange { title: Some("Budget 2026"), ..Default::default() })()), [me.as_str()]);
    assert_eq!(marks(&db, |_| change(MemoChange { body: Some("Deux lignes\nen tout"), ..Default::default() })()), [me.as_str()]);
    assert_eq!(marks(&db, |_| change(MemoChange { folder_id: Some(Some(f)), ..Default::default() })()), [me.as_str()]);
    assert_eq!(marks(&db, |_| change(MemoChange { confidential: Some(true), ..Default::default() })()), [me.as_str()]);
    assert_eq!(marks(&db, |db| ignore(db.set_memo_tags(n, &["à relire".into()]).unwrap())), [me.as_str()]);
    assert_eq!(marks(&db, |db| ignore(db.set_memo_pinned(n, true).unwrap())), [me.as_str()]);
    let file = std::cell::Cell::new(0);
    assert_eq!(marks(&db, |db| file.set(attach(db, n, "plan.png", "aa"))), [me.as_str()]);
    assert_eq!(marks(&db, |db| ignore(db.delete_memo_file(file.get()).unwrap())), [me.as_str()]);
    assert_eq!(marks(&db, |db| ignore(db.trash_memo(n).unwrap())), [me.as_str()]);
    assert_eq!(marks(&db, |db| ignore(db.restore_memo(n).unwrap())), [me.as_str()]);

    assert_eq!(marks(&db, |db| ignore(db.rename_memo_folder(f, "Romans").unwrap())), [folder.as_str()]);
    assert_eq!(marks(&db, |db| db.update_project(p, "Hublot", Some("Un contexte"), None, None).unwrap()), [project.as_str()]);
    assert_eq!(marks(&db, |db| db.set_project_archived(p, true).unwrap()), [project.as_str()]);
    let doc = std::cell::Cell::new(0);
    assert_eq!(marks(&db, |db| doc.set(db.add_project_file(p, "plan.md", "md", 4, "Plan", false).unwrap())), [project.as_str()]);
    assert_eq!(marks(&db, |db| ignore(db.delete_project_file(doc.get()).unwrap())), [project.as_str()]);
    assert_eq!(marks(&db, |db| db.save_project_status(p, "Tout va bien", None).unwrap()), [project.as_str()]);
    // A lock says something of what is in the project too.
    let secret = ProjectSettings { confidential: true, ..Default::default() };
    assert_eq!(marks(&db, |db| ignore(db.set_project_settings(p, &secret).unwrap())), [folder, project]);
    assert_eq!(marks(&db, |db| run(db, "UPDATE sync_devices SET name='Bureau'", &[])), ["device 00000001"]);
}

#[test]
fn what_is_only_derived_or_the_same_marks_nothing() {
    let db = synced(1);
    let n = note(&db, "Budget", "Une ligne");
    let p = db.insert_project("Cygne").unwrap();
    for sql in [
        "UPDATE memos SET first_line='x', excerpt='y', title_key='z', revision=revision+1",
        "UPDATE memo_bodies SET search_body='x'",
        "UPDATE projects SET updated_at='2026-12-23T10:00:00+01:00', source_rev=source_rev+1, repo_ids='[]', agent=NULL",
    ] {
        assert_eq!(marks(&db, |db| run(db, sql, &[])), Vec::<String>::new(), "{sql}");
    }
    assert_eq!(
        marks(&db, |db| ignore(db.update_memo(n, &MemoChange { title: Some("Budget"), ..Default::default() }).unwrap())),
        Vec::<String>::new()
    );
    assert!(p > 0);
}

#[test]
fn what_a_line_cites_marks_its_meeting_once_it_is_not_confidential_any_more() {
    let db = synced(1);
    let p = db.insert_project("Cygne").unwrap();
    let (n, other) = (note(&db, "Budget", ""), note(&db, "Courses", ""));
    let of_the_project = note_in(&db, "Devis", "", Some(p), None);
    let cited = meeting(&db, "Budget", &["Trois écrans."]);
    let ids = [format!("note/{n}"), format!("note/{of_the_project}"), format!("meeting/{cited}"), format!("project/{p}")];
    let [by_note, by_note_of_the_project, by_meeting, by_project] = ids.map(|target| {
        let id = meeting(&db, &format!("Cite {target}"), &["On livre mardi."]);
        line(&db, &id, &format!("Voir [ici](steno:{target})"));
        format!("meeting {id}")
    });
    // The meetings that `write` marks, but the one that is cited.
    let marked = |write: &dyn Fn(&Db)| -> Vec<String> {
        let all = marks(&db, write);
        all.into_iter().filter(|m| m.starts_with("meeting") && *m != format!("meeting {cited}")).collect()
    };
    let in_order = |mut all: Vec<&String>| {
        all.sort();
        all.into_iter().cloned().collect::<Vec<_>>()
    };

    lock(&db, n, true);
    lock(&db, other, true);
    assert_eq!(marked(&|db| lock(db, n, false)), std::slice::from_ref(&by_note));
    // Nobody cites that one, and what was not confidential says nothing new.
    assert_eq!(marked(&|db| lock(db, other, false)), Vec::<String>::new());
    assert_eq!(marked(&|db| ignore(db.set_memo_tags(n, &["à relire".into()]).unwrap())), Vec::<String>::new());

    db.set_confidential(&cited, true).unwrap();
    assert_eq!(marked(&|db| db.set_confidential(&cited, false).unwrap()), std::slice::from_ref(&by_meeting));

    // The notes of a project are as confidential as it is.
    lock_project(&db, p, true);
    let of_it = in_order(vec![&by_note_of_the_project, &by_project]);
    let marked_by_it = marked(&|db| lock_project(db, p, false));
    assert!(of_it.iter().all(|m| marked_by_it.contains(m)), "{marked_by_it:?}");
    lock_project(&db, p, true);
    let away = MemoChange { project_id: Some(None), ..Default::default() };
    assert_eq!(marked(&|db| ignore(db.update_memo(of_the_project, &away).unwrap())), std::slice::from_ref(&by_note_of_the_project));

    // Gone, it is not confidential any more.
    lock(&db, n, true);
    assert_eq!(marked(&|db| erase(db, n)), [by_note]);
    db.set_confidential(&cited, true).unwrap();
    assert_eq!(marked(&|db| run(db, "DELETE FROM meetings WHERE id=?1", &[&cited])), [by_meeting]);
    assert!(marked(&|db| ignore(db.delete_project(p, false).unwrap())).contains(&by_project));
}

/// What a change received does to the other meetings is no change of the user's, and does not hide one.
#[test]
fn what_only_follows_from_another_device_is_told_apart() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour."]);
    let [first, second] = [40, 60].map(|clock| Stamp { clock, device: device(2) });
    let from = |at| db.with(|c| tracking::follow_from(c, at)).unwrap();
    let write = || run(&db, "UPDATE meetings SET title = title || '.' WHERE id = ?1", &[&id]);
    // From what it follows, and whether it was marked long ago.
    let mark = || column(&db, "SELECT coalesce(follows, 'the user') || CASE at WHEN 5 THEN ', then' ELSE ', now' END FROM sync_dirty");
    let long_ago = || run(&db, "UPDATE sync_dirty SET at = 5", &[]);
    forget_dirty(&db);

    assert_eq!(from(Some(first)), None);
    write();
    assert_eq!(mark(), [format!("{first}, now")]);
    // One within the other: the first one that reached it stays.
    assert_eq!(from(Some(second)), Some(first));
    write();
    assert_eq!(mark(), [format!("{first}, now")]);
    assert_eq!(from(Some(first)), Some(second));
    assert_eq!(from(None), Some(first));

    // The user writes to it meanwhile, before or after.
    long_ago();
    write();
    assert_eq!(mark(), ["the user, now"]);
    long_ago();
    from(Some(first));
    write();
    assert_eq!(mark(), ["the user, then"]);
    from(None);

    // Given up in the middle, it is over.
    let gives_up = |c: &rusqlite::Connection| {
        c.execute_batch("BEGIN; SAVEPOINT one")?;
        tracking::follow_from(c, Some(first))?;
        c.execute_batch("ROLLBACK TO one; RELEASE one; COMMIT")
    };
    db.with(gives_up).unwrap();
    forget_dirty(&db);
    write();
    assert_eq!(mark(), ["the user, now"]);
}

/// Where something is once what it was in is deleted is told from where the user puts it.
#[test]
fn what_falls_out_of_something_deleted_is_told_from_what_is_moved() {
    let db = synced(1);
    let [p, q] = ["Cygne", "Brindille"].map(|name| db.insert_project(name).unwrap());
    let ateliers = db.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    let mars = db.create_memo_folder("Mars", Some(ateliers), None).unwrap();
    let [budget, devis] = ["Budget", "Devis"].map(|title| note_in(&db, title, "", Some(p), None));
    let planning = note_in(&db, "Planning", "", Some(p), Some(mars));
    let point = meeting(&db, "Point", &["Bonjour."]);
    ignore(db.attach_meeting(&point, Some(p)).unwrap());
    let fallen = || column(&db, "SELECT kind || ' ' || id FROM sync_dirty WHERE fell_out <> 0 ORDER BY 1");
    let put_in = |note, project| ignore(db.update_memo(note, &MemoChange { project_id: Some(project), ..Default::default() }).unwrap());
    forget_dirty(&db);

    put_in(budget, None);
    put_in(budget, Some(p));
    ignore(db.attach_meeting(&point, None).unwrap());
    ignore(db.attach_meeting(&point, Some(p)).unwrap());
    assert_eq!(fallen(), Vec::<String>::new());

    // What is in the folder stays in it.
    ignore(db.delete_project(p, false).unwrap());
    let [folder, note, other] = [format!("folder {ateliers}"), format!("note {budget}"), format!("note {devis}")];
    let meeting = format!("meeting {point}");
    assert_eq!(fallen(), [folder.as_str(), &meeting, &note, &other]);
    // Written again where it is, nothing moves.
    run(&db, "UPDATE memos SET project_id=project_id", &[]);
    run(&db, "UPDATE memo_folders SET project_id=project_id, parent_id=parent_id", &[]);
    run(&db, "UPDATE meetings SET project_id=project_id", &[]);
    assert_eq!(fallen(), [folder.as_str(), &meeting, &note, &other]);

    // The user puts some of it elsewhere, and only changes the rest.
    put_in(budget, Some(q));
    ignore(db.update_memo(devis, &MemoChange { title: Some("Devis signé"), ..Default::default() }).unwrap());
    ignore(db.rename_memo_folder(ateliers, "Ateliers de mars").unwrap());
    ignore(db.attach_meeting(&point, Some(q)).unwrap());
    assert_eq!(fallen(), [folder.as_str(), &other]);

    // With its sub-folder.
    ignore(db.delete_memo_folder(ateliers).unwrap());
    assert_eq!(fallen(), [other, format!("note {planning}")]);
}

#[test]
fn a_deleted_object_is_cut_from_its_row_at_once() {
    let db = synced(1);
    let top = db.create_memo_folder("Lectures", None, None).unwrap();
    let sub = db.create_memo_folder("Romans", Some(top), None).unwrap();
    let n = note_in(&db, "Budget", "", None, Some(sub));
    for (kind, id) in [("folder", top), ("folder", sub), ("note", n)] {
        run(&db, "INSERT INTO sync_objects (kind, uid, local_id, here, seq) VALUES (?1, ?1 || ?2, ?2, 1, 1)", &[&kind, &id.to_string()]);
    }
    let _ = db.delete_memo_folder(top).unwrap();
    // Its sub-folder went with it, and its note to the trash.
    let known = "SELECT group_concat(uid || here || gone, ' ') FROM (SELECT * FROM sync_objects ORDER BY uid)";
    assert_eq!(texts(&db, known), [format!("folder{top}01 folder{sub}01 note{n}10")]);
    assert_eq!(dirty(&db), [format!("note {n}")]);
}

#[test]
fn turning_the_sync_on_marks_what_is_there_and_names_it() {
    let db = Db::open_in_memory().unwrap();
    let p = db.insert_project("Cygne").unwrap();
    let f = db.create_memo_folder("Lectures", None, Some(p)).unwrap();
    let n = note(&db, "Budget", "");
    turn_on(&db, 1);
    assert_eq!(dirty(&db), ["device 00000001".into(), format!("folder {f}"), format!("note {n}"), format!("project {p}")]);
    assert_eq!(
        texts(&db, "SELECT group_concat(kind) FROM (SELECT kind FROM sync_dirty WHERE before = 1 ORDER BY kind)"),
        ["folder,note,project"]
    );
    let state = db.device_sync_state().unwrap().unwrap();
    assert_eq!((state.group.as_str(), state.device, state.held), (GROUP, device(1), false));

    // Turned off, then on again: everything keeps its name.
    let names = "SELECT (SELECT uid FROM memos) || (SELECT uid FROM memo_folders) || (SELECT share_id FROM project_shares)";
    let before = texts(&db, names);
    db.stop_device_sync().unwrap();
    turn_on(&db, 1);
    assert_eq!(texts(&db, names), before);
}

#[test]
fn two_copies_of_a_database_name_the_same_things_the_same() {
    let dir = std::env::temp_dir().join(format!("khairan-sync-copy-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let a = Db::open(&dir.join("a.db")).unwrap();
    let p = a.insert_project("Cygne").unwrap();
    a.create_memo_folder("Lectures", None, Some(p)).unwrap();
    // Two that are the same but for their id.
    note(&a, "Budget", "");
    note(&a, "Budget", "");
    a.backup_to(&dir.join("b.db")).unwrap();
    let b = Db::open(&dir.join("b.db")).unwrap();
    turn_on(&a, 1);
    turn_on(&b, 2);
    let names = "SELECT (SELECT group_concat(uid) FROM memos) || (SELECT uid FROM memo_folders) || (SELECT share_id FROM project_shares)";
    assert_eq!(texts(&a, names), texts(&b, names));
    assert_eq!(texts(&a, "SELECT count(DISTINCT uid) FROM memos"), ["2"]);
    // Another process of the same computer goes on following the changes.
    forget_dirty(&a);
    let again = Db::open(&dir.join("a.db")).unwrap();
    forget_dirty(&again);
    let n = note(&again, "Hublot", "");
    assert_eq!(dirty(&again), [format!("note {n}")]);
    drop((a, b, again));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_was_written_unseen_is_marked_when_the_database_is_opened() {
    let db = synced(1);
    let kept = note(&db, "Budget", "");
    let gone = note(&db, "Hublot", "");
    for id in [kept, gone] {
        run(&db, "INSERT INTO sync_objects (kind, uid, local_id, here, seq) VALUES ('note', 'n' || ?1, ?1, 1, 1)", &[&id.to_string()]);
    }
    db.with(tracking::stop).unwrap();
    db.delete_memo(gone).unwrap();
    let new = note(&db, "Brindille", "");
    forget_dirty(&db);
    db.with(|c| super::follow(c, std::path::Path::new(""))).unwrap();
    assert_eq!(dirty(&db), [format!("note {new}")]);
    assert_eq!(texts(&db, "SELECT group_concat(uid) FROM sync_objects WHERE gone = 1"), [format!("n{gone}")]);
}

#[test]
fn deleting_everything_leaves_nothing_of_the_sync() {
    let db = synced(1);
    let p = db.insert_project("Cygne").unwrap();
    note_in(&db, "Budget", "", Some(p), None);
    run(&db, "INSERT INTO sync_items (kind, local_id, owner, uid) VALUES ('file', 1, 'a', 'b')", &[]);
    run(&db, "INSERT INTO sync_waits (for_kind, for_uid, kind, uid) VALUES ('note', 'a', 'project', 'b')", &[]);
    run(&db, "INSERT INTO sync_peers (device) VALUES ('00000002')", &[]);
    db.delete_all().unwrap();
    for table in ["sync_state", "sync_objects", "sync_items", "sync_dirty", "sync_waits", "sync_devices", "sync_peers"] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
    note(&db, "Hublot", "");
    assert_eq!(count(&db, "sync_dirty"), 0);
}

/// The tables of a note, a project and a folder (the column that says of which one a row is), and for each the columns that
/// stay on this computer, then the tables that stay whole. A new one is told to the user's other devices (what `notes.rs`,
/// `projects.rs` and `folders.rs` read, what `tracking.rs` follows, `docs/contracts.md` §10), or is said here.
type Tables<'a> = (Kind, &'a str, &'a str, &'a [(&'a str, &'a [&'a str])], &'a [&'a str]);
const TABLES_OF: [Tables<'_>; 3] = [
    (
        Kind::Note,
        "memos",
        "memo_id",
        &[
            ("memo_bodies", &["search_body"]),
            ("memo_embeds", &["target", "made", "path", "size", "mtime_ns", "error"]),
            ("memo_files", &["text", "truncated"]),
            ("memo_tags", &[]),
            ("memos", &["first_line", "excerpt", "title_key", "revision", "uid", "day"]),
        ],
        &[
            "jobs",
            "memo_assists",
            "memo_links",
            "memo_origins",
            "memo_rewrites",
            "memo_sync_attachments",
            "memo_sync_files",
            "memo_sync_gone",
            "memo_versions",
            "memo_wikilink_renames",
            "memo_wikilinks",
            "sync_note_past",
        ],
    ),
    (
        Kind::Project,
        "projects",
        "project_id",
        &[
            ("project_files", &[]),
            ("project_status", &["context_proposal", "inputs"]),
            ("projects", &["updated_at", "repo_ids", "connectors", "correlation", "agent", "source_rev"]),
        ],
        // The first three are objects, whose place is said with them.
        &["meetings", "memos", "memo_folders", "memo_sync_links", "note_templates", "project_series", "project_shares", "requests"],
    ),
    (Kind::Folder, "memo_folders", "folder_id", &[("memo_folders", &["uid", "updated_at"])], &["memos", "memo_sync_links"]),
];

#[test]
fn everything_there_is_of_a_note_or_a_project_marks_it_or_is_known_to_stay() {
    let db = synced(1);
    let p = db.insert_project("Cygne").unwrap();
    let f = db.create_memo_folder("Lectures", None, Some(p)).unwrap();
    let n = note_in(&db, "Budget", "Une ligne", Some(p), Some(f));
    ignore(db.set_memo_tags(n, &["à relire".into()]).unwrap());
    let file = attach(&db, n, "plan.png", "abc");
    run(&db, "INSERT INTO memo_embeds (memo_id, target, file_id) VALUES (?1, 'plan.png', ?2)", &[&n, &file]);
    ignore(db.add_project_file(p, "plan.md", "md", 4, "Plan", false).unwrap());
    db.save_project_status(p, "# Où en est Cygne", None).unwrap();
    let mut wrong = Vec::new();
    for ((kind, own, owner, told, here), id) in TABLES_OF.into_iter().zip([n, p, f]) {
        let mut tables = tables_of(&db, owner);
        tables.insert(own.into());
        assert_eq!(tables, told.iter().map(|(table, _)| *table).chain(here.iter().copied()).map(String::from).collect());
        for (table, _) in told {
            assert!(count(&db, table) > 0, "{table}");
        }
        wrong.extend(columns_marked_wrong(&db, kind, &id.to_string(), owner, told));
        let parts: Vec<&str> = told.iter().map(|(table, _)| *table).filter(|table| *table != own).collect();
        wrong.extend(rows_not_marked(&db, kind, &id.to_string(), &parts));
    }
    assert_eq!(wrong, Vec::<String>::new());
}
