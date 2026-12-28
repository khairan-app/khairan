//! What the widgets show, in a small file of their own: they run without the app, some of them in another process, and never
//! open its data. What may be in it is chosen by the core (`khairan_core::outside`). What is ticked on a widget comes back the same
//! way, as one small file for each action, that the app takes in when it can.

use khairan_core::i18n::tr;
use khairan_core::outside::{DAYS, Glance, Plans, ToDo};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Read by the widgets of the same version only.
const VERSION: u32 = 1;
/// Between two writes, unless something has to go at once.
const PACE: Duration = Duration::from_secs(3);
/// How long a line that was ticked stays there, to be taken back, in seconds.
const TICKED_STAYS: i64 = 5 * 60;
/// A day in seconds.
const DAY: i64 = 24 * 3600;
/// How far the clock of a recording may be from the truth, in seconds.
const DRIFT: i64 = 2;
/// A recording without news for that long has ended with the app, in seconds.
const ALIVE: i64 = 12 * 60;

/// A recording that goes on.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Live {
    pub title: String,
    pub paused: bool,
    /// Seconds recorded, for a clock that stands still.
    pub recorded: i64,
    /// When a recording without a pause would have started, for a clock that runs.
    pub since: i64,
    /// Until when that is true without news of the app.
    pub until: i64,
}

impl Live {
    fn same(&self, other: &Live) -> bool {
        self.title == other.title
            && self.paused == other.paused
            && if self.paused { self.recorded == other.recorded } else { (self.since - other.since).abs() <= DRIFT }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Line {
    #[serde(flatten)]
    pub action: ToDo,
    /// When it was ticked on a widget: it stays a while, struck through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<i64>,
}

/// The file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Shown {
    version: u32,
    lang: String,
    /// `system`, `light` or `dark`: the app's setting.
    theme: String,
    live: Option<Live>,
    meetings: Vec<khairan_core::outside::Coming>,
    /// Up to when these are all the meetings: a widget knows nothing beyond.
    until: i64,
    calendar: String,
    actions: Vec<Line>,
    open: i64,
    due: BTreeMap<String, i64>,
    notes: Vec<khairan_core::outside::LastNote>,
    words: BTreeMap<&'static str, String>,
    ticked_stays: i64,
}

/// All that is written on a widget and does not come from the user. `{…}`: filled by the widget, by the clock of the phone.
fn words(lang: &str) -> BTreeMap<&'static str, String> {
    [
        ("next", tr(lang, "Prochaine réunion", "Next meeting")),
        ("in", tr(lang, "Dans {time}", "In {time}")),
        ("now", tr(lang, "En cours", "Now")),
        ("today", tr(lang, "Aujourd’hui", "Today")),
        ("tomorrow", tr(lang, "Demain", "Tomorrow")),
        ("yesterday", tr(lang, "Hier", "Yesterday")),
        ("computer", tr(lang, "{app}, sur l’ordinateur", "{app}, on your computer")),
        ("record", tr(lang, "Enregistrer une réunion", "Record a meeting")),
        ("record_this", tr(lang, "Enregistrer « {title} »", "Record “{title}”")),
        ("recording", tr(lang, "Enregistrement", "Recording")),
        ("paused", tr(lang, "En pause", "Paused")),
        ("stop", tr(lang, "Arrêter", "Stop")),
        ("gone", tr(lang, "Ouvrez Khairan pour voir où en est la réunion", "Open Khairan to see where the meeting stands")),
        ("no_meeting", tr(lang, "Aucune réunion prévue", "No meeting planned")),
        ("later", tr(lang, "Ouvrez Khairan pour voir la suite", "Open Khairan to see what comes next")),
        ("no_meeting_today", tr(lang, "Rien d’autre aujourd’hui", "Nothing more today")),
        ("calendar", tr(lang, "Afficher mon agenda", "Show my calendar")),
        ("to_do", tr(lang, "À faire", "To do")),
        ("meeting", tr(lang, "Réunion", "Meeting")),
        ("note", tr(lang, "Note", "Note")),
        ("open_one", tr(lang, "1 ouverte", "1 open")),
        ("open_many", tr(lang, "{n} ouvertes", "{n} open")),
        ("late", tr(lang, "dont {n} en retard", "{n} overdue")),
        ("overdue", tr(lang, "En retard, {day}", "Overdue, {day}")),
        ("nothing", tr(lang, "Rien à faire", "Nothing to do")),
        ("tick", tr(lang, "Marquer comme faite", "Mark as done")),
        ("take_back", tr(lang, "Marquer comme ouverte", "Mark as open")),
        ("new_note", tr(lang, "Nouvelle note", "New note")),
        ("write", tr(lang, "Écrire quelque chose", "Write something")),
        ("write_note", tr(lang, "Écrire une note…", "Write a note…")),
        ("list", tr(lang, "Liste de cases", "Checklist")),
        ("photo", tr(lang, "Prendre une photo", "Take a photo")),
        ("notes", tr(lang, "Notes", "Notes")),
        ("no_note", tr(lang, "Aucune note pour l’instant", "No notes yet")),
        ("confidential", tr(lang, "Réunion confidentielle", "Confidential meeting")),
    ]
    .into()
}

