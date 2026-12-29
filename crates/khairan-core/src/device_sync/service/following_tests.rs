//! What a phone shows of the meetings its computers listen to, and what the user asks about them: real cores, the phone following
//! by itself.

use super::Network;
use super::answers_tests::{count, device, linked, linked_to, run, shared, speaks};
use super::listening_tests::{listens, stops};
use super::tests::{A_WHILE, Computer, HERE, LONG, RHYTHM, refusal, until};
use super::turns::Rhythm;
use crate::agents::fake::FakeAgent;
use crate::db::NewSegment;
use crate::device_sync::direct::{Address, AddressKind};
use crate::events::CoreEvent;
use crate::model::DeviceSyncElsewhereState::{Away, Listening, Over, Paused};
use crate::model::{DeviceSyncElsewhere, DeviceSyncElsewhereState, MeetingFilter, ProjectSettings, Request};
use jiff::SignedDuration;
use rusqlite::params;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use std::{iter, slice, thread};

const QUESTION: &str = "Quand est prévue la livraison ?";

/// The meeting elsewhere that `phone` shows and that is as `is` says, once there is one.
#[track_caller]
fn shows(phone: &Computer, what: &str, is: impl Fn(&DeviceSyncElsewhere) -> bool) -> DeviceSyncElsewhere {
    let mut found = None;
    until(what, || {
        found = phone.state().elsewhere.into_iter().find(|m| is(m));
        found.is_some()
    });
    found.unwrap()
}

#[track_caller]
fn shows_one(phone: &Computer, state: DeviceSyncElsewhereState) -> DeviceSyncElsewhere {
    shows(phone, &format!("one is {state:?}"), |m| m.state == state)
}

#[track_caller]
fn shows_none(phone: &Computer) {
    until("none is shown", || phone.state().elsewhere.is_empty());
}

fn ask(phone: &Computer, there: &DeviceSyncElsewhere, text: &str) -> String {
    phone.core.device_sync_ask_elsewhere(&there.meeting, text).unwrap().id
}

fn status(phone: &Computer, id: &str) -> String {
    phone.core.inner.db.get_request(id).unwrap().unwrap().status
}

/// Somebody says `text` in the meeting `id`, that `c` listens to.
fn say(c: &Computer, id: &str, text: &str) {
    let s = NewSegment {
        meeting_id: id.into(),
        ts: crate::db::utc_in(0),
        t0: Some(312.0),
        t1: Some(316.0),
        channel: "me".into(),
        speaker: "Moi".into(),
        text: text.into(),
        private: false,
        is_echo: false,
    };
    c.core.inner.db.insert_segment(&s).unwrap();
}

#[test]
fn a_phone_shows_what_its_computer_listens_to_until_it_comes() {
    let (computer, phone, _agent) = linked();
    let hublot = computer.core.create_project("Hublot").unwrap().project.id;
    until("the project is on the phone", || count(&phone, "projects") == 1);
    assert!(phone.state().elsewhere.is_empty());
    let mut told = phone.core.subscribe();
    let id = listens(&computer, "Point client Hublot");
    let shown = shows_one(&phone, Listening);
    let ago = jiff::Timestamp::now().duration_since(shown.started_at.parse().unwrap()).as_secs();
    assert!((118..180).contains(&ago), "{ago}");
    let first = DeviceSyncElsewhere {
        meeting: shown.meeting.clone(),
        device: computer.id(),
        title: "Point client Hublot".into(),
        project_id: None,
        call_app: Some("teams".into()),
        started_at: shown.started_at.clone(),
        state: Listening,
        heard_at: None,
        asked: 0,
        here: None,
    };
    assert_eq!(shown, first);
    until("the interface is told", || {
        iter::from_fn(|| told.try_recv().ok()).any(|e| matches!(e, CoreEvent::DeviceSync(s) if s.elsewhere == [first.clone()]))
    });

    computer.core.inner.set_live_state(|s| s.state = "paused".into());
    computer.core.rename_meeting(&id, "Point Hublot").unwrap();
    computer.core.set_meeting_project(&id, Some(hublot)).unwrap();
    let project = phone.core.list_projects(false).unwrap().remove(0).project.id;
    let now =
        shows(&phone, "all of it is on the phone", |m| (m.state, m.title.as_str()) == (Paused, "Point Hublot") && m.project_id.is_some());
    assert_eq!(now, DeviceSyncElsewhere { title: "Point Hublot".into(), project_id: Some(project), state: Paused, ..first });

    // Its text comes once it is over, and nothing was written of it before.
    assert_eq!((count(&phone, "meetings"), count(&phone, "meetings_elsewhere")), (0, 0));
    say(&computer, &id, "La livraison est prévue lundi.");
    stops(&computer, &id);
    let over = shows(&phone, "it is over, and here", |m| m.state == Over && m.here.is_some());
    let here = phone.core.inner.db.list_meetings(&MeetingFilter::default()).unwrap().remove(0).meeting;
    assert_eq!((over.here, over.project_id, over.meeting), (Some(here.id.clone()), Some(project), now.meeting));
    // The user throws it away: nothing is waited for any more.
    phone.core.trash_meeting(&here.id).unwrap();
    shows_none(&phone);
}

