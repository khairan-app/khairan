//! The app of a watch: what it says to this phone, and what it is answered. The native side only carries: every word is read
//! here, and what may be seen on a wrist is chosen by the core (`khairan_core::outside`). The words are in `docs/contracts.md` §12.
//!
//! The sound a watch sends is taken in even when the app is closed (`khairan_core::wrist`); what needs the core waits for it.

use khairan_core::core::Core;
use khairan_core::events::LiveState;
use khairan_core::i18n::tr;
use khairan_core::model::DeviceSyncAi;
use khairan_core::outside::{Answerer, Asked, ForWrist, meeting_key, meeting_title};
use khairan_core::wrist::Inbox;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Of the words between the two apps. The watch says its own.
const VERSION: u32 = 1;
/// What a wrist shows, as it was last told: for a watch that asks while the app is closed.
const STATE: &str = "state.json";

/// What the user wants on their wrist.
#[cfg_attr(not(mobile), expect(dead_code, reason = "only a phone uses it"))]
const CHOICE: &str = "choice.json";
/// What was asked already, with its answer.
const ASKED: &str = "asked.json";
/// The AIs the user let read what they ask, on the phone.
const AGREED: &str = "agreed.json";
/// Asks remembered: more than a watch keeps of those it could not say.
const REMEMBERED: usize = 500;
/// How far the clock of a recording may be from the truth before the watch is told again, in seconds.
const DRIFT: i64 = 2;

/// What the user wants on their wrist: everything, until they say otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choice {
    /// Meetings and reports.
    pub meetings: bool,
    pub actions: bool,
    /// The watch may record with its own microphone.
    pub mic: bool,
    /// The notification that a report asked for is ready: the system shows it on the wrist too.
    pub ready: bool,
    /// The one that a question put from the phone is answered.
    pub answers: bool,
}

impl Default for Choice {
    fn default() -> Self {
        Choice { meetings: true, actions: true, mic: true, ready: true, answers: true }
    }
}

/// What a watch asks to be done.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub(crate) enum Act {
    /// Of the recording under way, or of the one that was at that time of day.
    Mark {
        at: String,
    },
    Pause,
    Resume,
    Stop,
    Aside {
        on: bool,
    },
    Tick {
        action: i64,
        done: bool,
        at: String,
    },
    /// Record with the phone's microphone: `Coming::key`, or another meeting.
    Start {
        #[serde(default)]
        key: Option<String>,
    },
    /// The user no longer wants to start.
    Forget,
    /// One of the questions the watch proposes, about the meeting `key` that the phone records.
    Ask {
        what: What,
        key: String,
    },
    /// The wrist showed the answer to `question`: the phone does not announce it.
    Read {
        question: String,
    },
}

/// The questions a watch proposes, among those of the phone's own page (`RecordingCover.svelte`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum What {
    Five,
    Open,
}

impl What {
    fn question(self, lang: &str) -> String {
        match self {
            What::Five => tr(lang, "Résume les 5 dernières minutes.", "Sum up the last 5 minutes."),
            What::Open => tr(lang, "Qu’est-ce qui reste à trancher ?", "What is still to decide?"),
        }
    }
}

/// The AIs the user agreed to. An earlier version kept `true`, whichever it was: they are asked again.
fn agreed(folder: &Path) -> Vec<DeviceSyncAi> {
    file(folder, AGREED).unwrap_or_default()
}

/// Whether the user was told, on the phone, of each AI that may read what is asked and of the company that receives it, and agreed
/// (`aiAgreement.svelte.ts`). The App Store and Google Play ask for it: until then no question leaves, whatever a watch says. Without a
/// computer there is no AI, and the core says why nothing leaves.
fn has_agreed(folder: &Path, answerer: Option<&Answerer>) -> bool {
    let agreed = agreed(folder);
    answerer.is_none_or(|a| a.reads.iter().all(|ai| agreed.contains(ai)))
}

/// Keeps the AIs they agree to. Whether that changes something for a watch.
#[cfg_attr(not(any(mobile, test)), expect(dead_code, reason = "only a phone uses it"))]
fn agree(folder: &Path, ais: &[DeviceSyncAi]) -> std::io::Result<bool> {
    if ais == agreed(folder) {
        return Ok(false);
    }
    if ais.is_empty() {
        std::fs::remove_file(folder.join(AGREED))?;
    } else {
        write(folder, AGREED, &ais)?;
    }
    Ok(true)
}

/// Puts a question that the watch proposes, under the name `id`, to the computer that answers. `false`: it goes to nobody.
fn asks(core: &Core, folder: &Path, answerer: Option<&Answerer>, id: &str, what: What, key: &str) -> anyhow::Result<bool> {
    let text = what.question(core.settings().lang());
    Ok(has_agreed(folder, answerer) && core.ask_from_the_wrist(&Inbox::new(folder.into()), id, key, &text)?)
}

/// What the core has for a wrist now, by what the user wants on it.
#[derive(Debug, Clone)]
pub(crate) struct Given {
    seen: ForWrist,
    /// The recordings of the watch whose meeting is confidential.
    secret: Vec<String>,
    /// The computer whose AI answers what is asked about the recording under way.
    answerer: Option<Answerer>,
    agreed: bool,
    /// The last questions put from the wrist.
    asked: Vec<Asked>,
}

impl Given {
    pub(crate) fn now(core: &Core, folder: &Path, choice: Choice, s: &LiveState, now: jiff::Timestamp) -> anyhow::Result<Given> {
        let inbox = Inbox::new(folder.into());
        let answerer = if choice.meetings && s.meeting.is_some() { core.answerer()? } else { None };
        Ok(Given {
            seen: core.for_wrist(now, choice.meetings, choice.actions)?,
            secret: inbox.secrets(),
            agreed: has_agreed(folder, answerer.as_ref()),
            answerer,
            asked: if choice.meetings { core.asked_from_the_wrist(&inbox, now)? } else { vec![] },
        })
    }
}

/// The recording of the phone as the wrist shows it.
#[expect(clippy::cast_possible_truncation, reason = "seconds of a recording")]
fn live(s: &LiveState, lang: &str, now: i64) -> Option<Value> {
    let m = s.meeting.as_ref().filter(|_| matches!(s.state.as_str(), "listening" | "paused"))?;
    let recorded = s.recorded_s.unwrap_or(0.0) as i64;
    let title = if m.confidential { String::new() } else { meeting_title(m, lang) };
    let key = (!m.confidential).then(|| meeting_key(&m.id));
    Some(json!({
        "key": key, "title": title, "secret": m.confidential, "paused": s.state == "paused", "aside": s.aside,
        "interrupted": s.interrupted.as_ref().map(|i| &i.reason), "recorded": recorded, "since": now - recorded,
    }))
}

/// All that a watch is told, but its number.
pub(crate) fn state(given: &Given, choice: Choice, s: &LiveState, lang: &str, warn: bool, now: i64) -> Value {
    let (seen, live) = (&given.seen, live(s, lang, now));
    // Nothing is asked of an AI about what is confidential.
    let may_ask = live.as_ref().is_some_and(|live| live["secret"] == false);
    let ask = given.answerer.as_ref().filter(|_| may_ask).map(|a| json!({ "by": a.by, "near": a.near, "agreed": given.agreed }));
    json!({
        "lang": lang, "mic": choice.mic, "warn": warn, "live": live,
        "meetings": seen.meetings, "until": now + khairan_core::outside::DAYS * 24 * 3600, "calendar": seen.calendar,
        "actions": seen.actions, "open": seen.open, "report": seen.report, "secret": given.secret, "ask": ask, "asked": given.asked,
    })
}

/// The little an Apple Watch's face shows while its app is off the screen. It is the only thing left with the system to be handed over
/// later, so nothing else is ever in it: whether the phone records and since when, and one meeting, the next of the days the phone gives a
/// watch, however far: nobody may ask before it comes. Of what is confidential, not even that it is there. Empty as soon as there is
/// nothing to show, or when the user takes the meetings off their wrist.
pub(crate) fn face(state: &Value, now: i64) -> Value {
    let until = now + khairan_core::outside::DAYS * 24 * 3600;
    let Some(meetings) = state["meetings"].as_array() else { return json!({}) };
    let live = &state["live"];
    let live = (live["secret"] == false).then(|| json!({ "paused": live["paused"], "recorded": live["recorded"], "since": live["since"] }));
    let coming = |m: &&Value| {
        let secret = m["key"].as_str().is_none_or(|k| k.starts_with("secret:"));
        !secret && m["end"].as_i64() > Some(now) && m["start"].as_i64() < Some(until)
    };
    let next = meetings.iter().find(coming).map(|m| json!({ "start": m["start"], "end": m["end"], "title": m["title"] }));
    if live.is_none() && next.is_none() {
        return json!({});
    }
    json!({ "rev": state["rev"], "live": live, "next": next })
}

