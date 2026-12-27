use super::testing::*;
use crate::db::Db;
use crate::db::memos::MemoChange;
use crate::device_sync::exchange::{Engine, LeftOut, Source};
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{Object, Want};
use crate::model::MemoVersionReason;
use std::time::Duration;

fn set(db: &Db, id: i64, change: MemoChange<'_>) {
    ignore(db.update_memo(id, &change).unwrap());
}

#[test]
fn what_a_computer_has_comes_to_the_other_as_it_is() {
    let a = Device::first(1);
    let p = project(&a, "Cygne", "Le site du port");
    a.add_project_file(p, "Plan.md", "md", 4, "# Un", false).unwrap();
    a.save_project_status(p, "Tout va bien", None).unwrap();
    let f = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    let sub = a.create_memo_folder("Mars", Some(f), Some(p)).unwrap();
    let first = note_in(&a, "Accueil", "Voir plus tard", Some(p), Some(sub));
    let second = note(&a, "", "Ligne un\n\nVoir [l\'accueil](steno:note/1) et [le projet](steno:project/1)");
    a.set_memo_tags(first, &["À relire".into()]).unwrap();
    a.set_memo_pinned(first, true).unwrap();
    run(&a, "UPDATE memos SET created_at='2026-03-01T09:00:00+01:00', updated_at='2026-03-02T09:00:00+01:00' WHERE id=?1", &[&first]);

    let b = Device::joining(2);
    // Its own ids are others.
    note(&b, "Déjà là", "Une ligne");
    sync(&a, &b);

    assert_eq!(a.all(), b.all());
    let here = b.same(&a, Kind::Note, first);
    let memo = b.memo(here).unwrap().unwrap();
    assert_eq!((memo.title.as_str(), memo.body.as_str(), memo.tags.len()), ("Accueil", "Voir plus tard", 1));
    assert!(memo.pinned_at.is_some());
    let instant = |t: &str| khairan_protocol::parse_rfc3339(t).unwrap().timestamp();
    assert_eq!(instant(&memo.created_at), instant("2026-03-01T08:00:00Z"));
    assert_eq!(instant(&memo.updated_at), instant("2026-03-02T08:00:00Z"));
    assert_eq!(folder(&b, memo.folder_id.unwrap()).0, "Mars");
    let project = memo.project_id.unwrap();
    assert_eq!(b.get_project(project).unwrap().unwrap().context, "Le site du port");
    assert_eq!(column(&b, "SELECT text FROM project_files"), ["# Un"]);
    assert_eq!(column(&b, "SELECT markdown FROM project_status"), ["Tout va bien"]);
    // Its links mean the same things, its first line is made here.
    let here = b.memo_summary(b.same(&a, Kind::Note, second)).unwrap().unwrap();
    let (_, body) = text_of(&b, here.id);
    assert_eq!(body, format!("Ligne un\n\nVoir [l\'accueil](steno:note/{}) et [le projet](steno:project/{project})", memo.id));
    assert_eq!(here.first_line, "Ligne un");
    // Found by the search.
    assert_eq!(b.search_memos("\"plus tard\"", "plus tard", 10, None, None).unwrap().len(), 1);
    // And the other way.
    assert_eq!(titles(&a), ["", "Accueil", "Déjà là"]);
}

#[test]
fn an_exchange_that_brings_nothing_changes_nothing() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Une ligne");
    let f = a.create_memo_folder("Ateliers", None, None).unwrap();
    set(&a, n, MemoChange { folder_id: Some(Some(f)), ..Default::default() });
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    set(&b, there, MemoChange { title: Some("Budget 2026"), ..Default::default() });
    sync(&a, &b);
    assert_eq!(text_of(&a, n), ("Budget 2026".into(), "Une ligne".into()));

    let revision = |d: &Device, id| d.memo_summary(id).unwrap().unwrap().revision;
    let before = (a.seq(), b.seq(), revision(&a, n), revision(&b, there));
    a.told();
    b.told();
    sync(&a, &b);
    assert_eq!((a.seq(), b.seq(), revision(&a, n), revision(&b, there)), before);
    assert_eq!((a.told().len(), b.told().len()), (0, 0));
}

