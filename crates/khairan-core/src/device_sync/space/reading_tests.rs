//! Computers that only have the online space: what one writes reaches the others, whatever the drive does with the files.

use super::super::testing::*;
use super::super::{Space, disk, names};
use super::*;
use crate::db::Db;
use crate::db::device_sync::testing::{
    Device, column, count, erase, folder, ignore, lock, note, note_in, notes, project, run, sync, text_of, titles, write,
};
use crate::db::memos::MemoChange;
use crate::device_sync::identity::Group;
use crate::device_sync::space::record::Record;
use crate::device_sync::space::seal::Keys;
use std::fs;
use std::path::{Path, PathBuf};

/// How many notes were ever made on this computer, those that are gone included.
fn ever_made(one: &Computer) -> Vec<String> {
    column(one, "SELECT seq FROM sqlite_sequence WHERE name='memos'")
}

/// What makes a database refuse the notes that speak of screens.
const REFUSE: &str =
    "CREATE TRIGGER refused BEFORE UPDATE ON memo_bodies WHEN NEW.body LIKE '%écrans%' BEGIN SELECT RAISE(ABORT, 'refused'); END";

/// Puts `bytes` at `path`, whatever was there.
fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn what_each_computer_writes_reaches_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let all = computers(3, dir.path());
    let [a, b, c] = &all[..] else { panic!() };
    let p = project(a, "Cygne", "Le site du port");
    let f = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    let n = note_in(a, "Accueil", "Trois écrans", Some(p), Some(f));
    a.set_memo_tags(n, &["À relire".to_string()]).unwrap();
    let own = note(b, "Horaires", "Une ligne");
    settle(&all);
    agree(&all);
    for d in [b, c] {
        let there = d.memo(d.same(a, Kind::Note, n)).unwrap().unwrap();
        assert_eq!((there.project_id, there.folder_id), (Some(d.same(a, Kind::Project, p)), Some(d.same(a, Kind::Folder, f))));
        assert_eq!(folder(d, d.same(a, Kind::Folder, f)), ("Ateliers".to_string(), None));
    }

    // Changed elsewhere, by a computer that did not write it.
    let there = c.same(a, Kind::Note, n);
    write(c, there, "Quatre écrans");
    ignore(b.update_memo(b.same(a, Kind::Note, n), &MemoChange { title: Some("Accueil du port"), ..Default::default() }).unwrap());
    settle(&all);
    agree(&all);
    assert_eq!(text_of(a, n), ("Accueil du port".to_string(), "Quatre écrans".to_string()));

    // Deleted, thrown away, restored.
    erase(a, a.same(b, Kind::Note, own));
    c.trash_memo(there).unwrap();
    settle(&all);
    agree(&all);
    assert_eq!((b.find(Kind::Note, &a.uid(Kind::Note, n)).is_some(), titles(b).len()), (true, 0));
    assert!(b.memo(own).unwrap().is_none());
    a.restore_memo(n).unwrap();
    settle(&all);
    agree(&all);
    assert_eq!(titles(c), ["Accueil du port"]);
    assert!(all.iter().all(|one| one.is_all_read() && one.read() == 0));
}

/// Two computers that are never on together, nor with the one that wrote.
#[test]
fn a_computer_reads_what_was_written_while_it_was_off() {
    let dir = tempfile::tempdir().unwrap();
    let all = computers(3, dir.path());
    let [a, b, c] = &all[..] else { panic!() };
    for k in 0..12 {
        note(a, &format!("Note {k}"), "Une ligne");
        a.write();
    }
    b.pass();
    write(b, notes(b)[0], "Deux lignes");
    b.write();
    c.pass();
    agree(&all[1..]);
    assert_eq!((titles(c).len(), text_of(c, c.same(b, Kind::Note, notes(b)[0])).1.as_str()), (12, "Deux lignes"));
}

