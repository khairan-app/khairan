//! A computer that reads the group for the first time, or was put back to an older copy.

use super::deletions::Held;
use super::meeting_testing::{
    END, action, decision, decisions, later, line, line_at, lines, listen_again, meeting, say, sentence, summarize, transcript,
};
use super::objects::Mode;
use super::testing::*;
use crate::db::memos::MemoChange;
use crate::db::{Db, FromTrash};
use crate::device_sync::exchange::{ANSWER_BYTES, Engine, Source};
use crate::device_sync::state::Kind;
use crate::device_sync::wire::Want;
use crate::model::ProjectSettings;
use tempfile::TempDir;

fn keeping(days: Option<i64>) -> ProjectSettings {
    ProjectSettings { retention_days: days, ..Default::default() }
}

fn retention(db: &Db, id: i64) -> Option<i64> {
    db.get_project(id).unwrap().unwrap().retention_days
}

/// Two computers whose databases were one: `before` was done before the second was copied from the first,
/// then `one` on the first and `two` on the second. The first starts a group, the second joins it.
pub(super) fn copied<T>(
    before: impl FnOnce(&Db) -> T,
    one: impl FnOnce(&Db, &T),
    two: impl FnOnce(&Db, &T),
) -> (Device, Device, T, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let first = Db::open(&dir.path().join("1.db")).unwrap();
    let made = before(&first);
    first.backup_to(&dir.path().join("2.db")).unwrap();
    let second = Db::open(&dir.path().join("2.db")).unwrap();
    one(&first, &made);
    two(&second, &made);
    (Device::of(first, 1, false), Device::of(second, 2, true), made, dir)
}

/// The note `id` was last written on the day `day` of December.
fn written_on(db: &Db, id: i64, day: u32) {
    run(db, "UPDATE memos SET updated_at=?2 WHERE id=?1", &[&id, &format!("2026-12-{day:02}T09:00:00+01:00")]);
}

/// The note `id` was made long enough ago for its history to keep its next text.
fn made_long_ago(db: &Db, id: i64) {
    run(db, "UPDATE memos SET created_at='2026-11-01T09:00:00+01:00' WHERE id=?1", &[&id]);
}

/// The earlier texts of the note `id`, the last one first.
fn earlier(db: &Db, id: i64) -> Vec<String> {
    let versions = db.memo_versions(id).unwrap();
    versions.iter().map(|v| db.memo_version(id, v.id).unwrap().body).collect()
}

fn trash(db: &Db, id: i64) {
    ignore(db.trash_memo(id).unwrap());
}

fn put_in(db: &Db, note: i64, folder: Option<i64>) {
    ignore(db.update_memo(note, &MemoChange { folder_id: Some(folder), ..Default::default() }).unwrap());
}

/// The names of the folders, and of the one each note is in.
fn folders(db: &Db) -> Vec<String> {
    column(db, "SELECT name FROM memo_folders ORDER BY name, id")
}

