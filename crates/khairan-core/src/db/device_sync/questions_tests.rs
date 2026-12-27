//! The questions of a phone, in its database: they wait there for a computer, and nothing goes that an AI may not read.

use super::asks_tests::{computer_and_phone, has_level, in_touch, is_a_phone};
use super::meeting_testing::meeting;
use super::questions::{LEVEL, Put, Questions};
use super::testing::*;
use crate::db::Db;
use crate::model::Request;

/// A computer that answers questions, and a phone.
pub(super) fn answering() -> (Device, Device) {
    let (computer, phone) = computer_and_phone();
    has_level(&phone, &computer, Some(LEVEL));
    (computer, phone)
}

pub(super) fn why(r: anyhow::Result<Request>) -> String {
    r.err().unwrap().to_string()
}

/// The question `id`, that `of` has.
pub(super) fn put(id: &str, of: Option<&Device>, is_open: bool) -> Put {
    Put { id: id.into(), of: of.map(|d| d.id), is_open, there: None }
}

/// What the computers are to hear of.
pub(super) fn waiting(phone: &Db) -> Vec<Put> {
    phone.sync_questions().unwrap().map(|q| q.put).unwrap_or_default()
}

/// The question goes to `to`, with what was just read of its meeting.
pub(super) fn goes(phone: &Db, id: &str, to: &Device) -> bool {
    phone.sync_question_goes(id, to.id, phone.notes_rev().unwrap()).unwrap()
}

pub(super) fn answer(phone: &Db, id: &str, text: &str) -> bool {
    phone.finish_request(id, "done", Some(text), Some(text), &[], None).unwrap()
}

/// The answers of the meeting `id` that may be sent to an AI again.
fn sent_again(phone: &Db, id: &str) -> Vec<String> {
    let mut answers: Vec<_> = phone.replayable_requests(id).unwrap().into_iter().filter_map(|r| r.answer_md).collect();
    answers.sort_unstable();
    answers
}

#[test]
fn a_question_is_a_request_of_its_meeting_that_waits_for_a_computer() {
    let (computer, phone) = answering();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    assert_eq!(phone.sync_questions().unwrap(), None);
    let r = phone.sync_ask(&m, "  Qui prévient Karim ? ").unwrap();
    assert_eq!(
        (r.query.as_str(), r.status.as_str(), r.origin.as_str(), r.intent.as_str()),
        ("Qui prévient Karim ?", "queued", "text", "search")
    );
    let requests = phone.requests(&m).unwrap();
    assert_eq!(requests.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), [r.id.as_str()]);
    assert_eq!(
        phone.sync_questions().unwrap(),
        Some(Questions { put: vec![put(&r.id, None, true)], computers: vec![computer.id], nobody: None })
    );
    // No AI of this phone is asked.
    assert_eq!(count(&phone, "jobs"), 0);
    // It is nobody else's.
    sync(&computer, &phone);
    assert_eq!(count(&computer, "requests"), 0);

    assert!(goes(&phone, &r.id, &computer));
    assert_eq!(waiting(&phone), [put(&r.id, Some(&computer), true)]);
    assert!(answer(&phone, &r.id, "Inès."));
    assert_eq!(waiting(&phone), [put(&r.id, Some(&computer), false)], "the computer still keeps the answer");
    phone.sync_question_told(&r.id, computer.id).unwrap();
    assert_eq!(phone.sync_questions().unwrap(), None);
}