/// Whether a watch that was told `old` has to be told `new`. A clock that runs, and how far the meetings go, say nothing new.
fn differs(old: &Value, new: &Value) -> bool {
    let without = |v: &Value| {
        let mut v = v.clone();
        v["rev"] = Value::Null;
        v["until"] = Value::Null;
        if !v["live"].is_null() && v["live"]["paused"] == false {
            v["live"]["since"] = Value::Null;
            v["live"]["recorded"] = Value::Null;
        }
        v
    };
    let since = |v: &Value| v["live"]["since"].as_i64().unwrap_or(0);
    let day = |v: &Value| v["until"].as_i64().unwrap_or(0) / (12 * 3600);
    let runs = new["live"]["paused"] == false && (since(old) - since(new)).abs() > DRIFT;
    without(old) != without(new) || runs || day(old) != day(new)
}

/// What a watch is to be told now: what it shows, unless that was handed to it already. Not only what changed just now: it is
/// also worked out before anything can send it (the app starting after a recording died), and for a watch that asked.
#[cfg(any(mobile, test))]
fn to_send(told: &Value, sent: &mut Value) -> Option<Value> {
    (told != sent).then(|| {
        sent.clone_from(told);
        told.clone()
    })
}

/// What the phone's own recording was, and when: a mark comes from a watch long after it was made.
#[derive(Debug, Default)]
pub(crate) struct Course(Vec<Moment>);

#[derive(Debug, Clone, PartialEq)]
struct Moment {
    /// Milliseconds since 1970.
    at: i64,
    meeting: String,
    recorded: f64,
    runs: bool,
    aside: bool,
}

impl Course {
    pub(crate) fn follows(&mut self, s: &LiveState, now: i64) {
        const MOST: usize = 2_000;
        let runs = s.state == "listening";
        let new = s.meeting.as_ref().filter(|_| runs || s.state == "paused").map(|m| Moment {
            at: now,
            meeting: m.id.clone(),
            recorded: s.recorded_s.unwrap_or(0.0),
            runs,
            aside: s.aside,
        });
        let last = self.0.last();
        let same = |m: &Moment| last.is_some_and(|l| (&l.meeting, l.runs, l.aside) == (&m.meeting, m.runs, m.aside));
        match new {
            Some(m) if !same(&m) => self.0.push(m),
            // It is over: nothing runs any more.
            None if last.is_some_and(|l| l.runs) => {
                #[expect(clippy::cast_precision_loss, reason = "milliseconds of a recording")]
                let over = last.map(|l| Moment { at: now, recorded: l.recorded + (now - l.at) as f64 / 1000.0, runs: false, ..l.clone() });
                self.0.extend(over);
            }
            _ => {}
        }
        if self.0.len() > MOST {
            self.0.drain(..MOST / 2);
        }
    }

    /// The meeting recorded at that time, its second, and whether an aside was on.
    fn at(&self, at: i64) -> Option<(&str, f64, bool)> {
        let i = self.0.iter().rposition(|m| m.at <= at)?;
        let m = &self.0[i];
        #[expect(clippy::cast_precision_loss, reason = "milliseconds of a recording")]
        let since = if m.runs { (at - m.at) as f64 / 1000.0 } else { 0.0 };
        Some((&m.meeting, m.recorded + since, m.aside))
    }
}

fn file<T: serde::de::DeserializeOwned>(folder: &Path, name: &str) -> Option<T> {
    serde_json::from_slice(&std::fs::read(folder.join(name)).ok()?).ok()
}

/// What the user wants to be told of, read with the app closed.
#[cfg(target_os = "android")]
pub(crate) fn choice(data: &Path) -> Choice {
    file(&folder(data), CHOICE).unwrap_or_default()
}

/// Written whole, or not at all.
fn write(folder: &Path, name: &str, what: &impl Serialize) -> std::io::Result<()> {
    let new = folder.join(format!("{name}.new"));
    std::fs::write(&new, serde_json::to_vec(what)?)?;
    std::fs::rename(new, folder.join(name))
}

/// The folder of the watch, in the data of the app.
pub(crate) fn folder(data: &Path) -> PathBuf {
    // On Android, beside the one of the widgets: it is written to while the app is closed.
    data.join(if cfg!(target_os = "android") { "files/wrist" } else { "wrist" })
}

/// What only the open app can do.
pub(crate) trait Open {
    /// Something came: it is taken in, soon.
    fn came(&self);
    /// The user looks at their wrist: what they wait for there is looked for again.
    fn seen(&self);
    /// What the wrist shows now.
    fn state(&self) -> Value;
    /// Does what the phone's own buttons do, asked under the name `id`. `false`: it could not, or the user has to touch the phone.
    fn does(&self, id: &str, act: &Act) -> bool;
}

#[derive(Deserialize)]
struct Message {
    v: u32,
    ask: String,
    #[serde(default)]
    head: Value,
    #[serde(default)]
    id: String,
}

/// Does what is asked, once: a watch that did not hear the answer asks again. With the app closed, only what can wait for it.
fn does(folder: &Path, id: &str, act: &Act, app: Option<&dyn Open>) -> bool {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut asked: Vec<(String, bool)> = file(folder, ASKED).unwrap_or_default();
    if let Some((_, done)) = asked.iter().find(|(known, _)| known == id) {
        return *done;
    }
    let done = match (app, act) {
        (Some(app), act) => app.does(id, act),
        (None, Act::Tick { action, done, at }) => crate::widgets::tick(&folder.with_file_name("widgets"), *action, *done, at).is_ok(),
        (None, _) => false,
    };
    asked.push((id.into(), done));
    let over = asked.len().saturating_sub(REMEMBERED);
    if let Err(e) = write(folder, ASKED, &&asked[over..]) {
        tracing::warn!("what a watch asked is not remembered: {e}");
    }
    done
}

fn reply(with: Value) -> Value {
    let mut all = json!({ "v": VERSION, "app": env!("CARGO_PKG_VERSION") });
    if let (Some(all), Value::Object(with)) = (all.as_object_mut(), with) {
        all.extend(with);
    }
    all
}

/// What a watch was told last, for one that speaks to an app that is closed. Not that the phone records, for only the app does: it
/// was ended in the middle of a meeting.
fn left_behind(folder: &Path, now: jiff::Timestamp) -> Option<Value> {
    let mut state: Value = serde_json::from_slice(&std::fs::read(folder.join(STATE)).ok()?).ok()?;
    if state["live"].is_object() {
        // The watch leaves aside what is not newer.
        state["rev"] = now.as_millisecond().max(state["rev"].as_i64().unwrap_or(0) + 1).into();
        state["live"] = Value::Null;
        state["ask"] = Value::Null;
    }
    Some(state)
}

/// Answers what the watch said. What this version does not know, from a later watch, is answered so: the watch leaves it aside and
/// goes on with the rest. `None`: nothing was read, or there is nothing to say yet, and the watch asks again.
pub(crate) fn answer(folder: &Path, text: &[u8], app: Option<&dyn Open>) -> Option<Value> {
    let unknown = || Some(reply(json!({ "unknown": true })));
    let said: Value = serde_json::from_slice(text).ok().filter(Value::is_object)?;
    let Some(message) = Message::deserialize(&said).ok().filter(|m| m.v == VERSION) else { return unknown() };
    let inbox = Inbox::new(folder.into());
    match message.ask.as_str() {
        "hello" => {
            let state = match app {
                Some(app) => {
                    app.seen();
                    app.state()
                }
                None => left_behind(folder, jiff::Timestamp::now())?,
            };
            Some(reply(json!({ "state": state })))
        }
        "do" => {
            let act = Act::deserialize(&said).inspect_err(|e| tracing::warn!("a watch asks for something unknown: {e}"));
            let Ok(act) = act else { return unknown() };
            let done = !message.id.is_empty() && does(folder, &message.id, &act, app);
            let state = match app {
                Some(app) => Some(app.state()),
                None if done => None,
                None => left_behind(folder, jiff::Timestamp::now()),
            };
            Some(reply(json!({ "done": done, "state": state })))
        }
        "head" => {
            let told = inbox.head(message.head.to_string().as_bytes()).inspect_err(|e| tracing::warn!("a watch says {e:?}"));
            let Ok(told) = told else { return unknown() };
            if let Some(app) = app {
                app.came();
            }
            Some(reply(json!({ "told": told })))
        }
        _ => unknown(),
    }
}

/// A piece came, in `file`, which is taken away.
pub(crate) fn piece(folder: &Path, text: &[u8], file: &Path, app: Option<&dyn Open>) -> Option<Value> {
    let told = Inbox::new(folder.into()).piece(text, file).inspect_err(|e| tracing::warn!("a piece of a watch: {e:?}")).ok()?;
    if let Some(app) = app {
        app.came();
    }
    Some(reply(json!({ "told": told })))
}