/// The parts of the file, each drawn by some widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Part {
    Meetings,
    Actions,
    Notes,
    /// The words and the colours: all of them.
    Look,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Next {
    /// The widgets show it already.
    Nothing,
    Write(BTreeSet<Part>),
    Wait(Duration),
}

/// What the widgets show now, and what was ticked there lately.
#[derive(Debug, Default)]
pub(crate) struct Widgets {
    written: Option<(Shown, Instant)>,
    /// With their place in the list.
    ticked: Vec<(usize, Line)>,
}

/// What an action was made on a widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tick {
    pub id: i64,
    pub done: bool,
    /// Seconds since 1970.
    pub at: i64,
}

impl Widgets {
    pub(crate) fn compose(&mut self, glance: Glance, live: Option<Live>, lang: &str, theme: &str, now: i64) -> Shown {
        self.ticked.retain(|(_, line)| {
            line.done.is_some_and(|at| at + TICKED_STAYS > now && at <= now + TICKED_STAYS)
                && !glance.actions.iter().any(|a| a.id == line.action.id)
        });
        let mut actions: Vec<Line> = glance.actions.into_iter().map(|action| Line { action, done: None }).collect();
        for (at, line) in &self.ticked {
            actions.insert((*at).min(actions.len()), line.clone());
        }
        // The clock as it was written, as long as it is right: a second more or less is not worth drawing again.
        let live = live.map(|new| match self.written.as_ref().and_then(|(old, _)| old.live.as_ref()) {
            Some(old) if old.same(&new) && old.until - now > ALIVE / 2 => old.clone(),
            _ => new,
        });
        Shown {
            version: VERSION,
            lang: lang.into(),
            theme: match theme {
                "light" | "dark" => theme.into(),
                _ => "system".into(),
            },
            live,
            meetings: glance.meetings,
            until: now + DAYS * DAY,
            calendar: glance.calendar,
            actions,
            open: glance.open,
            due: glance.due,
            notes: glance.notes,
            words: words(lang),
            ticked_stays: TICKED_STAYS,
        }
    }

    /// The core has taken a tick in: the line stays where it is, struck through, or comes back as it was.
    pub(crate) fn taken(&mut self, tick: Tick) {
        self.ticked.retain(|(_, line)| line.action.id != tick.id);
        let Some((shown, _)) = self.written.as_ref().filter(|_| tick.done) else { return };
        if let Some(at) = shown.actions.iter().position(|line| line.action.id == tick.id) {
            self.ticked.push((at, Line { done: Some(tick.at), ..shown.actions[at].clone() }));
            self.ticked.sort_by_key(|(at, _)| *at);
        }
    }

    pub(crate) fn next(&self, new: &Shown, now: Instant) -> Next {
        let Some((old, at)) = &self.written else { return Next::Write([Part::Meetings, Part::Actions, Part::Notes, Part::Look].into()) };
        let mut parts = BTreeSet::new();
        if (&old.meetings, &old.calendar, &old.live) != (&new.meetings, &new.calendar, &new.live) || new.until > old.until + DAY / 2 {
            parts.insert(Part::Meetings);
        }
        if (&old.actions, old.open, &old.due) != (&new.actions, new.open, &new.due) {
            parts.insert(Part::Actions);
        }
        if old.notes != new.notes {
            parts.insert(Part::Notes);
        }
        if (&old.lang, &old.theme, &old.words) != (&new.lang, &new.theme, &new.words) {
            parts.insert(Part::Look);
        }
        if parts.is_empty() {
            return Next::Nothing;
        }
        let since = now.duration_since(*at);
        if since < PACE && !takes_away(old, new) { Next::Wait(PACE - since) } else { Next::Write(parts) }
    }