#[test]
fn what_turns_confidential_is_shown_no_longer_and_what_was_asked_goes() {
    let (computer, phone, mut agent) = linked();
    let id = listens(&computer, "Atelier Cygne");
    let there = shows_one(&phone, Listening);
    let questions = || phone.core.device_sync_questions_elsewhere().unwrap();
    assert!(questions().is_empty());
    let asked = ask(&phone, &there, QUESTION);
    run(&mut agent).answer("Lundi.");
    until("it is answered", || phone.core.device_sync_asked_elsewhere(&there.meeting).unwrap()[0].status == "done");
    assert_eq!(shows_one(&phone, Listening).asked, 1);
    assert_eq!(questions(), [(asked, there.meeting)].into());
    computer.core.set_confidential(&id, true).unwrap();
    shows_none(&phone);
    assert_eq!((count(&phone, "requests"), count(&phone, "meetings_elsewhere")), (0, 0));
    assert!(questions().is_empty());
    stops(&computer, &id);

    // Nothing was asked about this one.
    let id = listens(&computer, "Atelier Brindille");
    shows_one(&phone, Listening);
    computer.core.set_confidential(&id, true).unwrap();
    shows_none(&phone);
    stops(&computer, &id);

    // The project is locked on the phone: what the user hides there is not asked about from there.
    let hublot = phone.core.create_project("Hublot").unwrap().project.id;
    until("the project is on the computer", || count(&computer, "projects") == 1);
    let there = computer.core.list_projects(false).unwrap().remove(0).project.id;
    let id = listens(&computer, "Point client Hublot");
    computer.core.set_meeting_project(&id, Some(there)).unwrap();
    let there = shows(&phone, "its project is known", |m| m.project_id == Some(hublot));
    ask(&phone, &there, QUESTION);
    assert_eq!(questions().len(), 1);
    phone.core.set_project_settings(hublot, &ProjectSettings { confidential: true, ..ProjectSettings::default() }).unwrap();
    assert!(phone.state().elsewhere.is_empty() && questions().is_empty());
}

/// The user no longer agrees that an AI reads what they ask of it.
#[test]
fn what_was_asked_is_taken_back_and_the_meeting_still_shown() {
    let (computer, phone, mut agent) = linked();
    listens(&computer, "Atelier Cygne");
    let there = shows_one(&phone, Listening);
    let asked = ask(&phone, &there, QUESTION);
    let under_way = run(&mut agent);
    assert_eq!(shows_one(&phone, Listening).asked, 1);
    phone.core.device_sync_take_back_all().unwrap();
    assert_eq!(status(&phone, &asked), "cancelled");
    until("the computer stops", || under_way.abandoned());
    assert_eq!(shows_one(&phone, Listening).asked, 0);
}

/// The phone keeps the last few in mind only, and what was asked is about an older one.
#[test]
fn what_was_asked_about_an_older_one_goes_too() {
    let (computer, phone, _agent) = linked();
    let id = listens(&computer, "Atelier Cygne");
    let old = shows_one(&phone, Listening).meeting;
    ask(&phone, &shows_one(&phone, Listening), QUESTION);
    for title in ["Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi"] {
        listens(&computer, title);
        shows(&phone, title, |m| m.title == title && m.state == Listening);
    }
    let shown = phone.state().elsewhere;
    assert!(shown.len() == 7 && shown.iter().any(|m| m.meeting == old && m.asked == 1), "{shown:?}");
    computer.core.set_confidential(&id, true).unwrap();
    until("it is forgotten", || phone.state().elsewhere.iter().all(|m| m.meeting != old));
    assert_eq!((count(&phone, "requests"), count(&phone, "meetings_elsewhere")), (0, 0));
}

