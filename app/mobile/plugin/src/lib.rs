//! What the phone app asks of the system itself, in Swift (`ios/`) and Kotlin (`android/`): the
//! light or dark appearance, the share sheet, opening a file or a link, the calendar, the settings
//! of the app. The page never calls it: the app does, from its own commands.
//!
//! On a computer, where the app's logic is only tested, every call answers [`Unavailable`].

use khairan_protocol::CalendarEvent;
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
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

/// A part of the screen, in points of the page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Where the screen bends, and whether it is half open: on a table, or held like a book.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fold {
    #[serde(flatten)]
    pub area: Area,
    pub half: bool,
}

/// What a screen has that is not flat glass. `taken`: what iOS keeps for its clock and its camera. `keyboard`: up; the page
/// does not know it once it has changed size.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub fold: Option<Fold>,
    pub taken: Vec<Area>,
    pub keyboard: bool,
}

#[derive(Debug, Deserialize)]
struct TextScale {
    scale: f64,
}

#[derive(Debug, Deserialize)]
struct Transparency {
    less: bool,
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

/// What names this phone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ThisDevice {
    /// As the system calls it: the user's own name for it on Android, « iPhone » on an iPhone.
    pub name: Option<String>,
    /// Told to nobody: it tells a copy of the data on another phone.
    pub machine: Option<String>,
}

/// Whether the system lets the app do something: `granted`, `denied`, `unknown` (never asked), or `none`: this phone has
/// no camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Allowed {
    Granted,
    Denied,
    Unknown,
    None,
}

#[derive(Debug, Deserialize)]
struct State {
    state: Allowed,
}

/// What opening the microphone gave: `open`, `denied`, what else has it (`call`, `app`, `microphone`), or `failed`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MicrophoneAnswer {
    pub state: String,
    /// The system's own words.
    #[serde(default)]
    pub message: Option<String>,
}

/// Whether the phone's own engine can write a language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextState {
    Ready,
    /// The system still has to fetch the language.
    Missing,
    Unsupported,
}

/// A language the phone's own engine can write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextLanguage {
    pub code: String,
    /// The phone has it already.
    pub ready: bool,
}

/// What the phone has, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Room {
    /// What the app may still write. `None`: an iPhone does not always say.
    #[serde(default)]
    pub free: Option<u64>,
    /// The memory of the phone, all of it.
    pub memory: u64,
}

/// Where a download is, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Fetching {
    pub done: u64,
    /// 0: not known yet.
    pub total: u64,
    /// For a network it may use.
    pub waits: bool,
    /// The server did not answer, and is asked again later. Said by Android only.
    #[serde(default)]
    pub retries: bool,
}

/// Where a recording is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Recording,
    Paused,
    /// Being stopped.
    Closing,
    /// Its text is being written.
    Writing,
}

/// What shows of a recording outside the app, in the user's words. Nothing in it is confidential.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outside {
    pub stage: Stage,
    pub title: String,
    /// Stands for the title on a locked screen, for who hides there what is sensitive: it holds no name. Android only, as
    /// [`Notice::locked`] and [`Reminder::locked`].
    pub locked: String,
    pub line: String,
    /// Seconds recorded: the clock of [`Stage::Recording`] runs from there.
    pub recorded: f64,
    /// Of the text, 0 to 1.
    pub share: Option<f64>,
    /// Seconds of sound still to write.
    pub left: f64,
    /// The last levels heard, one a second, 0 to 100.
    pub bars: Vec<u8>,
    pub mark: String,
    pub pause: String,
    pub resume: String,
    pub stop: String,
    /// Said instead of the clock when the app no longer answers.
    pub gone: String,
    /// While something is recorded.
    pub ended: Option<Box<Ended>>,
}

/// What Android tells if it ends the app while it records: nothing of the app is left to choose the words then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ended {
    /// `{time}` is the hour of the last sound recorded.
    pub title: String,
    pub body: String,
    /// What a touch opens.
    pub meeting: String,
}

