//! The phone's microphone and what writes the text, as the recorder (`khairan-audio-phone`) wants them.

use async_trait::async_trait;
use khairan_audio_phone::{Lost, Microphone, NotOpened};
use khairan_phone::{MicrophoneAnswer, PhoneExt};
use std::path::Path;
#[cfg(mobile)]
use tauri::Manager;
use tauri::{AppHandle, Runtime};
use tokio::sync::mpsc::UnboundedSender;
#[cfg(mobile)]
use {khairan_core::live::InAppRecorder, std::sync::Arc};

/// The recorder of this phone, for the core. `data`: the app's folder.
#[cfg(mobile)]
pub(crate) fn recorder(app: &AppHandle, data: &Path) -> InAppRecorder {
    khairan_audio_phone::keep_in(data.join("models"));
    // A start done again keeps the first one: the text of a note and of a meeting are never written by two.
    let made = engine_of(app).unwrap_or_else(|| engine(app, data));
    app.manage(TheEngine(made.clone()));
    let app = app.clone();
    InAppRecorder::new(move || khairan_audio_phone::start(Arc::new(PhoneMicrophone(app.clone())), made.clone()))
}

#[cfg(mobile)]
struct TheEngine(Arc<dyn khairan_audio_phone::Engine>);

/// What writes the text of the meetings: it writes that of the notes too, never both at once.
#[cfg(mobile)]
pub(crate) fn engine_of(app: &AppHandle) -> Option<Arc<dyn khairan_audio_phone::Engine>> {
    app.try_state::<TheEngine>().map(|e| e.0.clone())
}

/// The system's own encoder, for the sound the user keeps.
#[cfg(mobile)]
pub(crate) fn encoder(app: &AppHandle) -> khairan_core::meeting_audio::AudioEncoder {
    let app = app.clone();
    khairan_core::meeting_audio::AudioEncoder::new(move |from, to| {
        let (app, from, to) = (app.clone(), from.to_path_buf(), to.to_path_buf());
        let (tx, done) = std::sync::mpsc::channel();
        tauri::async_runtime::spawn(async move {
            let _ = tx.send(app.phone().encode_sound(&from, &to).await);
        });
        Ok(done.recv()??)
    })
}

#[cfg(all(mobile, feature = "made-up"))]
fn engine(app: &AppHandle, data: &Path) -> Arc<dyn khairan_audio_phone::Engine> {
    let script = khairan_audio_phone::made_up::MadeUp { script: made_up(data).join("script.json") };
    Arc::new(khairan_audio_phone::Scripted { script, without_voices: without_voices(app) })
}

#[cfg(all(mobile, not(feature = "made-up")))]
fn engine(app: &AppHandle, data: &Path) -> Arc<dyn khairan_audio_phone::Engine> {
    if cfg!(target_os = "ios") {
        Arc::new(khairan_audio_phone::Iphone::new(Arc::new(crate::speech::phone::ThisPhone::new(app, data)), without_voices(app)))
    } else {
        Arc::new(khairan_audio_phone::Android::default())
    }
}

#[cfg(mobile)]
fn without_voices(app: &AppHandle) -> khairan_audio_phone::WithoutVoices {
    let app = app.clone();
    Box::new(move || app.try_state::<Arc<crate::speech::Speech>>().is_some_and(|s| s.without_voices()))
}

/// Where the made-up sound and its text are put, by hand, in a simulator.
#[cfg(all(mobile, feature = "made-up"))]
fn made_up(data: &Path) -> std::path::PathBuf {
    data.join("made-up")
}

/// Seconds of sound this phone has room for, when it says how much.
#[cfg_attr(not(mobile), expect(dead_code, reason = "only a phone uses it"))]
#[tauri::command]
pub(crate) async fn recording_room<R: Runtime>(app: AppHandle<R>) -> Option<f64> {
    app.phone().room().await.ok().map(|r| khairan_audio_phone::sound_left(r.free))
}

#[cfg_attr(not(mobile), expect(dead_code, reason = "only a phone uses it"))]
struct PhoneMicrophone<R: Runtime>(AppHandle<R>);

