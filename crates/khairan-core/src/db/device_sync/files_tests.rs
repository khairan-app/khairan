//! The attachments of notes, between devices that each have their own files.

use super::testing::*;
use crate::db::Db;
use crate::db::memo_files::NewMemoFile;
use crate::device_sync::exchange::{Engine, LeftOut};
use crate::device_sync::memory::sha256;
use crate::device_sync::state::Kind;
use crate::model::AwaitedFile;
use std::path::PathBuf;

pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\nun plan";

pub(crate) fn stored(sha: &str) -> PathBuf {
    crate::paths::files_dir().join(sha)
}

/// Attaches `content` to the note `id`, its file in this thread's folder.
pub(crate) fn attach(db: &Db, id: i64, name: &str, content: &[u8]) -> (i64, String) {
    let sha = sha256(content);
    let size = i64::try_from(content.len()).unwrap();
    let text = if name.ends_with(".md") { std::str::from_utf8(content).unwrap() } else { "" };
    let f = NewMemoFile { memo_id: id, name, mime: "application/octet-stream", size, sha256: &sha, text, truncated: false };
    let place = || {
        std::fs::create_dir_all(crate::paths::files_dir())?;
        Ok(std::fs::write(stored(&sha), content)?)
    };
    (db.insert_memo_file(&f, place).unwrap().id, sha)
}

/// The attachments: note, name and SHA-256.
pub(crate) fn attached(db: &Db) -> Vec<String> {
    column(
        db,
        "SELECT m.title || ' ' || f.name || ' ' || substr(f.sha256, 1, 8) FROM memo_files f JOIN memos m ON m.id = f.memo_id ORDER BY 1",
    )
}

fn pending(db: &Db) -> i64 {
    column(db, "SELECT count(*) FROM sync_objects WHERE pending = 1")[0].parse().unwrap()
}

#[test]
fn an_attachment_comes_with_its_content_and_the_text_that_shows_it() {
    let a = Apart::new(|| Device::first(1));
    a.run(|d| {
        let n = note(d, "Plans", "![](plan.png)");
        let (plan, _) = attach(d, n, "plan.png", PNG);
        run(d, "UPDATE memo_embeds SET file_id=?1 WHERE memo_id=?2", &[&plan, &n]);
        let (minutes, _) = attach(d, n, "Relevé.md", "Trois écrans".as_bytes());
        write(d, n, &format!("![](plan.png)\n\nVoir [le relevé](steno:file/{minutes})"));
    });
    let b = Device::joining(2);
    // Its files have other ids here.
    let own = note(&b, "Du second", "Une ligne");
    attach(&b, own, "autre.png", b"\x89PNG\r\n\x1a\nun autre");
    a.read_by(&b);

    let n = b.with(|c| c.query_row("SELECT id FROM memos WHERE title='Plans'", [], |r| r.get::<_, i64>(0))).unwrap();
    assert_eq!(std::fs::read(stored(&sha256(PNG))).unwrap(), PNG);
    assert_eq!(
        column(&b, "SELECT name || ' ' || mime || ' ' || size || ' ' || text FROM memo_files WHERE name='Relevé.md'"),
        ["Relevé.md application/octet-stream 13 Trois écrans"]
    );
    let minutes = column(&b, "SELECT id FROM memo_files WHERE name='Relevé.md'").remove(0);
    assert_eq!(text_of(&b, n).1, format!("![](plan.png)\n\nVoir [le relevé](steno:file/{minutes})"));
    assert_eq!(
        column(&b, "SELECT f.name FROM memo_embeds e JOIN memo_files f ON f.id = e.file_id WHERE e.target='plan.png'"),
        ["plan.png"]
    );
    assert_eq!((pending(&b), count(&b, "sync_waits")), (0, 0));
    let there = b.all();
    assert_eq!(a.run(|d| d.all()).iter().find(|(path, v)| there.get(*path) != Some(*v)), None);
    // Found by what it says.
    assert_eq!(column(&b, "SELECT count(*) FROM memo_files WHERE text LIKE '%écrans%'"), ["1"]);

    // Taken away there, it is here too, with its file.
    a.run(|d| run(d, "DELETE FROM memo_files WHERE name='plan.png'", &[]));
    a.read_by(&b);
    assert!(!stored(&sha256(PNG)).exists());
    assert_eq!(attached(&b).len(), 2);
}

