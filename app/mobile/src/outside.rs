//! What a recording shows outside the app: the island and the lock screen of an iPhone, the ongoing notification of
//! Android, the notifications a wrist gets. Decided here, for all of them: the native side only draws what it is given,
//! and the core gives no name that is confidential (`khairan_core::outside`).

use khairan_core::context::{RecordedHere, TextState};
use khairan_core::events::LiveState;
use khairan_core::i18n::tr;
use khairan_core::model::Meeting;
use khairan_core::outside::meeting_title as title;
use khairan_phone::{Ended, Opened, Outside, Stage};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;

/// The bars of the sound, four a second in what the core says: one kept a second.
const BARS: usize = 44;
/// How often the bars go out, and the time with them.
const PACE: Duration = Duration::from_secs(5);
/// The clock of the system runs by itself: it is set again when it is that far from the time recorded.
const DRIFT: f64 = 1.5;

/// What the native side is asked to do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Order {
    Show(Outside),
    Hide,
    /// Told once, on the phone and on any wrist.
    Tell {
        title: String,
        body: String,
        meeting: String,
    },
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

#[derive(Debug, Default)]
pub(crate) struct Follower {
    /// What is shown, and since when.
    shown: Option<(Outside, Instant)>,
    /// The meeting being recorded, or the one whose text is being written.
    meeting: Option<String>,
    interrupted: bool,
    /// It was being recorded, and nothing was said of its end yet.
    recorded: bool,
    bars: VecDeque<u8>,
    heard: u32,
}

