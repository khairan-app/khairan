//! Khairan on a phone: the interface of `app/ui` (`mobile.html`) over the same core as the computer.
//!
//! The page asks the core through one command, `core_call`, which accepts only the commands listed
//! in [`commands::ALLOWED`]. What the system does (share sheet, calendar, appearance) goes through
//! the `khairan-phone` plugin.

#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), expect(dead_code, reason = "a computer only tests it"))]
mod asked;
mod code;
pub mod commands;
#[cfg(all(feature = "demo", any(mobile, test)))]
mod demo;
pub mod files;
#[cfg(any(mobile, test))]
mod life;
#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), expect(dead_code, reason = "a computer only tests it"))]
mod outside;
#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), expect(dead_code, reason = "a computer only tests it"))]
mod recording;
#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), expect(dead_code, reason = "a computer only tests it"))]
mod reminders;
#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), expect(dead_code, reason = "a computer only tests it"))]
mod speech;
#[cfg(mobile)]
mod start;
pub mod started;
#[cfg(test)]
mod testing;
#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), expect(dead_code, reason = "a computer only tests it"))]
mod widgets;
#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), expect(dead_code, reason = "a computer only tests it"))]
mod wrist;

/// The app, started by the native projects (`gen/apple`, `gen/android`).
#[cfg(mobile)]
#[tauri::mobile_entry_point]
pub fn run() {
    start::run();
}
