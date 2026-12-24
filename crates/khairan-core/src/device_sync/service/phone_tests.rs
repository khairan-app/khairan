//! What a phone changes for the sync: it says what it is, it sleeps, it wakes.

use super::tests::{A_WHILE, Computer, LONG, RHYTHM, until};
use super::turns::Rhythm;
use crate::core::{Core, CoreOptions, DeviceKind, MemoInput};
use crate::db::Db;
use crate::device_sync::direct::DirectError;
use crate::model::{DeviceSyncDeviceKind, DeviceSyncDeviceState};
use serde_json::json;
use std::thread;
use std::time::{Duration, Instant};

/// A computer and a phone it let in, in step.
fn linked() -> (Computer, Computer) {
    let (computer, phone) = (Computer::new(), Computer::phone());
    phone.joins(&computer);
    (computer, phone)
}

#[test]
fn a_phone_is_a_phone_for_the_computer_once_it_said_so_itself() {
    let (computer, phone) = linked();
    // What it says of itself goes with what it writes.
    phone.writes("Cygne");
    computer.hears_of("Cygne");
    assert_eq!(computer.device(&phone.id()).unwrap().kind, DeviceSyncDeviceKind::Phone);
    assert_eq!(phone.device(&computer.id()).unwrap().kind, DeviceSyncDeviceKind::Computer);
}

#[test]
fn a_phone_has_the_name_the_app_gives_and_says_it_when_it_comes_late() {
    let (computer, phone) = linked();
    let name = || computer.device(&phone.id()).unwrap().name;
    until("it has a name of its own", || name() == "Téléphone" || name() == "Phone");
    phone.core.set_this_device(Some("  Pixel de\nCamille "), None);
    until("the computer heard of it", || name() == "Pixel de Camille");
    assert_eq!(phone.state().name, "Pixel de Camille");
    // The system has no name to give: the one it had stays.
    phone.core.set_this_device(Some(" "), None);
    thread::sleep(A_WHILE);
    assert_eq!(name(), "Pixel de Camille");
}

#[test]
fn a_phone_that_goes_to_sleep_says_what_it_wrote_last_and_listens_no_more() {
    let (computer, phone) = linked();
    let slowly = phone.writes("Cygne");
    phone.core.device_sync_sleep(LONG);
    assert_eq!(computer.titles(), ["Cygne"]);
    assert_eq!(phone.state().direct.port, None);
    // Nothing comes, nothing goes, and nothing is written about it.
    computer.writes("Hublot");
    phone.core.update_memo(slowly, MemoInput { title: Some("Cygne, suite".into()), ..Default::default() }).unwrap();
    thread::sleep(A_WHILE);
    assert_eq!((computer.titles(), phone.titles()), (vec!["Cygne".into(), "Hublot".into()], vec!["Cygne, suite".to_string()]));
    let seen = computer.device(&phone.id()).unwrap();
    assert_eq!((seen.error, seen.last_at.is_some()), (None, true));

    phone.core.device_sync_wake();
    phone.hears_of("Hublot");
    computer.hears_of("Cygne, suite");
    until("it listens again", || phone.state().direct.port.is_some());
}

#[test]
fn a_phone_that_wakes_does_not_wait_for_its_next_try() {
    // After a failure, nothing is tried again for an hour.
    let patient = Rhythm { retry: [Duration::from_hours(1); 6], ..RHYTHM };
    let computer = Computer::new();
    let phone = Computer::phone_with(patient);
    phone.joins(&computer);
    let (port, of_computer) = (computer.state().direct.port, computer.id());
    let dir = computer.quits();
    phone.writes("Cygne");
    until("it gave up", || phone.core.inner.device_sync.failures(&of_computer) > 0);
    let computer = Computer::with(&dir, RHYTHM);
    until("the computer is back", || computer.state().direct.port == port);
    // It would come by itself: this is about the phone.
    computer.core.inner.db.with(|c| c.execute("UPDATE sync_devices SET port=NULL WHERE id=?1", [phone.id()])).unwrap();
    phone.core.device_sync_sleep(Duration::ZERO);
    phone.core.device_sync_wake();
    computer.hears_of("Cygne");
}

#[test]
fn going_to_sleep_does_not_wait_for_a_computer_that_is_not_there() {
    let (computer, phone) = linked();
    computer.quits();
    phone.writes("Cygne");
    let start = Instant::now();
    phone.core.device_sync_sleep(LONG);
    assert!(start.elapsed() < LONG / 2, "{:?}", start.elapsed());
    assert!(!phone.core.inner.device_sync.is_open());
}