fn lost(word: &str) -> Option<Lost> {
    match word {
        "call" => Some(Lost::Call),
        "app" => Some(Lost::App),
        "microphone" => Some(Lost::Microphone),
        _ => None,
    }
}

fn opened(answer: MicrophoneAnswer) -> Result<(), NotOpened> {
    match answer.state.as_str() {
        "open" => Ok(()),
        "denied" => Err(NotOpened::Denied),
        word => Err(lost(word).map_or_else(|| NotOpened::Failed(answer.message.unwrap_or_default()), NotOpened::Taken)),
    }
}

#[async_trait]
impl<R: Runtime> Microphone for PhoneMicrophone<R> {
    async fn open(&self, file: &Path, tell: UnboundedSender<Lost>) -> Result<(), NotOpened> {
        let told = move |word: String| {
            let _ = tell.send(lost(&word).unwrap_or(Lost::App));
        };
        let answer = self.0.phone().open_microphone(file, told).await.map_err(|e| NotOpened::Failed(e.to_string()))?;
        if let Some(why) = &answer.message {
            tracing::warn!("the microphone does not open ({}): {why}", answer.state);
        }
        opened(answer)
    }

    async fn close(&self) {
        if let Err(e) = self.0.phone().close_microphone().await {
            tracing::error!("the microphone does not close: {e}");
        }
    }

    async fn room(&self) -> Option<u64> {
        self.0.phone().room().await.ok().map(|r| r.free)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn the_words_of_the_phone_are_understood() {
        let answer = |state: &str| MicrophoneAnswer { state: state.into(), message: Some("why".into()) };
        assert_eq!(opened(answer("open")), Ok(()));
        assert_eq!(opened(answer("denied")), Err(NotOpened::Denied));
        assert_eq!(opened(answer("call")), Err(NotOpened::Taken(Lost::Call)));
        assert_eq!(opened(answer("failed")), Err(NotOpened::Failed("why".into())));
        let swift = include_str!("../plugin/ios/Sources/Microphone.swift");
        let kotlin = include_str!("../plugin/android/src/main/java/Interruption.kt");
        for word in khairan_protocol::INTERRUPTIONS {
            assert!(lost(word).is_some(), "{word}");
        }
        assert!(swift.contains("case call, app, microphone") && kotlin.contains("{ call, app, microphone }"));
    }

    /// An emulator and a simulator have the computer's microphone. What replaces it there is never in a phone.
    #[test]
    fn a_build_for_users_holds_no_made_up_sound() {
        let app = Path::new(env!("CARGO_MANIFEST_DIR"));
        let folder = app.join("plugin");
        let made_up = ["MadeUpMicrophone.swift", "MadeUpText.swift"];
        for name in made_up {
            let swift = std::fs::read_to_string(folder.join("ios/Sources").join(name)).unwrap();
            let code: Vec<&str> = swift.lines().filter(|l| !l.starts_with("//") && !l.trim().is_empty()).collect();
            assert_eq!((code[0], *code.last().unwrap()), ("#if targetEnvironment(simulator)", "#endif"));
            assert_eq!(swift.matches("#endif").count(), 1);
        }
        let wrist = std::fs::read_to_string(app.join("watch/apple/Wrist/MadeUp.swift")).unwrap();
        assert!(wrist.starts_with("#if targetEnvironment(simulator) || os(macOS)\n") && wrist.ends_with("\n#endif\n"));
        assert_eq!(wrist.matches("#endif").count(), 1);
        // Where the watch chooses between them.
        let parts = std::fs::read_to_string(app.join("watch/apple/App/Parts.swift")).unwrap();
        let chosen = parts.split_once("#if targetEnvironment(simulator)").and_then(|(_, rest)| rest.split_once("#else")).unwrap();
        assert!(chosen.0.contains("made-up") && parts.matches("made-up").count() == 1 && !chosen.1.contains("MadeUp"));
        for built in [
            "plugin/ios/Sources",
            "plugin/android/src/main",
            "plugin/android/src/release",
            "watch/wear/src/main",
            "watch/wear/src/release",
            "watch/apple/Wrist",
            "watch/apple/App",
            "watch/apple/Widgets",
        ] {
            for file in files(&app.join(built)).into_iter().filter(|f| f.extension().is_none_or(|kind| kind != "png")) {
                let text = std::fs::read_to_string(&file).unwrap();
                let known =
                    file.ends_with("MadeUp.swift") || file.ends_with("Parts.swift") || made_up.iter().any(|name| file.ends_with(name));
                assert!(known || !text.contains("made-up"), "{}", file.display());
            }
        }
        assert!(
            include_str!("../../../crates/khairan-audio-phone/src/lib.rs")
                .contains("#[cfg(all(feature = \"made-up\", not(debug_assertions)))]\ncompile_error!")
        );
    }

    /// Between a phone and a Wear OS watch, Google keeps a copy of what goes through `DataClient`, and carries through its servers what is
    /// sent to a device that is not beside. Neither ever happens (`docs/contracts.md` §12).
    #[test]
    fn nothing_between_a_watch_and_its_phone_goes_through_google() {
        let app = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut sent = 0;
        for built in ["plugin/android/src/main/java", "watch/wear/src/main/java", "watch/wear/src/release/java"] {
            for file in files(&app.join(built)) {
                let text = std::fs::read_to_string(&file).unwrap();
                let code: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with(['/', '*'])).collect();
                for line in &code {
                    let line = line.trim();
                    for kept in ["DataClient", "DataItem", "DataMap", "DataRequest"] {
                        assert!(!line.contains(kept), "{}: {line}", file.display());
                    }
                    for way in [".sendMessage(", ".sendRequest(", ".openChannel(", ".sendFile("] {
                        let Some((_, to)) = line.split_once(way).filter(|_| !line.contains("handler")) else { continue };
                        assert!(to.starts_with("near.id,") || to.starts_with("phone().id,"), "{}: {line}", file.display());
                        sent += 1;
                    }
                    // The only way to have one is to be beside.
                    if text.contains("class Near private constructor(") && line.contains(" Near(") {
                        assert!(line.contains("firstOrNull { it.isNearby }?.let { Near(it.id"), "{}: {line}", file.display());
                    }
                }
            }
        }
        assert_eq!(sent, 3, "a new way to send: is it seen here?");
    }

