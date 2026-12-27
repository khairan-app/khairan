//! What a recording shows outside the app: the island and the lock screen of an iPhone, the ongoing notification of
//! Android, the notifications a wrist gets. Decided here, for all of them: the native side only draws what it is given,
//! and the core gives no name that is confidential (`khairan_core::outside`).

use khairan_core::context::{RecordedHere, TextState};
use khairan_core::core::Core;
use khairan_core::events::LiveState;
use khairan_core::i18n::tr;
use khairan_core::model::Meeting;
use khairan_core::outside::meeting_title as title;
use khairan_phone::{Ended, Notice, Opened, Outside, Stage};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;

/// The bars of the sound, four a second in what the core says: one kept a second.
const BARS: usize = 44;
/// How often the bars go out, and the time with them. Android draws no bar, and the clock of its notification runs by itself: it only
/// draws that one again when it says something else.
const PACE: Option<Duration> = if cfg!(target_os = "android") { None } else { Some(Duration::from_secs(5)) };
/// The clock of the system runs by itself: it is set again when it is that far from the time recorded.
const DRIFT: f64 = 1.5;
/// Seconds without a recording before the user is told again. iOS freezes an app that no longer hears anything, and does not promise
/// to wake it when a call ends: this notification is left with the system beforehand. Android leaves the app running, which tells
/// the end itself.
const STILL: Option<u32> = if cfg!(target_os = "android") { None } else { Some(5 * 60) };
/// Longest wait for the core of an app that a touch has started.
const STARTS: Duration = Duration::from_secs(10);
/// The microphone was refused to « Reprendre », touched outside the app, if it is lost that soon.
const REFUSED: Duration = Duration::from_secs(10);

/// What the native side is asked to do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Order {
    Show(Outside),
    Hide,
    /// Told once, on the phone and on any wrist.
    Tell(Notice),
    /// What was told of it is no longer true.
    TakeBack {
        meeting: String,
    },
}

/// What the follower needs to know of a meeting.
pub(crate) trait Knows {
    fn meeting(&self, id: &str) -> Option<Meeting>;
    fn recorded_here(&self, id: &str) -> Option<RecordedHere>;
}

/// What carries the orders out.
#[async_trait::async_trait]
pub(crate) trait Carries: Send + Sync + 'static {
    async fn carry(&self, order: &Order);
    /// Tells the other devices what is new, before what keeps the app running goes. Takes seconds.
    async fn last_words(&self);
}

/// Carries the orders out, one after the other and at once: on Android, a recording whose [`Order::Show`] waits has no service,
/// and a locked phone then silences its microphone. Only [`Order::Hide`] waits, for the last words, and something shown
/// meanwhile stays.
pub(crate) async fn carry_out(carries: Arc<impl Carries>, mut orders: UnboundedReceiver<Order>) {
    // The last words being told, before something is hidden.
    let mut telling: Option<tokio::task::JoinHandle<()>> = None;
    loop {
        let order = match &mut telling {
            None => orders.recv().await,
            Some(told) => tokio::select! {
                biased;
                order = orders.recv() => order,
                _ = told => {
                    telling = None;
                    carries.carry(&Order::Hide).await;
                    continue;
                }
            },
        };
        match order {
            None => return,
            Some(Order::Hide) => {
                let carries = carries.clone();
                telling = Some(tokio::spawn(async move { carries.last_words().await }));
            }
            Some(order) => {
                if matches!(order, Order::Show(_)) {
                    // They are told to their end all the same.
                    telling = None;
                }
                carries.carry(&order).await;
            }
        }
    }
}

/// How it stands with what took the microphone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// It has it, or nothing says that it gave it back.
    Taken,
    /// It gave it back. Nothing is recorded for all that.
    Over,
    /// The system gives it to no app that is not on the screen.
    Refused,
}

#[derive(Debug)]
struct Pace(Option<Duration>);

