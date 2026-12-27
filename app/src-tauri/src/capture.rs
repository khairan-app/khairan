//! Quick capture (#1179): a small window over the current app to write a note, opened by the
//! `capture` shortcut, `khairan-app --capture` and the menu bar panel. The page is
//! `capture.html` (`Capture.svelte`); what it may call is `window_commands::CAPTURE`.
//!
//! The window is shown only once its page says the field can receive keys ([`ready`]): keys typed
//! while it is loading would be lost.
//!
//! Focus, on macOS: showing it activates Khairan, so the app in front before is remembered and
//! activated again when the window closes ([`app_to_return_to`]). Linux and Windows leave the
//! focus to the window manager (`docs/contracts.md` §5).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

pub(crate) const LABEL: &str = "capture";
/// A page that never says it is ready is shown anyway after this long.
const READY_TIMEOUT: Duration = Duration::from_secs(3);
/// After the window loses the focus, how long before reading which app took it.
const BLUR_SETTLE: Duration = Duration::from_millis(200);

/// The page of the current window said its field can receive keys.
static READY: AtomicBool = AtomicBool::new(false);
/// When the window was asked for, until it is shown.
static REQUESTED: Mutex<Option<Instant>> = Mutex::new(None);
/// The app to give the focus back to when the window closes (process id).
static PREVIOUS: Mutex<Option<i32>> = Mutex::new(None);
/// The app in front when the menu bar panel was shown: opening from the panel, Khairan is in front.
static BEFORE_PANEL: Mutex<Option<i32>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What pressing the shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Press {
    Open,
    Focus,
    Close,
}

fn on_press(visible: bool, focused: bool) -> Press {
    match (visible, focused) {
        (false, _) => Press::Open,
        (true, false) => Press::Focus,
        (true, true) => Press::Close,
    }
}

/// `frontmost` when it is an app other than Khairan (`own`).
fn other_app(frontmost: Option<i32>, own: i32) -> Option<i32> {
    frontmost.filter(|p| *p != own)
}

/// The app to activate when the window closes: the one remembered, only while Khairan still has
/// the focus. A user who moved to another app meanwhile stays there.
fn app_to_return_to(previous: Option<i32>, frontmost: Option<i32>, own: i32) -> Option<i32> {
    if frontmost != Some(own) {
        return None;
    }
    other_app(previous, own)
}

/// Top-left corner (physical pixels) of a window of size `window` on the screen at `origin`:
/// centred, a bit above the middle.
fn position(origin: (f64, f64), screen: (f64, f64), window: (f64, f64)) -> (f64, f64) {
    let x = origin.0 + ((screen.0 - window.0) / 2.0).max(0.0);
    let y = origin.1 + ((screen.1 - window.1) * 0.35).max(0.0);
    (x, y)
}

fn own_pid() -> i32 {
    i32::try_from(std::process::id()).unwrap_or(-1)
}

fn on_main_thread(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || f(&handle)) {
        tracing::warn!("capture: {e}");
    }
}

/// The shortcut or `--capture`: opens the window, gives it the focus back, or closes it.
pub(crate) fn shortcut(app: &AppHandle) {
    on_main_thread(app, |app| {
        let w = app.get_webview_window(LABEL);
        let visible = w.as_ref().is_some_and(|w| w.is_visible().unwrap_or(false));
        let focused = w.as_ref().is_some_and(|w| w.is_focused().unwrap_or(false));
        match on_press(visible, focused) {
            Press::Open => {
                // With the panel open, Khairan is in front: the app it was opened over.
                let panel = app.get_webview_window("tray").is_some_and(|w| w.is_visible().unwrap_or(false));
                let before_panel = panel.then(|| *lock(&BEFORE_PANEL)).flatten();
                show(app, other_app(native::frontmost(), own_pid()).or(before_panel));
            }
            Press::Focus => focus(app),
            Press::Close => close_now(app),
        }
    });
}

