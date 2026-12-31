//! A window whose page has ended gets it back.
//!
//! On Windows, the pages are drawn by programs of WebView2, which may end by themselves: short of memory, stopped by an
//! antivirus, a graphics driver. WebView2 then shows an error in place of the page, or nothing at all, and leaves the rest
//! to the app (<https://learn.microsoft.com/microsoft-edge/webview2/concepts/process-related-events>). Closed and opened
//! again, the window stayed so until Khairan was quit. Listening goes on meanwhile: only the windows depend on them.

use std::time::{Duration, Instant};

/// How many times a window gets its page back in [`LATELY`]: one that ends each time it is drawn would flash for ever. It then
/// closes, and is a new one the next time it is opened.
const TIMES: usize = 3;
const LATELY: Duration = Duration::from_secs(60);

/// Whether the page that ended at `now` is given back, `before` being when those of the same window did.
fn comes_back(before: &mut Vec<Instant>, now: Instant) -> bool {
    before.retain(|ended| now.duration_since(*ended) < LATELY);
    before.push(now);
    before.len() <= TIMES
}

#[cfg(windows)]
pub(crate) use native::{session_ends, watch};

#[cfg(windows)]
mod native {
    use super::comes_back;
    use crate::windows::in_its_own_turn;
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    use std::time::Instant;
    use tauri::{AppHandle, Manager, WebviewWindow};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    };
    use webview2_com::ProcessFailedEventHandler;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

    /// When the pages of each window ended.
    static ENDED: LazyLock<Mutex<HashMap<String, Vec<Instant>>>> = LazyLock::new(Mutex::default);

    /// Hears of the page of this window, which has just been made, for as long as it lasts.
    #[expect(unsafe_code, reason = "Tauri does not tell that a page has ended on Windows")]
    pub(crate) fn watch(window: &WebviewWindow) {
        let (app, label, its) = (window.app_handle().clone(), window.label().to_owned(), handle(window));
        let asked = window.with_webview(move |page| {
            let told = ProcessFailedEventHandler::create(Box::new(move |_, what| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(what) = what {
                    // SAFETY: WebView2 gives `what` for this call, and `kind` is valid for writes during it.
                    unsafe { what.ProcessFailedKind(&mut kind) }?;
                    ended(&app, &label, its, kind);
                }
                Ok(())
            }));
            let mut token = 0;
            // SAFETY: Tauri runs this on the thread that made the page.
            let page = unsafe { page.controller().CoreWebView2() };
            // SAFETY: the same. `token` is valid for writes during this call, and WebView2 keeps a reference to `told`.
            if let Err(e) = page.and_then(|page| unsafe { page.add_ProcessFailed(&told, &mut token) }) {
                tracing::warn!("window: nothing would be known of a page that ends: {e}");
            }
        });
        if let Err(e) = asked {
            tracing::warn!("window: nothing would be known of a page that ends: {e}");
        }
    }

    /// Whether Windows is closing the session. It then ends what draws the pages in any order, and starts nothing any more: a
    /// window made there would hold Khairan, which still has to end its meeting.
    #[expect(unsafe_code, reason = "neither Tauri nor the standard library knows that the session ends")]
    pub(crate) fn session_ends() -> bool {
        // SAFETY: it takes a number.
        unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
    }

    /// What tells a window from the one that has its name after it.
    fn handle(window: &WebviewWindow) -> Option<isize> {
        window.hwnd().ok().map(|h| h.0 as isize)
    }

    /// What drew the page of the window `label` has ended. WebView2 tells it from inside a call of its own.
    fn ended(app: &AppHandle, label: &str, its: Option<isize>, kind: COREWEBVIEW2_PROCESS_FAILED_KIND) {
        // One program for all the pages, and one for this page. WebView2 starts the others again by itself.
        let every = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
        if session_ends() || !every && kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
            return;
        }
        let mut before = ENDED.lock().unwrap_or_else(|e| e.into_inner());
        let back = comes_back(before.entry(label.to_owned()).or_default(), Instant::now());
        let which = if every { "every page" } else { "its page" };
        tracing::warn!("window `{label}`: what draws {which} ended{}", if back { "" } else { ", too often to go on" });
        let label = label.to_owned();
        in_its_own_turn(app, move |app, _| {
            // Closed since, it may have been opened again: another one then has its name.
            if let Some(window) = app.get_webview_window(&label).filter(|w| handle(w) == its) {
                give_back(app, &window, every, back);
            }
        });
    }

    /// The page is loaded again where it was. Without the program of all of them, only a new window has one. One that is not
    /// given back goes with its window, which would show the error of WebView2 each time it is opened.
    fn give_back(app: &AppHandle, window: &WebviewWindow, every: bool, back: bool) {
        if window.label() == "main" {
            // What the page had not saved went with it, and nothing else would ever say so.
            crate::windows::set_unsaved_changes(false);
        }
        if every || !back || !window.is_visible().unwrap_or(false) {
            crate::windows::make_again(app, window, back);
        } else if let Err(e) = window.reload() {
            tracing::warn!("window `{}`: {e}", window.label());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_ends_each_time_is_left_after_a_while() {
        let start = Instant::now();
        let after = |s: u64| start + Duration::from_secs(s);
        let mut before = Vec::new();
        for s in [0, 2, 4] {
            assert!(comes_back(&mut before, after(s)), "{s} s");
        }
        assert!(!comes_back(&mut before, after(6)));
        assert!(!comes_back(&mut before, after(30)), "still too often");
        // An hour later, it is another story.
        assert!(comes_back(&mut before, after(3600)));
        assert_eq!(before.len(), 1);
    }
}