/// The files say what was there and what became of it: a computer that was off for long hears only of the end.
#[test]
fn what_was_deleted_meanwhile_is_not_made_to_go_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let all: Vec<Computer> = computers(2, dir.path()).into_iter().map(|one| one.limited(TINY)).collect();
    let [a, b] = &all[..] else { panic!() };
    for k in 0..30 {
        note(a, &format!("Note {k}"), &"Une ligne. ".repeat(20));
    }
    let (gone, hidden) = (note(a, "Effacée", "Une ligne"), note(a, "Cachée", "Une ligne"));
    a.write();
    let long = a.own_files().len();
    assert!(long > 8, "{long}");
    erase(a, gone);
    a.write();
    lock(a, hidden, true);
    a.write();
    assert!(a.own_files().len() > long);
    ignore(b.told());
    let mut told = Vec::new();
    b.space.read(&b.engine, &mut |p| told.push(p)).unwrap();
    assert_eq!((titles(b).len(), ever_made(b)), (30, vec!["30".to_string()]), "the deleted one and the locked one were never made");
    assert!(b.find(Kind::Note, &a.uid(Kind::Note, hidden)).is_none());
    // Each object once, and how many there are is known from the first file on.
    assert_eq!(told.first().unwrap().total, told.last().unwrap().total);
    assert!(told.windows(2).all(|two| two[0].done <= two[1].done) && told.last().unwrap().left() == 0, "{told:?}");
    settle(&all);
    agree(&all);
}

impl Progress {
    fn left(&self) -> u64 {
        self.total - self.done
    }
}

/// One that somebody changed without knowing comes back, whatever is read first.
#[test]
fn a_note_changed_elsewhere_outlives_its_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let mut all = computers(3, dir.path());
    let n = note(&all[0], "Reprise", "Une ligne");
    settle(&all);
    let c = all.pop().unwrap();
    let [a, b] = &all[..] else { panic!() };
    write(b, b.same(a, Kind::Note, n), "Du second");
    erase(a, n);
    a.write();
    b.write();
    c.pass();
    settle(&all);
    all.push(c);
    settle(&all);
    agree(&all);
    assert_eq!(text_of(&all[2], notes(&all[2])[0]), ("Reprise".to_string(), "Du second".to_string()));
}

#[test]
fn a_file_that_is_not_what_its_device_wrote_there_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    let first = fs::read(a.own_path(&a.own_files()[0])).unwrap();
    note(&a, "Accueil", &"Trois écrans. ".repeat(100));
    a.write();
    let last = a.own_files().pop().unwrap();
    let path = a.own_path(&last);
    let whole = fs::read(&path).unwrap();
    let same_group_id = Keys::of(&Group { id: group().id.clone(), key: [8; 32] }).unwrap();
    let place = names::place_of(a.id, &last);
    let record = records(dir.path()).remove(&place).unwrap();
    let opened = record.to_bytes().unwrap();
    let mut changed = whole.clone();
    *changed.last_mut().unwrap() ^= 1;
    let says = |record: Record| Keys::of(&group()).unwrap().seal_record(&place, &record.to_bytes().unwrap()).unwrap();
    let not_these: [(&str, Vec<u8>); 10] = [
        ("empty", Vec::new()),
        ("cut", whole[..whole.len() / 2].to_vec()),
        ("without its last byte", whole[..whole.len() - 1].to_vec()),
        ("changed", changed),
        ("under another key", same_group_id.seal_record(&place, &opened).unwrap()),
        ("another file, renamed", first),
        ("in clear", opened),
        ("another device's", says(Record { device: b.id, ..record.clone() })),
        ("of other numbers", says(Record { upto: record.upto + 1, ..record.clone() })),
        ("of another numbering", says(Record { epoch: "f".repeat(32), ..record.clone() })),
    ];
    for (what, bytes) in not_these {
        put(&path, &bytes);
        b.read();
        assert!(!b.is_all_read() && titles(&b).is_empty(), "{what}");
    }
    // In the folder of another device, one nobody heard of included.
    let moved = dir.path().join("Khairan/devices/0000abcd").join(&last);
    put(&moved, &whole);
    b.read();
    assert!(!b.is_all_read() && titles(&b).is_empty());
    fs::remove_dir_all(moved.parent().unwrap()).unwrap();
    // Whole at last, it is read at once.
    put(&path, &whole);
    b.read();
    assert!(b.is_all_read());
    assert_eq!(titles(&b), ["Accueil"]);
}

