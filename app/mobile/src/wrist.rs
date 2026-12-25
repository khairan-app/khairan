//! The app of a watch: what it says to this phone, and what it is answered. The native side only carries: every word is read
//! here, and what may be seen on a wrist is chosen by the core (`khairan_core::outside`). The words are in `docs/contracts.md` §12.
//!
//! The sound a watch sends is taken in even when the app is closed (`khairan_core::wrist`); what needs the core waits for it.

use khairan_core::wrist::Inbox;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Of the words between the two apps. The watch says its own.
const VERSION: u32 = 1;
/// What a wrist shows, as it was last told: for a watch that asks while the app is closed.
const STATE: &str = "state.json";

/// The folder of the watch, in the data of the app.
pub(crate) fn folder(data: &Path) -> PathBuf {
    data.join("wrist")
}

/// What only the open app can do.
pub(crate) trait Open {
    /// Something came: it is taken in, soon.
    fn came(&self);
    /// What the wrist shows now.
    fn state(&self) -> Value;
}

#[derive(Deserialize)]
struct Message {
    v: u32,
    ask: String,
    #[serde(default)]
    head: Value,
}

fn reply(with: Value) -> Value {
    let mut all = json!({ "v": VERSION, "app": env!("CARGO_PKG_VERSION") });
    if let (Some(all), Value::Object(with)) = (all.as_object_mut(), with) {
        all.extend(with);
    }
    all
}

/// Answers what the watch said. `None`: not understood, the watch keeps what it has.
pub(crate) fn answer(folder: &Path, text: &[u8], app: Option<&dyn Open>) -> Option<Value> {
    let message: Message = serde_json::from_slice(text).ok().filter(|m: &Message| m.v == VERSION)?;
    let inbox = Inbox::new(folder.into());
    match message.ask.as_str() {
        "hello" => {
            let state = match app {
                Some(app) => app.state(),
                None => serde_json::from_slice(&std::fs::read(folder.join(STATE)).ok()?).ok()?,
            };
            Some(reply(json!({ "state": state })))
        }
        "head" => {
            let told = inbox.head(message.head.to_string().as_bytes()).inspect_err(|e| tracing::warn!("a watch says {e:?}")).ok()?;
            if let Some(app) = app {
                app.came();
            }
            Some(reply(json!({ "told": told })))
        }
        _ => None,
    }
}

/// A piece came, in `file`, which is taken away.
pub(crate) fn piece(folder: &Path, text: &[u8], file: &Path, app: Option<&dyn Open>) -> Option<Value> {
    let told = Inbox::new(folder.into()).piece(text, file).inspect_err(|e| tracing::warn!("a piece of a watch: {e:?}")).ok()?;
    if let Some(app) = app {
        app.came();
    }
    Some(reply(json!({ "told": told })))
}

