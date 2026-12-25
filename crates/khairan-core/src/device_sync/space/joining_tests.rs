//! A computer that joins the group by the space alone: with the right code, a wrong one, one that served, and what
//! its first reading waits for.

use super::super::testing::*;
use super::*;
use crate::db::Db;
use crate::db::device_sync::NewSync;
use crate::db::device_sync::testing::{Device, column, erase, folder, lock, note, note_in, notes, project, sync, text_of, titles, write};
use crate::device_sync::identity::encode;
use crate::device_sync::state::Kind;
use std::cell::Cell;
use std::fs;

const SECRET: [u8; 16] = [3; 16];

/// What the computer called `name` says of itself.
fn hello(name: &str) -> Newcomer {
    Newcomer { key: [5; 32], name: name.into(), kind: "computer".into(), port: None, addresses: Vec::new() }
}

fn empty() -> Db {
    Db::open_in_memory().unwrap()
}

/// A computer whose key is in an identity of its own, in the group of the tests.
fn identity() -> Identity {
    let data = tempfile::tempdir().unwrap();
    let mut identity = Identity::create_on(data.path(), None).unwrap();
    identity.set_group(Some(group())).unwrap();
    identity
}

/// The start of the hash of its key, that the code says.
fn start_of(identity: &Identity) -> [u8; 16] {
    Sha256::digest(identity.public_key())[..16].try_into().unwrap()
}

/// The computer that shows the code, with its key.
fn host(dir: &Path) -> (Computer, Identity) {
    let (db, identity) = (empty(), identity());
    let key = encode(&identity.public_key());
    db.start_device_sync(NewSync {
        group: &group().id,
        device: identity.id(),
        key: &key,
        name: "Bureau",
        joining: false,
        host: None,
        host_file: None,
    })
    .unwrap();
    (Computer::on(Device::on(db), dir), identity)
}

/// `host` looks once for a computer that has its code. Whether there was one, and what it said.
fn answer(host: &(Computer, Identity)) -> (bool, Option<Newcomer>) {
    let (computer, identity) = host;
    let mut said = None;
    let mut welcome = |n: &Newcomer| {
        said = Some(n.clone());
        Ok(())
    };
    let answered = computer.space.answer(&computer.engine, identity, "Bureau", &SECRET, &mut welcome).unwrap();
    (answered, said)
}

/// Joins with the code of `host`, that looks three times.
fn join_with(host: &(Computer, Identity), dir: &Path, name: &str) -> Result<Joined> {
    let looks = Cell::new(0);
    let wait = || {
        looks.set(looks.get() + 1);
        answer(host);
        looks.get() < 3
    };
    join(dir, &SECRET, &start_of(&host.1), &hello(name), &wait)
}

/// Why it could not join.
fn why(joined: Result<Joined>) -> SpaceError {
    SpaceError::of(&joined.unwrap_err()).unwrap()
}

fn join_files(dir: &Path) -> Vec<String> {
    files(dir).into_iter().filter(|place| place.starts_with("join/")).collect()
}

/// The computer number `n`, whose database is `db`, has joined the group by `joined`.
fn joined_by(db: Db, n: u32, dir: &Path, joined: &Joined) -> Computer {
    Computer::joined(db, n, dir, &joined.key, joined.file)
}

#[test]
fn a_computer_joins_with_the_code_another_one_shows() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    note(&host.0, "Accueil", "Trois écrans");

    let asked = Cell::new(false);
    let wait = || {
        // One look sees nothing, as when the drive has not brought the file yet.
        if asked.replace(true) {
            assert_eq!(join_files(dir.path()).len(), 1);
            assert_eq!(answer(&host), (true, Some(hello("Portable"))));
        }
        true
    };
    let joined = join(dir.path(), &SECRET, &start_of(&host.1), &hello("Portable"), &wait).unwrap();
    assert_eq!((joined.group.id.as_str(), joined.group.key, joined.name.as_str()), (group().id.as_str(), group().key, "Bureau"));
    assert_eq!((joined.key, join_files(dir.path())), (host.1.public_key(), Vec::<String>::new()));
    // What it is to read holds what the host had written then, though it was written nowhere.
    assert_eq!(joined.file, host.0.last_file());
    assert!(joined.file > 0);

    let db = empty();
    note(&db, "Apportée", "Une ligne");
    let new = joined_by(db, 2, dir.path(), &joined);
    new.pass();
    assert!(!new.space_state().unwrap().is_joining);
    host.0.read();
    assert_eq!((titles(&host.0), titles(&new)), (titles(&new), vec!["Accueil".to_string(), "Apportée".to_string()]));
}

