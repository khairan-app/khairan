//! A summary asked for on a device, and the computer that writes it: two real cores.

use super::tests::{A_WHILE, Computer, LONG, RHYTHM, refusal, until};
use super::turns::Rhythm;
use crate::db::Db;
use crate::db::device_sync::meeting_testing::{meeting, summarize};
use crate::device_sync::identity::Identity;
use crate::events::CoreEvent;
use crate::model::{AskedReportState, DeviceSyncPause, JobKind};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::{Receiver, error::TryRecvError};

/// The meetings whose summary waits to be written on `c`.
fn queued(c: &Computer) -> Vec<String> {
    let jobs = "SELECT meeting_id FROM jobs WHERE type='report' AND status='pending'";
    c.core.inner.db.with(|c| c.prepare(jobs)?.query_map([], |r| r.get(0))?.collect()).unwrap()
}

/// The meetings of `c`.
fn meetings(c: &Computer) -> Vec<String> {
    c.core.inner.db.with(|c| c.prepare("SELECT id FROM meetings")?.query_map([], |r| r.get(0))?.collect()).unwrap()
}

/// What `c` knows of what it asked for.
fn asked(c: &Computer) -> Vec<(String, AskedReportState)> {
    c.core.device_sync_asked_reports().unwrap().into_iter().map(|a| (a.meeting_id, a.state)).collect()
}

/// Whether the job queue of `c` was told to look, since the last time this was asked.
fn is_woken_up(c: &Computer) -> bool {
    let told = async { tokio::time::timeout(LONG, c.core.inner.jobs_notify.notified()).await.is_ok() };
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(told)
}

/// Whether the lists of meetings were told to be read again.
fn told(events: &mut Receiver<CoreEvent>) -> bool {
    std::iter::from_fn(|| match events.try_recv() {
        Ok(e) => Some(matches!(e, CoreEvent::MeetingsChanged)),
        Err(TryRecvError::Lagged(_)) => Some(false),
        Err(_) => None,
    })
    .any(|is| is)
}

#[test]
fn a_summary_asked_for_here_is_queued_on_the_other_computer_and_comes_back() {
    let (computer, phone) = Computer::linked();
    let id = meeting(&phone.core.inner.db, "Hublot", &["Bonjour Camille."]);
    phone.core.inner.emit(CoreEvent::MeetingsChanged);
    until("the meeting is there", || meetings(&computer).len() == 1);
    until("the two are in step", || computer.is_in_step_with(&phone) && phone.is_in_step_with(&computer));
    let (mut here, mut events) = (phone.core.subscribe(), computer.core.subscribe());
    phone.core.device_sync_ask_report(&id).unwrap();
    assert!(told(&mut here), "the screens of the one that asks are told at once");
    until("it is queued there", || queued(&computer).len() == 1);
    assert!(is_woken_up(&computer), "the summary is written at once");
    until("its screens are told", || told(&mut events));
    until("this one hears that it is being written", || asked(&phone) == [(id.clone(), AskedReportState::Writing)]);
    assert!(phone.core.device_sync_take_reports().unwrap().is_empty());

    let (db, there) = (&computer.core.inner.db, queued(&computer).remove(0));
    let job = db.claim_job(&[JobKind::Report]).unwrap().unwrap();
    summarize(db, &there, "# Hublot", &[], &[]);
    assert!(db.finish_job(&job, "done", None).unwrap());
    computer.core.inner.emit(CoreEvent::MeetingsChanged);
    until("the summary came", || phone.core.device_sync_take_reports().unwrap() == [id.clone()]);
    assert_eq!(phone.core.inner.db.get_report(&id).unwrap().unwrap().markdown, "# Hublot");
    assert_eq!(asked(&phone), []);
    assert_eq!(queued(&computer), Vec::<String>::new());
}

