//! What a computer listens to, followed from a phone: two real cores.

use super::answers_tests::{count, uid, way};
use super::tests::{A_WHILE, Computer, LONG, RHYTHM, until};
use super::turns::Rhythm;
use crate::db::device_sync::meeting_testing::live;
use crate::device_sync::direct::{self, Following};
use crate::device_sync::listening::{Listened, Listening};
use crate::model::ProjectSettings;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// A computer, and another device linked to it that follows it when the test says so, as a phone does by itself.
fn linked() -> (Computer, Computer) {
    linked_to(RHYTHM)
}

fn linked_to(rhythm: Rhythm) -> (Computer, Computer) {
    let (computer, phone) = (Computer::with(&Arc::new(tempfile::tempdir().unwrap()), rhythm), Computer::new());
    phone.joins(&computer);
    (computer, phone)
}

fn follows(phone: &Computer, computer: &Computer) -> Following {
    let (identity, peer, engine) = way(phone, computer);
    direct::follow(&identity, &peer, &engine, Arc::default()).unwrap().unwrap()
}

/// `c` starts to listen to a meeting called `title`: its number there.
pub(super) fn listens(c: &Computer, title: &str) -> String {
    let inner = &c.core.inner;
    let id = live(&inner.db, Some(title));
    let meeting = inner.db.get_meeting(&id).unwrap();
    inner.set_live_state(|s| (s.state, s.meeting) = ("listening".into(), meeting));
    id
}

/// `c` listens no longer to the meeting `id`: it is still the last one, and no summary is written.
pub(super) fn stops(c: &Computer, id: &str) {
    let inner = &c.core.inner;
    inner.set_live_state(|s| s.state = "processing".into());
    inner.db.with(|c| c.execute("UPDATE meetings SET status='done' WHERE id=?1", [id])).unwrap();
}

/// What the phone hears, that waits, when `change` happens on the computer. At once, or the test ends in a failure.
#[track_caller]
fn hears(following: &mut Following, about: &[&str], change: impl FnOnce()) -> Listening {
    let start = Instant::now();
    let heard = thread::scope(|s| {
        let waiting = s.spawn(|| following.next(named(about)));
        thread::sleep(Duration::from_millis(50));
        assert!(!waiting.is_finished(), "nothing changed yet");
        change();
        waiting.join().unwrap()
    });
    assert!(start.elapsed() < LONG / 2, "{:?}", start.elapsed());
    heard.unwrap()
}

fn named(about: &[&str]) -> Vec<String> {
    about.iter().map(|uid| (*uid).to_string()).collect()
}

/// As the one that waits hears it: the time that goes by is not looked at.
fn said(listening: Listening) -> Option<Listened> {
    assert!(listening.gone.is_empty());
    listening.meeting.map(|m| Listened { seconds: 0, ..m })
}

/// Something done on a computer, and what it changes in what it says.
type Change<'a> = (&'a dyn Fn(), &'a dyn Fn(&mut Listened));

#[test]
fn a_phone_hears_at_once_what_a_computer_listens_to() {
    let (computer, phone) = linked();
    let hublot = computer.core.create_project("Hublot").unwrap().project.id;
    until("the project is on the phone", || count(&phone, "projects") == 1);
    let mut following = follows(&phone, &computer);
    assert!(following.next(vec![]).unwrap() == Listening::default());

    let mut id = String::new();
    let mut now = said(hears(&mut following, &[], || id = listens(&computer, "Point client Hublot"))).unwrap();
    assert_eq!(
        (now.title.as_str(), now.app.as_deref(), now.project.as_ref(), now.paused),
        ("Point client Hublot", Some("teams"), None, false)
    );
    let changes: [Change<'_>; 4] = [
        (&|| computer.core.inner.set_live_state(|s| s.state = "paused".into()), &|m| m.paused = true),
        (&|| computer.core.rename_meeting(&id, "Point Hublot").unwrap(), &|m| m.title = "Point Hublot".into()),
        (&|| computer.core.set_meeting_project(&id, Some(hublot)).unwrap(), &|m| {
            m.project = Some(uid(&computer, "project", &hublot.to_string()));
        }),
        // Nothing tells that what is said now is an aside.
        (&|| computer.core.inner.set_live_state(|s| (s.state, s.aside) = ("listening".into(), true)), &|m| m.paused = false),
    ];
    for (change, is_said) in changes {
        is_said(&mut now);
        assert!(said(hears(&mut following, &[], change)) == Some(now.clone()));
    }
    // One that comes hears at once, whoever else was told.
    assert!(said(follows(&phone, &computer).next(vec![]).unwrap()) == Some(now.clone()));

    // It is over: it comes to the phone, and nobody says that it will not.
    let mut following = follows(&phone, &computer);
    following.next(vec![]).unwrap();
    assert!(said(hears(&mut following, &[&now.uid], || stops(&computer, &id))).is_none());
    until("the meeting is on the phone", || phone.core.inner.db.sync_asked_about(Some(&now.uid), None).unwrap().0.is_some());
    assert!(follows(&phone, &computer).next(named(&[&now.uid])).unwrap() == Listening::default());
}