/// Puts the sound of a recording together, as the core asks.
pub(crate) fn join(sound: &khairan_core::wrist::Sound, to: &Path) -> anyhow::Result<()> {
    let stretches: Vec<_> = sound
        .stretches
        .iter()
        .map(|s| khairan_audio_phone::wrist::Stretch { day: s.day.clone(), skip: s.skip, samples: s.samples, pieces: s.pieces.clone() })
        .collect();
    khairan_audio_phone::wrist::join(&stretches, &sound.asides, to)
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{
        Act, CHOICE, Choice, Course, Given, Open, STATE, What, agree, answer, asks, differs, face, file, folder, has_agreed, join, piece,
        state, to_send, write,
    };
    use crate::commands::{CallError, with_core};
    use khairan_audio_phone::Work;
    use khairan_core::core::Core;
    use khairan_core::events::CoreEvent;
    use khairan_core::i18n::tr;
    use khairan_core::model::DeviceSyncAi;
    use khairan_core::wrist::{Inbox, OnWatch, Said};
    use khairan_phone::{FromWrist, PhoneExt, Watch};
    use serde::Serialize;
    use serde_json::{Value, json};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
    use std::time::Duration;
    use tauri::{AppHandle, Emitter, Manager, Runtime};
    use tokio::sync::Notify;
    use tokio::sync::broadcast::error::RecvError;

    /// Many changes come together.
    const TOGETHER: Duration = Duration::from_millis(150);
    /// How often what waited for something else is looked at again: a note, for the text of a meeting to be written.
    const AGAIN: Duration = Duration::from_secs(20);
    /// Sent to the page when what waits on the watch changed.
    const CHANGED: &str = "phone://watch";
    /// What stands for the notification that asks the user to start on the phone.
    const START: &str = "wrist";

    pub(crate) struct Wrist {
        app: AppHandle,
        core: Core,
        folder: PathBuf,
        came: Notify,
        /// A note or a question may have come, or there is time for it now.
        said: Notify,
        changed: Notify,
        waiting: Mutex<Vec<OnWatch>>,
        /// Notes on their way, or without their text yet.
        notes: Mutex<usize>,
        /// This phone has no room for the rest.
        full: Mutex<bool>,
        choice: Mutex<Choice>,
        course: Mutex<Course>,
        told: Mutex<Value>,
        /// The question whose text could not be written, once.
        unwritten: Mutex<Option<String>>,
        /// The questions whose answer the wrist showed.
        read: Mutex<Vec<String>>,
    }

    static OPEN: OnceLock<Arc<Wrist>> = OnceLock::new();

    /// The app, if it is open. Android asks when it is not.
    fn open() -> Option<&'static dyn Open> {
        OPEN.get().map(|w| w.as_ref() as &dyn Open)
    }

    fn of<T>(kept: &Mutex<T>) -> MutexGuard<'_, T> {
        kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Called by the native side, on a thread of its own: may take a while.
    pub(crate) fn said(folder: &Path, text: &[u8], file: Option<&Path>) -> Option<Value> {
        match file {
            Some(file) => piece(folder, text, file, open()),
            None => answer(folder, text, open()),
        }
    }

    impl Open for Wrist {
        fn came(&self) {
            self.came.notify_one();
            self.said.notify_one();
        }

        fn seen(&self) {
            crate::asked::phone::looks_from_the_pocket(&self.app, &self.core);
        }

        fn state(&self) -> Value {
            self.tell();
            of(&self.told).clone()
        }

        fn does(&self, id: &str, act: &Act) -> bool {
            let done = match act {
                Act::Mark { at } => self.mark(at),
                Act::Pause => self.core.pause_meeting(true),
                Act::Resume => self.core.pause_meeting(false),
                Act::Stop => tauri::async_runtime::block_on(self.core.stop_meeting()),
                Act::Aside { on } => {
                    self.core.set_aside(*on);
                    Ok(())
                }
                Act::Tick { action, done, .. } => self.core.tick_outside(*action, *done).map(|_| ()),
                Act::Start { key } => return self.start(key.clone()),
                Act::Forget => {
                    let _ = tauri::async_runtime::block_on(self.app.phone().take_back(&[START]));
                    Ok(())
                }
                Act::Ask { what, key } => match self.asks(id, *what, key) {
                    Ok(true) => {
                        crate::asked::phone::leaves_from_the_pocket(&self.app, &self.core);
                        Ok(())
                    }
                    Ok(false) => return false,
                    Err(e) => Err(e),
                },
                Act::Read { question } => self.is_read(question),
            };
            // The answer says how things stand, and the recorder answers by an event of its own.
            if matches!(act, Act::Pause | Act::Resume | Act::Aside { .. }) {
                std::thread::sleep(TOGETHER);
            }
            done.inspect_err(|e| tracing::warn!("what a watch asked was not done: {e:#}")).is_ok()
        }
    }

    impl Wrist {
        fn asks(&self, id: &str, what: What, key: &str) -> anyhow::Result<bool> {
            asks(&self.core, &self.folder, self.core.answerer()?.as_ref(), id, what, key)
        }

        fn has_agreed(&self) -> anyhow::Result<bool> {
            Ok(has_agreed(&self.folder, self.core.answerer()?.as_ref()))
        }

        fn mark(&self, at: &str) -> anyhow::Result<()> {
            let at = khairan_protocol::parse_rfc3339(at).map(|at| at.timestamp().as_millisecond());
            let there = at.and_then(|at| of(&self.course).at(at).map(|(meeting, second, aside)| (meeting.to_string(), second, aside)));
            match there {
                Some((meeting, second, aside)) => self.core.mark_moment_at(&meeting, second, aside).map(|_| ()),
                // Before the app was started again: at least the one of now.
                None => self.core.mark_moment(None).map(|_| ()),
            }
        }

        /// On the screen, the page starts as its own button does. Otherwise the system lets no app open the microphone: the user is
        /// asked to touch the phone.
        fn start(&self, key: Option<String>) -> bool {
            if crate::life::awake(&self.app) {
                crate::outside::phone::starts(&self.app, key);
                return true;
            }
            let lang = self.core.settings().lang().to_string();
            let title = tr(&lang, "Enregistrer avec ce téléphone", "Record with this phone");
            let body = tr(&lang, "Demandé depuis votre montre. Touchez pour continuer.", "Asked from your watch. Touch to go on.");
            let told = tauri::async_runtime::block_on(self.app.phone().ask_to_start(&title, &body, START, key.as_deref()));
            if let Err(e) = told {
                tracing::warn!("the phone does not ask to start: {e}");
            }
            false
        }

        fn take_in(&self) {
            let inbox = Inbox::new(self.folder.clone());
            let waiting = match self.core.take_in_wrist(&inbox, &join) {
                Ok(waiting) => waiting,
                Err(e) => return tracing::error!("what a watch sent waits: {e:#}"),
            };
            let full = inbox.full();
            let was = (std::mem::replace(&mut *of(&self.waiting), waiting.clone()), std::mem::replace(&mut *of(&self.full), full));
            if was != (waiting, full) {
                let _ = self.app.emit(CHANGED, ());
            }
        }

        /// The wrist showed the answer to `question`: it is not announced, or no longer.
        fn is_read(&self, question: &str) -> anyhow::Result<()> {
            of(&self.read).push(question.into());
            if let Some(about) = self.core.db().get_request(question)?.and_then(|asked| asked.meeting_id) {
                let _ = tauri::async_runtime::block_on(self.app.phone().take_back(&[crate::asked::opens(question, &about)]));
            }
            Ok(())
        }

        /// What was said, as text. `None`: nothing writes it here.
        async fn text(&self, said: &Said) -> anyhow::Result<Option<String>> {
            let Some(engine) = crate::recording::engine_of(&self.app) else { return Ok(None) };
            engine.ready().await;
            let s = self.core.settings();
            let (tell, mut heard) = tokio::sync::mpsc::unbounded_channel();
            let work = Work {
                file: said.file.clone(),
                from: 0.0,
                to: Some(khairan_audio_phone::seconds(&said.file)),
                language: said.language.clone(),
                vocabulary: s.audio.vocabulary.clone(),
                silence_ms: s.audio.silence_ms,
            };
            engine.write(work, tell).await?;
            let mut text = vec![];
            while let Some(said) = heard.recv().await {
                text.push(said.text);
            }
            Ok(Some(text.join(" ")))
        }

        /// Writes the text of the questions that are here and puts them, while the meeting goes on: their user waits for the answer.
        async fn write_questions(&self) -> anyhow::Result<()> {
            let inbox = Inbox::new(self.folder.clone());
            for said in self.core.questions_of_the_watch(&inbox, &join)? {
                // The wrist says that its text is being written.
                self.changed.notify_one();
                let lang = self.core.settings().lang().to_string();
                let text = if self.has_agreed()? { Some(self.text(&said).await) } else { None };
                // While the text is being written, the user may take it back, and a computer may turn to another AI.
                match if self.has_agreed()? { text } else { None } {
                    None => {
                        let why = tr(&lang, "posez d’abord une question sur le téléphone", "first ask a question on the phone");
                        self.core.leave_question_of_the_watch(&inbox, &said.id, &why)?;
                    }
                    Some(Ok(Some(text))) => {
                        self.core.put_question_of_the_watch(&inbox, &said.id, &text)?;
                        crate::asked::phone::leaves_from_the_pocket(&self.app, &self.core);
                    }
                    Some(Ok(None)) => return Ok(()),
                    // Tried once more, and then said: nobody waits longer than that for an answer.
                    Some(Err(e)) if of(&self.unwritten).replace(said.id.clone()).as_ref() != Some(&said.id) => return Err(e),
                    Some(Err(e)) => {
                        tracing::warn!("a question said to the watch is left: {e:#}");
                        let why = tr(&lang, "son texte n’a pas pu être écrit", "its text could not be written");
                        self.core.leave_question_of_the_watch(&inbox, &said.id, &why)?;
                    }
                }
                self.changed.notify_one();
            }
            Ok(())
        }

        /// Writes the text of the notes that are here, one after the other. A meeting being recorded or written comes first: a note
        /// can wait.
        async fn write_notes(&self) -> anyhow::Result<()> {
            let inbox = Inbox::new(self.folder.clone());
            let (ready, all) = self.core.notes_of_the_watch(&inbox, &join)?;
            self.count(all);
            for (i, note) in ready.into_iter().enumerate() {
                let live = self.core.live_state();
                if live.meeting.is_some() || live.writing.is_some() {
                    return Ok(());
                }
                let Some(text) = self.text(&note).await? else { return Ok(()) };
                self.core.write_note_of_the_watch(&inbox, &note.id, &text)?;
                self.count(all - i - 1);
            }
            Ok(())
        }

        fn count(&self, notes: usize) {
            if std::mem::replace(&mut *of(&self.notes), notes) != notes {
                let _ = self.app.emit(CHANGED, ());
            }
        }

        /// Whether there is something new for the watch.
        fn tell(&self) -> bool {
            let (now, s, choice, live) = (jiff::Timestamp::now(), self.core.settings(), *of(&self.choice), self.core.live_state());
            let given = match Given::now(&self.core, &self.folder, choice, &live, now) {
                Ok(given) => given,
                Err(e) => {
                    tracing::warn!("the watch keeps what it shows: {e:#}");
                    return false;
                }
            };
            let mut told = of(&self.told);
            let mut new = state(&given, choice, &live, s.lang(), s.privacy.consent_reminder, now.as_second());
            if !differs(&told, &new) {
                return false;
            }
            new["rev"] = now.as_millisecond().max(told["rev"].as_i64().unwrap_or(0) + 1).into();
            if let Err(e) = write(&self.folder, STATE, &new) {
                tracing::warn!("what the watch shows is not kept: {e}");
            }
            *told = new;
            true
        }
    }

    /// What the page « Montre » and the lists show.
    #[derive(Debug, Clone, Default, Serialize)]
    pub(crate) struct Shown {
        /// The watch, as the system names it; `None`: none is paired with this phone.
        watch: Option<Watch>,
        #[serde(flatten)]
        choice: Choice,
        /// The meetings that wait for it.
        waiting: Vec<OnWatch>,
        /// The notes that wait for it, or for their text.
        notes: usize,
        /// This phone has no room for the rest.
        full: bool,
        /// The meetings it recorded lately.
        recorded: Vec<String>,
    }

    fn wrist(app: &AppHandle) -> Option<Arc<Wrist>> {
        app.try_state::<Arc<Wrist>>().map(|w| w.inner().clone())
    }

    #[tauri::command]
    pub(crate) async fn watch(app: AppHandle) -> Shown {
        let Some(wrist) = wrist(&app) else { return Shown::default() };
        let watch = app.phone().watch().await.unwrap_or_default();
        // The made-up link has no pair for the system to tell of.
        #[cfg(feature = "made-up")]
        let watch = watch.or(Some(Watch { name: None, app: true, near: true }));
        let (full, recorded) = (*of(&wrist.full), Inbox::new(wrist.folder.clone()).meetings());
        Shown { watch, choice: *of(&wrist.choice), waiting: of(&wrist.waiting).clone(), notes: *of(&wrist.notes), full, recorded }
    }

    /// What the user wants to be told of.
    pub(crate) fn choice(app: &AppHandle) -> Choice {
        wrist(app).map(|wrist| *of(&wrist.choice)).unwrap_or_default()
    }

    /// What the user wants on their wrist.
    #[tauri::command]
    pub(crate) async fn set_watch(app: AppHandle, choice: Choice) -> Result<(), String> {
        let Some(wrist) = wrist(&app) else { return Ok(()) };
        write(&wrist.folder, CHOICE, &choice).map_err(|e| e.to_string())?;
        *of(&wrist.choice) = choice;
        wrist.changed.notify_one();
        Ok(())
    }

    /// The AIs the user let read what they ask, each named to them on the phone: a watch may ask them too. None: they take it back, and
    /// what was asked and is not done is given up.
    #[tauri::command]
    pub(crate) async fn agree_to_ai(app: AppHandle, ais: Vec<DeviceSyncAi>) -> Result<(), CallError> {
        if let Some(wrist) = wrist(&app)
            && agree(&wrist.folder, &ais).map_err(|e| e.to_string())?
        {
            wrist.changed.notify_one();
        }
        if ais.is_empty() { with_core(&app, Core::device_sync_take_back_all).await } else { Ok(()) }
    }

    /// Whether the question `id` came from the watch, which may show its answer by itself.
    pub(crate) fn has_asked(app: &AppHandle, id: &str) -> bool {
        wrist(app).is_some_and(|wrist| Inbox::new(wrist.folder.clone()).has_question(id))
    }

    /// Whether the watch showed the answer to the question `id`.
    pub(crate) fn has_read(app: &AppHandle, id: &str) -> bool {
        wrist(app).is_some_and(|wrist| of(&wrist.read).iter().any(|read| read == id))
    }

    /// The user no longer waits for what is left on the watch.
    #[tauri::command]
    pub(crate) async fn without_watch(app: AppHandle, meeting: String) -> Result<(), String> {
        let Some(wrist) = wrist(&app) else { return Ok(()) };
        wrist.core.go_without_the_watch(&Inbox::new(wrist.folder.clone()), &meeting).map_err(|e| format!("{e:#}"))?;
        wrist.came();
        Ok(())
    }

    /// Something changed that the core has no event for.
    pub(crate) fn look_again<R: Runtime>(app: &AppHandle<R>) {
        if let Some(wrist) = app.try_state::<Arc<Wrist>>() {
            wrist.changed.notify_one();
        }
    }

    /// Before the sync starts: a meeting that waits for its sound does not go to the other devices.
    pub(crate) fn follow(app: &AppHandle, core: &Core, data: &Path) {
        let folder = folder(data);
        if let Err(e) = std::fs::create_dir_all(&folder) {
            return tracing::error!("no watch with this phone: {e}");
        }
        let wrist = Arc::new(Wrist {
            app: app.clone(),
            core: core.clone(),
            came: Notify::new(),
            said: Notify::new(),
            changed: Notify::new(),
            waiting: Mutex::default(),
            notes: Mutex::default(),
            full: Mutex::default(),
            choice: Mutex::new(file(&folder, CHOICE).unwrap_or_default()),
            course: Mutex::default(),
            told: Mutex::new(file(&folder, STATE).unwrap_or_else(|| json!({}))),
            unwritten: Mutex::default(),
            read: Mutex::default(),
            folder: folder.clone(),
        });
        wrist.take_in();
        wrist.tell();
        app.manage(wrist.clone());
        let _ = OPEN.set(wrist.clone());
        #[cfg(feature = "made-up")]
        super::made_up::listen(folder.clone());
        let mut events = core.subscribe();
        let heard = wrist.clone();
        tauri::async_runtime::spawn(async move {
            let mut recording = None;
            loop {
                match events.recv().await {
                    Ok(CoreEvent::Live(s)) => {
                        of(&heard.course).follows(&s, jiff::Timestamp::now().as_millisecond());
                        // Four a second while it records: only what a wrist shows of it counts.
                        let now = (s.state, s.aside, s.interrupted.map(|i| i.reason), s.meeting.map(|m| (m.id, m.title, m.confidential)));
                        if recording.as_ref() == Some(&now) {
                            continue;
                        }
                        recording = Some(now);
                    }
                    Ok(CoreEvent::MeetingsChanged) | Err(RecvError::Lagged(_)) => heard.came.notify_one(),
                    Ok(CoreEvent::Report { .. } | CoreEvent::SettingsChanged(_)) => {}
                    Ok(CoreEvent::Request(_)) => {
                        heard.changed.notify_one();
                        continue;
                    }
                    // Whether the computer is there: only while something may be asked of it.
                    Ok(CoreEvent::DeviceSync(_)) if recording.as_ref().is_some_and(|(.., meeting)| meeting.is_some()) => {
                        heard.changed.notify_one();
                        continue;
                    }
                    Ok(_) => continue,
                    Err(RecvError::Closed) => return,
                }
                heard.changed.notify_one();
                heard.said.notify_one();
            }
        });
        let came = wrist.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let _ = tokio::time::timeout(AGAIN, came.came.notified()).await;
                tokio::time::sleep(TOGETHER).await;
                let now = came.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || now.take_in()).await;
                // What became confidential is told.
                came.changed.notify_one();
            }
        });
        let words = wrist.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                if let Err(e) = words.write_questions().await {
                    tracing::warn!("a question said to the watch waits: {e:#}");
                }
                if let Err(e) = words.write_notes().await {
                    tracing::warn!("a note said to the watch waits: {e:#}");
                }
                let _ = tokio::time::timeout(AGAIN, words.said.notified()).await;
            }
        });
        tauri::async_runtime::spawn(async move {
            let (app, of_watch) = (wrist.app.clone(), folder.clone());
            let heard = move |s: FromWrist| {
                let (app, folder) = (app.clone(), of_watch.clone());
                tauri::async_runtime::spawn(async move {
                    let answer = tauri::async_runtime::spawn_blocking(move || said(&folder, s.text.as_bytes(), s.file.as_deref())).await;
                    let answer = answer.ok().flatten().map(|a| a.to_string());
                    if let Err(e) = app.phone().answer_wrist(s.which, answer.as_deref()).await {
                        tracing::warn!("a watch waits for its answer: {e}");
                    }
                });
            };
            if let Err(e) = wrist.app.phone().watch_wrist(&folder, heard).await {
                tracing::error!("no watch speaks to this phone: {e}");
            }
            let mut sent = Value::Null;
            loop {
                let now = wrist.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || now.tell()).await;
                let news = to_send(&of(&wrist.told), &mut sent);
                if let Some(told) = news {
                    let face = face(&told, jiff::Timestamp::now().as_second());
                    if let Err(e) = wrist.app.phone().tell_wrist(&told.to_string(), &face.to_string()).await {
                        tracing::warn!("the watch is told later: {e}");
                    }
                }
                wrist.changed.notified().await;
                tokio::time::sleep(TOGETHER).await;
            }
        });
    }
}