#[test]
fn a_wrong_code_is_answered_by_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    let looks = Cell::new(0);
    let wait = || {
        looks.set(looks.get() + 1);
        assert_eq!(answer(&host), (false, None));
        looks.get() < 3
    };
    let e = join(dir.path(), &[4; 16], &start_of(&host.1), &hello("Portable"), &wait);
    assert_eq!((why(e), looks.get()), (SpaceError::NoAnswer, 3));
    assert_eq!(join_files(dir.path()), Vec::<String>::new());
}

#[test]
fn a_code_serves_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    join_with(&host, dir.path(), "Portable").unwrap();
    // The host remembers it while it runs, whatever the files say.
    assert_eq!(why(join_with(&host, dir.path(), "Un autre")), SpaceError::NoAnswer);

    // A newcomer killed before it read the answer asks again with the same code: that key is lost.
    let meeting = Meeting::of(&SECRET);
    host.0.restart();
    ask(&meeting, &host.0.space.root, OneTime::new().unwrap().public);
    assert!(answer(&host).0);
    host.0.restart();
    assert!(!answer(&host).0, "nor again once the app was started again");
    assert_eq!(why(join_with(&host, dir.path(), "Portable")), SpaceError::CodeUsed);
    // The answer is the one of the computer that was let in, which may not have read it yet.
    assert_eq!(join_files(dir.path()).len(), 2);
    // The code is over: nothing is left of it.
    host.0.space.forget_code(&SECRET);
    assert_eq!(join_files(dir.path()), Vec::<String>::new());
}

/// Writes what a computer that joins says, with the one-time key `key`.
fn ask(meeting: &Meeting, root: &Path, key: [u8; KEY_LEN]) {
    ask_as(meeting, root, &serde_json::to_vec(&Request { newcomer: hello("Tablette"), key }).unwrap());
}

/// Writes `request` as what a computer that joins says.
fn ask_as(meeting: &Meeting, root: &Path, request: &[u8]) {
    let sealed = meeting.request_key().unwrap().seal("", &meeting.request, request).unwrap();
    disk::remove(&disk::within(root, &meeting.request));
    disk::put(root, &meeting.request, &sealed).unwrap();
}

/// Two computers have the same code: one is answered, and the other opens nothing.
#[test]
fn of_two_computers_with_one_code_one_joins() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    let meeting = Meeting::of(&SECRET);
    let first = Cell::new(true);
    let wait = || {
        if first.replace(false) {
            // Another one takes its place before the host looks.
            ask(&meeting, &host.0.space.root, OneTime::new().unwrap().public);
            assert_eq!(answer(&host), (true, Some(hello("Tablette"))));
        }
        true
    };
    let e = join(dir.path(), &SECRET, &start_of(&host.1), &hello("Portable"), &wait);
    assert_eq!(why(e), SpaceError::CodeUsed);
}

/// The provider kept a copy of the two files, and somebody reads the code later.
#[test]
fn the_code_and_the_files_open_nothing_afterwards() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    let meeting = Meeting::of(&SECRET);
    let (kept, asked) = (Cell::new(Vec::new()), Cell::new(false));
    let wait = || {
        if asked.replace(true) {
            answer(&host);
            kept.set(bytes(dir.path(), &meeting.answer));
        }
        true
    };
    join(dir.path(), &SECRET, &start_of(&host.1), &hello("Portable"), &wait).unwrap();
    let plain = meeting.answer_key().unwrap().open("", &meeting.answer, &kept.take()).unwrap();
    let (public, inner) = plain.split_at(KEY_LEN);
    assert!(!String::from_utf8_lossy(inner).contains("group"));
    assert_eq!(meeting.answer_key().unwrap().open("", &meeting.answer, inner), None);
    // Nor with a one-time key made since.
    let shared = meeting.shared_key(OneTime::new().unwrap(), public, public, public).unwrap().unwrap();
    assert_eq!(shared.open("", &meeting.answer, inner), None);
}

