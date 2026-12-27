//! The summaries the user asks a computer for from another device: written once, by one computer, never of what is
//! confidential.

use super::asks::{LEVEL, Settled};
use super::copies_tests::{back_up, put_back};
use super::meeting_testing::*;
use super::testing::*;
use crate::db::Db;
use crate::inbound::device_sync::MAX_ASKS;
use crate::model::{AskedReport, AskedReportState::*, JobKind};

/// A computer and a phone, linked.
pub(super) fn computer_and_phone() -> (Device, Device) {
    let (computer, phone) = (Device::first(1), Device::joining(2));
    is_a_phone(&phone);
    sync(&computer, &phone);
    (computer, phone)
}

pub(super) fn is_a_phone(d: &Device) {
    run(d, "UPDATE sync_devices SET type='phone' WHERE id=?1", &[&d.id.to_string()]);
}

/// `d` was last in touch with `with` at `at`, as an exchange leaves it.
pub(super) fn in_touch(d: &Device, with: &Device, at: &str) {
    d.sync_exchanged(with.id, Ok("wifi")).unwrap();
    run(d, "UPDATE sync_peers SET last_at=?2 WHERE device=?1", &[&with.id.to_string(), &at]);
}

/// `d` was told that the version of `of` is of the level `level`.
pub(super) fn has_level(d: &Device, of: &Device, level: Option<i64>) {
    run(d, "UPDATE sync_devices SET level=?2 WHERE id=?1", &[&of.id.to_string(), &level]);
}

/// The summaries to be written here.
fn to_write(db: &Db) -> Vec<String> {
    column(db, "SELECT meeting_id FROM jobs WHERE type='report' AND status IN ('pending', 'running') ORDER BY id")
}

/// The computer looks at what it is asked: the meetings it queues.
fn looks(d: &Device) -> Vec<String> {
    d.sync_settle_asks().unwrap().queued
}

/// The summary being written fails.
fn fails(d: &Device) {
    let job = d.claim_job(&[JobKind::Report]).unwrap().unwrap();
    assert!(d.finish_job(&job, "error", Some("l'agent ne répond pas")).unwrap());
}

fn asked(id: &str, state: crate::model::AskedReportState) -> Vec<AskedReport> {
    vec![AskedReport { meeting_id: id.into(), computer: "Ordinateur 1".into(), state }]
}

#[test]
fn a_summary_asked_for_on_the_phone_is_written_once_and_comes_back() {
    let (computer, phone) = computer_and_phone();
    let m = meeting(&phone, "Atelier Brindille", &["On commence.", "Inès prépare la démo."]);
    phone.sync_ask_report(&m).unwrap();
    assert_eq!(phone.sync_asked_reports().unwrap(), asked(&m, Waiting));
    sync(&computer, &phone);
    let there = computer.meeting_of(&phone, &m);
    assert_eq!(to_write(&computer), Vec::<String>::new(), "what is received starts nothing by itself");

    assert_eq!(computer.sync_settle_asks().unwrap(), Settled { news: true, queued: vec![there.clone()], asked: vec![] });
    assert_eq!(to_write(&computer), [there.as_str()]);
    assert_eq!(computer.sync_settle_asks().unwrap(), Settled::default(), "once");
    sync(&computer, &phone);
    assert_eq!(phone.sync_asked_reports().unwrap(), asked(&m, Writing));
    assert_eq!(phone.sync_take_reports().unwrap(), Vec::<String>::new());

    let job = computer.claim_job(&[JobKind::Report]).unwrap().unwrap();
    summarize(&computer, &there, "# Atelier", &[], &["Inès: préparer la démo"]);
    assert!(computer.finish_job(&job, "done", None).unwrap());
    assert_eq!(looks(&computer), Vec::<String>::new());
    sync(&computer, &phone);
    assert_eq!(phone.get_report(&m).unwrap().unwrap().markdown, "# Atelier");
    assert_eq!(phone.sync_take_reports().unwrap(), [m.as_str()]);
    assert_eq!((phone.sync_take_reports().unwrap(), phone.sync_asked_reports().unwrap()), (vec![], vec![]), "told once");

    // Nothing is left of it anywhere.
    sync(&computer, &phone);
    assert!(computer.sync_settle_asks().unwrap().news);
    sync(&computer, &phone);
    for d in [&computer, &phone] {
        assert_eq!(column(d, "SELECT asks || answers FROM sync_devices"), ["[][]", "[][]"]);
    }
    assert_eq!(to_write(&computer), Vec::<String>::new());
}

