//! The questions of a phone, answered by the AI of a computer: two real cores, and an agent played by the test.

use super::tests::{A_WHILE, Computer, LONG, RHYTHM, until};
use crate::agents::fake::{Behaviour, FakeAgent, FakeRun};
use crate::agents::{AgentError, SessionMode, ToolAccess};
use crate::db::device_sync::meeting_testing::{live, meeting};
use crate::db::{Db, NewNote, NewSegment};
use crate::device_sync::direct::{self, Asking, Peer};
use crate::device_sync::exchange::Engine;
use crate::device_sync::identity::Identity;
use crate::device_sync::questions::{About, Answer, Before, Question, State};
use crate::device_sync::stamp::DeviceId;
use crate::events::CoreEvent;
use crate::inbound::device_sync::questions::MAX_QUESTION_CHARS;
use crate::model::ProjectSettings;
use crate::settings::{TierChoice, TierChoices};
use std::future::Future;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// A computer whose AI is played by the test, and a phone linked to it.
pub(super) fn linked() -> (Computer, Computer, FakeAgent) {
    linked_to(Computer::phone())
}

pub(super) fn linked_to(phone: Computer) -> (Computer, Computer, FakeAgent) {
    let computer = Computer::new();
    speaks(&computer, "fr");
    let agent = FakeAgent::install(&computer.core);
    phone.joins(&computer);
    (computer, phone, agent)
}

pub(super) fn speaks(c: &Computer, lang: &str) {
    let mut s = c.core.settings();
    s.profile.language = lang.into();
    c.core.save_settings(s).unwrap();
}

/// What it takes to go from `from` to `to`.
pub(super) fn way(from: &Computer, to: &Computer) -> (Arc<Identity>, Peer, Arc<dyn Engine>) {
    let now = from.core.inner.device_sync.now();
    let open = now.open.as_ref().unwrap();
    (open.identity.clone(), now.peers[&device(to)].clone(), open.engine.clone())
}

/// A connection from `from` to put questions to `to`. `None`: it answers none.
pub(super) fn goes(from: &Computer, to: &Computer) -> Option<Asking> {
    let (identity, peer, engine) = way(from, to);
    direct::ask(&identity, &peer, &engine, Arc::default()).unwrap()
}

pub(super) fn device(c: &Computer) -> DeviceId {
    DeviceId::parse(&c.id()).unwrap()
}

fn block<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(future)
}

pub(super) fn run(agent: &mut FakeAgent) -> FakeRun {
    block(agent.run())
}

/// The question number `n` of the test.
fn asked(n: u32, text: &str) -> Question {
    Question {
        id: format!("00000000-0000-4000-8000-{n:012}"),
        text: text.into(),
        lang: "fr".into(),
        meeting: About {
            title: "Point Hublot".into(),
            started_at: "2026-12-26T08:30:00Z".into(),
            live: true,
            transcript: "[00:10] Sophie : La livraison est prévue lundi.".into(),
            notes: "- Prévenir Karim".into(),
            ..About::default()
        },
        before: Vec::new(),
    }
}

/// What becomes of `question`, once it is over.
fn put(phone: &Computer, computer: &Computer, question: Question) -> (State, String) {
    let id = question.id.clone();
    let mut asking = goes(phone, computer).unwrap();
    over(&mut asking, &id, |asking| asking.put(question).unwrap())
}

fn over(asking: &mut Asking, id: &str, first: impl FnOnce(&mut Asking) -> Answer) -> (State, String) {
    let mut answer = first(asking);
    until("the question is over", || {
        if answer.state == State::Running {
            answer = asking.wait(id).unwrap();
        }
        answer.state != State::Running
    });
    (answer.state, std::mem::take(&mut answer.text))
}

pub(super) fn count(c: &Computer, table: &str) -> i64 {
    c.core.inner.db.with(|c| c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))).unwrap()
}

/// What the group calls the object `id` of `c`.
pub(super) fn uid(c: &Computer, kind: &str, id: &str) -> String {
    let named = "SELECT uid FROM sync_objects WHERE kind=?1 AND local_id=?2";
    c.core.inner.db.with(|c| c.query_row(named, [kind, id], |r| r.get(0))).unwrap()
}

