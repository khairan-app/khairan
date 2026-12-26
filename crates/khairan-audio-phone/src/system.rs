//! What writes the text on an iPhone: the system's own engine, which hears the recording in one go and gives words.

use crate::engine::{Said, Work};
use crate::utterances::{Utterances, by_loudness};
use crate::words::{Heard, Sentences};
use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use khairan_audio_common::filters::{VocabularyCorrector, normalize_letters};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;

/// Words, and the second before which nothing more will be heard.
pub type Words = (Vec<Heard>, f64);

/// Told how much of a language has come.
pub type Come = Box<dyn Fn(f64) + Send + Sync>;

/// The system's engine, in its own code. It reads the recording itself.
#[async_trait]
pub trait SystemEngine: Send + Sync + 'static {
    /// Whether it can write `language` now.
    async fn has(&self, language: &str) -> bool;

    /// Asks the system for what `language` needs, and waits for it. `come`: how much of it is there, from 0 to 1, now and then.
    async fn fetch(&self, language: &str, come: Come) -> Result<()>;

    /// The language of the user's meetings.
    async fn language(&self) -> String;

    /// Starts to listen to a recording, from `work.from` on. `which` names this listening from then on.
    async fn open(&self, which: i64, work: &Work, heard: UnboundedSender<Words>) -> Result<()>;

    /// Listens up to the second `to`. `silence`, just before it: nobody speaks at that second, and all that was said before
    /// it is given.
    async fn go_on(&self, which: i64, to: f64, silence: Option<f64>) -> Result<()>;

    /// Gives all that is left.
    async fn finish(&self, which: i64) -> Result<()>;

    /// Stops at once, finished or not, or not even open yet. Returns before it is done.
    fn close(&self, which: i64);
}

static NEXT: AtomicI64 = AtomicI64::new(1);

const LOOK: Duration = Duration::from_millis(200);
/// Longest wait for a little more of a language.
const NOTHING_COMES: Duration = Duration::from_secs(180);
/// Said to the user: the core has it in English.
const NO_LANGUAGE: &str = "ce téléphone n'a pas pu télécharger la langue de cette réunion : connectez-le à Internet, puis réessayez";
/// Longest answer: an engine that is silent for longer is started again.
const PATIENCE: Duration = Duration::from_secs(120);
/// After the end of a voice, where the engine is asked for what it heard.
const AFTER_S: f64 = 0.3;
/// Asked at the very end of what it was given, Apple's engine waits for more before it answers.
const JUST_BEFORE_S: f64 = 0.05;
/// Somebody who speaks for longer is not in a silence where the utterance is cut.
const CUT_S: f64 = 22.0;

/// Closes what it opened, however the writing ends.
struct Open {
    engine: Arc<dyn SystemEngine>,
    which: i64,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.engine.close(self.which);
    }
}

struct Page {
    sentences: Sentences,
    heard: UnboundedReceiver<Words>,
    until: f64,
    corrector: VocabularyCorrector,
    language: String,
    said: UnboundedSender<Said>,
}

impl Page {
    fn turn(&mut self) -> Result<()> {
        while let Ok(words) = self.heard.try_recv() {
            self.hear(words);
        }
        for sentence in self.sentences.whole(self.until) {
            self.say(sentence)?;
        }
        Ok(())
    }

    fn hear(&mut self, (words, until): Words) {
        self.sentences.hear(words);
        self.until = self.until.max(until);
    }

    fn say(&self, said: Said) -> Result<()> {
        let text = self.corrector.correct(&normalize_letters(&said.text, Some(&self.language)));
        Ok(self.said.send(Said { text, ..said })?)
    }
}

async fn soon<T>(answer: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(PATIENCE, answer).await.context("ce qui écrit le texte ne répond plus")?
}

/// The texts of the other meetings wait meanwhile: a language of which nothing comes any more is given up. The system may go on
/// fetching it, and has it at the next try.
async fn fetch(engine: &Arc<dyn SystemEngine>, language: &str) -> Result<()> {
    let moved = Arc::new(Mutex::new((0.0, Instant::now())));
    let last = moved.clone();
    let come = move |share| {
        let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
        if share > last.0 {
            *last = (share, Instant::now());
        }
    };
    let mut fetching = engine.fetch(language, Box::new(come));
    loop {
        let until = moved.lock().unwrap_or_else(PoisonError::into_inner).1 + NOTHING_COMES;
        if until <= Instant::now() {
            bail!(NO_LANGUAGE);
        }
        tokio::select! {
            ended = &mut fetching => return ended,
            () = tokio::time::sleep_until(until) => {}
        }
    }
}

