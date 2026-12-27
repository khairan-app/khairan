//! What a watch sends, whatever happens on its way.

use super::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub(crate) const ID: &str = "0c7d1f2e-5a3b-4c6d-8e9f-a0b1c2d3e4f5";

pub(crate) fn inbox() -> (tempfile::TempDir, Inbox) {
    let dir = tempfile::tempdir().unwrap();
    let inbox = Inbox::new(dir.path().join("wrist"));
    (dir, inbox)
}

/// A recording of `pieces` finished pieces, a minute each.
pub(crate) fn head(rev: u64, pieces: u32, over: bool) -> Value {
    json!({
        "v": 1, "id": ID, "kind": "meeting", "rev": rev, "seconds": 60 * pieces, "pieces": pieces, "over": over,
        "stretches": [{"day": "2026-12-25T14:05:03+01:00", "piece": 0, "skip": 2112, "samples": 960_000 * u64::from(pieces)}],
        "why": if over { json!("user") } else { Value::Null },
    })
}

/// A question about `meeting`, as it was said in a minute until now.
pub(crate) fn question(meeting: &str) -> Value {
    let mut said = head(1, 1, true);
    let day = jiff::ZonedDateTime::now().checked_sub(jiff::SignedDuration::from_mins(1)).unwrap();
    said["stretches"][0]["day"] = khairan_protocol::iso8601(&day).into();
    (said["kind"], said["key"]) = ("question".into(), format!("meeting:{meeting}").into());
    said
}

/// Writes `RIFF` where the sound goes.
pub(crate) fn join(_: &Sound, to: &Path) -> anyhow::Result<()> {
    Ok(std::fs::write(to.join("me.wav"), b"RIFF")?)
}

pub(crate) fn say(inbox: &Inbox, head: &Value) -> Told {
    inbox.head(head.to_string().as_bytes()).unwrap()
}

/// Sends piece `n`, whose sound is `sound`, as it was `meant`.
fn send_as(inbox: &Inbox, n: u32, meant: &[u8], sound: &[u8]) -> Result<Told, Refused> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("came");
    std::fs::write(&file, sound).unwrap();
    let sum = Sha256::digest(meant).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let told = inbox.piece(json!({"v": 1, "id": ID, "n": n, "bytes": meant.len(), "sum": sum}).to_string().as_bytes(), &file);
    assert!(!file.exists(), "taken away in every case");
    told
}

pub(crate) fn send(inbox: &Inbox, n: u32) -> Told {
    let sound = format!("the sound of piece {n}");
    send_as(inbox, n, sound.as_bytes(), sound.as_bytes()).unwrap()
}

#[test]
fn a_piece_that_was_lost_is_the_one_that_is_missing() {
    let (_dir, inbox) = inbox();
    let told = say(&inbox, &head(1, 3, true));
    assert_eq!((told.have, told.all), (vec![], false));
    send(&inbox, 0);
    let told = send(&inbox, 2);
    assert_eq!((told.have, told.all), (vec![0, 2], false));
    let told = send(&inbox, 1);
    assert_eq!((told.have, told.all, told.secret, told.full), (vec![0, 1, 2], true, false, false));
}

#[test]
fn a_piece_that_comes_twice_counts_once_and_the_first_stays() {
    let (_dir, inbox) = inbox();
    say(&inbox, &head(1, 1, false));
    send(&inbox, 0);
    assert_eq!(send_as(&inbox, 0, b"other", b"other").unwrap().have, [0]);
    assert_eq!(std::fs::read(inbox.dir(ID).join("0.aac")).unwrap(), b"the sound of piece 0");
}

#[test]
fn a_damaged_piece_is_not_one_the_phone_has() {
    let (_dir, inbox) = inbox();
    say(&inbox, &head(1, 1, true));
    assert_eq!(send_as(&inbox, 0, b"sound", b"sounb").unwrap_err(), Refused::Damaged);
    assert_eq!(send_as(&inbox, 0, b"sound", b"sou").unwrap_err(), Refused::Damaged);
    assert_eq!(say(&inbox, &head(1, 1, true)).have, [0u32; 0]);
}

#[test]
fn whatever_comes_first_nothing_is_lost() {
    let (_dir, inbox) = inbox();
    // A piece before anything was said of its recording.
    assert_eq!(send(&inbox, 1).have, [1]);
    say(&inbox, &head(5, 2, true));
    // What was said before that comes late.
    say(&inbox, &head(2, 1, false));
    assert!(send(&inbox, 0).all);
    // Another start of the app reads the same.
    assert!(say(&Inbox::new(inbox.folder.clone()), &head(5, 2, true)).all);
}

#[test]
fn a_recording_that_goes_on_is_never_all_here() {
    let (_dir, inbox) = inbox();
    say(&inbox, &head(1, 1, false));
    assert!(!send(&inbox, 0).all);
    assert!(say(&inbox, &head(2, 1, true)).all);
}

#[test]
fn a_piece_the_watch_can_no_longer_give_is_not_waited_for() {
    let (_dir, inbox) = inbox();
    let mut said = head(1, 2, true);
    say(&inbox, &said);
    assert!(!send(&inbox, 0).all);
    (said["rev"], said["lost"]) = (2.into(), json!([1]));
    assert!(say(&inbox, &said).all);
}