#[test]
fn a_note_says_which_files_it_still_waits_for() {
    let a = Apart::new(|| Device::first(1));
    let text = a.run(|d| {
        let n = note(d, "Plans", "![[plan.png]]");
        let (plan, sha) = attach(d, n, "plan.png", PNG);
        let (minutes, _) = attach(d, n, "Relevé.md", "Trois écrans".as_bytes());
        attach(d, n, "point.mp3", b"ID3 un son");
        run(d, "UPDATE memo_files SET mime='image/png' WHERE id=?1", &[&plan]);
        run(d, "UPDATE memo_embeds SET file_id=?1 WHERE memo_id=?2", &[&plan, &n]);
        write(d, n, &format!("![[plan.png]]\n\n![Le plan](steno:file/{plan})\n\nVoir [le relevé](steno:file/{minutes})"));
        // It has lost this one.
        std::fs::remove_file(stored(&sha)).unwrap();
        text_of(d, n).1
    });
    let b = Device::joining(2);
    a.read_by(&b);
    let n = notes(&b)[0];
    let awaited = b.sync_awaited_files(n).unwrap();
    let [plan] = awaited.as_slice() else { panic!("{awaited:?}") };
    let expected = AwaitedFile {
        uid: plan.uid.clone(),
        name: "plan.png".into(),
        mime: "image/png".into(),
        size: i64::try_from(PNG.len()).unwrap(),
        inline: true,
        embeds: vec!["plan.png".into()],
    };
    assert_eq!(*plan, expected);
    // The text names it so until then.
    assert!(text_of(&b, n).1.contains(&format!("![Le plan](steno:file/~{})", plan.uid)), "{}", text_of(&b, n).1);
    assert_eq!(b.sync_awaited_files(note(&b, "Une autre", "")).unwrap(), []);
    assert_eq!(b.sync_awaited_files(999).unwrap(), []);

    b.engine.store_file(&sha256(PNG), PNG).unwrap();
    assert_eq!(b.sync_awaited_files(n).unwrap(), []);
    assert_eq!(text_of(&b, n).1.matches("steno:file/").count(), text.matches("steno:file/").count());
    assert!(!text_of(&b, n).1.contains("/~"), "{}", text_of(&b, n).1);
}

#[test]
fn a_file_taken_away_elsewhere_is_waited_for_no_more() {
    let a = Apart::new(|| Device::first(1));
    a.run(|d| {
        let n = note(d, "Plans", "Une ligne");
        let (_, sha) = attach(d, n, "plan.png", PNG);
        std::fs::remove_file(stored(&sha)).unwrap();
    });
    let b = Device::joining(2);
    a.read_by(&b);
    let n = notes(&b)[0];
    assert_eq!(b.sync_awaited_files(n).unwrap().len(), 1);
    a.run(|d| run(d, "DELETE FROM memo_files", &[]));
    a.read_by(&b);
    assert_eq!(b.sync_awaited_files(n).unwrap(), []);
}

/// A device whose notes have these attachments, by title, that it has lost: they are waited for, wherever it is read.
fn losing(notes: &'static [(&'static str, &'static [&'static str])]) -> Apart {
    Apart::new(move || {
        let d = Device::first(1);
        for (title, names) in notes {
            let n = note(&d, title, "Une ligne");
            for (i, name) in names.iter().enumerate() {
                let (file, sha) = attach(&d, n, name, name.as_bytes());
                run(&d, "UPDATE memo_files SET added_at=?1 WHERE id=?2", &[&format!("2026-12-20T10:00:0{i}Z"), &file]);
                let _ = std::fs::remove_file(stored(&sha));
            }
        }
        d
    })
}

