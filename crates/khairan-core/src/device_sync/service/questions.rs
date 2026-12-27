//! The questions the user puts from this device to the AI of a linked computer (D-023, point 10). Each goes as soon as a
//! computer answers, on a connection of its own, with what this device has of its meeting by then, and stays there until
//! its answer comes. A phone sleeps most of the time: what a computer has is answered meanwhile, and asked for again once
//! the app is back.
//!
//! [`kept`] says where they are, and [`answers`] is the other end.
//!
//! [`kept`]: crate::db::device_sync::questions
//! [`answers`]: super::answers

use super::phone::go_away;
use super::{CoreEngine, Now, Service};
use crate::core::{Core, Inner};
use crate::db::device_sync::{Put, Questions as Waiting};
use crate::db::{Db, utc_rfc3339};
use crate::device_sync::direct::{self, Peer};
use crate::device_sync::exchange::Engine;
use crate::device_sync::identity::Identity;
use crate::device_sync::questions::{About, Answer, Before, Question, State};
use crate::device_sync::stamp::DeviceId;
use crate::events::CoreEvent;
use crate::i18n::tr;
use crate::i18n_messages::localize;
use crate::inbound::device_sync::questions as checked;
use crate::jobs::emit_request;
use crate::model::{Intent, Meeting, Request, Segment};
use crate::prompts::{format_sentences, notes_lines, speaker_names};
use crate::report::extract_summary;
use crate::text::{truncate, whole};
use anyhow::{Result, anyhow};
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, MutexGuard};
use tokio::time::Instant;

/// Questions on their way at once. The next ones wait for their turn here.
const AT_ONCE: usize = 3;
/// After that many failures in a row, the computer that has a question may well be somewhere else: another one is asked.
pub(super) const LOST: usize = 2;
/// Characters of what a computer says of its failure.
const MAX_REASON_CHARS: usize = 500;

/// The questions of this device that are on their way.
#[derive(Default)]
pub(super) struct Questions {
    /// Whether a computer has each of them by now.
    on_their_way: BTreeMap<String, bool>,
    /// The computers that did not answer: how many times in a row, and when they are gone to again.
    away: BTreeMap<DeviceId, (usize, Instant)>,
}

impl Questions {
    /// Some have not reached a computer yet.
    pub(super) fn are_leaving(&self) -> bool {
        self.on_their_way.values().any(|arrived| !arrived)
    }

    /// Every computer is gone to again, whatever failed before.
    pub(super) fn at_once(&mut self) {
        self.away.clear();
    }

    /// The computer `id` answers.
    pub(super) fn reached(&mut self, id: DeviceId) {
        self.away.remove(&id);
    }

    pub(super) fn failures(&self, id: DeviceId) -> usize {
        self.away.get(&id).map_or(0, |(failures, _)| *failures)
    }

    fn is_due(&self, id: DeviceId, t: Instant) -> bool {
        self.away.get(&id).is_none_or(|(_, next)| *next <= t)
    }
}

impl Now {
    /// Which of `computers`, the one last in touch first, hears of `put` at `t`.
    fn computer(&self, put: &Put, computers: &[DeviceId], t: Instant) -> Option<DeviceId> {
        let asked = &self.questions;
        let is_due = |id: &DeviceId| self.peers.contains_key(id) && asked.is_due(*id, t);
        let can = |id: &DeviceId| put.there.is_none_or(|there| there == *id);
        match put.of {
            // Nobody waits for it any more: that computer is told if it is there.
            Some(of) if !put.is_open => Some(of).filter(|of| is_due(of) && asked.failures(*of) == 0 && self.turns.failures(*of) == 0),
            Some(of) if computers.contains(&of) && asked.failures(of) < LOST => Some(of).filter(is_due),
            _ => computers.iter().copied().filter(|id| can(id) && is_due(id)).min_by_key(|id| asked.failures(*id)),
        }
    }
}

impl Core {
    /// Puts the question `text` about the meeting `meeting_id` to the AI of a linked computer, on the user's action. It
    /// goes at once when a computer is within reach, or as soon as one is, and [`CoreEvent::Request`] tells what becomes of
    /// it. [`Core::cancel_request`] gives it up.
    ///
    /// # Errors
    ///
    /// Fails when no linked computer answers questions, and for anything confidential.
    pub fn device_sync_ask(&self, meeting_id: &str, text: &str) -> Result<Request> {
        self.ask_a_computer(|db| db.sync_ask(meeting_id, text))
    }

