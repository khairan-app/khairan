//! What a computer says of the meeting it listens to: nothing of one that is confidential, and whether it will come. And on the
//! phone, what was asked about it: it waits there for the meeting, and goes with it when it is not to come.

use super::asks_tests::{computer_and_phone, has_level};
use super::elsewhere::Elsewhere;
use super::meeting_testing::{live, meeting, say};
use super::questions::{LEVEL, Put};
use super::questions_tests::{answer, answering, goes, put, waiting, why};
use super::testing::*;
use crate::db::Db;
use crate::device_sync::listening::{Listened, Listening};
use crate::device_sync::state::Kind;
use std::collections::BTreeSet;

/// What is said of the meeting `id`, that is listened to.
fn listened(db: &Db, id: &str) -> Option<Listened> {
    db.sync_listening(Some(id), &BTreeSet::new()).unwrap().meeting
}

/// What the group calls the meeting `id`, that is listened to.
fn uid(db: &Db, id: &str) -> String {
    listened(db, id).unwrap().uid
}

/// Of `about`, those that will not come.
fn gone(db: &Db, about: &[&str]) -> Vec<String> {
    db.sync_listening(None, &about.iter().map(|uid| (*uid).to_string()).collect()).unwrap().gone
}

fn over(db: &Db, id: &str) {
    run(db, "UPDATE meetings SET status='done' WHERE id=?1", &[&id]);
}

#[test]
fn a_computer_says_which_meeting_it_listens_to() {
    let (computer, phone) = computer_and_phone();
    let hublot = project(&computer, "Hublot", "");
    sync(&computer, &phone);
    let m = live(&computer, Some("Point client Hublot"));
    ignore(computer.attach_meeting(&m, Some(hublot)).unwrap());
    let said = listened(&computer, &m).unwrap();
    assert_eq!((said.title.as_str(), said.app.as_deref(), said.paused), ("Point client Hublot", Some("teams"), false));
    assert!((120..180).contains(&said.seconds), "{}", said.seconds);
    let there = phone.find(Kind::Project, &said.project.unwrap()).unwrap();
    assert_eq!(phone.get_project(there).unwrap().unwrap().name, "Hublot");
    assert_eq!(uid(&computer, &m), said.uid, "it keeps its name");
    // Nothing of it goes with the rest.
    sync(&computer, &phone);
    assert_eq!(count(&phone, "meetings"), 0);

    // It comes under that name once it is over.
    say(&computer, &m, "On commence.");
    over(&computer, &m);
    sync(&computer, &phone);
    assert_eq!(phone.local(Kind::Meeting, &said.uid), Some(phone.meeting_of(&computer, &m)));
}

#[test]
fn a_meeting_says_no_more_than_what_there_is() {
    let (computer, _phone) = computer_and_phone();
    let m = live(&computer, None);
    run(&computer, "UPDATE meetings SET call_app=NULL, started_at='bientôt' WHERE id=?1", &[&m]);
    // The other devices were not told of the project yet.
    ignore(computer.attach_meeting(&m, Some(project(&computer, "Verger", ""))).unwrap());
    let said = listened(&computer, &m).unwrap();
    assert_eq!((said.title.as_str(), said.app, said.project, said.seconds), ("", None, None, 0));
}