#[test]
fn what_turns_confidential_is_heard_of_no_longer() {
    let (computer, phone) = linked();
    let hublot = computer.core.create_project("Hublot").unwrap().project.id;
    let secret = ProjectSettings { confidential: true, ..ProjectSettings::default() };
    let mut following = follows(&phone, &computer);
    for by_its_project in [false, true] {
        let id = listens(&computer, "Atelier Cygne");
        computer.core.set_meeting_project(&id, by_its_project.then_some(hublot)).unwrap();
        let of_it = until_said(&mut following);
        let gone = hears(&mut following, &[&of_it], || {
            if by_its_project {
                computer.core.set_project_settings(hublot, &secret).unwrap();
            } else {
                computer.core.set_confidential(&id, true).unwrap();
            }
        });
        assert!(gone == Listening { meeting: None, gone: vec![of_it] });
        stops(&computer, &id);
    }
    // Confidential from the start: that this computer listens is not said.
    let id = listens(&computer, "Atelier Verger");
    computer.core.set_confidential(&id, true).unwrap();
    assert!(follows(&phone, &computer).next(vec![]).unwrap() == Listening::default());
}

/// The name of the meeting that is listened to, once it is heard of.
fn until_said(following: &mut Following) -> String {
    loop {
        if let Some(m) = following.next(vec![]).unwrap().meeting {
            return m.uid;
        }
    }
}

#[test]
fn one_with_nothing_in_it_will_not_come() {
    let (computer, phone) = linked();
    let mut following = follows(&phone, &computer);
    let id = listens(&computer, "Atelier");
    // Nobody typed its title: a meeting called so is one that the user would look for.
    computer.core.inner.db.with(|c| c.execute("UPDATE meetings SET title=NULL, title_source=NULL", [])).unwrap();
    let of_it = until_said(&mut following);
    stops(&computer, &id);
    let start = Instant::now();
    let gone = loop {
        let heard = following.next(named(&[&of_it])).unwrap();
        assert!(heard.meeting.is_none());
        if !heard.gone.is_empty() {
            break heard.gone;
        }
    };
    assert_eq!(gone, [of_it]);
    assert!(start.elapsed() < LONG / 2);
}

#[test]
fn a_phone_that_comes_back_takes_the_place_of_the_connection_it_had() {
    let (computer, phone) = linked();
    let (mut first, mut second) = (follows(&phone, &computer), follows(&phone, &computer));
    first.next(vec![]).unwrap();
    let start = Instant::now();
    thread::scope(|s| {
        let waiting = s.spawn(|| first.next(vec![]));
        thread::sleep(Duration::from_millis(50));
        second.next(vec![]).unwrap();
        assert!(waiting.join().unwrap().is_err());
    });
    assert!(start.elapsed() < LONG / 2);
    assert!(hears(&mut second, &[], || drop(listens(&computer, "Hublot"))).meeting.is_some());
}

#[test]
fn nobody_waits_once_the_ways_are_closed_or_the_phone_is_taken_out() {
    for is_taken_out in [true, false] {
        let (computer, phone) = linked();
        let mut following = follows(&phone, &computer);
        following.next(vec![]).unwrap();
        let start = Instant::now();
        thread::scope(|s| {
            let waiting = s.spawn(|| following.next(vec![]));
            thread::sleep(Duration::from_millis(50));
            if is_taken_out {
                computer.core.device_sync_remove_device(&phone.id()).unwrap();
            } else {
                computer.core.device_sync_set_direct(false).unwrap();
            }
            listens(&computer, "Hublot");
            assert!(waiting.join().unwrap().is_err());
        });
        assert!(start.elapsed() < LONG / 2);
    }
}

#[test]
fn a_phone_hears_after_a_while_that_nothing_changed() {
    let (computer, phone) = linked_to(Rhythm { news: Duration::from_millis(30), ..RHYTHM });
    listens(&computer, "Hublot");
    let mut following = follows(&phone, &computer);
    let first = following.next(vec![]).unwrap();
    let again = following.next(vec![]).unwrap();
    assert!(!again.is_news(&first) && first.meeting.is_some());
    // The time goes by.
    computer.core.inner.db.with(|c| c.execute("UPDATE meetings SET started_at='2026-05-04T09:12:00+02:00'", [])).unwrap();
    thread::sleep(A_WHILE);
    following.next(vec![]).unwrap();
    assert!(following.next(vec![]).unwrap().meeting.unwrap().seconds > first.meeting.unwrap().seconds + 3_600);
}