/// Puts the sound of a recording together, as the core asks.
pub(crate) fn join(sound: &khairan_core::wrist::Sound, to: &Path) -> anyhow::Result<()> {
    let stretches: Vec<_> = sound
        .stretches
        .iter()
        .map(|s| khairan_audio_phone::wrist::Stretch { day: s.day.clone(), skip: s.skip, samples: s.samples, pieces: s.pieces.clone() })
        .collect();
    khairan_audio_phone::wrist::join(&stretches, &sound.asides, to)
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{Open, STATE, answer, folder, join, piece};
    use khairan_core::core::Core;
    use khairan_core::events::CoreEvent;
    use khairan_core::wrist::{Inbox, OnWatch};
    use serde_json::{Value, json};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};
    use std::time::Duration;
    use tauri::{AppHandle, Emitter, Manager};
    use tokio::sync::Notify;
    use tokio::sync::broadcast::error::RecvError;

    /// Many changes come together.
    const TOGETHER: Duration = Duration::from_millis(150);
    /// Sent to the page when what waits on the watch changed.
    const CHANGED: &str = "phone://watch";

    pub(crate) struct Wrist {
        app: AppHandle,
        core: Core,
        folder: PathBuf,
        came: Notify,
        changed: Notify,
        waiting: Mutex<Vec<OnWatch>>,
    }

    static OPEN: OnceLock<Arc<Wrist>> = OnceLock::new();

    /// The app, if it is open. Android asks when it is not.
    fn open() -> Option<&'static dyn Open> {
        OPEN.get().map(|w| w.as_ref() as &dyn Open)
    }

    /// Called by the native side, on a thread of its own: may take a while.
    pub(crate) fn said(folder: &Path, text: &[u8], file: Option<&Path>) -> Option<Value> {
        match file {
            Some(file) => piece(folder, text, file, open()),
            None => answer(folder, text, open()),
        }
    }

    impl Open for Wrist {
        fn came(&self) {
            self.came.notify_one();
        }

        fn state(&self) -> Value {
            json!({ "lang": self.core.settings().lang() })
        }
    }

    impl Wrist {
        fn take_in(&self) {
            match self.core.take_in_wrist(&Inbox::new(self.folder.clone()), &join) {
                Ok(waiting) => {
                    let mut old = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
                    if *old != waiting {
                        *old = waiting;
                        let _ = self.app.emit(CHANGED, ());
                    }
                }
                Err(e) => tracing::error!("what a watch sent waits: {e:#}"),
            }
        }

        fn tell(&self) {
            let state = self.state();
            if let Err(e) = std::fs::write(self.folder.join(STATE), state.to_string()) {
                tracing::warn!("what the watch shows is not kept: {e}");
            }
        }
    }

    /// The meetings that wait for their watch.
    #[tauri::command]
    pub(crate) async fn on_watch(app: AppHandle) -> Vec<OnWatch> {
        app.try_state::<Arc<Wrist>>().map(|w| w.waiting.lock().unwrap_or_else(PoisonError::into_inner).clone()).unwrap_or_default()
    }

    /// The user no longer waits for what is left on the watch.
    #[tauri::command]
    pub(crate) async fn without_watch(app: AppHandle, meeting: String) -> Result<(), String> {
        let Some(wrist) = app.try_state::<Arc<Wrist>>().map(|w| w.inner().clone()) else { return Ok(()) };
        wrist.core.go_without_the_watch(&Inbox::new(wrist.folder.clone()), &meeting).map_err(|e| format!("{e:#}"))?;
        wrist.came();
        Ok(())
    }

    /// Before the sync starts: a meeting that waits for its sound does not go to the other devices.
    pub(crate) fn follow(app: &AppHandle, core: &Core, data: &Path) {
        let folder = folder(data);
        if let Err(e) = std::fs::create_dir_all(&folder) {
            return tracing::error!("no watch with this phone: {e}");
        }
        let wrist = Arc::new(Wrist {
            app: app.clone(),
            core: core.clone(),
            folder: folder.clone(),
            came: Notify::new(),
            changed: Notify::new(),
            waiting: Mutex::default(),
        });
        wrist.take_in();
        wrist.tell();
        app.manage(wrist.clone());
        let _ = OPEN.set(wrist.clone());
        #[cfg(feature = "made-up")]
        super::made_up::listen(folder);
        let mut events = core.subscribe();
        let of = wrist.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(CoreEvent::MeetingsChanged) | Err(RecvError::Lagged(_)) => {
                        of.came.notify_one();
                        of.changed.notify_one();
                    }
                    Ok(_) => {}
                    Err(RecvError::Closed) => return,
                }
            }
        });
        let of = wrist.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                of.came.notified().await;
                tokio::time::sleep(TOGETHER).await;
                let now = of.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || now.take_in()).await;
            }
        });
        tauri::async_runtime::spawn(async move {
            loop {
                wrist.changed.notified().await;
                tokio::time::sleep(TOGETHER).await;
                let now = wrist.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || now.tell()).await;
            }
        });
    }
}

/// Called by `Wrist.kt`, also when the app is closed.
#[cfg(target_os = "android")]
mod native {
    use jni::JNIEnv;
    use jni::objects::{JClass, JString};
    use jni::sys::jstring;
    use std::path::PathBuf;

    #[expect(unsafe_code, reason = "the name Android looks for")]
    // SAFETY: no other function of the library has the name of this Kotlin function.
    #[unsafe(no_mangle)]
    extern "system" fn Java_app_khairan_phone_Wrist_said(
        mut env: JNIEnv<'_>,
        _: JClass<'_>,
        folder: JString<'_>,
        text: JString<'_>,
        file: JString<'_>,
    ) -> jstring {
        let mut read = |s: &JString<'_>| env.get_string(s).map(String::from).ok();
        let (folder, text) = (read(&folder), read(&text));
        let file = if file.is_null() { None } else { read(&file).map(PathBuf::from) };
        let said = folder.zip(text).and_then(|(folder, text)| super::phone::said(&PathBuf::from(folder), text.as_bytes(), file.as_deref()));
        said.and_then(|said| env.new_string(said.to_string()).ok()).map_or(std::ptr::null_mut(), JString::into_raw)
    }
}

/// The link of the simulators and emulators, which cannot be paired without an account: the same words, over a socket of this
/// phone only. Each message: the length of its text and of its file, on four bytes each, then both. The answer: the length of its
/// text, then it; no length, not understood.
#[cfg(all(feature = "made-up", any(mobile, test)))]
#[cfg_attr(not(mobile), expect(dead_code, reason = "a computer only tests it"))]
mod made_up {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::Path;

    fn length(link: &mut TcpStream) -> std::io::Result<u64> {
        let mut bytes = [0; 4];
        link.read_exact(&mut bytes)?;
        Ok(u32::from_be_bytes(bytes).into())
    }

    pub(super) fn serve(
        link: &mut TcpStream,
        folder: &Path,
        said: impl Fn(&Path, &[u8], Option<&Path>) -> Option<serde_json::Value>,
    ) -> std::io::Result<()> {
        loop {
            let (text, file) = (length(link)?, length(link)?);
            let mut words = vec![];
            link.take(text).read_to_end(&mut words)?;
            let came = folder.join(format!("came-{:?}", std::thread::current().id()));
            if file > 0 {
                std::io::copy(&mut link.take(file), &mut std::fs::File::create(&came)?)?;
            }
            let answer = said(folder, &words, (file > 0).then_some(came.as_path())).map(|a| a.to_string()).unwrap_or_default();
            link.write_all(&u32::try_from(answer.len()).unwrap_or(0).to_be_bytes())?;
            link.write_all(answer.as_bytes())?;
        }
    }

