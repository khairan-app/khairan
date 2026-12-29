//! The questions the user puts from their phone, up to the answer they read there: two real cores, and an agent played by the
//! test.

use super::answers_tests::{count, device, goes, linked, linked_to, run, shared, speaks};
use super::questions::{LOST, asked, leaves};
use super::tests::{A_WHILE, Computer, LONG, RHYTHM, until};
use super::turns::Rhythm;
use crate::agents::AgentError;
use crate::agents::fake::FakeAgent;
use crate::core::MemoInput;
use crate::db::device_sync::Elsewhere;
use crate::db::device_sync::meeting_testing::{live, meeting, summarize};
use crate::db::{Db, NewNote, NewSegment};
use crate::device_sync::questions::{About, State};
use crate::events::CoreEvent;
use crate::inbound::device_sync::questions::MAX_SAID_CHARS;
use crate::model::{DeviceSyncDeviceState, MeetingFilter, Request, RequestScope};
use rusqlite::params;
use std::thread;
use std::time::Duration;
use tokio::sync::broadcast::Receiver;

const QUESTION: &str = "Quand est prévue la livraison ?";

/// What failed is not tried again by itself before the test is over.
const PATIENT: Rhythm = Rhythm { retry: [Duration::from_hours(1); 6], ..RHYTHM };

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

/// The same once the question is answered: told a moment after it is written.
#[track_caller]
fn told_until_done(events: &mut Receiver<CoreEvent>) -> Vec<String> {
    let mut states = Vec::new();
    until("the screens are told", || {
        states.extend(told(events));
        states.last().is_some_and(|s| s == "done")
    });
    states
}

/// A meeting that both have: the name it has on the phone, and on the computer.
fn of_both(computer: &Computer, phone: &Computer) -> (String, String) {
    let (_, there) = shared(computer, phone);
    let here = phone.core.inner.db.list_meetings(&MeetingFilter::default()).unwrap().remove(0).meeting.id;
    (here, there)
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
    assert_eq!(told_until_done(&mut events), ["queued", "running", "done"]);
    is_settled(&phone, &computer, &id);
    assert_eq!((count(&computer, "requests"), agent.pending()), (0, 0));
}

#[test]
fn the_phone_tells_which_computer_answers() {
    let (computer, phone, _agent) = linked();
    assert!(!computer.device(&phone.id()).unwrap().answers, "a phone has no AI to ask");
    // Nothing is exchanged while the test says which version the computer has.
    phone.core.device_sync_sleep(LONG);
    let answers = |level: Option<i64>| {
        let says = "UPDATE sync_devices SET level=?1 WHERE id=?2";
        phone.core.inner.db.with(|c| c.execute(says, params![level, computer.id()])).unwrap();
        phone.device(&computer.id()).unwrap().answers
    };
    // Written out: a version that is out never answers more than it did. One that says none is from before they said it.
    assert_eq!([None, Some(4), Some(5), Some(6)].map(answers), [false, false, true, true]);
    // Linked a moment ago, it has not said its own yet.
    phone.core.inner.db.with(|c| c.execute("DELETE FROM sync_peers", [])).unwrap();
    assert!(answers(None));
}

#[test]
fn the_app_knows_which_questions_wait_for_an_answer() {
    let (_computer, phone, mut agent) = linked();
    let awaited = || phone.core.device_sync_awaited_questions().unwrap();
    assert!(awaited().is_empty());
    let (m, first) = put(&phone);
    let of_first = run(&mut agent);
    phone.core.device_sync_sleep(LONG);
    let second = ask(&phone, &m, "Et le reste ?");
    assert_eq!(awaited(), [first.clone(), second.clone()]);
    // Given up: the computer that has it is still to be told, and nobody waits for it any more.
    phone.core.cancel_request(&first).unwrap();
    assert_eq!(awaited(), [second.as_str()]);

    phone.core.device_sync_wake();
    of_first.abandoned();
    run(&mut agent).answer("TL;DR: Mardi.");
    becomes(&phone, &second, "done");
    assert!(awaited().is_empty());
}