/// The user knows at once, and not when the last word of the computer is old, nor when this phone would go to it again.
#[test]
fn a_computer_that_is_gone_is_away_at_once_and_back_as_soon() {
    let mut rhythm = RHYTHM;
    rhythm.retry[1..].fill(LONG);
    let (computer, phone, _agent) = linked_to(Computer::phone_with(rhythm));
    listens(&computer, "Point client Hublot");
    let first = shows_one(&phone, Listening);
    let start = Instant::now();
    computer.core.device_sync_set_direct(false).unwrap();
    let away = shows_one(&phone, Away);
    assert!(phone.device(&computer.id()).unwrap().silent);
    assert!(away.heard_at.as_deref().is_some_and(|at| at >= first.started_at.as_str()), "{away:?}");
    assert_eq!(DeviceSyncElsewhere { state: Listening, heard_at: None, ..away }, first);
    thread::sleep(A_WHILE);
    computer.core.device_sync_set_direct(true).unwrap();
    assert_eq!(shows_one(&phone, Listening), first);
    assert!(start.elapsed() < LONG / 2, "{:?}", start.elapsed());

    // This phone goes to nobody any more.
    phone.core.device_sync_set_direct(false).unwrap();
    assert_eq!(shows_one(&phone, Away).title, first.title);
    phone.core.device_sync_set_direct(true).unwrap();
    assert_eq!(shows_one(&phone, Listening), first);
}

/// The next round of this phone may be seconds away.
#[test]
fn what_a_computer_listens_to_is_told_to_the_interface_at_once() {
    let (computer, phone, _agent) = linked_to(Computer::phone_with(Rhythm { look: LONG, ..RHYTHM }));
    let mut told = phone.core.subscribe();
    let mut hears = |state| {
        let is = |e| matches!(e, CoreEvent::DeviceSync(s) if s.elsewhere.iter().map(|m| m.state).eq([state]));
        until(&format!("one is {state:?}"), || iter::from_fn(|| told.try_recv().ok()).any(is));
    };
    let start = Instant::now();
    listens(&computer, "Point client Hublot");
    hears(Listening);
    computer.core.inner.set_live_state(|s| s.state = "paused".into());
    hears(Paused);
    computer.core.device_sync_set_direct(false).unwrap();
    hears(Away);
    assert!(start.elapsed() < LONG / 2, "{:?}", start.elapsed());
}

#[test]
fn on_another_network_a_computer_is_followed_on_a_new_connection() {
    static HAS_MOVED: AtomicBool = AtomicBool::new(false);
    let addresses = || {
        let value = if HAS_MOVED.load(Ordering::SeqCst) { "::1" } else { "127.0.0.1" };
        vec![Address { kind: AddressKind::Wifi, value: value.into() }]
    };
    let (computer, phone, _agent) = linked_to(Computer::phone_in(Network { addresses, ..HERE }, RHYTHM));
    listens(&computer, "Point client Hublot");
    let first = shows_one(&phone, Listening);
    let way = || phone.core.inner.device_sync.now().follows.way(device(&computer));
    let before = way().unwrap();
    HAS_MOVED.store(true, Ordering::SeqCst);
    until("there is another one", || way().is_some_and(|way| !Arc::ptr_eq(&way, &before)));
    assert!(before.load(Ordering::SeqCst));
    assert_eq!(shows_one(&phone, Listening), first);
    computer.core.inner.set_live_state(|s| s.state = "paused".into());
    shows_one(&phone, Paused);
}

#[test]
fn a_meeting_does_not_blink_each_time_the_app_is_looked_at_again() {
    let (computer, phone, _agent) = linked();
    listens(&computer, "Point client Hublot");
    let first = shows_one(&phone, Listening);
    let mut told = phone.core.subscribe();
    let start = Instant::now();
    for _ in 0..3 {
        phone.core.device_sync_sleep(LONG);
        until("nothing is left open", || phone.core.inner.device_sync.gone.load(Ordering::SeqCst) == 0);
        assert_eq!(phone.state().elsewhere, slice::from_ref(&first));
        phone.core.device_sync_wake();
        until("the phone is back", || phone.core.inner.device_sync.is_open());
    }
    // Nor did a connection that waits keep it awake.
    assert!(start.elapsed() < LONG / 2, "{:?}", start.elapsed());
    computer.core.inner.set_live_state(|s| s.state = "paused".into());
    shows_one(&phone, Paused);
    let told =
        iter::from_fn(|| told.try_recv().ok()).filter_map(|e| if let CoreEvent::DeviceSync(s) = e { Some(s.elsewhere) } else { None });
    let told: Vec<_> = told.collect();
    assert!(!told.is_empty() && told.iter().all(|e| matches!(e.as_slice(), [m] if m.state != Away)), "{told:?}");
}

