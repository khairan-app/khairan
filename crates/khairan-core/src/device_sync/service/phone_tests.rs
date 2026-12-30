//! What a phone changes for the sync: it says what it is, it sleeps, it wakes.

use super::tests::{A_WHILE, Computer, HERE, LONG, RHYTHM, until};
use super::turns::Rhythm;
use crate::core::{DeviceKind, MemoInput};
use crate::db::NewSegment;
use crate::device_sync::direct::DirectError;
use crate::device_sync::direct::frame::sent;
use crate::model::{DeviceSyncDeviceKind, DeviceSyncDeviceState, Meeting, MeetingFilter, MemoFilter, ProjectSettings};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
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

/// A phone may be taken up before its network is, and put away once a line is written: there is no later for it.
#[test]
fn a_phone_that_reached_nobody_tries_once_more_before_it_sleeps() {
    let patient = Rhythm { retry: [Duration::from_hours(1); 6], ..RHYTHM };
    let (computer, phone) = (Computer::new(), Computer::phone_with(patient));
    phone.joins(&computer);
    let of_computer = computer.id();
    // With the app open, the phone may see it leave: one held to be gone is not tried again.
    phone.core.device_sync_sleep(LONG);
    let dir = computer.quits();
    phone.core.device_sync_wake();
    phone.writes("Cygne");
    until("it failed", || phone.core.inner.device_sync.failures(&of_computer) > 0);
    // It is there again, and goes to nobody.
    let computer = Computer::still_back(&dir);
    phone.writes("Verger");
    phone.core.device_sync_sleep(LONG);
    assert_eq!(computer.titles(), ["Cygne", "Verger"]);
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

/// What many networks do: the phone can go to the computer, and not the reverse.
#[test]
fn a_phone_nobody_can_go_to_hears_of_what_is_new_by_itself() {
    assert!(Rhythm::of(DeviceKind::Phone).regular * 4 <= Rhythm::of(DeviceKind::Computer).regular);
    let (computer, phone) = (Computer::new(), Computer::phone_with(Rhythm { regular: Duration::from_millis(100), ..RHYTHM }));
    phone.joins(&computer);
    let unknown = "UPDATE sync_devices SET port=NULL, addresses='[]' WHERE id=?1";
    computer.core.inner.db.with(|c| c.execute(unknown, [&phone.id()])).unwrap();
    computer.writes("Cygne");
    phone.hears_of("Cygne");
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

/// The app is closed, and the system gives it a few seconds: only the sync runs.
#[test]
fn a_look_of_a_closed_app_exchanges_and_leaves_nothing_behind() {
    let (computer, phone) = linked();
    let dir = phone.quits();
    computer.writes("Cygne");
    let core = Computer::core_of(&dir, RHYTHM, HERE, DeviceKind::Phone, None);
    // As a core that just opened: the harness gives it the heartbeat, which the look has to take.
    core.inner.owns_heartbeat.store(false, std::sync::atomic::Ordering::SeqCst);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(async {
        core.start_sync_only();
        core.device_sync_wake();
        let end = Instant::now() + LONG;
        while core.list_memos(&MemoFilter::default()).unwrap().is_empty() {
            assert!(Instant::now() < end, "it heard of it");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        core.device_sync_sleep(LONG);
        assert!(core.stop_sync_only(LONG).await);
    });
    // The app that starts next finds nobody at work.
    assert_eq!(core.inner.db.other_heartbeat_owner().unwrap(), None);
    assert!(core.inner.live.lock().unwrap().is_none(), "no listening was started");
}

#[test]
fn the_first_link_waits_for_the_user_to_answer_the_system() {
    let phone = Computer::phone();
    let service = &phone.core.inner.device_sync;
    // Refused by the system twice, then allowed.
    let tried = |is_first| {
        let mut times = 0;
        let got = service.answered(is_first, || {
            times += 1;
            if times < 3 { Err(DirectError::Unreachable.into()) } else { Ok(()) }
        });
        (times, got.is_ok())
    };
    assert_eq!(tried(true), (1, false), "a system that asks nothing");
    phone.core.device_sync_waits_for_an_answer(LONG);
    assert_eq!(tried(true), (3, true));
    assert_eq!(tried(false), (1, false), "answered long ago");
    // Another refusal is said at once.
    let mut times = 0;
    let gone = service.answered(true, || -> anyhow::Result<()> {
        times += 1;
        Err(DirectError::CodeGone.into())
    });
    assert_eq!((times, DirectError::find(&gone.unwrap_err())), (1, Some(DirectError::CodeGone)));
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

/// No phone runs Windows, where nothing here gives the number of another process.
#[cfg(unix)]
#[test]
fn a_phone_opened_again_at_once_syncs() {
    use crate::core::{Core, CoreOptions};
    use crate::db::Db;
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

/// A finished meeting where `said` was said; the second sentence is an aside.
fn holds_a_meeting(on: &Computer, id: &str, said: [&str; 2]) {
    let at = "2026-12-01T09:30:00+01:00";
    let db = on.core.db();
    let meeting = Meeting {
        id: id.into(),
        title: Some(format!("Point {}", said[0])),
        title_source: Some("user".into()),
        started_at: at.into(),
        ended_at: Some("2026-12-01T10:00:00+01:00".into()),
        status: "live".into(),
        confidential: false,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id: None,
    };
    db.insert_meeting(&meeting).unwrap();
    for (n, text) in said.iter().enumerate() {
        let sentence = NewSegment {
            meeting_id: id.into(),
            ts: at.into(),
            t0: Some(f64::from(u8::try_from(n).unwrap()) * 5.0),
            t1: Some(f64::from(u8::try_from(n).unwrap()) * 5.0 + 4.0),
            channel: "me".into(),
            speaker: "Moi".into(),
            text: (*text).into(),
            private: n == 1,
            is_echo: false,
        };
        db.insert_segment(&sentence).unwrap();
    }
}

fn is_over(on: &Computer, id: &str) {
    on.core.db().set_meeting_status(id, "done").unwrap();
}

/// Every file of a data folder, searched as bytes.
fn holds(of: &Computer, word: &str) -> bool {
    fn within(dir: &std::path::Path, word: &[u8]) -> bool {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .any(|p| if p.is_dir() { within(&p, word) } else { std::fs::read(&p).is_ok_and(|b| b.windows(word.len()).any(|w| w == word)) })
    }
    within(of.dir.path(), word.as_bytes())
}

/// Read from what goes out, before it is deflated and encrypted, and from what the computer then holds.
#[test]
fn nothing_confidential_and_no_sound_leaves_a_phone() {
    let computer = Computer::new();
    let phone = Computer::phone();
    sent::keep();
    let note = |title: &str, project: Option<i64>, confidential: bool| {
        let input = MemoInput {
            title: Some(title.into()),
            body: Some(format!("{title} corps")),
            project_id: Some(project),
            confidential: Some(confidential),
            ..Default::default()
        };
        phone.core.create_memo(input).unwrap().id
    };
    // What may leave, so that the search is known to find.
    let open = note("ouverte-tanagra", None, false);
    // What may not, before the two are linked…
    let hidden = note("secrete-tanagra", None, true);
    phone.core.add_memo_file(hidden, "plan-tanagra.txt", &STANDARD.encode("contenu-tanagra")).unwrap();
    let private = phone.core.create_project("Projet-tanagra").unwrap().project.id;
    phone.core.set_project_settings(private, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    phone.core.create_memo_folder("dossier-tanagra", None, Some(private)).unwrap();
    note("rangee-tanagra", Some(private), false);
    holds_a_meeting(&phone, "2026-12-01-0930-ouverte", ["reunion-ouverte-tanagra", "aparte-tanagra"]);
    is_over(&phone, "2026-12-01-0930-ouverte");
    holds_a_meeting(&phone, "2026-12-01-0930-secrete", ["reunion-secrete-tanagra", "autre-tanagra"]);
    phone.core.set_confidential("2026-12-01-0930-secrete", true).unwrap();
    is_over(&phone, "2026-12-01-0930-secrete");
    // … the sound of a meeting that does leave…
    let sound = crate::paths::audio_dir().join("2026-12-01-0930-ouverte.wav");
    std::fs::create_dir_all(sound.parent().unwrap()).unwrap();
    std::fs::write(&sound, "son-tanagra").unwrap();
    phone.joins(&computer);
    computer.hears_of("ouverte-tanagra");
    until("the meeting came", || holds(&computer, "reunion-ouverte-tanagra"));
    // … nor once they are: a note the computer has, locked, then written in.
    phone.core.update_memo(open, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    phone.core.update_memo(open, MemoInput { body: Some("tapee-sous-verrou-tanagra".into()), ..Default::default() }).unwrap();
    let after = phone.writes("ensuite-tanagra");
    computer.hears_of("ensuite-tanagra");
    phone.core.update_memo(after, MemoInput { body: Some("fin-tanagra".into()), ..Default::default() }).unwrap();
    until("the last words came", || holds(&computer, "fin-tanagra"));

    for word in ["ouverte-tanagra corps", "reunion-ouverte-tanagra", "fin-tanagra"] {
        assert!(sent::has(word), "« {word} » was not seen leaving: the search proves nothing");
    }
    let kept = [
        "secrete-tanagra",
        "plan-tanagra",
        "contenu-tanagra",
        "Projet-tanagra",
        "dossier-tanagra",
        "rangee-tanagra",
        "reunion-secrete-tanagra",
        "autre-tanagra",
        "aparte-tanagra",
        "son-tanagra",
        "tapee-sous-verrou-tanagra",
    ];
    for word in kept {
        assert!(!sent::has(word), "« {word} » left the phone");
        assert!(!holds(&computer, word), "« {word} » is on the computer");
    }
    until("what was locked on the phone is locked on the computer", || locked(&computer).contains(&"ouverte-tanagra".to_string()));
}

/// The titles of the confidential notes of a device.
fn locked(on: &Computer) -> Vec<String> {
    let notes = on.core.list_memos(&MemoFilter::default()).unwrap();
    notes.into_iter().filter(|m| m.confidential).map(|m| m.title).collect()
}

#[test]
fn what_is_locked_on_the_computer_after_it_came_is_locked_on_the_phone() {
    let (computer, phone) = linked();
    let note = computer.writes("Cygne");
    let project = computer.core.create_project("Brindille").unwrap().project.id;
    computer.core.create_memo(MemoInput { title: Some("Serre".into()), project_id: Some(Some(project)), ..Default::default() }).unwrap();
    holds_a_meeting(&computer, "2026-12-01-0930-cygne", ["Bonjour à tous.", "Entre nous."]);
    is_over(&computer, "2026-12-01-0930-cygne");
    let meetings = || phone.core.db().list_meetings(&MeetingFilter::default()).unwrap();
    until("all came", || phone.titles() == ["Cygne", "Serre"] && meetings().len() == 1);
    assert!(locked(&phone).is_empty() && !meetings()[0].meeting.confidential);

    computer.core.update_memo(note, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    computer.core.set_confidential("2026-12-01-0930-cygne", true).unwrap();
    computer.core.set_project_settings(project, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    until("the note and the project's are locked", || {
        let mut titles = locked(&phone);
        titles.sort();
        titles == ["Cygne", "Serre"]
    });
    until("the meeting is locked", || meetings().iter().all(|m| m.meeting.confidential));
    assert!(phone.core.list_projects(true).unwrap().iter().all(|p| p.project.confidential));
}