/// Some drives give a file its size and its date before what it says.
#[test]
fn a_file_that_did_not_open_and_looks_the_same_is_tried_again_after_a_while() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    let read_once = |title: &str, change_the_time: &dyn Fn()| {
        note(&a, title, "Trois écrans");
        a.write();
        let path = a.own_path(a.own_files().last().unwrap());
        let (whole, date) = (fs::read(&path).unwrap(), fs::metadata(&path).unwrap().modified().unwrap());
        let put = |bytes: &[u8]| {
            put(&path, bytes);
            fs::File::options().write(true).open(&path).unwrap().set_modified(date).unwrap();
        };
        let is_there = || titles(&b).contains(&title.to_string());
        put(&vec![0; whole.len()]);
        b.read();
        put(&whole);
        b.read();
        assert!(!is_there(), "nothing says that it changed");
        change_the_time();
        b.read();
        assert!(is_there(), "{title}");
    };
    read_once("Accueil", &|| wait_minutes(5));
    // The clock was ahead when it was tried.
    wait(1);
    read_once("Budget", &go_back);
}

/// To ask for it may be to have the drive bring it, each time.
#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_not_asked_for_at_each_look() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    note(&a, "Accueil", "Trois écrans");
    a.write();
    let path = a.own_path(a.own_files().last().unwrap());
    let allow = |mode| fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    b.read();
    allow(0o600);
    b.read();
    assert!(titles(&b).is_empty());
    wait_minutes(5);
    b.read();
    assert_eq!(titles(&b), ["Accueil"]);
}

/// The drive brings the files in any order: what can be read whole is, and the rest waits.
#[test]
fn a_file_that_is_missing_keeps_those_after_it_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    let (mut files, mut texts) = (Vec::new(), vec!["".to_string()]);
    let n = note(&a, "Accueil", "");
    // Each is much smaller than the one before: they are not joined.
    for (text, size) in [("Un", 8_000), ("Deux", 1_500), ("Trois", 100)] {
        let text = format!("{text} {}", text_of_size(size));
        write(&a, n, &text);
        a.write();
        files.push(a.own_path(a.own_files().last().unwrap()));
        texts.push(text);
    }
    assert_eq!(a.own_files().len(), files.len(), "{:?}", a.own_files());
    let aside = dir.path().join("aside");
    fs::rename(&files[1], &aside).unwrap();
    b.read();
    assert_eq!(text_of(&b, notes(&b)[0]).1, texts[1]);
    assert!(!b.is_all_read());
    fs::rename(&aside, &files[1]).unwrap();
    b.read();
    assert_eq!(text_of(&b, notes(&b)[0]).1, texts[3]);
    assert!(b.is_all_read());
}

/// A deletion is believed when it comes, but what another device wrote in the note meanwhile brings it back.
#[test]
fn what_is_late_changes_nothing_in_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let all = computers(3, dir.path());
    let [a, b, c] = &all[..] else { panic!() };
    let gone = note(a, "Effacée", "Une ligne");
    let kept = note(a, "Reprise", "Une ligne");
    settle(&all);
    write(c, c.same(a, Kind::Note, kept), "Reprise ailleurs");
    c.write();
    erase(a, gone);
    erase(a, kept);
    a.write();
    // The change of the third one is late.
    let late = c.own_path(c.own_files().last().unwrap());
    let whole = fs::read(&late).unwrap();
    put(&late, &whole[..40]);
    b.read();
    assert!(!b.is_all_read());
    put(&late, &whole);
    b.read();
    assert!(b.is_all_read());
    settle(&all);
    agree(&all);
    for d in &all {
        assert_eq!((titles(d), text_of(d, notes(d)[0]).1.as_str()), (vec!["Reprise".to_string()], "Reprise ailleurs"));
    }
}

/// The device writes its files again, larger ones in the place of small ones, while another one reads them.
#[test]
fn a_file_replaced_while_it_was_to_be_read_is_read_in_the_other() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    let a = a.limited(TINY);
    for k in 0..20 {
        note(&a, &format!("Note {k}"), "Une ligne");
    }
    a.write();
    let old: Vec<String> = a.own_files();
    assert!(old.len() > 5, "{old:?}");
    let mut is_first = true;
    b.space
        .read(&b.engine, &mut |p| {
            if p.done > 0 && std::mem::take(&mut is_first) {
                a.space.visit(&a.engine).unwrap().write_after(0, Vec::new()).unwrap();
                a.write();
                assert!(a.own_files().iter().all(|new| !old.contains(new)));
            }
        })
        .unwrap();
    assert!(!is_first && b.is_all_read());
    assert_eq!((titles(&b).len(), ever_made(&b)), (20, vec!["20".to_string()]));
}

