//! The questions put from the watch of a phone, up to the answer read on the wrist: two real cores, and an agent played by the test.

use super::answers_tests::{count, linked, linked_to, run};
use super::tests::{A_WHILE, Computer, LONG, RHYTHM, until};
use super::turns::Rhythm;
use crate::agents::AgentError;
use crate::agents::fake::FakeAgent;
use crate::core::Core;
use crate::db::device_sync::meeting_testing::meeting;
use crate::model::{DeviceSyncAi, DeviceSyncDeviceState};
use crate::outside::{Answerer, Asked, Stands};
use crate::wrist::Inbox;
use crate::wrist::tests::{ID, inbox, join, question, say, send};
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use std::time::Duration;
use std::{slice, thread};

const QUESTION: &str = "Quand est prévue la livraison ?";

fn of(phone: &Computer) -> (&Core, String) {
    let m = meeting(&phone.core.inner.db, "Point Hublot", &["La livraison est prévue lundi."]);
    (&phone.core, m)
}

fn key(meeting: &str) -> String {
    format!("meeting:{meeting}")
}

fn shown(core: &Core, inbox: &Inbox) -> Vec<Asked> {
    core.asked_from_the_wrist(inbox, Timestamp::now()).unwrap()
}

#[track_caller]
fn becomes(core: &Core, inbox: &Inbox, state: Stands) -> Asked {
    until(&format!("the wrist shows {state:?}"), || shown(core, inbox)[..].first().is_some_and(|asked| asked.state == state));
    shown(core, inbox).remove(0)
}

#[test]
fn a_question_said_to_the_watch_is_answered_on_the_wrist() {
    let (computer, phone, _) = linked();
    let ((core, m), (_dir, inbox)) = (of(&phone), inbox());
    let dir = computer.quits();
    say(&inbox, &question(&m));
    send(&inbox, 0);
    let said = core.questions_of_the_watch(&inbox, &join).unwrap().remove(0);
    core.put_question_of_the_watch(&inbox, &said.id, &format!(" {QUESTION}\n")).unwrap();
    let asked = Asked { text: Some(QUESTION.into()), ..Asked::new(ID, key(&m), Stands::Waits) };
    assert_eq!(shown(core, &inbox), slice::from_ref(&asked));

    let (_computer, mut agent) = Computer::back_with_an_agent(&dir);
    let run = run(&mut agent);
    assert!(run.req.prompt.contains(&format!("**Question : {QUESTION}**")), "{}", run.req.prompt);
    assert_eq!(becomes(core, &inbox, Stands::Runs), Asked { state: Stands::Runs, ..asked.clone() });
    run.answer("TL;DR: **Lundi.**\n\nSources : [00:00] Sophie ; HUB-12");
    let answered = Asked { state: Stands::Done, answer: Some("Lundi.".into()), at: Some(0), who: Some("Sophie".into()), ..asked };
    assert_eq!(becomes(core, &inbox, Stands::Done), answered);
    // The phone has it with the others of the meeting.
    assert_eq!(core.db().requests(&m).unwrap()[0].answer_md.as_deref(), Some("TL;DR: **Lundi.**\n\nSources : [00:00] Sophie ; HUB-12"));
}

/// It did not hear the answer of the phone, or the app was stopped before it noted that the question had left.
#[test]
fn a_question_that_the_watch_puts_twice_is_put_once() {
    let (_computer, phone, mut agent) = linked();
    let ((core, m), (_dir, inbox)) = (of(&phone), inbox());
    let ask = || core.ask_from_the_wrist(&inbox, ID, &key(&m), QUESTION).unwrap();
    assert!(ask() && ask());
    let first = run(&mut agent);
    say(&inbox, &question(&m));
    send(&inbox, 0);
    core.put_question_of_the_watch(&inbox, ID, QUESTION).unwrap();
    first.answer("Lundi.");
    becomes(core, &inbox, Stands::Done);
    assert!(ask());
    thread::sleep(A_WHILE);
    assert_eq!((count(&phone, "requests"), agent.pending(), shown(core, &inbox).len()), (1, 0, 1));
}