#[test]
fn nothing_is_said_of_a_meeting_that_is_confidential() {
    let (computer, _phone) = computer_and_phone();
    let (m, of_project, trashed) = (live(&computer, Some("Cygne")), live(&computer, Some("Hublot")), live(&computer, Some("Verger")));
    let hublot = project(&computer, "Hublot", "");
    ignore(computer.attach_meeting(&of_project, Some(hublot)).unwrap());
    let about = [uid(&computer, &m), uid(&computer, &of_project), uid(&computer, &trashed)];
    let about: Vec<&str> = about.iter().map(String::as_str).collect();
    assert_eq!(gone(&computer, &about), Vec::<String>::new());

    computer.set_confidential(&m, true).unwrap();
    lock_project(&computer, hublot, true);
    // It is over first.
    over(&computer, &trashed);
    ignore(computer.trash_meeting(&trashed).unwrap());
    for id in [&m, &of_project, &trashed] {
        assert!(listened(&computer, id).is_none());
    }
    let mut all = about.clone();
    all.sort_unstable();
    assert_eq!(gone(&computer, &about), all);
    // One that nobody knows, and the sync off.
    assert!(listened(&computer, "ailleurs").is_none());
    let alone = Db::open_in_memory().unwrap();
    let m = live(&alone, Some("Cygne"));
    assert!(listened(&alone, &m).is_none());
}

#[test]
fn a_meeting_comes_when_there_is_something_in_it() {
    let (computer, phone) = computer_and_phone();
    let (full, empty, deleted) = (live(&computer, None), live(&computer, None), live(&computer, None));
    let [full_uid, empty_uid, deleted_uid] = [&full, &empty, &deleted].map(|id| uid(&computer, id));
    let about = [full_uid.as_str(), &empty_uid, &deleted_uid];
    say(&computer, &full, "On commence.");
    for id in [&full, &empty, &deleted] {
        over(&computer, id);
    }
    // Not looked at yet.
    assert_eq!(gone(&computer, &about), Vec::<String>::new());
    ignore(computer.delete_meeting(&deleted).unwrap());
    assert_eq!(gone(&computer, &about), [deleted_uid.as_str()]);
    sync(&computer, &phone);
    let mut none = [empty_uid.as_str(), &deleted_uid];
    none.sort_unstable();
    assert_eq!(gone(&computer, &about), none);
    assert_eq!((count(&phone, "meetings"), gone(&computer, &["autre"])), (1, vec!["autre".to_string()]));
    // The user looks at it again.
    say(&computer, &empty, "Une phrase de plus.");
    assert_eq!(gone(&computer, &about), [deleted_uid.as_str()]);
    // Listened to again.
    let again = meeting(&computer, "Atelier", &[]);
    let of_it = uid(&computer, &again);
    run(&computer, "UPDATE meetings SET status='live' WHERE id=?1", &[&again]);
    assert_eq!(gone(&computer, &[&of_it]), Vec::<String>::new());
}

/// The meeting `id` that `computer` listens to, as the phone is told of it.
fn heard(computer: &Device, id: &str) -> Elsewhere {
    let said = listened(computer, id).unwrap();
    let started_at = crate::db::utc_in(-i64::from(said.seconds));
    Elsewhere { uid: said.uid, device: computer.id, title: said.title, project: said.project, app: said.app, started_at }
}

/// The question `id`, that only `there` can answer.
fn put_there(id: &str, of: Option<&Device>, there: &Device) -> Put {
    Put { there: Some(there.id), ..put(id, of, true) }
}

/// What was asked about the meeting that is not here.
fn asked(phone: &Db, uid: &str) -> Vec<String> {
    phone.requests_elsewhere(uid).unwrap().into_iter().map(|r| r.query).collect()
}

/// `computer` says of the meetings that were asked about.
fn says(phone: &Db, computer: &Device, said: Listening) -> bool {
    phone.sync_heard(computer.id, &said).unwrap()
}

fn none_kept(phone: &Db) -> bool {
    phone.sync_elsewhere().unwrap().is_empty() && phone.sync_questions().unwrap().is_none()
}