/// What this database refuses is said, and is not tried again at once: the files are the same.
#[test]
fn what_cannot_be_saved_is_said_until_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    note(&a, "Refusée", "Trois écrans");
    note(&a, "Gardée", "Une ligne");
    a.write();
    run(&b, REFUSE, &[]);
    let mut reads = 0;
    for _ in 0..3 {
        assert_eq!(left_out(b.space.read(&b.engine, &mut |p| reads += u32::from(p.done == p.total))), 1);
    }
    assert_eq!((titles(&b), reads, b.is_all_read()), (vec!["Gardée".to_string()], 1, false));
    // The daily work goes on, and so does what this one writes.
    b.check();
    note(&b, "Du second", "Une ligne");
    assert!(b.write());
    // Another file of theirs: all is tried again.
    run(&b, "DROP TRIGGER refused", &[]);
    assert_eq!(left_out(b.space.read(&b.engine, &mut |_| {})), 1);
    note(&a, "Troisième", "Une ligne");
    a.write();
    b.read();
    assert!(b.is_all_read());
    assert_eq!(titles(&b), ["Du second", "Gardée", "Refusée", "Troisième"]);
}

#[test]
fn a_device_taken_out_is_not_read_and_one_nobody_spoke_of_is() {
    let dir = tempfile::tempdir().unwrap();
    let all = computers(2, dir.path());
    let [a, b] = &all[..] else { panic!() };
    // Let in by the second one, that does not say so yet.
    let c = Computer::joining(Db::open_in_memory().unwrap(), 3, dir.path(), (2, b.last_file()));
    note(&c, "Du troisième", "Une ligne");
    c.pass();
    a.read();
    assert_eq!(titles(a), ["Du troisième"]);
    assert_eq!(a.sync_devices().unwrap().len(), 3);

    a.sync_remove_device(c.id).unwrap();
    note(&c, "Encore une", "Une ligne");
    c.write();
    a.read();
    assert_eq!(titles(a), ["Du troisième"], "what it had said before stays");
    assert!(a.is_all_read());
    // The others learn it from the first one, the one that is out too.
    a.write();
    b.read();
    c.read();
    let is_out = |d: &Computer| d.sync_devices().unwrap().into_iter().find(|one| one.id == c.id).unwrap().removed;
    assert!(is_out(b) && is_out(&c));
    note(&c, "Une dernière", "Une ligne");
    c.write();
    b.read();
    assert!(!titles(b).contains(&"Une dernière".to_string()));
}

/// The page says when each device was last heard of: when it wrote what was read.
#[test]
fn a_device_was_heard_of_when_it_wrote() {
    let dir = tempfile::tempdir().unwrap();
    be_late();
    let (a, b) = pair(dir.path());
    let heard = || {
        let row = b.sync_devices().unwrap().into_iter().find(|d| d.id == a.id).unwrap();
        (row.via.unwrap(), khairan_protocol::parse_rfc3339(&row.last_at.unwrap()).unwrap().timestamp().as_second())
    };
    assert_eq!(heard(), ("space".to_string(), i64::try_from(a.last_file()).unwrap()));
    // Met directly since: that is what is said, whatever is read later of what was written before.
    note(&a, "Accueil", "Trois écrans");
    a.write();
    b.sync_exchanged(a.id, Ok("wifi")).unwrap();
    let met = heard();
    b.read();
    assert_eq!(titles(&b), ["Accueil"]);
    assert_eq!((heard(), met.0.as_str()), (met.clone(), "wifi"));
}

/// Two computers linked directly turn the space on: neither reads there what it knows.
#[test]
fn what_was_read_directly_is_not_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (Device::first(1), Device::joining(2));
    for k in 0..5 {
        note(&a, &format!("Note {k}"), "Une ligne");
    }
    sync(&a, &b);
    let (a, b) = (Computer::on(a, dir.path()), Computer::on(b, dir.path()));
    assert!(a.write() && b.write());
    assert_eq!((a.read(), b.read()), (0, 0));
    assert!(a.is_all_read() && b.is_all_read());
    // By either way, then by the other.
    let n = notes(&a)[0];
    for round in 0..3 {
        write(&a, n, &format!("Au tour {round}"));
        a.write();
        b.read();
        write(&b, b.same(&a, Kind::Note, n), &format!("Au tour {round}, puis"));
        a.device.read(&b);
        assert_eq!(text_of(&a, n).1, format!("Au tour {round}, puis"));
    }
    settle(&[a, b]);
}