/// The phone was in another room for ten minutes, and people went on talking.
#[test]
fn a_question_is_put_at_the_moment_it_was_said() {
    let (_computer, phone, _agent) = linked();
    let ((core, m), (_dir, inbox)) = (of(&phone), inbox());
    let mut said = question(&m);
    let day = ZonedDateTime::now().checked_sub(SignedDuration::from_mins(11)).unwrap();
    said["stretches"][0]["day"] = khairan_protocol::iso8601(&day).into();
    say(&inbox, &said);
    send(&inbox, 0);
    core.put_question_of_the_watch(&inbox, ID, QUESTION).unwrap();
    let at = day.checked_add(SignedDuration::from_mins(1)).unwrap();
    assert_eq!(core.db().requests(&m).unwrap()[0].created_at, khairan_protocol::iso8601(&at));
}

#[test]
fn nothing_stays_on_the_wrist_of_a_meeting_that_is_locked_while_the_ai_answers() {
    let (_computer, phone, mut agent) = linked();
    let ((core, m), (_dir, inbox)) = (of(&phone), inbox());
    core.ask_from_the_wrist(&inbox, ID, &key(&m), QUESTION).unwrap();
    let run = run(&mut agent);
    becomes(core, &inbox, Stands::Runs);
    core.set_confidential(&m, true).unwrap();
    assert!(shown(core, &inbox).is_empty());
    until("the agent is stopped", || run.abandoned());
    assert!(!core.ask_from_the_wrist(&inbox, "1c7d1f2e-5a3b-4c6d-8e9f-a0b1c2d3e4f5", &key(&m), QUESTION).unwrap());
    assert!(shown(core, &inbox).is_empty() && agent.pending() == 0);
}

#[test]
fn a_question_given_up_on_the_phone_leaves_the_wrist() {
    let (_computer, phone, mut agent) = linked();
    let ((core, m), (_dir, inbox)) = (of(&phone), inbox());
    core.ask_from_the_wrist(&inbox, ID, &key(&m), QUESTION).unwrap();
    let run = run(&mut agent);
    core.cancel_request(ID).unwrap();
    assert!(shown(core, &inbox).is_empty());
    until("the agent is stopped", || run.abandoned());
}

#[test]
fn a_question_that_the_ai_could_not_answer_says_why_on_the_wrist() {
    let (computer, phone, mut agent) = linked();
    let ((core, m), (_dir, inbox)) = (of(&phone), inbox());
    core.ask_from_the_wrist(&inbox, ID, &key(&m), QUESTION).unwrap();
    run(&mut agent).fail(AgentError::TimedOut { agent: "Claude" });
    let asked = becomes(core, &inbox, Stands::None);
    let name = phone.device(&computer.id()).unwrap().name;
    let why = asked.answer.unwrap();
    assert!(why.starts_with(&format!("« {name} » n'a pas pu répondre : ")) && why.ends_with('.'), "{why}");
    assert_eq!(asked.text.as_deref(), Some(QUESTION));
}

/// No watch of Khairan does it: a name is made for each question.
#[test]
fn a_question_is_not_shown_under_the_name_of_another() {
    let (_computer, phone, mut agent) = linked();
    let ((core, m), (_dir, inbox)) = (of(&phone), inbox());
    let other = meeting(&core.inner.db, "Entretien de Noé", &["Noé demande à changer d’équipe."]);
    let asked = core.device_sync_ask(&other, "Que demande Noé ?").unwrap();
    run(&mut agent).answer("Changer d’équipe.");
    core.ask_from_the_wrist(&inbox, &asked.id, &key(&m), QUESTION).unwrap();
    assert!(shown(core, &inbox).is_empty());
}