#[test]
fn what_answers_is_the_computer_that_shows_the_code_and_of_the_space() {
    let dir = tempfile::tempdir().unwrap();
    let real = host(dir.path());
    // Another computer of the group knows the code too.
    let looks = Cell::new(0);
    let wait = || {
        answer(&real);
        looks.set(looks.get() + 1);
        looks.get() < 3
    };
    let e = join(dir.path(), &SECRET, &start_of(&identity()), &hello("Portable"), &wait);
    assert_eq!(why(e), SpaceError::Impostor);

    // One that changed group since does not give it away.
    let mut changed = identity();
    changed.set_group(Some(Group { id: "0".repeat(32), key: [1; 32] })).unwrap();
    let mut other = host(dir.path());
    other.1 = changed;
    other.0.restart();
    ask(&Meeting::of(&SECRET), &other.0.space.root, [9; 32]);
    let refused = other.0.space.answer(&other.0.engine, &other.1, "Bureau", &SECRET, &mut |_| Ok(())).unwrap_err();
    assert_eq!(SpaceError::of(&refused), Some(SpaceError::OtherGroup));
    assert_eq!(join_files(dir.path()).len(), 1, "nothing was answered");
}

/// The newcomer is not wanted: nothing is answered, and the code can still serve.
#[test]
fn a_newcomer_that_is_not_let_in_reads_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    ask(&Meeting::of(&SECRET), &host.0.space.root, OneTime::new().unwrap().public);
    let mut no = |_: &Newcomer| Err(std::io::Error::other("no room").into());
    host.0.space.answer(&host.0.engine, &host.1, "Bureau", &SECRET, &mut no).unwrap_err();
    assert_eq!(join_files(dir.path()).len(), 1);
    join_with(&host, dir.path(), "Portable").unwrap();
}

/// What a computer says of itself is checked, as over a connection; what a later version adds is left aside.
#[test]
fn a_newcomer_is_known_by_what_the_group_can_be_told() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    let key = encode(&[9; 32]);
    let addresses = serde_json::json!([
        {"kind": "wifi", "value": "192.168.1.50"}, {"kind": "wifi", "value": "not an address"}, {"kind": "satellite", "value": "1"},
    ]);
    let newcomer = serde_json::json!({
        "key": key, "name": format!(" PC\nde  Camille{}", "é".repeat(5_000)), "type": "computer", "port": 0, "addresses": addresses, "new": 1,
    });
    let request = serde_json::json!({"newcomer": newcomer, "key": encode(&OneTime::new().unwrap().public), "new": 1});
    ask_as(&Meeting::of(&SECRET), &host.0.space.root, &serde_json::to_vec(&request).unwrap());
    let said = answer(&host).1.unwrap();
    assert_eq!((said.key, said.kind.as_str(), said.port, said.addresses.len()), ([9; 32], "computer", None, 1));
    assert!(said.name.starts_with("PC de Camille") && said.name.chars().count() == 60, "{}", said.name);
}

/// What each of two folders has of a code is in the other one too, as when a drive brings it.
fn carry_join_files(one: &Path, other: &Path) {
    for (from, to) in [(one, other), (other, one)] {
        for place in join_files(from) {
            let path = disk::within(&to.join("Khairan"), &place);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes(from, &place)).unwrap();
        }
    }
}

/// The spaces of two groups met in one folder: what the newcomer would read there is not what the computer that
/// answered wrote.
#[test]
fn a_computer_does_not_join_a_group_whose_space_is_another_one() {
    let (dir, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host(elsewhere.path());
    Space::open(dir.path(), &Group { id: "0".repeat(32), key: [1; 32] }).unwrap();
    let looks = Cell::new(0);
    let wait = || {
        carry_join_files(dir.path(), elsewhere.path());
        answer(&host);
        carry_join_files(dir.path(), elsewhere.path());
        looks.set(looks.get() + 1);
        looks.get() < 5
    };
    assert_eq!(why(join(dir.path(), &SECRET, &start_of(&host.1), &hello("Portable"), &wait)), SpaceError::OtherGroup);
}

#[test]
fn the_space_itself_may_come_after_the_code() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let host = host(elsewhere.path());
    let looks = Cell::new(0);
    let wait = || {
        looks.set(looks.get() + 1);
        match looks.get() {
            // The folder is there first, then what says whose it is.
            1 => fs::create_dir_all(dir.path().join("Khairan/devices")).unwrap(),
            2 => fs::write(dir.path().join("Khairan/khairan-sync.json"), b"").unwrap(),
            3 => fs::write(dir.path().join("Khairan/khairan-sync.json"), bytes(elsewhere.path(), "khairan-sync.json")).unwrap(),
            _ => {}
        }
        carry_join_files(dir.path(), elsewhere.path());
        answer(&host);
        looks.get() < 10
    };
    let joined = join(dir.path(), &SECRET, &start_of(&host.1), &hello("Portable"), &wait).unwrap();
    assert_eq!((joined.group.key, looks.get()), (group().key, 5));
    // One whose folder is gone does not wait for it.
    fs::remove_dir_all(dir.path().join("Khairan")).unwrap();
    let missing = join(&dir.path().join("Khairan"), &SECRET, &start_of(&host.1), &hello("Portable"), &|| true);
    assert_eq!(why(missing), SpaceError::Missing);
}