fn filed(db: &Db) -> Vec<String> {
    column(
        db,
        "SELECT m.title || ' in ' || coalesce(f.name, p.name, 'nothing') FROM memos m LEFT JOIN memo_folders f ON f.id = m.folder_id \
         LEFT JOIN projects p ON p.id = m.project_id ORDER BY m.title, m.id",
    )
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

/// Two copies of a database: on the second one, notes and a folder that both have were put in a folder and in a
/// project made since, called as two of the first one.
#[test]
fn what_was_put_in_a_folder_or_a_project_called_the_same_is_in_it_on_every_computer() {
    let before = |db: &Db| {
        let notes = ["Cite", "Classée", "Du projet", "Déplacée", "Réécrite"].map(|title| note(db, title, "Une ligne"));
        notes.iter().for_each(|id| written_on(db, *id, 1));
        (notes, ["Romans", "À trier"].map(|name| db.create_memo_folder(name, None, None).unwrap()))
    };
    let make = |db: &Db, since: &str| {
        let (f, p) = (db.create_memo_folder("Ateliers", None, None).unwrap(), project(db, "Cygne", "Le site du port"));
        run(db, "UPDATE memo_folders SET created_at=?2 WHERE id=?1", &[&f, &since]);
        run(db, "UPDATE projects SET created_at=?2 WHERE id=?1", &[&p, &since]);
        (f, p)
    };
    let one = |db: &Db, _: &([i64; 5], [i64; 2])| ignore(make(db, "2026-12-01T09:00:00+01:00"));
    let two = |db: &Db, ([cites, filed, kept, moved, rewritten], [romans, _]): &([i64; 5], [i64; 2])| {
        let (f, p) = make(db, "2026-12-02T09:00:00+01:00");
        for id in [cites, rewritten] {
            write(db, *id, &format!("Voir [Cygne](steno:project/{p})"));
            written_on(db, *id, 2);
        }
        put_in(db, *filed, Some(f));
        put_in(db, *moved, Some(f));
        ignore(db.update_memo(*kept, &MemoChange { project_id: Some(Some(p)), ..Default::default() }).unwrap());
        db.move_memo_folder(*romans, Some(f), None, None).unwrap();
    };
    let (a, b, ([cites, .., moved, rewritten], [romans, to_sort]), _dir) = copied(before, one, two);
    // Since the link, on a third computer the others do not meet yet.
    let c = Device::joining(3);
    sync(&a, &c);
    let on_c = |kind, id| c.same(&a, kind, id);
    put_in(&c, on_c(Kind::Note, moved), Some(on_c(Kind::Folder, to_sort)));
    write(&c, on_c(Kind::Note, rewritten), "Écrit depuis");
    capture(&c);
    sync(&a, &b);
    sync(&a, &c);
    sync(&a, &b);
    for d in [&a, &b, &c] {
        assert_eq!(filed(d)[..4], ["Cite in nothing", "Classée in Ateliers", "Du projet in Cygne", "Déplacée in À trier"]);
        assert_eq!(folder(d, d.same(&a, Kind::Folder, romans)).1.map(|id| folder(d, id).0), Some("Ateliers".into()));
        let cited = format!("Voir [Cygne](steno:project/{})", column(d, "SELECT id FROM projects")[0]);
        assert_eq!(text_of(d, d.same(&a, Kind::Note, cites)).1, cited);
        // Of two texts neither of which knew the other, the one written since stays.
        let copy = notes(d)[0];
        assert_eq!((text_of(d, d.same(&a, Kind::Note, rewritten)).1.as_str(), text_of(d, copy).1), ("Écrit depuis", cited));
    }
    assert_eq!((a.all(), b.all()), (c.all(), c.all()));
}

/// The same of the meetings: two that were put in the project, and two where a line cites it. That is no change of now:
/// what a third computer did since the link stays.
#[test]
fn the_meetings_of_a_project_called_the_same_are_in_it_on_every_computer() {
    let before = |db: &Db| {
        let all = ["Point", "Suite", "Bilan", "Retour"].map(|title| meeting(db, title, &["Bonjour."]));
        let typed = line(db, &all[2], "Une ligne");
        (all, typed)
    };
    let one = |db: &Db, _: &([String; 4], i64)| ignore(project(db, "Cygne", "Le site du port"));
    let two = |db: &Db, ([filed, moved, _, cites], typed): &([String; 4], i64)| {
        // Its numbers are not those of the first one.
        let [_, p] = ["Hublot", "Cygne"].map(|name| project(db, name, "Le site du port"));
        run(db, "UPDATE projects SET created_at='2026-12-02T09:00:00+01:00'", &[]);
        for id in [filed, moved] {
            ignore(db.attach_meeting(id, Some(p)).unwrap());
        }
        db.update_note(*typed, &format!("Voir [Cygne](steno:project/{p})")).unwrap();
        line(db, cites, &format!("Dans [Cygne](steno:project/{p})"));
    };
    let (a, b, ([filed, moved, rewritten, cites], typed), _dir) = copied(before, one, two);
    let c = Device::joining(3);
    sync(&a, &c);
    let [moved_on_c, rewritten_on_c] = [&moved, &rewritten].map(|id| c.meeting_of(&a, id));
    let elsewhere = project(&c, "Brindille", "");
    ignore(c.attach_meeting(&moved_on_c, Some(elsewhere)).unwrap());
    let typed_on_c = c.notes(&rewritten_on_c).unwrap()[0].id;
    c.update_note(typed_on_c, "Écrite depuis").unwrap();
    capture(&c);
    b.read(&a);
    capture(&b);
    assert_eq!(unnoticed(&b), Vec::<String>::new());
    sync(&a, &b);
    sync(&a, &c);
    sync(&a, &b);
    for (d, typed) in [(&a, typed), (&b, typed), (&c, typed_on_c)] {
        let project_of = |id: &str| {
            let p = d.get_meeting(&d.meeting_of(&a, id)).unwrap().unwrap().project_id;
            p.map(|p| d.get_project(p).unwrap().unwrap().name)
        };
        assert_eq!([&filed, &moved].map(|id| project_of(id)), [Some("Cygne".into()), Some("Brindille".into())]);
        let cited = |word: &str| format!("{word} [Cygne](steno:project/{})", column(d, "SELECT id FROM projects WHERE name='Cygne'")[0]);
        assert_eq!(lines(d, &d.meeting_of(&a, &cites)), [cited("Dans")]);
        // Of two texts neither of which knew the other, the one written since stays, and the other is another line.
        let there = d.notes(&d.meeting_of(&a, &rewritten)).unwrap();
        let (itself, others): (Vec<_>, Vec<_>) = there.into_iter().partition(|n| n.id == typed);
        assert_eq!([itself, others].map(|n| n[0].text.clone()), ["Écrite depuis".to_string(), cited("Voir")]);
    }
    assert_eq!((a.all(), b.all()), (c.all(), c.all()));
}

/// The computer `n`, that is about to join with a project of its own, made another day than the others.
fn with_a_project(n: u32, name: &str, context: &str) -> Device {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, name, context);
    run(&db, "UPDATE projects SET created_at=?2 WHERE id=?1", &[&p, &format!("2026-12-0{n}T09:00:00+01:00")]);
    Device::of(db, n, true)
}