#[test]
fn a_recording_that_is_over_is_remembered_and_takes_no_place() {
    let (_dir, inbox) = inbox();
    say(&inbox, &head(1, 1, true));
    send(&inbox, 0);
    inbox.over(ID, &Known { meeting: Some("m".into()), made: true, ..Known::default() }).unwrap();
    assert!(!inbox.dir(ID).join("0.aac").exists());
    // The answer was lost: the watch says and sends it all again.
    assert!(say(&inbox, &head(1, 1, true)).all);
    assert!(send(&inbox, 0).all);
    assert!(!inbox.dir(ID).join("0.aac").exists() && !inbox.dir(ID).join(HEAD).exists());
    inbox.clean(SystemTime::now());
    assert!(inbox.dir(ID).exists());
    inbox.clean(SystemTime::now() + REMEMBERED + Duration::from_secs(60));
    assert!(!inbox.dir(ID).exists());
}

/// The head of a recording in which nothing was heard: a note stopped at once.
fn nothing_heard(rev: u64) -> Value {
    let mut said = head(rev, 0, true);
    said["stretches"] = json!([]);
    said
}

#[test]
fn a_recording_without_any_sound_is_taken_and_nothing_is_kept() {
    let (_dir, inbox) = inbox();
    for _ in 0..2 {
        let told = say(&inbox, &nothing_heard(4));
        assert_eq!((told.all, told.full, told.have), (true, false, vec![]));
    }
    assert!(!inbox.dir(ID).exists());
}

#[test]
fn what_was_said_of_a_recording_before_it_turned_out_empty_is_replaced() {
    let (_dir, inbox) = inbox();
    say(&inbox, &head(1, 0, false));
    assert!(say(&inbox, &nothing_heard(2)).all);
    let kept = inbox.kept(ID).head.unwrap();
    assert!(kept.over && kept.stretches.is_empty(), "the app sees that it is over");
}

/// Another recording than [`head`]'s, the `n`th.
fn other(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

fn of_another(inbox: &Inbox, n: usize) -> Told {
    let mut said = head(1, 1, false);
    said["id"] = other(n).into();
    say(inbox, &said)
}

/// Its name, as a recording that is over leaves it, `age` seconds ago.
fn remember(inbox: &Inbox, n: usize, age: u64) {
    std::fs::create_dir_all(inbox.dir(&other(n))).unwrap();
    inbox.over(&other(n), &Known::default()).unwrap();
    let known = std::fs::File::options().write(true).open(inbox.dir(&other(n)).join(KNOWN)).unwrap();
    known.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
}

#[test]
fn only_the_recordings_under_way_fill_the_phone() {
    let (_dir, inbox) = inbox();
    for n in 0..MAX_KEPT {
        remember(&inbox, n, 0);
    }
    for n in MAX_KEPT..2 * MAX_KEPT {
        assert!(!of_another(&inbox, n).full, "{n}");
    }
    let told = of_another(&inbox, 2 * MAX_KEPT);
    assert!(told.full);
    assert!(!inbox.dir(&other(2 * MAX_KEPT)).exists());
}

#[test]
fn the_names_of_the_recordings_that_are_over_are_no_more_than_so_many() {
    let (_dir, inbox) = inbox();
    for n in 0..MAX_REMEMBERED + 2 {
        // The first ones are the oldest.
        remember(&inbox, n, (MAX_REMEMBERED + 2 - n) as u64);
    }
    say(&inbox, &head(1, 1, false));
    inbox.clean(SystemTime::now());
    assert!(!inbox.dir(&other(0)).exists() && !inbox.dir(&other(1)).exists());
    assert!(inbox.dir(&other(2)).exists() && inbox.dir(ID).exists(), "one under way is never forgotten");
    assert_eq!(inbox.ids().len(), MAX_REMEMBERED + 1);
}

#[cfg(unix)]
#[test]
fn what_is_not_on_the_disk_is_not_told_to_be() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, inbox) = inbox();
    say(&inbox, &head(1, 1, true));
    let shut = |mode| std::fs::set_permissions(inbox.dir(ID), std::fs::Permissions::from_mode(mode)).unwrap();
    shut(0o500);
    let told = send(&inbox, 0);
    shut(0o700);
    assert_eq!((told.have, told.all, told.full), (vec![], false, false));
    assert!(send(&inbox, 0).all);
}

#[test]
fn a_phone_that_refused_a_sound_says_so_until_there_is_room() {
    let (_dir, inbox) = inbox();
    assert!(!inbox.full() && inbox.cannot(&io::ErrorKind::StorageFull.into()));
    let trial = inbox.folder.join("room");
    std::fs::create_dir_all(&trial).unwrap();
    assert!(inbox.full() && say(&inbox, &head(1, 1, true)).full);
    std::fs::remove_dir(&trial).unwrap();
    let cut = || send_as(&inbox, 0, b"sound", b"sou").unwrap_err() == Refused::Damaged;
    assert!(!inbox.full() && cut() && !inbox.full());
    // What the system could not write whole says so too.
    std::fs::create_dir(&trial).unwrap();
    assert!(cut() && inbox.full());
    std::fs::remove_dir(&trial).unwrap();
    assert!(!inbox.full() && !trial.exists());
    assert!(send(&inbox, 0).all);
}

#[test]
fn no_room_left_is_told_as_such() {
    assert!(no_room(&io::ErrorKind::StorageFull.into()) && !no_room(&io::ErrorKind::PermissionDenied.into()));
}