/// What was left by a computer that never came back goes the next day.
#[test]
fn what_a_newcomer_left_goes_the_next_day() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    host.0.write();
    ask(&Meeting::of(&SECRET), &host.0.space.root, [9; 32]);
    host.0.check();
    assert_eq!(join_files(dir.path()).len(), 1);
    wait(25);
    host.0.check();
    assert_eq!(join_files(dir.path()), Vec::<String>::new());
}

/// Two computers of the group each wrote a part of a project and of its folders: one that joins has the same
/// ones, that it knows by their name.
#[test]
fn projects_and_folders_called_the_same_are_one_whoever_wrote_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut all = computers(2, dir.path());
    let [a, b] = &all[..] else { panic!() };
    let p = project(a, "Refonte", "");
    let ateliers = a.create_memo_folder("Ateliers", None, Some(p)).unwrap();
    settle(&all);
    // Named, and put, by the second one.
    let there = b.same(a, Kind::Project, p);
    b.update_project(there, "Refonte du site", Some("Le site du port"), None, None).unwrap();
    let theirs = b.create_memo_folder("Mars", Some(b.same(a, Kind::Folder, ateliers)), Some(there)).unwrap();
    note_in(b, "Atelier 1", "Une ligne", Some(there), Some(theirs));
    settle(&all);

    let db = empty();
    let own = project(&db, "refonte  du site", "");
    let own_ateliers = db.create_memo_folder("ateliers", None, Some(own)).unwrap();
    let own_mars = db.create_memo_folder("Mars", Some(own_ateliers), Some(own)).unwrap();
    note_in(&db, "Apportée", "Une ligne", Some(own), Some(own_mars));
    let c = Computer::joining(db, 3, dir.path(), (1, a.last_file()));
    c.pass();
    assert_eq!(column(&c, "SELECT name FROM projects"), ["Refonte du site"]);
    assert_eq!(column(&c, "SELECT count(*) FROM memo_folders"), ["2"]);
    assert_eq!((c.same(a, Kind::Project, p), c.same(b, Kind::Folder, theirs)), (own, own_mars));
    assert_eq!(folder(&c, own_mars), ("Mars".to_string(), Some(own_ateliers)));
    all.push(c);
    settle(&all);
    agree(&all);
    assert!(all.iter().all(|one| titles(one) == ["Apportée", "Atelier 1"]));
    assert_eq!(column(&all[0], "SELECT count(*) FROM memo_folders"), ["2"]);
}

/// Nothing is read nor told by a computer that joins before the last file of the one that let it in is there, whatever
/// the others wrote.
#[test]
fn the_first_reading_waits_for_what_the_answer_spoke_of() {
    let dir = tempfile::tempdir().unwrap();
    let all: Vec<Computer> = computers(2, dir.path()).into_iter().map(|one| one.limited(TINY)).collect();
    let [a, b] = &all[..] else { panic!() };
    note(b, "Du second", "Une ligne");
    b.write();
    for k in 0..8 {
        note(a, &format!("Note {k}"), "Une ligne");
    }
    a.write();
    let own = a.own_files();
    assert!(own.len() >= 2, "{own:?}");
    let away = dir.path().join("away");
    fs::create_dir(&away).unwrap();

    let db = empty();
    note(&db, "Apportée", "Une ligne");
    let c = Computer::joining(db, 3, dir.path(), (1, a.last_file()));
    for late in &own {
        fs::rename(a.own_path(late), away.join(late)).unwrap();
        assert_eq!(c.read(), 0);
        assert!(!c.write() && c.own_files().is_empty(), "nor is anything of it told");
        assert_eq!(titles(&c), ["Apportée"]);
        fs::rename(away.join(late), a.own_path(late)).unwrap();
    }
    // Then the others, at once.
    c.read();
    assert_eq!(titles(&c).len(), 10);
    assert!(c.write());
}