/// The menu bar panel's or menu's « Écrire une note »: never closes.
pub(crate) fn open(app: &AppHandle, from_panel: bool) {
    on_main_thread(app, move |app| {
        let previous = if from_panel { *lock(&BEFORE_PANEL) } else { other_app(native::frontmost(), own_pid()) };
        match app.get_webview_window(LABEL) {
            Some(w) if w.is_visible().unwrap_or(false) => focus(app),
            _ => show(app, previous),
        }
    });
}

/// The menu bar panel is about to be shown.
pub(crate) fn remember_before_panel() {
    *lock(&BEFORE_PANEL) = other_app(native::frontmost(), own_pid());
}

/// Gives the focus to the window already on screen.
fn focus(app: &AppHandle) {
    if let Some(other) = other_app(native::frontmost(), own_pid()) {
        *lock(&PREVIOUS) = Some(other);
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_focus();
    }
}

/// Shows the window, creating it first if needed, and remembers `previous`.
fn show(app: &AppHandle, previous: Option<i32>) {
    // The first-run wizard first: the main window, which shows it.
    if !crate::tray::onboarded(app) {
        crate::tray::show_main(app, None);
        return;
    }
    *lock(&PREVIOUS) = previous;
    let asked = Instant::now();
    let Some((w, created)) = crate::windows::get_or_create(app, LABEL, None) else { return };
    if created {
        READY.store(false, Ordering::SeqCst);
        // Above the other windows, on every Space and over full-screen apps.
        #[cfg(target_os = "macos")]
        crate::island::raise(&w);
    }
    lock(&REQUESTED).get_or_insert(asked);
    if READY.load(Ordering::SeqCst) {
        present(app, &w);
    } else if created {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(READY_TIMEOUT).await;
            on_main_thread(&app, |app| {
                if !READY.load(Ordering::SeqCst) {
                    tracing::warn!("capture: the page did not say it was ready, shown anyway");
                    ready_now(app);
                }
            });
        });
    }
}

/// The page's field can receive keys.
pub(crate) fn ready(app: &AppHandle) {
    on_main_thread(app, ready_now);
}

fn ready_now(app: &AppHandle) {
    READY.store(true, Ordering::SeqCst);
    let asked = lock(&REQUESTED).is_some();
    if asked && let Some(w) = app.get_webview_window(LABEL) {
        present(app, &w);
    }
}

/// Places the window, tells its page it is shown, and shows it.
fn present(app: &AppHandle, w: &WebviewWindow) {
    place(app, w);
    let _ = app.emit_to(LABEL, "steno://navigate", khairan_core::events::Navigate { route: "/capture".into() });
    let _ = w.show();
    let _ = w.set_focus();
    if let Some(asked) = lock(&REQUESTED).take() {
        tracing::info!("capture: shown after {} ms", asked.elapsed().as_millis());
    }
}

/// On the screen under the pointer. Not remembered: computed at each opening.
fn place(app: &AppHandle, w: &WebviewWindow) {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| w.current_monitor().ok().flatten());
    let (Some(m), Some(declared)) = (monitor, app.config().app.windows.iter().find(|w| w.label == LABEL)) else {
        let _ = w.center();
        return;
    };
    let scale = m.scale_factor();
    let (x, y) = position(
        (f64::from(m.position().x), f64::from(m.position().y)),
        (f64::from(m.size().width), f64::from(m.size().height)),
        (declared.width * scale, declared.height * scale),
    );
    let _ = w.set_position(PhysicalPosition::new(x, y));
}

/// Escape, a save, closing the window: hides it and gives the focus back. The text not saved
/// stays in the page's storage.
pub(crate) fn close(app: &AppHandle) {
    on_main_thread(app, close_now);
}

fn close_now(app: &AppHandle) {
    // Before hiding: hiding the key window would let AppKit pick another of Khairan's windows.
    if let Some(pid) = app_to_return_to(*lock(&PREVIOUS), native::frontmost(), own_pid()) {
        native::activate(pid);
    }
    *lock(&REQUESTED) = None;
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.hide();
        let _ = app.emit_to(LABEL, "steno://navigate", khairan_core::events::Navigate { route: "/capture/closed".into() });
    }
}