#[test]
fn one_that_could_not_be_written_says_so_and_may_be_asked_for_again() {
    let (computer, phone) = computer_and_phone();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&m).unwrap();
    sync(&computer, &phone);
    assert_eq!(looks(&computer).len(), 1);
    fails(&computer);
    let settled = Settled { news: true, ..Settled::default() };
    assert_eq!(computer.sync_settle_asks().unwrap(), settled, "nothing is tried again by itself");
    assert_eq!(computer.sync_settle_asks().unwrap(), Settled::default());
    sync(&computer, &phone);
    assert_eq!(phone.sync_asked_reports().unwrap(), asked(&m, Failed));

    phone.sync_ask_report(&m).unwrap();
    assert_eq!(phone.sync_asked_reports().unwrap(), asked(&m, Waiting), "one ask for a meeting, the last");
    sync(&computer, &phone);
    assert_eq!(looks(&computer).len(), 1);
    fails(&computer);
    assert_eq!(looks(&computer), Vec::<String>::new());
    // The user has it written there.
    let there = computer.meeting_of(&phone, &m);
    computer.queue_report_again(&there, false).unwrap();
    assert!(computer.sync_settle_asks().unwrap().news);
    sync(&computer, &phone);
    assert_eq!(phone.sync_asked_reports().unwrap(), asked(&m, Writing));
}

#[test]
fn all_that_was_asked_for_is_taken_back_but_what_has_begun() {
    let (computer, phone) = computer_and_phone();
    assert!(!phone.sync_forget_asks().unwrap(), "nothing was");
    let begun = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&begun).unwrap();
    sync(&computer, &phone);
    let there = computer.meeting_of(&phone, &begun);
    assert_eq!(looks(&computer), [there.as_str()]);
    let waits = meeting(&phone, "Point Hublot", &["On continue."]);
    phone.sync_ask_report(&waits).unwrap();

    assert!(phone.sync_forget_asks().unwrap());
    assert_eq!(phone.sync_asked_reports().unwrap(), vec![]);
    sync(&computer, &phone);
    assert_eq!((looks(&computer), to_write(&computer)), (vec![], vec![there]));
}

#[test]
fn an_ask_waits_for_the_text() {
    let (computer, phone) = computer_and_phone();
    let m = meeting(&phone, "Atelier Brindille", &[]);
    // Its sound is still being read on the phone.
    run(&phone, "UPDATE meetings SET status='ended' WHERE id=?1", &[&m]);
    let job = phone.enqueue_job(JobKind::Diarize, Some(&m), &serde_json::json!({})).unwrap();
    phone.sync_ask_report(&m).unwrap();
    sync(&computer, &phone);
    assert_eq!((computer.try_meeting_of(&phone, &m), looks(&computer)), (None, vec![]));
    assert_eq!(phone.sync_settle_asks().unwrap(), Settled { asked: asked(&m, Waiting), ..Settled::default() });
    say(&phone, &m, "On commence.");
    run(&phone, "UPDATE jobs SET status='done' WHERE id=?1", &[&job]);
    run(&phone, "UPDATE meetings SET status='done' WHERE id=?1", &[&m]);
    sync(&computer, &phone);
    assert_eq!(looks(&computer), [computer.meeting_of(&phone, &m)]);
}

/// Its text is about to change.
#[test]
fn a_computer_at_work_on_the_meeting_finishes_first() {
    let (computer, phone) = computer_and_phone();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    sync(&computer, &phone);
    let there = computer.meeting_of(&phone, &m);
    computer.enqueue_job(JobKind::Diarize, Some(&there), &serde_json::json!({})).unwrap();
    phone.sync_ask_report(&m).unwrap();
    computer.read(&phone);
    assert_eq!(looks(&computer), Vec::<String>::new(), "the voices are about to be told apart");
    let job = computer.claim_job(&[JobKind::Diarize]).unwrap().unwrap();
    assert_eq!(looks(&computer), Vec::<String>::new(), "they are being told apart");
    assert!(computer.finish_job(&job, "done", None).unwrap());
    listen_again(&computer, &there);
    assert_eq!(looks(&computer), Vec::<String>::new(), "it goes on");
    run(&computer, "UPDATE meetings SET status='done' WHERE id=?1", &[&there]);
    assert_eq!(looks(&computer), [there]);
}

