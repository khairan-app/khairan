//! A folder that is not as this computer left it: another group's, gone, not all there, or that takes no file.

use super::super::testing::*;
use super::super::{Space, SpaceError};
use super::*;
use crate::db::device_sync::NewSync;
use crate::db::device_sync::testing::{note, titles};
use crate::device_sync::identity::Group;
use std::fs;

/// Another group, that has `key`.
fn other_group(key: u8) -> Group {
    Group { id: "f".repeat(32), key: [key; 32] }
}

fn why<T>(done: Result<T>) -> Option<SpaceError> {
    SpaceError::of(&done.err().expect("nothing failed"))
}

/// Why nothing can be done in the space of `one`.
fn why_not(one: &Computer) -> SpaceError {
    let reasons = [
        why(one.space.read(&one.engine, &mut |_| {})),
        why(one.space.write(&one.engine)),
        why(one.space.check(&one.engine)),
        why(one.space.leave(&one.engine)),
    ];
    assert!(reasons.iter().all(|reason| *reason == reasons[0]), "{reasons:?}");
    reasons[0].unwrap()
}

#[test]
fn a_space_is_made_once_and_is_its_groups() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    assert_eq!(files(dir.path()), ["LISEZ-MOI.txt", "READ-ME.txt", "khairan-sync.json"]);
    let marker = String::from_utf8(bytes(dir.path(), MARKER)).unwrap();
    assert_eq!(marker, r#"{"format":1,"group":"00112233445566778899aabbccddeeff"}"#);
    for readme in ["LISEZ-MOI.txt", "READ-ME.txt"] {
        assert!(String::from_utf8(bytes(dir.path(), readme)).unwrap().contains("Khairan"));
    }
    a.write();
    // The user may pick the space itself.
    let there = files(dir.path());
    let itself = Space::open(&dir.path().join(FOLDER), &group()).unwrap();
    assert!(!itself.write(&a.engine).unwrap());
    assert_eq!(files(dir.path()), there);

    assert_eq!(why(Space::open(dir.path(), &other_group(7))), Some(SpaceError::OtherGroup));
    let set = |text: &str| fs::write(dir.path().join(FOLDER).join(MARKER), text).unwrap();
    set(r#"{"format":2,"group":"00112233445566778899aabbccddeeff","more":true}"#);
    assert_eq!(why(Space::open(dir.path(), &group())), Some(SpaceError::Later));
    assert_eq!(why_not(&a), SpaceError::Later);
    // Not all here yet.
    for text in ["", "{\"format\":1,\"gro", "[1]", r#"{"format":1}"#] {
        set(text);
        assert_eq!(why(Space::open(dir.path(), &group())), Some(SpaceError::NotReady));
        assert_eq!(why_not(&a), SpaceError::NotReady);
    }
    assert_eq!(files(dir.path()), there);
    set(&marker);
    assert!(!a.write());
}

/// Two computers each made one, and then the drive brings the two together: one marker is kept.
#[test]
fn a_space_that_becomes_another_groups_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    a.write();
    let path = dir.path().join(FOLDER).join(MARKER);
    let ours = fs::read(&path).unwrap();
    fs::write(&path, String::from_utf8(ours.clone()).unwrap().replace("0011", "ffff")).unwrap();
    let there = files(dir.path());
    note(&a, "Accueil", "Trois écrans");
    assert_eq!(why_not(&a), SpaceError::OtherGroup);
    assert_eq!(files(dir.path()), there);
    fs::write(&path, ours).unwrap();
    assert!(a.write());
}

/// The marker may come last: files that open are the group's, others are not to be written among.
#[test]
fn a_folder_without_its_marker_is_told_by_its_files() {
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    a.write();
    let marker = dir.path().join(FOLDER).join(MARKER);
    let elsewhere = marker.with_extension("json.nextcloud");
    fs::rename(&marker, &elsewhere).unwrap();
    assert_eq!(why(Space::open(dir.path(), &group())), Some(SpaceError::NotReady), "it is there, and cannot be read here");
    fs::remove_file(&elsewhere).unwrap();
    assert_eq!(why(Space::open(dir.path(), &other_group(9))), Some(SpaceError::NotReady));
    assert!(!marker.exists());
    // While it is open, nothing goes on without it.
    assert_eq!(why_not(&a), SpaceError::Missing);
    Space::open(dir.path(), &group()).unwrap();
    assert!(marker.exists() && !a.write());
}