    /// Puts the question that `kept` writes.
    pub(crate) fn ask_a_computer(&self, kept: impl FnOnce(&Db) -> Result<Request>) -> Result<Request> {
        let service = &self.inner.device_sync;
        let asked = {
            let _leaves_after = service.put();
            let asked = kept(&self.inner.db)?;
            self.inner.emit(CoreEvent::Request(asked.clone()));
            asked
        };
        service.now().questions.at_once();
        service.wake.notify_one();
        Ok(asked)
    }

    /// The questions of this device that wait for the answer of a computer, by id, the oldest one first.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn device_sync_awaited_questions(&self) -> Result<Vec<String>> {
        let put = self.inner.db.sync_questions()?.map(|questions| questions.put).unwrap_or_default();
        Ok(put.into_iter().filter(|p| p.is_open).map(|p| p.id).collect())
    }
}

impl Service {
    fn put(&self) -> MutexGuard<'_, ()> {
        self.putting.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Goes to the computers for the questions of this device.
    pub(super) fn go_ask(&self, inner: &Arc<Inner>) -> Result<()> {
        // Those about a meeting that is here by now are its own, and nobody answers those about one that cannot come.
        inner.db.sync_settle_elsewhere()?;
        let waiting = {
            let _no_other_is_put = self.put();
            inner.db.sync_questions()?
        };
        let Some(Waiting { put, computers, nobody }) = waiting else { return Ok(()) };
        if let Some(why) = nobody {
            for lost in put.iter().filter(|put| put.is_open) {
                finish(inner, &lost.id, "error", &localize(inner.lang(), &why))?;
            }
        }
        for trip in self.trips(inner, put, &computers) {
            let (id, engine) = (trip.put.id.clone(), trip.engine.clone());
            if !go_away(inner, move || trip.go())
                && let Some(mut now) = self.current(&engine)
            {
                now.questions.on_their_way.remove(&id);
            }
        }
        Ok(())
    }

    /// The questions of `put` that leave now, each under way from then on.
    fn trips(&self, inner: &Arc<Inner>, put: Vec<Put>, computers: &[DeviceId]) -> Vec<Trip> {
        let (mut now, t, mut trips) = (self.now(), Instant::now(), Vec::new());
        for put in put {
            if now.questions.on_their_way.len() >= AT_ONCE {
                break;
            }
            if now.questions.on_their_way.contains_key(&put.id) {
                continue;
            }
            let peer = now.computer(&put, computers, t).and_then(|to| now.peers.get(&to)).cloned();
            let Some((peer, open)) = peer.zip(now.open.as_ref()) else { continue };
            let (identity, engine, cut) = (open.identity.clone(), open.engine.clone(), open.cut.clone());
            now.questions.on_their_way.insert(put.id.clone(), !put.is_open);
            trips.push(Trip { inner: inner.clone(), identity, engine, cut, peer, put });
        }
        trips
    }

    /// `trip` is over.
    fn is_back(&self, trip: &Trip, went: Result<Went>) {
        let Some(mut now) = self.current(&trip.engine) else { return };
        let peer = trip.peer.id;
        now.went(peer, &went, true);
        let questions = &mut now.questions;
        questions.on_their_way.remove(&trip.put.id);
        let failures = questions.failures(peer);
        // The user is there, and waits: it is gone to more often than for an exchange.
        let soon = self.rhythm.wait(failures.min(1));
        let away = match went {
            Ok(Went::Well) => None,
            Ok(Went::ToNobody) => Some((LOST, self.rhythm.wait(usize::MAX))),
            Ok(Went::ForNothing) => Some((failures + 1, soon)),
            Err(e) => {
                tracing::debug!("device sync: a question did not reach {peer}, or its answer this device: {e:#}");
                Some((failures + 1, soon))
            }
        };
        match away {
            None => questions.reached(peer),
            Some((failures, wait)) => drop(questions.away.insert(peer, (failures, Instant::now() + wait))),
        }
        drop(now);
        // For those that wait for their turn.
        self.wake.notify_one();
    }
}

