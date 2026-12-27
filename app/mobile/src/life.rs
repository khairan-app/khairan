//! The app leaves the screen, and comes back: the system says so to the native side, whatever the page does. The core
//! says its last words and closes its connections before the system freezes the app, and listens again on the way back.

use khairan_core::events::{CoreEvent, Levels, LiveState, Writing};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
#[cfg(mobile)]
use {
    crate::started::Started,
    khairan_core::core::Core,
    khairan_phone::PhoneExt,
    std::time::Duration,
    tauri::{AppHandle, Manager},
};

/// What the last words may take. An iPhone leaves the app half a minute; Android freezes one that nothing shows after
/// about ten seconds.
#[cfg(mobile)]
const LAST_WORDS: Duration = if cfg!(target_os = "android") { Duration::from_secs(7) } else { Duration::from_secs(20) };

/// They have this left at least, however long an answer was waited for before them.
#[cfg(mobile)]
const AT_LEAST: Duration = Duration::from_secs(5);

/// For the connections to open again before what is new is told.
#[cfg(mobile)]
const OPENS: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy)]
struct Stands {
    /// How many times the app left the screen or came back.
    turn: u64,
    /// It is on the screen.
    awake: bool,
    /// How many keep the sync open off the screen.
    kept: u32,
}

#[derive(Debug)]
struct Life(Mutex<Stands>);

/// On the screen, as an app that opens is, until the system says where it stands.
impl Default for Life {
    fn default() -> Self {
        Life(Mutex::new(Stands { turn: 0, awake: true, kept: 0 }))
    }
}

impl Life {
    fn now(&self) -> MutexGuard<'_, Stands> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn becomes(&self, awake: bool) -> u64 {
        let mut now = self.now();
        *now = Stands { turn: now.turn + 1, awake, ..*now };
        now.turn
    }

    /// The change that put it to sleep, while it is.
    fn asleep(&self) -> Option<u64> {
        let now = *self.now();
        (!now.awake).then_some(now.turn)
    }

    /// Something needs the sync until this is dropped: nothing else closes it meanwhile. Who drops it then falls asleep, if the
    /// app still is off the screen.
    fn keeps(self: &Arc<Self>) -> Kept {
        self.now().kept += 1;
        Kept(self.clone())
    }

    /// Whether the sync is open: the app is on the screen, or something needs it.
    fn is_open(&self) -> bool {
        let now = *self.now();
        now.awake || now.kept > 0
    }

    /// Falls asleep for the change `turn`, on a thread of its own: the app may have come back before, or meanwhile. Whoever still
    /// needs the sync does it once done.
    fn falls_asleep(&self, turn: u64, sleep: impl FnOnce(), wake: impl FnOnce()) {
        let now = *self.now();
        if now.turn != turn || now.kept > 0 {
            return;
        }
        sleep();
        let now = *self.now();
        if now.awake || now.kept > 0 {
            wake();
        }
    }
}

/// See [`Life::keeps`].
struct Kept(Arc<Life>);

impl Drop for Kept {
    fn drop(&mut self) {
        self.0.now().kept -= 1;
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
            let kept = life.keeps();
            let waited = crate::asked::phone::waits_for_answers(&app, &core, || life.asleep() == Some(turn)).await;
            drop(kept);
            falls_asleep(&life, &core, turn, LAST_WORDS.saturating_sub(waited).max(AT_LEAST)).await;
            let _ = app.phone().slept(which).await;
        });
    };
    if let Err(e) = tauri::async_runtime::block_on(app.phone().watch_life(changed)) {
        tracing::error!("the app does not hear when it leaves the screen: {e}");
    }
}

/// The last words take `most`.
#[cfg(mobile)]
async fn falls_asleep(life: &Arc<Life>, core: &Core, turn: u64, most: Duration) {
    let (life, core) = (life.clone(), core.clone());
    let _ = tauri::async_runtime::spawn_blocking(move || {
        life.falls_asleep(turn, || core.device_sync_sleep(most), || core.device_sync_wake());
    })
    .await;
}

/// Whether the app is on the screen.
#[cfg(mobile)]
pub(crate) fn awake(app: &AppHandle) -> bool {
    app.try_state::<Arc<Life>>().is_some_and(|life| life.asleep().is_none())
}

/// Whether the app may go to the other devices now: it is on the screen, or something it does there needs them.
#[cfg(mobile)]
pub(crate) fn is_open(app: &AppHandle) -> bool {
    app.try_state::<Arc<Life>>().is_some_and(|life| life.is_open())
}

/// The app is not on the screen, and has something new for the other devices: a meeting that has just been written.
/// Nothing when it is there: it tells them as it goes.
#[cfg(mobile)]
pub(crate) async fn tells_from_the_pocket(app: &AppHandle, core: &Core) {
    if !awake(app) {
        out_of_the_pocket(app, core, tokio::time::sleep(OPENS)).await;
    }
}

/// The sync is open for as long as `meanwhile` takes, also off the screen: from the call on, whenever what this gives is waited for.
#[cfg(mobile)]
pub(crate) fn out_of_the_pocket<F: Future<Output = ()>>(app: &AppHandle, core: &Core, meanwhile: F) -> impl Future<Output = ()> + use<F> {
    let (life, core) = (app.state::<Arc<Life>>().inner().clone(), core.clone());
    let kept = life.keeps();
    if life.asleep().is_some() {
        core.device_sync_wake();
    }
    async move {
        meanwhile.await;
        drop(kept);
        // Its user may have come and gone since.
        if let Some(turn) = life.asleep() {
            falls_asleep(&life, &core, turn, LAST_WORDS).await;
        }
    }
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
    fn the_sync_stays_open_off_the_screen_for_whoever_needs_it() {
        let did = RefCell::new(vec![]);
        let act = |what: &'static str| did.borrow_mut().push(what);
        let life = Arc::new(Life::default());
        let falls_asleep = || life.falls_asleep(life.asleep().unwrap(), || act("sleep"), || act("wake"));
        assert!(life.is_open(), "on the screen");

        // An answer is waited for, and the system asks for a look at the computer meanwhile.
        life.becomes(false);
        assert!(!life.is_open());
        let (answer, look) = (life.keeps(), life.keeps());
        assert!(life.is_open());
        falls_asleep();
        drop(look);
        falls_asleep();
        assert!(did.take().is_empty(), "the answer is still waited for");
        // The user came and went meanwhile.
        life.becomes(true);
        life.becomes(false);
        drop(answer);
        falls_asleep();
        assert_eq!(did.take(), ["sleep"]);

        // Asked for while the app was falling asleep: what opened the sync came too early.
        let kept = RefCell::new(None);
        let sleeps = || {
            act("sleep");
            kept.replace(Some(life.keeps()));
        };
        life.falls_asleep(life.asleep().unwrap(), sleeps, || act("wake"));
        assert_eq!(did.take(), ["sleep", "wake"]);
        drop(kept.take());
        falls_asleep();
        assert_eq!(did.take(), ["sleep"]);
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