#[test]
fn a_summary_that_could_not_be_written_is_told_even_when_nothing_else_happens() {
    let (computer, phone) = Computer::linked();
    let id = meeting(&phone.core.inner.db, "Hublot", &["Bonjour Camille."]);
    phone.core.device_sync_ask_report(&id).unwrap();
    until("this one hears that it is being written", || asked(&phone) == [(id.clone(), AskedReportState::Writing)]);
    until("the two are in step", || computer.is_in_step_with(&phone) && phone.is_in_step_with(&computer));
    let (db, mut events) = (&computer.core.inner.db, phone.core.subscribe());
    let job = db.claim_job(&[JobKind::Report]).unwrap().unwrap();
    assert!(db.finish_job(&job, "error", Some("l'agent ne répond pas")).unwrap());
    until("this one hears that it failed", || asked(&phone) == [(id.clone(), AskedReportState::Failed)]);
    until("its screens are told", || told(&mut events));
    assert_eq!(queued(&computer), Vec::<String>::new());
}

/// What they write waits until they stop, not the answer.
#[test]
fn the_answer_comes_while_the_user_of_the_computer_types() {
    let typing = Rhythm { settled: Duration::from_hours(1), at_most: Duration::from_hours(1), ..RHYTHM };
    let (computer, phone) = (Computer::with(&Arc::new(tempfile::tempdir().unwrap()), typing), Computer::new());
    phone.joins(&computer);
    computer.writes("Cygne");
    let id = meeting(&phone.core.inner.db, "Hublot", &["Bonjour Camille."]);
    phone.core.device_sync_ask_report(&id).unwrap();
    until("this one hears that it is being written", || asked(&phone) == [(id.clone(), AskedReportState::Writing)]);
}

/// Opened on another computer: the one that was asked is the only one that writes.
#[test]
fn a_copy_of_the_data_answers_nothing() {
    let (computer, phone) = Computer::linked();
    let id = meeting(&phone.core.inner.db, "Hublot", &["Bonjour Camille."]);
    phone.core.inner.emit(CoreEvent::MeetingsChanged);
    until("the meeting is there", || meetings(&computer).len() == 1);
    // It has something else to do first.
    let db = &computer.core.inner.db;
    let job = db.enqueue_job(JobKind::Diarize, Some(&meetings(&computer)[0]), &serde_json::json!({})).unwrap();
    phone.core.device_sync_ask_report(&id).unwrap();
    let is_asked = "SELECT EXISTS (SELECT 1 FROM sync_devices WHERE asks <> '[]')";
    until("it is asked", || db.with(|c| c.query_row(is_asked, [], |r| r.get(0))).unwrap());
    let copied = computer.quits();
    Identity::create_on(copied.path(), Some("another computer")).unwrap();
    let db = Db::open(&copied.path().join("khairan.db")).unwrap();
    db.with(|c| c.execute("UPDATE jobs SET status='done' WHERE id=?1", [&job])).unwrap();
    drop(db);
    let copy = Computer::with(&copied, RHYTHM);
    until("the copy is paused", || copy.state().paused == Some(DeviceSyncPause::Copied));
    std::thread::sleep(A_WHILE);
    assert_eq!(queued(&copy), Vec::<String>::new());
}

#[test]
fn what_cannot_be_asked_for_is_refused_in_words() {
    let alone = Computer::new();
    let db = &alone.core.inner.db;
    let id = meeting(db, "Hublot", &["Bonjour Camille."]);
    let refused = |id: &str| refusal(alone.core.device_sync_ask_report(id));
    assert_eq!(refused(&id), "la synchronisation est arrêtée");
    alone.core.device_sync_set_direct(true).unwrap();
    assert_eq!(refused(&id), "aucun ordinateur n'est relié à cet appareil");
    assert_eq!(refused(&meeting(db, "Rien", &[])), "rien n'a été dit dans cette réunion");
    alone.core.set_confidential(&id, true).unwrap();
    assert_eq!(refused(&id), "réunion confidentielle : aucun appel IA");
    assert_eq!(asked(&alone), []);
}
