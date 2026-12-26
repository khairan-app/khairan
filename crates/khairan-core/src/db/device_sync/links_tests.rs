use super::ids;
use super::joining_tests::copied;
use super::links::{Localized, relink, to_local, to_portable};
use super::testing::*;
use crate::db::Db;
use crate::db::memo_files::NewMemoFile;
use crate::device_sync::state::Kind;

const MEETING: &str = "2026-12-23-1000-point-cygne";

fn portable(db: &Db, body: &str) -> String {
    db.with(|c| to_portable(c, body)).unwrap()
}

fn local(db: &Db, memo: i64, body: &str) -> Localized {
    db.with(|c| to_local(c, memo, body)).unwrap()
}

/// A note that cites one thing of each kind, and its text.
fn citing(db: &Db) -> (i64, String) {
    let p = db.insert_project("Cygne").unwrap();
    let n = note(db, "Budget", "");
    run(
        db,
        "INSERT INTO meetings (id, title, started_at, ended_at, status) VALUES (?1, 'Point', '2026-12-23T10:00:00+01:00', '2026-12-23T10:30:00+01:00', 'done')",
        &[&MEETING],
    );
    run(db, "INSERT INTO actions (id, meeting_id, owner, text) VALUES (11, ?1, 'Ana', 'Relire')", &[&MEETING]);
    run(db, "INSERT INTO decisions (id, meeting_id, text) VALUES (12, ?1, 'On garde')", &[&MEETING]);
    run(
        db,
        "INSERT INTO extracts (id, meeting_id, title, created_at, updated_at) VALUES (13, ?1, 'Le prix', '2026-12-23T11:00:00+01:00', '2026-12-23T11:00:00+01:00')",
        &[&MEETING],
    );
    let me = note(db, "Notes", "");
    let f = NewMemoFile { memo_id: me, name: "plan.png", mime: "image/png", size: 3, sha256: "aa", text: "", truncated: false };
    let file = db.insert_memo_file(&f, || Ok(())).unwrap().id;
    let body = format!(
        "[Budget](steno:note/{n}) [le [vrai\\] projet](steno:project/{p}) [Point](steno:meeting/{MEETING})\n\
         ![Le prix](steno:extract/13) [Relire](steno:action/{MEETING}/11) [On garde](steno:decision/{MEETING}/12)\n\
         [Ana](steno:person/ana) ![Plan](steno:file/{file})\n```\n[x](steno:note/{n})\n```\n"
    );
    (me, body)
}

#[test]
fn a_text_comes_back_the_same_and_leaves_without_a_local_number() {
    let db = synced(1);
    let (me, body) = citing(&db);
    let there = portable(&db, &body);
    let code = there.find("```").unwrap();
    for local in ["steno:note/2", "steno:project/1", MEETING, "steno:extract/13", "/11)", "/12)", "steno:file/1"] {
        assert!(!there[..code].contains(local), "{local}: {there}");
    }
    assert!(there.contains("[le [vrai\\] projet](steno:project/~") && there.contains("[Ana](steno:person/ana)"));
    assert_eq!(&there[code..], &body[body.find("```").unwrap()..]);
    assert_eq!(local(&db, me, &there), Localized { text: body.clone(), waits: vec![] });
    // The same names each time.
    assert_eq!(portable(&db, &body), there);
}

/// Of two copies of a database, one reads the link first, the other what it names.
#[test]
fn a_link_names_a_thing_as_the_object_that_holds_it_does() {
    let (a, b, (_, body), _dir) = copied(citing, |_, _| {}, |_, _| {});
    capture(&a);
    assert_eq!(portable(&b, &body), portable(&a, &body));
}

#[test]
fn a_link_to_something_gone_keeps_its_name() {
    let db = synced(1);
    let (me, body) = citing(&db);
    // Known by the group while it was there.
    let n = note(&db, "Hublot", "");
    let uid = db.with(|c| ids::uid_of(c, Kind::Note, &n.to_string())).unwrap().unwrap();
    run(&db, "INSERT INTO sync_objects (kind, uid, local_id, here, seq) VALUES ('note', ?1, ?2, 1, 1)", &[&uid, &n.to_string()]);
    db.delete_memo(n).unwrap();
    let link = format!("[Hublot](steno:note/{n})");
    assert_eq!(portable(&db, &link), format!("[Hublot](steno:note/~{uid})"));
    assert_eq!(local(&db, me, &portable(&db, &link)).text, link);

    // Never known: named from now on, and only once.
    let never = "[?](steno:note/999) [?](steno:action/no-such-meeting/77) [?](steno:meeting/no-such-meeting)";
    let there = portable(&db, never);
    assert!(!there.contains("999") && !there.contains("no-such-meeting"), "{there}");
    assert_eq!(portable(&db, never), there);
    let back = local(&db, me, &there).text;
    assert!(back.contains("steno:note/999") && back.contains("steno:meeting/no-such-meeting"), "{back}");

    // Everything it cites goes: the value stays.
    let there = portable(&db, &body);
    for sql in ["DELETE FROM memos WHERE title='Budget'", "DELETE FROM projects", "DELETE FROM meetings", "DELETE FROM memo_files"] {
        run(&db, sql, &[]);
    }
    assert_eq!(portable(&db, &body), there);
}