/// Nothing says which was written first, and those who joined before knew nothing of it: each stays.
#[test]
fn the_context_of_each_project_called_the_same_is_kept_whoever_joined_before() {
    let a = Device::first(1);
    ignore(project(&a, "Cygne", "Du premier"));
    let [b, c] = [(2, "Du deuxième"), (3, "Du troisième")].map(|(n, context)| with_a_project(n, "Cygne", context));
    sync(&a, &b);
    sync(&a, &c);
    sync(&a, &b);
    for d in [&a, &b, &c] {
        assert_eq!(column(d, "SELECT context FROM projects"), ["Du premier"]);
        assert_eq!(column(d, "SELECT text FROM project_files ORDER BY text"), ["Du deuxième", "Du troisième"]);
    }
    assert_eq!((a.all(), b.all()), (c.all(), c.all()));
}

/// The group had none before another computer joined: written again since, that one is not the context of the next to join.
#[test]
fn a_context_written_from_the_one_a_computer_brought_hides_no_other() {
    let a = Device::first(1);
    let p = project(&a, "Cygne", "");
    let b = with_a_project(2, "Cygne", "Du deuxième");
    sync(&a, &b);
    assert_eq!(column(&a, "SELECT context FROM projects"), ["Du deuxième"]);
    a.update_project(p, "Cygne", Some("Du deuxième, revu"), None, None).unwrap();
    let c = with_a_project(3, "Cygne", "Du troisième");
    sync(&a, &c);
    sync(&a, &b);
    for d in [&a, &b, &c] {
        assert_eq!(column(d, "SELECT context FROM projects"), ["Du deuxième, revu"]);
        assert_eq!(column(d, "SELECT text FROM project_files"), ["Du troisième"]);
    }
}

/// The first reading of the group was cut. What both computers have is told meanwhile, and names a folder that
/// turns out to be one of the group.
#[test]
fn what_was_told_before_a_folder_was_joined_to_one_called_the_same_is_in_it_too() {
    let make = |db: &Db| db.create_memo_folder("Ateliers", None, None).unwrap();
    let (a, b, n, _dir) = copied(|db| note(db, "Budget", "Une ligne"), |db, _| ignore(make(db)), |_, _| {});
    let page = a.engine.changes(b.id, None, 500).unwrap();
    let its_note = page.objects.iter().find(|h| h.k == Kind::Note).unwrap();
    let want = Want { k: its_note.k, u: its_note.u.clone(), all: true, p: its_note.f.keys().cloned().collect() };
    b.sync_apply(&a.engine.values(&[want], usize::MAX).unwrap(), "fr", &mut |_| {}).unwrap();
    put_in(&b, n, Some(make(&b)));
    a.read(&b);
    assert_eq!((folders(&a), filed(&a)), (vec!["Ateliers".into()], vec!["Budget in nothing".into()]));
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!((folders(d), filed(d)), (vec!["Ateliers".into()], vec!["Budget in Ateliers".into()]));
    }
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

/// A meeting that went on the first computer is being listened to on the copy when it reads the group: asked about
/// as any other, once it ends.
#[test]
fn nor_does_what_was_heard_while_a_meeting_was_listened_to() {
    let goes: [fn(&Db, &str); 2] = [|d, id| ignore(d.trash_meeting(id).unwrap()), |d, id| ignore(d.delete_meeting(id).unwrap())];
    for (for_good, go) in goes.into_iter().enumerate() {
        for delete in [true, false] {
            let (a, b, id, _dir) = copied(|db| meeting(db, "Point", &["Bonjour."]), |_, _| {}, |_, _| {});
            capture(&a);
            go(&a, &id);
            listen_again(&b, &id);
            sync(&a, &b);
            assert_eq!((count(&b, "live_meetings"), b.sync_held().unwrap()), (1, None));
            b.set_meeting_status(&id, "done").unwrap();
            sync(&a, &b);
            let one = Some(Held { meetings: 1, ..Held::default() });
            assert_eq!((count(&b, "live_meetings"), b.sync_held().unwrap()), (1, one), "{for_good} {delete}");
            b.sync_answer(delete, "fr", &mut |_| {}).unwrap();
            sync(&a, &b);
            let left = i64::from(!delete);
            assert_eq!((count(&a, "live_meetings"), count(&b, "live_meetings")), (left, left), "{for_good} {delete}");
            assert_eq!(a.all(), b.all());
        }
    }
}

/// What the group says of a meeting that is listened to waits. Nothing is told of the one that is here until the two
/// have met, not even to whoever asks for it.
#[test]
fn a_meeting_is_not_given_before_it_met_the_one_of_the_group() {
    let before = |db: &Db| meeting(db, "Point", &["Bonjour."]);
    let (a, b, id, _dir) = copied(before, |db, id| ignore(line(db, id, "Une ligne")), |_, _| {});
    listen_again(&b, &id);
    sync(&a, &b);
    b.set_meeting_status(&id, "done").unwrap();
    capture(&b);
    let want = Want { k: Kind::Meeting, u: b.name(&id), all: true, p: vec!["title".into(), "transcript".into()] };
    assert!(b.engine.values(&[want], ANSWER_BYTES).unwrap()[0].f.is_empty());
    assert_eq!(lines(&b, &id), Vec::<String>::new());
    sync(&a, &b);
    assert_eq!(lines(&b, &id), ["Une ligne"]);
    assert_eq!(a.all(), b.all());
}