/// The database is put back to a copy: what it lost is in the files it had written, and what it writes from then on is
/// read by the others.
#[test]
fn a_computer_put_back_to_an_older_copy_finds_what_it_had_written() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, b) = pair(dir.path());
    note(&a, "Avant la copie", "Une ligne");
    a.write();
    let copy = dir.path().join("copy.db");
    a.backup_to(&copy).unwrap();
    // Nobody read what comes after it.
    let n = note(&a, "Après la copie", "Une ligne");
    a.write();
    write(&a, n, "Deux lignes");
    a.write();
    let own = a.own_files();
    a.device = Device::on(Db::open(&copy).unwrap());
    a.restart();
    assert_eq!(titles(&a), ["Avant la copie"]);
    note(&a, "Sur la copie", "Une ligne");
    a.pass();
    assert_eq!(titles(&a), ["Après la copie", "Avant la copie", "Sur la copie"]);
    assert!(a.own_files().iter().all(|file| !own.contains(file)), "what was written before is said again");
    b.read();
    assert_eq!(titles(&b), titles(&a));
    settle(&[a, b]);
}

/// The same, when only its own files tell that it is one: a disk was restored, and the system gives the file the same
/// name and the same date.
#[test]
fn an_older_copy_nothing_else_betrays_is_known_by_its_files() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, b) = pair(dir.path());
    let copy = dir.path().join("copy.db");
    a.backup_to(&copy).unwrap();
    note(&a, "Après la copie", "Une ligne");
    a.write();
    b.read();
    let epoch = a.sync_place().unwrap().epoch;
    unmark(&copy);
    a.device = Device::on(Db::open(&copy).unwrap());
    a.restart();
    assert_eq!(a.sync_place().unwrap().epoch, epoch);
    let n = note(&a, "Sur la copie", "Une ligne");
    a.pass();
    assert_ne!(a.sync_place().unwrap().epoch, epoch);
    assert_eq!(titles(&a), ["Après la copie", "Sur la copie"]);
    b.pass();
    assert_eq!(titles(&b), titles(&a));
    assert_eq!(text_of(&b, b.same(&a, Kind::Note, n)).1, "Une ligne");
    // Once: it goes on from there.
    let epoch = a.sync_place().unwrap().epoch;
    a.restart();
    settle(&[a, b]);
    ignore(epoch);
}

/// The drive brings them back one by one, the app running: nobody else is at work under its name, and nothing is told
/// again each time.
#[test]
fn what_it_had_written_may_come_after_it_started_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, b) = pair(dir.path());
    let copy = dir.path().join("copy.db");
    a.backup_to(&copy).unwrap();
    let before = a.own_files();
    for i in 0..3 {
        note(&a, &format!("Après la copie {i}"), &text_of_size(4_000 >> (2 * i)));
        a.write();
    }
    let late: Vec<PathBuf> = a.own_files().iter().filter(|name| !before.contains(name)).map(|name| a.own_path(name)).collect();
    assert_eq!(late.len(), 3);
    let aside = |path: &Path| dir.path().join(path.file_name().unwrap());
    late.iter().for_each(|path| fs::rename(path, aside(path)).unwrap());
    wait(1);
    a.device = Device::on(Db::open(&copy).unwrap());
    a.restart();
    a.read();
    let epoch = a.sync_place().unwrap().epoch;
    // In any order: none needs another.
    for (n, at) in [0, 2, 1].into_iter().enumerate() {
        fs::rename(aside(&late[at]), &late[at]).unwrap();
        a.read();
        assert_eq!(titles(&a).len(), n + 1);
    }
    a.pass();
    assert_eq!(a.sync_place().unwrap().epoch, epoch);
    assert!(late.iter().all(|path| !path.exists()), "what they said is said again");
    b.read();
    assert_eq!(titles(&b), titles(&a));
}