#[test]
fn a_link_waits_for_the_note_it_names() {
    let (a, b) = pair();
    let hidden = note(&a, "Hublot", "Caché");
    lock(&a, hidden, true);
    let n = note(&a, "Liens", "");
    // Typed ahead: the note cites nothing yet, or it would be confidential.
    run(&a, "UPDATE memo_bodies SET body='Voir [Hublot](steno:note/1)' WHERE memo_id=?1", &[&n]);
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    let uid = a.uid(Kind::Note, hidden);
    assert_eq!(text_of(&b, there).1, format!("Voir [Hublot](steno:note/~{uid})"));
    assert_eq!(b.find(Kind::Note, &uid), None);

    lock(&a, hidden, false);
    sync(&a, &b);
    let arrived = b.find(Kind::Note, &uid).unwrap();
    assert_eq!(text_of(&b, there).1, format!("Voir [Hublot](steno:note/{arrived})"));
    assert_eq!(column(&b, &format!("SELECT target FROM memo_links WHERE memo_id={there}")), [arrived.to_string()]);
    assert_eq!(count(&b, "sync_waits"), 0);
    // The address changed here only: the group knows the same text.
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_note_two_computers_wrote_is_kept_twice_once() {
    let (a, b, c) = (Device::first(1), Device::joining(2), Device::joining(3));
    let f = a.create_memo_folder("Ateliers", None, None).unwrap();
    let n = note_in(&a, "Budget", "Au départ", None, Some(f));
    for d in [&b, &c] {
        sync(&a, d);
    }
    let there = b.same(&a, Kind::Note, n);
    write(&a, n, "Écrit sur le premier");
    // A change has its stamp once it is taken in.
    capture(&a);
    std::thread::sleep(Duration::from_millis(2));
    write(&b, there, "Écrit sur le second");
    for _ in 0..3 {
        for (x, y) in [(&a, &b), (&b, &c), (&a, &c)] {
            sync(x, y);
        }
    }
    for d in [&a, &b, &c] {
        let ids = notes(d);
        assert_eq!(ids.len(), 2, "{:?}", titles(d));
        // The later text stays, and the other is next to it.
        let (title, body) = text_of(d, d.same(&a, Kind::Note, n));
        assert_eq!((title.as_str(), body.as_str()), ("Budget", "Écrit sur le second"));
        let copy = ids.into_iter().find(|id| *id != d.same(&a, Kind::Note, n)).unwrap();
        let (title, body) = text_of(d, copy);
        assert!(title.starts_with("Budget (conflit 20"), "{title}");
        assert_eq!(body, "Écrit sur le premier");
        assert_eq!(folder(d, d.memo(copy).unwrap().unwrap().folder_id.unwrap()).0, "Ateliers");
    }
    assert_eq!(a.all(), b.all());
    assert_eq!(a.all(), c.all());

    // Thrown away, it does not come again.
    let copy = notes(&a)[0];
    ignore(a.trash_memo(copy).unwrap());
    a.permanently_delete_memo(copy).unwrap().unwrap();
    for (x, y) in [(&a, &b), (&b, &c), (&a, &c)] {
        sync(x, y);
    }
    assert_eq!([titles(&a).len(), titles(&b).len(), titles(&c).len()], [1, 1, 1]);
}

/// What was typed on a computer that was then left aside does not replace what was written after it, on
/// another one, the day the two meet.
#[test]
fn of_two_values_the_last_written_stays_whichever_is_told_last() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Une ligne");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    set(&a, n, MemoChange { title: Some("Écrit d'abord"), ..Default::default() });
    std::thread::sleep(Duration::from_millis(5));
    set(&b, there, MemoChange { title: Some("Écrit ensuite"), ..Default::default() });
    capture(&b);
    std::thread::sleep(Duration::from_millis(5));
    sync(&a, &b);
    assert_eq!((titles(&a), titles(&b)), (vec!["Écrit ensuite".into()], vec!["Écrit ensuite".into()]));
}