/// How a trip ended, when nothing cut it short.
enum Went {
    /// The question is over, and the computer knows.
    Well,
    /// The question is still to be answered.
    ForNothing,
    /// That computer answers none.
    ToNobody,
}

/// A question that goes to a computer, and stays there until its answer comes.
struct Trip {
    inner: Arc<Inner>,
    identity: Arc<Identity>,
    engine: Arc<CoreEngine>,
    cut: Arc<AtomicBool>,
    peer: Peer,
    put: Put,
}

impl Trip {
    fn go(self) {
        let went = catch_unwind(AssertUnwindSafe(|| self.ask())).unwrap_or_else(|_panic| Err(anyhow!("échange interrompu")));
        self.inner.device_sync.is_back(&self, went);
    }

    fn ask(&self) -> Result<Went> {
        let (db, id) = (&self.inner.db, self.put.id.as_str());
        let engine: Arc<dyn Engine> = self.engine.clone();
        let Some(mut asking) = direct::ask(&self.identity, &self.peer, &engine, self.cut.clone())? else { return Ok(Went::ToNobody) };
        self.inner.device_sync.reaches(&self.engine, self.peer.id);
        let has_it = self.put.is_open && self.put.of == Some(self.peer.id);
        let mut answer = if has_it { asking.wait(id)? } else { Answer { id: id.into(), state: State::Unknown, text: String::new() } };
        let mut was_put = false;
        // The user may give it up at any time, or lock its meeting.
        while db.sync_question_is_open(id)? {
            answer = match answer.state {
                State::Running => {
                    self.has_arrived()?;
                    asking.wait(id)?
                }
                State::Unknown if !was_put => {
                    was_put = true;
                    let Some(question) = self.question()? else { return Ok(Went::ForNothing) };
                    asking.put(question)?
                }
                // Khairan closes there.
                State::Unknown => return Ok(Went::ForNothing),
                State::Done | State::Refused | State::Failed => {
                    self.keep(&answer)?;
                    break;
                }
            };
        }
        asking.over(id)?;
        db.sync_question_told(id, self.peer.id)?;
        Ok(Went::Well)
    }

    /// The computer has the question: it is answered there whatever becomes of this device.
    fn has_arrived(&self) -> Result<()> {
        let (service, id) = (&self.inner.device_sync, self.put.id.as_str());
        let arrived = service.current(&self.engine).and_then(|mut now| now.questions.on_their_way.insert(id.into(), true));
        if arrived != Some(false) {
            return Ok(());
        }
        // A phone about to sleep waits for that only.
        service.ended.notify_all();
        if self.inner.db.set_request_running(id)? {
            emit_request(&self.inner, id);
        }
        Ok(())
    }

    /// The question, as it goes now. `None`: it may not, or something it quotes was withdrawn while it was read.
    fn question(&self) -> Result<Option<Question>> {
        let (db, id, to) = (&self.inner.db, self.put.id.as_str(), self.peer.id);
        let listened = self.inner.device_sync.now().heard.listened(to).map(str::to_string);
        let read = db.notes_rev()?;
        asked(db, self.inner.lang(), id, listened.as_deref())?.map_or(Ok(None), |question| leaves(db, question, to, read))
    }

    /// Keeps what became of the question, as the user reads it.
    fn keep(&self, answer: &Answer) -> Result<()> {
        let (inner, id, text) = (&self.inner, self.put.id.as_str(), answer.text.as_str());
        match answer.state {
            State::Done => {
                if inner.db.finish_request(id, "done", Some(&extract_summary(text)), Some(text), &[], None)? {
                    emit_request(inner, id);
                }
                Ok(())
            }
            State::Refused => finish(inner, id, "refused", text),
            _ => {
                let name = inner.db.sync_devices()?.into_iter().find(|d| d.id == self.peer.id).map(|d| d.name).unwrap_or_default();
                let why = truncate(text, MAX_REASON_CHARS);
                let why =
                    tr(inner.lang(), &format!("« {name} » n'a pas pu répondre : {why}"), &format!("“{name}” could not answer: {why}"));
                finish(inner, id, "error", &why)
            }
        }
    }
}

