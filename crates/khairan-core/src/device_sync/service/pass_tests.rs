//! What becomes of one pass on the online space, on a computer that does none by itself.

use super::Service;
use super::online::Online;
use super::online_tests::{Drive, names};
use super::passes::{Pace, Pass};
use super::tests::{Computer, RHYTHM, until};
use super::turns::Rhythm;
use crate::device_sync::direct::{Code, Newcomer, Peers, SECRET_BYTES};
use crate::device_sync::exchange::Progress;
use crate::device_sync::identity::Identity;
use crate::device_sync::space::{self, SpaceError};
use crate::device_sync::stamp::DeviceId;
use crate::events::CoreEvent;
use crate::model::{DeviceSyncCodeState, DeviceSyncDeviceState, DeviceSyncSpaceState};
use jiff::Timestamp;
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tokio::time::Instant;
use zeroize::Zeroizing;

impl Computer {
    fn online<R>(&self, f: impl FnOnce(&mut Online) -> R) -> R {
        f(self.core.inner.device_sync.now().online.as_mut().expect("the space is on"))
    }

    /// One pass, now.
    fn passes(&self) {
        self.online(|online| online.passes.at_once(Instant::now()));
        self.core.inner.device_sync.go_online(&self.core.inner);
        until("the pass is over", || self.online(|online| online.passes.under_way().is_none()));
    }

    /// A code for the space alone, and its secret.
    fn offers(&self) -> (Code, [u8; SECRET_BYTES]) {
        let code = Code::parse(&self.core.device_sync_new_code(false, false).unwrap().code).unwrap();
        let secret = *code.secret();
        (code, secret)
    }

    fn knows_nobody(&self) -> bool {
        self.state().devices.is_empty()
    }
}