#[test]
fn what_was_asked_about_a_meeting_waits_for_it() {
    let (computer, phone) = answering();
    let m = live(&computer, Some("Point client Hublot"));
    let there = heard(&computer, &m);
    let r = phone.sync_ask_elsewhere(&there, "  Qui prévient Karim ? ").unwrap();
    assert_eq!(
        (r.query.as_str(), r.status.as_str(), r.meeting_id.as_deref(), r.asked_about.as_deref()),
        ("Qui prévient Karim ?", "queued", None, Some(there.uid.as_str()))
    );
    assert!(phone.sync_elsewhere().unwrap() == [there.clone()]);
    assert_eq!(phone.get_request(&r.id).unwrap().unwrap().asked_about, r.asked_about);
    // Only that computer can say anything of it, and no AI of this phone is asked.
    assert_eq!(waiting(&phone), [put_there(&r.id, None, &computer)]);
    assert_eq!((count(&phone, "jobs"), count(&phone, "meetings")), (0, 0));
    assert!(goes(&phone, &r.id, &computer) && phone.sync_question_is_open(&r.id).unwrap());
    assert_eq!(waiting(&phone), [put_there(&r.id, Some(&computer), &computer)]);
    assert!(answer(&phone, &r.id, "Inès."));
    run(&phone, "UPDATE requests SET created_at=?2 WHERE id=?1", &[&r.id, &crate::db::utc_in(-60)]);
    let next = phone.sync_ask_elsewhere(&there, "Et la suite ?").unwrap();
    assert_eq!(asked(&phone, &there.uid), ["Qui prévient Karim ?", "Et la suite ?"]);

    // The meeting is over: it comes, and they are its own.
    say(&computer, &m, "On commence.");
    over(&computer, &m);
    sync(&computer, &phone);
    let here = phone.meeting_of(&computer, &m);
    let requests = phone.requests(&here).unwrap();
    assert_eq!(
        requests.iter().map(|r| (r.id.as_str(), r.answer_md.as_deref())).collect::<Vec<_>>(),
        [(r.id.as_str(), Some("Inès.")), (next.id.as_str(), None)]
    );
    assert!(requests.iter().all(|r| r.asked_about.is_none()) && phone.sync_elsewhere().unwrap().is_empty());
    // Any computer has the meeting now.
    assert_eq!(waiting(&phone), [put(&next.id, None, true), put(&r.id, Some(&computer), false)]);
    // One asked while it came is about the meeting that is here.
    let last = phone.sync_ask_elsewhere(&there, "Et après ?").unwrap();
    assert_eq!((last.meeting_id, last.asked_about), (Some(here), None));
    assert!(phone.sync_elsewhere().unwrap().is_empty());
}

#[test]
fn a_question_about_a_meeting_elsewhere_that_cannot_be_answered_is_refused_at_once() {
    let (computer, phone) = answering();
    let hublot = project(&computer, "Hublot", "");
    sync(&computer, &phone);
    let m = live(&computer, Some("Point client Hublot"));
    ignore(computer.attach_meeting(&m, Some(hublot)).unwrap());
    let there = heard(&computer, &m);
    let ask = |phone: &Db, text: &str| why(phone.sync_ask_elsewhere(&there, text));
    assert_eq!(ask(&phone, " \n"), "la demande est vide");
    assert_eq!(ask(&phone, &"é".repeat(2001)), "question trop longue (2000 caractères au plus)");
    let here: i64 = phone.local(Kind::Project, there.project.as_deref().unwrap()).unwrap().parse().unwrap();
    // Locked on the phone a moment ago: the computer does not know yet.
    lock_project(&phone, here, true);
    assert_eq!(ask(&phone, "Et la suite ?"), "projet confidentiel : aucun appel IA");
    lock_project(&phone, here, false);
    has_level(&phone, &computer, Some(LEVEL - 1));
    assert_eq!(
        ask(&phone, "Et la suite ?"),
        "mettez à jour Khairan sur « Ordinateur 1 » : sa version ne répond pas encore aux questions posées d'un autre appareil"
    );
    has_level(&phone, &computer, Some(LEVEL));
    run(&phone, "UPDATE sync_devices SET removed_at='2026-12-26T12:00:00Z' WHERE id=?1", &[&computer.id.to_string()]);
    assert_eq!(ask(&phone, "Et la suite ?"), "réunion introuvable");
    assert_eq!(ask(&Db::open_in_memory().unwrap(), "Et la suite ?"), "la synchronisation est arrêtée");
    assert_eq!((count(&phone, "requests"), count(&phone, "meetings_elsewhere")), (0, 0));
}

