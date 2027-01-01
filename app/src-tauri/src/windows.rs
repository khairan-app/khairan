//! Webview windows exist only while they are used. Each webview is a WebKit process holding a
//! whole copy of the interface, and a hidden window keeps it: after a day of meetings, the hidden
//! main window and menu bar panel held over 500 MB (`docs/spikes.md`, S5).
//!
//! - The main window, the menu bar panel and the quick capture window are declared in `tauri.conf.json` with
//!   `"create": false` and created from that declaration the first time they are shown
//!   ([`get_or_create`]). The island creates its own window when it first shows (`island.rs`).
//! - A window that stays hidden for [`IDLE`] is destroyed ([`start_sweeping`]), and created again
//!   the next time it is needed. A minimised main window is not hidden: it stays. So does one
//!   whose page has unsaved changes ([`set_unsaved_changes`]): destroying it would lose them.
//! - The app keeps running with no window at all: `RunEvent::ExitRequested` without an exit code
//!   is prevented in `lib.rs`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::utils::config::WindowConfig;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// How long a window may stay hidden before it is destroyed. Long enough that closing the main
/// window and opening it again soon after is instant, and that a question typed in the panel
/// survives a short trip to another app.
pub(crate) const IDLE: Duration = Duration::from_secs(5 * 60);
/// How often hidden windows are checked.
const SWEEP: Duration = Duration::from_secs(30);
/// The windows created on demand and destroyed when left hidden.
const ON_DEMAND: [&str; 4] = ["main", "tray", crate::island::LABEL, crate::capture::LABEL];

/// Since when each window of [`ON_DEMAND`] has been hidden, as last seen by the sweep.
static HIDDEN_SINCE: Mutex<[Option<Instant>; ON_DEMAND.len()]> = Mutex::new([None; ON_DEMAND.len()]);

/// Whether the main window's page last said it has unsaved changes.
static MAIN_UNSAVED: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_unsaved_changes(on: bool) {
    MAIN_UNSAVED.store(on, Ordering::Relaxed);
}

/// Given to what runs in a turn of the event loop of its own ([`in_its_own_turn`]): making a window takes it.
pub(crate) struct Turn(());

/// Runs `f`, which makes or shows a window, on the main thread.
///
/// On Windows, in a turn of the event loop of its own, even when the caller is on the main thread: WebView2 cannot
/// make a window inside one of its own calls (a synchronous command), and the app freezes for good. Seen on Windows
/// Server 2025, from the quick panel, once the window it opens had been destroyed. Sent from another thread, `f`
/// waits for its turn in the loop's queue.
pub(crate) fn in_its_own_turn(app: &AppHandle, f: impl FnOnce(&AppHandle, &Turn) + Send + 'static) {
    let handle = app.clone();
    let send = move || {
        if let Err(e) = handle.clone().run_on_main_thread(move || f(&handle, &Turn(()))) {
            tracing::warn!("window: {e}");
        }
    };
    if cfg!(windows) {
        tauri::async_runtime::spawn(async move { send() });
    } else {
        send();
    }
}

/// The window `label` declared in `tauri.conf.json`, created hidden when it does not exist.
/// `route` (`/settings`, `/meetings/<id>?tab=report`…) replaces the declared URL's route when the
/// window is created: an event sent to a page that is still loading would be lost. Returns the
/// window and whether it was just created.
pub(crate) fn get_or_create(app: &AppHandle, label: &str, route: Option<&str>, _turn: &Turn) -> Option<(WebviewWindow, bool)> {
    if let Some(w) = app.get_webview_window(label) {
        return Some((w, false));
    }
    let Some(declared) = app.config().app.windows.iter().find(|w| w.label == label) else {
        tracing::warn!("window `{label}` is not declared in tauri.conf.json");
        return None;
    };
    let mut config = as_made(declared, crate::screens::text_scale());
    if let Some(r) = route {
        config.url = WebviewUrl::App(page_with_route(r).into());
    }
    match WebviewWindowBuilder::from_config(app, &config).and_then(|b| b.build()) {
        Ok(w) => {
            tracing::info!("window `{label}` created");
            #[cfg(windows)]
            {
                crate::page_ended::watch(&w);
                crate::downloads_panel::close_once_left(&w);
                // The engine starts with the first window. Later, this would take away the pages that another one goes back to.
                if app.webview_windows().len() == 1 {
                    crate::engine_memory::forget_at_start(&w);
                }
            }
            crate::app_icon::apply_to_new_window(app, &w);
            // A new page has nothing to save, whatever a previous one said last.
            if label == "main" {
                set_unsaved_changes(false);
                #[cfg(windows)]
                crate::title_bar::dress(&w);
            }
            Some((w, true))
        }
        Err(e) => {
            tracing::warn!("window `{label}`: {e}");
            None
        }
    }
}