#[test]
fn a_text_written_from_the_other_one_replaces_it() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Une ligne");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    for i in 0..3 {
        write(&b, there, &format!("Du second, {i}"));
        sync(&a, &b);
        write(&a, n, &format!("Du premier, {i}"));
        sync(&a, &b);
    }
    assert_eq!(text_of(&b, there).1, "Du premier, 2");
    assert_eq!((titles(&a).len(), titles(&b).len()), (1, 1));
    // The first text it replaced is in its history. The others came just after: they are spaced like typing.
    for (d, n, first) in [(&a, n, "Une ligne"), (&b, there, "Du second, 0")] {
        let versions = d.memo_versions(n).unwrap();
        assert_eq!(versions.iter().map(|v| v.reason).collect::<Vec<_>>(), [MemoVersionReason::Device]);
        assert_eq!(d.memo_version(n, versions[0].id).unwrap().body, first);
    }
}

/// Two computers whose databases are copies of one, where the note 1 was written since on both: on the
/// first one `at.0`, on the second one `at.1`.
fn two_copies(at: (&str, &str)) -> (Device, Device) {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("1.db"), dir.path().join("2.db"));
    let first = Db::open(&one).unwrap();
    note(&first, "Budget", "Au départ");
    note(&first, "Pareil", "Des deux côtés");
    run(&first, "UPDATE memos SET updated_at='2026-03-01T09:00:00Z'", &[]);
    first.backup_to(&two).unwrap();
    let second = Db::open(&two).unwrap();
    for (db, body, at) in [(&first, "Du premier", at.0), (&second, "Du second", at.1)] {
        run(db, "UPDATE memo_bodies SET body=?1 WHERE memo_id=1", &[&body]);
        run(db, "UPDATE memos SET updated_at=?1 WHERE id=1", &[&at]);
    }
    (Device::of(first, 1, false), Device::of(second, 2, true))
}

#[test]
fn two_copies_of_one_database_hold_the_same_notes_once() {
    for (at, stays, goes) in [
        (("2026-03-03T09:00:00Z", "2026-03-02T09:00:00Z"), "Du premier", "Du second"),
        (("2026-03-02T09:00:00Z", "2026-03-03T09:00:00Z"), "Du second", "Du premier"),
    ] {
        let (a, b) = two_copies(at);
        sync(&a, &b);
        for d in [&a, &b] {
            assert_eq!(titles(d), ["Budget", "Pareil"]);
            assert_eq!(text_of(d, 1).1, stays);
            assert!(d.memo_versions(2).unwrap().is_empty());
        }
        // Nobody chose between the two: the other text is in the history of the one that joined, whichever
        // it is.
        let versions = b.memo_versions(1).unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!((versions[0].reason, b.memo_version(1, versions[0].id).unwrap().body.as_str()), (MemoVersionReason::Device, goes));
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn the_context_of_a_project_that_does_not_stay_is_a_document_of_it() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "Au départ");
    sync(&a, &b);
    let there = b.same(&a, Kind::Project, p);
    a.update_project(p, "Cygne", Some("Du premier"), None, None).unwrap();
    capture(&a);
    std::thread::sleep(Duration::from_millis(2));
    b.update_project(there, "Cygne", Some("Du second"), None, None).unwrap();
    sync(&a, &b);
    sync(&a, &b);
    for (d, id) in [(&a, p), (&b, there)] {
        assert_eq!(d.get_project(id).unwrap().unwrap().context, "Du second");
        assert_eq!(column(d, "SELECT text FROM project_files"), ["Du premier"]);
        assert!(column(d, "SELECT name FROM project_files")[0].starts_with("Contexte remplacé le 20"));
    }
    assert_eq!(a.all(), b.all());
}