/// Called by `Wrist.kt`, also when the app is closed.
#[cfg(target_os = "android")]
mod native {
    use jni::JNIEnv;
    use jni::objects::{JClass, JString};
    use jni::sys::jstring;
    use std::path::PathBuf;

    #[expect(unsafe_code, reason = "the name Android looks for")]
    // SAFETY: no other function of the library has the name of this Kotlin function.
    #[unsafe(no_mangle)]
    extern "system" fn Java_app_khairan_phone_Wrist_said(
        mut env: JNIEnv<'_>,
        _: JClass<'_>,
        folder: JString<'_>,
        text: JString<'_>,
        file: JString<'_>,
    ) -> jstring {
        let mut read = |s: &JString<'_>| env.get_string(s).map(String::from).ok();
        let (folder, text) = (read(&folder), read(&text));
        let file = if file.is_null() { None } else { read(&file).map(PathBuf::from) };
        let said = folder.zip(text).and_then(|(folder, text)| super::phone::said(&PathBuf::from(folder), text.as_bytes(), file.as_deref()));
        said.and_then(|said| env.new_string(said.to_string()).ok()).map_or(std::ptr::null_mut(), JString::into_raw)
    }
}

/// The link of the simulators and emulators, which cannot be paired without an account: the same words, over a socket of this
/// phone only. Each message: the length of its text and of its file, on four bytes each, then both. The answer: the length of its
/// text, then it; no length, not understood.
#[cfg(all(feature = "made-up", any(mobile, test)))]
#[cfg_attr(not(mobile), expect(dead_code, reason = "a computer only tests it"))]
mod made_up {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::Path;