/// A notification about a meeting, which opens it once touched. The next one about the same takes its place.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Notice {
    pub title: String,
    /// All a locked screen says, for who hides there what is sensitive. It holds no name; empty, nothing is said.
    pub locked: String,
    pub body: String,
    /// The meeting, or `answer:<question>:<meeting>`.
    pub meeting: String,
    /// With the sound of the phone, also while Khairan is on the screen. On Android the user chooses which sound, or none, for
    /// all the notifications of the app.
    pub sound: bool,
    /// Never with a sound, unless the user chooses one: a meeting may be recorded meanwhile. Android only, an iPhone makes none
    /// without `sound`.
    pub quiet: bool,
    /// Seconds the system waits before it shows it, whatever becomes of the app. 0: now. iPhone only.
    pub after: u32,
    /// What the Dynamic Island opens on instead, while a meeting is recorded on a phone that is not locked. iPhone only.
    pub glimpse: Option<Glimpse>,
}

/// The beginning of an answer, which no notification says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Glimpse {
    pub text: String,
    /// When what it rests on was said, and by whom.
    pub said: Option<String>,
}

/// What a notification or a widget opens once touched. It starts nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opened {
    /// `meeting`, `before` (« Avant », for that meeting or the one of this hour), `recording`, `new`, `list`, `photo`, `note`,
    /// `notes`, `actions`, `today` or `calendar`.
    pub open: String,
    /// The meeting or the note, or what stands for it on a widget (`khairan_core::outside::Coming::key`) or in a
    /// [`Notice`].
    #[serde(default)]
    pub id: Option<String>,
}

/// The folder of what was shared with the app.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SharedFolder {
    /// Empty: the app was built without the right to share one (iPhone).
    pub path: std::path::PathBuf,
    /// Behind « Verrouiller Khairan » (Android): nothing is taken yet.
    pub locked: bool,
}

/// What the widgets show may no longer be true.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outdated {
    Ticks,
    Calendar,
}

/// What the user's watch says.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FromWrist {
    /// To be given back with the answer.
    pub which: i64,
    pub text: String,
    /// A piece of sound, to be taken away.
    pub file: Option<std::path::PathBuf>,
}

/// The user's watch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watch {
    /// As the system names it, when it does.
    pub name: Option<String>,
    /// Khairan is installed on it.
    pub app: bool,
    /// It is beside the phone now.
    pub near: bool,
}

/// A notification to come, that the system shows by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reminder {
    pub id: String,
    /// Milliseconds since 1970.
    pub at: i64,
    pub title: String,
    /// `{n}` as in `title`, and no name.
    pub locked: String,
    pub body: String,
}

/// Words, in seconds of the recording.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Word {
    pub t0: f64,
    pub t1: f64,
    pub text: String,
}

/// What an engine understood. Nothing will be added before `until`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TextHeard {
    pub words: Vec<Word>,
    pub until: f64,
}