/// The user no longer agrees that an AI reads what they ask of it.
#[test]
fn all_that_waits_for_an_ai_is_taken_back() {
    let (computer, phone, mut agent) = linked();
    let (m, read) = put(&phone);
    run(&mut agent).answer("TL;DR: Lundi.");
    becomes(&phone, &read, "done");
    let put = ask(&phone, &m, "Qui la prépare ?");
    let under_way = run(&mut agent);
    phone.core.device_sync_sleep(LONG);
    let waits = ask(&phone, &m, "Et le reste ?");
    phone.core.device_sync_ask_report(&m).unwrap();
    let mut events = phone.core.subscribe();

    phone.core.device_sync_take_back_all().unwrap();
    assert!(phone.core.device_sync_awaited_questions().unwrap().is_empty());
    assert!(phone.core.device_sync_asked_reports().unwrap().is_empty());
    let status = [&read, &put, &waits].map(|id| request(&phone, id).status);
    assert_eq!(status, ["done", "cancelled", "cancelled"], "what was answered stays");
    let told: Vec<_> = std::iter::from_fn(|| events.try_recv().ok()).collect();
    assert!(told.iter().any(|e| matches!(e, CoreEvent::MeetingsChanged)), "its page says no more that a summary is asked for");
    phone.core.device_sync_wake();
    until("the computer stops", || under_way.abandoned());
    phone.writes("Cygne");
    computer.hears_of("Cygne");
    thread::sleep(A_WHILE);
    assert_eq!((agent.pending(), count(&computer, "jobs")), (0, 0), "nothing more goes to an AI");
}

/// The app is frozen a few seconds after the phone goes back in the pocket: the computer answers all the same.
#[test]
fn a_question_put_just_before_the_phone_sleeps_is_answered_meanwhile() {
    let (computer, phone, mut agent) = linked();
    // The phone has nothing else to tell, and the computer takes its time.
    let (m, _) = of_both(&computer, &phone);
    until("the two are in step", || phone.is_in_step_with(&computer) && computer.is_in_step_with(&phone));
    let db = computer.core.inner.db.clone();
    let busy = thread::spawn(move || {
        db.with(|_| {
            thread::sleep(A_WHILE);
            Ok(())
        })
    });
    let id = ask(&phone, &m, QUESTION);
    phone.core.device_sync_sleep(LONG);
    busy.join().unwrap().unwrap();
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
    say_since(&phone.core.inner.db, &m, "Finalement mardi.", false, false);
    let (computer, mut agent) = Computer::back_with_an_agent(&dir);
    let run = run(&mut agent);
    let prompt = &run.req.prompt;
    assert!(prompt.contains("[05:12] Intervenant 1 : Finalement mardi.") && prompt.contains("a été posée à [00:04]"), "{prompt}");
    run.answer("Lundi, puis mardi.");
    becomes(&phone, &id, "done");
    is_settled(&phone, &computer, &id);
}

/// The two were in step a moment ago, and stay shown so for a while: that says nothing of whether it answers now.
#[test]
fn a_computer_that_a_question_does_not_reach_is_told_at_once() {
    let (computer, phone, _) = linked_to(Computer::phone_with(PATIENT));
    let of = computer.id();
    let is = || phone.device(&of).map(|d| (d.state, d.silent)).unwrap();
    until("it answers", || is() == (DeviceSyncDeviceState::UpToDate, false));
    let dir = computer.quits();
    let (_, id) = put(&phone);
    until("it gives no answer", || is().1);
    assert_eq!((is().0, request(&phone, &id).status.as_str()), (DeviceSyncDeviceState::UpToDate, "queued"));
    let (_computer, mut agent) = Computer::back_with_an_agent(&dir);
    let run = run(&mut agent);
    until("it answers again", || !is().1);
    run.answer("Lundi.");
    becomes(&phone, &id, "done");
}

/// The computer that is back goes to the phone first.
#[test]
fn a_question_that_waits_leaves_as_soon_as_its_computer_comes() {
    let (computer, phone, _) = linked_to(Computer::phone_with(PATIENT));
    let of = device(&computer);
    let dir = computer.quits();
    let (_, id) = put(&phone);
    until("the question found nobody", || phone.core.inner.device_sync.now().questions.failures(of) > 0);
    let (_computer, mut agent) = Computer::back_with_an_agent(&dir);
    run(&mut agent).answer("Lundi.");
    becomes(&phone, &id, "done");
}