/// What `db` wants, by the names of the test: a content is its own name.
fn wanted(db: &Device, limit: usize) -> Vec<String> {
    let named: Vec<(String, String)> =
        ["a1", "a2", "b1", "b2", "c1", "d1"].map(|name| (sha256(name.as_bytes()), name.to_string())).into_iter().collect();
    let name = |sha: &str| named.iter().find(|(s, _)| s == sha).unwrap().1.clone();
    db.engine.wanted_files(limit).unwrap().iter().map(|f| name(&f.sha256)).collect()
}

fn written_at(db: &Db, title: &str, at: &str) {
    run(db, "UPDATE memos SET updated_at=?1 WHERE title=?2", &[&at, &title]);
}

#[test]
fn what_the_notes_written_last_show_is_wanted_first() {
    let a = losing(&[("Cygne", &["a1", "a2"]), ("Hublot", &["b1", "a2", "b2"]), ("Brindille", &["c1"]), ("Verger", &["d1"])]);
    let b = Device::joining(2);
    a.read_by(&b);
    for (title, at) in [("Cygne", "2026-12-24"), ("Hublot", "2026-12-26"), ("Brindille", "2026-12-25"), ("Verger", "2026-12-27")] {
        written_at(&b, title, &format!("{at}T09:00:00Z"));
    }
    let verger = column(&b, "SELECT id FROM memos WHERE title='Verger'")[0].parse().unwrap();
    ignore(b.trash_memo(verger).unwrap());
    // In the order they were added, the one two notes have once, and those of the trash last.
    assert_eq!(wanted(&b, 99), ["b1", "a2", "b2", "c1", "a1", "d1"]);
    assert_eq!(wanted(&b, 2), ["b1", "a2"]);
    assert_eq!(b.sync_wanted_count().unwrap(), 6);
    written_at(&b, "Cygne", "2026-12-26T10:00:00Z");
    assert_eq!(wanted(&b, 3), ["a1", "a2", "b1"]);
    capture(&b);
    let at = b.seq();
    b.engine.store_file(&sha256(b"a2"), b"a2").unwrap();
    assert_eq!(b.seq(), at, "nothing new for the others");
    assert_eq!((wanted(&b, 99), b.sync_wanted_count().unwrap()), (["a1", "b1", "b2", "c1", "d1"].map(String::from).to_vec(), 5));
}

#[test]
fn nothing_is_wanted_for_a_note_that_does_not_have_it_any_more() {
    let a = losing(&[("Cygne", &["a1", "a2"]), ("Hublot", &["a1"])]);
    let b = Device::joining(2);
    a.read_by(&b);
    assert_eq!((wanted(&b, 99).len(), count(&b, "sync_waits"), b.sync_wanted_count().unwrap()), (2, 3, 2));
    a.run(|d| run(d, "DELETE FROM memo_files WHERE name='a1' AND memo_id=(SELECT id FROM memos WHERE title='Cygne')", &[]));
    a.read_by(&b);
    // The other note still waits for it.
    assert_eq!((wanted(&b, 99).len(), count(&b, "sync_waits"), b.sync_wanted_count().unwrap()), (2, 2, 2));
    a.run(|d| run(d, "DELETE FROM memo_files", &[]));
    a.read_by(&b);
    assert_eq!((wanted(&b, 99).len(), count(&b, "sync_waits"), b.sync_wanted_count().unwrap()), (0, 0, 0));
}

#[test]
fn a_device_was_told_everything_until_something_is_written() {
    let (a, b) = pair();
    let told = |here: &Device, there: &Device| here.engine.is_told(there.id).unwrap();
    assert_eq!((told(&a, &b), told(&b, &a)), (true, true));
    assert!(!a.engine.is_told(device(9)).unwrap(), "one it never met");
    note(&a, "Plans", "Une ligne");
    capture(&a);
    assert!(!told(&a, &b));
    b.read(&a);
    // What came from there is told as well: until then, that one does not know that it is here.
    assert_eq!((told(&a, &b), told(&b, &a)), (true, false));
    a.read(&b);
    assert_eq!((told(&a, &b), told(&b, &a)), (true, true));
}

