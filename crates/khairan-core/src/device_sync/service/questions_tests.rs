//! The questions the user puts from their phone, up to the answer they read there: two real cores, and an agent played by the
//! test.

use super::answers_tests::{count, goes, linked, run, shared, speaks};
use super::questions::asked;
use super::tests::{A_WHILE, Computer, LONG, RHYTHM, until};
use crate::agents::AgentError;
use crate::agents::fake::FakeAgent;
use crate::core::MemoInput;
use crate::db::device_sync::meeting_testing::{meeting, summarize};
use crate::db::{Db, NewNote, NewSegment};
use crate::device_sync::questions::State;
use crate::events::CoreEvent;
use crate::inbound::device_sync::questions::MAX_SAID_CHARS;
use crate::model::{Request, RequestScope};
use rusqlite::params;
use std::thread;
use tokio::sync::broadcast::Receiver;

const QUESTION: &str = "Quand est prévue la livraison ?";

/// A meeting of `phone`, and a question put about it.
fn put(phone: &Computer) -> (String, String) {
    let m = meeting(&phone.core.inner.db, "Point Hublot", &["La livraison est prévue lundi."]);
    let id = ask(phone, &m, QUESTION);
    (m, id)
}

fn ask(phone: &Computer, meeting: &str, text: &str) -> String {
    phone.core.device_sync_ask(meeting, text).unwrap().id
}

fn request(phone: &Computer, id: &str) -> Request {
    phone.core.inner.db.get_request(id).unwrap().unwrap()
}

#[track_caller]
fn becomes(phone: &Computer, id: &str, status: &str) -> Request {
    until(&format!("the question is {status}"), || request(phone, id).status == status);
    request(phone, id)
}

/// Neither of the two keeps anything of the questions of `phone` for the other.
#[track_caller]
fn is_settled(phone: &Computer, computer: &Computer, id: &str) {
    until("no computer is to hear of it", || phone.core.inner.db.sync_questions().unwrap().is_none());
    assert_eq!(goes(phone, computer).unwrap().wait(id).unwrap().state, State::Unknown);
}

/// What became of the questions, as the interface was told.
fn told(events: &mut Receiver<CoreEvent>) -> Vec<String> {
    let states =
        std::iter::from_fn(|| events.try_recv().ok()).filter_map(|e| if let CoreEvent::Request(r) = e { Some(r.status) } else { None });
    states.collect()
}

/// Khairan opened again on the computer that had closed, with an agent.
fn reopened(dir: &std::sync::Arc<tempfile::TempDir>) -> (Computer, FakeAgent) {
    let computer = Computer::with(dir, RHYTHM);
    let agent = FakeAgent::install(&computer.core);
    (computer, agent)
}

#[test]
fn a_question_is_answered_by_the_computer_and_read_on_the_phone() {
    let (computer, phone, mut agent) = linked();
    let m = meeting(&phone.core.inner.db, "Point Hublot", &["La livraison est prévue lundi."]);
    let mut events = phone.core.subscribe();
    let id = ask(&phone, &m, &format!(" {QUESTION}\n"));
    let run = run(&mut agent);
    for told in ["Point Hublot, commencée le 2026-12-01 à ", "Elle est terminée.", "[00:00] Intervenant 1 : La livraison est prévue lundi."]
    {
        assert!(run.req.prompt.contains(told), "{told:?} is not in:\n{}", run.req.prompt);
    }
    assert!(run.req.prompt.contains(&format!("**Question : {QUESTION}**")) && !run.req.prompt.contains("a été posée à ["));
    becomes(&phone, &id, "running");
    // The exchanges go on meanwhile.
    phone.writes("Cygne");
    computer.hears_of("Cygne");

    run.answer("TL;DR: Lundi.\n\nSophie l'a dit.");
    let r = becomes(&phone, &id, "done");
    assert_eq!((r.summary.as_deref(), r.answer_md.as_deref(), r.error), (Some("Lundi."), Some("TL;DR: Lundi.\n\nSophie l'a dit."), None));
    assert_eq!(told(&mut events), ["queued", "running", "done"]);
    is_settled(&phone, &computer, &id);
    assert_eq!((count(&computer, "requests"), agent.pending()), (0, 0));
}

