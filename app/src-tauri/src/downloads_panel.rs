//! The panel of downloads that WebView2 opens over the page, closed once the user goes on.
//!
//! « Save as PDF », in the window where one prints, is a download for WebView2: it shows the file, with « Open file », in a panel
//! over the top right corner of the window. In Edge, a click elsewhere closes it. In an app it stayed there, over the menu of
//! the note or of the meeting, until its cross was clicked or Khairan was quit.

use tauri::WebviewWindow;
use webview2_com::FocusChangedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_9;
use windows_core::Interface as _;

/// From now on, closes the panel each time the page of this window, which has just been made, has the keyboard again.
#[expect(unsafe_code, reason = "Tauri does not know of this panel")]
pub(crate) fn close_once_left(window: &WebviewWindow) {
    let asked = window.with_webview(|page| {
        let back = FocusChangedEventHandler::create(Box::new(|page, _| {
            if let Some(page) = page {
                // SAFETY: WebView2 calls this on the thread that made the page, and gives `page` for this call.
                let page = unsafe { page.CoreWebView2() }?.cast::<ICoreWebView2_9>()?;
                // SAFETY: the same. Without a panel, it does nothing.
                unsafe { page.CloseDefaultDownloadDialog() }?;
            }
            Ok(())
        }));
        let mut token = 0;
        // SAFETY: Tauri runs this on the thread that made the page. `token` is valid for writes during this call, and WebView2
        // keeps a reference to `back`.
        if let Err(e) = unsafe { page.controller().add_GotFocus(&back, &mut token) } {
            tracing::warn!("window: the panel of downloads would stay open: {e}");
        }
    });
    if let Err(e) = asked {
        tracing::warn!("window: the panel of downloads would stay open: {e}");
    }
}