/// The window lost the focus and stays open: the app the user went to is the one to return to.
pub(crate) fn lost_focus(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(BLUR_SETTLE).await;
        on_main_thread(&app, |app| {
            let visible = app.get_webview_window(LABEL).is_some_and(|w| w.is_visible().unwrap_or(false));
            if visible && let Some(other) = other_app(native::frontmost(), own_pid()) {
                *lock(&PREVIOUS) = Some(other);
            }
        });
    });
}

#[cfg(target_os = "macos")]
mod native {
    use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
    use objc2_foundation::MainThreadMarker;

    /// Process id of the app in front.
    pub(super) fn frontmost() -> Option<i32> {
        NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier())
    }

    /// Brings the app `pid` back in front.
    pub(super) fn activate(pid: i32) {
        let Some(other) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else { return };
        // macOS 14: an active app hands the activation over before the other one takes it.
        if let Some(mtm) = MainThreadMarker::new() {
            NSApplication::sharedApplication(mtm).yieldActivationToApplication(&other);
        }
        other.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

#[cfg(not(target_os = "macos"))]
mod native {
    pub(super) fn frontmost() -> Option<i32> {
        None
    }

    pub(super) fn activate(_pid: i32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_opens_then_focuses_then_closes() {
        assert_eq!(on_press(false, false), Press::Open);
        assert_eq!(on_press(false, true), Press::Open, "a hidden window is opened");
        assert_eq!(on_press(true, false), Press::Focus);
        assert_eq!(on_press(true, true), Press::Close);
    }

    const ME: i32 = 10;
    const EDITOR: i32 = 20;
    const BROWSER: i32 = 30;

    #[test]
    fn only_another_app_is_remembered() {
        assert_eq!(other_app(Some(EDITOR), ME), Some(EDITOR));
        assert_eq!(other_app(Some(ME), ME), None, "the user was in Khairan");
        assert_eq!(other_app(None, ME), None);
    }

    #[test]
    fn closing_gives_the_focus_back_only_while_khairan_has_it() {
        assert_eq!(app_to_return_to(Some(EDITOR), Some(ME), ME), Some(EDITOR));
        assert_eq!(app_to_return_to(Some(EDITOR), Some(BROWSER), ME), None, "the user moved to another app");
        assert_eq!(app_to_return_to(Some(EDITOR), Some(EDITOR), ME), None, "already there");
        assert_eq!(app_to_return_to(None, Some(ME), ME), None, "nothing to give back");
        assert_eq!(app_to_return_to(Some(ME), Some(ME), ME), None);
        assert_eq!(app_to_return_to(Some(EDITOR), None, ME), None, "unknown: nothing is moved");
    }

    #[test]
    fn centred_a_bit_above_the_middle_of_the_screen() {
        // A 1440×900 screen at the origin.
        let (x, y) = position((0.0, 0.0), (1440.0, 900.0), (440.0, 300.0));
        assert_eq!(x, 500.0);
        assert!(y > 0.0 && y < (900.0 - 300.0) / 2.0, "{y}");
        // A second screen to the left: its origin is negative.
        assert_eq!(position((-1920.0, 0.0), (1920.0, 1080.0), (440.0, 300.0)).0, -1180.0);
        // A screen smaller than the window: its top-left corner stays on it.
        assert_eq!(position((100.0, 50.0), (300.0, 200.0), (440.0, 300.0)), (100.0, 50.0));
    }

    /// The window is declared as the module says: created on demand, frameless, on top, out of the
    /// task bar and of screen sharing.
    #[test]
    fn the_window_is_declared_for_quick_capture() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let w = conf["app"]["windows"].as_array().unwrap().iter().find(|w| w["label"] == LABEL).unwrap();
        assert_eq!(w["url"], "capture.html");
        for (key, value) in [
            ("create", false),
            ("visible", false),
            ("decorations", false),
            ("resizable", false),
            ("alwaysOnTop", true),
            ("skipTaskbar", true),
            ("contentProtected", true),
        ] {
            assert_eq!(w[key], value, "{key}");
        }
    }
}