#[test]
fn a_drive_that_is_not_running_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    note(&a, "Accueil", "Trois écrans");
    a.write();
    b.pass();
    a.pass();
    let aside = dir.path().with_extension("aside");
    fs::rename(dir.path(), &aside).unwrap();
    for one in [&a, &b] {
        assert_eq!(why_not(one), SpaceError::Missing);
        assert_eq!(why(Space::open(&one.dir, &group())), Some(SpaceError::Missing));
    }
    assert!(!dir.path().exists(), "a folder no drive looks at");
    fs::rename(&aside, dir.path()).unwrap();
    let there = files(dir.path());
    assert!(!a.pass() && !b.pass());
    assert_eq!((titles(&b), files(dir.path())), (vec!["Accueil".to_string()], there));
}

#[cfg(unix)]
#[test]
fn a_folder_that_takes_no_file_says_so_and_what_was_to_be_written_is_later() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = pair(dir.path());
    note(&a, "Accueil", "Trois écrans");
    let own = dir_of(&a.space.root, a.id);
    let allow = |mode| fs::set_permissions(&own, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    let refused = [why(a.space.write(&a.engine)), why(a.space.write(&a.engine))];
    // Nor one that cannot be listed.
    allow(0o000);
    let hidden = [why(a.space.write(&a.engine)), why(b.space.read(&b.engine, &mut |_| {}))];
    allow(0o700);
    assert_eq!((refused, hidden), ([Some(SpaceError::Unwritable); 2], [Some(SpaceError::Denied); 2]));
    b.read();
    assert!(titles(&b).is_empty());
    a.write();
    b.read();
    assert_eq!(titles(&b), ["Accueil"]);
}

/// As when the user does not let Khairan look at the files of a drive.
#[cfg(unix)]
#[test]
fn a_folder_this_computer_may_not_look_in_is_told_from_one_that_is_not_ready() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let a = Computer::first(1, dir.path());
    a.write();
    let allow = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    let tried = || (why(super::super::group_in(dir.path())), why(Space::open(dir.path(), &group())));
    let denied = (Some(SpaceError::Denied), Some(SpaceError::Denied));
    allow(dir.path(), 0o000);
    let whole = tried();
    allow(dir.path(), 0o700);
    // The folder is seen, and not what it holds.
    let marker = dir.path().join(FOLDER).join(MARKER);
    allow(&marker, 0o000);
    let marked = tried();
    allow(&marker, 0o600);
    assert_eq!((whole, marked), (denied, denied));
    assert_eq!(super::super::group_in(dir.path()).unwrap().as_deref(), Some(group().id.as_str()));
}

/// A database that is in no group any more, or in another one, has nothing to do there.
#[test]
fn a_database_of_another_group_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Computer::first(1, dir.path());
    note(&a, "Accueil", "Trois écrans");
    a.write();
    let there = files(dir.path());
    let does_nothing =
        |a: &Computer| a.space.write(&a.engine).is_err() && a.space.check(&a.engine).is_err() && a.space.leave(&a.engine).is_err();
    a.stop_device_sync().unwrap();
    assert!(does_nothing(&a));
    let (key, group) = (format!("{:064x}", 1), other_group(7));
    let another = NewSync { group: &group.id, device: a.id, key: &key, name: "Portable", joining: false, host: None, host_file: None };
    a.start_device_sync(another).unwrap();
    assert!(does_nothing(&a));
    // Nor does an app that has just started, and never saw what is there.
    a.restart();
    assert!(does_nothing(&a));
    assert_eq!(files(dir.path()), there);
}