    /// On Apple's side, one thing is left with the system to be handed over later: `face` of `wrist.rs`, whose own test says what may be
    /// in it. The rest is said, or sent, to a device that is there.
    #[test]
    fn only_what_a_watch_face_shows_is_left_with_the_system() {
        let app = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (mut left, mut read) = (vec![], 0);
        for built in
            ["plugin/ios/Sources", "watch/apple/App", "watch/apple/Wrist", "gen/apple/Watch", "gen/apple/Island", "gen/apple/Intents"]
        {
            let built = app.join(built);
            for file in if built.exists() { files(&built) } else { vec![] } {
                let Ok(text) = std::fs::read_to_string(&file) else { continue };
                for line in text.lines().map(str::trim).filter(|l| !l.starts_with(['/', '*'])) {
                    for never in ["transferUserInfo", "transferCurrentComplicationUserInfo", "NSUbiquitous", "CloudKit", "URLSession"] {
                        assert!(!line.contains(never) || file.ends_with("FileFetch.swift"), "{}: {line}", file.display());
                    }
                    if line.contains("pdateApplicationContext(") {
                        left.push(line.to_string());
                    }
                    if line.contains(".transferFile(") {
                        read += 1;
                        assert!(text.contains("guard near else { throw Away() }"), "{}", file.display());
                    }
                }
            }
        }
        assert_eq!(left, [r#"try? session.updateApplicationContext(face == "{}" ? [:] : ["face": face])"#]);
        assert_eq!(read, 1, "a new way to send a file: is the phone beside?");
    }

    fn files(dir: &Path) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
        entries.flat_map(|p| if p.is_dir() { files(&p) } else { vec![p] }).collect()
    }
}