/// The meeting « Hublot », on both, as the group calls it, with its number on the computer.
pub(super) fn shared(computer: &Computer, phone: &Computer) -> (String, String) {
    let id = meeting(&computer.core.inner.db, "Hublot", &["Bonjour Camille."]);
    computer.core.inner.emit(CoreEvent::MeetingsChanged);
    until("the meeting is on the phone", || count(phone, "live_meetings") == 1);
    (uid(computer, "meeting", &id), id)
}

#[test]
fn a_question_of_the_phone_is_answered_by_the_ai_of_the_computer() {
    let (computer, phone, mut agent) = linked();
    let mut events = computer.core.subscribe();
    let mut question = asked(1, "Quand est prévue la livraison ?");
    question.before = vec![Before { question: "Qui prévient Karim ?".into(), answer: "Sophie.".into() }];
    let id = question.id.clone();
    let mut asking = goes(&phone, &computer).unwrap();
    assert_eq!(asking.put(question).unwrap().state, State::Running);

    let run = run(&mut agent);
    for told in [
        "Point Hublot, commencée le 2026-12-26 à ",
        "Elle continue",
        "**Question : Quand est prévue la livraison ?**",
        "[00:10] Sophie : La livraison est prévue lundi.",
        "- Prévenir Karim",
        "- Question : Qui prévient Karim ?\n  Réponse : Sophie.",
        "réponds en français",
        "TL;DR",
    ] {
        assert!(run.req.prompt.contains(told), "{told:?} is not in:\n{}", run.req.prompt);
    }
    // As a request made there: it reads, and nothing else.
    assert!(matches!(run.req.tools, ToolAccess::ReadOnly { .. }));
    assert!(matches!(run.req.session, SessionMode::None));
    assert_eq!(run.req.max_tool_calls, computer.core.settings().agent.live_tool_budget);

    // Not over yet: said after a moment.
    assert_eq!(asking.wait(&id).unwrap().state, State::Running);
    run.answer("TL;DR: Lundi.\n\nSophie l'a dit.\n\nSources : [00:10] Sophie");
    let answer = over(&mut asking, &id, |asking| asking.wait(&id).unwrap());
    assert_eq!(answer, (State::Done, "TL;DR: Lundi.\n\nSophie l'a dit.\n\nSources : [00:10] Sophie".into()));
    asking.over(&id).unwrap();

    // Nothing of it was written there, nor shown.
    assert_eq!((count(&computer, "requests"), count(&computer, "jobs"), count(&computer, "meetings")), (0, 0, 0));
    while let Ok(e) = events.try_recv() {
        assert!(!matches!(e, CoreEvent::Request(_) | CoreEvent::Notify { .. } | CoreEvent::MeetingsChanged), "{e:?}");
    }
    // It is forgotten once the phone has it.
    until("it is forgotten", || goes(&phone, &computer).unwrap().wait(&id).unwrap().state == State::Unknown);
}

/// The phone was asleep: it puts it again, without knowing whether it had arrived.
#[test]
fn a_question_put_again_is_answered_once() {
    let (computer, phone, mut agent) = linked();
    let first = goes(&phone, &computer).unwrap().put(asked(1, "Quand ?")).unwrap();
    assert_eq!(first.state, State::Running);
    let run = run(&mut agent);
    assert_eq!(goes(&phone, &computer).unwrap().put(asked(1, "Quand ?")).unwrap().state, State::Running);
    run.answer("Lundi.");
    assert_eq!(put(&phone, &computer, asked(1, "Quand ?")), (State::Done, "Lundi.".into()));
    assert_eq!(agent.pending(), 0);
}