impl Drive {
    /// What the computer whose key is `key` asked with `code`, as it left it: it did not wait for the answer.
    fn is_asked(&self, code: &Code, key: [u8; 32]) -> PathBuf {
        let newcomer = Newcomer { key, name: "Portable".into(), kind: "computer".into(), port: None, addresses: Vec::new() };
        let (dir, asked) = (self.root().join("join"), Cell::new(None));
        let gives_up = || {
            let path = dir.join(&names(&dir)[0]);
            asked.set(Some((path.clone(), fs::read(path).unwrap())));
            false
        };
        let e = space::join(self.path(), code.secret(), code.host(), &newcomer, &gives_up).unwrap_err();
        assert_eq!(SpaceError::of(&e), Some(SpaceError::NoAnswer));
        let (path, bytes) = asked.take().unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn join_files(&self) -> Vec<String> {
        names(&self.root().join("join"))
    }

    /// As when the drive is not running.
    fn while_it_is_away(&self, f: impl FnOnce()) {
        let aside = self.path().with_extension("aside");
        fs::rename(self.path(), &aside).unwrap();
        f();
        fs::rename(&aside, self.path()).unwrap();
    }
}

/// One that uses the space, where all was checked.
fn still(rhythm: Rhythm) -> (Drive, Computer) {
    let (drive, c) = (Drive::new(), Computer::still_with(rhythm));
    c.shares(&drive);
    c.passes();
    (drive, c)
}

#[test]
fn what_is_left_of_a_hidden_code_goes_even_after_the_folder_was_away() {
    let (drive, a) = still(RHYTHM);
    drive.is_asked(&a.offers().0, [7; 32]);
    a.core.device_sync_cancel_code();
    a.passes();
    assert!(drive.join_files().is_empty() && a.knows_nobody());

    drive.is_asked(&a.offers().0, [7; 32]);
    drive.while_it_is_away(|| {
        a.passes();
        a.core.device_sync_cancel_code();
        a.passes();
    });
    assert_eq!(drive.join_files().len(), 1);
    a.passes();
    assert!(drive.join_files().is_empty() && a.knows_nobody());
}

#[test]
fn a_code_whose_time_is_over_is_not_waited_for() {
    let (drive, a) = still(RHYTHM);
    let (code, secret) = a.offers();
    drive.is_asked(&code, [7; 32]);
    a.online(|online| online.show_code(Zeroizing::new(secret), Timestamp::now()));
    a.passes();
    assert!(a.online(|online| !online.has_a_code()));
    assert!(drive.join_files().is_empty() && a.knows_nobody());
}

/// A copy of the data of this computer, on another one: the two would be taken for one.
#[test]
fn a_computer_with_the_key_of_this_one_is_not_let_in_and_ends_the_code() {
    let (drive, a) = still(RHYTHM);
    let own = Identity::load(a.dir.path()).unwrap().unwrap().public_key();
    drive.is_asked(&a.offers().0, own);
    a.passes();
    assert_eq!(a.state().code, Some(DeviceSyncCodeState::Over));
    a.passes();
    assert!(drive.join_files().is_empty() && a.knows_nobody());
}

#[test]
fn a_code_a_connection_has_just_used_lets_nobody_in_by_the_space() {
    let (drive, a) = still(RHYTHM);
    let (code, secret) = a.offers();
    drive.is_asked(&code, [7; 32]);
    // The space has not heard of it yet.
    a.core.inner.device_sync.now().open.as_ref().unwrap().code.given(&secret, &[8; 32]);
    a.passes();
    assert_eq!((a.state().code, a.knows_nobody()), (Some(DeviceSyncCodeState::Over), true));
}

#[cfg(unix)]
#[test]
fn a_drive_that_takes_no_file_for_a_moment_does_not_end_the_code() {
    use std::os::unix::fs::PermissionsExt;
    let (drive, a) = still(RHYTHM);
    let (code, _) = a.offers();
    drive.is_asked(&code, [7; 32]);
    let allow = |mode| fs::set_permissions(drive.root().join("join"), fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    a.passes();
    allow(0o700);
    assert_eq!((a.space().state, a.state().code), (DeviceSyncSpaceState::Error, Some(DeviceSyncCodeState::Shown)));
    a.passes();
    let of_it = DeviceId::of_key(&[7; 32]).to_string();
    assert_eq!((a.space().state, a.state().code), (DeviceSyncSpaceState::Active, Some(DeviceSyncCodeState::Used { device: of_it })));
    assert_eq!(drive.join_files().len(), 2, "it has still to read the answer");
}

#[test]
fn khairan_quits_without_waiting_for_a_drive_it_has_nothing_to_say_to() {
    let (_drive, a) = still(RHYTHM);
    let (inner, sync) = (&a.core.inner, &a.core.inner.device_sync);
    let (mut word, mut leave) = (Some(Pass::LastWord), Some(Pass::Leave));
    // A pass is over only once it has the lock: not before the last of these lines.
    let mut now = sync.now();
    assert!(!Service::last_pass(inner, &mut now, &mut word) && word.is_some());
    // That it leaves is always to be said.
    assert!(Service::last_pass(inner, &mut now, &mut leave) && leave.is_none());
    // One at a time.
    assert!(Service::last_pass(inner, &mut now, &mut word) && word.is_some());
    drop(now);
    until("the pass is over", || a.online(|online| online.passes.under_way().is_none()));
}

#[test]
fn that_all_goes_well_is_not_told_at_each_pass() {
    let (_drive, a) = still(RHYTHM);
    let first = a.online(|online| online.last_at.clone());
    a.passes();
    assert!(first.is_some());
    assert_eq!(a.online(|online| online.last_at.clone()), first);
}

#[test]
fn a_folder_that_is_back_is_used_without_waiting_as_after_a_failure() {
    let patient = Pace { retry: [Duration::from_hours(1); 5], ..RHYTHM.space };
    let (drive, a) = still(Rhythm { space: patient, ..RHYTHM });
    let is_due_soon = || a.online(|online| online.passes.next()).unwrap() < Instant::now() + Duration::from_mins(1);
    drive.while_it_is_away(|| {
        a.passes();
        assert_eq!((a.space().state, is_due_soon()), (DeviceSyncSpaceState::Missing, true));
    });
    // Emptied by the user meanwhile: it is made again, with all this computer has.
    fs::remove_dir_all(drive.root()).unwrap();
    a.passes();
    a.passes();
    assert_eq!((a.space().state, drive.files_of(&a).len()), (DeviceSyncSpaceState::Active, 1));
}

#[test]
fn the_same_folder_picked_again_is_used_at_once() {
    let patient = Pace { read: Duration::from_hours(1), retry: [Duration::from_hours(1); 5], ..RHYTHM.space };
    let (drive, a) = still(Rhythm { space: patient, ..RHYTHM });
    let is_due = || a.online(|online| online.passes.next()).is_some_and(|at| at <= Instant::now());
    drive.while_it_is_away(|| a.passes());
    assert_eq!((a.space().state, is_due()), (DeviceSyncSpaceState::Missing, false));
    a.shares(&drive);
    assert!(is_due());
}

/// What could not be saved is left alone for a while, but not once the user asks for it, even while the space is being read.
#[test]
fn what_is_asked_for_while_a_pass_is_under_way_is_done_after_it() {
    for is_under_way in [false, true] {
        let (drive, a, b) = (Drive::new(), Computer::still(), Computer::new());
        b.shares(&drive);
        a.core.device_sync_join(&b.code_of_the_space(), Some(drive.path().to_str().unwrap())).unwrap();
        a.passes();
        let (inner, sync) = (&a.core.inner, &a.core.inner.device_sync);
        let refuses = "CREATE TRIGGER refused BEFORE INSERT ON memos BEGIN SELECT RAISE(ABORT, 'refused'); END";
        inner.db.with(|c| c.execute_batch(refuses)).unwrap();
        b.writes("Hublot");
        until("it could not be saved", || {
            a.passes();
            a.space().state == DeviceSyncSpaceState::Error
        });
        // The pass goes no further while the database is in use.
        let asks = |c: &rusqlite::Connection| {
            if is_under_way {
                a.online(|online| online.passes.at_once(Instant::now()));
                sync.go_online(inner);
                assert!(a.online(|online| online.passes.under_way().is_some()));
            }
            sync.now().at_once();
            c.execute_batch("DROP TRIGGER refused")
        };
        inner.db.with(asks).unwrap();
        until("no pass is under way", || a.online(|online| online.passes.under_way().is_none()));
        a.passes();
        assert_eq!((a.titles(), a.space().state), (vec!["Hublot".to_string()], DeviceSyncSpaceState::Active), "{is_under_way}");
    }
}

/// What two devices wrote, read in one pass: the interface hears of the second though it follows at once.
#[test]
fn all_that_a_pass_brings_is_told_to_the_interface() {
    let (drive, a) = (Drive::new(), Computer::still());
    let [b, c] = [Computer::new(), Computer::new()];
    b.shares(&drive);
    c.joins_by(&drive, &b);
    a.core.device_sync_join(&b.code_of_the_space(), Some(drive.path().to_str().unwrap())).unwrap();
    a.passes();
    // Long enough for the first to be told at once.
    std::thread::sleep(Duration::from_millis(1100));
    b.writes("Cygne");
    c.writes("Hublot");
    until("both said it", || [&b, &c].iter().all(|one| one.titles().len() == 2 && one.rests()));
    let mut events = a.core.subscribe();
    a.passes();
    assert_eq!(a.titles(), ["Cygne", "Hublot"]);
    let mut told = 0;
    while let Ok(e) = events.try_recv() {
        told += usize::from(matches!(e, CoreEvent::Memos(_)));
    }
    assert!(told >= 2, "{told}");
    assert!(a.online(|online| online.reading.is_none()), "it is over");
}

#[test]
fn what_is_said_of_a_device_is_what_the_best_way_says() {
    use DeviceSyncDeviceState::{Never, Syncing, Unreachable, UpToDate};
    const OLD: &str = "2026-01-05T09:30:00+01:00";
    let (_drive, a) = still(RHYTHM);
    let newcomer = Newcomer { key: [7; 32], name: "Portable".into(), kind: "computer".into(), port: None, addresses: Vec::new() };
    let b = DeviceId::of_key(&newcomer.key);
    let host = a.core.inner.device_sync.now().open.as_ref().unwrap().engine.host.clone();
    host.welcome(&newcomer).unwrap();
    let (recent, refused) = (crate::now_iso(), "Ce code n'est plus valable.");
    let last = |at: Option<&str>, error: Option<&str>| {
        let sql = "INSERT OR REPLACE INTO sync_peers (device, via, last_at, error) VALUES (?1, 'wifi', ?2, ?3)";
        a.core.inner.db.with(|c| c.execute(sql, rusqlite::params![b.to_string(), at, error])).unwrap();
    };
    let is = || {
        let d = a.device(&b.to_string()).unwrap();
        (d.state, d.via.unwrap_or_default(), d.error.is_some())
    };
    let there = |is_there: bool| a.online(|online| online.there = is_there.then_some(b).into_iter().collect());

    // It does not write in the space.
    for (at, error, expected) in [
        (Some(recent.as_str()), None, (UpToDate, "wifi", false)),
        (Some(recent.as_str()), Some(refused), (Unreachable, "wifi", true)),
        (Some(OLD), None, (Unreachable, "wifi", false)),
        (None, None, (Never, "wifi", false)),
    ] {
        last(at, error);
        let (state, via, wrong) = is();
        assert_eq!((state, via.as_str(), wrong), expected, "{at:?} {error:?}");
    }
    // It does: whatever keeps the two from talking directly.
    there(true);
    for error in [None, Some(refused)] {
        last(Some(OLD), error);
        assert_eq!(is(), (UpToDate, "space".to_string(), false), "{error:?}");
    }
    // Only the first reading is counted.
    a.online(|online| online.reading = Some((Progress { done: 1, total: 2 }, Instant::now())));
    assert_eq!((is().0, a.state().progress.is_some()), (UpToDate, false));
    last(None, None);
    assert_eq!((is().0, a.state().progress.is_some()), (Syncing, true));
}
