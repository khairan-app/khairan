//! What the phone app asks of the system itself, in Swift (`ios/`) and Kotlin (`android/`): the
//! light or dark appearance, the share sheet, opening a file or a link, the calendar, the settings
//! of the app. The page never calls it: the app does, from its own commands.
//!
//! On a computer, where the app's logic is only tested, every call answers [`Unavailable`].

use khairan_protocol::CalendarEvent;
use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_phone);

/// Light, dark, or as the system says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    System,
    Light,
    Dark,
}

#[derive(Debug, Deserialize)]
struct TextScale {
    scale: f64,
}

#[derive(Debug, Deserialize)]
struct Saved {
    saved: bool,
}

/// The phone's calendar as the system gives it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PhoneCalendar {
    /// `granted`, `denied` or `unknown` (never asked).
    pub state: String,
    #[serde(default)]
    pub events: Vec<CalendarEvent>,
}

/// The system could not do it, or there is no phone here.
#[derive(Debug)]
pub struct Unavailable(String);

/// What the native side answers when no app of the phone does what is asked.
const NO_APP: &str = "no app opens it";

impl Unavailable {
    #[must_use]
    pub fn no_app(&self) -> bool {
        self.0.contains(NO_APP)
    }
}

impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unavailable {}

/// The native side of the app.
#[derive(Debug)]
pub struct Phone<R: Runtime> {
    #[cfg(mobile)]
    native: tauri::plugin::PluginHandle<R>,
    #[cfg(not(mobile))]
    _app: std::marker::PhantomData<fn() -> R>,
}

impl<R: Runtime> Phone<R> {
    #[cfg(mobile)]
    async fn ask<T: serde::de::DeserializeOwned>(&self, command: &str, payload: impl Serialize) -> Result<T, Unavailable> {
        self.native.run_mobile_plugin_async(command, payload).await.map_err(|e| Unavailable(e.to_string()))
    }

    #[cfg(not(mobile))]
    #[expect(clippy::unused_async, reason = "same signature as on a phone")]
    async fn ask<T: serde::de::DeserializeOwned>(&self, command: &str, _payload: impl Serialize) -> Result<T, Unavailable> {
        Err(Unavailable(format!("{command}: not a phone")))
    }

    async fn tell(&self, command: &str, payload: impl Serialize) -> Result<(), Unavailable> {
        self.ask::<serde_json::Value>(command, payload).await.map(|_| ())
    }

    /// Keeps the folder out of the system's backups and encrypted until the phone is first
    /// unlocked (iOS; on Android the manifest and the system do both).
    pub async fn protect_folder(&self, path: &str) -> Result<(), Unavailable> {
        self.tell("protectFolder", serde_json::json!({ "path": path })).await
    }

    pub async fn set_appearance(&self, mode: Appearance) -> Result<(), Unavailable> {
        self.tell("setAppearance", serde_json::json!({ "mode": mode })).await
    }

    /// While `on`, the system's list of open apps shows nothing of the screen.
    pub async fn hide_in_switcher(&self, on: bool) -> Result<(), Unavailable> {
        self.tell("hideInSwitcher", serde_json::json!({ "on": on })).await
    }

    /// Opens the share sheet on a text.
    pub async fn share_text(&self, title: &str, text: &str) -> Result<(), Unavailable> {
        self.tell("shareText", serde_json::json!({ "title": title, "text": text })).await
    }

    /// The size of the system's text: 1 as the phone was sold, up to about 3.
    pub async fn text_scale(&self) -> Result<f64, Unavailable> {
        self.ask::<TextScale>("textScale", serde_json::json!({})).await.map(|t| t.scale)
    }

    /// Makes a PDF of `html`, a whole page that loads nothing from outside, and gives it to the
    /// share sheet (iOS) or to the print screen, which saves it (Android).
    pub async fn share_pdf(&self, title: &str, html: &str) -> Result<(), Unavailable> {
        self.tell("sharePdf", serde_json::json!({ "title": title, "html": html })).await
    }

    /// Puts the app behind the home screen (Android's back, when there is nothing left to leave).
    pub async fn leave_app(&self) -> Result<(), Unavailable> {
        self.tell("leaveApp", serde_json::json!({})).await
    }

    /// Shows a file of the app with the system's viewer.
    pub async fn open_file(&self, path: &str) -> Result<(), Unavailable> {
        self.tell("openFile", serde_json::json!({ "path": path })).await
    }

    /// Opens the share sheet on a file of the app.
    pub async fn share_file(&self, path: &str) -> Result<(), Unavailable> {
        self.tell("shareFile", serde_json::json!({ "path": path })).await
    }

    /// Android: copies a file of the app where the user says, in the system's own window. Whether they did.
    pub async fn save_file(&self, path: &str) -> Result<bool, Unavailable> {
        self.ask::<Saved>("saveFile", serde_json::json!({ "path": path })).await.map(|s| s.saved)
    }

    /// Opens a web or mail address outside the app.
    pub async fn open_url(&self, url: &str) -> Result<(), Unavailable> {
        self.tell("openUrl", serde_json::json!({ "url": url })).await
    }

    /// Opens this app's page in the system's settings.
    pub async fn open_settings(&self) -> Result<(), Unavailable> {
        self.tell("openSettings", serde_json::json!({})).await
    }

    /// The events of the coming `days`. `ask`: shows the system's question when it was never asked.
    pub async fn calendar(&self, ask: bool, days: u32) -> Result<PhoneCalendar, Unavailable> {
        self.ask("calendar", serde_json::json!({ "ask": ask, "days": days })).await
    }
}

/// Reaches the native side from the app.
pub trait PhoneExt<R: Runtime> {
    fn phone(&self) -> &Phone<R>;
}

impl<R: Runtime, T: Manager<R>> PhoneExt<R> for T {
    fn phone(&self) -> &Phone<R> {
        self.state::<Phone<R>>().inner()
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("phone")
        .setup(|app, _api| {
            #[cfg(target_os = "android")]
            app.manage(Phone { native: _api.register_android_plugin("app.khairan.phone", "PhonePlugin")? });
            #[cfg(target_os = "ios")]
            app.manage(Phone { native: _api.register_ios_plugin(init_plugin_phone)? });
            #[cfg(not(mobile))]
            app.manage(Phone::<R> { _app: std::marker::PhantomData });
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_native_calendar_is_read_as_a_sidecars() {
        let json = r#"{"state":"granted","events":[{"id":"a","title":"Point Cygne","start":"2026-12-24T14:00:00+01:00","end":"2026-12-24T14:30:00+01:00"}]}"#;
        let c: PhoneCalendar = serde_json::from_str(json).unwrap();
        assert_eq!((c.state.as_str(), c.events[0].title.as_str(), c.events[0].all_day), ("granted", "Point Cygne", false));
        let refused: PhoneCalendar = serde_json::from_str(r#"{"state":"denied"}"#).unwrap();
        assert!(refused.events.is_empty());
    }

    #[test]
    fn a_file_no_app_reads_is_told_apart() {
        assert!(Unavailable(format!("plugin error: {NO_APP}")).no_app());
        assert!(!Unavailable("no screen".into()).no_app());
        for native in [include_str!("../android/src/main/java/PhonePlugin.kt"), include_str!("../ios/Sources/PhonePlugin.swift")] {
            assert!(native.contains(NO_APP));
        }
    }

    #[test]
    fn the_appearance_has_the_names_of_the_native_side() {
        assert_eq!(
            serde_json::to_value([Appearance::System, Appearance::Light, Appearance::Dark]).unwrap(),
            serde_json::json!(["system", "light", "dark"])
        );
    }
}