#[test]
fn a_phone_taken_up_again_at_once_goes_on() {
    let (computer, phone) = linked();
    let asleep = {
        let core = phone.core.clone();
        // Held by a command, as a sleep that lasts.
        let _acting = phone.core.inner.device_sync.act();
        let asleep = thread::spawn(move || core.device_sync_sleep(LONG));
        until("it is falling asleep", || phone.core.inner.device_sync.is_asleep());
        phone.core.device_sync_wake();
        asleep
    };
    asleep.join().unwrap();
    phone.writes("Cygne");
    computer.hears_of("Cygne");
    computer.writes("Hublot");
    phone.hears_of("Hublot");
}

#[test]
fn a_command_that_ends_while_the_phone_sleeps_opens_nothing() {
    let (computer, phone) = linked();
    phone.core.device_sync_sleep(LONG);
    phone.core.device_sync_now().unwrap();
    assert!(!phone.core.inner.device_sync.is_open());
    computer.writes("Cygne");
    phone.core.device_sync_wake();
    phone.hears_of("Cygne");
}

#[test]
fn a_phone_waits_for_the_app_before_it_syncs() {
    let phone = Computer::phone_not_awake();
    assert!(phone.core.inner.device_sync.is_asleep());
    let computer = Computer::new();
    phone.core.device_sync_join(&computer.code(), None).unwrap();
    thread::sleep(A_WHILE);
    assert_eq!(phone.device(&computer.id()).unwrap().state, DeviceSyncDeviceState::Never);
    phone.core.device_sync_wake();
    until("the two are in step", || phone.is_in_step_with(&computer));
}

#[test]
fn a_phone_opened_again_at_once_syncs() {
    let dir = tempfile::tempdir().unwrap();
    let open = |device| {
        let db = Db::open(&dir.path().join("khairan.db")).unwrap();
        Core::new(db, CoreOptions { device, ..Default::default() }).unwrap()
    };
    // The process before was stopped a second ago. Another app has its number now: this test's parent.
    let parent = std::os::unix::process::parent_id();
    open(DeviceKind::Phone).db().set_runtime("app_heartbeat", &parent.to_string()).unwrap();
    assert!(open(DeviceKind::Computer).db().other_process_running().unwrap());
    assert!(!open(DeviceKind::Phone).db().other_process_running().unwrap());
}

#[test]
fn what_a_phone_refuses_is_said_in_its_own_words() {
    let phone = Computer::phone();
    let said = |args| {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(crate::api::dispatch(&phone.core, "device_sync_join", args)).unwrap_err().to_string()
    };
    let mut s = phone.core.settings();
    s.profile.language = "fr".into();
    phone.core.save_settings(s).unwrap();
    assert_eq!(said(json!({ "code": "Cygne" })), "Ce n'est pas un code de Khairan. Copiez-le à nouveau sur l'ordinateur.");
    let computer = Computer::new();
    let code = computer.code();
    computer.core.device_sync_cancel_code();
    assert_eq!(said(json!({ "code": code })), "Ce code n'est plus valable. Faites-en un nouveau sur l'ordinateur.");
    // A device it can be told of whatever the way.
    for e in DirectError::ALL {
        let said = DeviceKind::Phone.says("fr", &e.to_string());
        assert!(!said.contains("cet ordinateur") && !said.contains("autre ordinateur"), "{said}");
    }
}

#[test]
fn a_first_exchange_cut_by_sleep_goes_on_from_where_it_was() {
    let computer = Computer::new();
    for n in 0..1_200 {
        computer.writes(&format!("Récolte {n:04}"));
    }
    let phone = Computer::phone();
    let notes = || phone.core.db().with(|c| c.query_row("SELECT count(*) FROM memos", [], |r| r.get::<_, i64>(0))).unwrap();
    phone.core.device_sync_join(&computer.code(), None).unwrap();
    until("some came", || notes() > 0);
    phone.core.device_sync_sleep(Duration::ZERO);
    let had = notes();
    assert!(had < 1_200, "cut too late to say anything");
    thread::sleep(A_WHILE);
    assert_eq!(notes(), had, "nothing is written while it sleeps");
    phone.core.device_sync_wake();
    until("all of them came", || notes() == 1_200 && phone.is_in_step_with(&computer));
    assert!(phone.core.inner.db.sync_held().unwrap().is_none());
}