/// What WebView2 is started with: what wry asks of it by itself, which this replaces, and to send Microsoft no report of a page that
/// crashed. WebView2 has an option for it (`IsCustomCrashReportingEnabled`), which wry does not give: it puts this same switch.
const ENGINE_ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
    --autoplay-policy=no-user-gesture-required --edge-webview-disable-crash-reporting=1";

/// A declared window as it is made: as much larger as its page is drawn when the text of the system is (`screens::text_scale`), and
/// with an engine that neither remembers what is typed nor sends the reports of its crashes (`engine_memory.rs`).
fn as_made(declared: &WindowConfig, text: f64) -> WindowConfig {
    WindowConfig {
        width: declared.width * text,
        height: declared.height * text,
        general_autofill_enabled: false,
        additional_browser_args: Some(ENGINE_ARGUMENTS.to_owned()),
        ..declared.clone()
    }
}

/// How long a window that was destroyed may take to be gone: until then, no other one takes its name.
#[cfg(windows)]
const GONE: Duration = Duration::from_secs(10);

/// Destroys a window that will never have its page again (`page_ended.rs`): it is made again the next time it is shown. The main
/// one, when it was open and `at_once`, is made again now, where it was.
#[cfg(windows)]
pub(crate) fn make_again(app: &AppHandle, w: &WebviewWindow, at_once: bool) {
    let open = at_once && w.label() == "main" && w.is_visible().unwrap_or(false);
    let (size, place) = (w.inner_size(), w.outer_position());
    let (maximized, minimized) = (w.is_maximized().unwrap_or(false), w.is_minimized().unwrap_or(false));
    let front = has_keyboard(w);
    if let Err(e) = w.destroy() {
        tracing::warn!("window `{}`: {e}", w.label());
    }
    if !open {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let asked = Instant::now();
        while app.get_webview_window("main").is_some() && asked.elapsed() < GONE {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // Windows may end the pages just before it says that the session ends.
        tokio::time::sleep(Duration::from_millis(500)).await;
        in_its_own_turn(&app, move |app, turn| {
            if crate::page_ended::session_ends() {
                return;
            }
            let route = if crate::tray::onboarded(app) { None } else { Some("/onboarding") };
            let Some((w, true)) = get_or_create(app, "main", route, turn) else { return };
            let show = || drop(w.show());
            match (size, place) {
                // In the task bar: Tauri then tells neither, nor whether it filled its screen, and this one opens from there at
                // its first size. Shown before it is put there, it would come in front of what the user does.
                _ if minimized => {
                    let _ = w.minimize();
                    show();
                }
                (Ok(size), Ok(place)) if !maximized => crate::screens::as_it_was(&w, size, place, show),
                (_, place) => {
                    // It fills the screen that it is on.
                    if let Ok(place) = place {
                        let _ = w.set_position(place);
                        let _ = w.center();
                    }
                    if maximized {
                        let _ = w.maximize();
                    }
                    show();
                }
            }
            if front {
                give_focus(&w);
            }
        });
    });
}

/// The size of the window `label` in the interface's pixels, as `tauri.conf.json` declares it.
pub(crate) fn declared_size(app: &AppHandle, label: &str) -> Option<(f64, f64)> {
    app.config().app.windows.iter().find(|w| w.label == label).map(|w| (w.width, w.height))
}