    fn length(link: &mut TcpStream) -> std::io::Result<u64> {
        let mut bytes = [0; 4];
        link.read_exact(&mut bytes)?;
        Ok(u32::from_be_bytes(bytes).into())
    }

    pub(super) fn serve(
        link: &mut TcpStream,
        folder: &Path,
        said: impl Fn(&Path, &[u8], Option<&Path>) -> Option<serde_json::Value>,
    ) -> std::io::Result<()> {
        loop {
            let (text, file) = (length(link)?, length(link)?);
            let mut words = vec![];
            link.take(text).read_to_end(&mut words)?;
            let came = folder.join(format!("came-{:?}", std::thread::current().id()));
            if file > 0 {
                let mut sound = link.take(file);
                // A disk that is full: the rest is read all the same.
                if std::io::copy(&mut sound, &mut std::fs::File::create(&came)?).is_err() {
                    std::io::copy(&mut sound, &mut std::io::sink())?;
                }
            }
            let answer = said(folder, &words, (file > 0).then_some(came.as_path())).map(|a| a.to_string()).unwrap_or_default();
            link.write_all(&u32::try_from(answer.len()).unwrap_or(0).to_be_bytes())?;
            link.write_all(answer.as_bytes())?;
        }
    }

    #[cfg(mobile)]
    pub(super) fn listen(folder: std::path::PathBuf) {
        const PORT: u16 = 47_815;
        let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", PORT)) else { return tracing::error!("no made-up watch") };
        std::thread::spawn(move || {
            for mut link in listener.incoming().flatten() {
                let folder = folder.clone();
                std::thread::spawn(move || serve(&mut link, &folder, super::phone::said));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::model::MeetingFilter;
    use sha2::{Digest, Sha256};
    use std::cell::{Cell, RefCell};

    /// Ten seconds of a made-up sound, as a watch writes it.
    const CHIRP: &[u8] = include_bytes!("../../../fixtures/wrist/chirp.aac");
    const ID: &str = "0c7d1f2e-5a3b-4c6d-8e9f-a0b1c2d3e4f5";

    #[derive(Default)]
    struct Told {
        came: Cell<u32>,
        seen: Cell<u32>,
        did: RefCell<Vec<Act>>,
    }

    impl Open for Told {
        fn came(&self) {
            self.came.set(self.came.get() + 1);
        }

        fn seen(&self) {
            self.seen.set(self.seen.get() + 1);
        }

        fn state(&self) -> Value {
            json!({ "lang": "fr" })
        }

        fn does(&self, _: &str, act: &Act) -> bool {
            self.did.borrow_mut().push(act.clone());
            *act != Act::Stop
        }
    }

    fn ask(folder: &Path, what: &Value, app: Option<&dyn Open>) -> Option<Value> {
        answer(folder, what.to_string().as_bytes(), app)
    }

    fn head(rev: u64, over: bool) -> Value {
        json!({ "v": 1, "ask": "head", "head": {
            "v": 1, "id": ID, "kind": "meeting", "rev": rev, "seconds": 10, "pieces": 3, "over": over, "why": "user", "marks": [4.0],
            "stretches": [{ "day": "2026-12-25T14:05:00+01:00", "piece": 0, "skip": 2112, "samples": 160_000 }],
        }})
    }

    fn send(folder: &Path, n: usize, sound: &[u8], app: Option<&dyn Open>) -> Option<Value> {
        let file = folder.join("came");
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(&file, sound).unwrap();
        let sum: String = Sha256::digest(sound).iter().map(|b| format!("{b:02x}")).collect();
        piece(folder, json!({ "v": 1, "id": ID, "n": n, "bytes": sound.len(), "sum": sum }).to_string().as_bytes(), &file, app)
    }

    #[test]
    fn a_sound_in_three_pieces_one_of_them_lost_becomes_a_meeting_of_the_phone() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder(dir.path());
        let ends = khairan_audio_common::adts::ends(CHIRP);
        let pieces = [&CHIRP[..ends[49]], &CHIRP[ends[49]..ends[99]], &CHIRP[ends[99]..]];
        let app = Told::default();
        let told = ask(&folder, &head(1, true), Some(&app)).unwrap();
        assert_eq!((&told["told"]["have"], &told["told"]["all"], &told["v"]), (&json!([]), &json!(false), &json!(1)));
        // The app is closed for the second one, and the third is lost.
        send(&folder, 0, pieces[0], Some(&app)).unwrap();
        send(&folder, 2, pieces[2], None).unwrap();
        assert_eq!(ask(&folder, &head(1, true), None).unwrap()["told"]["have"], json!([0, 2]));
        assert_eq!(send(&folder, 1, pieces[1], Some(&app)).unwrap()["told"]["all"], true);
        assert_eq!(app.came.get(), 3);

        let core = crate::testing::phone();
        assert_eq!(core.take_in_wrist(&Inbox::new(folder), &join).unwrap(), []);
        let m = core.db().list_meetings(&MeetingFilter::default()).unwrap().remove(0).meeting;
        assert_eq!((m.started_at.as_str(), m.ended_at.as_deref()), ("2026-12-25T14:05:00+01:00", Some("2026-12-25T14:05:10+01:00")));
        assert_eq!(khairan_audio_phone::seconds(&crate::testing::folder().join("work").join(&m.id).join("me.wav")), 10.0);
        assert_eq!(core.db().notes(&m.id).unwrap()[0].at_s, Some(4.0));
    }

    /// Ended in the middle of a meeting, it left behind that it was recording.
    #[test]
    fn a_phone_whose_app_is_closed_is_not_said_to_record() {
        let dir = tempfile::tempdir().unwrap();
        let live = json!({ "key": "meeting:1", "title": "Point Cygne", "secret": false, "paused": false, "recorded": 60, "since": 5 });
        let answerer = json!({ "by": "MacBook de Camille", "near": true, "agreed": true });
        let mut left = json!({ "rev": 7, "lang": "fr", "live": live, "ask": answerer, "open": 2 });
        write(dir.path(), STATE, &left).unwrap();
        let hello = json!({ "v": 1, "ask": "hello" });
        for said in [&hello, &wants("a", "stop", &json!({}))] {
            let state = &ask(dir.path(), said, None).unwrap()["state"];
            assert_eq!((&state["live"], &state["ask"], &state["open"]), (&Value::Null, &Value::Null, &json!(2)), "{said}");
            assert!(state["rev"].as_i64() > Some(7), "the watch would leave it aside: {state}");
        }
        left["live"] = Value::Null;
        write(dir.path(), STATE, &left).unwrap();
        assert_eq!(ask(dir.path(), &hello, None).unwrap()["state"], left, "nothing to put right");
    }

    #[test]
    fn a_watch_that_says_hello_is_told_what_it_may_show_even_when_the_app_is_closed() {
        let dir = tempfile::tempdir().unwrap();
        let hello = json!({ "v": 1, "ask": "hello", "app": "9.0.0", "more": 1 });
        assert_eq!(ask(dir.path(), &hello, Some(&Told::default())).unwrap()["state"]["lang"], "fr");
        assert_eq!(ask(dir.path(), &hello, None), None, "the app was never opened");
        std::fs::write(dir.path().join(STATE), r#"{"lang":"en"}"#).unwrap();
        assert_eq!(ask(dir.path(), &hello, None).unwrap()["state"]["lang"], "en");
    }

    /// It leaves that aside, and goes on with the rest.
    #[test]
    fn a_later_watch_is_told_what_this_phone_does_not_know() {
        let dir = tempfile::tempdir().unwrap();
        let app = Told::default();
        let mut sung = head(1, false);
        sung["head"]["kind"] = "song".into();
        for unknown in [
            json!({ "v": 2, "ask": "hello" }),
            json!({ "v": 1, "ask": "sing" }),
            json!({ "v": 1, "ask": "head" }),
            sung,
            wants("a", "sing", &json!({})),
            wants("a", "aside", &json!({})),
        ] {
            assert_eq!(ask(dir.path(), &unknown, Some(&app)).unwrap()["unknown"], true, "{unknown}");
        }
        assert_eq!((app.came.get(), app.seen.get(), app.did.borrow().len()), (0, 0, 0));
        // Nothing was read.
        assert_eq!(ask(dir.path(), &json!([]), Some(&app)), None);
        assert_eq!(answer(dir.path(), b"{", Some(&app)), None);
    }

    /// What the two apps say to each other, in this version, then in each released one: theirs is never written again
    /// (`docs/contracts.md` §12, Between versions).
    fn examples() -> Vec<(String, Value)> {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let released = std::fs::read_dir(fixtures.join("data-folders")).unwrap().map(|d| d.unwrap().path().join("wrist.json"));
        let all = [fixtures.join("wrist/said.json")].into_iter().chain(released.filter(|f| f.exists()));
        all.map(|f| (f.display().to_string(), serde_json::from_slice(&std::fs::read(f).unwrap()).unwrap())).collect()
    }

    #[test]
    fn what_each_version_of_the_watch_says_is_understood() {
        let names = Act::deserialize(&json!({ "do": "" })).unwrap_err().to_string();
        let known: Vec<&str> = names.split('`').skip(3).step_by(2).collect();
        for (n, (from, said)) in examples().into_iter().enumerate() {
            let dir = tempfile::tempdir().unwrap();
            let app = Told::default();
            let said_of =
                |name: &str| said["watch"].as_object().unwrap().values().filter(|s| s["ask"] == name).cloned().collect::<Vec<_>>();
            for said in ["hello", "do", "head"].map(said_of).concat() {
                let answer = ask(dir.path(), &said, Some(&app)).unwrap();
                assert_eq!(answer.get("unknown"), None, "{from}: {said}");
            }
            assert_eq!(app.did.borrow().len(), said_of("do").len(), "{from}: each was done");
            assert_eq!((app.came.get() as usize, app.seen.get() as usize), (said_of("head").len(), said_of("hello").len()), "{from}");
            assert!(khairan_core::wrist::Piece::deserialize(&said["piece"]).is_ok(), "{from}");
            let not_there: Vec<_> = known.iter().filter(|name| !said_of("do").iter().any(|s| s["do"] == **name)).collect();
            assert!(n > 0 || not_there.is_empty(), "no example of {not_there:?} in {from}");
        }
    }

    #[test]
    fn a_note_stopped_at_once_is_answered_as_taken() {
        let (_, said) = examples().remove(0);
        let dir = tempfile::tempdir().unwrap();
        let answer = ask(dir.path(), &said["watch"]["nothing heard"], Some(&Told::default())).unwrap();
        assert_eq!(answer["told"], said["phone"]["taken"]["told"]);
    }

    /// Where `new` does not say what `old` does, in the same words: a member that is gone, or is something else. Nothing at all is
    /// always an answer.
    fn gone(at: &str, old: &Value, new: &Value) -> Vec<String> {
        let kind = |v: &Value| (v.is_boolean(), v.is_i64(), v.is_f64(), v.is_string(), v.is_array(), v.is_object());
        match (old, new) {
            (Value::Null, _) | (_, Value::Null) => vec![],
            (Value::Object(old), Value::Object(new)) => {
                let each = |(name, old): (&String, &Value)| {
                    let at = format!("{at}.{name}");
                    new.get(name).map_or_else(|| vec![at.clone()], |new| gone(&at, old, new))
                };
                old.iter().flat_map(each).collect()
            }
            (Value::Array(old), Value::Array(new)) => old.first().zip(new.first()).map_or(vec![], |(old, new)| gone(at, old, new)),
            _ if kind(old) == kind(new) => vec![],
            _ => vec![at.to_string()],
        }
    }

    #[test]
    fn each_version_of_the_watch_is_told_what_it_reads() {
        let now = 1_798_203_900;
        let mut given = given(now);
        let seen = &mut given.seen;
        let action = khairan_core::outside::ToDo { id: 4, text: "Prévenir le support".into(), due: Some("2026-12-26".into()) };
        let call = Some("Teams".to_string());
        let (title, place) = ("Point Cygne".to_string(), Some("Salle Pléiade".to_string()));
        seen.meetings =
            Some(vec![khairan_core::outside::Coming { key: "event:cygne".into(), start: now, end: now + 60, title, place, call }]);
        seen.actions = Some(vec![action.clone()]);
        let (title, project) = ("Atelier Brindille".to_string(), Some("Brindille".to_string()));
        seen.report =
            Some(khairan_core::outside::LastReport { title, minutes: 42, project, brief: "Deux écrans.".into(), actions: vec![action] });
        given.secret = vec![ID.into()];
        given.answerer = Some(read_by(&[]));
        given.asked = vec![Asked {
            id: ID.into(),
            key: "meeting:2026-12-25-1400-hublot".into(),
            text: Some("Qu’est-ce qui reste à trancher ?".into()),
            state: khairan_core::outside::Stands::Done,
            answer: Some("Le nombre de sites.".into()),
            more: false,
            at: Some(1_400),
            who: Some("Thomas".into()),
        }];
        let interrupted = Some(khairan_core::events::Interruption { reason: "call".into(), at_s: 60.0 });
        let s = LiveState { interrupted, ..recording("paused", 60.0, false) };
        let mut all = state(&given, Choice::default(), &s, "fr", true, now);
        all["rev"] = json!(7);
        let dir = tempfile::tempdir().unwrap();
        let app = Told::default();
        ask(dir.path(), &head(1, false), Some(&app)).unwrap();
        send(dir.path(), 0, b"abc", Some(&app)).unwrap();
        let answers = [
            ("state", reply(json!({ "state": all }))),
            ("done", ask(dir.path(), &wants("a", "pause", &json!({})), None).unwrap()),
            ("told", ask(dir.path(), &head(2, false), Some(&app)).unwrap()),
            ("unknown", ask(dir.path(), &wants("b", "sing", &json!({})), Some(&app)).unwrap()),
        ];
        for (n, (from, said)) in examples().into_iter().enumerate() {
            for (what, now) in &answers {
                assert_eq!(gone(what, &said["phone"][what], now), [""; 0], "{from}");
                // The example of this version has all that it says.
                assert!(n > 0 || gone(what, now, &said["phone"][what]).is_empty(), "{from}: {:?}", gone(what, now, &said["phone"][what]));
            }
            let face = face(&all, now - 1);
            assert_eq!(gone("face", &said["face"], &face), [""; 0], "{from}");
            assert!(n > 0 || gone("face", &face, &said["face"]).is_empty(), "{from}");
        }
    }

    fn wants(id: &str, what: &str, with: &Value) -> Value {
        let mut ask = json!({ "v": 1, "ask": "do", "id": id, "do": what });
        ask.as_object_mut().unwrap().extend(with.as_object().unwrap().clone());
        ask
    }

    #[test]
    fn what_a_watch_asks_twice_is_done_once() {
        let dir = tempfile::tempdir().unwrap();
        let app = Told::default();
        let mark = wants("a", "mark", &json!({ "at": "2026-12-25T14:05:00+01:00" }));
        for _ in 0..2 {
            let said = ask(dir.path(), &mark, Some(&app)).unwrap();
            assert_eq!((&said["done"], &said["state"]["lang"]), (&json!(true), &json!("fr")));
        }
        for _ in 0..2 {
            assert_eq!(ask(dir.path(), &wants("b", "stop", &json!({})), Some(&app)).unwrap()["done"], false);
        }
        assert_eq!(*app.did.borrow(), [Act::Mark { at: "2026-12-25T14:05:00+01:00".into() }, Act::Stop]);
        ask(dir.path(), &wants("c", "start", &json!({ "key": "meeting:cygne" })), Some(&app)).unwrap();
        ask(dir.path(), &wants("d", "start", &json!({ "key": null })), Some(&app)).unwrap();
        assert_eq!(app.did.borrow()[2..], [Act::Start { key: Some("meeting:cygne".into()) }, Act::Start { key: None }]);
        // Without what tells it from another.
        assert_eq!(ask(dir.path(), &wants("", "pause", &json!({})), Some(&app)).unwrap()["done"], false);
        assert_eq!(app.did.borrow().len(), 4);
    }

    #[test]
    fn a_tick_waits_for_the_app_to_be_opened_and_nothing_else_does() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("wrist");
        std::fs::create_dir_all(&folder).unwrap();
        let tick = wants("a", "tick", &json!({ "action": 4, "done": true, "at": "2026-12-25T14:05:00+01:00" }));
        assert_eq!(ask(&folder, &tick, None).unwrap()["done"], true);
        assert_eq!(ask(&folder, &wants("b", "stop", &json!({})), None).unwrap()["done"], false);
        let mut taken = vec![];
        crate::widgets::take_in(&dir.path().join("widgets"), |tick| {
            taken.push((tick.id, tick.done, tick.at));
            true
        });
        assert_eq!(taken, [(4, true, 1_798_203_900)]);
    }

    fn recording(state: &str, recorded: f64, confidential: bool) -> LiveState {
        let meeting = serde_json::from_value(json!({
            "id": "2026-12-25-1400-hublot", "title": "Point Hublot", "started_at": "2026-12-25T14:00:00+01:00", "status": "live", "confidential": confidential,
        }));
        LiveState { state: state.into(), meeting: Some(meeting.unwrap()), recorded_s: Some(recorded), ..LiveState::default() }
    }

    fn given(now: i64) -> Given {
        let core = crate::testing::phone();
        let nowhere = Path::new("nowhere");
        Given::now(&core, nowhere, Choice::default(), &LiveState::default(), jiff::Timestamp::from_second(now).unwrap()).unwrap()
    }

    fn shown(s: &LiveState, now: i64) -> Value {
        state(&given(now), Choice::default(), s, "fr", true, now)
    }

    /// The meeting `Point Hublot` of [`recording`], on this phone.
    fn hublot(core: &Core) -> String {
        let m = recording("listening", 60.0, false).meeting.unwrap();
        core.db().insert_meeting(&m).unwrap();
        meeting_key(&m.id)
    }

    fn ai(name: &str, company: &str) -> DeviceSyncAi {
        DeviceSyncAi { name: Some(name.into()), company: Some(company.into()) }
    }

    fn read_by(reads: &[DeviceSyncAi]) -> Answerer {
        Answerer { by: "MacBook de Camille".into(), near: true, reads: reads.to_vec() }
    }

    /// The App Store and Google Play ask that the user be told first which AI reads it and which company that goes to: the page does.
    #[test]
    fn no_question_of_a_watch_leaves_before_the_user_agreed_on_the_phone() {
        let dir = tempfile::tempdir().unwrap();
        let core = crate::testing::phone();
        let key = hublot(&core);
        let inbox = Inbox::new(dir.path().into());
        let mut n = 0;
        // This phone is linked to nobody: a question that leaves is answered so.
        let mut leaves = |answerer: Option<&Answerer>| {
            n += 1;
            let id = format!("11111111-2222-4333-8444-{n:012}");
            assert!(!asks(&core, dir.path(), answerer, &id, What::Five, &key).unwrap());
            let asked = core.asked_from_the_wrist(&inbox, jiff::Timestamp::now()).unwrap();
            let answer = asked.into_iter().find(|asked| asked.id == id).map(|asked| asked.answer);
            assert!(answer.is_none() || answer == Some(Some("La synchronisation est arrêtée.".into())), "{answer:?}");
            answer.is_some()
        };
        let (claude, codex, unnamed) = (ai("Claude Code", "Anthropic"), ai("Codex", "OpenAI"), DeviceSyncAi::default());
        assert!(!leaves(Some(&read_by(&[claude.clone()]))));
        assert!(!agree(dir.path(), &[]).unwrap(), "there is nothing to take back");
        assert!(agree(dir.path(), &[claude.clone()]).unwrap() && !agree(dir.path(), &[claude.clone()]).unwrap(), "the watch is told once");
        assert!(leaves(Some(&read_by(&[claude.clone()]))));

        // Another AI may read it, or one the computer does not name.
        assert!(!leaves(Some(&read_by(&[claude.clone(), codex.clone()]))) && !leaves(Some(&read_by(&[unnamed.clone()]))));
        assert!(agree(dir.path(), &[claude.clone(), codex.clone(), unnamed.clone()]).unwrap());
        assert!(leaves(Some(&read_by(&[codex, claude.clone()]))) && leaves(Some(&read_by(&[unnamed]))));

        assert!(agree(dir.path(), &[]).unwrap());
        assert!(!leaves(Some(&read_by(&[claude]))), "taken back");
        // What is read stays on the computer, or there is none: the core says so.
        assert!(leaves(Some(&read_by(&[]))) && leaves(None));
    }

    #[test]
    fn an_agreement_that_named_no_ai_is_none() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), AGREED, &true).unwrap();
        let claude = ai("Claude Code", "Anthropic");
        assert!(!has_agreed(dir.path(), Some(&read_by(&[claude.clone()]))));
        assert!(agree(dir.path(), &[claude.clone()]).unwrap() && has_agreed(dir.path(), Some(&read_by(&[claude]))));
    }