    pub(crate) fn wrote(&mut self, shown: Shown, at: Instant) {
        self.written = Some((shown, at));
    }
}

/// Something is no longer to be seen, deleted or locked: that does not wait. Nor does a recording that starts or stops.
fn takes_away(old: &Shown, new: &Shown) -> bool {
    old.live.as_ref().map(|l| (&l.title, l.paused)) != new.live.as_ref().map(|l| (&l.title, l.paused))
        || old.meetings.iter().any(|m| !new.meetings.iter().any(|n| n.key == m.key))
        || old.actions.iter().any(|a| !new.actions.iter().any(|n| n.action.id == a.action.id))
        || old.notes.iter().any(|a| !new.notes.iter().any(|n| n.id == a.id))
}

const FILE: &str = "glance.json";
const TICKS: &str = "ticks";
/// Android only, next to the file: what the core knows of the meetings to come, for [`calendar_changed`].
const PLANS: &str = "plans.json";

/// Writes the file whole, or leaves the one that is there.
pub(crate) fn write(folder: &Path, shown: &Shown) -> std::io::Result<()> {
    write_whole(folder, FILE, shown)
}

pub(crate) fn write_plans(folder: &Path, plans: &Plans) -> std::io::Result<()> {
    write_whole(folder, PLANS, plans)
}

fn write_whole(folder: &Path, name: &str, what: &impl Serialize) -> std::io::Result<()> {
    let new = folder.join(format!("{name}.new"));
    std::fs::write(&new, serde_json::to_vec(what)?)?;
    std::fs::rename(new, folder.join(name))
}

/// As [`write_plans`] left them.
#[cfg(any(target_os = "android", test))]
pub(crate) fn read_plans(folder: &Path) -> anyhow::Result<Plans> {
    Ok(serde_json::from_slice(&std::fs::read(folder.join(PLANS))?)?)
}

/// Android says that the calendar changed while the app is closed: its meetings are written again, chosen by the same rules as
/// when it is open, without opening the data. `events`: as the calendar of the phone gives them.
#[cfg(any(target_os = "android", test))]
pub(crate) fn calendar_changed(folder: &Path, events: &str, now: jiff::Timestamp) -> anyhow::Result<()> {
    let events: Vec<khairan_core::planning::CalendarEvent> = serde_json::from_str(events)?;
    let plans = read_plans(folder)?;
    let mut shown: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join(FILE))?)?;
    anyhow::ensure!(shown["version"] == VERSION, "written by another version");
    shown["meetings"] = serde_json::to_value(plans.with(&events, now))?;
    shown["until"] = (now.as_second() + DAYS * DAY).into();
    Ok(write_whole(folder, FILE, &shown)?)
}

/// What was ticked on the widgets since last time, told to `take`. The answer: the files of those it took, to be removed once
/// [`write`] has said the same ([`forget`]). A widget that ticks the same one again meanwhile is not lost, and an app that ends in
/// the middle takes them again.
pub(crate) fn take_in(folder: &Path, mut take: impl FnMut(Tick) -> bool) -> Vec<PathBuf> {
    let Ok(files) = std::fs::read_dir(folder.join(TICKS)) else { return vec![] };
    let mut all: BTreeSet<PathBuf> = BTreeSet::new();
    for file in files.flatten().map(|f| f.path()) {
        match file.extension().and_then(|e| e.to_str()) {
            Some("taken") => {
                all.insert(file);
            }
            None => {
                let taken = file.with_extension("taken");
                if std::fs::rename(&file, &taken).is_ok() {
                    all.insert(taken);
                }
            }
            // Being written.
            Some(_) => {}
        }
    }
    all.retain(|file| read_tick(file).is_none_or(&mut take));
    all.into_iter().collect()
}

pub(crate) fn forget(taken: &[PathBuf]) {
    for file in taken {
        let _ = std::fs::remove_file(file);
    }
}