/// The app is frozen a few seconds after the phone goes back in the pocket: the computer answers all the same.
#[test]
fn a_question_put_just_before_the_phone_sleeps_is_answered_meanwhile() {
    let (computer, phone, mut agent) = linked();
    let (_, id) = put(&phone);
    phone.core.device_sync_sleep(LONG);
    assert_eq!(request(&phone, &id).status, "running", "it left before the phone slept");
    run(&mut agent).answer("Lundi.");
    thread::sleep(A_WHILE);
    assert_eq!(request(&phone, &id).status, "running", "nothing comes to a phone that sleeps");
    phone.core.device_sync_wake();
    assert_eq!(becomes(&phone, &id, "done").answer_md.as_deref(), Some("Lundi."));
    assert_eq!(agent.pending(), 0, "it was asked once");
    is_settled(&phone, &computer, &id);
}

#[test]
fn a_question_waits_for_a_computer_that_is_away() {
    let (computer, phone, _) = linked();
    let dir = computer.quits();
    let (m, id) = put(&phone);
    thread::sleep(A_WHILE);
    assert_eq!(request(&phone, &id).status, "queued");
    // What was said since goes with it, and where it was put.
    let since = NewSegment {
        meeting_id: m.clone(),
        ts: "2099-01-01T10:00:00+01:00".into(),
        t0: Some(312.0),
        t1: Some(315.0),
        channel: "them".into(),
        speaker: "Eux-1".into(),
        text: "Finalement mardi.".into(),
        private: false,
        is_echo: false,
    };
    phone.core.inner.db.insert_segment(&since).unwrap();
    let (computer, mut agent) = reopened(&dir);
    let run = run(&mut agent);
    let prompt = &run.req.prompt;
    assert!(prompt.contains("[05:12] Intervenant 1 : Finalement mardi.") && prompt.contains("a été posée à [00:04]"), "{prompt}");
    run.answer("Lundi, puis mardi.");
    becomes(&phone, &id, "done");
    is_settled(&phone, &computer, &id);
}

#[test]
fn a_question_is_put_again_to_a_computer_that_closed_before_it_answered() {
    let (computer, phone, mut agent) = linked();
    let (_, id) = put(&phone);
    let first = run(&mut agent);
    becomes(&phone, &id, "running");
    let dir = computer.quits();
    assert!(first.abandoned());
    let (computer, mut agent) = reopened(&dir);
    run(&mut agent).answer("Lundi.");
    assert_eq!(becomes(&phone, &id, "done").answer_md.as_deref(), Some("Lundi."));
    is_settled(&phone, &computer, &id);
}

#[test]
fn another_computer_answers_when_the_one_that_has_the_question_is_gone() {
    let (a, phone, of_a) = linked();
    let b = Computer::new();
    let of_b = FakeAgent::install(&b.core);
    b.joins(&a);
    until("the phone knows both", || phone.is_in_step_with(&b));
    let (_, id) = put(&phone);
    becomes(&phone, &id, "running");
    // It is with one of the two: the one last in touch by then.
    let has_it = "SELECT asked_of FROM requests WHERE id=?1";
    let has_it: String = phone.core.inner.db.with(|c| c.query_row(has_it, [&id], |r| r.get(0))).unwrap();
    let ((first, mut of_first), (other, mut of_other)) = if has_it == a.id() { ((a, of_a), (b, of_b)) } else { ((b, of_b), (a, of_a)) };
    let begun = run(&mut of_first);
    first.quits();
    assert!(begun.abandoned() && of_other.pending() == 0);
    run(&mut of_other).answer("Lundi.");
    assert_eq!(becomes(&phone, &id, "done").answer_md.as_deref(), Some("Lundi."));
    is_settled(&phone, &other, &id);
}