impl Default for Pace {
    fn default() -> Self {
        Pace(PACE)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Follower {
    pace: Pace,
    /// What is shown, and since when.
    shown: Option<(Outside, Instant)>,
    /// The meeting being recorded, or the one whose text is being written.
    meeting: Option<String>,
    /// Something else than the user stopped the recording, which waits for them.
    cut: Option<Cut>,
    /// When « Reprendre » was last touched outside the app.
    asked: Option<Instant>,
    /// It was being recorded, and nothing was said of its end yet.
    recorded: bool,
    bars: VecDeque<u8>,
    heard: u32,
}

impl Follower {
    /// The core said how the recording stands.
    pub(crate) fn live(&mut self, s: &LiveState, knows: &impl Knows, lang: &str, now: Instant) -> Vec<Order> {
        let mut told = vec![];
        let next = match (&s.meeting, s.state.as_str()) {
            (Some(m), "listening" | "paused" | "processing") => {
                if self.meeting.as_deref() != Some(&m.id) {
                    self.bars.clear();
                    self.meeting = Some(m.id.clone());
                }
                // Maybe the rest of a meeting: what the phone still says of its pause or its end, told by an app that was ended since, is
                // over.
                if !std::mem::replace(&mut self.recorded, true) && s.interrupted.is_none() {
                    told.push(Order::TakeBack { meeting: m.id.clone() });
                }
                self.hears(s);
                told.extend(self.interruption(s, m, lang, now));
                Some(self.recording(s, m, lang))
            }
            _ => {
                if self.cut.take().is_some() {
                    told.extend(self.meeting.clone().map(|meeting| Order::TakeBack { meeting }));
                }
                self.writing(s, knows, lang)
            }
        };
        // The card first: a phone may take its time over a notification.
        self.becomes(next, now).into_iter().chain(told).collect()
    }

    /// A meeting changed: the text of the last one may be written, or never be.
    pub(crate) fn meetings(&mut self, s: &LiveState, knows: &impl Knows, lang: &str, now: Instant) -> Vec<Order> {
        if s.meeting.is_some() {
            return vec![];
        }
        let Some(id) = self.meeting.clone() else { return vec![] };
        let here = knows.recorded_here(&id);
        // It has just ended: what is left to do is not known yet.
        if here.is_none() && self.recorded && knows.meeting(&id).is_some_and(|m| m.status != "done") {
            return vec![];
        }
        let goes_on = match here.as_ref().map(|h| h.text) {
            Some(TextState::Writing) => true,
            // What writes it is not there yet.
            Some(TextState::Waiting) => s.sidecar == "running",
            Some(TextState::Failed | TextState::Written) | None => false,
        };
        let mut orders = vec![];
        if std::mem::take(&mut self.recorded) && here.is_some_and(|h| h.no_space) {
            let title = tr(lang, "Enregistrement arrêté", "Recording stopped");
            orders.push(Order::Tell(Notice {
                locked: title.clone(),
                title,
                body: tr(
                    lang,
                    "Il n’y a plus de place sur le téléphone. Ce qui précède est gardé.",
                    "There is no space left on the phone. What came before is kept.",
                ),
                meeting: id,
                ..Notice::default()
            }));
        }
        let next = if goes_on { self.writing(s, knows, lang) } else { None };
        if next.is_none() {
            self.meeting = None;
        }
        orders.extend(self.becomes(next, now));
        orders
    }

    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to 100")]
    fn hears(&mut self, s: &LiveState) {
        self.heard = self.heard.wrapping_add(1);
        if s.state != "listening" || !self.heard.is_multiple_of(4) {
            return;
        }
        self.bars.push_back(((s.levels.me + 60.0) / 48.0 * 100.0).clamp(4.0, 100.0) as u8);
        while self.bars.len() > BARS {
            self.bars.pop_front();
        }
    }

    /// Something else took the microphone: the phone and the wrist are told, once.
    fn interruption(&mut self, s: &LiveState, m: &Meeting, lang: &str, now: Instant) -> Vec<Order> {
        let Some(by) = &s.interrupted else {
            return self.cut.take().map(|_| Order::TakeBack { meeting: m.id.clone() }).into_iter().collect();
        };
        if self.cut.is_some() {
            return vec![];
        }
        let asked = self.asked.take().is_some_and(|at| now.duration_since(at) < REFUSED);
        let refused = asked && by.reason != "call";
        self.cut = Some(if refused { Cut::Refused } else { Cut::Taken });
        let (title, body) = match by.reason.as_str() {
            _ if refused => (
                tr(lang, "L’enregistrement n’a pas repris", "Recording did not resume"),
                tr(lang, "Ouvrez Khairan pour reprendre.", "Open Khairan to resume."),
            ),
            reason => (
                tr(lang, "Enregistrement en pause", "Recording paused"),
                match reason {
                    "call" => {
                        tr(lang, "Un appel a pris le micro. Reprenez sur le téléphone.", "A call took the microphone. Resume on the phone.")
                    }
                    "microphone" => {
                        tr(lang, "Le micro s’est arrêté. Reprenez sur le téléphone.", "The microphone stopped. Resume on the phone.")
                    }
                    _ => tr(
                        lang,
                        "Une autre app a pris le micro. Reprenez sur le téléphone.",
                        "Another app took the microphone. Resume on the phone.",
                    ),
                },
            ),
        };
        let told = Notice { locked: title.clone(), title, body, meeting: m.id.clone(), sound: refused, ..Notice::default() };
        let paused = tr(lang, "Enregistrement toujours en pause", "Recording still paused");
        let still = STILL.map(|after| Notice {
            locked: paused.clone(),
            title: paused,
            body: tr(
                lang,
                "Rien n’est enregistré depuis {n} minutes. Reprenez sur le téléphone.",
                "Nothing has been recorded for {n} minutes. Resume on the phone.",
            )
            .replace("{n}", &(after / 60).to_string()),
            meeting: m.id.clone(),
            sound: true,
            after,
            ..Notice::default()
        });
        [Some(told), still].into_iter().flatten().map(Order::Tell).collect()
    }

    /// « Reprendre » was touched outside the app.
    pub(crate) fn resumes(&mut self, now: Instant) {
        self.asked = Some(now);
    }

    /// What had taken the microphone gave it back, says the system. The user, who may have put the phone away, is told: nothing
    /// opens it again but them.
    pub(crate) fn free(&mut self, s: &LiveState, lang: &str, now: Instant) -> Vec<Order> {
        let (Some(m), Some(by), Some(Cut::Taken)) = (&s.meeting, &s.interrupted, self.cut) else { return vec![] };
        self.cut = Some(Cut::Over);
        let title = over(&by.reason, lang);
        let told = Order::Tell(Notice {
            locked: title.clone(),
            title,
            body: tr(lang, "Reprendre l’enregistrement ?", "Resume recording?"),
            meeting: m.id.clone(),
            sound: true,
            ..Notice::default()
        });
        let shown = self.recording(s, m, lang);
        self.becomes(Some(shown), now).into_iter().chain([told]).collect()
    }

    fn recording(&self, s: &LiveState, m: &Meeting, lang: &str) -> Outside {
        let kept = || tr(lang, "En pause, tout est gardé", "Paused, everything is kept");
        let (stage, title, line) = match (s.state.as_str(), &s.interrupted) {
            ("paused", None) => (Stage::Paused, title(m, lang), tr(lang, "En pause", "Paused")),
            ("paused", Some(cut)) => {
                // It may be over without a word of the system: what is said of it stays true.
                let what = match (self.cut, cut.reason.as_str()) {
                    (Some(Cut::Refused), _) => tr(lang, "Ouvrez Khairan pour reprendre", "Open Khairan to resume"),
                    (Some(Cut::Over), reason) => over(reason, lang),
                    (_, "call") => tr(lang, "Un appel a pris le micro", "A call took the microphone"),
                    (_, "microphone") => tr(lang, "Le micro s’est arrêté", "The microphone stopped"),
                    _ => tr(lang, "Une autre app a pris le micro", "Another app took the microphone"),
                };
                (Stage::Paused, what, kept())
            }
            ("processing", _) => (Stage::Closing, title(m, lang), tr(lang, "Fin de l’enregistrement…", "Ending the recording…")),
            _ => {
                let line = match s.space_left_s {
                    #[expect(clippy::cast_possible_truncation, reason = "minutes")]
                    Some(left) => {
                        tr(lang, "Place pour {n} min", "Space for {n} min").replace("{n}", &((left / 60.0) as i64).max(1).to_string())
                    }
                    None => tr(lang, "Enregistrement", "Recording"),
                };
                (Stage::Recording, title(m, lang), line)
            }
        };
        let ended = (stage != Stage::Closing).then(|| Box::new(ended(m, lang)));
        let locked = match stage {
            // What took the microphone is the title already.
            Stage::Paused if s.interrupted.is_some() => title.clone(),
            Stage::Paused => tr(lang, "Enregistrement en pause", "Recording paused"),
            Stage::Recording => tr(lang, "Enregistrement en cours", "Recording in progress"),
            Stage::Closing | Stage::Writing => line.clone(),
        };
        Outside {
            locked,
            recorded: s.recorded_s.unwrap_or(0.0),
            bars: self.bars.iter().copied().collect(),
            ended,
            ..words(stage, title, line, lang)
        }
    }

    /// The text of a meeting that is over.
    fn writing(&mut self, s: &LiveState, knows: &impl Knows, lang: &str) -> Option<Outside> {
        if let Some(w) = &s.writing {
            self.meeting = Some(w.meeting_id.clone());
        }
        let id = self.meeting.as_deref()?;
        let over = || knows.recorded_here(id).is_some_and(|h| matches!(h.text, TextState::Written | TextState::Failed));
        if s.writing.is_none() && over() {
            self.meeting = None;
            return None;
        }
        let m = knows.meeting(id)?;
        let line = if s.writing.as_ref().is_some_and(|w| w.speakers) {
            tr(lang, "Qui parle, et quand", "Who speaks, and when")
        } else {
            tr(lang, "Transcription en cours", "Writing the text")
        };
        let share = s.writing.as_ref().map(|w| if w.speakers || w.total_s <= 0.0 { 1.0 } else { (w.done_s / w.total_s).clamp(0.0, 1.0) });
        let left = s.writing.as_ref().map_or(0.0, |w| if w.speakers { 0.0 } else { (w.total_s - w.done_s).max(0.0) });
        Some(Outside { share, left, locked: line.clone(), ..words(Stage::Writing, title(&m, lang), line, lang) })
    }

    fn becomes(&mut self, next: Option<Outside>, now: Instant) -> Option<Order> {
        let Some(next) = next else { return self.shown.take().map(|_| Order::Hide) };
        if let Some((shown, since)) = &self.shown {
            let same = Outside { recorded: shown.recorded, bars: shown.bars.clone(), left: shown.left, ..next.clone() } == *shown;
            let runs = if shown.stage == Stage::Recording { now.duration_since(*since).as_secs_f64() } else { 0.0 };
            let on_time = (next.recorded - shown.recorded - runs).abs() < DRIFT;
            let fresh = next.stage != Stage::Recording || self.pace.0.is_none_or(|pace| now.duration_since(*since) < pace);
            if same && on_time && fresh {
                return None;
            }
        }
        self.shown = Some((next.clone(), now));
        Some(Order::Show(next))
    }
}

/// Whoever touched « Reprendre » believes that it records.
#[cfg_attr(not(mobile), expect(dead_code, reason = "only a phone uses it"))]
fn not_resumed(lang: &str) -> Order {
    let title = tr(lang, "L’enregistrement n’a pas repris", "Recording did not resume");
    Order::Tell(Notice {
        locked: title.clone(),
        title,
        body: tr(lang, "Ouvrez Khairan pour voir où en est la réunion.", "Open Khairan to see where the meeting stands."),
        sound: true,
        ..Notice::default()
    })
}

fn over(reason: &str, lang: &str) -> String {
    if reason == "call" {
        tr(lang, "L’appel est terminé", "The call is over")
    } else {
        tr(lang, "Le micro est libre", "The microphone is free")
    }
}

fn words(stage: Stage, title: String, line: String, lang: &str) -> Outside {
    Outside {
        stage,
        locked: String::new(),
        title,
        line,
        recorded: 0.0,
        share: None,
        left: 0.0,
        bars: vec![],
        mark: tr(lang, "Marquer", "Mark"),
        pause: tr(lang, "Pause", "Pause"),
        resume: tr(lang, "Reprendre", "Resume"),
        stop: tr(lang, "Arrêter", "Stop"),
        gone: tr(lang, "Ouvrez Khairan pour voir où en est la réunion", "Open Khairan to see where the meeting stands"),
        ended: None,
    }
}

/// The page of the meeting offers to resume it: nothing does by itself.
fn ended(m: &Meeting, lang: &str) -> Ended {
    Ended {
        title: tr(lang, "Enregistrement arrêté à {time}", "Recording stopped at {time}"),
        body: tr(
            lang,
            "Khairan s’est arrêté, ce qui précède est gardé. Reprenez sur le téléphone.",
            "Khairan stopped, what came before is kept. Resume on the phone.",
        ),
        meeting: m.id.clone(),
    }
}

/// « Reprendre », touched outside the app: what is paused goes on. The system may have ended the app during the pause, and this touch
/// started it again: the core then goes on with the meeting it finds there, as soon as it has started.
async fn resumes(core: &Core) -> anyhow::Result<()> {
    if core.live_state().meeting.is_some() {
        return core.pause_meeting(false);
    }
    let started = async {
        while !core.live_session_started() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(STARTS, started).await?;
    let done = core.resume_left_meeting().await;
    // Touched twice: the first touch did it.
    if core.live_state().meeting.is_some() { Ok(()) } else { done.map(|_| ()) }
}

/// Asks the page to record, as its own button does.
#[cfg(any(mobile, test))]
const START: &str = "start";

/// What was touched outside the page: a notification, a widget. Never a recording: any app of an Android phone can send
/// what a touch sends, and only the user starts one, here or on their watch.
#[cfg(any(mobile, test))]
fn touched(what: Opened) -> Option<Opened> {
    if what.open == START {
        tracing::warn!("a recording was asked for from outside the app: refused");
        return None;
    }
    Some(what)
}

/// The scheme of the addresses the widgets of an iPhone open, `khairan://open?open=note&id=12`. The app declares it nowhere: only
/// its own widgets can use it.
#[cfg(any(target_os = "ios", test))]
const SCHEME: &str = "khairan";

#[cfg(any(target_os = "ios", test))]
pub(crate) fn opened_by(url: &tauri::Url) -> Option<Opened> {
    let of = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    (url.scheme() == SCHEME).then(|| of("open")).flatten().map(|open| Opened { open, id: of("id") })
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{Carries, Follower, Knows, Opened, Order, carry_out, not_resumed};
    use khairan_core::context::RecordedHere;
    use khairan_core::core::Core;
    use khairan_core::events::CoreEvent;
    use khairan_core::model::Meeting;
    use khairan_phone::PhoneExt;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Instant;
    use tauri::{AppHandle, Emitter, Manager};
    use tokio::sync::broadcast::error::RecvError;
    use tokio::sync::mpsc::UnboundedSender;

    struct Of<'a>(&'a Core);

    impl Knows for Of<'_> {
        fn meeting(&self, id: &str) -> Option<Meeting> {
            self.0.db().get_meeting(id).ok().flatten()
        }

        fn recorded_here(&self, id: &str) -> Option<RecordedHere> {
            self.0.meeting_context(id).ok()?.recorded_here
        }
    }

    /// Sent to the page when a notification or a widget is touched. It may not be there yet: [`take_opened`].
    const OPENED: &str = "phone://opened";

    #[derive(Default)]
    pub(crate) struct Touched(Mutex<Option<Opened>>);

    /// The last one touched, once.
    #[tauri::command]
    pub(crate) async fn take_opened(app: AppHandle) -> Option<Opened> {
        app.state::<Touched>().0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// The page shows it, now or as soon as it is there.
    fn opens(app: &AppHandle, what: Opened) {
        if let Some(what) = super::touched(what) {
            tells(app, what);
        }
    }

    /// The user touched « Démarrer » on their watch.
    pub(crate) fn starts(app: &AppHandle, id: Option<String>) {
        tells(app, Opened { open: super::START.into(), id });
    }

    fn tells(app: &AppHandle, what: Opened) {
        *app.state::<Touched>().0.lock().unwrap_or_else(PoisonError::into_inner) = Some(what);
        let _ = app.emit(OPENED, ());
    }

    /// A widget of an iPhone was touched.
    #[cfg(target_os = "ios")]
    pub(crate) fn open_urls(app: &AppHandle, urls: &[tauri::Url]) {
        if let Some(what) = urls.iter().find_map(super::opened_by) {
            opens(app, what);
        }
    }

    async fn watch_opened(app: &AppHandle) {
        let to = app.clone();
        if let Err(e) = app.phone().watch_opened(move |what| opens(&to, what)).await {
            tracing::error!("a notification or a widget touched opens nothing: {e}");
        }
    }

    struct ThisPhone(AppHandle, Core);

    #[async_trait::async_trait]
    impl Carries for ThisPhone {
        async fn carry(&self, order: &Order) {
            let phone = self.0.phone();
            let done = match order {
                Order::Show(outside) => phone.show_outside(outside).await,
                Order::Hide => phone.hide_outside().await,
                Order::Tell(what) => phone.notify(what).await,
                Order::TakeBack { meeting } => phone.take_back(&[meeting]).await,
            };
            if let Err(e) = done {
                tracing::warn!("the phone does not show how the recording stands: {e}");
            }
        }

        async fn last_words(&self) {
            crate::life::tells_from_the_pocket(&self.0, &self.1).await;
        }
    }

    /// What the native side says.
    enum Heard {
        /// A button was touched outside the app.
        Asked(String),
        /// What had taken the microphone gave it back.
        Free,
        /// « Reprendre » resumed nothing.
        NotResumed,
    }

    async fn watch(app: &AppHandle, hears: &UnboundedSender<Heard>) {
        let (asked, free) = (hears.clone(), hears.clone());
        // Before the buttons: one of them may have started the app, and the microphone be lost again at once.
        if let Err(e) = app.phone().watch_free(move || drop(free.send(Heard::Free))).await {
            tracing::error!("the end of a call is not told: {e}");
        }
        if let Err(e) = app.phone().watch_asked(move |what| drop(asked.send(Heard::Asked(what)))).await {
            tracing::error!("the buttons outside the app do nothing: {e}");
        }
        watch_opened(app).await;
    }

    pub(crate) fn follow(app: &AppHandle, core: &Core) {
        let (tell, orders) = tokio::sync::mpsc::unbounded_channel();
        tauri::async_runtime::spawn(carry_out(Arc::new(ThisPhone(app.clone(), core.clone())), orders));
        let (app, core, mut events) = (app.clone(), core.clone(), core.subscribe());
        tauri::async_runtime::spawn(async move {
            let (hears, mut heard) = tokio::sync::mpsc::unbounded_channel();
            watch(&app, &hears).await;
            let mut follower = Follower::default();
            loop {
                let orders = tokio::select! {
                    Some(said) = heard.recv() => match said {
                        Heard::Asked(what) => {
                            if what == "resume" {
                                follower.resumes(Instant::now());
                            }
                            does(&core, what, hears.clone());
                            continue;
                        }
                        Heard::Free => follower.free(&core.live_state(), core.settings().lang(), Instant::now()),
                        Heard::NotResumed => vec![not_resumed(core.settings().lang()), Order::Hide],
                    },
                    event = events.recv() => match event {
                        Ok(CoreEvent::Live(s)) => follower.live(&s, &Of(&core), core.settings().lang(), Instant::now()),
                        // Its title, its project, whether it is confidential, how its text stands.
                        Ok(CoreEvent::MeetingsChanged) => {
                            let s = core.live_state();
                            let mut orders = follower.live(&s, &Of(&core), core.settings().lang(), Instant::now());
                            orders.extend(follower.meetings(&s, &Of(&core), core.settings().lang(), Instant::now()));
                            orders
                        }
                        Ok(_) | Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => break,
                    },
                };
                for order in orders {
                    let _ = tell.send(order);
                }
            }
        });
    }

    /// The buttons shown outside the app do what those of its page do.
    fn does(core: &Core, what: String, hears: UnboundedSender<Heard>) {
        let core = core.clone();
        tauri::async_runtime::spawn(async move {
            let done = match what.as_str() {
                "mark" => core.mark_moment(None).map(|_| ()),
                "pause" => core.pause_meeting(true),
                "resume" => super::resumes(&core).await,
                "stop" => core.stop_meeting().await,
                _ => Ok(()),
            };
            if let Err(e) = done {
                tracing::warn!("« {what} » asked outside the app was not done: {e:#}");
                if what == "resume" {
                    let _ = hears.send(Heard::NotResumed);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::events::{Interruption, Levels, Writing};

    struct Played {
        meeting: Meeting,
        here: Option<RecordedHere>,
    }

    impl Knows for Played {
        fn meeting(&self, id: &str) -> Option<Meeting> {
            Some(self.meeting.clone()).filter(|m| m.id == id)
        }

        fn recorded_here(&self, _: &str) -> Option<RecordedHere> {
            self.here.clone()
        }
    }

    fn played(confidential: bool) -> Played {
        let core = crate::testing::phone();
        let mut meeting = core.plan_meeting("Atelier Brindille", "2026-11-26T14:30:00+01:00", None).unwrap();
        meeting.confidential = confidential;
        Played { meeting, here: None }
    }

    fn live(p: &Played, state: &str, recorded: f64) -> LiveState {
        LiveState {
            state: state.into(),
            meeting: Some(p.meeting.clone()),
            recorded_s: Some(recorded),
            levels: Levels { me: -20.0, them: -90.0 },
            sidecar: "running".into(),
            ..LiveState::default()
        }
    }

    fn shown(orders: &[Order]) -> &Outside {
        match orders {
            [Order::Show(o)] | [Order::Show(o), Order::TakeBack { .. }] => o,
            _ => panic!("{orders:?}"),
        }
    }

    #[derive(Default)]
    struct Carried(std::sync::Mutex<Vec<String>>);

    #[async_trait::async_trait]
    impl Carries for Carried {
        async fn carry(&self, order: &Order) {
            self.0.lock().unwrap().push(match order {
                Order::Show(o) => o.title.clone(),
                other => format!("{other:?}"),
            });
        }

        async fn last_words(&self) {
            tokio::time::sleep(Duration::from_secs(20)).await;
            self.0.lock().unwrap().push("told".into());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_recording_started_while_the_last_words_go_out_is_shown_at_once_and_stays() {
        let carried = Arc::new(Carried::default());
        let (tell, orders) = tokio::sync::mpsc::unbounded_channel();
        let ends = tokio::spawn(carry_out(carried.clone(), orders));
        let show = |title: &str| tell.send(Order::Show(words(Stage::Recording, title.into(), String::new(), "fr"))).unwrap();
        let did = || std::mem::take(&mut *carried.0.lock().unwrap());
        show("the first");
        tell.send(Order::Hide).unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        show("the second");
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(did(), ["the first", "the second"], "it does not wait");
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert_eq!(did(), ["told"], "and stays");
        tell.send(Order::Hide).unwrap();
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert_eq!(did(), ["told", "Hide"], "hidden once all is told");
        drop(tell);
        ends.await.unwrap();
    }

    /// Any app of an Android phone can send what a touch sends.
    #[test]
    fn nothing_from_outside_the_app_starts_a_recording() {
        let asked = |open: &str| touched(Opened { open: open.into(), id: Some("event:a".into()) });
        assert_eq!(asked("start"), None);
        assert_eq!(asked("before"), Some(Opened { open: "before".into(), id: Some("event:a".into()) }));
    }

    #[test]
    fn a_widget_says_what_it_opens_and_no_other_address_does() {
        let of = |url: &str| opened_by(&url.parse().unwrap());
        assert_eq!(
            of("khairan://open?open=before&id=event:a%26b%20c"),
            Some(Opened { open: "before".into(), id: Some("event:a&b c".into()) })
        );
        assert_eq!(of("khairan://open?open=notes"), Some(Opened { open: "notes".into(), id: None }));
        assert_eq!((of("khairan://open"), of("https://example.org/?open=notes")), (None, None));
    }

    #[test]
    fn the_clock_runs_by_itself_and_is_set_again_when_it_is_wrong() {
        let (p, mut f, t) = (played(false), Follower::default(), Instant::now());
        let first = f.live(&live(&p, "listening", 0.0), &p, "fr", t);
        assert_eq!((shown(&first).title.as_str(), shown(&first).line.as_str()), ("Atelier Brindille", "Enregistrement"));
        let at = |s: u64| t + Duration::from_secs(s);
        assert_eq!(f.live(&live(&p, "listening", 2.0), &p, "fr", at(2)), [], "nothing to say");
        let slow = f.live(&live(&p, "listening", 2.2), &p, "fr", at(4));
        assert_eq!(shown(&slow).recorded, 2.2);
        let bars = f.live(&live(&p, "listening", 8.2), &p, "fr", at(10));
        assert_eq!(shown(&bars).bars, [83]);
        let paused = f.live(&live(&p, "paused", 8.5), &p, "fr", at(11));
        assert_eq!((shown(&paused).stage, shown(&paused).line.as_str()), (Stage::Paused, "En pause"));
        assert_eq!(f.live(&live(&p, "paused", 8.5), &p, "fr", at(4_000)), [], "a pause changes nothing");
    }

    /// Drawing it is work for the phone, with its screen off too.
    #[test]
    fn the_notification_of_android_is_drawn_again_only_to_say_something_else() {
        let (p, mut f, t) = (played(false), Follower { pace: Pace(None), ..Follower::default() }, Instant::now());
        f.live(&live(&p, "listening", 0.0), &p, "fr", t);
        for quarter in 1..=4 * 3_600 {
            let (s, now) = (f64::from(quarter) / 4.0, t + Duration::from_millis(250) * quarter);
            assert_eq!(f.live(&live(&p, "listening", s), &p, "fr", now), [], "after {s} s");
        }
        let hour = t + Duration::from_secs(3_600);
        let full = LiveState { space_left_s: Some(600.0), ..live(&p, "listening", 3_600.0) };
        assert_eq!(shown(&f.live(&full, &p, "fr", hour)).line, "Place pour 10 min");
        assert_eq!(shown(&f.live(&live(&p, "listening", 3_598.0), &p, "fr", hour)).recorded, 3_598.0, "its clock was wrong");
    }

    /// Something took the microphone.
    fn cut(p: &Played, reason: &str) -> LiveState {
        LiveState { interrupted: Some(Interruption { reason: reason.into(), at_s: 1.0 }), ..live(p, "paused", 1.0) }
    }

    fn notice(p: &Played, title: &str, body: &str) -> Notice {
        Notice { title: title.into(), locked: title.into(), body: body.into(), meeting: p.meeting.id.clone(), ..Notice::default() }
    }

    /// The system may say nothing of its end, nor leave the app running until then.
    #[test]
    fn a_call_is_told_once_and_what_is_said_stays_true_after_it() {
        let (p, mut f, t) = (played(false), Follower::default(), Instant::now());
        f.live(&live(&p, "listening", 0.0), &p, "fr", t);
        let orders = f.live(&cut(&p, "call"), &p, "fr", t);
        let [Order::Show(o), Order::Tell(now), Order::Tell(later)] = orders.as_slice() else { panic!("{orders:?}") };
        assert_eq!(*now, notice(&p, "Enregistrement en pause", "Un appel a pris le micro. Reprenez sur le téléphone."), "without a sound");
        let still = notice(&p, "Enregistrement toujours en pause", "Rien n’est enregistré depuis 5 minutes. Reprenez sur le téléphone.");
        assert_eq!(*later, Notice { sound: true, after: 300, ..still });
        assert_eq!((o.title.as_str(), o.line.as_str()), ("Un appel a pris le micro", "En pause, tout est gardé"));
        assert_eq!(f.live(&cut(&p, "call"), &p, "fr", t), []);
        let back = f.live(&live(&p, "listening", 1.0), &p, "fr", t);
        let gone = Order::TakeBack { meeting: p.meeting.id.clone() };
        assert_eq!(shown(&back[..1]).line, "Enregistrement");
        assert_eq!(&back[1..], std::slice::from_ref(&gone), "no longer true");
        f.live(&cut(&p, "call"), &p, "fr", t);
        let over = LiveState { meeting: None, state: "idle".into(), interrupted: None, ..live(&p, "idle", 0.0) };
        assert!(f.live(&over, &p, "fr", t).contains(&gone), "stopped without being resumed");
    }

    #[test]
    fn the_end_of_a_call_is_told_once_with_a_sound_and_resumes_nothing() {
        for (reason, title) in [("call", "L’appel est terminé"), ("app", "Le micro est libre")] {
            let (p, mut f, t) = (played(false), Follower::default(), Instant::now());
            f.live(&live(&p, "listening", 0.0), &p, "fr", t);
            assert_eq!(f.free(&live(&p, "listening", 0.0), "fr", t), [], "nothing was taken");
            let cut = cut(&p, reason);
            f.live(&cut, &p, "fr", t);
            let over = f.free(&cut, "fr", t);
            let card = shown(&over[..1]);
            assert_eq!(over[1..], [Order::Tell(Notice { sound: true, ..notice(&p, title, "Reprendre l’enregistrement ?") })]);
            assert_eq!((card.stage, card.title.as_str(), card.line.as_str()), (Stage::Paused, title, "En pause, tout est gardé"));
            assert_eq!(f.free(&cut, "fr", t), [], "once");
            assert_eq!(f.live(&cut, &p, "fr", t), [], "and it waits for the user");
            let back = f.live(&live(&p, "listening", 1.0), &p, "fr", t);
            assert_eq!(back[1..], [Order::TakeBack { meeting: p.meeting.id.clone() }]);
        }
    }

    /// Said by an app that the system ended since, or of the end of the recording.
    #[test]
    fn a_meeting_that_goes_on_takes_back_what_was_said_of_its_pause_or_its_end() {
        let (p, mut f, t) = (played(false), Follower::default(), Instant::now());
        for _ in 0..2 {
            // The recorder has not said yet how much there is.
            let orders = f.live(&LiveState { recorded_s: None, ..live(&p, "listening", 0.0) }, &p, "fr", t);
            let [Order::Show(_), Order::TakeBack { meeting }] = orders.as_slice() else { panic!("{orders:?}") };
            assert_eq!(*meeting, p.meeting.id);
            let orders = f.live(&live(&p, "listening", 29.2), &p, "fr", t);
            assert!(matches!(orders.as_slice(), [Order::Show(o)] if o.recorded > 29.0), "once: {orders:?}");
            let over = Played { meeting: Meeting { status: "done".into(), ..p.meeting.clone() }, here: None };
            f.live(&LiveState::default(), &over, "fr", t);
            f.meetings(&LiveState::default(), &over, "fr", t);
        }
    }

    /// iOS may refuse the microphone to an app that is not on the screen.
    #[test]
    fn a_microphone_refused_to_a_touch_outside_the_app_says_to_open_it() {
        let refused = |reason: &str, seconds: u64| {
            let (p, mut f, t) = (played(false), Follower::default(), Instant::now());
            f.live(&cut(&p, "call"), &p, "fr", t);
            f.resumes(t);
            f.live(&live(&p, "listening", 1.0), &p, "fr", t);
            let orders = f.live(&cut(&p, reason), &p, "fr", t + Duration::from_secs(seconds));
            let [Order::Show(card), Order::Tell(told), Order::Tell(_)] = orders.as_slice() else { panic!("{orders:?}") };
            (told.title.clone(), told.body.clone(), told.sound, card.title.clone())
        };
        let open = (
            "L’enregistrement n’a pas repris".into(),
            "Ouvrez Khairan pour reprendre.".into(),
            true,
            "Ouvrez Khairan pour reprendre".into(),
        );
        assert_eq!(refused("app", 1), open);
        assert_eq!(refused("microphone", 1), open);
        assert_eq!(refused("call", 1).3, "Un appel a pris le micro", "the user is on the phone");
        assert_eq!(refused("app", 60).3, "Une autre app a pris le micro", "it had resumed");
    }

    /// The system ends the app during a pause, and « Reprendre » on the locked phone starts it again: the touch is heard before the
    /// core has found the meeting left there.
    #[tokio::test]
    async fn resuming_from_a_locked_phone_goes_on_with_the_meeting_of_an_app_that_was_ended() {
        let mut left = played(false).meeting;
        left.status = "live".into();
        let ends = Arc::new(std::sync::Mutex::new(vec![]));
        let kept = ends.clone();
        let recorder = khairan_core::live::InAppRecorder::new(move || {
            let (commands, asked) = tokio::sync::mpsc::unbounded_channel();
            let (says, events) = tokio::sync::mpsc::unbounded_channel();
            kept.lock().unwrap().push((asked, says));
            (commands, events)
        });
        let db = || {
            let db = khairan_core::db::Db::open_in_memory().unwrap();
            db.insert_meeting(&left).unwrap();
            db
        };
        let options = khairan_core::core::CoreOptions {
            device: khairan_core::core::DeviceKind::Phone,
            recorder: Some(recorder),
            ..Default::default()
        };
        let core = crate::testing::core_on(db, options);
        let state = || (core.live_state().meeting.map(|m| m.id), core.live_state().state);
        let touched = tokio::spawn({
            let core = core.clone();
            async move { resumes(&core).await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        core.start_background();
        touched.await.unwrap().unwrap();
        assert_eq!(state(), (Some(left.id.clone()), "listening".into()));
        resumes(&core).await.expect("touched twice");
        assert_eq!(state(), (Some(left.id.clone()), "listening".into()));
        assert!(core.shutdown_and_wait(Duration::from_secs(20)).await);
    }

    /// Nothing of the app is left to say it then.
    #[test]
    fn a_recording_carries_what_is_told_if_the_app_is_ended() {
        let (p, mut f, t) = (played(false), Follower::default(), Instant::now());
        let recording = f.live(&live(&p, "listening", 0.0), &p, "fr", t);
        let ended = shown(&recording).ended.clone().unwrap();
        assert_eq!(ended.title, "Enregistrement arrêté à {time}");
        assert_eq!(ended.body, "Khairan s’est arrêté, ce qui précède est gardé. Reprenez sur le téléphone.");
        assert_eq!(ended.meeting, p.meeting.id);
        assert_eq!(shown(&f.live(&live(&p, "paused", 1.0), &p, "fr", t)).ended, Some(ended), "paused, it ends too");
        assert_eq!(shown(&f.live(&live(&p, "processing", 1.0), &p, "fr", t)).ended, None, "stopped by the user");
        assert_eq!(shown(&f.live(&LiveState::default(), &p, "fr", t)).ended, None, "the text goes on when the app opens");
    }

    #[test]
    fn a_locked_screen_reads_what_happens_and_no_title() {
        let (p, mut f, t) = (played(false), Follower::default(), Instant::now());
        let locked = |orders: &[Order]| {
            let Some(Order::Show(o)) = orders.first() else { panic!("{orders:?}") };
            o.locked.clone()
        };
        assert_eq!(locked(&f.live(&live(&p, "listening", 0.0), &p, "fr", t)), "Enregistrement en cours");
        assert_eq!(locked(&f.live(&live(&p, "paused", 1.0), &p, "fr", t)), "Enregistrement en pause");
        assert_eq!(locked(&f.live(&live(&p, "processing", 1.0), &p, "fr", t)), "Fin de l’enregistrement…");
        let writing = Some(Writing { meeting_id: p.meeting.id.clone(), speakers: false, done_s: 1.0, total_s: 4.0 });
        let text = LiveState { writing, sidecar: "running".into(), ..LiveState::default() };
        assert_eq!(locked(&f.live(&text, &p, "en", t)), "Writing the text");
        assert_eq!(locked(&f.live(&live(&p, "listening", 1.0), &p, "en", t)), "Recording in progress");
        // Something else took the microphone: the title already says that, and no name.
        assert_eq!(locked(&f.live(&cut(&p, "call"), &p, "fr", t)), "Un appel a pris le micro");
    }

    /// From the second it is made so, wherever it shows, to the end of its text.
    #[test]
    fn nothing_of_a_confidential_meeting_is_shown() {
        let (mut p, mut f, t) = (played(false), Follower::default(), Instant::now());
        f.live(&live(&p, "listening", 0.0), &p, "fr", t);
        p.meeting.confidential = true;
        let mut all = f.live(&live(&p, "listening", 0.1), &p, "fr", t);
        assert_eq!(shown(&all).title, "Réunion confidentielle", "at once");
        for (state, reason) in [("paused", Some("call")), ("listening", None), ("paused", None), ("processing", None)] {
            let interrupted = reason.map(|r| Interruption { reason: r.into(), at_s: 1.0 });
            all.extend(f.live(&LiveState { interrupted, ..live(&p, state, 1.0) }, &p, "en", t));
        }
        let writing = Some(Writing { meeting_id: p.meeting.id.clone(), speakers: false, done_s: 1.0, total_s: 4.0 });
        all.extend(f.live(&LiveState { writing, sidecar: "running".into(), ..LiveState::default() }, &p, "en", t));
        p.here = Some(RecordedHere { text: TextState::Waiting, error: None, cut_at_s: Some(1.0), no_space: true, no_voices: false });
        all.extend(f.meetings(&LiveState::default(), &p, "en", t));
        assert!(all.len() > 6, "{all:?}");
        assert!(!format!("{all:?}").contains("Brindille"), "{all:?}");
    }

    #[test]
    fn the_text_is_followed_until_it_is_written() {
        let (mut p, mut f, t) = (played(false), Follower::default(), Instant::now());
        f.live(&live(&p, "listening", 60.0), &p, "fr", t);
        assert_eq!(shown(&f.live(&live(&p, "processing", 60.0), &p, "fr", t)).stage, Stage::Closing);
        let idle = LiveState { sidecar: "running".into(), ..LiveState::default() };
        assert_eq!(shown(&f.live(&idle, &p, "fr", t)).share, None);
        p.here = Some(RecordedHere { text: TextState::Waiting, error: None, cut_at_s: None, no_space: false, no_voices: false });
        assert_eq!(f.meetings(&idle, &p, "fr", t), [], "it comes");
        let writing = |done_s, speakers| LiveState {
            writing: Some(Writing { meeting_id: p.meeting.id.clone(), speakers, done_s, total_s: 60.0 }),
            ..idle.clone()
        };
        let half = f.live(&writing(30.0, false), &p, "fr", t);
        assert_eq!((shown(&half).share, shown(&half).left), (Some(0.5), 30.0));
        assert_eq!(shown(&f.live(&writing(60.0, true), &p, "fr", t)).line, "Qui parle, et quand");
        p.here = Some(RecordedHere { text: TextState::Written, error: None, cut_at_s: None, no_space: false, no_voices: false });
        assert_eq!(f.meetings(&idle, &p, "fr", t), [Order::Hide]);
        assert_eq!(f.live(&idle, &p, "fr", t), [], "and nothing more");
        // The core says that the work is over after the meeting says that it is written.
        assert_eq!(shown(&f.live(&writing(60.0, true), &p, "fr", t)).line, "Qui parle, et quand");
        assert_eq!(f.live(&idle, &p, "fr", t), [Order::Hide]);
    }

    #[test]
    fn a_text_that_waits_for_its_model_shows_nothing_and_a_full_phone_is_told() {
        let (mut p, mut f, t) = (played(false), Follower::default(), Instant::now());
        f.live(&live(&p, "processing", 60.0), &p, "fr", t);
        p.here = Some(RecordedHere { text: TextState::Waiting, error: None, cut_at_s: Some(60.0), no_space: true, no_voices: false });
        let orders = f.meetings(&LiveState { sidecar: "starting".into(), ..LiveState::default() }, &p, "fr", t);
        assert!(matches!(orders.as_slice(), [Order::Tell(n), Order::Hide] if n.title == "Enregistrement arrêté"), "{orders:?}");
    }

    /// The `async` form of these answers from another thread than the main one: iOS then ends the app when a
    /// notification is touched.
    #[test]
    fn a_touched_notification_is_answered_from_the_main_thread_of_an_iphone() {
        let swift = include_str!("../plugin/ios/Sources/Notices.swift");
        let forms: Vec<&str> = swift.split("func userNotificationCenter(").skip(1).filter_map(|f| f.split('{').next()).collect();
        assert_eq!(forms.len(), 2);
        assert!(forms.iter().all(|f| f.contains("withCompletionHandler") && !f.contains("async")), "{forms:?}");
    }
}