/// A whole disk was restored, and the app wrote before the drive brought back what it had written since: some numbers were
/// given twice. Whoever read them the first time hears of the others too, and nothing that only those files say is lost.
#[test]
fn numbers_given_twice_by_an_older_copy_are_given_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, b) = pair(dir.path());
    // Large enough to stay: the copy finds there all it knows of.
    note(&a, "Avant", &text_of_size(40_000));
    a.write();
    let copy = dir.path().join("copy.db");
    a.backup_to(&copy).unwrap();
    unmark(&copy);
    let before = a.own_files();
    note(&a, "Lue par l'autre", "Une ligne");
    a.write();
    b.read();
    note(&a, "Lue par personne", &text_of_size(4_000));
    a.write();
    let own = a.own_files();
    let (kept, late): (Vec<&String>, Vec<&String>) = own.iter().partition(|name| before.contains(name));
    assert_eq!(kept.len(), before.len());
    let late: Vec<PathBuf> = late.into_iter().map(|name| a.own_path(name)).collect();
    let aside = |path: &Path| dir.path().join(path.file_name().unwrap());
    late.iter().for_each(|path| fs::rename(path, aside(path)).unwrap());
    wait(1);
    a.device = Device::on(Db::open(&copy).unwrap());
    a.restart();
    let n = note(&a, "Sur la copie", "Une ligne");
    a.pass();
    b.read();
    assert_eq!(titles(&b), ["Avant", "Lue par l'autre"], "its number is one that was read");
    late.iter().for_each(|path| fs::rename(aside(path), path).unwrap());
    a.pass();
    b.pass();
    a.pass();
    assert_eq!(titles(&a), ["Avant", "Lue par l'autre", "Lue par personne", "Sur la copie"]);
    assert_eq!(titles(&b), titles(&a));
    assert_eq!(text_of(&b, b.same(&a, Kind::Note, n)).1, "Une ligne");
}

/// The same, once what it had written is gone for good, the folder having been emptied: the files the copy knows of are not
/// there either.
#[test]
fn an_older_copy_whose_files_are_gone_tells_all_it_has_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, b) = pair(dir.path());
    let copy = dir.path().join("copy.db");
    a.backup_to(&copy).unwrap();
    unmark(&copy);
    note(&a, "Lue par l'autre", "Une ligne");
    a.write();
    b.read();
    a.own_files().iter().for_each(|name| fs::remove_file(a.own_path(name)).unwrap());
    a.device = Device::on(Db::open(&copy).unwrap());
    a.restart();
    // Under a number that was read.
    note(&a, "Sur la copie", "Une ligne");
    a.write();
    b.read();
    assert_eq!(titles(&b), ["Lue par l'autre", "Sur la copie"]);
    settle(&[a, b]);
}

/// Of one thing, the last of its files says all there is to say: the user does not see it go through what the others say.
#[test]
fn what_it_had_written_comes_back_as_it_was_last() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = pair(dir.path());
    let n = note(&a, "Accueil", "Une ligne");
    a.write();
    let copy = dir.path().join("copy.db");
    a.backup_to(&copy).unwrap();
    // A file that stays: the next one is much smaller.
    note(&a, "Un long texte", &text_of_size(40_000));
    for text in ["Deux lignes", "Trois lignes"] {
        write(&a, n, text);
        a.write();
    }
    a.device = Device::on(Db::open(&copy).unwrap());
    a.restart();
    a.read();
    assert_eq!((titles(&a).len(), text_of(&a, n).1.as_str()), (2, "Trois lignes"));
    assert_eq!(a.told().iter().filter(|done| done.notes.contains(&n)).count(), 1);
}

/// Nothing goes from an older copy without the user's word, not even what they had deleted there since, whenever the drive
/// brings back the file that says so.
#[test]
fn what_it_had_deleted_since_the_copy_is_asked_about() {
    for late in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (mut a, b) = pair(dir.path());
        let [erased, thrown_away] = ["Supprimée", "Jetée"].map(|title| note(&a, title, "Une ligne"));
        note(&a, "Gardée", "Une ligne");
        a.write();
        let (copy, before) = (dir.path().join("copy.db"), a.own_files());
        a.backup_to(&copy).unwrap();
        erase(&a, erased);
        ignore(a.trash_memo(thrown_away).unwrap());
        a.write();
        let since: Vec<PathBuf> = a.own_files().iter().filter(|name| !before.contains(name)).map(|name| a.own_path(name)).collect();
        let aside = |path: &Path| dir.path().join(path.file_name().unwrap());
        wait(1);
        a.device = Device::on(Db::open(&copy).unwrap());
        a.restart();
        let mut left = vec!["Gardée"];
        if late {
            since.iter().for_each(|path| fs::rename(path, aside(path)).unwrap());
            // Meanwhile, another device is read to the end.
            note(&b, "Écrite ailleurs", "Une ligne");
            b.write();
            a.read();
            left.push("Écrite ailleurs");
            since.iter().for_each(|path| fs::rename(aside(path), path).unwrap());
        }
        a.read();
        assert_eq!(a.sync_held().unwrap().map(|held| held.notes), Some(2), "late: {late}");
        assert_eq!(titles(&a).len(), left.len() + 2, "late: {late}");
        a.sync_answer(true, "fr", &mut |_| {}).unwrap();
        assert_eq!((titles(&a), a.sync_held().unwrap()), (left.into_iter().map(String::from).collect(), None), "late: {late}");
    }
}