#[test]
fn two_folders_of_one_name_are_told_apart_the_same_way_everywhere() {
    let (a, b) = pair();
    let one = a.create_memo_folder("Ateliers", None, None).unwrap();
    let two = b.create_memo_folder("ateliers", None, None).unwrap();
    sync(&a, &b);
    sync(&a, &b);
    let (first, second) = (a.uid(Kind::Folder, one), b.uid(Kind::Folder, two));
    let names = |d: &Device| [folder(d, d.find(Kind::Folder, &first).unwrap()).0, folder(d, d.find(Kind::Folder, &second).unwrap()).0];
    let expected = if first < second { ["Ateliers", "ateliers (2)"] } else { ["Ateliers (2)", "ateliers"] };
    assert_eq!((names(&a), names(&b)), (expected.map(String::from), expected.map(String::from)));
    // Each still has its own name for the group: once the other has left the place, it is shown.
    assert_eq!(a.all(), b.all());
    let numbered = if first < second { two } else { b.same(&a, Kind::Folder, one) };
    let other = if first < second { b.same(&a, Kind::Folder, one) } else { two };
    b.rename_memo_folder(other, "Ailleurs").unwrap();
    sync(&a, &b);
    sync(&a, &b);
    assert!(!folder(&b, numbered).0.contains('('), "{}", folder(&b, numbered).0);
    assert!(!folder(&a, a.same(&b, Kind::Folder, numbered)).0.contains('('));
}

#[test]
fn folders_moved_into_each_other_end_at_one_place() {
    let (a, b) = pair();
    let one = a.create_memo_folder("Un", None, None).unwrap();
    let two = a.create_memo_folder("Deux", None, None).unwrap();
    let n = note_in(&a, "Dedans", "Une ligne", None, Some(two));
    sync(&a, &b);
    let (there_one, there_two) = (b.same(&a, Kind::Folder, one), b.same(&a, Kind::Folder, two));
    ignore(a.move_memo_folder(one, Some(two), None, None).unwrap());
    ignore(b.move_memo_folder(there_two, Some(there_one), None, None).unwrap());
    sync(&a, &b);
    sync(&a, &b);
    let parents = |d: &Device| {
        let name = |id: Option<i64>| id.map(|id| folder(d, id).0);
        [name(folder(d, d.same(&a, Kind::Folder, one)).1), name(folder(d, d.same(&a, Kind::Folder, two)).1)]
    };
    assert_eq!(parents(&a), parents(&b));
    assert_eq!(parents(&a).iter().filter(|p| p.is_none()).count(), 1);
    assert_eq!(a.memo(n).unwrap().unwrap().folder_id, Some(two));
}

#[test]
fn a_lock_stops_what_leaves_and_is_followed() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Public");
    let never = note(&a, "Jamais", "Caché");
    lock(&a, never, true);
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    assert_eq!(b.find(Kind::Note, &a.uid(Kind::Note, never)), None);

    lock(&a, n, true);
    write(&a, n, "Sous le verrou");
    sync(&a, &b);
    assert!(is_secret(&b, there));
    assert_eq!(text_of(&b, there).1, "Public");
    // Unlocked by the one who wrote under it, it says all.
    lock(&a, n, false);
    sync(&a, &b);
    assert!(!is_secret(&b, there));
    assert_eq!(text_of(&b, there).1, "Sous le verrou");
}

#[test]
fn what_was_typed_under_a_lock_is_made_public_by_its_author_only() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Public");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    lock(&a, n, true);
    sync(&a, &b);
    write(&b, there, "Tapé ici sous le verrou");
    lock(&a, n, false);
    sync(&a, &b);
    assert!(is_secret(&b, there) && !is_secret(&a, n));
    assert_eq!(text_of(&a, n).1, "Public");
    lock(&b, there, false);
    sync(&a, &b);
    assert_eq!(text_of(&a, n).1, "Tapé ici sous le verrou");
    assert!(!is_secret(&a, n));
}

#[test]
fn a_confidential_project_makes_what_it_holds_confidential_there_too() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let n = note_in(&a, "Budget", "Public", Some(p), None);
    sync(&a, &b);
    let (project, there) = (b.same(&a, Kind::Project, p), b.same(&a, Kind::Note, n));
    let cites = note(&b, "Cite", &format!("Voir [Budget](steno:note/{there})"));
    b.told();
    lock_project(&a, p, true);
    sync(&a, &b);
    assert!(b.get_project(project).unwrap().unwrap().confidential && is_secret(&b, there));
    // And what cites it, whose AI runs stop.
    assert!(is_secret(&b, cites));
    let withdrawn: Vec<i64> = b.told().iter().flat_map(|done| done.withdrawn.iter().flat_map(|w| w.memos.clone())).collect();
    assert!(withdrawn.contains(&there) && withdrawn.contains(&cites));
    // Something new in it stays here.
    let more = note_in(&b, "Encore", "Caché", Some(project), None);
    sync(&a, &b);
    assert_eq!(a.find(Kind::Note, &b.uid(Kind::Note, more)), None);
}