#[test]
fn a_meeting_that_has_its_summary_is_not_written_again() {
    let (computer, phone) = computer_and_phone();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    sync(&computer, &phone);
    let there = computer.meeting_of(&phone, &m);
    // Written there before the phone, that asks, has heard of it.
    summarize(&computer, &there, "# Le mien", &[], &[]);
    phone.sync_ask_report(&m).unwrap();
    computer.read(&phone);
    assert_eq!(looks(&computer), Vec::<String>::new());
    assert_eq!(computer.get_report(&there).unwrap().unwrap().markdown, "# Le mien");
    sync(&computer, &phone);
    assert_eq!(phone.sync_take_reports().unwrap(), [m.as_str()]);
    // One it has already is not asked for.
    phone.sync_ask_report(&m).unwrap();
    assert_eq!(phone.sync_asked_reports().unwrap(), []);
}

#[test]
fn nothing_confidential_is_asked_for_nor_written() {
    let (computer, phone) = computer_and_phone();
    let secret = meeting(&phone, "Entretien", &["Cela reste ici."]);
    ignore(phone.change_confidentiality(&secret, true).unwrap());
    assert_eq!(phone.sync_ask_report(&secret).unwrap_err().to_string(), "réunion confidentielle : aucun appel IA");
    let project = project(&phone, "Hublot", "");
    lock_project(&phone, project, true);
    let inside = meeting(&phone, "Point Hublot", &["Cela aussi."]);
    run(&phone, "UPDATE meetings SET project_id=?2 WHERE id=?1", &[&inside, &project]);
    assert!(phone.sync_ask_report(&inside).is_err());
    assert_eq!(phone.sync_asked_reports().unwrap(), []);

    // Locked on the phone since: the computer hears of both at once.
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    sync(&computer, &phone);
    phone.sync_ask_report(&m).unwrap();
    ignore(phone.change_confidentiality(&m, true).unwrap());
    sync(&computer, &phone);
    assert_eq!((looks(&computer), to_write(&computer)), (vec![], vec![]));
    assert!(phone.sync_settle_asks().unwrap().news, "it is not asked for any more");
    assert_eq!(phone.sync_asked_reports().unwrap(), []);

    // Locked on the computer, that the phone has not heard yet.
    let m = meeting(&phone, "Point Cygne", &["Bonjour."]);
    sync(&computer, &phone);
    let there = computer.meeting_of(&phone, &m);
    ignore(computer.change_confidentiality(&there, true).unwrap());
    phone.sync_ask_report(&m).unwrap();
    computer.read(&phone);
    assert_eq!((looks(&computer), to_write(&computer)), (vec![], vec![]));
    phone.read(&computer);
    ignore(phone.sync_settle_asks().unwrap());
    assert_eq!(phone.sync_asked_reports().unwrap(), []);

    // Locked once it is written: nobody is told that it is there.
    let m = meeting(&phone, "Point Verger", &["Bonjour."]);
    phone.sync_ask_report(&m).unwrap();
    summarize(&phone, &m, "# Point", &[], &[]);
    ignore(phone.change_confidentiality(&m, true).unwrap());
    assert_eq!(phone.sync_take_reports().unwrap(), Vec::<String>::new());
}

#[test]
fn what_cannot_be_summarized_is_not_asked_for() {
    let (_computer, phone) = computer_and_phone();
    let refused = |id: &str| phone.sync_ask_report(id).unwrap_err().to_string();
    assert_eq!(refused("2026-12-01-0930-ailleurs"), "réunion introuvable");
    let silent = meeting(&phone, "Rien", &[]);
    assert_eq!(refused(&silent), "rien n'a été dit dans cette réunion");
    for unread in ["private", "is_echo"] {
        let m = meeting(&phone, "Rien non plus", &["Tu m'entends ?"]);
        run(&phone, &format!("UPDATE segments SET {unread}=1 WHERE meeting_id=?1"), &[&m]);
        assert_eq!(refused(&m), "rien n'a été dit dans cette réunion", "{unread}");
    }
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    ignore(phone.trash_meeting(&m).unwrap());
    assert_eq!(refused(&m), "réunion introuvable");
    let alone = Device::first(3);
    let m = meeting(&alone, "Atelier Brindille", &["On commence."]);
    assert_eq!(alone.sync_ask_report(&m).unwrap_err().to_string(), "aucun ordinateur n'est relié à cet appareil");
    let off = Db::open_in_memory().unwrap();
    let m = meeting(&off, "Atelier Brindille", &["On commence."]);
    assert_eq!(off.sync_ask_report(&m).unwrap_err().to_string(), super::OFF);
    assert_eq!((off.sync_asked_reports().unwrap(), off.sync_settle_asks().unwrap()), (vec![], Settled::default()));
}