#[test]
fn what_was_asked_about_a_meeting_that_will_not_come_goes() {
    let (computer, phone) = answering();
    let laptop = Device::joining(3);
    sync(&computer, &laptop);
    sync(&computer, &phone);
    let (kept, lost) = (live(&computer, Some("Cygne")), live(&computer, Some("Hublot")));
    let (kept, lost) = (heard(&computer, &kept), heard(&computer, &lost));
    let ids = [&kept, &lost].map(|m| phone.sync_ask_elsewhere(m, "Et la suite ?").unwrap().id);
    let gone = |uid: &str| Listening { meeting: None, gone: vec![uid.to_string()] };
    assert!(!says(&phone, &laptop, gone(&lost.uid)), "it is not a meeting of that one");
    assert!(!says(&phone, &computer, gone("ailleurs")) && !says(&phone, &computer, Listening::default()));
    assert_eq!(phone.sync_elsewhere().unwrap().len(), 2);
    assert!(says(&phone, &computer, gone(&lost.uid)));
    assert!(phone.sync_elsewhere().unwrap() == [kept]);
    assert!(phone.get_request(&ids[0]).unwrap().is_some() && phone.get_request(&ids[1]).unwrap().is_none());
    assert!(asked(&phone, &lost.uid).is_empty());
}

#[test]
fn a_meeting_elsewhere_is_called_what_the_computer_calls_it() {
    let (computer, phone) = answering();
    let hublot = project(&computer, "Hublot", "");
    sync(&computer, &phone);
    let m = live(&computer, None);
    let first = heard(&computer, &m);
    ignore(phone.sync_ask_elsewhere(&first, "Et la suite ?").unwrap());
    let says_now = || {
        let meeting = listened(&computer, &m);
        says(&phone, &computer, Listening { meeting, gone: vec![] })
    };
    assert!(!says_now(), "nothing changed");
    run(&computer, "UPDATE meetings SET title='Point client', call_app=NULL WHERE id=?1", &[&m]);
    ignore(computer.attach_meeting(&m, Some(hublot)).unwrap());
    assert!(says_now() && !says_now());
    let now = phone.sync_elsewhere().unwrap().remove(0);
    assert_eq!((now.title.as_str(), now.app.as_deref(), now.started_at == first.started_at), ("Point client", None, true));
    assert!(now.project.is_some_and(|uid| phone.local(Kind::Project, &uid).is_some()));
}

#[test]
fn a_meeting_elsewhere_is_not_waited_for_without_end() {
    let (computer, phone) = answering();
    let asks = |title: &str| {
        let there = heard(&computer, &live(&computer, Some(title)));
        ignore(phone.sync_ask_elsewhere(&there, "Et la suite ?").unwrap());
        there
    };
    assert!(!phone.sync_settle_elsewhere().unwrap(), "there is none");
    let old = asks("Cygne");
    assert!(!phone.sync_settle_elsewhere().unwrap());
    let days = |n: i64| crate::db::utc_in(-n * 86_400 + 60);
    run(&phone, "UPDATE meetings_elsewhere SET started_at=?1", &[&days(30)]);
    assert!(!phone.sync_settle_elsewhere().unwrap());
    let other = asks("Hublot");
    run(&phone, "UPDATE meetings_elsewhere SET started_at=?1 WHERE uid=?2", &[&days(31), &old.uid]);
    assert!(phone.sync_settle_elsewhere().unwrap());
    assert!(phone.sync_elsewhere().unwrap() == [other]);
    // Its computer left the group.
    run(&phone, "UPDATE sync_devices SET removed_at='2026-12-26T12:00:00Z' WHERE id=?1", &[&computer.id.to_string()]);
    assert!(phone.sync_settle_elsewhere().unwrap() && none_kept(&phone));
    assert_eq!(count(&phone, "requests"), 0);
}