/// The two copies were linked while the first one listened to the meeting. The other goes on with it too, then deletes it for
/// good: nobody there ever read what is said here, which is as old as the link for all it knows.
#[test]
fn what_is_said_during_the_link_keeps_a_meeting_the_other_copy_deletes() {
    let listens = |db: &Db, id: &String| {
        listen_again(db, id);
        say(db, id, "Un ici.");
        db.set_meeting_context(id, "Contexte d'ici.", None).unwrap();
    };
    let (a, b, id, _dir) = copied(|db| meeting(db, "Point", &["Bonjour."]), listens, |_, _| {});
    let ends = |d: &Device| {
        d.end_meeting(&id, END).unwrap();
        d.set_meeting_status(&id, "done").unwrap();
    };
    listen_again(&b, &id);
    say(&b, &id, "Un là.");
    run(&b, "UPDATE segments SET t0=t0+2, t1=t1+2 WHERE seq=2", &[]);
    b.set_meeting_context(&id, "Contexte de là.", None).unwrap();
    ends(&b);
    a.read(&b);
    later();
    ignore(b.trash_meeting(&id).unwrap());
    ignore(b.delete_trashed_meetings(FromTrash::One(&id)).unwrap());
    a.read(&b);
    ends(&a);
    for _ in 0..2 {
        sync(&a, &b);
    }
    let back = b.meeting_of(&a, &id);
    for (d, id) in [(&a, &id), (&b, &back)] {
        // What was said there went with it.
        assert_eq!(transcript(d, id), ["1 Bonjour.", "2 Un ici."]);
        assert_eq!(d.meeting_context(id).unwrap().text, "Contexte d'ici.");
    }
    assert_eq!(a.all(), b.all());
}