    #[test]
    fn the_page_says_the_ais_as_the_core_does() {
        let said: Vec<DeviceSyncAi> = serde_json::from_value(json!([{ "name": "Claude Code", "company": "Anthropic" }, {}])).unwrap();
        assert_eq!(said, [ai("Claude Code", "Anthropic"), DeviceSyncAi::default()]);
    }

    #[test]
    fn a_watch_proposes_the_questions_of_the_page_word_for_word() {
        let pages = include_str!("../../ui/src/lib/i18n/en/mobile.ts");
        for what in [What::Five, What::Open] {
            let line = format!("'{}': '{}',", what.question("fr"), what.question("en"));
            assert!(pages.contains(&line), "{line}");
        }
    }

    #[test]
    fn a_question_is_offered_only_about_a_recording_that_an_ai_may_read() {
        let now = 1_798_203_900;
        let given = Given { answerer: Some(Answerer { near: false, ..read_by(&[]) }), agreed: true, ..given(now) };
        let ask = |given: &Given, s: &LiveState| state(given, Choice::default(), s, "fr", true, now);
        let offered = ask(&given, &recording("listening", 60.0, false));
        assert_eq!(offered["ask"], json!({ "by": "MacBook de Camille", "near": false, "agreed": true }));
        assert_eq!(offered["live"]["key"], "meeting:2026-12-25-1400-hublot");
        let secret = ask(&given, &recording("paused", 60.0, true));
        assert_eq!((&secret["ask"], &secret["live"]["key"]), (&Value::Null, &Value::Null));
        assert_eq!(ask(&given, &LiveState::default())["ask"], Value::Null, "nothing is recorded");
        let nobody = Given { answerer: None, ..given };
        assert_eq!(ask(&nobody, &recording("listening", 60.0, false))["ask"], Value::Null);
    }