/// An exchange is not the only way: the user may open the file of the meeting.
#[test]
fn a_meeting_that_came_by_another_way_has_what_was_asked_about_it() {
    let (computer, phone) = answering();
    let there = heard(&computer, &live(&computer, Some("Cygne")));
    let r = phone.sync_ask_elsewhere(&there, "Et la suite ?").unwrap();
    let here = meeting(&phone, "Cygne", &["On commence."]);
    run(&phone, "INSERT INTO meeting_shares (meeting_id, share_id) VALUES (?1, ?2)", &[&here, &there.uid]);
    assert!(phone.sync_settle_elsewhere().unwrap() && phone.sync_elsewhere().unwrap().is_empty());
    assert_eq!(phone.get_request(&r.id).unwrap().unwrap().meeting_id, Some(here));
    assert_eq!(waiting(&phone), [put(&r.id, None, true)]);
}

#[test]
fn a_phone_that_leaves_the_group_forgets_the_meetings_elsewhere() {
    let (computer, phone) = answering();
    let there = heard(&computer, &live(&computer, Some("Cygne")));
    let r = phone.sync_ask_elsewhere(&there, "Et la suite ?").unwrap();
    assert!(goes(&phone, &r.id, &computer) && answer(&phone, &r.id, "Inès."));
    phone.stop_device_sync().unwrap();
    assert!(none_kept(&phone));
    assert_eq!(count(&phone, "requests"), 0);
}

#[test]
fn nothing_more_goes_about_a_meeting_whose_project_is_locked_here() {
    let (computer, phone) = answering();
    let hublot = project(&computer, "Hublot", "");
    sync(&computer, &phone);
    let m = live(&computer, Some("Point client Hublot"));
    ignore(computer.attach_meeting(&m, Some(hublot)).unwrap());
    let there = heard(&computer, &m);
    let here: i64 = phone.local(Kind::Project, there.project.as_deref().unwrap()).unwrap().parse().unwrap();
    let [first, next] = ["un", "deux"].map(|text| phone.sync_ask_elsewhere(&there, text).unwrap().id);
    assert!(goes(&phone, &first, &computer));
    lock_project(&phone, here, true);
    // The computer that has one is to stop.
    assert_eq!(waiting(&phone), [Put { is_open: false, ..put_there(&first, Some(&computer), &computer) }]);
    assert!(!goes(&phone, &next, &computer) && !phone.sync_question_is_open(&first).unwrap());
}

/// What `phone` shows of the meetings elsewhere, once `heard` was: the name of each, its project here, how many questions wait for
/// it, and its number here.
fn shown(phone: &Db, heard: Vec<Elsewhere>) -> Vec<(String, Option<i64>, u32, Option<String>)> {
    let shown = phone.sync_shown_elsewhere(heard).unwrap();
    shown.into_iter().map(|s| (s.meeting.title, s.project, s.asked, s.here)).collect()
}