/// A note, a project and a meeting are deleted for good by a computer that never read what a copy of the database says in them,
/// and come back for what was done elsewhere meanwhile, before that copy is linked. None of its texts is lost, though they are as
/// old as those that were deleted, or older.
#[test]
fn what_only_a_copy_says_is_kept_when_what_was_deleted_came_back() {
    let dir = tempfile::tempdir().unwrap();
    let first = Db::open(&dir.path().join("1.db")).unwrap();
    let (n, p, m) = (note(&first, "Budget", "Une ligne"), project(&first, "Cygne", "Le site"), meeting(&first, "Point", &["Bonjour."]));
    let typed = line(&first, &m, "Une ligne");
    first.set_meeting_context(&m, "Le contexte", None).unwrap();
    made_long_ago(&first, n);
    first.backup_to(&dir.path().join("3.db")).unwrap();
    let copy = Db::open(&dir.path().join("3.db")).unwrap();
    for (db, text, day) in [(&first, "Trois pages", 3), (&copy, "Deux pages", 2)] {
        write(db, n, text);
        written_on(db, n, day);
    }
    copy.update_project(p, "Cygne", Some("Le site de la copie"), None, None).unwrap();
    run(&copy, "UPDATE projects SET updated_at=?1", &[&column(&first, "SELECT updated_at FROM projects")[0]]);
    copy.update_note(typed, "Une ligne de la copie").unwrap();
    copy.set_meeting_context(&m, "Le contexte de la copie", None).unwrap();
    run(&copy, "UPDATE meeting_context SET updated_at=?1", &[&column(&first, "SELECT updated_at FROM meeting_context")[0]]);

    let (a, b) = (Device::of(first, 1, false), Device::joining(2));
    sync(&a, &b);
    erase(&b, b.same(&a, Kind::Note, n));
    ignore(b.delete_project(b.same(&a, Kind::Project, p), false).unwrap());
    let there = b.meeting_of(&a, &m);
    ignore(b.trash_meeting(&there).unwrap());
    ignore(b.delete_trashed_meetings(FromTrash::One(&there)).unwrap());
    a.update_project(p, "Cygnes", None, None, None).unwrap();
    ignore(a.set_memo_tags(n, &["Urgent".into()]).unwrap());
    line_at(&a, &m, "Une autre ligne", "2026-12-01T08:32:00Z");
    sync(&a, &b);
    assert_eq!((titles(&b).len(), count(&b, "projects"), count(&b, "live_meetings")), (1, 1, 1));

    let c = Device::of(copy, 3, true);
    for _ in 0..2 {
        sync(&a, &c);
        sync(&a, &b);
    }
    for d in [&a, &b, &c] {
        let id = d.meeting_of(&a, &m);
        assert_eq!(lines(d, &id), ["Une ligne", "Une ligne de la copie", "Une autre ligne"]);
        assert_eq!(d.meeting_context(&id).unwrap().text, "Le contexte");
        assert_eq!(column(d, "SELECT text FROM context_files"), ["Le contexte de la copie"]);
        assert_eq!(column(d, "SELECT context FROM projects"), ["Le site"]);
        assert_eq!(column(d, "SELECT text FROM project_files"), ["Le site de la copie"]);
        assert_eq!(column(d, "SELECT body FROM memo_bodies"), ["Trois pages"]);
    }
    assert_eq!(earlier(&c, n), ["Deux pages", "Une ligne"]);
    assert_eq!((a.all(), b.all()), (b.all(), c.all()));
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
    b.engine.met(a.id, a.engine.read_so_far(Source::Direct(b.id)).unwrap().as_ref()).unwrap();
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
    let read = |d: &Device| d.engine.read_so_far(Source::Direct(a.id)).unwrap();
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

#[test]
fn a_note_out_of_the_trash_on_either_copy_stays_out_of_it() {
    let thrown_away = |db: &Db| {
        let n = note(db, "Budget", "Une ligne");
        trash(db, n);
        run(db, "UPDATE memos SET deleted_at='2026-11-20T10:00:00+01:00', updated_at='2026-11-01T10:00:00+01:00' WHERE id=?1", &[&n]);
        let both = note(db, "Brouillon", "Une ligne");
        trash(db, both);
        n
    };
    let restore = |db: &Db, n: &i64| ignore(db.restore_memo(*n).unwrap());
    // Taken out of the trash since the copy: on the first one, then on the other.
    for (a, b, _, _dir) in [copied(thrown_away, restore, |_, _| {}), copied(thrown_away, |_, _| {}, restore)] {
        b.read(&a);
        if b.sync_held().unwrap().is_some() {
            // The group threw it away: the user is asked first.
            assert_eq!(titles(&b), ["Budget"]);
            b.sync_answer(false, "fr", &mut |_| {}).unwrap();
        }
        sync(&a, &b);
        for d in [&a, &b] {
            assert_eq!((titles(d), count(d, "memos"), d.sync_held().unwrap()), (vec!["Budget".into()], 2, None));
        }
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn a_note_the_group_threw_away_waits_for_the_users_word() {
    for keep in [true, false] {
        let (a, b, n, _dir) = copied(|db| note(db, "Budget", "Une ligne"), |_, _| {}, |_, _| {});
        capture(&a);
        trash(&a, n);
        sync(&a, &b);
        assert_eq!((titles(&b), b.sync_held().unwrap()), (vec!["Budget".into()], Some(Held { notes: 1, ..Default::default() })));
        // What is written in it meanwhile elsewhere changes nothing to that.
        ignore(a.set_memo_tags(n, &["Urgent".into()]));
        sync(&a, &b);
        assert_eq!((titles(&b), titles(&a)), (vec!["Budget".into()], vec![]));
        b.sync_answer(!keep, "fr", &mut |_| {}).unwrap();
        assert_eq!(b.sync_held().unwrap(), None);
        sync(&a, &b);
        let live = if keep { vec!["Budget".to_string()] } else { Vec::new() };
        assert_eq!((titles(&a), titles(&b)), (live.clone(), live));
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn a_page_whoever_threw_the_note_away_had_not_seen_is_not_lost() {
    // On the copy: a tag on the 6th, then the trash. On the first: a page written on the 5th.
    let before = |db: &Db| {
        let n = note(db, "Budget", "Une ligne");
        made_long_ago(db, n);
        n
    };
    let page = |db: &Db, n: &i64| {
        write(db, *n, "Trois pages");
        written_on(db, *n, 5);
    };
    let thrown_away = |db: &Db, n: &i64| {
        db.set_memo_tags(*n, &["Urgent".into()]).unwrap();
        trash(db, *n);
        run(db, "UPDATE memos SET updated_at='2026-12-06T09:00:00+01:00', deleted_at='2026-12-06T09:01:00+01:00' WHERE id=?1", &[n]);
    };
    let (a, b, n, _dir) = copied(before, page, thrown_away);
    sync(&a, &b);
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!((titles(d), text_of(d, n).1.as_str()), (vec!["Budget".into()], "Trois pages"));
    }
    assert_eq!(a.all(), b.all());
}

#[test]
fn an_older_text_does_not_come_back_because_the_note_was_tagged_since() {
    let before = |db: &Db| {
        let n = note(db, "Budget", "Une ligne");
        made_long_ago(db, n);
        n
    };
    let page = |db: &Db, n: &i64| {
        write(db, *n, "Trois pages");
        written_on(db, *n, 5);
    };
    let tag = |db: &Db, n: &i64| {
        db.set_memo_tags(*n, &["Urgent".into()]).unwrap();
        written_on(db, *n, 6);
    };
    for (a, b, n, _dir) in [copied(before, page, tag), copied(before, tag, page)] {
        sync(&a, &b);
        sync(&a, &b);
        for d in [&a, &b] {
            assert_eq!((count(d, "memos"), text_of(d, n).1.as_str()), (1, "Trois pages"));
            assert_eq!(column(d, "SELECT tag FROM memo_tags"), ["Urgent"]);
        }
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn two_texts_neither_of_which_comes_from_the_other_are_both_kept() {
    let before = |db: &Db| {
        let n = note(db, "Budget", "Une ligne");
        made_long_ago(db, n);
        n
    };
    let writes = |text: &'static str, day| {
        move |db: &Db, n: &i64| {
            write(db, *n, text);
            written_on(db, *n, day);
        }
    };
    let (a, b, n, _dir) = copied(before, writes("Trois pages", 5), writes("Deux pages", 6));
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!((count(d, "memos"), text_of(d, n).1.as_str()), (1, "Deux pages"));
        assert!(earlier(d, n).iter().any(|text| text == "Trois pages"), "{:?}", earlier(d, n));
    }
}

/// Nothing in the tables says when a line of a meeting or its context was last written. The group wrote both again
/// since it started; a copy where they had been written otherwise before joins it.
#[test]
fn a_line_or_a_context_the_group_wrote_since_does_not_hide_the_one_of_a_copy() {
    let write = |db: &Db, (id, typed): &(String, i64), text: &str| {
        db.update_note(*typed, text).unwrap();
        db.set_meeting_context(id, text, None).unwrap();
    };
    let before = |db: &Db| {
        let id = meeting(db, "Point", &["Bonjour."]);
        let typed = line(db, &id, "Une ligne");
        db.set_meeting_context(&id, "Une ligne", None).unwrap();
        (id, typed)
    };
    // The text both had is known to whoever wrote the next one: it is no other version.
    for (on_the_copy, others) in
        [(Some("Sur la copie"), &["Sur la copie"][..]), (Some("Une autre encore"), &["Une autre encore"]), (None, &[])]
    {
        let written = |db: &Db, at: &(String, i64)| on_the_copy.into_iter().for_each(|text| write(db, at, text));
        let (a, b, at, _dir) = copied(before, |_, _| {}, written);
        capture(&a);
        write(&a, &at, "Depuis la liaison");
        sync(&a, &b);
        for d in [&a, &b] {
            let (itself, other_lines): (Vec<_>, Vec<_>) = d.notes(&at.0).unwrap().into_iter().partition(|n| n.id == at.1);
            assert_eq!(itself[0].text, "Depuis la liaison");
            assert_eq!(other_lines.into_iter().map(|n| n.text).collect::<Vec<_>>(), others);
            assert_eq!(column(d, "SELECT text FROM meeting_context"), ["Depuis la liaison"]);
            assert_eq!(column(d, "SELECT text FROM context_files"), others);
        }
        assert_eq!(a.all(), b.all());
    }
}

/// Changed on both copies, a line cites something that only one of them made confidential. Never told from there, it is
/// another line than the one the other copy tells of.
#[test]
fn a_line_that_cites_something_confidential_on_one_of_the_copies_is_not_lost() {
    let before = |db: &Db| {
        let (id, pay) = (meeting(db, "Point", &["Bonjour."]), note(db, "Paie", "Un montant"));
        let typed = line(db, &id, &format!("Voir [Paie](steno:note/{pay})"));
        (id, pay, typed)
    };
    let held_back = |db: &Db, (_, pay, typed): &(String, i64, i64)| {
        lock(db, *pay, true);
        db.update_note(*typed, &format!("Voir [Paie](steno:note/{pay}), 1234")).unwrap();
    };
    let changed = |db: &Db, (.., typed): &(String, i64, i64)| db.update_note(*typed, "Voir plus tard").unwrap();
    let (a, b, (id, pay, _), _dir) = copied(before, held_back, changed);
    sync(&a, &b);
    assert_eq!(lines(&a, &id), [format!("Voir [Paie](steno:note/{pay}), 1234"), "Voir plus tard".into()]);
    assert_eq!(lines(&b, &id), ["Voir plus tard"]);
    assert!(b.all().iter().all(|(path, value)| !format!("{path} {value}").contains("1234")));
}

/// Nothing says when a user corrected what a summary had written, and the summary of the other copy may be a later one: what
/// an agent wrote never takes the place of what a user did.
#[test]
fn what_a_user_corrected_is_not_undone_by_a_later_summary_of_a_copy() {
    let summary = |db: &Db, id: &String| summarize(db, id, "# Résumé", &["Livrer"], &["Camille: Relire"]);
    let before = |db: &Db| {
        let id = meeting(db, "Point", &["Bonjour."]);
        summary(db, &id);
        run(db, "UPDATE reports SET generated_at='2026-12-01T10:40:00+01:00'", &[]);
        run(db, "UPDATE decisions SET created_at='2026-12-01T10:40:00+01:00'", &[]);
        id
    };
    let corrected = |db: &Db, id: &String| {
        ignore(db.update_action(action(db, id, "Relire"), Some("Relire le plan"), None, None).unwrap());
        ignore(db.update_decision(decision(db, id, "Livrer"), "Livrer mardi").unwrap());
    };
    for (a, b, id, _dir) in [copied(before, corrected, summary), copied(before, summary, corrected)] {
        sync(&a, &b);
        for d in [&a, &b] {
            assert_eq!(column(d, "SELECT text FROM actions"), ["Relire le plan"]);
            assert_eq!(decisions(d, &id), ["Livrer mardi"]);
        }
        assert_eq!(a.all(), b.all());
    }
}

/// A passage is named after when it was kept, whatever it is called.
#[test]
fn a_passage_that_one_copy_called_something_else_is_still_one() {
    let before = |db: &Db| {
        let id = meeting(db, "Point", &["Bonjour.", "On livre mardi."]);
        let passage = db.create_extract(&id, &[sentence(db, &id, 2)], Some("La date")).unwrap();
        run(db, "UPDATE extracts SET created_at='2026-12-01T10:40:00+01:00', updated_at='2026-12-01T10:40:00+01:00'", &[]);
        passage
    };
    let renamed = |db: &Db, passage: &i64| ignore(db.rename_extract(*passage, Some("La livraison")).unwrap());
    for (a, b, _, _dir) in [copied(before, renamed, |_, _| {}), copied(before, |_, _| {}, renamed)] {
        sync(&a, &b);
        for d in [&a, &b] {
            assert_eq!(column(d, "SELECT title FROM extracts"), ["La livraison"]);
        }
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn of_two_names_or_two_places_the_one_given_since_the_copy_stays() {
    let before = |db: &Db| {
        let dirs = ["Ateliers", "Budget", "Clients"].map(|name| db.create_memo_folder(name, None, None).unwrap());
        run(db, "UPDATE memo_folders SET created_at='2026-11-01T09:00:00+01:00'", &[]);
        (dirs, ["Un", "Deux", "Trois"].map(|title| note(db, title, "Une ligne")))
    };
    let one = |db: &Db, ([ateliers, _, clients], [un, _, trois]): &([i64; 3], [i64; 3])| {
        db.rename_memo_folder(*ateliers, "Ateliers 2025").unwrap();
        put_in(db, *un, Some(*ateliers));
        put_in(db, *trois, Some(*clients));
    };
    let two = |db: &Db, ([ateliers, budget, _], [_, deux, trois]): &([i64; 3], [i64; 3])| {
        db.rename_memo_folder(*budget, "Budget 2026").unwrap();
        db.move_memo_folder(*budget, Some(*ateliers), None, None).unwrap();
        put_in(db, *deux, Some(*ateliers));
        put_in(db, *trois, Some(*ateliers));
    };
    let (a, b, ([ateliers, budget, _], _), _dir) = copied(before, one, two);
    sync(&a, &b);
    for d in [&a, &b] {
        assert_eq!(folders(d), ["Ateliers 2025", "Budget 2026", "Clients"]);
        assert_eq!(folder(d, budget).1, Some(ateliers));
        // Nothing says when a note was put where it is: of two places, the group's.
        assert_eq!(filed(d), ["Deux in Ateliers 2025", "Trois in Clients", "Un in Ateliers 2025"]);
    }
    assert_eq!(a.all(), b.all());
}

/// What the rules of the first link leave to neither: a thing one of the two has, and the other has not.
#[test]
fn what_one_of_two_copies_has_stays() {
    let before = |db: &Db| {
        let f = db.create_memo_folder("À trier", None, None).unwrap();
        let n = note_in(db, "Budget", "Une ligne", None, Some(f));
        db.set_memo_tags(n, &["Urgent".into()]).unwrap();
        db.set_memo_pinned(n, true).unwrap();
        let p = project(db, "Cygne", "Le site du port");
        db.add_project_file(p, "Plan.md", "md", 4, "# Un", false).unwrap();
        let archived = project(db, "Brindille", "");
        db.set_project_archived(archived, true).unwrap();
        (n, p, archived)
    };
    let take_away = |db: &Db, (n, p, archived): &(i64, i64, i64)| {
        put_in(db, *n, None);
        db.set_memo_tags(*n, &["Relu".into()]).unwrap();
        db.set_memo_pinned(*n, false).unwrap();
        db.update_project(*p, "Cygne", Some(""), None, None).unwrap();
        run(db, "DELETE FROM project_files", &[]);
        db.set_project_archived(*archived, false).unwrap();
    };
    for (a, b, _, _dir) in [copied(before, take_away, |_, _| {}), copied(before, |_, _| {}, take_away)] {
        let archived_in_the_group = column(&a, "SELECT archived FROM projects ORDER BY id");
        sync(&a, &b);
        for d in [&a, &b] {
            assert_eq!(filed(d), ["Budget in À trier"]);
            assert_eq!(column(d, "SELECT tag FROM memo_tags ORDER BY tag"), ["Relu", "Urgent"]);
            assert_eq!(column(d, "SELECT count(*) FROM memos WHERE pinned_at IS NOT NULL"), ["1"]);
            assert_eq!(column(d, "SELECT context FROM projects ORDER BY id"), ["Le site du port", ""]);
            assert_eq!(column(d, "SELECT text FROM project_files"), ["# Un"]);
            // Nothing says when a project was archived: the group does.
            assert_eq!(column(d, "SELECT archived FROM projects ORDER BY id"), archived_in_the_group);
        }
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn a_name_given_to_another_thing_since_the_copy_is_not_the_same_thing() {
    let before = |db: &Db| {
        let f = db.create_memo_folder("Ateliers", None, None).unwrap();
        let p = project(db, "Cygne", "Contexte du port");
        note_in(db, "Dans le dossier", "Une ligne", None, Some(f));
        note_in(db, "Dans le projet", "Une ligne", Some(p), None);
        (f, p)
    };
    let one = |db: &Db, (f, p): &(i64, i64)| {
        db.rename_memo_folder(*f, "Ateliers 2025").unwrap();
        db.create_memo_folder("Ateliers", None, None).unwrap();
        db.update_project(*p, "Cygne 2025", None, None, None).unwrap();
        project(db, "Cygne", "Contexte du nouveau");
    };
    let (a, b, (f, p), _dir) = copied(before, one, |_, _| {});
    // The new ones are told first.
    capture(&a);
    let last = |kind: Kind, id: i64| {
        run(&a, "UPDATE sync_objects SET seq=1000+?2 WHERE uid=?1", &[&a.uid(kind, id), &id]);
        run(&a, "UPDATE sync_state SET seq=2000", &[]);
    };
    last(Kind::Folder, f);
    last(Kind::Project, p);
    b.read(&a);
    a.read(&b);
    for d in [&a, &b] {
        assert_eq!(folders(d), ["Ateliers", "Ateliers 2025"]);
        assert_eq!(
            column(d, "SELECT name || ', ' || context FROM projects ORDER BY name"),
            ["Cygne, Contexte du nouveau", "Cygne 2025, Contexte du port"]
        );
        assert_eq!(filed(d), ["Dans le dossier in Ateliers 2025", "Dans le projet in Cygne 2025"]);
        assert_eq!(count(d, "project_files"), 0);
    }
    assert_eq!(a.all(), b.all());
}

#[test]
fn things_called_the_same_are_joined_whatever_is_told_first() {
    let make = |db: &Db, title: &str| {
        let p = project(db, "Cygne", "Le site du port");
        let top = db.create_memo_folder("Clients", None, Some(p)).unwrap();
        let sub = db.create_memo_folder("Contrats", Some(top), Some(p)).unwrap();
        let other = db.create_memo_folder("Contrats", None, None).unwrap();
        note_in(db, title, "Une ligne", Some(p), Some(sub));
        [(Kind::Project, p), (Kind::Folder, top), (Kind::Folder, sub), (Kind::Folder, other)]
    };
    for upside_down in [false, true] {
        let (a, b) = (Device::first(1), Device::joining(2));
        let made = make(&a, "Du premier");
        let there = make(&b, "Du second");
        capture(&a);
        if upside_down {
            for (rank, (kind, id)) in (1000_i64..).zip(made.iter().rev()) {
                run(&a, "UPDATE sync_objects SET seq=?2 WHERE uid=?1", &[&a.uid(*kind, *id), &rank]);
            }
            run(&a, "UPDATE sync_state SET seq=2000", &[]);
        }
        // An object at a time, as when each is on a page of its own.
        for (rank, page) in a.engine.changes(b.id, None, 500).unwrap().objects.iter().enumerate() {
            let want = Want { k: page.k, u: page.u.clone(), all: true, p: page.f.keys().cloned().collect() };
            let objects = a.engine.values(&[want], usize::MAX).unwrap();
            b.sync_apply(&objects, "fr", &mut |_| {}).unwrap_or_else(|e| panic!("object {rank}: {e:#}"));
        }
        sync(&a, &b);
        for ((kind, id), (_, here)) in made.iter().zip(&there) {
            assert_eq!(b.same(&a, *kind, *id), *here, "{kind:?}");
        }
        for d in [&a, &b] {
            assert_eq!((count(d, "projects"), folders(d)), (1, vec!["Clients".into(), "Contrats".into(), "Contrats".into()]));
            assert_eq!(filed(d), ["Du premier in Contrats", "Du second in Contrats"]);
            assert_eq!(count(d, "memos WHERE project_id IS NOT NULL"), 2);
        }
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn neither_a_project_nor_a_folder_goes_without_the_users_word() {
    let before = |db: &Db| {
        let p = project(db, "Cygne", "Trois pages de contexte");
        db.add_project_file(p, "Plan.md", "md", 4, "# Un", false).unwrap();
        ignore(db.set_project_settings(p, &keeping(Some(30))).unwrap());
        (p, db.create_memo_folder("Ateliers", None, Some(p)).unwrap())
    };
    // The other computer goes on keeping its transcripts for a month: that alone brings nothing back.
    let keeps_all = |db: &Db, (p, _): &(i64, i64)| ignore(db.set_project_settings(*p, &keeping(None)).unwrap());
    for keep in [true, false] {
        let (a, b, (p, f), _dir) = copied(before, keeps_all, |_, _| {});
        capture(&a);
        ignore(a.delete_memo_folder(f).unwrap());
        ignore(a.delete_project(p, false).unwrap());
        sync(&a, &b);
        let asked = Held { projects: 1, folders: 1, ..Default::default() };
        assert_eq!((count(&b, "projects"), b.sync_held().unwrap()), (1, Some(asked)));
        b.sync_answer(!keep, "fr", &mut |_| {}).unwrap();
        sync(&a, &b);
        let left = i64::from(keep);
        for d in [&a, &b] {
            assert_eq!((count(d, "projects"), count(d, "project_files"), count(d, "memo_folders")), (left, left, left));
            assert_eq!(d.sync_held().unwrap(), None);
        }
        assert_eq!(a.all(), b.all());
    }
}

#[test]
fn nor_after_an_older_copy_was_put_back() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::first(1);
    let p = project(&a, "Cygne", "Trois pages de contexte");
    let n = note(&a, "Budget", "Une ligne");
    let b = Device::of(Db::open(&dir.path().join("2.db")).unwrap(), 2, true);
    sync(&a, &b);
    b.backup_to(&dir.path().join("older.db")).unwrap();
    ignore(a.delete_project(p, false).unwrap());
    trash(&a, n);
    sync(&a, &b);
    assert_eq!((count(&b, "projects"), titles(&b)), (0, vec![]));
    drop(b);

    let b = Device::on(Db::open(&dir.path().join("older.db")).unwrap());
    b.read(&a);
    assert_eq!(b.sync_held().unwrap(), Some(Held { notes: 1, projects: 1, ..Default::default() }));
    assert_eq!((count(&b, "projects"), titles(&b)), (1, vec!["Budget".into()]));
    b.sync_answer(false, "fr", &mut |_| {}).unwrap();
    sync(&a, &b);
    assert_eq!((count(&a, "projects"), titles(&a)), (1, vec!["Budget".into()]));
    assert_eq!(a.all(), b.all());
}