/// What a watch ticked while the app is closed waits as what a widget ticked. `at`: RFC 3339.
pub(crate) fn tick(folder: &Path, action: i64, done: bool, at: &str) -> anyhow::Result<()> {
    let at = khairan_protocol::parse_rfc3339(at).map_or_else(jiff::Timestamp::now, |at| at.timestamp()).as_second();
    let folder = folder.join(TICKS);
    std::fs::create_dir_all(&folder)?;
    let new = folder.join(format!("{action}.new"));
    std::fs::write(&new, format!("{} {at}", if done { "done" } else { "open" }))?;
    Ok(std::fs::rename(new, folder.join(action.to_string()))?)
}

/// « done 1795699800 » or « open 1795699800 », in a file named after the action.
fn read_tick(file: &Path) -> Option<Tick> {
    let id = file.file_stem()?.to_str()?.parse().ok()?;
    let text = std::fs::read_to_string(file).ok()?;
    let (what, at) = text.trim().split_once(' ')?;
    let done = match what {
        "done" => true,
        "open" => false,
        _ => return None,
    };
    Some(Tick { id, done, at: at.parse().ok()? })
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{ALIVE, Live, Next, Tick, Widgets, forget, take_in, write, write_plans};
    use khairan_core::core::Core;
    use khairan_core::events::{CoreEvent, LiveState};
    use khairan_core::outside::{Plans, meeting_title};
    use khairan_phone::{Outdated, PhoneExt};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Manager, Runtime};
    use tokio::sync::Notify;
    use tokio::sync::broadcast::error::RecvError;

    /// Many changes come together.
    const TOGETHER: Duration = Duration::from_millis(150);
    /// How often a recording says that it goes on.
    const NEWS: Duration = Duration::from_secs(5 * 60);

    struct Kept {
        folder: PathBuf,
        widgets: Mutex<(Widgets, Vec<PathBuf>)>,
        plans: Mutex<Plans>,
        again: Notify,
    }

    impl Kept {
        /// What was ticked while the app was away, and what is ticked while it runs. Before any exchange with a computer.
        fn take_in(&self, core: &Core) {
            let mut kept = self.widgets.lock().unwrap_or_else(PoisonError::into_inner);
            let (widgets, over) = &mut *kept;
            let taken = take_in(&self.folder, |tick: Tick| match core.tick_outside(tick.id, tick.done) {
                Ok(_) => {
                    widgets.taken(tick);
                    true
                }
                Err(e) => {
                    tracing::warn!("a tick of a widget waits: {e:#}");
                    false
                }
            });
            if !taken.is_empty() {
                over.extend(taken);
                self.again.notify_one();
            }
        }

        fn shown(&self, core: &Core) -> anyhow::Result<Next> {
            let now = jiff::Timestamp::now();
            let settings = core.settings();
            if cfg!(target_os = "android") {
                let (new, mut old) = (core.plans(now)?, self.plans.lock().unwrap_or_else(PoisonError::into_inner));
                if new != *old {
                    write_plans(&self.folder, &new)?;
                    *old = new;
                }
            }
            let (glance, live) = (core.glance(now)?, live(&core.live_state(), settings.lang(), now.as_second()));
            let mut kept = self.widgets.lock().unwrap_or_else(PoisonError::into_inner);
            let (widgets, over) = &mut *kept;
            let new = widgets.compose(glance, live, settings.lang(), &settings.profile.theme, now.as_second());
            let next = widgets.next(&new, Instant::now());
            if let Next::Write(_) = next {
                write(&self.folder, &new)?;
                widgets.wrote(new, Instant::now());
            }
            if !matches!(next, Next::Wait(_)) {
                forget(&std::mem::take(over));
            }
            Ok(next)
        }
    }

    #[expect(clippy::cast_possible_truncation, reason = "seconds of a recording")]
    fn live(s: &LiveState, lang: &str, now: i64) -> Option<Live> {
        let meeting = s.meeting.as_ref().filter(|_| matches!(s.state.as_str(), "listening" | "paused"))?;
        let recorded = s.recorded_s.unwrap_or(0.0) as i64;
        Some(Live { title: meeting_title(meeting, lang), paused: s.state == "paused", recorded, since: now - recorded, until: now + ALIVE })
    }

    /// What a look of a closed app does for its widgets (Android): what was ticked there is taken in before any exchange,
    /// and what they show is written after it. The plugin draws them.
    #[cfg(target_os = "android")]
    pub(crate) struct Closed(Kept);

    #[cfg(target_os = "android")]
    impl Closed {
        pub(crate) fn new(folder: PathBuf, core: &Core) -> Closed {
            let kept = Kept { folder, widgets: Mutex::default(), plans: Mutex::default(), again: Notify::new() };
            kept.take_in(core);
            Closed(kept)
        }

        pub(crate) fn write(&self, core: &Core) {
            if let Err(e) = self.0.shown(core) {
                tracing::warn!("the widgets keep what they show: {e:#}");
            }
        }
    }

    /// Before the sync starts: takes in what was ticked while the app was closed, then follows what the widgets show.
    pub(crate) fn follow(app: &AppHandle, core: &Core) {
        let folder = match tauri::async_runtime::block_on(app.phone().widgets_folder()) {
            Ok(folder) => folder,
            Err(e) => return tracing::error!("no widget on this phone: {e}"),
        };
        let kept = Arc::new(Kept { folder, widgets: Mutex::default(), plans: Mutex::default(), again: Notify::new() });
        kept.take_in(core);
        app.manage(kept.clone());
        listen(core, &kept);
        let (handle, core) = (app.clone(), core.clone());
        tauri::async_runtime::spawn(async move {
            let (ticked, of) = (kept.clone(), core.clone());
            let app = handle.clone();
            let heard = handle.phone().watch_widgets(move |news| {
                let (app, kept, core) = (app.clone(), ticked.clone(), of.clone());
                tauri::async_runtime::spawn(async move {
                    match news {
                        Outdated::Ticks => {
                            let _ = tauri::async_runtime::spawn_blocking(move || kept.take_in(&core)).await;
                        }
                        Outdated::Calendar => read_again(&app, &core, &kept).await,
                    }
                });
            });
            if let Err(e) = heard.await {
                tracing::error!("what is ticked on a widget waits for the next start: {e}");
            }
            // Known before the first look: the meetings of the calendar would go, and come back when the page reads it.
            if let Err(e) = read_calendar(&handle, &core, false).await {
                tracing::warn!("the calendar is not read: {e:#}");
            }
            loop {
                let (now, of) = (kept.clone(), core.clone());
                let next = tauri::async_runtime::spawn_blocking(move || now.shown(&of)).await;
                let wait = match next {
                    Ok(Ok(Next::Write(parts))) => {
                        if let Err(e) = handle.phone().draw_widgets(&parts).await {
                            tracing::warn!("the widgets are not drawn again: {e}");
                        }
                        None
                    }
                    Ok(Ok(Next::Nothing)) => None,
                    Ok(Ok(Next::Wait(rest))) => Some(rest),
                    Ok(Err(e)) => {
                        tracing::warn!("the widgets keep what they show: {e:#}");
                        None
                    }
                    Err(_) => return,
                };
                // While a pace is kept, a new change may still be one that does not wait.
                let _ = tokio::time::timeout(wait.unwrap_or(NEWS), kept.again.notified()).await;
                tokio::time::sleep(TOGETHER).await;
            }
        });
    }

    /// Days of the calendar read at once: what « À venir » shows.
    const CALENDAR_DAYS: u32 = 14;

    /// Reads the calendar of the phone and hands it to the core: the events stay in memory. Answers the state of the
    /// permission. `ask`: only on the user's tap.
    pub(crate) async fn read_calendar<R: Runtime>(app: &AppHandle<R>, core: &Core, ask: bool) -> anyhow::Result<String> {
        let calendar = app.phone().calendar(ask, CALENDAR_DAYS).await?;
        core.set_phone_calendar(&calendar.state, calendar.events)?;
        crate::reminders::phone::look_again(app);
        crate::wrist::phone::look_again(app);
        if let Some(kept) = app.try_state::<Arc<Kept>>() {
            kept.again.notify_one();
        }
        Ok(calendar.state)
    }

    /// The system woke the app for that, or keeps it awake while it does it.
    async fn read_again(app: &AppHandle, core: &Core, kept: &Arc<Kept>) {
        if let Err(e) = read_calendar(app, core, false).await {
            tracing::warn!("the calendar is not read again: {e:#}");
        }
        shows_again(app, core, kept).await;
        // The same moment serves a summary that is awaited, after what must not be missed if the system cuts it short.
        if crate::asked::phone::look(app, core).await {
            shows_again(app, core, kept).await;
        }
        let _ = app.phone().looked().await;
    }

    /// The widgets and the reminders, before the system is told that the time it gave is no longer needed: an iPhone may
    /// then suspend the app at once.
    async fn shows_again(app: &AppHandle, core: &Core, kept: &Arc<Kept>) {
        let (now, of) = (kept.clone(), core.clone());
        if let Ok(Ok(Next::Write(parts))) = tauri::async_runtime::spawn_blocking(move || now.shown(&of)).await {
            let _ = app.phone().draw_widgets(&parts).await;
        }
        crate::reminders::phone::set(app, core).await;
    }

    fn listen(core: &Core, kept: &Arc<Kept>) {
        let (mut events, kept) = (core.subscribe(), kept.clone());
        tauri::async_runtime::spawn(async move {
            let mut recording = (String::new(), None);
            loop {
                match events.recv().await {
                    Ok(CoreEvent::Live(s)) => {
                        // Four a second while it records: only what a widget shows of it counts.
                        let now = (s.state, s.meeting.map(|m| (m.id, m.title, m.confidential)));
                        if now == recording {
                            continue;
                        }
                        recording = now;
                    }
                    Ok(CoreEvent::MeetingsChanged | CoreEvent::Report { .. } | CoreEvent::Memos(_) | CoreEvent::SettingsChanged(_))
                    | Err(RecvError::Lagged(_)) => {}
                    Ok(_) => continue,
                    Err(RecvError::Closed) => return,
                }
                kept.again.notify_one();
            }
        });
    }

    /// Something changed that the core has no event for: an action.
    pub(crate) fn look_again<R: Runtime>(app: &AppHandle<R>) {
        if let Some(kept) = app.try_state::<Arc<Kept>>() {
            kept.again.notify_one();
        }
    }

    /// The app is back on the screen: what a widget could not tell it is taken in before it speaks to a computer.
    pub(crate) fn back(app: &AppHandle, core: &Core) {
        if let Some(kept) = app.try_state::<Arc<Kept>>() {
            kept.take_in(core);
        }
    }
}