/// It would be shown out of reach while its AI answers.
#[test]
fn a_computer_that_a_question_reaches_is_exchanged_with_at_once() {
    let (computer, phone, _) = linked_to(Computer::phone_with(PATIENT));
    let dir = computer.quits();
    phone.writes("Cygne");
    until("the exchange found nobody", || !goes_well(&phone));
    let computer = Computer::still_back(&dir);
    thread::sleep(A_WHILE);
    assert!(computer.titles().is_empty(), "nobody goes to the other by itself");
    put(&phone);
    computer.hears_of("Cygne");
}

#[test]
fn a_question_is_put_again_to_a_computer_that_closed_before_it_answered() {
    let (computer, phone, mut agent) = linked();
    let (_, id) = put(&phone);
    let first = run(&mut agent);
    becomes(&phone, &id, "running");
    let dir = computer.quits();
    assert!(first.abandoned());
    let (computer, mut agent) = Computer::back_with_an_agent(&dir);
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
    assert_eq!(of_other.pending(), 0);
    first.quits();
    assert!(begun.abandoned());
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
    let (_computer, mut agent) = Computer::back_with_an_agent(&dir);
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
    phone.core.inner.db.with(|c| c.execute("DELETE FROM sync_peers", [])).unwrap();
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

/// Said one right after the other, by nobody told apart: in a room, everyone has one name while the meeting goes on.
fn say_in_a_row(db: &Db, m: &str, said: &[&str]) {
    for (n, text) in said.iter().enumerate() {
        let at = f64::from(u32::try_from(n).unwrap()) * 3.0;
        db.insert_segment(&NewSegment {
            meeting_id: m.into(),
            ts: "2026-12-01T09:40:00+01:00".into(),
            t0: Some(at),
            t1: Some(at + 2.5),
            channel: "me".into(),
            speaker: "Salle".into(),
            text: (*text).into(),
            private: false,
            is_echo: false,
        })
        .unwrap();
    }
}

/// Said after everything the test asks.
fn say_since(db: &Db, m: &str, text: &str, private: bool, is_echo: bool) {
    db.insert_segment(&NewSegment {
        meeting_id: m.into(),
        ts: "2099-01-01T10:00:00+01:00".into(),
        t0: Some(312.0),
        t1: Some(315.0),
        channel: "them".into(),
        speaker: "Eux-1".into(),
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
    let (computer, phone, _) = linked();
    let (core, db) = (&phone.core, &phone.core.inner.db);
    let project = core.create_project("Hublot").unwrap().project.id;
    let m = meeting(db, "Point Hublot", &["On commence."]);
    core.set_meeting_project(&m, Some(project)).unwrap();
    until("the group knows both", || matches!(names(db, &m, project), (Some(_), Some(_))));
    // What would go is read here, and nothing goes.
    core.device_sync_sleep(LONG);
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
    // One put later may well be answered first.
    let later = db.sync_ask(&m, "Qui d'autre ?").unwrap();
    db.with(|c| c.execute("UPDATE requests SET created_at='2099-01-01T10:00:00+01:00' WHERE id=?1", [&later.id])).unwrap();
    answered(db, &later.id, "Personne.");

    let question = asked(db, "fr", &id, None).unwrap().unwrap();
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

    // An aside or an echo since: the computer does not hear that anything was said.
    say_since(db, &m, "Encore entre nous.", true, false);
    say_since(db, &m, "Encore l'écho.", false, true);
    assert_eq!(asked(db, "fr", &id, None).unwrap().unwrap().meeting.at, None);

    // A note withdrawn since: the answers may quote it, and so may what was just read.
    let note = core.create_memo(MemoInput { title: Some("Hublot".into()), ..Default::default() }).unwrap();
    let read = db.notes_rev().unwrap();
    db.with(|c| c.execute("UPDATE requests SET notes_rev=?2 WHERE id=?1", params![earlier.id, read])).unwrap();
    let (question, to) = (asked(db, "fr", &id, None).unwrap().unwrap(), device(&computer));
    assert_eq!(question.before.len(), 1);
    core.update_memo(note.id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    assert!(leaves(db, question, to, read).unwrap().is_none());
    let question = asked(db, "fr", &id, None).unwrap().unwrap();
    assert!(question.before.is_empty());
    assert_eq!(leaves(db, question, to, db.notes_rev().unwrap()).unwrap().map(|q| q.id), Some(id.clone()));
    core.trash_meeting(&m).unwrap();
    assert!(asked(db, "fr", &id, None).unwrap().is_none());
}

/// What the group calls the meeting and the project.
fn names(db: &Db, meeting: &str, project: i64) -> (Option<String>, Option<String>) {
    db.sync_told_names(meeting, Some(project)).unwrap()
}

/// On one line, a whole hour in a room would be dated by its first word: « the last five minutes » would mean nothing, and
/// every answer would come from the start.
#[test]
fn each_sentence_goes_with_its_own_time() {
    let (_computer, phone, _) = linked();
    phone.core.device_sync_sleep(LONG);
    let db = &phone.core.inner.db;
    let m = meeting(db, "Atelier Brindille", &[]);
    say_in_a_row(db, &m, &["On commence.", "L'export d'abord.", "Thomas vérifie les droits."]);
    let id = db.sync_ask(&m, QUESTION).unwrap().id;
    let about = asked(db, "fr", &id, None).unwrap().unwrap().meeting;
    assert_eq!(
        about.transcript,
        "[00:00] Salle : On commence.\n[00:03] Salle : L'export d'abord.\n[00:06] Salle : Thomas vérifie les droits."
    );
}

/// The start is left out, and the computer hears that it is.
#[test]
fn a_meeting_too_long_to_go_whole_keeps_its_end() {
    let (_computer, phone, _) = linked();
    phone.core.device_sync_sleep(LONG);
    let db = &phone.core.inner.db;
    let m = meeting(db, "Atelier Brindille", &[]);
    let long = "La serre du fond. ".repeat(500);
    for _ in 0..40 {
        say(db, &m, &long, false, false);
    }
    say(db, &m, "On se revoit lundi.", false, false);
    let id = db.sync_ask(&m, QUESTION).unwrap().id;
    let about = asked(db, "fr", &id, None).unwrap().unwrap().meeting;
    let chars = about.transcript.chars().count();
    assert!(about.cut && chars <= MAX_SAID_CHARS && chars > MAX_SAID_CHARS / 2, "{chars}");
    assert!(about.transcript.starts_with('[') && about.transcript.ends_with("On se revoit lundi."));
}

/// A meeting both have: the computer finds its own by the name of the group.
#[test]
fn a_question_about_a_meeting_of_the_computer_goes_by_what_it_is_there() {
    let (computer, phone, mut agent) = linked();
    let (m, of_computer) = of_both(&computer, &phone);
    let id = ask(&phone, &m, QUESTION);
    let first = run(&mut agent);
    computer.core.set_confidential(&of_computer, true).unwrap();
    until("the agent is stopped", || first.abandoned());
    // The lock comes to the phone, that gives the question up, or the computer says why before.
    until("the question is over", || ["cancelled", "error"].contains(&request(&phone, &id).status.as_str()));
    assert_eq!(request(&phone, &id).answer_md, None);
}

/// The meeting that `computer` listens to, as the phone is told of it, and its number there.
fn elsewhere(computer: &Computer, title: &str) -> (Elsewhere, String) {
    let db = &computer.core.inner.db;
    let id = live(db, Some(title));
    let said = db.sync_listening(Some(&id), &[].into()).unwrap().meeting.unwrap();
    let started_at = crate::db::utc_in(-i64::from(said.seconds));
    let of = device(computer);
    (Elsewhere { uid: said.uid, device: of, title: said.title, project: said.project, app: said.app, started_at }, id)
}

/// The question `id` was put `ago` seconds ago.
fn put_ago(db: &Db, id: &str, ago: i64) {
    db.with(|c| c.execute("UPDATE requests SET created_at=?2 WHERE id=?1", params![id, crate::db::utc_in(-ago)])).unwrap();
}

fn ask_elsewhere(phone: &Computer, there: &Elsewhere, text: &str) -> String {
    phone.core.ask_a_computer(|db| db.sync_ask_elsewhere(there, text)).unwrap().id
}

/// The computer is done with the meeting `id`: it goes to the others.
fn is_over(computer: &Computer, id: &str) {
    computer.core.inner.db.with(|c| c.execute("UPDATE meetings SET status='done' WHERE id=?1", [id])).unwrap();
    computer.core.inner.emit(CoreEvent::MeetingsChanged);
}

#[test]
fn a_question_about_a_meeting_the_computer_listens_to_goes_with_it() {
    let (computer, phone, mut agent) = linked();
    let (there, id) = elsewhere(&computer, "Point client Hublot");
    say(&computer.core.inner.db, &id, "La livraison est prévue lundi.", false, false);
    let mut events = phone.core.subscribe();
    let first = ask_elsewhere(&phone, &there, QUESTION);
    let of_first = run(&mut agent);
    assert!(of_first.req.prompt.contains("[00:00] Moi : La livraison est prévue lundi."), "{}", of_first.req.prompt);
    becomes(&phone, &first, "running");
    of_first.answer("TL;DR: Lundi.");
    assert_eq!(becomes(&phone, &first, "done").asked_about.as_deref(), Some(there.uid.as_str()));
    assert_eq!(told_until_done(&mut events), ["queued", "running", "done"]);
    is_settled(&phone, &computer, &first);
    put_ago(&phone.core.inner.db, &first, 60);

    // The computer keeps nothing of the first one: it goes with the next. The meeting comes while that one is answered.
    let next = ask_elsewhere(&phone, &there, "Et le reste ?");
    let of_next = run(&mut agent);
    assert!(of_next.req.prompt.contains(&format!("- Question : {QUESTION}\n  Réponse : TL;DR: Lundi.")), "{}", of_next.req.prompt);
    is_over(&computer, &id);
    until("the meeting is on the phone", || count(&phone, "live_meetings") == 1);
    of_next.answer("TL;DR: Mardi.");
    let done = becomes(&phone, &next, "done");
    let here = phone.core.inner.db.list_meetings(&MeetingFilter::default()).unwrap().remove(0).meeting.id;
    assert_eq!((done.meeting_id.as_deref(), done.asked_about), (Some(here.as_str()), None));
    let of_the_meeting = phone.core.inner.db.requests(&here).unwrap();
    let answers: Vec<_> = of_the_meeting.iter().filter_map(|r| r.summary.as_deref()).collect();
    assert_eq!((answers, agent.pending()), (vec!["Lundi.", "Mardi."], 0));
    is_settled(&phone, &computer, &next);
}

/// Another one knows nothing of the meeting.
#[test]
fn only_the_computer_that_has_the_meeting_is_asked_about_it() {
    let (a, phone, _agent) = linked();
    let b = Computer::new();
    let mut of_b = FakeAgent::install(&b.core);
    b.joins(&a);
    until("the phone knows both", || phone.is_in_step_with(&b));
    let (there, id) = elsewhere(&a, "Point client Hublot");
    let dir = a.quits();
    let asked = ask_elsewhere(&phone, &there, QUESTION);
    until("its computer is gone to again and again", || phone.core.inner.device_sync.now().questions.failures(there.device) > LOST);
    assert_eq!((request(&phone, &asked).status.as_str(), of_b.pending()), ("queued", 0));
    let (a, mut of_a) = Computer::back_with_an_agent(&dir);
    run(&mut of_a).answer("Lundi.");
    becomes(&phone, &asked, "done");
    // Once the meeting is here, any computer has it, or hears what the phone has of it.
    say(&a.core.inner.db, &id, "La livraison est prévue lundi.", false, false);
    is_over(&a, &id);
    until("the meeting is on the phone", || count(&phone, "live_meetings") == 1);
    a.quits();
    let next = ask_elsewhere(&phone, &there, "Et le reste ?");
    let of_next = run(&mut of_b);
    assert!(of_next.req.prompt.contains("La livraison est prévue lundi."), "{}", of_next.req.prompt);
    of_next.answer("Mardi.");
    becomes(&phone, &next, "done");
}

#[test]
fn what_goes_with_a_question_about_a_meeting_elsewhere_is_its_name_and_when_it_was_put() {
    let (computer, phone, _) = linked();
    let (there, _) = elsewhere(&computer, "Point client Hublot");
    phone.core.device_sync_sleep(LONG);
    let db = &phone.core.inner.db;
    let before = db.sync_ask_elsewhere(&there, "Qui prévient Karim ?").unwrap();
    answered(db, &before.id, "TL;DR: Vous.");
    put_ago(db, &before.id, 180);
    let id = db.sync_ask_elsewhere(&there, QUESTION).unwrap().id;
    let put = |ago: i64| {
        put_ago(db, &id, ago);
        asked(db, "fr", &id, None).unwrap().unwrap()
    };
    let question = put(120);
    assert!((120..180).contains(&question.meeting.ago), "{}", question.meeting.ago);
    let only = About { uid: Some(there.uid.clone()), yours: true, ago: question.meeting.ago, ..About::default() };
    assert!(question.meeting == only);
    assert_eq!((question.text.as_str(), question.before.len()), (QUESTION, 1));
    // The clock of the phone was moved since.
    assert_eq!(put(-600).meeting.ago, 0);
    // A note withdrawn since: the answer may quote it.
    let note = phone.core.create_memo(MemoInput { title: Some("Hublot".into()), ..Default::default() }).unwrap();
    let read = db.notes_rev().unwrap();
    db.with(|c| c.execute("UPDATE requests SET notes_rev=?2 WHERE id=?1", params![before.id, read])).unwrap();
    assert_eq!(put(120).before.len(), 1);
    phone.core.update_memo(note.id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    assert!(put(120).before.is_empty());
}

/// The user stopped it, it came here, and the computer listens to it again.
#[test]
fn what_the_computer_listens_to_again_is_not_told_from_here() {
    let (_computer, phone, _) = linked();
    let db = &phone.core.inner.db;
    let m = meeting(db, "Point Hublot", &["On commence."]);
    until("the group knows it", || db.sync_told_names(&m, None).unwrap().0.is_some());
    phone.core.device_sync_sleep(LONG);
    let uid = db.sync_told_names(&m, None).unwrap().0.unwrap();
    let before = db.sync_ask(&m, "Qui prévient Karim ?").unwrap();
    answered(db, &before.id, "TL;DR: Vous.");
    put_ago(db, &before.id, 180);
    let id = db.sync_ask(&m, QUESTION).unwrap().id;
    let goes = |listened: Option<&str>| asked(db, "fr", &id, listened).unwrap().unwrap();
    let question = goes(Some(&uid));
    assert!(question.meeting == About { uid: Some(uid), yours: true, ago: question.meeting.ago, ..About::default() });
    assert_eq!(question.before.len(), 1);
    // To another meeting, or to none.
    for listened in [Some("0b9d7c1a-52e6-4a0c-9f2b-000000000001"), None] {
        let about = goes(listened).meeting;
        assert_eq!((about.yours, about.transcript.as_str()), (false, "[00:00] Intervenant 1 : On commence."));
    }
}

#[test]
fn what_was_asked_about_a_meeting_goes_with_its_computer() {
    let (computer, phone, mut agent) = linked();
    let (there, _) = elsewhere(&computer, "Point client Hublot");
    let asked = ask_elsewhere(&phone, &there, QUESTION);
    let run = run(&mut agent);
    becomes(&phone, &asked, "running");
    phone.core.device_sync_remove_device(&computer.id()).unwrap();
    until("nothing is left of it", || count(&phone, "requests") + count(&phone, "meetings_elsewhere") == 0);
    until("the agent is stopped", || run.abandoned());
}

/// The phone may not have heard of it yet: it asked what the computer listens to before.
#[test]
fn a_question_about_a_meeting_that_is_gone_is_refused_in_words() {
    let (computer, phone, mut agent) = linked();
    until("the phone hears the computer", || phone.core.inner.device_sync.now().follows.is_heard(device(&computer)));
    speaks(&phone, "en");
    let (there, id) = elsewhere(&computer, "Point client Hublot");
    // In one go: once it is over, it goes to the phone, and the question would be about the phone's own.
    computer.core.inner.db.with(|c| c.execute("DELETE FROM meetings WHERE id=?1", [&id])).unwrap();
    let asked = ask_elsewhere(&phone, &there, QUESTION);
    let r = becomes(&phone, &asked, "refused");
    assert_eq!((r.error.as_deref(), agent.pending()), (Some("this meeting is no longer on the computer"), 0));
    is_settled(&phone, &computer, &asked);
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
