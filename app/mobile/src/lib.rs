//! Khairan on a phone: the interface of `app/ui` (`mobile.html`) over the same core as the computer.
//!
//! The page asks the core through one command, `core_call`, which accepts only the commands listed
//! in [`commands::ALLOWED`]. What the system does (share sheet, calendar, appearance) goes through
//! the `khairan-phone` plugin.

#[cfg(any(mobile, test))]
mod asked;
mod code;
pub mod commands;
#[cfg(all(feature = "demo", any(mobile, test)))]
mod demo;
pub mod files;
#[cfg(any(mobile, test))]
mod ground;
#[cfg(any(mobile, test))]
mod intake;
#[cfg(any(mobile, test))]
mod life;
#[cfg(any(mobile, test))]
mod outside;
#[cfg(any(mobile, test))]
mod photo;
#[cfg(any(mobile, test))]
mod recording;
#[cfg(any(mobile, test))]
mod reminders;
#[cfg(any(mobile, test))]
mod shared;
#[cfg(any(mobile, test))]
mod speech;
#[cfg(mobile)]
mod start;
pub mod started;
#[cfg(any(mobile, test))]
mod takeout;
#[cfg(test)]
mod testing;
#[cfg(any(mobile, test))]
mod widgets;
#[cfg(any(mobile, test))]
mod wrist;

/// The app, started by the native projects (`gen/apple`, `gen/android`).
#[cfg(mobile)]
#[tauri::mobile_entry_point]
pub fn run() {
    start::run();
}