#[test]
fn a_meeting_thrown_away_is_not_asked_for_any_more() {
    let (computer, phone) = computer_and_phone();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    sync(&computer, &phone);
    phone.sync_ask_report(&m).unwrap();
    ignore(phone.trash_meeting(&m).unwrap());
    assert!(phone.sync_settle_asks().unwrap().news);
    sync(&computer, &phone);
    assert_eq!((looks(&computer), phone.sync_asked_reports().unwrap()), (vec![], vec![]));
    // Thrown away there while it was asked for here: once back, it is not written a second time.
    let m = meeting(&phone, "Point Cygne", &["Bonjour."]);
    phone.sync_ask_report(&m).unwrap();
    sync(&computer, &phone);
    let there = computer.meeting_of(&phone, &m);
    assert_eq!(looks(&computer), [there.as_str()]);
    ignore(computer.trash_meeting(&there).unwrap());
    assert_eq!((looks(&computer), to_write(&computer)), (vec![], vec![]));
    ignore(computer.restore_meetings(std::slice::from_ref(&there)).unwrap());
    assert_eq!((looks(&computer), to_write(&computer)), (vec![], vec![]), "one ask is acted on once");
}

#[test]
fn of_several_computers_one_writes_it() {
    let (computer, phone) = computer_and_phone();
    let laptop = Device::joining(3);
    sync(&computer, &laptop);
    sync(&laptop, &phone);
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    // The one last in touch, never a phone.
    in_touch(&phone, &computer, "2026-12-01T08:00:00+01:00");
    in_touch(&phone, &laptop, "2026-12-01T09:00:00+01:00");
    let tablet = Device::joining(4);
    is_a_phone(&tablet);
    sync(&tablet, &phone);
    in_touch(&phone, &tablet, "2026-12-01T09:30:00+01:00");
    phone.sync_ask_report(&m).unwrap();
    let to = |state| vec![AskedReport { meeting_id: m.clone(), computer: "Ordinateur 3".into(), state }];
    assert_eq!(phone.sync_asked_reports().unwrap(), to(Waiting));
    sync(&laptop, &phone);
    sync(&computer, &phone);
    assert_eq!(looks(&computer), Vec::<String>::new(), "it is not asked of this one");
    assert_eq!(looks(&laptop).len(), 1);
    phone.read(&laptop);
    assert_eq!(phone.sync_asked_reports().unwrap(), to(Writing));
    // The one that is at it stays the one, whoever comes by.
    in_touch(&phone, &computer, "2037-12-01T09:00:00+01:00");
    assert!(!phone.sync_settle_asks().unwrap().news);
    assert_eq!(phone.sync_asked_reports().unwrap(), to(Writing));
}

#[test]
fn a_computer_that_does_not_come_is_replaced_by_one_that_does() {
    let (computer, phone) = computer_and_phone();
    let laptop = Device::joining(3);
    sync(&computer, &laptop);
    sync(&laptop, &phone);
    in_touch(&phone, &laptop, "2026-12-01T09:00:00+01:00");
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&m).unwrap();
    assert_eq!(phone.sync_asked_reports().unwrap()[0].computer, "Ordinateur 3");
    assert!(!phone.sync_settle_asks().unwrap().news, "it may still come");
    in_touch(&phone, &computer, "2037-12-01T09:00:00+01:00");
    assert!(phone.sync_settle_asks().unwrap().news);
    assert_eq!(phone.sync_asked_reports().unwrap(), asked(&m, Waiting));
    let settled = Settled { asked: asked(&m, Waiting), ..Settled::default() };
    assert_eq!(phone.sync_settle_asks().unwrap(), settled, "for good");
    sync(&computer, &phone);
    assert_eq!(looks(&computer).len(), 1);
    // The first one, back after a while, was not told to: it reads the ask as it is now.
    sync(&laptop, &phone);
    assert_eq!(looks(&laptop), Vec::<String>::new());
}