#[test]
fn a_question_nobody_can_answer_is_refused_at_once() {
    let (computer, phone) = answering();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    assert_eq!(why(phone.sync_ask(&m, " \n")), "la demande est vide");
    assert_eq!(why(phone.sync_ask(&m, &"é".repeat(2001))), "question trop longue (2000 caractères au plus)");
    assert_eq!(why(phone.sync_ask("ailleurs", "Et la suite ?")), "réunion introuvable");
    // A version that does not answer them yet; one that said nothing of itself was just linked.
    let too_old = "mettez à jour Khairan sur « Ordinateur 1 » : sa version ne répond pas encore aux questions posées d'un autre appareil";
    has_level(&phone, &computer, Some(LEVEL - 1));
    assert_eq!(why(phone.sync_ask(&m, "Et la suite ?")), too_old);
    has_level(&phone, &computer, None);
    phone.sync_ask(&m, "Et la suite ?").unwrap();
    // Exchanged with since, it still says nothing: it is from before they did.
    in_touch(&phone, &computer, "2026-12-01T09:00:00+01:00");
    assert_eq!(why(phone.sync_ask(&m, "Et la suite ?")), too_old);
    // Another phone has no AI.
    is_a_phone_of(&phone, &computer);
    assert_eq!(why(phone.sync_ask(&m, "Et la suite ?")), "aucun ordinateur n'est relié à cet appareil");
    assert_eq!(why(Db::open_in_memory().unwrap().sync_ask(&m, "Et la suite ?")), "la synchronisation est arrêtée");
    assert_eq!(count(&phone, "requests"), 1);
}

/// `d` was told that `of` is a phone.
fn is_a_phone_of(d: &Device, of: &Device) {
    run(d, "UPDATE sync_devices SET type='phone' WHERE id=?1", &[&of.id.to_string()]);
}

#[test]
fn nothing_goes_from_what_is_confidential() {
    let (computer, phone) = answering();
    let refused = "réunion confidentielle : aucun appel IA";
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    let before = phone.sync_ask(&m, "Et la suite ?").unwrap();
    assert!(goes(&phone, &before.id, &computer));
    phone.set_confidential(&m, true).unwrap();
    // The lock takes it back: the computer is to stop.
    assert_eq!(waiting(&phone), [put(&before.id, Some(&computer), false)]);
    assert!(!goes(&phone, &before.id, &computer) && !phone.sync_question_is_open(&before.id).unwrap());
    assert!(!answer(&phone, &before.id, "Inès."), "no answer is kept");
    assert_eq!(why(phone.sync_ask(&m, "Et la suite ?")), refused);

    let (of_project, project) = (meeting(&phone, "Point Hublot", &["On commence."]), project(&phone, "Hublot", ""));
    ignore(phone.attach_meeting(&of_project, Some(project)).unwrap());
    let before = phone.sync_ask(&of_project, "Et la suite ?").unwrap();
    assert!(phone.sync_question_is_open(&before.id).unwrap());
    lock_project(&phone, project, true);
    assert!(!goes(&phone, &before.id, &computer) && !phone.sync_question_is_open(&before.id).unwrap());
    assert_eq!(why(phone.sync_ask(&of_project, "Et la suite ?")), refused);
    // It never went: nobody is to be told.
    assert_eq!(waiting(&phone).len(), 1);

    let trashed = meeting(&phone, "Atelier Potager", &["On commence."]);
    let before = phone.sync_ask(&trashed, "Et la suite ?").unwrap();
    ignore(phone.trash_meeting(&trashed).unwrap());
    assert!(!goes(&phone, &before.id, &computer));
    assert_eq!(why(phone.sync_ask(&trashed, "Et la suite ?")), "réunion introuvable");
}

/// Even one that never reads as cancelled, whatever wrote the lock.
#[test]
fn the_lock_is_looked_at_last() {
    let (computer, phone) = answering();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    let r = phone.sync_ask(&m, "Et la suite ?").unwrap();
    run(&phone, "UPDATE meetings SET confidential=1 WHERE id=?1", &[&m]);
    assert!(!goes(&phone, &r.id, &computer));
    assert_eq!(phone.sync_questions().unwrap(), None);
    run(&phone, "UPDATE meetings SET confidential=0 WHERE id=?1", &[&m]);
    // What was read of the meeting may name a note that turned confidential since.
    let read = phone.notes_rev().unwrap();
    let secret = note(&phone, "Budget", "Le budget de Brindille.");
    lock(&phone, secret, true);
    assert!(!phone.sync_question_goes(&r.id, computer.id, read).unwrap());
    assert!(goes(&phone, &r.id, &computer));
}