pub(crate) async fn write(engine: &Arc<dyn SystemEngine>, work: Work, said: UnboundedSender<Said>) -> Result<()> {
    if !engine.has(&work.language).await {
        // A meeting in another language than the user's.
        fetch(engine, &work.language).await?;
    }
    let mut utterances = Utterances::open(&work.file, work.from, work.silence_ms, by_loudness())?;
    let (tell, heard) = unbounded_channel();
    let which = NEXT.fetch_add(1, Ordering::Relaxed);
    let open = Open { engine: engine.clone(), which };
    soon(engine.open(which, &work, tell)).await?;
    let mut page = Page {
        sentences: Sentences::default(),
        heard,
        until: work.from,
        corrector: VocabularyCorrector::new(&work.vocabulary),
        language: work.language,
        said,
    };
    loop {
        let before = utterances.position();
        if work.to.is_some_and(|to| before >= to) {
            break;
        }
        match utterances.next()? {
            Some(ended) => {
                let silence =
                    ended.last().filter(|u| u.duration() < CUT_S).map(|u| (u.t1() + AFTER_S).clamp(before, utterances.position()));
                for u in &ended {
                    page.sentences.voice(u.t0(), u.t1());
                }
                // Asked before it is given what comes after the silence: it would cut the word that starts there.
                if let Some(at) = silence {
                    soon(engine.go_on(which, at, Some(at - JUST_BEFORE_S))).await?;
                }
                soon(engine.go_on(which, utterances.position(), None)).await?;
            }
            None if work.to.is_some() => break,
            None => tokio::select! {
                () = tokio::time::sleep(LOOK) => {}
                Some(words) = page.heard.recv() => page.hear(words),
            },
        }
        page.turn()?;
    }
    for u in utterances.end() {
        page.sentences.voice(u.t0(), u.t1());
    }
    soon(engine.finish(open.which)).await?;
    page.turn()?;
    if let Some(last) = page.sentences.rest() {
        page.say(last)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::RATE;
    use std::io::Write;
    use std::path::Path;

    /// Hears a word a second while somebody speaks, and gives them at a silence, or once ten are kept.
    #[derive(Default)]
    struct Played {
        asked: Mutex<Vec<String>>,
        at: Mutex<f64>,
        kept: Mutex<Vec<Heard>>,
        tell: Mutex<Option<UnboundedSender<Words>>>,
        /// The language comes by quarters, one after each of these waits: all of it with four.
        comes: Option<Vec<Duration>>,
    }

    impl Played {
        fn give(&self, until: f64) {
            let words = std::mem::take(&mut *self.kept.lock().unwrap());
            self.tell.lock().unwrap().as_ref().unwrap().send((words, until)).unwrap();
        }
    }

    #[async_trait]
    impl SystemEngine for Played {
        async fn has(&self, _: &str) -> bool {
            self.comes.is_none()
        }

        async fn fetch(&self, _: &str, come: Come) -> Result<()> {
            let waits = self.comes.as_deref().expect("it is there");
            for (i, wait) in (1..).zip(waits) {
                tokio::time::sleep(*wait).await;
                come(f64::from(i) / 4.0);
            }
            if waits.len() < 4 { std::future::pending().await } else { Ok(()) }
        }

        async fn language(&self) -> String {
            "fr".into()
        }

        async fn open(&self, _: i64, work: &Work, heard: UnboundedSender<Words>) -> Result<()> {
            self.asked.lock().unwrap().push(format!("open {} {}", work.from, work.language));
            *self.at.lock().unwrap() = work.from;
            *self.tell.lock().unwrap() = Some(heard);
            Ok(())
        }

        async fn go_on(&self, _: i64, to: f64, silence: Option<f64>) -> Result<()> {
            let from = std::mem::replace(&mut *self.at.lock().unwrap(), to);
            // The voice of `sound`: two seconds out of four.
            if from.rem_euclid(4.0) < 2.0 {
                self.kept.lock().unwrap().push(Heard { t0: from, t1: to, text: format!(" brindil{from}") });
            }
            if let Some(at) = silence {
                // Apple's own cuts the word that starts after it once it was given it, and never answers at the very end
                // of what it has.
                assert!(at < to && to - at < 0.1, "asked at {at}, given {to}");
                self.give(at);
            }
            Ok(())
        }

        async fn finish(&self, _: i64) -> Result<()> {
            self.give(*self.at.lock().unwrap());
            Ok(())
        }

        fn close(&self, _: i64) {
            self.asked.lock().unwrap().push("close".into());
        }
    }

    /// Four seconds: two of a voice, two of silence.
    fn sound() -> Vec<u8> {
        (0..4 * RATE).flat_map(|i| (if i < 2 * RATE && i % 2 == 0 { 8_000i16 } else { 0 }).to_le_bytes()).collect()
    }

    fn work(file: &Path, from: f64, to: Option<f64>) -> Work {
        Work { file: file.into(), from, to, language: "fr".into(), vocabulary: vec![], silence_ms: 800 }
    }

    #[tokio::test(start_paused = true)]
    async fn each_silence_gives_a_sentence_while_the_recording_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("me.wav");
        std::fs::write(&file, [0; 44]).unwrap();
        let played = Arc::new(Played::default());
        let engine: Arc<dyn SystemEngine> = played.clone();
        let (tell, mut said) = unbounded_channel();
        let live = work(&file, 0.0, None);
        let writing = tokio::spawn(async move { write(&engine, live, tell).await });
        for n in [0.0, 4.0] {
            std::fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(&sound()).unwrap();
            let s = tokio::time::timeout(Duration::from_secs(60), said.recv()).await.expect("no sentence").unwrap();
            assert!(s.t0 >= n && s.t1 <= n + 2.5, "{s:?}");
            assert_eq!(s.text, format!("brindil{n} brindil{}", n + 1.0));
        }
        writing.abort();
        assert!(writing.await.unwrap_err().is_cancelled());
        assert_eq!(*played.asked.lock().unwrap(), ["open 0 fr", "close"]);
    }

    /// How long a recording waits for its language to come, and how that ends.
    async fn waits_for(quarters: &[u64]) -> (u64, Result<()>) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("me.wav");
        std::fs::write(&file, [&[0; 44], sound().as_slice()].concat()).unwrap();
        let comes = quarters.iter().map(|m| Duration::from_secs(m * 60)).collect();
        let engine: Arc<dyn SystemEngine> = Arc::new(Played { comes: Some(comes), ..Played::default() });
        let (asked, (tell, _said)) = (Instant::now(), unbounded_channel());
        let ended = tokio::time::timeout(Duration::from_secs(3_600), write(&engine, work(&file, 0.0, Some(4.0)), tell)).await;
        (asked.elapsed().as_secs() / 60, ended.expect("for ever"))
    }

    #[tokio::test(start_paused = true)]
    async fn a_language_that_no_longer_comes_is_not_waited_for() {
        for (quarters, minutes) in [(&[][..], 3), (&[2, 2], 7)] {
            let (waited, ended) = waits_for(quarters).await;
            assert_eq!((waited, ended.unwrap_err().to_string().as_str()), (minutes, NO_LANGUAGE), "{quarters:?}");
        }
        let (waited, ended) = waits_for(&[2, 2, 2, 2]).await;
        assert_eq!((waited, ended.is_ok()), (8, true), "slowly, but it comes");
    }

    #[tokio::test(start_paused = true)]
    async fn a_stopped_recording_is_written_to_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("me.wav");
        let voice = sound();
        std::fs::write(&file, [&[0; 44], voice.as_slice(), &voice[..3 * RATE]].concat()).unwrap();
        let engine: Arc<dyn SystemEngine> = Arc::new(Played::default());
        let (tell, mut said) = unbounded_channel();
        write(&engine, work(&file, 1.0, Some(5.5)), tell).await.unwrap();
        let texts: Vec<_> = std::iter::from_fn(|| said.try_recv().ok()).map(|s| s.text).collect();
        assert_eq!(texts, ["brindil1", "brindil4 brindil5"]);
    }
}