/// It has the ask, and acts on it once it has the meeting.
#[test]
fn a_computer_that_came_stays_the_one_asked() {
    let (computer, phone) = computer_and_phone();
    let laptop = Device::joining(3);
    sync(&computer, &laptop);
    sync(&laptop, &phone);
    in_touch(&phone, &laptop, "2026-12-01T09:00:00+01:00");
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&m).unwrap();
    in_touch(&phone, &computer, "2026-12-01T09:30:00+01:00");
    assert!(!phone.sync_settle_asks().unwrap().news, "it did not come since either");
    in_touch(&phone, &laptop, "2037-12-01T09:00:00+01:00");
    in_touch(&phone, &computer, "2037-12-01T10:00:00+01:00");
    // Its version is the first that writes, or it has not said it yet.
    for level in [Some(LEVEL), None] {
        has_level(&phone, &laptop, level);
        assert!(!phone.sync_settle_asks().unwrap().news);
        assert_eq!(phone.sync_asked_reports().unwrap()[0].computer, "Ordinateur 3");
    }
}

#[test]
fn a_device_taken_out_of_the_group_asks_nothing_any_more() {
    let (computer, phone) = computer_and_phone();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&m).unwrap();
    sync(&computer, &phone);
    assert!(computer.sync_remove_device(phone.id).unwrap());
    assert_eq!((looks(&computer), to_write(&computer)), (vec![], vec![]));
    phone.read(&computer);
    assert_eq!(phone.sync_asked_reports().unwrap(), []);
    assert_eq!(phone.sync_ask_report(&m).unwrap_err().to_string(), "aucun ordinateur n'est relié à cet appareil");
}

#[test]
fn what_was_asked_of_a_computer_that_left_is_asked_of_another_or_forgotten() {
    let (computer, phone) = computer_and_phone();
    let laptop = Device::joining(3);
    sync(&computer, &laptop);
    sync(&laptop, &phone);
    in_touch(&phone, &laptop, "2026-12-01T09:00:00+01:00");
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&m).unwrap();
    assert_eq!(phone.sync_asked_reports().unwrap()[0].computer, "Ordinateur 3");
    // The one left was not in touch since: it is still the one to wait for.
    assert!(phone.sync_remove_device(laptop.id).unwrap());
    assert!(phone.sync_settle_asks().unwrap().news);
    assert_eq!(phone.sync_asked_reports().unwrap(), asked(&m, Waiting));
    assert!(phone.sync_remove_device(computer.id).unwrap());
    assert!(phone.sync_settle_asks().unwrap().news);
    assert_eq!(phone.sync_asked_reports().unwrap(), []);
}

/// It would leave the ask aside, and the user would wait for ever.
#[test]
fn a_computer_whose_version_writes_none_is_not_asked() {
    let (computer, phone) = computer_and_phone();
    let laptop = Device::joining(3);
    sync(&computer, &laptop);
    sync(&laptop, &phone);
    in_touch(&phone, &computer, "2026-12-01T08:00:00+01:00");
    in_touch(&phone, &laptop, "2026-12-01T09:00:00+01:00");
    has_level(&phone, &laptop, Some(LEVEL - 1));
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&m).unwrap();
    assert_eq!(phone.sync_asked_reports().unwrap(), asked(&m, Waiting), "the other one does");

    has_level(&phone, &computer, Some(LEVEL - 1));
    let next = meeting(&phone, "Point Cygne", &["Bonjour."]);
    let says = "mettez à jour Khairan sur « Ordinateur 3 » : sa version n'écrit pas encore les comptes rendus demandés d'un autre appareil";
    assert_eq!(phone.sync_ask_report(&next).unwrap_err().to_string(), says);
    assert!(phone.sync_asked_reports().unwrap().iter().all(|a| a.meeting_id == m));
    // Linked a moment ago, it has not said it yet; updated, it says so.
    for level in [None, Some(LEVEL), Some(LEVEL + 1)] {
        has_level(&phone, &laptop, level);
        phone.sync_ask_report(&next).unwrap();
        assert_eq!(phone.sync_asked_reports().unwrap().last().unwrap().computer, "Ordinateur 3");
    }
}