#[test]
fn an_answer_goes_to_an_ai_again_until_something_is_withdrawn() {
    let (computer, phone) = answering();
    let project = project(&phone, "Hublot", "");
    let m = meeting(&phone, "Point Hublot", &["On commence."]);
    let other = meeting(&phone, "Atelier Hublot", &["On commence."]);
    for id in [&m, &other] {
        ignore(phone.attach_meeting(id, Some(project)).unwrap());
    }
    let asks = |text: &str| {
        let r = phone.sync_ask(&m, text).unwrap();
        assert!(goes(&phone, &r.id, &computer) && answer(&phone, &r.id, text));
    };
    let secret = note(&phone, "Budget", "Le budget de Hublot.");
    asks("un");
    assert_eq!(sent_again(&phone, &m), ["un"]);
    lock(&phone, secret, true);
    assert!(sent_again(&phone, &m).is_empty(), "it may quote the note");
    asks("deux");
    assert_eq!(sent_again(&phone, &m), ["deux"]);
    phone.set_confidential(&other, true).unwrap();
    assert!(sent_again(&phone, &m).is_empty(), "it may quote the meeting");
    // The user still reads them.
    assert!(phone.requests(&m).unwrap().iter().all(|r| r.answer_md.is_some()));
}

#[test]
fn a_computer_that_has_a_question_given_up_is_told_for_a_day() {
    let (computer, phone) = answering();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    let [went, waits, stays] = ["un", "deux", "trois"].map(|text| phone.sync_ask(&m, text).unwrap().id);
    assert!(goes(&phone, &went, &computer));
    for id in [&went, &waits] {
        assert!(phone.finish_request(id, "cancelled", None, None, &[], None).unwrap());
    }
    // The one that never went is nobody's. Those that wait for an answer first.
    assert_eq!(waiting(&phone), [put(&stays, None, true), put(&went, Some(&computer), false)]);
    run(&phone, "UPDATE requests SET finished_at=?2 WHERE id=?1", &[&went, &crate::db::utc_in(-86_500)]);
    assert_eq!(waiting(&phone), [put(&stays, None, true)]);
    // One that waits for its answer is not forgotten so.
    assert!(goes(&phone, &stays, &computer));
    phone.sync_question_told(&stays, computer.id).unwrap();
    run(&phone, "UPDATE requests SET created_at=?2 WHERE id=?1", &[&stays, &crate::db::utc_in(-90_000)]);
    assert_eq!(waiting(&phone), [put(&stays, Some(&computer), true)]);
}

#[test]
fn the_computer_last_in_touch_is_asked_first_among_those_that_answer() {
    let (computer, phone) = answering();
    let (laptop, old) = (Device::joining(3), Device::joining(4));
    for d in [&laptop, &old] {
        sync(&computer, d);
        sync(&computer, &phone);
    }
    let tablet = Device::joining(5);
    is_a_phone(&tablet);
    sync(&computer, &tablet);
    sync(&computer, &phone);
    has_level(&phone, &laptop, Some(LEVEL + 1));
    has_level(&phone, &old, Some(LEVEL - 1));
    in_touch(&phone, &computer, "2026-12-26T10:00:00Z");
    in_touch(&phone, &laptop, "2026-12-26T11:00:00+02:00");
    in_touch(&phone, &old, "2026-12-26T12:00:00Z");
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask(&m, "Et la suite ?").unwrap();
    let asked = |phone: &Device| phone.sync_questions().unwrap().unwrap().computers;
    assert_eq!(asked(&phone), [computer.id, laptop.id]);
    run(&phone, "UPDATE sync_devices SET removed_at='2026-12-26T12:00:00Z' WHERE id=?1", &[&computer.id.to_string()]);
    assert_eq!(asked(&phone), [laptop.id]);
}

#[test]
fn a_phone_that_leaves_the_group_gives_its_questions_up() {
    let (computer, phone) = answering();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    let [went, waits, answered] = ["un", "deux", "trois"].map(|text| phone.sync_ask(&m, text).unwrap().id);
    assert!(goes(&phone, &went, &computer) && goes(&phone, &answered, &computer) && answer(&phone, &answered, "Inès."));
    phone.stop_device_sync().unwrap();
    let status = |id: &str| phone.get_request(id).unwrap().unwrap().status;
    assert_eq!([&went, &waits, &answered].map(|id| status(id)), ["cancelled", "cancelled", "done"]);
    // Linked again, to another group maybe: nothing is left of them.
    turn_on(&phone, 2);
    assert_eq!(phone.sync_questions().unwrap(), None);
}