#[test]
fn a_question_given_up_on_the_phone_stops_the_computer() {
    let (computer, phone, mut agent) = linked();
    let (m, id) = put(&phone);
    let first = run(&mut agent);
    becomes(&phone, &id, "running");
    phone.core.cancel_request(&id).unwrap();
    until("the agent is stopped", || first.abandoned());
    is_settled(&phone, &computer, &id);
    assert_eq!(request(&phone, &id).status, "cancelled");

    // Given up while the phone sleeps: the computer hears of it once it is back.
    let id = ask(&phone, &m, QUESTION);
    let second = run(&mut agent);
    becomes(&phone, &id, "running");
    phone.core.device_sync_sleep(LONG);
    phone.core.cancel_request(&id).unwrap();
    thread::sleep(A_WHILE);
    assert!(!second.abandoned());
    phone.core.device_sync_wake();
    until("the agent is stopped", || second.abandoned());
    is_settled(&phone, &computer, &id);
}

#[test]
fn nothing_goes_or_comes_once_the_meeting_is_confidential_on_the_phone() {
    let (computer, phone, mut agent) = linked();
    let (m, id) = put(&phone);
    let first = run(&mut agent);
    becomes(&phone, &id, "running");
    phone.core.set_confidential(&m, true).unwrap();
    until("the agent is stopped", || first.abandoned());
    assert_eq!((request(&phone, &id).status.as_str(), request(&phone, &id).answer_md), ("cancelled", None));

    // Locked before the question could leave.
    let dir = computer.quits();
    let (m, id) = put(&phone);
    phone.core.set_confidential(&m, true).unwrap();
    let (_computer, mut agent) = reopened(&dir);
    until("the computer is back", || goes_well(&phone));
    thread::sleep(A_WHILE);
    assert_eq!((agent.pending(), request(&phone, &id).status.as_str()), (0, "cancelled"));
}

/// The exchanges of `phone` with its computer go well again.
fn goes_well(phone: &Computer) -> bool {
    phone.state().devices.iter().all(|d| phone.core.inner.device_sync.failures(&d.id) == 0)
}

#[test]
fn why_there_is_no_answer_is_said_with_the_name_of_the_computer() {
    let (computer, phone, mut agent) = linked();
    speaks(&phone, "fr");
    let (m, id) = put(&phone);
    run(&mut agent).fail(AgentError::TimedOut { agent: "Claude" });
    let (r, name) = (becomes(&phone, &id, "error"), phone.device(&computer.id()).unwrap().name);
    let why = r.error.unwrap();
    assert!(why.starts_with(&format!("« {name} » n'a pas pu répondre : ")) && !name.is_empty(), "{why}");
    is_settled(&phone, &computer, &id);
    // The rules of the computer, in the language of the phone.
    speaks(&phone, "en");
    let id = ask(&phone, &m, "Publie le compte rendu sur Slack");
    let r = becomes(&phone, &id, "refused");
    assert!(r.error.as_ref().is_some_and(|why| why.starts_with("I never publish anything outside")), "{:?}", r.error);
    assert_eq!((r.answer_md, agent.pending()), (None, 0));
    is_settled(&phone, &computer, &id);
}

/// One linked a moment ago had not said its version yet.
#[test]
fn a_question_ends_once_no_computer_can_answer_it() {
    let (computer, phone, _) = linked();
    let id = computer.id();
    let is_of = |level: Option<i64>| {
        let say = "UPDATE sync_devices SET level=?2 WHERE id=?1";
        phone.core.inner.db.with(|c| c.execute(say, params![id, level])).unwrap();
    };
    let name = phone.device(&id).unwrap().name;
    computer.quits();
    speaks(&phone, "en");
    is_of(None);
    let (_, id) = put(&phone);
    thread::sleep(A_WHILE);
    assert_eq!(request(&phone, &id).status, "queued");
    is_of(Some(4));
    let said = becomes(&phone, &id, "error").error.unwrap();
    assert!(said.contains(&name) && said.starts_with("update Khairan on"), "{said}");
    assert!(phone.core.inner.db.sync_questions().unwrap().is_none());
}