#[test]
fn a_name_not_known_here_waits_in_the_text_and_becomes_a_link_when_it_arrives() {
    let db = synced(1);
    let uid = "0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f";
    let body = format!("Voir [Budget](steno:note/~{uid})");
    let me = note(&db, "Notes", &body);
    assert_eq!(local(&db, me, &body), Localized { text: body.clone(), waits: vec![("note", uid.into())] });
    assert_eq!(portable(&db, &body), body);
    let n = note(&db, "Budget", "");
    run(&db, "UPDATE memos SET uid=?1 WHERE id=?2", &[&uid, &n]);
    let before = db.memo(me).unwrap().unwrap();
    let mut withdrawn = Vec::new();
    let done = db.try_tx(|t| relink(t, me, &mut withdrawn)).unwrap();
    let text = format!("Voir [Budget](steno:note/{n})");
    assert_eq!(done, Some(Localized { text: text.clone(), waits: vec![] }));
    let after = db.memo(me).unwrap().unwrap();
    assert_eq!((after.body.as_str(), after.revision, &after.updated_at), (text.as_str(), before.revision + 1, &before.updated_at));
    assert_eq!(texts(&db, "SELECT count(*) FROM memo_links WHERE kind='note'"), ["1"]);
    // The value the other devices know is the same.
    assert_eq!(portable(&db, &after.body), body);
    assert_eq!(db.try_tx(|t| relink(t, me, &mut withdrawn)).unwrap(), None);
    assert!(withdrawn.is_empty());

    // Of something confidential: the note becomes so.
    run(&db, "UPDATE memo_bodies SET body=?1 WHERE memo_id=?2", &[&body, &me]);
    run(&db, "UPDATE memos SET confidential=1 WHERE id=?1", &[&n]);
    db.try_tx(|t| relink(t, me, &mut withdrawn)).unwrap();
    assert_eq!(withdrawn.len(), 1);
    assert!(db.memo(me).unwrap().unwrap().confidential);
}

#[test]
fn a_file_of_another_note_is_not_taken_for_ones_own() {
    let db = synced(1);
    let (me, body) = citing(&db);
    let there = portable(&db, &body);
    let other = note(&db, "Copie", "");
    let copied = local(&db, other, &there).text;
    assert!(copied.contains("steno:file/~"), "{copied}");
    assert!(local(&db, me, &there).text.contains("steno:file/1"));
}

#[test]
fn a_note_brought_back_takes_its_number_again_and_the_links_to_it_lead_to_it() {
    let (a, b) = pair();
    let first = note(&b, "Compte rendu", "Une ligne");
    let m = note(&a, "La cible", "Une ligne");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, m);
    write(&b, first, &format!("Voir [la cible](steno:note/{there})"));
    capture(&b);
    // Deleted there while it changes here; another one comes before it.
    erase(&b, there);
    note(&a, "Autre", "Une ligne");
    write(&a, m, "Changé");
    sync(&a, &b);
    assert_eq!(b.same(&a, Kind::Note, m), there);
    assert_eq!(text_of(&a, a.same(&b, Kind::Note, first)).1, format!("Voir [la cible](steno:note/{m})"));
    assert_eq!((a.all(), titles(&a).len()), (b.all(), 3));
}

#[test]
fn a_project_and_a_folder_brought_back_take_their_numbers_again() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "Un");
    let f = a.create_memo_folder("Ateliers", None, None).unwrap();
    let n = note(&a, "Plan", &format!("Voir [le projet](steno:project/{p})"));
    sync(&a, &b);
    let (q, g) = (b.same(&a, Kind::Project, p), b.same(&a, Kind::Folder, f));
    ignore(b.delete_project(q, false).unwrap());
    ignore(b.delete_memo_folder(g).unwrap());
    a.update_project(p, "Cygne", Some("Deux"), None, None).unwrap();
    a.rename_memo_folder(f, "Ateliers de mars").unwrap();
    sync(&a, &b);
    assert_eq!((b.same(&a, Kind::Project, p), b.same(&a, Kind::Folder, f)), (q, g));
    assert_eq!(text_of(&b, b.same(&a, Kind::Note, n)).1, format!("Voir [le projet](steno:project/{q})"));
    assert_eq!(a.all(), b.all());
}