#[test]
fn a_phone_shows_the_meetings_it_heard_of_and_those_it_asked_about() {
    let (computer, phone) = answering();
    assert!(shown(&phone, vec![]).is_empty());
    let hublot = project(&computer, "Hublot", "");
    sync(&computer, &phone);
    let here: i64 = phone.local(Kind::Project, &computer.uid(Kind::Project, hublot)).unwrap().parse().unwrap();
    let (m, other) = (live(&computer, Some("Point client Hublot")), live(&computer, Some("Atelier Verger")));
    ignore(computer.attach_meeting(&m, Some(hublot)).unwrap());
    let (there, before) = (heard(&computer, &m), heard(&computer, &other));
    let title = || there.title.clone();
    assert_eq!(shown(&phone, vec![there.clone()]), [(title(), Some(here), 0, None)]);
    let [_, second] = ["un", "deux"].map(|text| phone.sync_ask_elsewhere(&there, text).unwrap().id);
    // Each once, as it is called now.
    let renamed = Elsewhere { title: "Point Hublot".into(), ..there.clone() };
    let both = [("Point Hublot".to_string(), Some(here), 2, None), (before.title.clone(), None, 0, None)];
    assert_eq!(shown(&phone, vec![renamed.clone(), before, renamed]), both);
    assert_eq!(shown(&phone, vec![]), [(title(), Some(here), 2, None)]);
    // The user thinks better of one: nothing of it is waited for.
    assert!(phone.finish_request(&second, "cancelled", None, None, &[], None).unwrap());
    assert_eq!(shown(&phone, vec![]), [(title(), Some(here), 1, None)]);
    // One the phone was not told of.
    let unknown = Elsewhere { uid: "autre".into(), project: Some("inconnu".into()), ..there.clone() };
    assert_eq!(shown(&phone, vec![unknown])[0], (title(), None, 0, None));

    // The user hides the project on the phone, or shows it again.
    lock_project(&phone, here, true);
    assert!(shown(&phone, vec![there.clone()]).is_empty() && shown(&phone, vec![]).is_empty());
    lock_project(&phone, here, false);

    // It came: it is one of the meetings here, that the user may move, lock or throw away.
    say(&computer, &m, "On commence.");
    over(&computer, &m);
    sync(&computer, &phone);
    let id = phone.meeting_of(&computer, &m);
    let now = || shown(&phone, vec![there.clone()]);
    assert_eq!(now(), [(title(), Some(here), 0, Some(id.clone()))]);
    assert!(shown(&phone, vec![]).is_empty());
    ignore(phone.attach_meeting(&id, None).unwrap());
    assert_eq!(now(), [(title(), None, 0, Some(id.clone()))]);
    phone.set_confidential(&id, true).unwrap();
    assert!(now().is_empty());
    phone.set_confidential(&id, false).unwrap();
    assert_eq!(now().len(), 1);
    ignore(phone.trash_meeting(&id).unwrap());
    assert!(now().is_empty());
}

#[test]
fn an_answer_about_a_meeting_elsewhere_goes_to_an_ai_again_until_something_is_withdrawn() {
    let (computer, phone) = answering();
    let hublot = project(&computer, "Hublot", "");
    sync(&computer, &phone);
    let m = live(&computer, Some("Point client Hublot"));
    ignore(computer.attach_meeting(&m, Some(hublot)).unwrap());
    let there = heard(&computer, &m);
    let here: i64 = phone.local(Kind::Project, there.project.as_deref().unwrap()).unwrap().parse().unwrap();
    let asks = |text: &str| {
        let r = phone.sync_ask_elsewhere(&there, text).unwrap();
        assert!(goes(&phone, &r.id, &computer) && answer(&phone, &r.id, text));
    };
    let sent_again = || {
        let answers = phone.replayable_elsewhere(&there.uid).unwrap().into_iter().filter_map(|r| r.answer_md);
        answers.collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>()
    };
    let (secret, of_project) = (note(&phone, "Budget", "Le budget de Hublot."), meeting(&phone, "Atelier Hublot", &["On commence."]));
    ignore(phone.attach_meeting(&of_project, Some(here)).unwrap());
    asks("un");
    assert_eq!(sent_again(), ["un"]);
    lock(&phone, secret, true);
    assert!(sent_again().is_empty(), "it may quote the note");
    asks("deux");
    assert_eq!(sent_again(), ["deux"]);
    phone.set_confidential(&of_project, true).unwrap();
    assert!(sent_again().is_empty(), "it may quote the meeting");
    assert!(phone.requests_elsewhere(&there.uid).unwrap().iter().all(|r| r.answer_md.is_some()), "the user still reads them");
}
