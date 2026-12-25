//! A summary asked for on a device, and the computer that writes it: two real cores.

use super::tests::{Computer, LONG, refusal, until};
use crate::db::device_sync::meeting_testing::{meeting, summarize};
use crate::events::CoreEvent;
use crate::model::{AskedReportState, JobKind};
use tokio::sync::broadcast::{Receiver, error::TryRecvError};

/// The meetings whose summary waits to be written on `c`.
fn queued(c: &Computer) -> Vec<String> {
    let jobs = "SELECT meeting_id FROM jobs WHERE type='report' AND status='pending'";
    c.core.inner.db.with(|c| c.prepare(jobs)?.query_map([], |r| r.get(0))?.collect()).unwrap()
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
    let mut events = computer.core.subscribe();
    phone.core.device_sync_ask_report(&id).unwrap();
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