#[test]
fn three_questions_are_on_their_way_at_once() {
    let (computer, phone, mut agent) = linked();
    let m = meeting(&phone.core.inner.db, "Point Hublot", &["La livraison est prévue lundi."]);
    let ids: Vec<String> = (1..=5).map(|n| ask(&phone, &m, &format!("Question {n} ?"))).collect();
    let by_status = |status: &str| ids.iter().filter(|id| request(&phone, id).status == status).count();
    let runs = [run(&mut agent), run(&mut agent)];
    until("three have arrived", || by_status("running") == 3);
    thread::sleep(A_WHILE);
    assert_eq!((by_status("queued"), agent.pending()), (2, 0));
    runs.into_iter().for_each(|run| run.answer("Lundi."));
    for _ in 0..3 {
        run(&mut agent).answer("Lundi.");
    }
    until("all are answered", || by_status("done") == 5);
    is_settled(&phone, &computer, &ids[0]);
}

fn say(db: &Db, m: &str, text: &str, private: bool, is_echo: bool) {
    let at = f64::from(i32::try_from(db.any_segments(m).unwrap().len()).unwrap()) * 10.0;
    db.insert_segment(&NewSegment {
        meeting_id: m.into(),
        ts: "2026-12-01T09:40:00+01:00".into(),
        t0: Some(at),
        t1: Some(at + 5.0),
        channel: "me".into(),
        speaker: "Moi".into(),
        text: text.into(),
        private,
        is_echo,
    })
    .unwrap();
}

fn answered(db: &Db, id: &str, text: &str) {
    assert!(db.finish_request(id, "done", Some(text), Some(text), &[], None).unwrap());
}

