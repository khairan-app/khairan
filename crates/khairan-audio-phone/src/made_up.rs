//! A made-up engine: it "reads" in the recording the sentences a JSON file next to the made-up sound lists. For the
//! systems the real ones do not run on (a simulator, an emulator, the tests).

use crate::engine::{Engine, Said, Work};
use crate::sound::seconds;
use anyhow::{Context, Result};
use async_trait::async_trait;
use khairan_protocol::Turn;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

/// What the made-up sound says, and who says it.
#[derive(Debug, Clone, Deserialize)]
pub struct Script {
    /// The sound starts over after this many seconds.
    pub seconds: f64,
    pub sentences: Vec<Sentence>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sentence {
    pub t0: f64,
    pub t1: f64,
    pub text: String,
    #[serde(default)]
    pub speaker: String,
}

impl Script {
    /// The sentences that start in `from..to`, the script being played over and over.
    fn said(&self, from: f64, to: f64) -> impl Iterator<Item = (Said, String)> + '_ {
        let turns = (0u32..).map(|n| f64::from(n) * self.seconds.max(1.0)).take_while(move |start| *start < to);
        turns
            .flat_map(|start| {
                self.sentences.iter().map(move |s| (Said { t0: start + s.t0, t1: start + s.t1, text: s.text.clone() }, s.speaker.clone()))
            })
            .filter(move |(s, _)| s.t0 >= from && s.t0 < to)
    }
}

/// Reads `script` once it is there: until then, no text can be written, as with a model still to come.
#[derive(Debug, Clone)]
pub struct MadeUp {
    pub script: PathBuf,
}

impl MadeUp {
    fn read(&self) -> Result<Script> {
        serde_json::from_slice(&std::fs::read(&self.script)?).context("made-up text")
    }
}

const LOOK: Duration = Duration::from_millis(100);

#[async_trait]
impl Engine for MadeUp {
    async fn ready(&self) -> String {
        while !self.script.is_file() {
            tokio::time::sleep(LOOK).await;
        }
        "made-up".into()
    }

    async fn write(&self, work: Work, said: UnboundedSender<Said>) -> Result<()> {
        let script = self.read()?;
        let mut from = work.from;
        loop {
            let there = seconds(&work.file).min(work.to.unwrap_or(f64::MAX));
            for (sentence, _) in script.said(from, there) {
                // Not said to its end yet; cut by the end of the recording when that is all there will ever be.
                if sentence.t1 > there && work.to.is_none() {
                    break;
                }
                from = sentence.t1;
                said.send(Said { t1: sentence.t1.min(there), ..sentence })?;
            }
            if work.to.is_some() {
                return Ok(());
            }
            tokio::time::sleep(LOOK).await;
        }
    }

    async fn speakers(&self, file: &Path) -> Result<Vec<Turn>> {
        let all = self.read()?;
        Ok(all.said(0.0, seconds(file)).map(|(s, speaker)| Turn { speaker, t0: s.t0, t1: s.t1 }).collect())
    }
}