#[test]
fn what_a_computer_said_long_ago_does_not_hold() {
    let (computer, phone, _agent) = linked();
    listens(&computer, "Point client Hublot");
    let first = shows_one(&phone, Listening);
    // It still listens by then, or not: this phone, that slept, cannot tell.
    phone.core.device_sync_sleep(LONG);
    phone.core.inner.device_sync.now().heard.was_heard_before(SignedDuration::from_hours(2));
    let away = shows_one(&phone, Away);
    assert!(away.heard_at.as_deref().is_some_and(|at| at < first.started_at.as_str()), "{away:?}");
    phone.core.device_sync_wake();
    assert_eq!(shows_one(&phone, Listening), first);
}

/// Nothing is shown of it on a computer, and there is room for a few connections only.
#[test]
fn only_a_phone_follows_and_only_what_says_what_it_listens_to() {
    let (a, b) = Computer::linked();
    listens(&a, "Point client Hublot");
    thread::sleep(A_WHILE);
    assert!(b.state().elsewhere.is_empty());

    let (computer, phone, _agent) = linked();
    phone.core.device_sync_sleep(LONG);
    let is = |level: i64| {
        let says = "UPDATE sync_devices SET level=?1 WHERE id=?2";
        phone.core.inner.db.with(|c| c.execute(says, params![level, computer.id()])).unwrap();
        phone.core.inner.device_sync.group_changed();
    };
    is(4);
    listens(&computer, "Point client Hublot");
    phone.core.device_sync_wake();
    until("the two talk again", || phone.device(&computer.id()).is_some_and(|d| !d.answers && phone.core.inner.device_sync.is_open()));
    thread::sleep(A_WHILE);
    assert!(phone.state().elsewhere.is_empty());
    // It was brought up to date.
    is(5);
    shows_one(&phone, Listening);
}

#[test]
fn a_computer_that_leaves_takes_what_it_said_with_it() {
    let (computer, phone, _agent) = linked();
    listens(&computer, "Point client Hublot");
    shows_one(&phone, Listening);
    let state = phone.core.device_sync_remove_device(&computer.id()).unwrap();
    assert!(state.elsewhere.is_empty());

    let (computer, phone, _agent) = linked();
    listens(&computer, "Point client Hublot");
    shows_one(&phone, Listening);
    let is_forgotten = || phone.core.inner.device_sync.now().heard.listened(device(&computer)).is_none();
    assert!(!is_forgotten() && phone.core.device_sync_leave().unwrap().elsewhere.is_empty());
    until("what it said is forgotten", is_forgotten);
    // In another group, with the same computer: what it says from then on.
    phone.joins(&computer);
    shows_one(&phone, Listening);

    // Taken out from the computer.
    computer.core.device_sync_remove_device(&phone.id()).unwrap();
    shows_none(&phone);
    until("what it said is forgotten", is_forgotten);
}

