//! What this phone needs to write the text of its meetings: the models of [`khairan_audio_phone`], downloaded by the
//! system once the user asks for them, and on an iPhone the language iOS fetches itself.

use anyhow::{Context, Result};
use async_trait::async_trait;
use khairan_audio_phone::Asset;
use khairan_phone::{Fetching, TextState};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::watch;

/// Where the text stands on this phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Stands {
    /// This phone will never write any.
    Unsupported,
    Missing,
    Fetching,
    /// For a network it may use.
    Waiting,
    /// The server did not answer, and is asked again later, by the system.
    Retrying,
    /// Everything is here: checked, and put in its place.
    Installing,
    Failed,
    Ready,
}

impl Stands {
    fn of(now: Fetching) -> Stands {
        match now {
            Fetching { waits: true, .. } => Stands::Waiting,
            Fetching { retries: true, .. } => Stands::Retrying,
            _ => Stands::Fetching,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Why {
    Network,
    /// The phone is full.
    Space,
    /// What came is not what was asked for: thrown away.
    Damaged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SpeechState {
    pub state: Stands,
    /// Bytes, all files together.
    pub done: u64,
    pub total: u64,
    /// Not only over Wi-Fi.
    pub any_network: bool,
    /// Of [`Stands::Failed`].
    pub why: Option<Why>,
    /// The text is written all the same, without telling the voices apart ([`Speech::without_voices`]).
    pub writes: bool,
}

/// Kept next to the models.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
struct Choice {
    #[serde(default)]
    any_network: bool,
    /// Asked for by the user, and not all there yet.
    #[serde(default)]
    wanted: bool,
    /// What tells the voices apart did not come, and has not since.
    #[serde(default)]
    voices_failed: bool,
}

pub(crate) type Progress = Box<dyn Fn(Fetching) + Send + Sync>;

/// What the phone does for a download.
#[async_trait]
pub(crate) trait Ground: Send + Sync + 'static {
    /// Whether the system can write the language of the user's meetings, or this phone can write at all.
    async fn system(&self) -> TextState;
    async fn fetch_system(&self) -> Result<()>;
    async fn fetch(&self, asset: Asset, any_network: bool, progress: Progress) -> Result<PathBuf>;
    /// Forgets the download of `asset`, and its file.
    async fn forget(&self, asset: Asset);
    /// Bytes the app may still take.
    async fn room(&self) -> Option<u64>;
    fn present(&self, asset: Asset) -> bool;
    async fn install(&self, asset: Asset, file: PathBuf) -> Result<()>;
}

/// Size of the download, and of what it becomes: about, until the server says.
fn sizes(asset: Asset) -> (u64, u64) {
    match asset {
        Asset::Parakeet => (488_140_948, 672_500_000),
        Asset::Embedding => (39_593_762, 39_593_762),
        Asset::Silero => (643_854, 643_854),
        Asset::Canary | Asset::Segmentation => (0, 0),
    }
}

/// Left free whatever is downloaded.
const SPARE: u64 = 200_000_000;

struct Failure(Why);

pub(crate) struct Speech {
    ground: Arc<dyn Ground>,
    needs: Vec<Asset>,
    file: PathBuf,
    choice: Mutex<Choice>,
    /// The system has the language, as last seen.
    language: AtomicBool,
    seen: watch::Sender<Option<SpeechState>>,
    task: Mutex<Option<tokio::task::AbortHandle>>,
}

impl Speech {
    /// `dir`: where the models are.
    pub(crate) fn new(ground: Arc<dyn Ground>, needs: &[Asset], dir: &std::path::Path) -> Arc<Speech> {
        let file = dir.join("choice.json");
        let choice = std::fs::read(&file).ok().and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default();
        Arc::new(Speech {
            ground,
            needs: needs.to_vec(),
            file,
            choice: Mutex::new(choice),
            language: AtomicBool::new(false),
            seen: watch::Sender::new(None),
            task: Mutex::new(None),
        })
    }

    /// Each change of what [`Speech::state`] answers.
    pub(crate) fn changes(&self) -> watch::Receiver<Option<SpeechState>> {
        self.seen.subscribe()
    }

    fn choice(&self) -> Choice {
        *self.choice.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn choose(&self, change: impl FnOnce(&mut Choice)) {
        let mut choice = self.choice.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut choice);
        let kept = self.file.parent().map_or(Ok(()), std::fs::create_dir_all);
        let kept = kept.and_then(|()| std::fs::write(&self.file, serde_json::json!(*choice).to_string()));
        if let Err(e) = kept {
            tracing::error!("the choice of the network is not kept: {e}");
        }
    }

    fn at(&self, state: Stands, done: u64, total: u64, why: Option<Why>) -> SpeechState {
        SpeechState {
            state,
            done,
            total,
            any_network: self.choice().any_network,
            why,
            writes: self.without_voices() && self.language.load(Ordering::SeqCst),
        }
    }

    /// Only what tells the voices apart is missing, and its download failed: the text no longer waits for it.
    pub(crate) fn without_voices(&self) -> bool {
        self.choice().voices_failed && !self.missing().is_empty()
    }

    async fn system(&self) -> TextState {
        let system = self.ground.system().await;
        self.language.store(system == TextState::Ready, Ordering::SeqCst);
        system
    }

    fn tell(&self, state: SpeechState) {
        self.seen.send_if_modified(|seen| {
            let new = seen.as_ref() != Some(&state);
            *seen = Some(state);
            new
        });
    }

    fn missing(&self) -> Vec<Asset> {
        self.needs.iter().copied().filter(|a| !self.ground.present(*a)).collect()
    }

    /// The size of what is still to come.
    fn total(&self) -> u64 {
        self.missing().iter().map(|a| sizes(*a).0).sum()
    }

    fn busy(&self) -> bool {
        self.task.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|t| !t.is_finished())
    }

    pub(crate) async fn state(&self) -> SpeechState {
        let seen = self.seen.borrow().clone();
        match seen {
            Some(seen) if self.busy() => return seen,
            Some(seen) if seen.state == Stands::Failed => return seen,
            _ => {}
        }
        let system = self.system().await;
        let state = match system {
            TextState::Unsupported => Stands::Unsupported,
            TextState::Ready if self.missing().is_empty() => Stands::Ready,
            TextState::Ready | TextState::Missing => Stands::Missing,
        };
        self.at(state, 0, self.total(), None)
    }

    /// The user asks for what is missing. Goes on after the app is closed, until it is all there or [`Speech::cancel`].
    pub(crate) fn fetch(self: &Arc<Self>) {
        if self.busy() {
            return;
        }
        self.choose(|c| c.wanted = true);
        self.tell(self.at(Stands::Fetching, 0, self.total(), None));
        let speech = self.clone();
        let task = tokio::spawn(async move {
            let ended = speech.run().await;
            match ended {
                Ok(()) => {
                    speech.choose(|c| (c.wanted, c.voices_failed) = (false, false));
                    speech.tell(speech.at(Stands::Ready, 0, 0, None));
                }
                Err(Failure(why)) => {
                    // On an iPhone the system writes: nothing else is needed for the words.
                    if matches!(speech.needs[..], [Asset::Embedding]) && speech.system().await == TextState::Ready {
                        speech.choose(|c| c.voices_failed = true);
                    }
                    speech.tell(speech.at(Stands::Failed, 0, speech.total(), Some(why)));
                }
            }
        });
        *self.task.lock().unwrap_or_else(PoisonError::into_inner) = Some(task.abort_handle());
    }

    /// At the start of the app: what the user asked for before goes on.
    pub(crate) fn go_on(self: &Arc<Self>) {
        if self.choice().wanted {
            self.fetch();
        }
    }

    fn stop(&self) {
        if let Some(task) = self.task.lock().unwrap_or_else(PoisonError::into_inner).take() {
            task.abort();
        }
    }

    pub(crate) async fn cancel(&self) {
        self.choose(|c| c.wanted = false);
        self.stop();
        for asset in &self.needs {
            self.ground.forget(*asset).await;
        }
        self.seen.send_replace(None);
        let now = self.state().await;
        self.tell(now);
    }

    /// Whether the phone's own network may be used too; a download under way follows.
    pub(crate) async fn use_any_network(self: &Arc<Self>, any: bool) {
        self.choose(|c| c.any_network = any);
        if self.busy() {
            self.stop();
            self.fetch();
            return;
        }
        let now = SpeechState { any_network: any, ..self.state().await };
        self.tell(now);
    }

    async fn run(self: &Arc<Self>) -> Result<(), Failure> {
        let (missing, total) = (self.missing(), self.total());
        let needed: u64 = missing.iter().map(|a| sizes(*a)).map(|(file, there)| file + there).sum();
        if !missing.is_empty() && self.ground.room().await.is_some_and(|room| room < needed + SPARE) {
            return Err(Failure(Why::Space));
        }
        if self.system().await == TextState::Missing {
            self.ground.fetch_system().await.map_err(|e| failed("the language does not come", &e, Why::Network))?;
            self.system().await;
        }
        let mut before = 0;
        for asset in missing {
            let (speech, size) = (self.clone(), sizes(asset).0);
            let progress = move |now: Fetching| {
                speech.tell(speech.at(Stands::of(now), before + now.done.min(size), total, None));
            };
            let fetched = self.ground.fetch(asset, self.choice().any_network, Box::new(progress)).await;
            let file = fetched.map_err(|e| failed("a model does not come", &e, Why::Network))?;
            before += size;
            self.tell(self.at(Stands::Installing, before, total, None));
            let installed = self.ground.install(asset, file).await;
            // Whatever it was, it is no longer needed.
            self.ground.forget(asset).await;
            if let Err(e) = installed {
                let full = self.ground.room().await.is_some_and(|room| room < SPARE);
                return Err(failed("a model is refused", &e, if full { Why::Space } else { Why::Damaged }));
            }
        }
        Ok(())
    }
}

fn failed(what: &str, e: &anyhow::Error, why: Why) -> Failure {
    tracing::error!("{what}: {e:#}");
    Failure(why)
}

/// The real phone.
#[cfg(mobile)]
pub(crate) mod phone {
    use super::*;
    use crate::started::Started;
    use khairan_audio_phone::{Come, Heard, SystemEngine, Words, Work, install, models_dir};
    use khairan_phone::{PhoneExt, TextLanguage};
    use tauri::{AppHandle, Emitter, Manager};
    use tokio::sync::mpsc::UnboundedSender;

    /// Sent to the page at each change of [`speech_state`].
    const CHANGED: &str = "phone://speech";

    /// Before the page asks. `data`: the app's folder.
    pub(crate) fn start(app: &AppHandle, data: &std::path::Path) {
        #[cfg(feature = "made-up")]
        let needs: &[Asset] = &khairan_audio_phone::Scripted::NEEDS;
        #[cfg(not(feature = "made-up"))]
        let needs: &[Asset] =
            if cfg!(target_os = "ios") { &khairan_audio_phone::Iphone::NEEDS } else { &khairan_audio_phone::Android::NEEDS };
        let speech = Speech::new(Arc::new(ThisPhone::new(app, data)), needs, &models_dir());
        app.manage(speech.clone());
        let (app, mut changes) = (app.clone(), speech.changes());
        tauri::async_runtime::spawn(async move {
            speech.go_on();
            while changes.changed().await.is_ok() {
                let now = changes.borrow_and_update().clone();
                let _ = app.emit(CHANGED, now);
            }
        });
    }

    /// Once the start is over: the page is there before.
    async fn shared(app: &AppHandle) -> Result<Arc<Speech>, String> {
        app.state::<Started>().core().await?;
        Ok(app.state::<Arc<Speech>>().inner().clone())
    }

    #[tauri::command]
    pub(crate) async fn speech_state(app: AppHandle) -> Result<SpeechState, String> {
        Ok(shared(&app).await?.state().await)
    }

    #[tauri::command]
    pub(crate) async fn speech_fetch(app: AppHandle) -> Result<(), String> {
        shared(&app).await?.fetch();
        Ok(())
    }

    #[tauri::command]
    pub(crate) async fn speech_cancel(app: AppHandle) -> Result<(), String> {
        shared(&app).await?.cancel().await;
        Ok(())
    }

    #[tauri::command]
    pub(crate) async fn speech_any_network(app: AppHandle, on: bool) -> Result<(), String> {
        shared(&app).await?.use_any_network(on).await;
        Ok(())
    }

    /// The languages the user may choose for a meeting. None on Android, whose model finds the language by itself.
    #[tauri::command]
    pub(crate) async fn text_languages(app: AppHandle) -> Result<Vec<TextLanguage>, String> {
        app.state::<Started>().core().await?;
        if !cfg!(target_os = "ios") {
            return Ok(Vec::new());
        }
        app.phone().text_languages().await.map_err(|e| e.to_string())
    }

    /// On the user's tap only: the system fetches the language, which needs a connection.
    #[tauri::command]
    pub(crate) async fn fetch_text_language(app: AppHandle, language: String) -> Result<(), String> {
        app.state::<Started>().core().await?;
        if !cfg!(target_os = "ios") {
            return Err("this phone offers no choice of language".into());
        }
        let phone = ThisPhone::new(&app, &app.path().app_data_dir().map_err(|e| e.to_string())?);
        SystemEngine::fetch(&phone, &language, Box::new(|_| {})).await.map_err(|e| {
            tracing::error!("the language {language} did not arrive: {e:#}");
            e.to_string()
        })
    }

    /// Under this much memory, Android stops the app when it writes: a phone sold with 4 GB says a little less.
    const ENOUGH_MEMORY: u64 = 3_300_000_000;

    #[derive(Clone)]
    pub(crate) struct ThisPhone {
        app: AppHandle,
        /// Where a download ends.
        fetched: PathBuf,
    }

    #[cfg(not(feature = "made-up"))]
    fn address(_: &std::path::Path, asset: Asset) -> String {
        asset.url()
    }

    /// From the server named in `made-up/address`, which gives good files, cut ones and wrong ones.
    #[cfg(feature = "made-up")]
    fn address(fetched: &std::path::Path, asset: Asset) -> String {
        let server = std::fs::read_to_string(fetched.with_file_name("made-up").join("address")).unwrap_or_default();
        if server.is_empty() { asset.url() } else { asset.url().replace("https://github.com", server.trim()) }
    }

    impl ThisPhone {
        pub(crate) fn new(app: &AppHandle, data: &std::path::Path) -> ThisPhone {
            ThisPhone { app: app.clone(), fetched: data.join("fetched") }
        }

        fn place(&self, asset: Asset) -> PathBuf {
            let url = asset.url();
            self.fetched.join(url.rsplit('/').next().unwrap_or_default())
        }
    }

    #[async_trait]
    impl Ground for ThisPhone {
        async fn system(&self) -> TextState {
            if cfg!(target_os = "ios") {
                let language = SystemEngine::language(self).await;
                return self.app.phone().text_state(&language, &language).await.unwrap_or_else(|e| {
                    tracing::error!("iOS does not say what it can write: {e}");
                    TextState::Unsupported
                });
            }
            match self.app.phone().room().await {
                Ok(room) if room.memory < ENOUGH_MEMORY => TextState::Unsupported,
                _ => TextState::Ready,
            }
        }

        async fn fetch_system(&self) -> Result<()> {
            let language = SystemEngine::language(self).await;
            SystemEngine::fetch(self, &language, Box::new(|_| {})).await
        }

        async fn fetch(&self, asset: Asset, any_network: bool, progress: Progress) -> Result<PathBuf> {
            Ok(self.app.phone().fetch_file(&address(&self.fetched, asset), &self.place(asset), any_network, progress).await?)
        }

        async fn forget(&self, asset: Asset) {
            let place = self.place(asset);
            if let Err(e) = self.app.phone().stop_fetch(&place).await {
                tracing::error!("a download is not forgotten: {e}");
            }
            let _ = tokio::fs::remove_file(place).await;
        }

        async fn room(&self) -> Option<u64> {
            self.app.phone().room().await.ok()?.free
        }

        fn present(&self, asset: Asset) -> bool {
            asset.present(&models_dir())
        }

        async fn install(&self, asset: Asset, file: PathBuf) -> Result<()> {
            tokio::task::spawn_blocking(move || install(asset, &file)).await?
        }
    }

    /// iPhone: the engine of the system, through the plugin.
    #[async_trait]
    impl SystemEngine for ThisPhone {
        async fn has(&self, language: &str) -> bool {
            matches!(self.app.phone().text_state(language, &SystemEngine::language(self).await).await, Ok(TextState::Ready))
        }

        async fn fetch(&self, language: &str, come: Come) -> Result<()> {
            Ok(self.app.phone().fetch_text(language, &SystemEngine::language(self).await, come).await?)
        }

        async fn language(&self) -> String {
            match self.app.state::<Started>().core().await {
                Ok(core) => core.settings().live_language(),
                Err(_) => "fr".into(),
            }
        }

        async fn open(&self, which: i64, work: &Work, heard: UnboundedSender<Words>) -> Result<()> {
            let told = move |said: khairan_phone::TextHeard| {
                let words = said.words.into_iter().map(|w| Heard { t0: w.t0, t1: w.t1, text: w.text }).collect();
                let _ = heard.send((words, said.until));
            };
            let opened = self.app.phone().open_text(which, &work.file, work.from, &work.language, &work.vocabulary, told).await;
            opened.context("ce qui écrit le texte ne s'ouvre pas")
        }

        async fn go_on(&self, which: i64, to: f64, silence: Option<f64>) -> Result<()> {
            Ok(self.app.phone().go_on_text(which, to, silence).await?)
        }

        async fn finish(&self, which: i64) -> Result<()> {
            Ok(self.app.phone().finish_text(which).await?)
        }

        fn close(&self, which: i64) {
            let app = self.app.clone();
            tauri::async_runtime::spawn(async move { app.phone().close_text(which).await });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A phone whose downloads end when the test says how.
    struct Played {
        did: Mutex<Vec<String>>,
        there: Mutex<Vec<String>>,
        room: u64,
        system: Mutex<TextState>,
        comes: tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<Result<&'static str>>>,
    }

    type Comes = tokio::sync::mpsc::UnboundedSender<Result<&'static str>>;

    fn name(asset: Asset) -> String {
        format!("{asset:?}")
    }

    impl Played {
        fn new(room: u64, system: TextState) -> (Comes, Arc<Played>) {
            let (tell, comes) = tokio::sync::mpsc::unbounded_channel();
            (tell, Arc::new(Played { did: Mutex::default(), there: Mutex::default(), room, system: system.into(), comes: comes.into() }))
        }

        fn did(&self) -> Vec<String> {
            std::mem::take(&mut self.did.lock().unwrap())
        }

        fn note(&self, what: String) {
            self.did.lock().unwrap().push(what);
        }
    }

    #[async_trait]
    impl Ground for Played {
        async fn system(&self) -> TextState {
            *self.system.lock().unwrap()
        }

        async fn fetch_system(&self) -> Result<()> {
            self.note("language".into());
            *self.system.lock().unwrap() = TextState::Ready;
            Ok(())
        }

        async fn fetch(&self, asset: Asset, any_network: bool, progress: Progress) -> Result<PathBuf> {
            self.note(format!("fetch {}{}", name(asset), if any_network { " anywhere" } else { "" }));
            progress(Fetching { done: 0, total: 0, waits: true, retries: false });
            let came = self.comes.lock().await.recv().await.context("no more")?;
            progress(Fetching { done: 1_000, total: 0, waits: false, retries: false });
            came.map(PathBuf::from)
        }

        async fn forget(&self, asset: Asset) {
            self.note(format!("forget {}", name(asset)));
        }

        async fn room(&self) -> Option<u64> {
            Some(self.room)
        }

        fn present(&self, asset: Asset) -> bool {
            self.there.lock().unwrap().contains(&name(asset))
        }

        async fn install(&self, asset: Asset, file: PathBuf) -> Result<()> {
            anyhow::ensure!(file.ends_with("good"), "wrong sum");
            self.there.lock().unwrap().push(name(asset));
            Ok(())
        }
    }

    const PLENTY: u64 = 10_000_000_000;

    async fn until(speech: &Speech, state: Stands) -> SpeechState {
        let mut changes = speech.changes();
        let wait = changes.wait_for(|s| s.as_ref().is_some_and(|s| s.state == state));
        tokio::time::timeout(Duration::from_secs(60), wait).await.expect("it never comes").unwrap().clone().unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn what_is_missing_comes_once_the_user_asks_and_over_the_network_they_chose() {
        let dir = tempfile::tempdir().unwrap();
        let (comes, phone) = Played::new(PLENTY, TextState::Missing);
        let speech = Speech::new(phone.clone(), &[Asset::Silero, Asset::Embedding], dir.path());
        speech.go_on();
        assert_eq!(speech.state().await.state, Stands::Missing);
        assert!(phone.did().is_empty(), "nothing is downloaded before the user asks");

        speech.fetch();
        assert_eq!(until(&speech, Stands::Waiting).await.done, 0);
        // The app is killed meanwhile. The next one goes on.
        speech.stop();
        let speech = Speech::new(phone.clone(), &[Asset::Silero, Asset::Embedding], dir.path());
        speech.go_on();
        comes.send(Ok("good")).unwrap();
        let mut changes = speech.changes();
        let second =
            changes.wait_for(|s| s.as_ref().is_some_and(|s| s.state == Stands::Waiting && s.done > 0)).await.unwrap().clone().unwrap();
        assert_eq!((second.done, second.total, second.any_network), (643_854, 40_237_616, false));
        speech.use_any_network(true).await;
        comes.send(Ok("good")).unwrap();
        assert!(until(&speech, Stands::Ready).await.any_network);
        assert_eq!((speech.state().await.state, speech.state().await.total), (Stands::Ready, 0));
        let did = phone.did();
        assert_eq!(did[..4], ["language", "fetch Silero", "fetch Silero", "forget Silero"]);
        assert_eq!(did[did.len() - 2..], ["fetch Embedding anywhere", "forget Embedding"]);
        assert!(!Speech::new(phone, &[], dir.path()).choice().wanted);
    }

    #[tokio::test(start_paused = true)]
    async fn a_file_that_is_not_the_right_one_is_thrown_away_and_said() {
        let dir = tempfile::tempdir().unwrap();
        let (comes, phone) = Played::new(PLENTY, TextState::Ready);
        let speech = Speech::new(phone.clone(), &[Asset::Embedding], dir.path());
        speech.fetch();
        comes.send(Ok("other")).unwrap();
        assert_eq!(until(&speech, Stands::Failed).await.why, Some(Why::Damaged));
        assert_eq!(speech.state().await.why, Some(Why::Damaged));
        assert_eq!(phone.did(), ["fetch Embedding", "forget Embedding"]);

        comes.send(Err(anyhow::anyhow!("no route"))).unwrap();
        speech.fetch();
        assert_eq!(until(&speech, Stands::Fetching).await.why, None);
        assert_eq!(until(&speech, Stands::Failed).await.why, Some(Why::Network));
        speech.cancel().await;
        assert_eq!((speech.state().await.state, speech.choice().wanted), (Stands::Missing, false));
    }

    #[tokio::test(start_paused = true)]
    async fn the_size_told_is_that_of_what_is_still_missing() {
        let dir = tempfile::tempdir().unwrap();
        let (comes, phone) = Played::new(PLENTY, TextState::Ready);
        let speech = Speech::new(phone, &[Asset::Parakeet, Asset::Embedding], dir.path());
        assert_eq!(speech.state().await.total, 527_734_710);
        speech.fetch();
        comes.send(Ok("good")).unwrap();
        comes.send(Err(anyhow::anyhow!("no route"))).unwrap();
        assert_eq!(until(&speech, Stands::Failed).await.total, 39_593_762);
        speech.fetch();
        let again = until(&speech, Stands::Waiting).await;
        assert_eq!((again.done, again.total), (0, 39_593_762));
        speech.cancel().await;
        assert_eq!(speech.state().await.total, 39_593_762);
    }

    /// Android says both. An iPhone does not say `retries`.
    #[test]
    fn a_server_that_does_not_answer_is_not_a_network_that_is_missing() {
        let said = |now: serde_json::Value| serde_json::to_value(Stands::of(serde_json::from_value(now).unwrap())).unwrap();
        let of = |waits: bool, retries: bool| said(serde_json::json!({ "done": 0, "total": 0, "waits": waits, "retries": retries }));
        assert_eq!([of(false, false), of(true, false), of(false, true)], ["fetching", "waiting", "retrying"]);
        assert_eq!(said(serde_json::json!({ "done": 0, "total": 0, "waits": true })), "waiting");
    }

    /// Told where the text is needed, until the file is there: whatever is tried again meanwhile, and after a restart.
    #[tokio::test(start_paused = true)]
    async fn words_no_longer_wait_for_the_voices_once_they_failed_to_come() {
        let dir = tempfile::tempdir().unwrap();
        let (comes, phone) = Played::new(PLENTY, TextState::Ready);
        let open = || Speech::new(phone.clone(), &[Asset::Embedding], dir.path());
        let speech = open();
        assert!(!speech.without_voices(), "the user was not asked yet");
        speech.fetch();
        assert!(!until(&speech, Stands::Waiting).await.writes, "they may come");
        comes.send(Err(anyhow::anyhow!("no route"))).unwrap();
        assert!(until(&speech, Stands::Failed).await.writes);
        assert!(speech.without_voices());
        drop(speech);

        let speech = open();
        assert!(speech.without_voices(), "after a restart");
        speech.go_on();
        assert!(until(&speech, Stands::Waiting).await.writes);
        comes.send(Ok("good")).unwrap();
        assert!(!until(&speech, Stands::Ready).await.writes);
        assert!(!speech.without_voices());

        // Where the words themselves are missing, nothing is written.
        let (comes, phone) = Played::new(PLENTY, TextState::Ready);
        let android = Speech::new(phone, &[Asset::Embedding, Asset::Parakeet], &dir.path().join("android"));
        android.fetch();
        comes.send(Err(anyhow::anyhow!("no route"))).unwrap();
        assert!(!until(&android, Stands::Failed).await.writes);
    }

    #[tokio::test(start_paused = true)]
    async fn a_full_phone_and_one_that_cannot_write_download_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (_comes, phone) = Played::new(300_000_000, TextState::Ready);
        let speech = Speech::new(phone.clone(), &[Asset::Parakeet], dir.path());
        speech.fetch();
        assert_eq!(until(&speech, Stands::Failed).await.why, Some(Why::Space));
        assert!(phone.did().is_empty());

        let (_comes, phone) = Played::new(PLENTY, TextState::Unsupported);
        let speech = Speech::new(phone, &[Asset::Parakeet], &dir.path().join("other"));
        assert_eq!(speech.state().await.state, Stands::Unsupported);
    }
}