    #[cfg(mobile)]
    pub(super) fn listen(folder: std::path::PathBuf) {
        const PORT: u16 = 47_815;
        let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", PORT)) else { return tracing::error!("no made-up watch") };
        std::thread::spawn(move || {
            for mut link in listener.incoming().flatten() {
                let folder = folder.clone();
                std::thread::spawn(move || serve(&mut link, &folder, super::phone::said));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::model::MeetingFilter;
    use sha2::{Digest, Sha256};
    use std::cell::Cell;

    /// Ten seconds of a made-up sound, as a watch writes it.
    const CHIRP: &[u8] = include_bytes!("../../../fixtures/wrist/chirp.aac");
    const ID: &str = "0c7d1f2e-5a3b-4c6d-8e9f-a0b1c2d3e4f5";

    #[derive(Default)]
    struct Told(Cell<u32>);

    impl Open for Told {
        fn came(&self) {
            self.0.set(self.0.get() + 1);
        }

        fn state(&self) -> Value {
            json!({ "lang": "fr" })
        }
    }

    fn ask(folder: &Path, what: &Value, app: Option<&dyn Open>) -> Option<Value> {
        answer(folder, what.to_string().as_bytes(), app)
    }

    fn head(rev: u64, over: bool) -> Value {
        json!({ "v": 1, "ask": "head", "head": {
            "v": 1, "id": ID, "kind": "meeting", "rev": rev, "seconds": 10, "pieces": 3, "over": over, "why": "user", "marks": [4.0],
            "stretches": [{ "day": "2026-12-25T14:05:00+01:00", "piece": 0, "skip": 2112, "samples": 160_000 }],
        }})
    }

    fn send(folder: &Path, n: usize, sound: &[u8], app: Option<&dyn Open>) -> Option<Value> {
        let file = folder.join("came");
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(&file, sound).unwrap();
        let sum: String = Sha256::digest(sound).iter().map(|b| format!("{b:02x}")).collect();
        piece(folder, json!({ "v": 1, "id": ID, "n": n, "bytes": sound.len(), "sum": sum }).to_string().as_bytes(), &file, app)
    }

    #[test]
    fn a_sound_in_three_pieces_one_of_them_lost_becomes_a_meeting_of_the_phone() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder(dir.path());
        let ends = khairan_audio_common::adts::ends(CHIRP);
        let pieces = [&CHIRP[..ends[49]], &CHIRP[ends[49]..ends[99]], &CHIRP[ends[99]..]];
        let app = Told::default();
        let told = ask(&folder, &head(1, true), Some(&app)).unwrap();
        assert_eq!((&told["told"]["have"], &told["told"]["all"], &told["v"]), (&json!([]), &json!(false), &json!(1)));
        // The app is closed for the second one, and the third is lost.
        send(&folder, 0, pieces[0], Some(&app)).unwrap();
        send(&folder, 2, pieces[2], None).unwrap();
        assert_eq!(ask(&folder, &head(1, true), None).unwrap()["told"]["have"], json!([0, 2]));
        assert_eq!(send(&folder, 1, pieces[1], Some(&app)).unwrap()["told"]["all"], true);
        assert_eq!(app.0.get(), 3);

        let core = crate::testing::phone();
        assert_eq!(core.take_in_wrist(&Inbox::new(folder), &join).unwrap(), []);
        let m = core.db().list_meetings(&MeetingFilter::default()).unwrap().remove(0).meeting;
        assert_eq!((m.started_at.as_str(), m.ended_at.as_deref()), ("2026-12-25T14:05:00+01:00", Some("2026-12-25T14:05:10+01:00")));
        assert_eq!(khairan_audio_phone::seconds(&crate::testing::folder().join("work").join(&m.id).join("me.wav")), 10.0);
        assert_eq!(core.db().notes(&m.id).unwrap()[0].at_s, Some(4.0));
    }

    #[test]
    fn a_watch_that_says_hello_is_told_what_it_may_show_even_when_the_app_is_closed() {
        let dir = tempfile::tempdir().unwrap();
        let hello = json!({ "v": 1, "ask": "hello", "app": "9.0.0", "more": 1 });
        assert_eq!(ask(dir.path(), &hello, Some(&Told::default())).unwrap()["state"]["lang"], "fr");
        assert_eq!(ask(dir.path(), &hello, None), None, "the app was never opened");
        std::fs::write(dir.path().join(STATE), r#"{"lang":"en"}"#).unwrap();
        assert_eq!(ask(dir.path(), &hello, None).unwrap()["state"]["lang"], "en");
    }

    #[test]
    fn what_a_later_watch_says_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        for unknown in [json!({ "v": 2, "ask": "hello" }), json!({ "v": 1, "ask": "sing" }), json!({ "v": 1, "ask": "head" }), json!([])] {
            assert_eq!(ask(dir.path(), &unknown, Some(&Told::default())), None);
        }
    }
}