#[test]
fn a_note_thrown_away_is_thrown_away_everywhere_and_comes_back_everywhere() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Une ligne");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    ignore(a.trash_memo(n).unwrap());
    b.told();
    sync(&a, &b);
    assert!(b.memo(there).unwrap().is_none());
    assert_eq!(b.list_trashed_memos(10, 0).unwrap().1, 1);
    assert!(b.told().iter().any(|done| done.notes_gone.contains(&there)));
    ignore(b.restore_memo(there).unwrap());
    sync(&a, &b);
    assert_eq!(a.memo(n).unwrap().unwrap().body, "Une ligne");
}

#[test]
fn a_note_of_the_day_is_the_note_of_the_day_on_the_other_computer() {
    const DAY: &str = "2026-12-15";
    let line = |d: &Device, line: &str| d.add_day_note_line(DAY, "Mardi 15 décembre 2026", line).unwrap().2.id;
    let of_the_day = |d: &Device| d.day_note(DAY).unwrap().map(|card| card.id);
    let (a, b) = pair();
    let n = line(&a, "- **09:10** Appeler Inès");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    assert_eq!((text_of(&b, there), of_the_day(&b)), (text_of(&a, n), Some(there)));
    // A line goes to it on either computer.
    assert_eq!(line(&b, "- **10:00** Relire le plan"), there);
    sync(&a, &b);
    assert_eq!((titles(&a).len(), titles(&b).len()), (1, 1));
    assert_eq!(text_of(&a, n).1, "- **09:10** Appeler Inès\n- **10:00** Relire le plan");
    // Thrown away there, another is begun here.
    ignore(b.trash_memo(there).unwrap());
    sync(&a, &b);
    assert_eq!(of_the_day(&a), None);
    let again = line(&a, "- **14:00** Préparer la réunion");
    assert_ne!(again, n);
    ignore(b.restore_memo(there).unwrap());
    sync(&a, &b);
    sync(&a, &b);
    // Both claim the day: one keeps it, the same on the two computers.
    let holder = |d: &Device| column(d, "SELECT uid FROM memos WHERE day IS NOT NULL AND deleted_at IS NULL");
    assert_eq!((holder(&a).len(), holder(&a)), (1, holder(&b)));
    assert_eq!((titles(&a).len(), titles(&b).len()), (2, 2));
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_note_written_while_it_was_thrown_away_elsewhere_comes_back() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Une ligne");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    write(&b, there, "Une ligne de plus");
    std::thread::sleep(Duration::from_millis(2));
    ignore(a.trash_memo(n).unwrap());
    sync(&a, &b);
    for (d, id) in [(&a, n), (&b, there)] {
        assert_eq!(d.memo(id).unwrap().unwrap().body, "Une ligne de plus");
    }
    // A tag alone would not have.
    b.set_memo_tags(there, &["Relu".into()]).unwrap();
    std::thread::sleep(Duration::from_millis(2));
    ignore(a.trash_memo(n).unwrap());
    sync(&a, &b);
    assert!(a.memo(n).unwrap().is_none() && b.memo(there).unwrap().is_none());
}

#[test]
fn the_tags_of_two_computers_are_put_together() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Une ligne");
    a.set_memo_tags(n, &["Un".into(), "Deux".into()]).unwrap();
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    a.set_memo_tags(n, &["Un".into(), "Deux".into(), "Trois".into()]).unwrap();
    b.set_memo_tags(there, &["Deux".into(), "Quatre".into()]).unwrap();
    sync(&a, &b);
    for (d, id) in [(&a, n), (&b, there)] {
        assert_eq!(d.memo(id).unwrap().unwrap().tags, ["Deux", "Quatre", "Trois"]);
    }
}

