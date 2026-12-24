//! What writes the text and tells the voices apart on each phone.

use crate::engine::{Engine, Said, Work};
use crate::local::{self, Parakeet, away};
use crate::system::{self, SystemEngine};
use crate::voices;
use anyhow::{Context, Result};
use async_trait::async_trait;
use khairan_audio_common::models::{ASR_NAME, Asset, models_dir};
use khairan_protocol::Turn;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

/// How often what writes the text is looked for, as long as it is missing.
const LOOK: Duration = Duration::from_secs(1);

async fn there(assets: &[Asset]) {
    while assets.iter().any(|a| !a.present(&models_dir())) {
        tokio::time::sleep(LOOK).await;
    }
}

/// What `write` writes, each sentence once its voice is measured.
async fn with_voices(
    file: PathBuf,
    said: UnboundedSender<Said>,
    write: impl AsyncFnOnce(UnboundedSender<Said>) -> Result<()>,
) -> Result<()> {
    let (tell, written) = unbounded_channel();
    // It ends by itself once nothing more is written.
    let measured = tokio::task::spawn_blocking(move || local::measure_voices(&file, written, &said));
    write(tell).await?;
    measured.await?
}

async fn speakers(file: &Path) -> Result<Vec<Turn>> {
    let dir = file.parent().context("a recording in no folder")?.to_path_buf();
    Ok(tokio::task::spawn_blocking(move || voices::turns(&voices::noted(&dir))).await?)
}

/// Android: Khairan's own models do everything.
#[derive(Default)]
#[expect(missing_debug_implementations, reason = "holds a model, which has no Debug")]
pub struct Android {
    parakeet: Parakeet,
}

impl Android {
    /// The models it needs, the small ones first.
    pub const NEEDS: [Asset; 3] = [Asset::Silero, Asset::Embedding, Asset::Parakeet];
}

#[async_trait]
impl Engine for Android {
    async fn ready(&self) -> String {
        there(&Self::NEEDS).await;
        ASR_NAME.into()
    }

    async fn write(&self, work: Work, said: UnboundedSender<Said>) -> Result<()> {
        let parakeet = self.parakeet.clone();
        with_voices(work.file.clone(), said, async |tell| away(move |wanted| parakeet.write(&work, &tell, &wanted)).await).await
    }

    async fn speakers(&self, file: &Path) -> Result<Vec<Turn>> {
        speakers(file).await
    }
}

/// The voices told apart as on a phone, under the text of a script: for an emulator without the model that writes.
#[cfg(feature = "made-up")]
#[derive(Debug)]
pub struct Scripted(pub crate::made_up::MadeUp);

#[cfg(feature = "made-up")]
impl Scripted {
    pub const NEEDS: [Asset; 1] = [Asset::Embedding];
}

#[cfg(feature = "made-up")]
#[async_trait]
impl Engine for Scripted {
    async fn ready(&self) -> String {
        there(&Self::NEEDS).await;
        self.0.ready().await
    }

    async fn write(&self, work: Work, said: UnboundedSender<Said>) -> Result<()> {
        with_voices(work.file.clone(), said, async |tell| self.0.write(work, tell).await).await
    }

    async fn speakers(&self, file: &Path) -> Result<Vec<Turn>> {
        speakers(file).await
    }
}

/// iPhone: the system writes the text.
#[expect(missing_debug_implementations, reason = "holds the system's engine")]
pub struct Iphone {
    system: Arc<dyn SystemEngine>,
}

impl Iphone {
    /// The model that measures the voices.
    pub const NEEDS: [Asset; 1] = [Asset::Embedding];

    #[must_use]
    pub fn new(system: Arc<dyn SystemEngine>) -> Iphone {
        Iphone { system }
    }
}

#[async_trait]
impl Engine for Iphone {
    async fn ready(&self) -> String {
        while !self.system.has(&self.system.language().await).await {
            tokio::time::sleep(LOOK).await;
        }
        there(&Self::NEEDS).await;
        "apple".into()
    }

    async fn write(&self, work: Work, said: UnboundedSender<Said>) -> Result<()> {
        with_voices(work.file.clone(), said, async |tell| system::write(&self.system, work, tell).await).await
    }

    async fn speakers(&self, file: &Path) -> Result<Vec<Turn>> {
        speakers(file).await
    }
}