/// Called by `Calendar.kt` when the app is closed.
#[cfg(target_os = "android")]
mod closed {
    use jni::JNIEnv;
    use jni::objects::{JClass, JString};
    use std::path::Path;

    #[expect(unsafe_code, reason = "the name Android looks for")]
    // SAFETY: no other function of the library has the name of this Kotlin function.
    #[unsafe(no_mangle)]
    extern "system" fn Java_app_khairan_phone_CalendarJob_changed(
        mut env: JNIEnv<'_>,
        _: JClass<'_>,
        folder: JString<'_>,
        events: JString<'_>,
    ) -> bool {
        let (Ok(folder), Ok(events)) = (env.get_string(&folder).map(String::from), env.get_string(&events).map(String::from)) else {
            return false;
        };
        super::calendar_changed(Path::new(&folder), &events, jiff::Timestamp::now()).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::outside::{Coming, LastNote};

    fn todo(id: i64, text: &str) -> ToDo {
        ToDo { id, text: text.into(), due: None }
    }

    fn glance() -> Glance {
        let meeting =
            Coming { key: "meeting:a".into(), start: 1000, end: 4600, title: "Atelier Brindille".into(), place: None, call: None };
        Glance {
            meetings: vec![meeting],
            calendar: "granted".into(),
            actions: vec![todo(1, "Envoyer les photos"), todo(2, "Prévenir le support"), todo(3, "Ajouter la reprise")],
            open: 3,
            notes: vec![LastNote { id: 7, title: "Idées".into(), line: "Une".into(), made: 800, at: 900 }],
            ..Glance::default()
        }
    }

    fn after(w: &mut Widgets, g: Glance, live: Option<Live>, secs: u64, start: Instant) -> Next {
        let now = 1000 + i64::try_from(secs).unwrap();
        let new = w.compose(g, live, "fr", "auto", now);
        let at = start + Duration::from_secs(secs);
        let next = w.next(&new, at);
        if let Next::Write(_) = next {
            w.wrote(new, at);
        }
        next
    }

    fn only(part: Part) -> Next {
        Next::Write([part].into())
    }

    /// A word that is not in the file leaves an empty place on the widget.
    #[test]
    fn the_file_has_each_word_that_a_widget_asks_for() {
        for tiles in [include_str!("../gen/apple/Island/Tiles.swift"), include_str!("../plugin/android/src/main/java/Tiles.kt")] {
            let asked: BTreeSet<&str> = tiles.split("word(\"").skip(1).filter_map(|rest| rest.split('"').next()).collect();
            assert!(asked.len() > 15, "{asked:?}");
            for lang in ["fr", "en"] {
                let words = words(lang);
                assert_eq!(asked.iter().filter(|key| !words.contains_key(*key)).collect::<Vec<_>>(), Vec::<&&str>::new(), "{lang}");
            }
        }
    }

    #[test]
    fn the_file_is_written_when_it_changes_and_not_at_each_letter() {
        let (mut w, t) = (Widgets::default(), Instant::now());
        assert!(matches!(after(&mut w, glance(), None, 0, t), Next::Write(parts) if parts.len() == 4));
        assert_eq!(after(&mut w, glance(), None, 60, t), Next::Nothing);
        let typed = |line: &str| {
            let mut g = glance();
            g.notes[0].line = line.into();
            g
        };
        assert_eq!(after(&mut w, typed("Une i"), None, 61, t), only(Part::Notes));
        assert_eq!(after(&mut w, typed("Une id"), None, 62, t), Next::Wait(Duration::from_secs(2)));
        assert_eq!(after(&mut w, typed("Une idée"), None, 64, t), only(Part::Notes));
        // The days go by, even when nothing changes.
        assert_eq!(after(&mut w, typed("Une idée"), None, 8 * 3600, t), Next::Nothing);
        assert_eq!(after(&mut w, typed("Une idée"), None, 14 * 3600, t), only(Part::Meetings));
        let english = w.compose(typed("Une idée"), None, "en", "auto", 1100);
        assert_eq!(w.next(&english, t + Duration::from_secs(15 * 3600)), only(Part::Look));
    }

    #[test]
    fn what_is_locked_or_deleted_goes_at_once() {
        for (part, take) in [
            (Part::Notes, (|g| g.notes.clear()) as fn(&mut Glance)),
            (Part::Actions, |g| {
                g.actions.remove(1);
            }),
            (Part::Meetings, |g| g.meetings[0].key = "secret:1000".into()),
        ] {
            let (mut w, t) = (Widgets::default(), Instant::now());
            after(&mut w, glance(), None, 0, t);
            let mut g = glance();
            take(&mut g);
            assert_eq!(after(&mut w, g, None, 1, t), only(part));
        }
    }

    #[test]
    fn a_recording_is_written_when_it_starts_pauses_and_stops_and_now_and_then_to_say_it_goes_on() {
        let live = |paused, recorded: i64, now: i64| {
            Some(Live { title: "Atelier Brindille".into(), paused, recorded, since: now - recorded, until: now + ALIVE })
        };
        let (mut w, t) = (Widgets::default(), Instant::now());
        after(&mut w, glance(), None, 0, t);
        assert_eq!(after(&mut w, glance(), live(false, 0, 1001), 1, t), only(Part::Meetings));
        assert_eq!(after(&mut w, glance(), live(false, 28, 1030), 30, t), Next::Nothing, "the clock runs by itself");
        assert_eq!(after(&mut w, glance(), live(false, 398, 1400), 400, t), only(Part::Meetings), "still there");
        assert_eq!(after(&mut w, glance(), live(true, 399, 1401), 401, t), only(Part::Meetings));
        assert_eq!(after(&mut w, glance(), None, 402, t), only(Part::Meetings));
    }

    #[test]
    fn a_ticked_line_stays_in_its_place_for_a_while() {
        let (mut w, t) = (Widgets::default(), Instant::now());
        after(&mut w, glance(), None, 0, t);
        w.taken(Tick { id: 2, done: true, at: 1010 });
        let without = || {
            let mut g = glance();
            g.actions.remove(1);
            g.open = 2;
            g
        };
        let shown = |w: &mut Widgets, now| {
            w.compose(without(), None, "fr", "auto", now).actions.iter().map(|l| (l.action.id, l.done)).collect::<Vec<_>>()
        };
        assert_eq!(shown(&mut w, 1011), [(1, None), (2, Some(1010)), (3, None)]);
        assert_eq!(shown(&mut w, 1010 + TICKED_STAYS), [(1, None), (3, None)]);
        // Taken back.
        let (mut w, t) = (Widgets::default(), Instant::now());
        after(&mut w, glance(), None, 0, t);
        w.taken(Tick { id: 2, done: true, at: 1010 });
        after(&mut w, without(), None, 11, t);
        w.taken(Tick { id: 2, done: false, at: 1015 });
        assert_eq!(w.compose(glance(), None, "fr", "auto", 1016).actions.len(), 3);
        assert!(w.compose(glance(), None, "fr", "auto", 1016).actions.iter().all(|l| l.done.is_none()));
    }

    #[test]
    fn what_was_ticked_is_taken_once_written_and_a_broken_file_is_dropped() {
        let folder = tempfile::tempdir().unwrap();
        let ticks = folder.path().join(TICKS);
        assert!(take_in(folder.path(), |_| panic!("nothing ticked")).is_empty());
        std::fs::create_dir(&ticks).unwrap();
        for (name, text) in [("12", "done 1000"), ("13", "open 1001"), ("14.taken", "done 990"), ("15", "nonsense"), ("16.new", "done 1")] {
            std::fs::write(ticks.join(name), text).unwrap();
        }
        let mut seen = vec![];
        let taken = take_in(folder.path(), |tick| {
            seen.push((tick.id, tick.done, tick.at));
            tick.id != 13
        });
        assert_eq!(seen, [(12, true, 1000), (13, false, 1001), (14, true, 990)]);
        // Ticked again before the file says it: not lost.
        std::fs::write(ticks.join("12"), "open 1002").unwrap();
        forget(&taken);
        let mut left: Vec<_> = std::fs::read_dir(&ticks).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["12", "13.taken", "16.new"]);
    }