#[test]
fn what_goes_with_a_question_is_what_an_ai_may_read() {
    let (_computer, phone, _) = linked();
    let (core, db) = (&phone.core, &phone.core.inner.db);
    let project = core.create_project("Hublot").unwrap().project.id;
    let m = meeting(db, "Point Hublot", &["On commence."]);
    core.set_meeting_project(&m, Some(project)).unwrap();
    db.rename_speaker(&m, "Eux-1", "Sophie").unwrap();
    say(db, &m, "Un mot entre nous.", true, false);
    say(db, &m, "On commence, dit l'écho.", false, true);
    say(db, &m, "Je préviens Karim.", false, false);
    let secret = core.create_memo(MemoInput { title: Some("Salaires".into()), confidential: Some(true), ..Default::default() }).unwrap();
    let line = |text: &str, private| {
        let note = NewNote { meeting_id: &m, text, source: "user", kind: "text", at_s: Some(32.0), private, ts: None };
        db.insert_note(&note).unwrap();
    };
    line(&format!("Prévenir Karim, voir [Salaires](steno:note/{})", secret.id), false);
    line("Rien que pour moi", true);
    summarize(db, &m, "# Hublot\n\nLivraison lundi.", &[], &[]);

    let earlier = db.sync_ask(&m, "Qui prévient Karim ?").unwrap();
    answered(db, &earlier.id, "TL;DR: Vous.\n\nVous l'avez dit à 00:30.");
    let failed = db.sync_ask(&m, "Et la suite ?").unwrap();
    assert!(db.finish_request(&failed.id, "error", None, None, &[], Some("délai dépassé")).unwrap());
    let id = db.sync_ask(&m, QUESTION).unwrap().id;
    until("the group knows both", || db.sync_told_names(&m, Some(project)).unwrap() != (None, None) && names(db, &m, project).1.is_some());

    let question = asked(db, "fr", &id).unwrap().unwrap();
    let about = &question.meeting;
    assert_eq!((question.text.as_str(), question.lang.as_str(), question.id.as_str()), (QUESTION, "fr", id.as_str()));
    assert_eq!((about.uid.clone(), about.project.clone()), names(db, &m, project));
    assert!(about.uid.is_some());
    assert_eq!((about.title.as_str(), about.started_at.as_str(), about.live), ("Point Hublot", "2026-12-01T08:30:00Z", false));
    assert_eq!(about.transcript, "[00:00] Sophie : On commence.\n[00:30] Moi : Je préviens Karim.");
    assert_eq!((about.cut, about.at, about.report.as_str()), (false, None, "# Hublot\n\nLivraison lundi."));
    assert!(about.notes.contains("Prévenir Karim") && about.notes.contains("(00:32)"), "{}", about.notes);
    assert!(!about.notes.contains("Salaires") && !about.notes.contains("Rien que pour moi"), "{}", about.notes);
    let before: Vec<_> = question.before.iter().map(|b| (b.question.as_str(), b.answer.as_str())).collect();
    assert_eq!(before, [("Qui prévient Karim ?", "TL;DR: Vous.\n\nVous l'avez dit à 00:30.")]);

    // A note withdrawn since: the answers may quote it.
    let note = core.create_memo(MemoInput { title: Some("Hublot".into()), ..Default::default() }).unwrap();
    db.sync_question_goes(&earlier.id, crate::device_sync::stamp::DeviceId::parse("0a1b2c3d").unwrap(), 0).unwrap();
    phone.core.inner.db.with(|c| c.execute("UPDATE requests SET notes_rev=0 WHERE id=?1", [&earlier.id])).unwrap();
    core.update_memo(note.id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    assert!(asked(db, "fr", &id).unwrap().unwrap().before.is_empty());
    core.trash_meeting(&m).unwrap();
    assert!(asked(db, "fr", &id).unwrap().is_none());
}

/// What the group calls the meeting and the project.
fn names(db: &Db, meeting: &str, project: i64) -> (Option<String>, Option<String>) {
    db.sync_told_names(meeting, Some(project)).unwrap()
}

/// The start is left out, and the computer hears that it is.
#[test]
fn a_meeting_too_long_to_go_whole_keeps_its_end() {
    let (_computer, phone, _) = linked();
    let db = &phone.core.inner.db;
    let m = meeting(db, "Atelier Brindille", &[]);
    let long = "La serre du fond. ".repeat(500);
    for _ in 0..40 {
        say(db, &m, &long, false, false);
    }
    say(db, &m, "On se revoit lundi.", false, false);
    let id = db.sync_ask(&m, QUESTION).unwrap().id;
    let about = asked(db, "fr", &id).unwrap().unwrap().meeting;
    let chars = about.transcript.chars().count();
    assert!(about.cut && chars <= MAX_SAID_CHARS && chars > MAX_SAID_CHARS / 2, "{chars}");
    assert!(about.transcript.starts_with('[') && about.transcript.ends_with("On se revoit lundi."));
}

/// A meeting both have: the computer finds its own by the name of the group.
#[test]
fn a_question_about_a_meeting_of_the_computer_goes_by_what_it_is_there() {
    let (computer, phone, mut agent) = linked();
    let (_, of_computer) = shared(&computer, &phone);
    let m = phone.core.inner.db.list_meetings(&Default::default()).unwrap()[0].meeting.id.clone();
    let id = ask(&phone, &m, QUESTION);
    let first = run(&mut agent);
    computer.core.set_confidential(&of_computer, true).unwrap();
    until("the agent is stopped", || first.abandoned());
    // The lock comes to the phone, that gives the question up, or the computer says why before.
    until("the question is over", || ["cancelled", "error"].contains(&request(&phone, &id).status.as_str()));
    assert_eq!(request(&phone, &id).answer_md, None);
}

/// Only this device's own AI answers what is asked without the sync.
#[test]
fn the_requests_of_a_computer_are_none_of_the_others() {
    let (computer, phone, mut agent) = linked();
    let id = computer.core.ask_history_in(QUESTION, "text", RequestScope::AllMeetings).unwrap().id;
    assert!(computer.core.inner.db.sync_questions().unwrap().is_none());
    assert_eq!(goes(&phone, &computer).unwrap().wait(&id).unwrap().state, State::Unknown);
    assert_eq!(agent.pending(), 0);
}