/// What only its own files say, and that its database refuses at first.
#[test]
fn what_it_had_written_and_cannot_be_saved_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = pair(dir.path());
    let copy = dir.path().join("copy.db");
    a.backup_to(&copy).unwrap();
    note(&a, "Après la copie", "Trois écrans");
    a.write();
    a.device = Device::on(Db::open(&copy).unwrap());
    a.restart();
    run(&a, REFUSE, &[]);
    assert_eq!(left_out(a.space.read(&a.engine, &mut |_| {})), 1);
    run(&a, "DROP TRIGGER refused", &[]);
    wait_minutes(5);
    a.pass();
    assert_eq!(text_of(&a, notes(&a)[0]), ("Après la copie".to_string(), "Trois écrans".to_string()));
}

/// The drive never brings one of them whole: it is waited for, a month at most.
#[test]
fn a_file_it_had_written_that_does_not_open_is_kept_a_month() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = pair(dir.path());
    let copy = dir.path().join("copy.db");
    a.backup_to(&copy).unwrap();
    note(&a, "Après la copie", &text_of_size(4_000));
    a.write();
    let first = a.own_files().pop().unwrap();
    note(&a, "Ensuite", "Une ligne");
    a.write();
    put(&a.own_path(&first), b"cut");
    a.device = Device::on(Db::open(&copy).unwrap());
    a.restart();
    a.pass();
    assert_eq!(titles(&a), ["Ensuite"]);
    assert_eq!(a.own_files().iter().filter(|name| **name == first).count(), 1);
    assert!(!a.is_all_read());
    wait(24 * 29);
    a.pass();
    assert!(a.own_files().contains(&first));
    wait(24 * 2);
    a.pass();
    assert!(!a.own_files().contains(&first) && a.is_all_read());
}

/// The name of a file says when it was written: a device that is far ahead of the others is read like any other.
#[test]
fn a_device_whose_clock_is_ahead_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    wait(24 * 365);
    note(&a, "Accueil", "Trois écrans");
    a.write();
    let ahead = a.last_file();
    b.read();
    assert_eq!(titles(&b), ["Accueil"]);
    go_back();
    note(&a, "Ensuite", "Une ligne");
    a.write();
    assert_eq!(a.last_file(), ahead + 1);
    b.read();
    assert_eq!(titles(&b).len(), 2);
    let row = b.sync_devices().unwrap().into_iter().find(|d| d.id == a.id).unwrap();
    assert!(khairan_protocol::parse_rfc3339(&row.last_at.unwrap()).unwrap().timestamp() <= jiff::Timestamp::now());
}

/// A client that does not keep the files on this computer names them otherwise: they are there, and cannot be read.
#[test]
fn a_file_the_drive_keeps_elsewhere_is_waited_for() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    note(&a, "Accueil", "Trois écrans");
    a.write();
    let path = a.own_path(a.own_files().last().unwrap());
    let elsewhere = path.with_extension("kdat.nextcloud");
    fs::rename(&path, &elsewhere).unwrap();
    b.read();
    assert!(!b.is_all_read() && titles(&b).is_empty());
    assert!(!a.write(), "the one that wrote it does not write it again");
    fs::rename(&elsewhere, &path).unwrap();
    b.read();
    assert!(b.is_all_read());
    assert_eq!(count(&b, "memos"), 1);
    assert!(disk::is_there(&path));
    ignore(Space::open(dir.path(), &group()).unwrap());
}