#[test]
fn a_device_learns_of_the_others_from_any_of_them() {
    let (a, b, c) = (Device::first(1), Device::joining(2), Device::joining(3));
    sync(&a, &b);
    run(
        &a,
        "UPDATE sync_devices SET name='Portable', addresses='[{\"kind\":\"wifi\",\"value\":\"192.0.2.7\"}]', port=48213 WHERE id=?1",
        &[&a.id.to_string()],
    );
    b.read(&a);
    b.told();
    c.read(&b);
    assert!(c.told().iter().any(|done| done.devices));
    let known = |d: &Device| {
        column(d, "SELECT name || ' ' || type || ' ' || addresses || ' ' || coalesce(port, 0) || ' ' || key FROM sync_devices ORDER BY key")
    };
    assert_eq!(known(&c).len(), 3);
    assert_eq!(known(&c)[0], format!(r#"Portable computer [{{"kind":"wifi","value":"192.0.2.7"}}] 48213 {:064x}"#, 1));
    a.read(&c);
    assert_eq!(known(&a), known(&c));
    // Removed on one, it is so on all.
    run(&a, "UPDATE sync_devices SET removed_at='2026-12-01T08:00:00Z' WHERE id=?1", &[&c.id.to_string()]);
    b.read(&a);
    assert_eq!(column(&b, "SELECT id FROM sync_devices WHERE removed_at IS NOT NULL"), [c.id.to_string()]);
}

#[test]
fn what_was_typed_under_a_lock_stays_confidential_when_another_text_replaces_it() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Public");
    let p = project(&a, "Cygne", "Public");
    sync(&a, &b);
    let (there, project_there) = (b.same(&a, Kind::Note, n), b.same(&a, Kind::Project, p));
    lock(&a, n, true);
    lock_project(&a, p, true);
    sync(&a, &b);
    write(&b, there, "Caché ici");
    b.update_project(project_there, "Cygne", Some("Contexte caché ici"), None, None).unwrap();
    capture(&b);
    std::thread::sleep(Duration::from_millis(2));
    lock(&a, n, false);
    write(&a, n, "Écrit après");
    lock_project(&a, p, false);
    a.update_project(p, "Cygne", Some("Contexte écrit après"), None, None).unwrap();
    sync(&a, &b);
    sync(&a, &b);

    // The note is public again, and its copy is not.
    assert_eq!(text_of(&b, there).1, "Écrit après");
    assert!(!is_secret(&b, there));
    let copy = notes(&b)[0];
    assert_eq!((text_of(&b, copy).1.as_str(), is_secret(&b, copy)), ("Caché ici", true));
    assert_eq!(titles(&a), ["Budget"]);
    // The project holds the other context: it stays confidential here, until its user says otherwise.
    assert!(b.get_project(project_there).unwrap().unwrap().confidential);
    assert_eq!(column(&b, "SELECT text FROM project_files"), ["Contexte caché ici"]);
    assert_eq!(count(&a, "project_files"), 0);
    lock_project(&b, project_there, false);
    sync(&a, &b);
    assert_eq!(column(&a, "SELECT text FROM project_files"), ["Contexte caché ici"]);
    assert_eq!(a.get_project(p).unwrap().unwrap().context, "Contexte écrit après");
}

#[test]
fn the_instant_a_note_was_written_under_a_lock_does_not_keep_it_confidential() {
    let (a, b) = pair();
    let n = note(&a, "Budget", "Public");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, n);
    // Everything happens within a second, and the tables keep no more: the note only changes its date
    // when it is locked, so that date is older than the one given on the other device, and says the same.
    let now = |d: &Device, id: i64| run(d, "UPDATE memos SET updated_at='2026-12-23T10:00:00+01:00' WHERE id=?1", &[&id]);
    lock(&a, n, true);
    now(&a, n);
    sync(&a, &b);
    write(&b, there, "Caché ici");
    now(&b, there);
    capture(&b);
    std::thread::sleep(Duration::from_millis(2));
    lock(&a, n, false);
    write(&a, n, "Écrit après");
    now(&a, n);
    sync(&a, &b);
    assert_eq!((text_of(&b, there).1.as_str(), is_secret(&b, there)), ("Écrit après", false));
    assert_eq!(b.all(), a.all());
    // Nothing of it waits for an unlock that has been done.
    assert!(!column(&b, "SELECT state FROM sync_objects WHERE here = 1").iter().any(|state| state.contains(r#""p":true"#)));
}

#[test]
fn what_cannot_be_saved_here_holds_nothing_else_back_and_is_asked_again() {
    let (a, b) = pair();
    let folder = a.create_memo_folder("Lectures", None, None).unwrap();
    for title in ["Budget", "Cygne", "Hublot"] {
        note_in(&a, title, &format!("Le texte de {title}"), None, Some(folder));
    }
    let refuse =
        "CREATE TRIGGER refused BEFORE UPDATE ON memo_bodies WHEN NEW.body LIKE '%Cygne%' BEGIN SELECT RAISE(ABORT, 'refused'); END";
    run(&b, refuse, &[]);
    let place = b.sync_read_so_far(Source::Direct(a.id)).unwrap();
    for _ in 0..2 {
        let e = b.try_read(&a).unwrap_err();
        assert_eq!(e.downcast_ref::<LeftOut>(), Some(&LeftOut(1)), "{e:#}");
        assert_eq!(titles(&b), ["Budget", "Hublot"]);
        // Nothing of it stays, half written.
        assert_eq!(count(&b, "memos"), count(&b, "memo_bodies"));
        assert_eq!(b.sync_read_so_far(Source::Direct(a.id)).unwrap(), place);
    }
    run(&b, "DROP TRIGGER refused", &[]);
    b.told();
    b.read(&a);
    assert_eq!(titles(&b), ["Budget", "Cygne", "Hublot"]);
    assert_eq!(b.told().iter().map(|done| done.notes.len()).sum::<usize>(), 1);
    a.read(&b);
    assert_eq!(b.all(), a.all());
}

#[test]
fn what_waited_for_a_folder_is_written_in_short_transactions() {
    let a = Device::first(1);
    let f = a.create_memo_folder("Ateliers", None, None).unwrap();
    let text = "Trois écrans pour l'accueil du port. ".repeat(40);
    for i in 0..500 {
        note_in(&a, &format!("Note {i}"), &text, None, Some(f));
    }
    let announced = a.engine.changes(device(9), None, 1_000).unwrap().objects;
    let wants: Vec<Want> = announced.iter().map(|h| Want { k: h.k, u: h.u.clone(), all: true, p: h.f.keys().cloned().collect() }).collect();
    let (folders, notes): (Vec<Object>, Vec<Object>) =
        a.engine.values(&wants, usize::MAX).unwrap().into_iter().partition(|o| o.k == Kind::Folder);
    let b = Device::joining(2);
    b.sync_apply(&notes, "fr", &mut |_| {}).unwrap();
    assert_eq!(count(&b, "memos WHERE folder_id IS NULL"), 500);
    let mut at_once = Vec::new();
    b.sync_apply(&folders, "fr", &mut |out| at_once.push(out.notes.len())).unwrap();
    assert_eq!(count(&b, "memos WHERE folder_id IS NULL"), 0);
    // The interface writes in between.
    assert!(at_once.len() > 2, "{at_once:?}");
    assert_eq!((at_once.iter().sum::<usize>(), count(&b, "sync_waits")), (500, 0));
}

/// The application stopped between two of these transactions.
#[test]
fn what_still_waits_for_something_that_is_here_is_written_at_the_end_of_the_next_reading() {
    let (a, b) = pair();
    let target = note(&a, "Budget", "Une ligne");
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, target);
    let linking = note(&b, "Suivi", &format!("Voir [le budget](steno:note/~{})", a.uid(Kind::Note, target)));
    capture(&b);
    let waiting = b.uid(Kind::Note, linking);
    run(
        &b,
        "INSERT INTO sync_waits (for_kind, for_uid, kind, uid) VALUES ('note', ?1, 'note', ?2)",
        &[&a.uid(Kind::Note, target), &waiting],
    );
    b.read(&a);
    assert_eq!(text_of(&b, linking).1, format!("Voir [le budget](steno:note/{there})"));
    assert_eq!(count(&b, "sync_waits"), 0);
}
