//! A computer that answers the questions the user puts from their phone (D-023, point 10): its AI runs them as if they had
//! been asked there, with its connectors and its rules, from what the phone sent of the meeting, or from what is here of one
//! that this computer listens to. Nothing of them shows there, nor is written there: no notification, and no line of the log
//! says what was asked or answered.

use super::Service;
use super::questions::about;
use crate::agents::{SessionMode, ToolAccess};
use crate::core::{AgentCall, Inner, LocalOnly, is_publish_request, never_publishes};
use crate::db::Db;
use crate::db::device_sync::OFF;
use crate::db::device_sync::group::DeviceRow;
use crate::device_sync::answers::Taken;
use crate::device_sync::host::CoreHost;
use crate::device_sync::listening::{Listening, Told};
use crate::device_sync::questions::{Answer, Answers, Question, State};
use crate::device_sync::stamp::DeviceId;
use crate::i18n::tr;
use crate::i18n_messages::localize;
use crate::inbound::device_sync::questions as checked;
use crate::jobs::{PANIC_ERROR, failure, project_block};
use crate::model::{JobKind, Meeting, Tier};
use anyhow::{Context, Result};
use jiff::{SignedDuration, Timestamp};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

/// Questions answered at once, beside what this computer does for itself. The next ones wait for their turn.
pub(super) const AT_ONCE: usize = 2;

/// What is done with a question.
enum Prepared {
    /// It goes to the AI.
    Call(Box<AgentCall<'static>>),
    /// It does not: why, in the language of the one who asks.
    Refused(String),
}

impl Answers for CoreHost {
    fn asked(&self, from: DeviceId, question: Question) -> Answer {
        match self.core() {
            Some(inner) => inner.device_sync.asked(&inner, from, question),
            // Khairan quits.
            None => said(&question.id, State::Unknown, String::new()),
        }
    }

    fn wait(&self, from: DeviceId, id: &str) -> Answer {
        match self.core() {
            Some(inner) => inner.device_sync.answering.wait(from, id, inner.device_sync.rhythm.held),
            None => said(id, State::Unknown, String::new()),
        }
    }

    fn over(&self, from: DeviceId, id: &str) {
        if let Some(inner) = self.core() {
            inner.device_sync.answering.over(from, id);
        }
    }

    fn listening(&self, from: DeviceId, about: &BTreeSet<String>, told: &mut Told) -> Result<Listening> {
        let inner = self.core().context(OFF)?;
        inner.device_sync.listening(&inner, from, about, told)
    }
}

fn said(id: &str, state: State, text: String) -> Answer {
    Answer { id: id.into(), state, text }
}

/// The language the answer to `question` is read in.
fn language(question: &Question) -> &'static str {
    if question.lang == "en" { "en" } else { "fr" }
}

impl Service {
    /// Where the answers are written: the connections have threads of their own.
    pub(super) fn runs_on(&self, runtime: Handle) {
        let _only_once = self.runtime.set(runtime);
    }

    /// Only the devices of the group ask anything.
    pub(super) fn answers_to(&self, rows: &[DeviceRow]) {
        let group = rows.iter().filter(|d| !d.removed).map(|d| d.id).collect();
        self.answering.keep(&group);
        self.followers.keep(&group);
    }

    /// `from` puts `question` to the AI of this computer.
    fn asked(&self, inner: &Arc<Inner>, from: DeviceId, question: Question) -> Answer {
        let id = question.id.clone();
        let Some(runtime) = self.runtime.get() else { return said(&id, State::Unknown, String::new()) };
        let stop = match self.answering.take(from, &id) {
            Taken::New(stop) => stop,
            Taken::Known(answer) => return answer,
            Taken::TooMany => {
                let many = tr(
                    language(&question),
                    "Trop de questions attendent déjà une réponse.",
                    "Too many questions are already waiting for an answer.",
                );
                return said(&id, State::Refused, many);
            }
        };
        let (inner, asked) = (inner.clone(), id.clone());
        // By the clock of this computer, and before it waits for its turn.
        let put_at = Timestamp::now().checked_sub(SignedDuration::from_secs(question.meeting.ago.into())).ok();
        let tasks = inner.tasks.clone();
        tasks.spawn_on(
            async move {
                let (i, lang) = (inner.clone(), language(&question));
                // On its own: when it panics, that is told.
                let run = async move { i.shutdown.run_until_cancelled(answer(&i, &question, put_at, &stop)).await };
                let (state, text) = match inner.tasks.spawn(run).await {
                    Ok(Some(answer)) => answer,
                    Err(e) if e.is_panic() => {
                        tracing::error!("the answer to a question of {from} was interrupted by an internal error");
                        (State::Failed, localize(lang, PANIC_ERROR))
                    }
                    // Khairan quits: the device asks again once it is back.
                    Ok(None) | Err(_) => return,
                };
                let Answer { id, state, text } = checked::answer(said(&asked, state, text));
                inner.device_sync.answering.finish(from, &id, state, text);
            },
            runtime,
        );
        said(&id, State::Running, String::new())
    }
}