impl Follower {
    /// The core said how the recording stands.
    pub(crate) fn live(&mut self, s: &LiveState, knows: &impl Knows, lang: &str, now: Instant) -> Vec<Order> {
        let mut orders = vec![];
        let next = match (&s.meeting, s.state.as_str()) {
            (Some(m), "listening" | "paused" | "processing") => {
                if self.meeting.as_deref() != Some(&m.id) {
                    self.bars.clear();
                    self.meeting = Some(m.id.clone());
                }
                self.recorded = true;
                self.hears(s);
                orders.extend(self.interruption(s, m, lang));
                Some(self.recording(s, m, lang))
            }
            _ => {
                if std::mem::take(&mut self.interrupted) {
                    orders.extend(self.meeting.clone().map(|meeting| Order::TakeBack { meeting }));
                }
                self.writing(s, knows, lang)
            }
        };
        orders.extend(self.becomes(next, now));
        orders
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
            orders.push(Order::Tell {
                title: tr(lang, "Enregistrement arrêté", "Recording stopped"),
                body: tr(
                    lang,
                    "Il n’y a plus de place sur le téléphone. Ce qui précède est gardé.",
                    "There is no space left on the phone. What came before is kept.",
                ),
                meeting: id,
            });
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

    /// Something else took the microphone: the wrist is told, once.
    fn interruption(&mut self, s: &LiveState, m: &Meeting, lang: &str) -> Option<Order> {
        let was = std::mem::replace(&mut self.interrupted, s.interrupted.is_some());
        let Some(cut) = &s.interrupted else { return was.then(|| Order::TakeBack { meeting: m.id.clone() }) };
        if was {
            return None;
        }
        let body = match cut.reason.as_str() {
            "call" => tr(lang, "Un appel a pris le micro. Reprenez sur le téléphone.", "A call took the microphone. Resume on the phone."),
            "microphone" => tr(lang, "Le micro s’est arrêté. Reprenez sur le téléphone.", "The microphone stopped. Resume on the phone."),
            _ => tr(
                lang,
                "Une autre app a pris le micro. Reprenez sur le téléphone.",
                "Another app took the microphone. Resume on the phone.",
            ),
        };
        Some(Order::Tell { title: tr(lang, "Enregistrement en pause", "Recording paused"), body, meeting: m.id.clone() })
    }

    fn recording(&self, s: &LiveState, m: &Meeting, lang: &str) -> Outside {
        let kept = || tr(lang, "En pause, tout est gardé", "Paused, everything is kept");
        let (stage, title, line) = match (s.state.as_str(), &s.interrupted) {
            ("paused", None) => (Stage::Paused, title(m, lang), tr(lang, "En pause", "Paused")),
            ("paused", Some(cut)) => {
                let what = match cut.reason.as_str() {
                    "call" => tr(lang, "Un appel est en cours", "A call is in progress"),
                    "microphone" => tr(lang, "Le micro s’est arrêté", "The microphone stopped"),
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
        Outside {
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
        Some(Outside { share, left, ..words(Stage::Writing, title(&m, lang), line, lang) })
    }

    fn becomes(&mut self, next: Option<Outside>, now: Instant) -> Option<Order> {
        let Some(next) = next else { return self.shown.take().map(|_| Order::Hide) };
        if let Some((shown, since)) = &self.shown {
            let same = Outside { recorded: shown.recorded, bars: shown.bars.clone(), left: shown.left, ..next.clone() } == *shown;
            let runs = if shown.stage == Stage::Recording { now.duration_since(*since).as_secs_f64() } else { 0.0 };
            let on_time = (next.recorded - shown.recorded - runs).abs() < DRIFT;
            let fresh = next.stage != Stage::Recording || now.duration_since(*since) < PACE;
            if same && on_time && fresh {
                return None;
            }
        }
        self.shown = Some((next.clone(), now));
        Some(Order::Show(next))
    }
}

fn words(stage: Stage, title: String, line: String, lang: &str) -> Outside {
    Outside {
        stage,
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
    use super::{Carries, Follower, Knows, Opened, Order, carry_out};
    use khairan_core::context::RecordedHere;
    use khairan_core::core::Core;
    use khairan_core::events::CoreEvent;
    use khairan_core::model::Meeting;
    use khairan_phone::PhoneExt;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Instant;
    use tauri::{AppHandle, Emitter, Manager};
    use tokio::sync::broadcast::error::RecvError;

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
                Order::Tell { title, body, meeting } => phone.notify(title, body, meeting).await,
                Order::TakeBack { meeting } => phone.take_back(meeting).await,
            };
            if let Err(e) = done {
                tracing::warn!("the phone does not show how the recording stands: {e}");
            }
        }

        async fn last_words(&self) {
            crate::life::tells_from_the_pocket(&self.0, &self.1).await;
        }
    }

    pub(crate) fn follow(app: &AppHandle, core: &Core) {
        let (tell, orders) = tokio::sync::mpsc::unbounded_channel();
        tauri::async_runtime::spawn(carry_out(Arc::new(ThisPhone(app.clone(), core.clone())), orders));
        let (app, core, mut events) = (app.clone(), core.clone(), core.subscribe());
        tauri::async_runtime::spawn(async move {
            let asked = core.clone();
            let done = app.phone().watch_asked(move |what| does(&asked, &what)).await;
            if let Err(e) = done {
                tracing::error!("the buttons outside the app do nothing: {e}");
            }
            watch_opened(&app).await;
            let mut follower = Follower::default();
            loop {
                let orders = match events.recv().await {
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
                };
                for order in orders {
                    let _ = tell.send(order);
                }
            }
        });
    }

    /// The buttons shown outside the app do what those of its page do.
    fn does(core: &Core, what: &str) {
        let core = core.clone();
        let what = what.to_string();
        tauri::async_runtime::spawn(async move {
            let done = match what.as_str() {
                "mark" => core.mark_moment(None).map(|_| ()),
                "pause" => core.pause_meeting(true),
                "resume" => core.pause_meeting(false),
                "stop" => core.stop_meeting().await,
                _ => Ok(()),
            };
            if let Err(e) = done {
                tracing::warn!("« {what} » asked outside the app was not done: {e:#}");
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
            [Order::Show(o)] => o,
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

    #[test]
    fn a_call_is_told_once_and_said_as_long_as_it_lasts() {
        let (p, mut f, t) = (played(false), Follower::default(), Instant::now());
        f.live(&live(&p, "listening", 0.0), &p, "fr", t);
        let cut = LiveState { interrupted: Some(Interruption { reason: "call".into(), at_s: 1.0 }), ..live(&p, "paused", 1.0) };
        let orders = f.live(&cut, &p, "fr", t);
        let [Order::Tell { title, body, .. }, Order::Show(o)] = orders.as_slice() else { panic!("{orders:?}") };
        assert_eq!((title.as_str(), body.as_str()), ("Enregistrement en pause", "Un appel a pris le micro. Reprenez sur le téléphone."));
        assert_eq!((o.title.as_str(), o.line.as_str()), ("Un appel est en cours", "En pause, tout est gardé"));
        assert_eq!(f.live(&cut, &p, "fr", t), []);
        let back = f.live(&live(&p, "listening", 1.0), &p, "fr", t);
        let gone = Order::TakeBack { meeting: p.meeting.id.clone() };
        assert_eq!(back[0], gone, "no longer true");
        assert_eq!(shown(&back[1..]).line, "Enregistrement");
        f.live(&cut, &p, "fr", t);
        let over = LiveState { meeting: None, state: "idle".into(), interrupted: None, ..live(&p, "idle", 0.0) };
        assert_eq!(f.live(&over, &p, "fr", t)[0], gone, "stopped without being resumed");
    }

    /// Nothing of the app is left to say it then.
    #[test]
    fn a_recording_carries_what_is_told_if_the_app_is_ended() {
        let (p, mut f, t) = (played(false), Follower::default(), Instant::now());
        let recording = f.live(&live(&p, "listening", 1.0), &p, "fr", t);
        let ended = shown(&recording).ended.clone().unwrap();
        assert_eq!(ended.title, "Enregistrement arrêté à {time}");
        assert_eq!(ended.body, "Khairan s’est arrêté, ce qui précède est gardé. Reprenez sur le téléphone.");
        assert_eq!(ended.meeting, p.meeting.id);
        assert_eq!(shown(&f.live(&live(&p, "paused", 1.0), &p, "fr", t)).ended, Some(ended), "paused, it ends too");
        assert_eq!(shown(&f.live(&live(&p, "processing", 1.0), &p, "fr", t)).ended, None, "stopped by the user");
        assert_eq!(shown(&f.live(&LiveState::default(), &p, "fr", t)).ended, None, "the text goes on when the app opens");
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
        assert!(matches!(orders.as_slice(), [Order::Tell { title, .. }, Order::Hide] if title == "Enregistrement arrêté"), "{orders:?}");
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
