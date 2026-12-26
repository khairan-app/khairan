//! The app leaves the screen, and comes back: the system says so to the native side, whatever the page does. The core
//! says its last words and closes its connections before the system freezes the app, and listens again on the way back.

use khairan_core::events::{CoreEvent, Levels, LiveState, Writing};
use std::sync::{Mutex, PoisonError};
#[cfg(mobile)]
use {
    crate::started::Started,
    khairan_core::core::Core,
    khairan_phone::PhoneExt,
    std::{sync::Arc, time::Duration},
    tauri::{AppHandle, Manager},
};

/// What the last words may take. An iPhone leaves the app half a minute; Android freezes one that nothing shows after
/// about ten seconds.
#[cfg(mobile)]
const LAST_WORDS: Duration = if cfg!(target_os = "android") { Duration::from_secs(7) } else { Duration::from_secs(20) };

/// For the connections to open again before what is new is told.
#[cfg(mobile)]
const OPENS: Duration = Duration::from_secs(4);

/// Whether the app is on the screen, and how many times that changed.
#[derive(Debug)]
struct Life(Mutex<(u64, bool)>);

/// On the screen, as an app that opens is, until the system says where it stands.
impl Default for Life {
    fn default() -> Self {
        Life(Mutex::new((0, true)))
    }
}

impl Life {
    fn becomes(&self, awake: bool) -> u64 {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *now = (now.0 + 1, awake);
        now.0
    }

    /// The change that put it to sleep, while it is.
    fn asleep(&self) -> Option<u64> {
        let now = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        (!now.1).then_some(now.0)
    }

    /// Falls asleep for the change `turn`, on a thread of its own: the app may have come back before, or meanwhile.
    fn falls_asleep(&self, turn: u64, sleep: impl FnOnce(), wake: impl FnOnce()) {
        let now = || *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if now().0 != turn {
            return;
        }
        sleep();
        if now().1 {
            wake();
        }
    }
}

/// Follows the app from here on. The system may have started it off the screen, for a watch, and its user may have left it already:
/// [`awake`] is right once this returns. On another thread than the main one, which answers.
#[cfg(mobile)]
pub(crate) fn follow(app: &AppHandle, core: &Core) {
    core.device_sync_wake();
    let life = Arc::new(Life::default());
    app.manage(life.clone());
    let handle = app.clone();
    let changed = move |awake: bool, which: i64| {
        let turn = life.becomes(awake);
        let (life, app) = (life.clone(), handle.clone());
        tauri::async_runtime::spawn(async move {
            let Ok(core) = app.state::<Started>().core().await else { return };
            if awake {
                let of = core.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || crate::widgets::phone::back(&app, &of)).await;
                core.device_sync_wake();
                return;
            }
            let _ = tauri::async_runtime::spawn_blocking(move || {
                life.falls_asleep(turn, || core.device_sync_sleep(LAST_WORDS), || core.device_sync_wake());
            })
            .await;
            let _ = app.phone().slept(which).await;
        });
    };
    if let Err(e) = tauri::async_runtime::block_on(app.phone().watch_life(changed)) {
        tracing::error!("the app does not hear when it leaves the screen: {e}");
    }
}

/// Whether the app is on the screen.
#[cfg(mobile)]
pub(crate) fn awake(app: &AppHandle) -> bool {
    app.try_state::<Arc<Life>>().is_some_and(|life| life.asleep().is_none())
}

/// The app is not on the screen, and has something new for the other devices: a meeting that has just been written.
/// Nothing when it is there: it tells them as it goes.
#[cfg(mobile)]
pub(crate) async fn tells_from_the_pocket(app: &AppHandle, core: &Core) {
    if !awake(app) {
        out_of_the_pocket(app, core, tokio::time::sleep(OPENS)).await;
    }
}

/// The sync is open for as long as `meanwhile` takes, also off the screen.
#[cfg(mobile)]
pub(crate) async fn out_of_the_pocket(app: &AppHandle, core: &Core, meanwhile: impl Future<Output = ()>) {
    let life = app.state::<Arc<Life>>().inner().clone();
    let Some(turn) = life.asleep() else { return meanwhile.await };
    core.device_sync_wake();
    meanwhile.await;
    let core = core.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        life.falls_asleep(turn, || core.device_sync_sleep(LAST_WORDS), || core.device_sync_wake());
    })
    .await;
}

/// What the page was last told of the recording. Nobody sees it off the screen: how loud the sound is and how long it runs, said four
/// times a second, would only keep the phone at work, as how much room is left and how far the text is. The page reads them again when
/// it is shown.
#[derive(Debug, Default)]
pub(crate) struct Page(Option<LiveState>);

impl Page {
    /// Whether it is told `event`.
    pub(crate) fn hears(&mut self, event: &CoreEvent, seen: bool) -> bool {
        let CoreEvent::Live(now) = event else { return true };
        let writing = now.writing.clone().map(|w| Writing { done_s: 0.0, ..w });
        let now = LiveState { levels: Levels { me: 0.0, them: 0.0 }, recorded_s: None, space_left_s: None, writing, ..now.clone() };
        let same = self.0.as_ref() == Some(&now);
        self.0 = Some(now);
        seen || !same
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::events::Interruption;
    use std::cell::RefCell;

    #[test]
    fn an_app_that_comes_back_at_once_is_not_left_asleep() {
        let did = RefCell::new(vec![]);
        let act = |what: &'static str| did.borrow_mut().push(what);
        let life = Life::default();
        assert_eq!(life.asleep(), None);
        let turn = life.becomes(false);
        assert_eq!(life.asleep(), Some(turn));
        life.falls_asleep(turn, || act("sleep"), || act("wake"));
        assert_eq!(did.take(), ["sleep"]);

        // Back before it started.
        let turn = life.becomes(false);
        life.becomes(true);
        life.falls_asleep(turn, || act("sleep"), || act("wake"));
        assert!(did.take().is_empty());

        // Back while it was falling asleep: what woke it came too early.
        let turn = life.becomes(false);
        let back = || {
            act("sleep");
            life.becomes(true);
        };
        life.falls_asleep(turn, back, || act("wake"));
        assert_eq!(did.take(), ["sleep", "wake"]);
    }

    #[test]
    fn a_page_nobody_sees_is_told_what_changes_and_not_how_loud_it_is() {
        let mut page = Page::default();
        let mut live = LiveState { state: "listening".into(), ..LiveState::default() };
        let mut said = |live: &LiveState, seen| page.hears(&CoreEvent::Live(live.clone()), seen);
        assert!(said(&live, true));
        for t in 1..=8 {
            (live.levels.me, live.recorded_s, live.space_left_s) = (f64::from(-t), Some(f64::from(t) / 4.0), Some(f64::from(1_000 - t)));
            assert_eq!(said(&live, t <= 4), t <= 4, "on the screen for a second: {t}");
        }
        live.state = "paused".into();
        live.interrupted = Some(Interruption { reason: "call".into(), at_s: 2.0 });
        assert!(said(&live, false));
        assert!(!said(&live, false), "nothing new");
        assert!(said(&live, true), "back on the screen");
        let written = |done_s| Some(Writing { meeting_id: "m".into(), speakers: false, done_s, total_s: 60.0 });
        live.writing = written(0.0);
        assert!(said(&live, false), "its text is being written");
        live.writing = written(12.0);
        assert!(!said(&live, false), "how far it is");
        live.writing = None;
        assert!(said(&live, false), "it is there");
        assert!(page.hears(&CoreEvent::MeetingsChanged, false));
    }
}