/// Answers `question`, put at `put_at`, when its turn comes. Once `stop` is cancelled, nobody hears of it.
async fn answer(inner: &Inner, question: &Question, put_at: Option<Timestamp>, stop: &CancellationToken) -> (State, String) {
    let _turn = tokio::select! {
        turn = inner.device_sync.at_once.acquire() => turn,
        () = stop.cancelled() => return (State::Unknown, String::new()),
    };
    let (lang, since) = (language(question), Instant::now());
    let answered = async {
        // Looked at now, not when it came: what it is about may have turned confidential while it waited.
        let call = match prepare(inner, question, put_at)? {
            Prepared::Call(call) => call,
            Prepared::Refused(why) => return Ok((State::Refused, why)),
        };
        let run = inner.run_agent_with(*call, stop.clone()).await?;
        tracing::info!(
            "a question of another device was answered in {:.1} s, with {} tool call(s)",
            since.elapsed().as_secs_f64(),
            run.tools_used.len()
        );
        anyhow::ensure!(!run.answer.trim().is_empty(), "l'agent n'a rien répondu");
        Ok((State::Done, run.answer))
    };
    answered.await.unwrap_or_else(|e| (State::Failed, failure(lang, &e)))
}

/// What `question`, put at `put_at`, becomes: it goes by the rules of this computer, whatever the device that puts it knows of
/// them.
fn prepare(inner: &Inner, question: &Question, put_at: Option<Timestamp>) -> Result<Prepared> {
    let lang = language(question);
    let refused = |why: &str| Ok(Prepared::Refused(localize(lang, why)));
    if question.text.trim().is_empty() {
        return refused("la demande est vide");
    }
    if let Err(e) = checked::fits(&question.text) {
        return refused(&e.to_string());
    }
    // Before anything the user's notes may have a part in is read: one withdrawn since drops the answer.
    let notes_rev = inner.db.notes_rev()?;
    let (project, meeting) = match readable(&inner.db, question)? {
        Readable::Yes { project, meeting } => (project, meeting),
        Readable::NotHere => return refused("cette réunion n'est plus sur l'ordinateur"),
        Readable::ConfidentialMeeting => return refused("réunion confidentielle : aucun appel IA"),
        Readable::ConfidentialProject => return refused("projet confidentiel : aucun appel IA"),
    };
    if is_publish_request(&question.text) {
        return Ok(Prepared::Refused(never_publishes(lang)));
    }
    if let Err(e) = inner.require_agent_features() {
        return if LocalOnly::find(&e) { refused(ONLY_SUMMARIES) } else { Err(e) };
    }
    // Before what the project's meetings contributed to it is read: a change since drops the answer.
    let project_rev = project.map(|p| inner.db.project_source_rev(p)).transpose()?.flatten();
    let question = match &meeting {
        Some(m) if question.meeting.yours => {
            Cow::Owned(checked::measured(Question { meeting: about(&inner.db, lang, m, put_at)?, ..question.clone() }))
        }
        _ => Cow::Borrowed(question),
    };
    let there = inner.sources_for_project(true, project)?;
    let now = jiff::ZonedDateTime::now().strftime("%H:%M").to_string();
    let mut prompt = crate::prompts::phone_question(&question, &there, &now);
    if let Some(p) = project.map(|p| inner.db.get_project(p)).transpose()?.flatten()
        && let Some(block) = project_block(inner, &p)?
    {
        prompt.push_str(&block);
    }
    Ok(Prepared::Call(Box::new(AgentCall {
        project,
        project_rev,
        sources: meeting.into_iter().map(|m| m.id).collect(),
        notes_rev: Some(notes_rev),
        job: Some(JobKind::Request),
        tools: ToolAccess::ReadOnly { connectors: there.connectors.clone() },
        session: SessionMode::None,
        budget: there.budget,
        repos: Some(there.repo_paths()),
        ..AgentCall::new(None, Tier::Search, prompt)
    })))
}

/// Said to a phone, that has no AI to choose.
const ONLY_SUMMARIES: &str =
    "l'IA de cet ordinateur ne rédige que des comptes rendus : choisissez-en une autre sur l'ordinateur, dans Réglages → Agent IA";

/// Whether an AI may read what a question is about.
enum Readable {
    /// With the project it is asked in, and its meeting when an AI is to stop once that one turns confidential here.
    Yes {
        project: Option<i64>,
        meeting: Option<Box<Meeting>>,
    },
    ConfidentialMeeting,
    ConfidentialProject,
    /// It is a meeting of this computer, that was deleted since.
    NotHere,
}

/// The meeting and the project of `question`, as this computer has them too: what turned confidential here may not have
/// reached the phone yet.
fn readable(db: &Db, question: &Question) -> Result<Readable> {
    let about = &question.meeting;
    let (meeting, told) = db.sync_asked_about(about.uid.as_deref(), about.project.as_deref())?;
    let meeting = meeting.map(|id| db.any_meeting(&id)).transpose()?.flatten();
    if meeting.as_ref().is_some_and(|m| m.confidential) {
        return Ok(Readable::ConfidentialMeeting);
    }
    let here = meeting.as_ref().and_then(|m| m.project_id);
    for project in here.into_iter().chain(told) {
        // One that is gone: deleted a moment ago.
        if db.get_project(project)?.is_none_or(|p| p.confidential) {
            return Ok(Readable::ConfidentialProject);
        }
    }
    if !about.yours {
        let project = here.or(told);
        return Ok(Readable::Yes { project, meeting: meeting.filter(|m| m.project_id == project).map(Box::new) });
    }
    // Not in the trash either.
    let meeting = meeting.map(|m| db.get_meeting(&m.id)).transpose()?.flatten();
    Ok(meeting.map_or(Readable::NotHere, |m| Readable::Yes { project: m.project_id, meeting: Some(Box::new(m)) }))
}
