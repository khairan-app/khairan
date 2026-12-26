//! What telling the voices apart costs on this computer, and how right it is: `measure <recording.wav> <script.json>`,
//! with the models of `KHAIRAN_MODELS_DIR`. The script lists the sentences of the recording and who says each; it
//! plays the system's engine. With `parakeet` last, that model writes the text instead.

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use khairan_audio_phone::{Android, Come, Engine, Heard, Iphone, SystemEngine, Words, Work, seconds};
use khairan_protocol::Turn;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

#[derive(Clone, Deserialize)]
struct Script {
    sentences: Vec<Sentence>,
}

#[derive(Clone, Deserialize)]
struct Sentence {
    t0: f64,
    t1: f64,
    text: String,
    speaker: String,
}

struct Reads {
    left: Mutex<Vec<Sentence>>,
    tell: Mutex<Option<UnboundedSender<Words>>>,
}

impl Reads {
    fn give(&self, until: f64) -> Result<()> {
        let mut left = self.left.lock().unwrap_or_else(|e| e.into_inner());
        let count = left.iter().take_while(|s| s.t1 <= until).count();
        let words = left.drain(..count).map(|s| Heard { t0: s.t0, t1: s.t1, text: s.text }).collect();
        let tell = self.tell.lock().unwrap_or_else(|e| e.into_inner());
        Ok(tell.as_ref().context("not open")?.send((words, until))?)
    }
}

#[async_trait]
impl SystemEngine for Reads {
    async fn has(&self, _: &str) -> bool {
        true
    }

    async fn fetch(&self, _: &str, _: Come) -> Result<()> {
        Ok(())
    }

    async fn language(&self) -> String {
        "fr".into()
    }

    async fn open(&self, _: i64, _: &Work, heard: UnboundedSender<Words>) -> Result<()> {
        *self.tell.lock().unwrap_or_else(|e| e.into_inner()) = Some(heard);
        Ok(())
    }

    async fn go_on(&self, _: i64, _: f64, silence: Option<f64>) -> Result<()> {
        silence.map_or(Ok(()), |at| self.give(at))
    }

    async fn finish(&self, _: i64) -> Result<()> {
        self.give(f64::MAX)
    }

    fn close(&self, _: i64) {}
}

/// The part of what is said that goes to the right voice, each voice found standing for the person it is heard most as.
fn right(script: &Script, turns: &[Turn]) -> (usize, f64) {
    let mut by_voice: HashMap<&str, HashMap<&str, f64>> = HashMap::new();
    for s in &script.sentences {
        for t in turns {
            let both = s.t1.min(t.t1) - s.t0.max(t.t0);
            if both > 0.0 {
                *by_voice.entry(&t.speaker).or_default().entry(&s.speaker).or_default() += both;
            }
        }
    }
    let good: f64 = by_voice.values().map(|people| people.values().copied().fold(0.0, f64::max)).sum();
    (by_voice.len(), good / script.sentences.iter().map(|s| s.t1 - s.t0).sum::<f64>())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, script, engine @ ..] = args.as_slice() else { bail!("measure <recording.wav> <script.json> [parakeet]") };
    let script: Script = serde_json::from_slice(&std::fs::read(script)?)?;
    let dir = tempfile::tempdir()?;
    let copy = dir.path().join("me.wav");
    std::fs::copy(file, &copy)?;
    let engine: Arc<dyn Engine> = if engine.is_empty() {
        let reads = Reads { left: Mutex::new(script.sentences.clone()), tell: Mutex::default() };
        Arc::new(Iphone::new(Arc::new(reads), Box::new(|| false)))
    } else {
        Arc::new(Android::default())
    };
    let (tell, mut said) = unbounded_channel();
    let (started, total) = (Instant::now(), seconds(&copy));
    let work = Work { file: copy.clone(), from: 0.0, to: Some(total), language: "fr".into(), vocabulary: vec![], silence_ms: 800 };
    engine.write(work, tell).await?;
    let written = started.elapsed().as_secs_f64();
    let turns = engine.speakers(&copy).await?;
    let (voices, right) = right(&script, &turns);
    let mut count = 0;
    while let Some(s) = said.recv().await {
        count += 1;
        let who = turns.iter().find(|t| t.t0 == s.t0).map_or("?", |t| &t.speaker);
        println!("{:.2}\t{:.2}\t{who}\t{}", s.t0, s.t1, s.text);
    }
    eprintln!(
        "{total:.0} s of sound: {count} sentences written and measured in {written:.1} s, then {voices} voices found in {:.2} s, {:.1} % right",
        started.elapsed().as_secs_f64() - written,
        right * 100.0
    );
    Ok(())
}