/// Tells `then` what the native side sends, for as long as the app runs.
fn channel<T: serde::de::DeserializeOwned>(then: impl Fn(T) + Send + Sync + 'static) -> Channel<serde_json::Value> {
    Channel::new(move |sent| {
        if let InvokeResponseBody::Json(json) = sent {
            then(serde_json::from_str(&json)?);
        }
        Ok(())
    })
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

    /// While `on`, the clock and the icons at the top of the screen are drawn light, over a page that is dark there
    /// whatever the appearance. `buttons`: Android's own at the bottom too.
    pub async fn light_clock(&self, on: bool, buttons: bool) -> Result<(), Unavailable> {
        self.tell("lightClock", serde_json::json!({ "on": on, "buttons": buttons })).await
    }

    /// While `on`, the system's list of open apps shows nothing of the screen.
    pub async fn hide_in_switcher(&self, on: bool) -> Result<(), Unavailable> {
        self.tell("hideInSwitcher", serde_json::json!({ "on": on })).await
    }

    /// Android: whether « Verrouiller Khairan » is on.
    pub async fn lock_on(&self) -> Result<bool, Unavailable> {
        #[derive(Deserialize)]
        struct Lock {
            on: bool,
        }
        self.ask::<Lock>("lockOn", ()).await.map(|lock| lock.on)
    }

    /// Android: switches the lock, once the system's question is answered. `on`, `off`, or `no_code`: a phone with no code
    /// cannot have it.
    pub async fn set_lock(&self, on: bool) -> Result<String, Unavailable> {
        #[derive(Deserialize)]
        struct Lock {
            state: String,
        }
        self.ask::<Lock>("setLock", serde_json::json!({ "on": on })).await.map(|lock| lock.state)
    }

    /// Opens the share sheet on a text.
    pub async fn share_text(&self, title: &str, text: &str) -> Result<(), Unavailable> {
        self.tell("shareText", serde_json::json!({ "title": title, "text": text })).await
    }

    /// The size of the system's text: 1 as the phone was sold, up to about 3.
    pub async fn text_scale(&self) -> Result<f64, Unavailable> {
        self.ask::<TextScale>("textScale", serde_json::json!({})).await.map(|t| t.scale)
    }

    /// « Reduce Transparency » is on (iPhone).
    pub async fn less_transparency(&self) -> Result<bool, Unavailable> {
        self.ask::<Transparency>("lessTransparency", serde_json::json!({})).await.map(|t| t.less)
    }

    /// The fold of the screen, and what the system keeps of it.
    pub async fn screen_shape(&self) -> Result<Shape, Unavailable> {
        self.ask("screenShape", serde_json::json!({})).await
    }

    /// Brings the keyboard for the field of the page that has the focus. iOS keeps it by itself.
    pub async fn show_keyboard(&self) -> Result<(), Unavailable> {
        self.tell("showKeyboard", serde_json::json!({})).await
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

    /// Opens the share sheet on several files of the app at once.
    pub async fn share_files(&self, paths: &[String]) -> Result<(), Unavailable> {
        self.tell("shareFiles", serde_json::json!({ "paths": paths })).await
    }

    /// Android: copies a file of the app where the user says, in the system's own window. Whether they did.
    pub async fn save_file(&self, path: &str) -> Result<bool, Unavailable> {
        self.ask::<Saved>("saveFile", serde_json::json!({ "path": path })).await.map(|s| s.saved)
    }

    pub async fn this_device(&self) -> Result<ThisDevice, Unavailable> {
        self.ask("thisDevice", serde_json::json!({})).await
    }

    /// Tells `then`, whatever the page does, that the app leaves the screen (`false`) or is back (`true`). The system
    /// leaves it a few seconds to say its last words, until [`Phone::slept`] is given the number that came with it. An app that
    /// is not on the screen now is told so before this ends.
    pub async fn watch_life(&self, then: impl Fn(bool, i64) + Send + Sync + 'static) -> Result<(), Unavailable> {
        #[derive(Deserialize)]
        struct Life {
            awake: bool,
            #[serde(default)]
            which: i64,
        }
        self.tell("watchLife", serde_json::json!({ "channel": channel(move |life: Life| then(life.awake, life.which)) })).await
    }

    /// Nothing is left to do before the system freezes the app.
    pub async fn slept(&self, which: i64) -> Result<(), Unavailable> {
        self.tell("slept", serde_json::json!({ "which": which })).await
    }

    /// The screen does not go dark by itself meanwhile.
    pub async fn keep_screen_on(&self, on: bool) -> Result<(), Unavailable> {
        self.tell("keepScreenOn", serde_json::json!({ "on": on })).await
    }

    /// Makes `to`, a small `.m4a`, from the mono WAV `from`.
    pub async fn encode_sound(&self, from: &std::path::Path, to: &std::path::Path) -> Result<(), Unavailable> {
        self.tell("encodeSound", serde_json::json!({ "from": from, "to": to })).await
    }

    /// A light vibration, unless the phone is set to give none.
    pub async fn feel(&self) -> Result<(), Unavailable> {
        self.tell("feel", serde_json::json!({})).await
    }

    /// Whether the app may go to the other devices of the local network. `ask`: shows the system's question. Android
    /// 17 and later; an iPhone asks by itself at the first connection, and never says what the answer was
    /// ([`Allowed::Unknown`]).
    pub async fn local_network(&self, ask: bool) -> Result<Allowed, Unavailable> {
        self.ask::<State>("localNetwork", serde_json::json!({ "ask": ask })).await.map(|s| s.state)
    }

    /// iPhone: shows what the camera sees behind the page, which lets it through, and tells `seen` the text of each QR
    /// code. Asks for the camera the first time.
    pub async fn start_scan(&self, seen: impl Fn(String) + Send + Sync + 'static) -> Result<Allowed, Unavailable> {
        #[derive(Deserialize)]
        struct Seen {
            text: String,
        }
        self.ask::<State>("startScan", serde_json::json!({ "channel": channel(move |s: Seen| seen(s.text)) })).await.map(|s| s.state)
    }

    pub async fn stop_scan(&self) -> Result<(), Unavailable> {
        self.tell("stopScan", serde_json::json!({})).await
    }

    /// Whether the app may use the microphone. `ask`: shows the system's question when it was never asked.
    pub async fn microphone(&self, ask: bool) -> Result<Allowed, Unavailable> {
        self.ask::<State>("microphoneAllowed", serde_json::json!({ "ask": ask })).await.map(|s| s.state)
    }

    /// Opens the microphone, which adds what it hears at the end of `file` until it is closed or taken away: `lost` is
    /// then told by what (`call`, `app`, `microphone`).
    pub async fn open_microphone(
        &self,
        file: &std::path::Path,
        lost: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<MicrophoneAnswer, Unavailable> {
        #[derive(Deserialize)]
        struct Lost {
            lost: String,
        }
        let payload = serde_json::json!({ "path": file.to_string_lossy(), "channel": channel(move |l: Lost| lost(l.lost)) });
        self.ask("openMicrophone", payload).await
    }

    /// Tells `then` that the call or the app that had taken the microphone gave it back. The system may never say so, nor leave the app
    /// running until then. The microphone stays closed.
    pub async fn watch_free(&self, then: impl Fn() + Send + Sync + 'static) -> Result<(), Unavailable> {
        #[derive(Deserialize)]
        struct Free {}
        self.tell("watchFree", serde_json::json!({ "channel": channel(move |_: Free| then()) })).await
    }

    /// Closes it. All it heard is on the disk once this returns.
    pub async fn close_microphone(&self) -> Result<(), Unavailable> {
        self.tell("closeMicrophone", serde_json::json!({})).await
    }

    /// Shows how a recording stands: the island and the lock screen of an iPhone, a notification of Android that keeps
    /// the app running. The first one only while the app is on the screen.
    pub async fn show_outside(&self, what: &Outside) -> Result<(), Unavailable> {
        self.tell("showOutside", what).await
    }

    pub async fn hide_outside(&self) -> Result<(), Unavailable> {
        self.tell("hideOutside", serde_json::json!({})).await
    }

    /// Tells `then` which button was touched there: `mark`, `pause`, `resume` or `stop`, also the one that started the app.
    pub async fn watch_asked(&self, then: impl Fn(String) + Send + Sync + 'static) -> Result<(), Unavailable> {
        #[derive(Deserialize)]
        struct Asked {
            asked: String,
        }
        self.tell("watchAsked", serde_json::json!({ "channel": channel(move |a: Asked| then(a.asked)) })).await
    }

    /// Whether the app may send notifications. `ask`: shows the system's question when it was never asked.
    pub async fn notifications(&self, ask: bool) -> Result<Allowed, Unavailable> {
        self.ask::<State>("notificationsAllowed", serde_json::json!({ "ask": ask })).await.map(|s| s.state)
    }

    pub async fn notify(&self, what: &Notice) -> Result<(), Unavailable> {
        self.tell("notify", what).await
    }

    /// Those of these notifications that still show, or are to come, are read or no longer true: each by its [`Notice::meeting`].
    pub async fn take_back<S: Serialize + Sync>(&self, all: &[S]) -> Result<(), Unavailable> {
        self.tell("takeBack", serde_json::json!({ "all": all })).await
    }

    /// A notification that shows « Avant » for `about`, a meeting or none, once touched. It starts nothing. `title` holds no
    /// name: a locked screen says it too.
    pub async fn ask_to_start(&self, title: &str, body: &str, id: &str, about: Option<&str>) -> Result<(), Unavailable> {
        let what = serde_json::json!({ "title": title, "locked": title, "body": body, "meeting": id, "before": about.unwrap_or("") });
        self.tell("notify", what).await
    }

    /// Tells `said` what the user's watch says, for as long as the app runs: each wants its [`Phone::answer_wrist`]. `folder`:
    /// where Android takes in what comes while the app is closed.
    pub async fn watch_wrist(&self, folder: &std::path::Path, said: impl Fn(FromWrist) + Send + Sync + 'static) -> Result<(), Unavailable> {
        self.tell("watchWrist", serde_json::json!({ "folder": folder, "channel": channel(said) })).await
    }

    /// `None`: what the watch said is not understood, and it is told nothing.
    pub async fn answer_wrist(&self, which: i64, text: Option<&str>) -> Result<(), Unavailable> {
        self.tell("answerWrist", serde_json::json!({ "which": which, "text": text })).await
    }

    /// Gives the watch what it shows, now if it is beside the phone. Nothing is said to a watch that is not.
    pub async fn tell_wrist(&self, state: &str, face: &str) -> Result<(), Unavailable> {
        self.tell("tellWrist", serde_json::json!({ "text": state, "face": face })).await
    }

    /// The watch of the user, if one is paired with this phone.
    pub async fn watch(&self) -> Result<Option<Watch>, Unavailable> {
        #[derive(Deserialize)]
        struct Answer {
            watch: Option<Watch>,
        }
        self.ask::<Answer>("watch", serde_json::json!({})).await.map(|a| a.watch)
    }

    /// The reminders to come: these, and no other. `record`: the word of the button that opens « Avant », shown by an iPhone and by
    /// its watch. `on`: the user wants them, though there may be none for now: Android then follows the calendar with the
    /// app closed.
    pub async fn remind(&self, all: &[Reminder], record: &str, on: bool) -> Result<(), Unavailable> {
        self.tell("remind", serde_json::json!({ "all": all, "record": record, "on": on })).await
    }

    /// Tells `then` what a notification or a widget that was touched opens, also the one that opened the app.
    pub async fn watch_opened(&self, then: impl Fn(Opened) + Send + Sync + 'static) -> Result<(), Unavailable> {
        self.tell("watchOpened", serde_json::json!({ "channel": channel(then) })).await
    }

    /// Where what other apps shared waits (#1459), and whether it may be taken now.
    pub async fn shared_folder(&self) -> Result<SharedFolder, Unavailable> {
        self.ask("sharedFolder", serde_json::json!({})).await
    }

    /// Tells `then` that something was shared, or that the phone was unlocked and it may be taken.
    pub async fn watch_shared(&self, then: impl Fn() + Send + Sync + 'static) -> Result<(), Unavailable> {
        self.tell("watchShared", serde_json::json!({ "channel": channel(move |_: serde_json::Value| then()) })).await
    }

    /// Tells the page to do what waits for a touch (`asTouched` in `native.ts`).
    pub async fn as_touched(&self) -> Result<(), Unavailable> {
        self.tell("asTouched", serde_json::json!({})).await
    }

    /// The folder the widgets read: encrypted until the phone is first unlocked, and in no backup.
    pub async fn widgets_folder(&self) -> Result<std::path::PathBuf, Unavailable> {
        #[derive(Deserialize)]
        struct Folder {
            path: std::path::PathBuf,
        }
        self.ask::<Folder>("widgetsFolder", serde_json::json!({})).await.map(|f| f.path)
    }

    /// The widgets that show these parts of the file read it again.
    pub async fn draw_widgets(&self, parts: impl Serialize) -> Result<(), Unavailable> {
        self.tell("drawWidgets", serde_json::json!({ "parts": parts })).await
    }

    /// Tells `then` that something was ticked on a widget, or that the calendar may have changed: another app wrote in it, or
    /// the system woke this one for a while, until [`Phone::looked`].
    pub async fn watch_widgets(&self, then: impl Fn(Outdated) + Send + Sync + 'static) -> Result<(), Unavailable> {
        #[derive(Deserialize)]
        struct News {
            news: Outdated,
        }
        self.tell("watchWidgets", serde_json::json!({ "channel": channel(move |n: News| then(n.news)) })).await
    }

    /// Whether a summary or an answer is awaited: the system then gives the app a moment off the screen now and then, every
    /// quarter of an hour at most, told as [`Outdated::Calendar`]. An Android app that is closed looks by itself.
    pub async fn awaits(&self, on: bool) -> Result<(), Unavailable> {
        self.tell("awaits", serde_json::json!({ "on": on })).await
    }

    /// The app was left while it waits for something that comes within the minute. Android would freeze it after about ten
    /// seconds, and leaves it a minute at least until this is said to be over. An iPhone gives half a minute by itself.
    pub async fn stays(&self, on: bool) -> Result<(), Unavailable> {
        if cfg!(target_os = "android") { self.tell("stays", serde_json::json!({ "on": on })).await } else { Ok(()) }
    }

    /// The calendar was read, and the widgets drawn if they had to be.
    pub async fn looked(&self) -> Result<(), Unavailable> {
        self.tell("looked", serde_json::json!({})).await
    }

    pub async fn room(&self) -> Result<Room, Unavailable> {
        self.ask("room", serde_json::json!({})).await
    }

    /// Whether what goes by the Internet may be counted to the user: mobile data, a connection another phone shares, a Wi-Fi
    /// they said so of.
    pub async fn is_costly(&self) -> Result<bool, Unavailable> {
        #[derive(Deserialize)]
        struct Network {
            costs: bool,
        }
        self.ask::<Network>("network", serde_json::json!({})).await.map(|n| n.costs)
    }

    /// Has the system download `url`, which goes on with the app closed and after a cut. `to` names the file, and says
    /// where it goes: Android keeps it in a folder of its own. The answer is where it is. `cellular`: also over the
    /// phone's own network.
    pub async fn fetch_file(
        &self,
        url: &str,
        to: &std::path::Path,
        cellular: bool,
        progress: impl Fn(Fetching) + Send + Sync + 'static,
    ) -> Result<std::path::PathBuf, Unavailable> {
        #[derive(Deserialize)]
        struct Fetched {
            path: std::path::PathBuf,
        }
        let payload = serde_json::json!({ "url": url, "path": to.to_string_lossy(), "cellular": cellular, "channel": channel(progress) });
        self.ask::<Fetched>("fetchFile", payload).await.map(|f| f.path)
    }

    /// Stops the download of `to`; also once its file is no longer needed.
    pub async fn stop_fetch(&self, to: &std::path::Path) -> Result<(), Unavailable> {
        self.tell("stopFetch", serde_json::json!({ "path": to.to_string_lossy() })).await
    }

    /// iPhone: whether the system's engine can write `language`. `own`: the user's, which the app keeps when it has to give one back.
    pub async fn text_state(&self, language: &str, own: &str) -> Result<TextState, Unavailable> {
        #[derive(Deserialize)]
        struct State {
            state: TextState,
        }
        self.ask::<State>("textState", serde_json::json!({ "language": language, "own": own })).await.map(|s| s.state)
    }

    /// iPhone: the languages the system's engine can write.
    pub async fn text_languages(&self) -> Result<Vec<TextLanguage>, Unavailable> {
        #[derive(Deserialize)]
        struct Written {
            languages: Vec<TextLanguage>,
        }
        self.ask::<Written>("textLanguages", serde_json::json!({})).await.map(|w| w.languages)
    }

    /// iPhone: has the system fetch what `language` needs. `progress`: 0 to 1.
    pub async fn fetch_text(&self, language: &str, own: &str, progress: impl Fn(f64) + Send + Sync + 'static) -> Result<(), Unavailable> {
        #[derive(Deserialize)]
        struct Fetched {
            done: f64,
        }
        self.tell(
            "fetchText",
            serde_json::json!({ "language": language, "own": own, "channel": channel(move |f: Fetched| progress(f.done)) }),
        )
        .await
    }

    /// iPhone: has the system's engine listen to a recording. `which` names this listening in the calls that follow.
    pub async fn open_text(
        &self,
        which: i64,
        file: &std::path::Path,
        from: f64,
        language: &str,
        vocabulary: &[String],
        heard: impl Fn(TextHeard) + Send + Sync + 'static,
    ) -> Result<(), Unavailable> {
        let payload = serde_json::json!({
            "which": which, "path": file.to_string_lossy(), "from": from, "language": language, "vocabulary": vocabulary, "channel": channel(heard),
        });
        self.tell("openText", payload).await
    }

    /// Listens up to the second `to`. `silence`, a little before `to`: nobody speaks at that second, all that was said before it is given.
    pub async fn go_on_text(&self, which: i64, to: f64, silence: Option<f64>) -> Result<(), Unavailable> {
        self.tell("goOnText", serde_json::json!({ "which": which, "to": to, "silence": silence })).await
    }

    /// Gives all that is left.
    pub async fn finish_text(&self, which: i64) -> Result<(), Unavailable> {
        self.tell("finishText", serde_json::json!({ "which": which })).await
    }

    /// Stops listening, finished or not.
    pub async fn close_text(&self, which: i64) -> Result<(), Unavailable> {
        self.tell("closeText", serde_json::json!({ "which": which })).await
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
    fn what_the_native_side_sends_is_read() {
        let device: ThisDevice = serde_json::from_str(r#"{"name":"Pixel de Camille"}"#).unwrap();
        assert_eq!(device, ThisDevice { name: Some("Pixel de Camille".into()), machine: None });
        for (word, allowed) in
            [("granted", Allowed::Granted), ("denied", Allowed::Denied), ("unknown", Allowed::Unknown), ("none", Allowed::None)]
        {
            assert_eq!(serde_json::from_str::<State>(&format!(r#"{{"state":"{word}"}}"#)).unwrap().state, allowed);
        }
    }

    #[test]
    fn a_phone_may_not_say_how_much_room_is_left() {
        let read = |json| serde_json::from_str::<Room>(json).unwrap().free;
        assert_eq!([read(r#"{"free":12,"memory":8}"#), read(r#"{"memory":8}"#)], [Some(12), None]);
    }

    #[test]
    fn a_file_no_app_reads_is_told_apart() {
        assert!(Unavailable(format!("plugin error: {NO_APP}")).no_app());
        assert!(!Unavailable("no screen".into()).no_app());
        for native in [include_str!("../android/src/main/java/PhonePlugin.kt"), include_str!("../ios/Sources/PhonePlugin.swift")] {
            assert!(native.contains(NO_APP));
        }
    }

    /// iOS refuses what is asked without a reason, and may end the app. « Enregistrer l’image », that the system offers for an
    /// image shown or shared, writes in the user's photos.
    #[test]
    fn an_iphone_says_why_it_asks_in_both_languages() {
        let plist = include_str!("../../gen/apple/khairan-mobile_iOS/Info.plist");
        let keys = plist.split("<key>").filter_map(|k| k.split("</key>").next());
        let asked: Vec<&str> = keys.filter(|k| k.ends_with("UsageDescription")).collect();
        assert!(asked.contains(&"NSPhotoLibraryAddUsageDescription"), "{asked:?}");
        let project = include_str!("../../gen/apple/project.yml");
        let words = [
            include_str!("../../gen/apple/Strings/fr.lproj/InfoPlist.strings"),
            include_str!("../../gen/apple/Strings/en.lproj/InfoPlist.strings"),
        ];
        for key in asked {
            assert!(project.contains(&format!("{key}: ")), "xcodegen would take {key} away");
            assert!(words.iter().all(|w| w.contains(&format!("\"{key}\" = \""))), "{key}");
        }
    }

    /// A recording on an Apple Watch goes on with the wrist down. `WKBackgroundModes` knows nothing of sound.
    #[test]
    fn an_apple_watch_may_record_with_the_wrist_down() {
        let plist: String = include_str!("../../watch/apple/Project/Watch.plist").split_whitespace().collect();
        assert!(plist.contains("<key>UIBackgroundModes</key><array><string>audio</string></array>"), "{plist}");
        assert!(include_str!("../../watch/apple/project.yml").contains("UIBackgroundModes: [audio]"), "xcodegen would take it away");
    }

    #[test]
    fn the_appearance_has_the_names_of_the_native_side() {
        assert_eq!(
            serde_json::to_value([Appearance::System, Appearance::Light, Appearance::Dark]).unwrap(),
            serde_json::json!(["system", "light", "dark"])
        );
    }
}
