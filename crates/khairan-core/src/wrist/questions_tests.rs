//! The questions of a watch, on a phone that is linked to nobody. What a computer makes of them is in
//! `device_sync/service/wrist_tests.rs`. Made-up data only.

use super::super::tests::{ID, head, inbox, join, question, say, send};
use super::*;
use crate::core::{CoreOptions, DeviceKind};
use crate::db::Db;
use crate::db::device_sync::meeting_testing::meeting;
use crate::db::device_sync::testing::lock_project;
use jiff::SignedDuration;
use serde_json::json;

fn phone() -> (Core, String) {
    let core = Core::new(Db::open_in_memory().unwrap(), CoreOptions { device: DeviceKind::Phone, ..Default::default() }).unwrap();
    let m = meeting(&core.inner.db, "Point Hublot", &["La livraison est prévue lundi."]);
    (core, m)
}

fn key(meeting: &str) -> String {
    format!("meeting:{meeting}")
}

fn shown(core: &Core, inbox: &Inbox) -> Vec<Asked> {
    core.asked_from_the_wrist(inbox, Timestamp::now()).unwrap()
}

fn spoken(core: &Core, inbox: &Inbox) -> Vec<Said> {
    core.questions_of_the_watch(inbox, &join).unwrap()
}

#[test]
fn a_question_in_which_nothing_was_heard_is_said_so_and_goes_to_nobody() {
    let ((core, m), (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &question(&m));
    assert!(spoken(&core, &inbox).is_empty() && shown(&core, &inbox).is_empty(), "the watch still sends it");
    send(&inbox, 0);
    let said = spoken(&core, &inbox).remove(0);
    assert!(said.id == ID && said.file.is_file());
    assert_eq!(shown(&core, &inbox), [Asked::new(ID, key(&m), Stands::Writes)]);

    core.put_question_of_the_watch(&inbox, ID, " \n").unwrap();
    assert_eq!(shown(&core, &inbox), [Asked::new(ID, key(&m), Stands::Nothing)]);
    assert!(!said.file.exists() && core.db().requests(&m).unwrap().is_empty());
    // Sent again: the watch did not hear the answer.
    assert!(send(&inbox, 0).all && say(&inbox, &question(&m)).all);
    assert!(spoken(&core, &inbox).is_empty() && core.put_question_of_the_watch(&inbox, ID, "Encore").is_err());
}

#[test]
fn a_question_that_goes_to_nobody_says_why() {
    let ((core, m), (_dir, inbox)) = (phone(), inbox());
    assert!(!core.ask_from_the_wrist(&inbox, ID, &key(&m), "Qui prévient Karim ?").unwrap());
    let why = |why: &str| Asked { answer: Some(why.into()), ..Asked::new(ID, key(&m), Stands::None) };
    assert_eq!(shown(&core, &inbox), [why("La synchronisation est arrêtée.")]);
    say(&inbox, &question(&m));
    send(&inbox, 0);
    core.leave_question_of_the_watch(&inbox, ID, "posez la première sur le téléphone").unwrap();
    assert_eq!(shown(&core, &inbox), [why("Posez la première sur le téléphone.")], "said once, whatever became of it before");
    assert!(spoken(&core, &inbox).is_empty());
}

#[test]
fn what_the_core_says_of_a_failure_is_in_the_language_of_the_phone() {
    let ((core, m), (_dir, inbox)) = (phone(), inbox());
    let mut s = core.settings();
    s.profile.language = "en".into();
    core.save_settings(s).unwrap();
    let asked = json!({
        "id": ID, "meeting_id": m, "created_at": "2026-12-25T14:24:00+01:00", "origin": "text", "intent": "search", "tier": "search",
        "query": "Who tells Karim?", "status": "error", "error": "la synchronisation est arrêtée", "tools_used": [],
    });
    core.db().insert_request(&serde_json::from_value(asked).unwrap()).unwrap();
    inbox.remember(Put { id: ID.into(), meeting: m.clone(), at: Timestamp::now().as_second(), lost: None }).unwrap();
    assert_eq!(shown(&core, &inbox)[0].answer.as_deref(), Some("The sync is off."));
}

#[test]
fn nothing_is_written_of_a_question_about_what_became_confidential() {
    let ((core, m), (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &question(&m));
    send(&inbox, 0);
    let said = spoken(&core, &inbox).remove(0);
    let project = core.create_project("Verrous").unwrap().project.id;
    core.set_meeting_project(&m, Some(project)).unwrap();
    lock_project(&core.inner.db, project, true);
    assert!(shown(&core, &inbox).is_empty() && spoken(&core, &inbox).is_empty());
    assert!(!inbox.dir(ID).join("0.aac").exists() && !said.file.exists(), "its sound is erased");
    assert!(send(&inbox, 0).all, "and the watch erases its own");
    // It was put before.
    core.ask_from_the_wrist(&inbox, ID, &key(&m), "Qui prévient Karim ?").unwrap();
    assert!(shown(&core, &inbox).is_empty());
}

#[test]
fn a_question_is_about_a_meeting_of_this_phone() {
    let ((core, m), (_dir, inbox)) = (phone(), inbox());
    for (n, other) in ["meeting:", "meeting:gone", "secret:2026-12-25", "event:12"].into_iter().enumerate() {
        let id = format!("0000000{n}{}", &ID[8..]);
        let mut said = question(&m);
        (said["id"], said["key"]) = (json!(id), json!(other));
        say(&inbox, &said);
    }
    assert!(spoken(&core, &inbox).is_empty() && inbox.questions().is_empty());
    assert!(core.ask_from_the_wrist(&inbox, ID, "secret:2026-12-25", "Qui ?").is_err());
    assert!(core.ask_from_the_wrist(&inbox, "../../elsewhere", &key(&m), "Qui ?").is_err());
    assert!(inbox.put().is_empty());
}

#[test]
fn a_question_is_neither_a_meeting_nor_a_note() {
    let ((core, m), (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &question(&m));
    send(&inbox, 0);
    assert!(core.take_in_wrist(&inbox, &join).unwrap().is_empty());
    assert_eq!(core.db().list_meetings(&crate::model::MeetingFilter::default()).unwrap().len(), 1);
    assert_eq!(core.notes_of_the_watch(&inbox, &join).unwrap(), (vec![], 0));
    assert_eq!(spoken(&core, &inbox).len(), 1);

    let (_dir, inbox) = self::inbox();
    let mut planned = head(1, 1, true);
    planned["key"] = json!(key(&m));
    say(&inbox, &planned);
    assert!(core.put_question_of_the_watch(&inbox, ID, "Qui prévient Karim ?").is_err());
}

/// The app was stopped before it noted that the question had left: its sound is still there.
#[test]
fn a_question_is_on_the_wrist_once() {
    let ((core, m), (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &question(&m));
    send(&inbox, 0);
    core.ask_from_the_wrist(&inbox, ID, &key(&m), "Qui prévient Karim ?").unwrap();
    assert_eq!(shown(&core, &inbox), [Asked::new(ID, key(&m), Stands::Writes)]);
}

#[test]
fn a_wrist_shows_the_last_three_of_a_day() {
    let ((core, m), (_dir, inbox)) = (phone(), inbox());
    let now = Timestamp::now();
    for n in 0..50 {
        inbox.remember(Put { id: n.to_string(), meeting: m.clone(), at: now.as_second(), lost: Some(String::new()) }).unwrap();
    }
    let ids = |all: Vec<Asked>| all.into_iter().map(|a| a.id).collect::<Vec<_>>();
    assert_eq!(ids(shown(&core, &inbox)), ["49", "48", "47"]);
    assert!(inbox.put().len() == KEPT && inbox.has_question("49") && !inbox.has_question("9"));
    let next = now.checked_add(SignedDuration::from_hours(24)).unwrap();
    assert!(core.asked_from_the_wrist(&inbox, next).unwrap().is_empty());
}

#[test]
fn a_watch_whose_clock_is_ahead_says_nothing_tomorrow() {
    let (_dir, inbox) = inbox();
    let mut said = question("m");
    let ahead = ZonedDateTime::now().checked_add(SignedDuration::from_hours(5)).unwrap();
    said["stretches"][0]["day"] = khairan_protocol::iso8601(&ahead).into();
    say(&inbox, &said);
    assert!(inbox.spoken(ID).unwrap().at <= ZonedDateTime::now());
}
