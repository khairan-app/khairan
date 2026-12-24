//! The phone's microphone and what writes the text, as the recorder (`khairan-audio-phone`) wants them.

use async_trait::async_trait;
use khairan_audio_phone::{Lost, Microphone, NotOpened};
use khairan_core::live::InAppRecorder;
use khairan_phone::{MicrophoneAnswer, PhoneExt};
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Runtime};
use tokio::sync::mpsc::UnboundedSender;

/// The recorder of this phone, for the core. `data`: the app's folder.
pub(crate) fn recorder<R: Runtime>(app: &AppHandle<R>, data: &Path) -> InAppRecorder {
    let (app, data) = (app.clone(), data.to_path_buf());
    InAppRecorder::new(move || khairan_audio_phone::start(Arc::new(PhoneMicrophone(app.clone())), engine(&data)))
}

#[cfg(feature = "made-up")]
fn engine(data: &Path) -> Arc<dyn khairan_audio_phone::Engine> {
    Arc::new(khairan_audio_phone::made_up::MadeUp { script: made_up(data).join("script.json") })
}

/// No text can be written here yet.
#[cfg(not(feature = "made-up"))]
fn engine(_data: &Path) -> Arc<dyn khairan_audio_phone::Engine> {
    Arc::new(NoText)
}

#[cfg(not(feature = "made-up"))]
struct NoText;

#[cfg(not(feature = "made-up"))]
#[async_trait]
impl khairan_audio_phone::Engine for NoText {
    async fn ready(&self) -> String {
        std::future::pending().await
    }

    async fn write(&self, _: khairan_audio_phone::Work, _: UnboundedSender<khairan_audio_phone::Said>) -> anyhow::Result<()> {
        anyhow::bail!("no text can be written here")
    }

    async fn speakers(&self, _: &Path) -> anyhow::Result<Vec<khairan_protocol::Turn>> {
        anyhow::bail!("no text can be written here")
    }
}

/// Where the made-up sound and its text are put, by hand, in a simulator.
#[cfg(feature = "made-up")]
fn made_up(data: &Path) -> std::path::PathBuf {
    data.join("made-up")
}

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
        self.0.phone().open_microphone(file, told).await.map_err(|e| NotOpened::Failed(e.to_string())).and_then(opened)
    }

    async fn close(&self) {
        if let Err(e) = self.0.phone().close_microphone().await {
            tracing::error!("the microphone does not close: {e}");
        }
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
        let kotlin = include_str!("../plugin/android/src/main/java/Microphone.kt");
        for word in khairan_protocol::INTERRUPTIONS {
            assert!(lost(word).is_some(), "{word}");
        }
        assert!(swift.contains("case call, app, microphone") && kotlin.contains("{ call, app, microphone }"));
    }

    /// An emulator and a simulator have the computer's microphone. What replaces it there is never in a phone.
    #[test]
    fn a_build_for_users_holds_no_made_up_sound() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin");
        let swift = std::fs::read_to_string(folder.join("ios/Sources/MadeUpMicrophone.swift")).unwrap();
        let code: Vec<&str> = swift.lines().filter(|l| !l.starts_with("//") && !l.trim().is_empty()).collect();
        assert_eq!((code[0], *code.last().unwrap()), ("#if targetEnvironment(simulator)", "#endif"));
        assert_eq!(swift.matches("#endif").count(), 1);
        for built in ["ios/Sources", "android/src/main", "android/src/release"] {
            for file in files(&folder.join(built)) {
                let text = std::fs::read_to_string(&file).unwrap();
                assert!(file.ends_with("MadeUpMicrophone.swift") || !text.contains("made-up"), "{}", file.display());
            }
        }
        assert!(
            include_str!("../../../crates/khairan-audio-phone/src/lib.rs")
                .contains("#[cfg(all(feature = \"made-up\", not(debug_assertions)))]\ncompile_error!")
        );
    }

    fn files(dir: &Path) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
        entries.flat_map(|p| if p.is_dir() { files(&p) } else { vec![p] }).collect()
    }
}