#[test]
fn the_images_of_a_note_are_asked_for_apart_from_its_other_files() {
    let a = Apart::new(|| {
        let d = Device::first(1);
        let n = note(&d, "Plans", "Une ligne");
        for (i, (name, mime)) in [("b.png", "image/png"), ("Relevé.pdf", "application/pdf"), ("a.jpg", "image/jpeg")].iter().enumerate() {
            let (file, sha) = attach(&d, n, name, name.as_bytes());
            run(&d, "UPDATE memo_files SET mime=?1, added_at=?2 WHERE id=?3", &[mime, &format!("2026-12-20T10:00:0{i}Z"), &file]);
            std::fs::remove_file(stored(&sha)).unwrap();
        }
        d
    });
    let b = Device::joining(2);
    a.read_by(&b);
    let n = notes(&b)[0];
    let asked = |uid: Option<&str>| {
        let files = b.sync_awaited_contents(n, uid).unwrap();
        files.into_iter().map(|f| (f.sha256, f.size)).collect::<Vec<_>>()
    };
    let named = |name: &str| (sha256(name.as_bytes()), name.len() as u64);
    assert_eq!(asked(None), [named("b.png"), named("a.jpg")]);
    let report = b.sync_awaited_files(n).unwrap().into_iter().find(|f| f.name == "Relevé.pdf").unwrap();
    assert_eq!(asked(Some(&report.uid)), [named("Relevé.pdf")]);
    assert_eq!((asked(Some("inconnu")), b.sync_awaited_contents(999, None).unwrap().len()), (vec![], 0));
}

#[test]
fn an_earlier_text_shows_the_file_that_came_since() {
    let a = Apart::new(|| Device::first(1));
    a.run(|d| {
        let n = note(d, "Plans", "Une ligne");
        let (plan, sha) = attach(d, n, "plan.png", PNG);
        write(d, n, &format!("![Le plan](steno:file/{plan})\n\n{}", "Une ligne de plus. ".repeat(20)));
        std::fs::remove_file(stored(&sha)).unwrap();
    });
    let b = Device::joining(2);
    a.read_by(&b);
    let n = notes(&b)[0];
    // A long passage goes: the text before is kept.
    write(&b, n, "Une ligne");
    let kept = b.memo_versions(n).unwrap()[0].id;
    assert!(b.memo_version(n, kept).unwrap().body.starts_with("![Le plan](steno:file/~"));

    b.engine.store_file(&sha256(PNG), PNG).unwrap();
    let plan = b.memo_files(n).unwrap()[0].id;
    let text = b.memo_version(n, kept).unwrap().body;
    assert!(text.starts_with(&format!("![Le plan](steno:file/{plan})\n\nUne ligne de plus.")), "{text}");
}

#[test]
fn a_content_the_device_lost_is_asked_of_another_one() {
    let a = Apart::new(|| Device::first(1));
    let sha = a.run(|d| {
        let n = note(d, "Plans", "Une ligne");
        attach(d, n, "plan.png", PNG).1
    });
    let c = Apart::new(|| Device::joining(3));
    let b = Device::joining(2);
    // The third one has it before the first one loses it.
    let content = PNG.to_vec();
    let named = sha.clone();
    let page = a.run(|d| d.engine.changes(device(3), None, 500).unwrap());
    let objects = {
        let wants = page.objects.iter().map(|h| crate::device_sync::wire::Want {
            k: h.k,
            u: h.u.clone(),
            all: true,
            p: h.f.keys().cloned().collect(),
        });
        let wants: Vec<_> = wants.collect();
        a.run(move |d| d.engine.values(&wants, 1 << 20).unwrap())
    };
    c.run(move |d| {
        d.engine.apply(&objects).unwrap();
        d.engine.finish().unwrap();
        assert_eq!(d.engine.wanted_files(10).unwrap().len(), 1);
        d.engine.store_file(&named, &content).unwrap();
        assert!(d.engine.wanted_files(10).unwrap().is_empty());
    });
    let lost = sha.clone();
    a.run(move |_| std::fs::remove_file(stored(&lost)).unwrap());
    a.read_by(&b);
    assert_eq!((titles(&b), attached(&b).len()), (vec!["Plans".to_string()], 0));
    let wanted = b.engine.wanted_files(10).unwrap();
    assert_eq!((wanted.len(), wanted[0].sha256.as_str(), wanted[0].size), (1, sha.as_str(), PNG.len() as u64));
    // Waiting for it is no change of this device's.
    let place = b.engine.changes(device(3), None, 10).unwrap().next;
    a.read_by(&b);
    assert_eq!(b.engine.changes(device(3), None, 10).unwrap().next, place);
    c.read_by(&b);
    assert_eq!(attached(&b), [format!("Plans plan.png {}", &sha[..8])]);
    assert!(b.engine.wanted_files(10).unwrap().is_empty());
}