    #[test]
    fn a_calendar_that_changes_while_the_app_is_closed_is_read_by_the_same_rules() {
        let core = crate::testing::phone();
        let mut settings = core.settings();
        settings.privacy.excluded_titles = vec!["salaire".into()];
        core.save_settings(settings).unwrap();
        core.plan_meeting("Revue du stock", "2026-11-27T09:00:00+01:00", None).unwrap();
        let now: jiff::Timestamp = "2026-11-26T14:05:00+01:00".parse().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let events = |title: &str| {
            serde_json::json!([
                { "id": "a", "title": title, "start": "2026-11-26T14:30:00+01:00", "end": "2026-11-26T15:30:00+01:00", "all_day": false },
            ])
            .to_string()
        };
        assert!(calendar_changed(folder.path(), &events("Atelier"), now).is_err(), "never opened");
        write_plans(folder.path(), &core.plans(now).unwrap()).unwrap();
        write(folder.path(), &Widgets::default().compose(glance(), None, "fr", "dark", now.as_second() - DAY)).unwrap();
        for (title, shown) in [("Atelier Brindille", "Atelier Brindille"), ("Point salaire", "Réunion confidentielle")] {
            calendar_changed(folder.path(), &events(title), now).unwrap();
            let read: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.path().join(FILE)).unwrap()).unwrap();
            let titles: Vec<&str> = read["meetings"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap()).collect();
            assert_eq!(titles, [shown, "Revue du stock"]);
            assert_eq!((&read["until"], &read["open"], &read["theme"]), (&(now.as_second() + 7 * DAY).into(), &3.into(), &"dark".into()));
        }
    }

    #[test]
    fn the_file_is_what_the_widgets_read() {
        let folder = tempfile::tempdir().unwrap();
        let mut w = Widgets::default();
        let shown = w.compose(glance(), None, "en", "dark", 1000);
        write(folder.path(), &shown).unwrap();
        let read: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.path().join(FILE)).unwrap()).unwrap();
        assert_eq!((&read["version"], &read["theme"], &read["words"]["to_do"]), (&1.into(), &"dark".into(), &"To do".into()));
        assert_eq!(read["actions"][0], serde_json::json!({ "id": 1, "text": "Envoyer les photos", "due": null }));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
        assert_eq!(words("fr").len(), words("en").len());
        // What a widget says of a meeting with the lock on (`Discreet.kt`).
        assert_eq!((words("fr")["meeting"].as_str(), words("fr")["note"].as_str()), ("Réunion", "Note"));
    }
}