#[test]
fn two_are_answered_at_once_and_the_next_one_waits_for_its_turn() {
    let (computer, phone, mut agent) = linked();
    let mut asking = goes(&phone, &computer).unwrap();
    for n in 1..=4 {
        assert_eq!(asking.put(asked(n, &format!("Question {n}"))).unwrap().state, State::Running);
    }
    let (first, _second) = (run(&mut agent), run(&mut agent));
    thread::sleep(A_WHILE);
    assert_eq!(agent.pending(), 0);
    // One that waits and is given up never goes to the AI.
    goes(&phone, &computer).unwrap().over(&asked(3, "").id).unwrap();
    until("it is given up", || asking.wait(&asked(3, "").id).unwrap().state == State::Unknown);
    first.answer("Lundi.");
    let next = run(&mut agent);
    assert!(next.req.prompt.contains("Question 4"), "{}", next.req.prompt);
}

#[test]
fn a_question_given_up_stops_the_agent() {
    let (computer, phone, mut agent) = linked();
    let mut asking = goes(&phone, &computer).unwrap();
    asking.put(asked(1, "Quand ?")).unwrap();
    let run = run(&mut agent);
    asking.over(&asked(1, "").id).unwrap();
    until("the agent is stopped", || run.abandoned());
}

#[test]
fn a_device_taken_out_of_the_group_gets_no_answer() {
    let (computer, phone, mut agent) = linked();
    let mut asking = goes(&phone, &computer).unwrap();
    asking.put(asked(1, "Quand ?")).unwrap();
    let run = run(&mut agent);
    computer.core.device_sync_remove_device(&phone.id()).unwrap();
    until("the agent is stopped", || run.abandoned());
    // Whoever holds it may keep the connection it had.
    assert!(asking.put(asked(2, "Et la suite ?")).is_err());
    thread::sleep(A_WHILE);
    assert_eq!(agent.pending(), 0);
}

/// What the phone has not heard of yet: the computer looks again, before and while its AI answers.
#[test]
fn what_is_confidential_on_the_computer_never_goes_to_an_ai() {
    let (computer, phone, mut agent) = linked();
    let (uid_of_it, id) = shared(&computer, &phone);
    let about = |n| {
        let mut question = asked(n, "Quand ?");
        question.meeting.uid = Some(uid_of_it.clone());
        question
    };
    let mut asking = goes(&phone, &computer).unwrap();
    asking.put(about(1)).unwrap();
    let run = run(&mut agent);
    computer.core.set_confidential(&id, true).unwrap();
    assert_eq!(
        over(&mut asking, &about(1).id, |a| a.wait(&about(1).id).unwrap()),
        (State::Failed, "les réunions utilisées ont changé entre-temps".into())
    );
    assert!(run.abandoned());
    let refused = (State::Refused, "réunion confidentielle : aucun appel IA".to_string());
    assert_eq!(put(&phone, &computer, about(2)), refused);
    // In the trash, it is no less confidential.
    computer.core.trash_meeting(&id).unwrap();
    assert_eq!(put(&phone, &computer, about(3)), refused);
    assert_eq!(agent.pending(), 0);
}