#[test]
fn a_damaged_attachment_is_as_if_it_was_not_there() {
    let content = |i: usize| [PNG, &[b'0' + u8::try_from(i).unwrap()]].concat();
    let a = Apart::new(move || {
        let d = Device::first(1);
        let n = note(&d, "Plans", "Une ligne");
        for i in 0..3 {
            attach(&d, n, &format!("plan{i}.png"), &content(i));
        }
        std::fs::write(stored(&sha256(&content(1))), PNG).unwrap();
        d
    });
    let b = Device::joining(2);
    a.read_by(&b);
    // The others came, and this one is still wanted: another device may have it whole.
    let wanted = b.engine.wanted_files(10).unwrap();
    assert_eq!((attached(&b).len(), wanted.len(), wanted[0].sha256.clone()), (2, 1, sha256(&content(1))));
    // Sent by a device that did not look, it is refused, and counted as what could not be saved.
    let e = b.engine.store_file(&wanted[0].sha256, PNG).unwrap_err();
    assert_eq!(e.downcast_ref::<LeftOut>(), Some(&LeftOut(1)));
    assert!(!stored(&wanted[0].sha256).exists());
}

#[test]
fn neither_a_sound_nor_what_only_confidential_notes_hold_is_given() {
    let a = Device::first(1);
    let n = note(&a, "Plans", "Une ligne");
    let (_, plan) = attach(&a, n, "plan.png", PNG);
    let (_, sound) = attach(&a, n, "point.mp3", b"ID3 un son");
    // A sound under another name.
    let (_, hidden) = attach(&a, n, "releve.txt", b"OggS\0\x02 un autre son");
    let given = |sha: &str| a.engine.file(sha).unwrap().is_some();
    assert_eq!(
        [given(&plan), given(&sound), given(&hidden), given(&"0".repeat(64)), given("../khairan.db")],
        [true, false, false, false, false]
    );
    lock(&a, n, true);
    assert!(!given(&plan));
    let other = note(&a, "Autre", "Une ligne");
    attach(&a, other, "plan.png", PNG);
    assert!(given(&plan));

    // Nor is one taken in.
    let b = Device::joining(2);
    for content in [&b"ID3 un son"[..], b"OggS\0\x02 un autre son"] {
        assert!(b.engine.store_file(&sha256(content), content).is_err());
    }
    assert!(b.engine.store_file(&plan, b"autre chose").is_err());
}