#[test]
fn what_was_asked_of_a_version_that_writes_none_is_asked_of_another_or_forgotten() {
    let (computer, phone) = computer_and_phone();
    let laptop = Device::joining(3);
    sync(&computer, &laptop);
    sync(&laptop, &phone);
    in_touch(&phone, &laptop, "2026-12-01T09:00:00+01:00");
    has_level(&phone, &laptop, None);
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&m).unwrap();
    assert_eq!(phone.sync_asked_reports().unwrap()[0].computer, "Ordinateur 3");
    // It came, left the ask aside, and said which version it has.
    in_touch(&phone, &laptop, "2037-12-01T09:00:00+01:00");
    has_level(&phone, &laptop, Some(LEVEL - 1));
    assert!(phone.sync_settle_asks().unwrap().news);
    assert_eq!(phone.sync_asked_reports().unwrap(), asked(&m, Waiting));
    has_level(&phone, &computer, Some(LEVEL - 1));
    assert!(phone.sync_settle_asks().unwrap().news);
    assert_eq!(phone.sync_asked_reports().unwrap(), []);
}

/// Nothing is left that an AI may read.
#[test]
fn a_meeting_whose_text_is_gone_is_not_asked_for_any_more() {
    let (computer, phone) = computer_and_phone();
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&m).unwrap();
    hide(&phone, &m, 1);
    sync(&computer, &phone);
    assert_eq!((looks(&computer), to_write(&computer)), (vec![], vec![]));
    assert!(phone.sync_settle_asks().unwrap().news);
    assert_eq!(phone.sync_asked_reports().unwrap(), []);
    // Its summary has come first.
    let m = meeting(&phone, "Point Cygne", &["Bonjour."]);
    phone.sync_ask_report(&m).unwrap();
    summarize(&phone, &m, "# Point", &[], &[]);
    hide(&phone, &m, 1);
    assert!(!phone.sync_settle_asks().unwrap().news);
    assert_eq!(phone.sync_take_reports().unwrap(), [m]);
}

#[test]
fn several_meetings_are_asked_for_and_the_oldest_go_when_there_are_too_many() {
    let (_computer, phone) = computer_and_phone();
    let ask = |n| {
        let m = meeting(&phone, &format!("Point {n}"), &["Bonjour."]);
        phone.sync_ask_report(&m).unwrap();
        m
    };
    let all: Vec<String> = (0..=MAX_ASKS).map(ask).collect();
    let left: Vec<String> = phone.sync_asked_reports().unwrap().into_iter().map(|a| a.meeting_id).collect();
    assert_eq!(left, all[1..]);
}

/// The copy has the ask, and nothing of what was done with it since.
#[test]
fn a_computer_put_back_to_an_older_copy_writes_nothing_twice() {
    let dir = tempfile::tempdir().unwrap();
    let phone = Device::first(2);
    is_a_phone(&phone);
    let computer = Device::of(Db::open(&dir.path().join("1.db")).unwrap(), 1, true);
    sync(&phone, &computer);
    let m = meeting(&phone, "Atelier Brindille", &["On commence."]);
    phone.sync_ask_report(&m).unwrap();
    sync(&computer, &phone);
    back_up(&computer, &dir);
    let there = looks(&computer).remove(0);
    let job = computer.claim_job(&[JobKind::Report]).unwrap().unwrap();
    summarize(&computer, &there, "# Atelier", &[], &[]);
    assert!(computer.finish_job(&job, "done", None).unwrap());
    sync(&computer, &phone);
    assert_eq!(phone.sync_take_reports().unwrap(), [m]);
    sync(&computer, &phone);

    let computer = put_back(computer, &dir);
    assert_eq!((looks(&computer), to_write(&computer)), (vec![], vec![]), "it hears first what the others know");
    sync(&computer, &phone);
    assert_eq!((looks(&computer), to_write(&computer)), (vec![], vec![]));
    assert_eq!(computer.get_report(&there).unwrap().unwrap().markdown, "# Atelier");
}