/// The window of Khairan that has the keyboard, as each says it ([`keyboard`]).
static KEYBOARD: Mutex<Option<String>> = Mutex::new(None);
/// On Windows, what a window lost and has again after this long, it never lost.
const FOCUS_RETURNS: Duration = Duration::from_millis(150);

/// A window has the keyboard (`got`), or no longer has it.
pub(crate) fn keyboard(label: &str, got: bool) {
    let mut has = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
    *has = moved(has.take(), label, got);
}

/// The window that has the keyboard, once `label` said that it has it, or lost it.
fn moved(has: Option<String>, label: &str, got: bool) -> Option<String> {
    if got { Some(label.to_owned()) } else { has.filter(|w| w != label) }
}

/// Whether the window has the keyboard. On Windows, `is_focused` answers no while its page has it.
pub(crate) fn has_keyboard(w: &WebviewWindow) -> bool {
    if cfg!(windows) {
        KEYBOARD.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(w.label())
    } else {
        w.is_focused().unwrap_or(false)
    }
}

/// The window `label` lost the keyboard: it is hidden, the user went elsewhere.
///
/// Windows says so of a window that has just been shown too: its page has the keyboard, then the window around it,
/// then the page again. Hidden at once, it would never be seen.
pub(crate) fn hide_when_left(app: &AppHandle, label: &'static str) {
    let hide = move |app: &AppHandle| {
        if let Some(w) = app.get_webview_window(label)
            && !(cfg!(windows) && has_keyboard(&w))
        {
            let _ = w.hide();
        }
    };
    if !cfg!(windows) {
        return hide(app);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FOCUS_RETURNS).await;
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || hide(&handle));
    });
}

/// The window that asked for the keyboard last, until a window of Khairan has it.
static WANTS_FOCUS: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// How long after a window was shown another one that gets the keyboard has it by mistake.
const FOCUS_SETTLES: Duration = Duration::from_millis(500);

/// Shows a window opened over another app and gives it the keyboard.
pub(crate) fn show_with_focus(w: &WebviewWindow) {
    let _ = w.show();
    give_focus(w);
}

/// Gives the keyboard to a window on screen, from another app or not.
pub(crate) fn give_focus(w: &WebviewWindow) {
    *WANTS_FOCUS.lock().unwrap_or_else(|e| e.into_inner()) = Some((w.label().to_owned(), Instant::now()));
    let _ = w.set_focus();
}

/// A window of Khairan has the keyboard. When macOS activates an app, it gives it to the main
/// window if the one that asked is on another screen: it goes back to that one.
pub(crate) fn focused(app: &AppHandle, label: &str) {
    let wanted = WANTS_FOCUS.lock().unwrap_or_else(|e| e.into_inner()).take();
    if cfg!(target_os = "macos")
        && let Some(other) = taken_from(wanted, label, Instant::now())
        && let Some(w) = app.get_webview_window(&other)
        && w.is_visible().unwrap_or(false)
    {
        let _ = w.set_focus();
    }
}

/// The window that asked for the keyboard just before `label` got it instead.
fn taken_from(wanted: Option<(String, Instant)>, label: &str, now: Instant) -> Option<String> {
    wanted.filter(|(w, asked)| w != label && now.duration_since(*asked) < FOCUS_SETTLES).map(|(w, _)| w)
}

/// The interface's page opened at `route` (hash routing, `app/ui/src/lib/router.svelte.ts`).
fn page_with_route(route: &str) -> String {
    format!("index.html#{route}")
}

/// Checks the windows every [`SWEEP`] and destroys those hidden for [`IDLE`]. The check runs on
/// the main thread, where windows are shown, so a window cannot be shown between the check and
/// its destruction.
pub(crate) fn start_sweeping(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(SWEEP).await;
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || sweep(&h, Instant::now()));
        }
    });
}