#[test]
fn a_note_deleted_elsewhere_leaves_its_recording_in_the_trash() {
    let (a, b) = pair();
    let n = note(&a, "Entretien", "Une ligne");
    sync(&a, &b);
    let m = b.same(&a, Kind::Note, n);
    let (file, sha) = attach(&b, m, "entretien.m4a", b"\0\0\0\x20ftypM4A \0\0\0\0un son");
    ignore(b.set_memo_tags(m, &["cygne".to_string()]).unwrap());
    write(&b, m, &format!("Écouter [l'entretien](steno:file/{file})"));
    let other = note(&b, "Suite", &format!("Voir [l'entretien](steno:note/{m})"));
    sync(&a, &b);
    erase(&a, n);
    sync(&a, &b);
    assert_eq!((titles(&a), titles(&b)), (vec!["Suite".to_string()], vec!["Suite".to_string()]));
    // It is the only copy there is: what goes with it stays until the trash is emptied.
    let kept: i64 = column(&b, "SELECT id FROM memos WHERE title='Entretien' AND deleted_at IS NOT NULL")[0].parse().unwrap();
    assert_ne!(kept, m);
    let new = column(&b, "SELECT id FROM memo_files").remove(0);
    assert_eq!(text_of(&b, kept).1, format!("Écouter [l'entretien](steno:file/{new})"));
    assert_eq!(column(&b, "SELECT tag FROM memo_tags"), ["cygne"]);
    assert!(stored(&sha).exists());
    // The note it was linked from still names the one that is gone.
    assert_eq!(text_of(&b, other).1, format!("Voir [l'entretien](steno:note/{m})"));

    // Nobody hears of it, until the user takes it out of the trash.
    let seq = b.seq();
    sync(&a, &b);
    assert_eq!((b.seq(), count(&a, "memos")), (seq, 1));
    ignore(b.restore_memo(kept).unwrap());
    sync(&a, &b);
    assert_eq!((titles(&a), count(&a, "memo_files")), (vec!["Entretien".to_string(), "Suite".to_string()], 0));

    // A note with no recording goes as before.
    let plain = note(&a, "Plans", "Une ligne");
    sync(&a, &b);
    attach(&b, b.same(&a, Kind::Note, plain), "plan.png", PNG);
    sync(&a, &b);
    erase(&a, plain);
    sync(&a, &b);
    assert_eq!(column(&b, "SELECT count(*) FROM memos WHERE title='Plans'"), ["0"]);
}

#[test]
fn the_same_file_attached_on_two_computers_is_there_once() {
    let a = Apart::new(|| Device::first(1));
    a.run(|d| ignore(note(d, "Plans", "Une ligne")));
    let b = Device::joining(2);
    a.read_by(&b);
    let there = notes(&b)[0];
    attach(&b, there, "plan.png", PNG);
    a.run(|d| ignore(attach(d, notes(d)[0], "plan.png", PNG)));
    a.read_by(&b);
    assert_eq!(attached(&b).len(), 1);
    // The same content under two names: two attachments, one file.
    a.run(|d| ignore(attach(d, notes(d)[0], "copie.png", PNG)));
    a.read_by(&b);
    assert_eq!(attached(&b).len(), 2);
    a.run(|d| run(d, "DELETE FROM memo_files WHERE name='plan.png'", &[]));
    a.read_by(&b);
    assert_eq!(attached(&b).len(), 1);
    assert!(stored(&sha256(PNG)).exists());
}

#[test]
fn the_copy_of_a_note_two_computers_wrote_has_its_attachments() {
    let a = Apart::new(|| Device::first(1));
    a.run(|d| {
        let n = note(d, "Plans", "Au départ");
        ignore(attach(d, n, "plan.png", PNG));
    });
    let b = Device::joining(2);
    a.read_by(&b);
    write(&b, notes(&b)[0], "Du second");
    a.run(|d| {
        std::thread::sleep(std::time::Duration::from_millis(2));
        write(d, notes(d)[0], "Du premier");
    });
    a.read_by(&b);
    assert_eq!(titles(&b).len(), 2);
    let found = attached(&b);
    assert_eq!(found.len(), 2);
    assert!(found[0].starts_with("Plans (conflit") && found[1].starts_with("Plans plan.png"), "{found:?}");
}

#[test]
fn contents_that_wait_cost_nothing_at_each_exchange() {
    let b = Device::joining(2);
    let a = Apart::new(|| {
        let d = Device::first(1);
        let n = note(&d, "Plans", "Une ligne");
        attach(&d, n, "plan.png", PNG);
        std::fs::remove_file(stored(&sha256(PNG))).unwrap();
        d
    });
    a.read_by(&b);
    assert_eq!(pending(&b), 1);
    let writes = || b.with(|c| c.query_row("SELECT total_changes()", [], |r| r.get::<_, i64>(0))).unwrap();
    let at = writes();
    a.read_by(&b);
    assert_eq!(writes(), at);
    // Come by another way, it is attached at the next one.
    let own = note(&b, "Du second", "Une ligne");
    attach(&b, own, "plan.png", PNG);
    a.read_by(&b);
    assert_eq!((attached(&b).len(), pending(&b), count(&b, "sync_waits")), (2, 0, 0));
}