    #[test]
    fn what_was_asked_leaves_the_wrist_with_the_meetings() {
        let dir = tempfile::tempdir().unwrap();
        let core = crate::testing::phone();
        let key = hublot(&core);
        asks(&core, dir.path(), None, ID, What::Open, &key).unwrap();
        let asked = |meetings| {
            let choice = Choice { meetings, ..Choice::default() };
            Given::now(&core, dir.path(), choice, &LiveState::default(), jiff::Timestamp::now()).unwrap().asked.len()
        };
        assert_eq!((asked(true), asked(false)), (1, 0));
    }

    #[test]
    fn a_watch_is_told_again_only_when_what_it_shows_changes() {
        let now = 1_798_203_900;
        let first = shown(&recording("listening", 60.2, false), now);
        assert_eq!((&first["live"]["title"], &first["live"]["since"]), (&json!("Point Hublot"), &json!(now - 60)));
        assert!(differs(&json!({}), &first));
        assert!(!differs(&first, &shown(&recording("listening", 90.9, false), now + 30)), "its clock runs");
        assert!(differs(&first, &shown(&recording("listening", 62.0, false), now + 30)), "it does not");
        assert!(differs(&first, &shown(&recording("paused", 90.0, false), now + 30)));
        assert!(differs(&first, &shown(&LiveState::default(), now)));
        assert!(differs(&first, &shown(&recording("listening", 60.2, false), now + 24 * 3600)), "the days go by");
        let secret = shown(&recording("listening", 60.2, true), now);
        assert!(differs(&first, &secret) && !secret.to_string().contains("ublot"), "{secret}");
        assert_eq!(secret["live"]["secret"], true);
    }