#[test]
fn a_question_is_put_about_what_is_shown_whether_its_computer_is_there_or_not() {
    let (computer, phone, mut agent) = linked();
    let id = listens(&computer, "Point client Hublot");
    say(&computer, &id, "La livraison est prévue lundi.");
    let there = shows_one(&phone, Listening);
    for nobody_knows in ["0b9d7c1a-52e6-4a0c-9f2b-000000000001", ""] {
        assert_eq!(refusal(phone.core.device_sync_ask_elsewhere(nobody_knows, QUESTION)), "réunion introuvable");
        assert!(phone.core.device_sync_asked_elsewhere(nobody_knows).unwrap().is_empty());
        assert_eq!(phone.core.device_sync_name_of(nobody_knows).unwrap(), None);
    }
    let first = ask(&phone, &there, QUESTION);
    let of_first = run(&mut agent);
    assert!(of_first.req.prompt.contains("La livraison est prévue lundi."), "{}", of_first.req.prompt);
    of_first.answer("TL;DR: Lundi.");
    until("it is answered", || status(&phone, &first) == "done");
    assert_eq!(shows_one(&phone, Listening), DeviceSyncElsewhere { asked: 1, ..there.clone() });

    // The computer quits, and the phone too: what was asked is there, and the next one waits.
    let (of_computer, of_phone) = (computer.quits(), phone.quits());
    let phone = Computer::phone_back(&of_phone);
    let kept = shows_one(&phone, Away);
    assert_eq!((kept.heard_at.as_deref(), kept.asked, kept.meeting.as_str()), (None, 1, there.meeting.as_str()));
    let next = ask(&phone, &kept, "Et le reste ?");
    let asked = phone.core.device_sync_asked_elsewhere(&there.meeting).unwrap();
    assert!(asked.iter().any(|r| r.id == first && r.status == "done") && asked.iter().any(|r| r.id == next && r.status == "queued"));

    let (computer, mut agent) = Computer::back_with_an_agent(&of_computer);
    run(&mut agent).answer("TL;DR: Mardi.");
    until("the next one is answered", || status(&phone, &next) == "done");
    // Khairan closed there: that meeting is over, and comes with what was asked here.
    stops(&computer, &id);
    let here = shows(&phone, "it is here", |m| m.here.is_some()).here.unwrap();
    assert_eq!(count(&phone, "meetings_elsewhere"), 0);
    let asked = phone.core.device_sync_asked_elsewhere(&there.meeting).unwrap();
    let of_here = phone.core.inner.db.requests(&here).unwrap();
    let ids = |all: &[Request]| all.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    assert_eq!((asked.len(), ids(&asked)), (2, ids(&of_here)));
    // They are its own from then on, and both know it by the same name.
    assert!(phone.core.device_sync_questions_elsewhere().unwrap().is_empty());
    assert_eq!(phone.core.device_sync_name_of(&here).unwrap(), Some(there.meeting));
}

/// The user stopped it, it came to the phone, and they have the computer listen to it again: what the phone has is not all.
#[test]
fn a_meeting_that_goes_on_after_it_came_is_asked_about_there() {
    let (computer, phone, mut agent) = linked();
    let (uid, id) = shared(&computer, &phone);
    computer.core.inner.db.with(|c| c.execute("UPDATE meetings SET status='live' WHERE id=?1", [&id])).unwrap();
    let meeting = computer.core.inner.db.get_meeting(&id).unwrap();
    computer.core.inner.set_live_state(|s| (s.state, s.meeting) = ("listening".into(), meeting));
    let there = shows_one(&phone, Listening);
    assert_eq!((there.meeting.as_str(), there.here.is_some()), (uid.as_str(), true));
    say(&computer, &id, "Finalement, la livraison est mardi.");
    for from_the_meeting in [false, true] {
        let asked = if from_the_meeting {
            phone.core.device_sync_ask(there.here.as_deref().unwrap(), QUESTION).unwrap().id
        } else {
            ask(&phone, &there, QUESTION)
        };
        let run = run(&mut agent);
        assert!(run.req.prompt.contains("la livraison est mardi"), "{}", run.req.prompt);
        run.answer("TL;DR: Mardi.");
        until("it is answered", || status(&phone, &asked) == "done");
    }
    assert_eq!(phone.core.device_sync_asked_elsewhere(&uid).unwrap().len(), 2);
}

#[test]
fn two_computers_are_followed_at_once() {
    let (a, phone, _agent) = linked_to(Computer::phone());
    let b = Computer::new();
    speaks(&b, "fr");
    let _agent = FakeAgent::install(&b.core);
    b.joins(&a);
    until("the phone knows both", || phone.is_in_step_with(&b));
    listens(&a, "Point client Hublot");
    listens(&b, "Atelier Verger");
    until("both are shown", || phone.state().elsewhere.iter().filter(|m| m.state == Listening).count() == 2);
    let of = |c: &Computer| phone.state().elsewhere.into_iter().find(|m| m.device == c.id()).unwrap();
    assert_eq!((of(&a).title.as_str(), of(&b).title.as_str()), ("Point client Hublot", "Atelier Verger"));
    // The one that is there comes first.
    a.quits();
    until("one is away", || of_state(&phone) == [Listening, Away]);
}

fn of_state(phone: &Computer) -> Vec<DeviceSyncElsewhereState> {
    phone.state().elsewhere.iter().map(|m| m.state).collect()
}