/// The one that answered wrote everything again since: what was asked for is in it.
#[test]
fn what_the_answer_spoke_of_may_be_said_by_later_files() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    note(&a, "Gardée", "Une ligne");
    let gone = note(&a, "Effacée", "Une ligne");
    a.write();
    let (before, file) = (a.own_files(), a.last_file());
    erase(&a, gone);
    a.write();
    wait(25);
    a.check();
    assert!(a.own_files().iter().all(|now| !before.contains(now)));
    let c = Computer::joining(empty(), 3, dir.path(), (1, file));
    c.read();
    assert_eq!((titles(&c), c.space_state().unwrap().is_joining), (vec!["Gardée".to_string()], false));
}

/// What was deleted or locked since it was written is known before it is read: the user is asked about nothing
/// they never had on this computer.
#[test]
fn what_the_group_deleted_before_is_not_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    note(&a, "Gardée", "Une ligne");
    let made: Vec<i64> = (0..30).map(|k| note(&a, &format!("Effacée {k}"), "Une ligne")).collect();
    let hidden = note(&a, "Cachée", "Une ligne");
    a.write();
    for gone in made {
        erase(&a, gone);
    }
    lock(&a, hidden, true);
    a.write();
    let c = Computer::joining(empty(), 3, dir.path(), (1, a.last_file()));
    c.pass();
    assert_eq!((titles(&c), c.sync_held().unwrap()), (vec!["Gardée".to_string()], None));
    assert_eq!(column(&c, "SELECT seq FROM sqlite_sequence WHERE name='memos'"), ["1"], "the deleted ones were never made");
}

/// A computer leaves the group and joins it again: what only it had written is in its files, that it reads too.
#[test]
fn a_computer_that_comes_back_finds_what_only_it_had_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut all = computers(2, dir.path());
    note(&all[0], "Du premier", "Une ligne");
    settle(&all);
    // Nobody read the last thing it wrote before its disk failed. It joins under another key.
    note(&all[1], "Du second", "Une ligne");
    all[1].write();
    all.pop();
    all.push(Computer::joining(empty(), 3, dir.path(), (1, all[0].last_file())));
    all[1].pass();
    assert_eq!(titles(&all[1]), ["Du premier", "Du second"]);
    settle(&all);
    agree(&all);

    // Or under the same one: its data folder was put back without its database.
    all.pop();
    all.push(Computer::joining(empty(), 2, dir.path(), (1, all[0].last_file())));
    note(&all[1], "Revenue", "Une ligne");
    settle(&all);
    agree(&all);
    assert_eq!(titles(&all[0]), ["Du premier", "Du second", "Revenue"]);
    let new = Computer::joining(empty(), 4, dir.path(), (1, all[0].last_file()));
    new.read();
    assert_eq!(titles(&new), titles(&all[0]));
}

/// A computer that joins by the direct way reads the group that way first, and the space is on already.
#[test]
fn a_computer_that_joins_directly_uses_the_space_afterwards() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    let n = note(&a, "Accueil", "Trois écrans");
    a.write();
    let b = Computer::on(Device::joining(2), dir.path());
    note(&b, "Apportée", "Une ligne");
    assert_eq!((b.read(), b.write(), titles(&b)), (0, false, vec!["Apportée".to_string()]));
    b.check();
    assert!(b.own_files().is_empty());
    sync(&a, &b);
    b.pass();
    assert_eq!(titles(&b).len(), 2);
    write(&b, b.same(&a, Kind::Note, n), "Quatre écrans");
    b.write();
    a.read();
    assert_eq!(text_of(&a, notes(&a)[1]).1, "Quatre écrans");
}

/// A computer that is still reading the group cannot say how far to read it.
#[test]
fn a_computer_that_joins_answers_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    a.write();
    let b = (Computer::joining(empty(), 2, dir.path(), (1, a.last_file())), identity());
    ask(&Meeting::of(&SECRET), &b.0.space.root, OneTime::new().unwrap().public);
    assert_eq!(answer(&b), (false, None));
    b.0.read();
    assert!(answer(&b).0);
}