/// The question `id` ends with no answer, for the reason `why`.
fn finish(inner: &Inner, id: &str, status: &str, why: &str) -> Result<()> {
    if inner.db.finish_request(id, status, None, None, &[], Some(why))? {
        emit_request(inner, id);
    }
    Ok(())
}

/// `question`, as it leaves for the computer `to`; the notes were at the revision `read` when it was written. `None`: it may
/// not, or something it quotes was withdrawn since.
pub(super) fn leaves(db: &Db, question: Question, to: DeviceId, read: i64) -> Result<Option<Question>> {
    Ok(db.sync_question_goes(&question.id, to, read)?.then_some(question))
}

/// The question `id` of this device, in the language `lang`, with what this device has of its meeting. Nothing goes of one that
/// the computer has better: it is not here, or that computer listens to it (`listened`, as the group calls it) again. `None`: the
/// question is gone, or its meeting is.
pub(super) fn asked(db: &Db, lang: &str, id: &str, listened: Option<&str>) -> Result<Option<Question>> {
    let Some(r) = db.get_request(id)? else { return Ok(None) };
    let put_at = instant(&r.created_at);
    let there = |uid: &str| {
        let ago = put_at.map_or(0, |at| Timestamp::now().duration_since(at).as_secs().max(0));
        About { uid: Some(uid.into()), yours: true, ago: ago.try_into().unwrap_or(u32::MAX), ..About::default() }
    };
    let (meeting, all) = if let Some(uid) = r.asked_about.as_deref() {
        (there(uid), db.replayable_elsewhere(uid)?)
    } else {
        let Some(m) = r.meeting_id.as_deref().map(|m| db.get_meeting(m)).transpose()?.flatten() else { return Ok(None) };
        let all = db.replayable_requests(&m.id)?;
        match listened {
            Some(uid) if db.sync_told_names(&m.id, None)?.0.as_deref() == Some(uid) => (there(uid), all),
            _ => (about(db, lang, &m, put_at)?, all),
        }
    };
    let before = before(all, &r);
    Ok(checked::question(Question { id: r.id, text: r.query, lang: lang.into(), meeting, before }))
}

/// What an AI may read of the meeting `m`, for a question put at `at`: no aside, no echo, no note written in private, and
/// nothing of what the notes quote and may not say.
pub(super) fn about(db: &Db, lang: &str, m: &Meeting, at: Option<Timestamp>) -> Result<About> {
    let said = db.segments(&m.id, false, false)?;
    let names = speaker_names(&db.speakers(&m.id)?);
    let (uid, project) = db.sync_told_names(&m.id, m.project_id)?;
    Ok(About {
        uid,
        project,
        title: m.title.clone().unwrap_or_default(),
        started_at: instant(&m.started_at).map(utc_rfc3339).unwrap_or_default(),
        live: m.status == "live",
        at: at.and_then(|at| place(&said, at)),
        transcript: format_sentences(&said, &names),
        cut: false,
        notes: notes_lines(&db.public_notes(&m.id, lang)?, Some(m)),
        report: db.public_report(&m.id)?.map(|r| r.markdown).unwrap_or_default(),
        ..About::default()
    })
}

fn instant(at: &str) -> Option<Timestamp> {
    khairan_protocol::parse_rfc3339(at).map(|at| at.timestamp())
}

/// Where the transcript was at the instant `at`, in seconds, when more was `said` since.
fn place(said: &[Segment], at: Timestamp) -> Option<u32> {
    let since = said.iter().position(|s| instant(&s.ts).is_some_and(|said| said > at))?;
    let last = since.checked_sub(1).and_then(|before| said.get(before));
    u32::try_from(whole(last.and_then(|s| s.t1.or(s.t0)).unwrap_or(0.0))).ok()
}

/// What was asked before `r`, and answered, of `all` that was asked in its meeting ([`Db::replayable_requests`]): the last one
/// last.
fn before(all: Vec<Request>, r: &Request) -> Vec<Before> {
    let is_before =
        |b: &Request| b.id != r.id && b.created_at <= r.created_at && b.origin != "hotkey" && b.intent == Intent::Search.as_str();
    all.into_iter().filter(is_before).filter_map(|b| Some(Before { question: b.query, answer: b.answer_md? })).collect()
}