#[test]
fn nothing_goes_to_an_ai_from_a_confidential_project() {
    let (computer, phone, mut agent) = linked();
    let project = computer.core.create_project("Cygne").unwrap().project.id;
    until("the project is on the phone", || count(&phone, "projects") == 1);
    let of_it = uid(&computer, "project", &project.to_string());
    let about = |n| {
        let mut question = asked(n, "Quand ?");
        question.meeting.project = Some(of_it.clone());
        question
    };
    let mut asking = goes(&phone, &computer).unwrap();
    asking.put(about(1)).unwrap();
    let run = run(&mut agent);
    computer.core.set_project_settings(project, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    assert_eq!(
        over(&mut asking, &about(1).id, |a| a.wait(&about(1).id).unwrap()),
        (State::Failed, "les réunions utilisées ont changé entre-temps".into())
    );
    assert!(run.abandoned());
    assert_eq!(put(&phone, &computer, about(2)), (State::Refused, "projet confidentiel : aucun appel IA".into()));
    assert_eq!(agent.pending(), 0);
}

/// Its settings are those of the meeting's project, as this computer has it.
#[test]
fn a_question_goes_by_the_project_of_its_meeting() {
    let (computer, phone, mut agent) = linked();
    let (uid_of_it, id) = shared(&computer, &phone);
    let mut own = FakeAgent::new(Behaviour { deaf: false, resume: false });
    let its = TierChoices { search: TierChoice { agent: own.id.clone(), ..Default::default() }, ..Default::default() };
    let project = computer.core.create_project("Cygne").unwrap().project.id;
    computer.core.set_project_settings(project, &ProjectSettings { agent: Some(its), ..Default::default() }).unwrap();
    computer.core.set_meeting_project(&id, Some(project)).unwrap();
    computer.core.inner.db.add_action(&id, None, "Prévenir le port", None).unwrap();
    let before = computer.core.create_project("Verger").unwrap().project.id;
    until("the other project is on the phone", || count(&phone, "projects") == 2);
    let before = uid(&computer, "project", &before.to_string());
    // The phone has not heard that the meeting is in a project, or that it is in another one.
    for (n, told) in [(1, None), (2, Some(before))] {
        let mut question = asked(n, "Où en est-on ?");
        question.meeting.uid = Some(uid_of_it.clone());
        question.meeting.project = told;
        goes(&phone, &computer).unwrap().put(question).unwrap();
        let run = run(&mut own);
        assert!(run.req.prompt.contains("## Projet « Cygne » de la réunion"), "{}", run.req.prompt);
        assert!(run.req.prompt.contains("- action : Prévenir le port"), "{}", run.req.prompt);
        run.answer("Le port est prévenu.");
    }
    assert_eq!(agent.pending(), 0);
}

/// Said on the computer, these are commands. From a phone, each is a question like any other.
#[test]
fn a_question_commands_nothing_on_the_computer() {
    let (computer, phone, mut agent) = linked();
    let (_, id) = shared(&computer, &phone);
    let notes = computer.core.inner.db.public_notes(&id, "fr").unwrap().len();
    for (n, text) in (1..).zip(["arrête l'écoute", "annule", "note que Karim est prévenu", "vérifie la date"]) {
        let mut asking = goes(&phone, &computer).unwrap();
        asking.put(asked(n, text)).unwrap();
        let run = run(&mut agent);
        assert!(run.req.prompt.contains(&format!("**Question : {text}**")), "{}", run.req.prompt);
        run.answer("Rien.");
        assert_eq!(over(&mut asking, &asked(n, "").id, |a| a.wait(&asked(n, "").id).unwrap()), (State::Done, "Rien.".into()));
    }
    assert_eq!(count(&computer, "requests"), 0);
    assert_eq!(computer.core.inner.db.public_notes(&id, "fr").unwrap().len(), notes);
}

/// Only an order to publish is refused without the AI.
#[test]
fn a_question_that_names_a_publication_is_answered() {
    let (computer, phone, mut agent) = linked();
    for (n, text) in (1..).zip(["Qui envoie le devis ?", "Cherche sur Slack ce qu'a dit Paul"]) {
        let mut asking = goes(&phone, &computer).unwrap();
        assert_eq!(asking.put(asked(n, text)).unwrap().state, State::Running, "{text}");
        run(&mut agent).answer("Sophie.");
        assert_eq!(over(&mut asking, &asked(n, "").id, |a| a.wait(&asked(n, "").id).unwrap()), (State::Done, "Sophie.".into()));
    }
}

/// A question put `ago` seconds ago about a meeting of the computer, that is not on the phone.
fn of_the_computer(n: u32, uid: &str, ago: u32) -> Question {
    let meeting = About { uid: Some(uid.into()), yours: true, ago, ..About::default() };
    Question { meeting, ..asked(n, "Quand est prévue la livraison ?") }
}

/// The meeting that the computer listens to, and what the group calls it.
fn listened(computer: &Computer, title: &str) -> (String, String) {
    let db = &computer.core.inner.db;
    let id = live(db, Some(title));
    let uid = db.sync_listening(Some(&id), &[].into()).unwrap().meeting.unwrap().uid;
    (id, uid)
}

/// Said `ago` seconds ago in the meeting `id`, `at` its start.
fn say(db: &Db, id: &str, (at, ago): (f64, i64), text: &str, (private, is_echo): (bool, bool)) {
    let sentence = NewSegment {
        meeting_id: id.into(),
        ts: crate::db::utc_in(-ago),
        t0: Some(at),
        t1: Some(at + 4.0),
        channel: "them".into(),
        speaker: "Eux-1".into(),
        text: text.into(),
        private,
        is_echo,
    };
    db.insert_segment(&sentence).unwrap();
}

#[test]
fn a_question_about_what_this_computer_listens_to_is_answered_from_what_it_has() {
    let (computer, phone, mut agent) = linked();
    let (id, uid) = listened(&computer, "Point client Hublot");
    let db = &computer.core.inner.db;
    say(db, &id, (30.0, 90), "La livraison est prévue lundi.", (false, false));
    say(db, &id, (50.0, 70), "Un mot entre nous.", (true, false));
    say(db, &id, (60.0, 60), "La livraison, dit l'écho.", (false, true));
    for (text, private) in [("Prévenir Karim", false), ("Rien que pour moi", true)] {
        let line = NewNote { meeting_id: &id, text, source: "user", kind: "text", at_s: Some(32.0), private, ts: None };
        db.insert_note(&line).unwrap();
    }
    // What the phone says of it, if it says anything, is not looked at.
    let mut question = of_the_computer(1, &uid, 0);
    (question.meeting.title, question.meeting.transcript) = ("Atelier".into(), "[00:01] Sophie : Autre chose.".into());
    question.before = vec![Before { question: "Qui prévient Karim ?".into(), answer: "Sophie.".into() }];
    let mut asking = goes(&phone, &computer).unwrap();
    asking.put(question).unwrap();
    let first = run(&mut agent);
    let prompt = &first.req.prompt;
    for told in [
        "Réunion : Point client Hublot, commencée le ",
        "Elle continue.",
        "**Question : Quand est prévue la livraison ?**",
        "[00:30] Intervenant 1 : La livraison est prévue lundi.",
        "Prévenir Karim",
        "- Question : Qui prévient Karim ?\n  Réponse : Sophie.",
    ] {
        assert!(prompt.contains(told), "{told:?} is not in:\n{prompt}");
    }
    for secret in ["entre nous", "dit l'écho", "Rien que pour moi", "Atelier", "Autre chose", "a été posée à ["] {
        assert!(!prompt.contains(secret), "{secret:?} is in:\n{prompt}");
    }
    first.answer("TL;DR: Lundi.");
    let first = of_the_computer(1, "", 0).id;
    assert_eq!(over(&mut asking, &first, |a| a.wait(&first).unwrap()), (State::Done, "TL;DR: Lundi.".into()));
    // Nothing of it shows on this computer.
    assert_eq!((count(&computer, "requests"), count(&computer, "jobs")), (0, 0));

    // More was said since it was put: by the clock of this computer.
    say(db, &id, (90.0, 20), "Finalement mardi.", (false, false));
    goes(&phone, &computer).unwrap().put(of_the_computer(2, &uid, 40)).unwrap();
    let prompt = run(&mut agent).req.prompt.clone();
    assert!(prompt.contains("[01:30] Intervenant 1 : Finalement mardi.") && prompt.contains("a été posée à [00:34]"), "{prompt}");
}

/// It is looked at when the question comes, not when its turn does.
#[test]
fn a_question_that_waits_for_its_turn_keeps_its_place() {
    let (computer, phone, mut agent) = linked();
    let (id, uid) = listened(&computer, "Point client Hublot");
    let db = &computer.core.inner.db;
    say(db, &id, (30.0, 90), "La livraison est prévue lundi.", (false, false));
    let mut asking = goes(&phone, &computer).unwrap();
    for n in 1..=3 {
        asking.put(of_the_computer(n, &uid, 0)).unwrap();
    }
    let (first, _second) = (run(&mut agent), run(&mut agent));
    // To the second: what is said in the same one is not after it.
    thread::sleep(Duration::from_millis(1_100));
    say(db, &id, (110.0, 0), "Finalement mardi.", (false, false));
    first.answer("Lundi.");
    let prompt = run(&mut agent).req.prompt.clone();
    assert!(prompt.contains("Finalement mardi.") && prompt.contains("a été posée à [00:34]"), "{prompt}");
}

#[test]
fn a_meeting_of_this_computer_is_answered_about_while_it_may_be_read() {
    let (computer, phone, mut agent) = linked();
    let (id, uid) = listened(&computer, "Atelier Cygne");
    let mut asking = goes(&phone, &computer).unwrap();
    asking.put(of_the_computer(1, &uid, 0)).unwrap();
    let first = run(&mut agent);
    computer.core.set_confidential(&id, true).unwrap();
    until("the agent is stopped", || first.abandoned());
    let ask = |n, uid: &str| put(&phone, &computer, of_the_computer(n, uid, 0));
    let refused = |why: &str| (State::Refused, why.to_string());
    assert_eq!(ask(2, &uid), refused("réunion confidentielle : aucun appel IA"));

    let secret = computer.core.create_project("Verger").unwrap().project.id;
    let (id, uid) = listened(&computer, "Atelier Verger");
    computer.core.set_meeting_project(&id, Some(secret)).unwrap();
    computer.core.set_project_settings(secret, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    assert_eq!(ask(3, &uid), refused("réunion confidentielle : aucun appel IA"));

    // Over, then in the trash, then gone.
    let (id, uid) = listened(&computer, "Atelier Hublot");
    computer.core.inner.db.with(|c| c.execute("UPDATE meetings SET status='done' WHERE id=?1", [&id])).unwrap();
    let gone = refused("cette réunion n'est plus sur l'ordinateur");
    computer.core.trash_meeting(&id).unwrap();
    assert_eq!(ask(4, &uid), gone);
    computer.core.delete_meeting(&id).unwrap();
    assert_eq!((ask(5, &uid), ask(6, "00000000-0000-4000-8000-00000000abcd")), (gone.clone(), gone));
    assert_eq!(agent.pending(), 0);
}

/// The phone may think that it is in another one.
#[test]
fn a_meeting_of_this_computer_is_in_the_project_it_has_here() {
    let (computer, phone, mut agent) = linked();
    let [cygne, verger] = ["Cygne", "Verger"].map(|name| computer.core.create_project(name).unwrap().project.id);
    until("the projects are on the phone", || count(&phone, "projects") == 2);
    let (id, uid_of_it) = listened(&computer, "Atelier");
    computer.core.inner.db.add_action(&id, None, "Prévenir le port", None).unwrap();
    let verger = uid(&computer, "project", &verger.to_string());
    for (n, project) in [(1, None), (2, Some(cygne))] {
        computer.core.set_meeting_project(&id, project).unwrap();
        let mut question = of_the_computer(n, &uid_of_it, 0);
        question.meeting.project = Some(verger.clone());
        goes(&phone, &computer).unwrap().put(question).unwrap();
        let run = run(&mut agent);
        assert_eq!(run.req.prompt.contains("## Projet « Cygne » de la réunion"), project.is_some(), "{}", run.req.prompt);
        assert!(!run.req.prompt.contains("Verger"), "{}", run.req.prompt);
        // Its lock stops the agent, project or not.
        if project.is_none() {
            run.answer("Le port est prévenu.");
        } else {
            computer.core.set_confidential(&id, true).unwrap();
            until("the agent is stopped", || run.abandoned());
        }
    }
}

/// The phone may be in another language than the computer.
#[test]
fn what_is_not_asked_is_refused_in_the_language_of_the_phone() {
    let (computer, phone, mut agent) = linked();
    let refused = |n, text: &str, lang: &str| {
        let (state, why) = put(&phone, &computer, Question { lang: lang.into(), ..asked(n, text) });
        assert_eq!(state, State::Refused);
        why
    };
    assert_eq!(refused(1, "  ", "fr"), "la demande est vide");
    assert_eq!(refused(2, "  ", "en"), "the request is empty");
    let long = "é".repeat(MAX_QUESTION_CHARS + 1);
    assert_eq!(refused(3, &long, "fr"), "question trop longue (2000 caractères au plus)");
    assert_eq!(refused(4, &long, "en"), "question too long (2000 characters at most)");
    assert!(refused(5, "poste ça sur Slack", "en").starts_with("I never publish anything outside"));
    assert!(refused(6, "poste ça sur Slack", "fr").starts_with("Je ne publie rien à l'extérieur"));
    let mut s = computer.core.settings();
    s.agent.provider = "local".into();
    computer.core.save_settings(s).unwrap();
    assert!(refused(7, "Quand ?", "fr").starts_with("l'IA de cet ordinateur ne rédige que des comptes rendus"));
    assert!(refused(8, "Quand ?", "en").starts_with("the AI of this computer only writes summaries"));
    assert_eq!(agent.pending(), 0);
}

#[test]
fn the_answer_is_asked_for_in_the_language_of_the_phone() {
    let (computer, phone, mut agent) = linked();
    speaks(&computer, "en");
    for (n, lang, said) in [(1, "fr", "réponds en français"), (2, "en", "réponds en anglais")] {
        goes(&phone, &computer).unwrap().put(Question { lang: lang.into(), ..asked(n, "Quand ?") }).unwrap();
        let run = run(&mut agent);
        assert!(run.req.prompt.contains(said), "{}", run.req.prompt);
        run.answer("Lundi.");
    }
}

#[test]
fn an_ai_that_fails_is_told_in_words() {
    let (computer, phone, mut agent) = linked();
    let mut fails = |n, lang: &str, how: &dyn Fn(FakeRun)| {
        let id = asked(n, "").id;
        let mut asking = goes(&phone, &computer).unwrap();
        asking.put(Question { lang: lang.into(), ..asked(n, "Quand ?") }).unwrap();
        how(run(&mut agent));
        let (state, why) = over(&mut asking, &id, |a| a.wait(&id).unwrap());
        assert_eq!(state, State::Failed);
        why
    };
    let quota = |run: FakeRun| run.fail(AgentError::QuotaExhausted { agent: "Claude Code", resets_at: None });
    let (fr, en) = (fails(1, "fr", &quota), fails(2, "en", &quota));
    assert!(fr.contains("Claude Code") && en.contains("Claude Code") && fr != en, "{fr:?} {en:?}");
    assert_eq!(fails(3, "fr", &|run| run.answer(" \n")), "l'agent n'a rien répondu");
    assert_eq!(fails(4, "en", &|run| run.answer("")), "the agent gave no answer");
}

#[test]
fn an_internal_error_does_not_keep_the_phone_waiting() {
    let (computer, phone, agent) = linked();
    agent.while_preparing(|| panic!("the fake agent is broken"));
    let answer = put(&phone, &computer, asked(1, "Quand ?"));
    assert_eq!(answer, (State::Failed, "tâche interrompue par une erreur interne".into()));
}

/// The phone does not hear that it failed: it asks again once the computer is back.
#[test]
fn khairan_quits_on_the_computer_while_it_answers() {
    let (computer, phone, mut agent) = linked();
    let id = asked(1, "").id;
    let mut asking = goes(&phone, &computer).unwrap();
    asking.put(asked(1, "Quand ?")).unwrap();
    let run = run(&mut agent);
    let (port, since) = (computer.state().direct.port, std::time::Instant::now());
    let waits = thread::spawn(move || {
        loop {
            match asking.wait(&id) {
                Ok(answer) => assert_eq!(answer.state, State::Running),
                Err(_cut) => return,
            }
        }
    });
    let dir = computer.quits();
    assert!(since.elapsed() < LONG / 2, "{:?}", since.elapsed());
    waits.join().unwrap();
    assert!(run.abandoned());
    let computer = Computer::with(&dir, RHYTHM);
    until("the computer is back", || computer.state().direct.port == port);
    assert_eq!(goes(&phone, &computer).unwrap().wait(&asked(1, "").id).unwrap().state, State::Unknown);
}

#[test]
fn a_phone_answers_no_question() {
    let (computer, phone, _agent) = linked();
    until("the computer knows where the phone is", || computer.core.inner.device_sync.now().peers.contains_key(&device(&phone)));
    assert!(goes(&computer, &phone).is_none());
}