#[test]
fn a_wrist_is_told_which_computer_answers_and_whether_it_is_there() {
    // What failed is not tried again by itself before the test is over.
    let (computer, phone, _) = linked_to(Computer::phone_with(Rhythm { retry: [Duration::from_hours(1); 6], ..RHYTHM }));
    let told = || phone.core.answerer().unwrap();
    let by = phone.device(&computer.id()).unwrap().name;
    // Of the agent that the test plays.
    let reads = vec![DeviceSyncAi { name: Some("Fake".into()), company: None }];
    until("the computer is there", || told() == Some(Answerer { by: by.clone(), near: true, reads: reads.clone() }));
    assert_eq!(computer.core.answerer().unwrap(), None, "a phone answers nothing");
    let (core, m) = of(&phone);
    let id = computer.id();
    computer.quits();
    core.device_sync_ask(&m, QUESTION).unwrap();
    until("the question did not reach it", || told() == Some(Answerer { by: by.clone(), near: false, reads: reads.clone() }));

    core.device_sync_sleep(LONG);
    let says = |level: i64| {
        core.inner.db.with(|c| c.execute("UPDATE sync_devices SET level=?1 WHERE id=?2", rusqlite::params![level, id])).unwrap();
        told().is_some()
    };
    assert_eq!([4, 5].map(says), [false, true], "an older version answers none");
    core.device_sync_set_direct(false).unwrap();
    assert_eq!(told(), None, "the sync is off");
}

/// A phone whose app is off the screen goes to no computer by itself, and last met this one long ago.
fn in_a_pocket() -> (Computer, Computer, FakeAgent) {
    let (computer, phone, agent) = linked_to(Computer::phone_with(Rhythm { retry: [Duration::from_hours(1); 6], ..RHYTHM }));
    phone.core.device_sync_sleep(LONG);
    last_met_long_ago(&phone);
    (computer, phone, agent)
}

fn last_met_long_ago(phone: &Computer) {
    let written = phone.core.inner.db.with(|c| c.execute("UPDATE sync_peers SET last_at='2020-01-01T00:00:00Z'", [])).unwrap();
    assert_eq!(written, 1);
}

#[test]
fn a_computer_is_held_to_be_there_until_a_question_finds_it_gone() {
    let (computer, phone, _agent) = in_a_pocket();
    let (core, m) = of(&phone);
    let near = || core.answerer().unwrap().unwrap().near;
    assert!(near(), "nobody has looked for it since");
    computer.quits();
    core.device_sync_wake();
    let asked = core.device_sync_ask(&m, QUESTION).unwrap();
    until("the question did not reach it", || !near());
    core.device_sync_sleep(LONG);
    assert!(!near(), "a question still waits for it");
    core.cancel_request(&asked.id).unwrap();
    assert!(near());
}

#[test]
fn a_computer_that_is_there_is_never_said_to_be_gone_while_the_phone_wakes_up_for_a_question() {
    let (_computer, phone, mut agent) = in_a_pocket();
    let (core, m) = of(&phone);
    core.device_sync_wake();
    let asked = core.device_sync_ask(&m, QUESTION).unwrap();
    let is_queued = || core.db().get_request(&asked.id).unwrap().unwrap().status == "queued";
    while is_queued() {
        assert!(core.answerer().unwrap().unwrap().near);
    }
    run(&mut agent).answer("Lundi.");
}

#[test]
fn a_computer_that_has_just_answered_is_there_before_that_is_written() {
    let (_computer, phone, _agent) = in_a_pocket();
    let core = &phone.core;
    core.device_sync_wake();
    until("the two met", || core.device_sync_status().unwrap().devices[0].state == DeviceSyncDeviceState::UpToDate);
    last_met_long_ago(&phone);
    assert!(core.answerer().unwrap().unwrap().near);
}

#[test]
fn a_phone_that_is_linked_to_nobody_has_no_computer_to_ask() {
    assert_eq!(Computer::phone().core.answerer().unwrap(), None);
}