    #[test]
    fn what_the_system_keeps_for_a_watch_is_only_what_its_face_shows() {
        let now = 1_798_203_900;
        let meeting = |key: &str, title: &str, start: i64| json!({ "key": key, "start": now + start, "end": now + start + 1800, "title": title, "place": "Salle Pléiade", "call": null });
        let mut state = shown(&recording("listening", 60.2, false), now);
        state["rev"] = json!(7);
        state["actions"] = json!([{ "id": 1, "text": "Prévenir le support", "due": null }]);
        state["meetings"] = json!([
            meeting("a", "Finie", -3600),
            meeting("secret:b", "Réunion confidentielle", 600),
            meeting("c", "Atelier Brindille", 3600)
        ]);
        assert_eq!(
            face(&state, now),
            json!({ "rev": 7, "live": { "paused": false, "recorded": 60, "since": now - 60 },
                "next": { "start": now + 3600, "end": now + 5400, "title": "Atelier Brindille" } })
        );
        // It became confidential: nothing says that there is one.
        let next = face(&state, now)["next"].clone();
        state["live"]["secret"] = json!(true);
        assert_eq!(face(&state, now), json!({ "rev": 7, "live": null, "next": next }));
        state["meetings"] = json!([meeting("secret:b", "Réunion confidentielle", 600)]);
        assert_eq!(face(&state, now), json!({}), "nothing that may be shown");
        // It ended, and nothing else comes.
        let over = shown(&LiveState::default(), now);
        assert_eq!(face(&over, now), json!({}));
        // The user took the meetings off their wrist, even in the middle of one.
        let mut off = shown(&recording("listening", 60.2, false), now);
        off["meetings"] = Value::Null;
        assert_eq!(face(&off, now), json!({}));
    }

    /// A recording of the phone that died: what the wrist shows is worked out as the app starts, before anything sends it.
    #[test]
    fn what_was_worked_out_before_anything_could_send_it_is_sent_all_the_same() {
        let told = json!({ "rev": 2, "live": null });
        let mut sent = Value::Null;
        assert_eq!(to_send(&told, &mut sent), Some(told.clone()));
        assert_eq!(to_send(&told, &mut sent), None);
        let later = json!({ "rev": 3, "live": null });
        assert_eq!(to_send(&later, &mut sent), Some(later.clone()));
    }

    /// A state whose only news is its meetings: `(key, title, seconds from now)`.
    fn planned(meetings: &[(&str, &str, i64)], now: i64) -> Value {
        let meetings: Vec<Value> = meetings
            .iter()
            .map(|(key, title, start)| json!({ "key": key, "start": now + start, "end": now + start + 1800, "title": title }))
            .collect();
        json!({ "rev": 7, "live": null, "meetings": meetings })
    }

    const DAY: i64 = 24 * 3600;

    /// A face asks for nothing while the watch app is closed: on Friday, it is left Monday's meeting.
    #[test]
    fn the_face_of_a_watch_is_left_one_meeting_the_next_of_the_seven_days() {
        let now = 1_798_203_900;
        let state = planned(&[("a", "Point Cygne", 3 * DAY), ("b", "Atelier Brindille", 4 * DAY)], now);
        let next = json!({ "start": now + 3 * DAY, "end": now + 3 * DAY + 1800, "title": "Point Cygne" });
        assert_eq!(face(&state, now), json!({ "rev": 7, "live": null, "next": next }));
    }

    /// The next one becomes confidential, is deleted or moves: what is left says the new next one, and nothing of the old.
    #[test]
    fn what_is_left_with_the_system_follows_the_next_meeting() {
        let now = 1_798_203_900;
        let after = ("b", "Atelier Brindille", 4 * DAY);
        let next = |first: &[(&str, &str, i64)]| face(&planned(&[first, &[after]].concat(), now), now);
        for (first, title, start) in [
            (&[("secret:a", "Réunion confidentielle", 3 * DAY)][..], "Atelier Brindille", 4 * DAY),
            (&[][..], "Atelier Brindille", 4 * DAY),
            (&[("a", "Point Cygne", 3 * DAY + 3600)][..], "Point Cygne", 3 * DAY + 3600),
        ] {
            let left = next(first);
            assert_eq!(left["next"], json!({ "start": now + start, "end": now + start + 1800, "title": title }), "{left}");
            assert!(!left.to_string().contains("confidentielle"), "{left}");
        }
    }

    #[test]
    fn nothing_is_left_with_the_system_for_a_watch_without_meetings_within_seven_days() {
        let now = 1_798_203_900;
        assert_eq!(face(&planned(&[("a", "Point Cygne", 7 * DAY)], now), now), json!({}));
        assert_eq!(face(&planned(&[], now), now), json!({}));
        let mut off = planned(&[("a", "Point Cygne", 3 * DAY)], now);
        off["meetings"] = Value::Null;
        assert_eq!(face(&off, now), json!({}), "the user took the meetings off their wrist");
    }

    #[test]
    fn a_mark_that_comes_late_is_where_it_was_made() {
        let mut course = Course::default();
        assert_eq!(course.at(5_000), None);
        for (at, s) in [
            (10_000, recording("listening", 0.0, false)),
            (11_000, recording("listening", 1.0, false)),
            (70_000, recording("paused", 60.0, false)),
            (100_000, recording("listening", 60.0, false)),
            (110_000, LiveState { aside: true, ..recording("listening", 70.0, false) }),
            (130_000, LiveState::default()),
            (131_000, LiveState::default()),
        ] {
            course.follows(&s, at);
        }
        let at = |t: i64| course.at(t).map(|(_, second, aside)| (second, aside));
        assert_eq!(at(9_000), None);
        assert_eq!(
            [40_000, 80_000, 105_000, 112_000, 200_000].map(at),
            [Some((30.0, false)), Some((60.0, false)), Some((65.0, false)), Some((72.0, true)), Some((90.0, true))]
        );
        assert_eq!(course.0.len(), 5);
    }

    #[test]
    fn the_user_has_everything_on_the_wrist_until_they_say_otherwise() {
        let choice: Choice = serde_json::from_str(r#"{"mic":false}"#).unwrap();
        assert_eq!(choice, Choice { mic: false, ..Choice::default() });
        let all = Choice::default();
        assert!(all.mic && all.meetings && all.actions && all.ready && all.answers);
    }
}