fn sweep(app: &AppHandle, now: Instant) {
    let mut since = HIDDEN_SINCE.lock().unwrap_or_else(|e| e.into_inner());
    for (label, since) in ON_DEMAND.iter().zip(since.iter_mut()) {
        let Some(w) = app.get_webview_window(label) else {
            *since = None;
            continue;
        };
        let island = *label == crate::island::LABEL;
        let visible = if island { crate::island::shown() } else { w.is_visible().unwrap_or(true) };
        let minimized = w.is_minimized().unwrap_or(false);
        let unsaved = *label == "main" && MAIN_UNSAVED.load(Ordering::Relaxed);
        if expired(since, unused(visible, minimized, unsaved), now) {
            tracing::info!("window `{label}` hidden for {} s: destroyed", IDLE.as_secs());
            if island {
                crate::island::before_destroy(&w);
            }
            if let Err(e) = w.destroy() {
                tracing::warn!("window `{label}`: {e}");
            }
        }
    }
}

/// Whether the delay before destroying a window runs. A minimised window is not visible for
/// AppKit, but the user expects it in the Dock.
fn unused(visible: bool, minimized: bool, unsaved: bool) -> bool {
    !visible && !minimized && !unsaved
}

/// Updates `since` (when the window was first seen hidden) and tells whether it has now been
/// hidden for [`IDLE`]; `since` is cleared when it is.
fn expired(since: &mut Option<Instant>, hidden: bool, now: Instant) -> bool {
    if !hidden {
        *since = None;
        return false;
    }
    let first_seen = *since.get_or_insert(now);
    if now.duration_since(first_seen) >= IDLE {
        *since = None;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destroyed_only_after_staying_hidden_for_the_whole_delay() {
        let t0 = Instant::now();
        let mut since = None;
        assert!(!expired(&mut since, true, t0), "first seen hidden");
        assert!(!expired(&mut since, true, t0 + IDLE - SWEEP));
        // Shown again in between: the delay starts over.
        assert!(!expired(&mut since, false, t0 + IDLE));
        assert_eq!(since, None);
        assert!(!expired(&mut since, true, t0 + IDLE + SWEEP));
        assert!(expired(&mut since, true, t0 + 2 * IDLE + SWEEP));
        assert_eq!(since, None, "a window created again starts with a fresh delay");
    }

    #[test]
    fn a_visible_window_is_never_destroyed() {
        let t0 = Instant::now();
        let mut since = None;
        for n in 0..100 {
            assert!(!expired(&mut since, false, t0 + n * IDLE));
        }
    }

    #[test]
    fn a_hidden_window_with_unsaved_changes_is_kept() {
        assert!(unused(false, false, false));
        assert!(!unused(false, false, true), "unsaved changes");
        assert!(!unused(true, false, false), "visible");
        assert!(!unused(false, true, false), "minimised");
    }

    #[test]
    fn the_quick_capture_window_is_destroyed_when_left_hidden() {
        assert!(ON_DEMAND.contains(&crate::capture::LABEL));
    }

    /// Tauri replaces the whole `app.windows` list by the one of `tauri.windows.conf.json`: a window
    /// missing there never opens on Windows, and what it says of a window is all that Windows reads.
    #[test]
    fn every_window_is_declared_for_windows_too() {
        /// What only macOS draws or has.
        const MACOS_ONLY: [&str; 7] =
            ["transparent", "shadow", "windowEffects", "titleBarStyle", "hiddenTitle", "visibleOnAllWorkspaces", "acceptFirstMouse"];
        let windows = |text: &str| -> Vec<serde_json::Value> {
            let conf: serde_json::Value = serde_json::from_str(text).unwrap();
            conf["app"]["windows"].as_array().unwrap().clone()
        };
        let on_windows = windows(include_str!("../tauri.windows.conf.json"));
        for w in windows(include_str!("../tauri.conf.json")) {
            let label = &w["label"];
            let same = on_windows.iter().find(|o| o["label"] == *label).unwrap_or_else(|| panic!("{label} is not declared for Windows"));
            for (key, value) in w.as_object().unwrap().iter().filter(|(k, _)| !MACOS_ONLY.contains(&k.as_str())) {
                assert_eq!(&same[key], value, "{label}: {key}");
            }
        }
        // A laptop's screen is often lower than the window (1280×720 at 150 %), and Windows would put its
        // bottom, where the wizard's buttons are, behind the task bar. macOS never does.
        let main = on_windows.iter().find(|w| w["label"] == "main").unwrap();
        assert_eq!((&main["preventOverflow"], &main["center"]), (&true.into(), &true.into()));
    }

    /// With the text of Windows half as large again, a window of 1200×780 showed 800×520 of its page: the lists of the notes and
    /// of the meetings lose their column below 680. The screen then limits it (`preventOverflow`).
    #[test]
    fn a_window_is_made_as_large_as_its_page_is_drawn() {
        let conf: tauri::Config = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let main = conf.app.windows.iter().find(|w| w.label == "main").unwrap();
        let size = |c: &WindowConfig| (c.width, c.height, c.min_width, c.min_height);
        assert_eq!(size(&as_made(main, 1.0)), size(main));
        // The smallest size stays: half of the screen holds the window, whatever the text.
        assert_eq!(size(&as_made(main, 1.5)), (1800.0, 1170.0, Some(860.0), Some(560.0)));
    }

    /// WebView2 is Edge: unless it is told otherwise, it writes on the disk what the fields of a page hold, to propose it again.
    #[test]
    fn the_engine_does_not_remember_what_is_typed_in_a_window() {
        let conf: tauri::Config = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        for declared in &conf.app.windows {
            assert!(!as_made(declared, 1.0).general_autofill_enabled, "{}", declared.label);
        }
    }

    /// The report of a page that crashed holds pieces of its memory, so maybe of a meeting. Every window asks the same of the
    /// engine, which they share: WebView2 refuses to make one that asks for something else.
    #[test]
    fn the_engine_does_not_send_the_reports_of_its_crashes() {
        let conf: tauri::Config = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        for declared in &conf.app.windows {
            let asked = as_made(declared, 1.0).additional_browser_args.unwrap_or_default();
            assert!(asked.contains("--edge-webview-disable-crash-reporting=1"), "{}: {asked}", declared.label);
            // What wry asks when it is told nothing.
            assert!(asked.contains("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection"), "{}: {asked}", declared.label);
            assert!(asked.contains("--autoplay-policy=no-user-gesture-required"), "{}: {asked}", declared.label);
        }
    }

    #[test]
    fn the_keyboard_goes_back_to_the_window_that_just_asked_for_it() {
        let t0 = Instant::now();
        let asked = || Some(("capture".to_owned(), t0));
        let soon = t0 + Duration::from_millis(20);
        assert_eq!(taken_from(asked(), "main", soon).as_deref(), Some("capture"));
        assert_eq!(taken_from(asked(), "capture", soon), None, "it has it");
        assert_eq!(taken_from(asked(), "main", t0 + FOCUS_SETTLES), None, "the user went to the main window");
        assert_eq!(taken_from(None, "main", soon), None);
    }

    /// What Windows said when the quick panel was shown (Windows Server 2025, WebView2): its page, the window, its
    /// page again, within 10 ms. The panel hid at the loss in the middle.
    #[test]
    fn a_window_just_shown_keeps_the_keyboard() {
        let shown = [("tray", true), ("tray", false), ("tray", true)];
        assert_eq!(keyboard_after(&shown).as_deref(), Some("tray"));
        assert_eq!(keyboard_after(&shown[..2]), None, "for good, the user is elsewhere");
        // The window that got it is told before or after the one that lost it.
        assert_eq!(keyboard_after(&[("tray", true), ("main", true), ("tray", false)]).as_deref(), Some("main"));
        assert_eq!(keyboard_after(&[("tray", true), ("tray", false), ("main", true)]).as_deref(), Some("main"));
    }

    fn keyboard_after(said: &[(&str, bool)]) -> Option<String> {
        said.iter().fold(None, |has, (label, got)| moved(has, label, *got))
    }

    #[test]
    fn the_route_goes_in_the_page_hash() {
        assert_eq!(page_with_route("/settings"), "index.html#/settings");
        assert_eq!(page_with_route("/meetings/m1?tab=requests&request=r1"), "index.html#/meetings/m1?tab=requests&request=r1");
    }
}
