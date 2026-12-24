//! What writes the text of a recording.

use anyhow::Result;
use async_trait::async_trait;
use khairan_protocol::Turn;
use std::path::{Path, PathBuf};
use tokio::sync::mpsc::UnboundedSender;

/// A recording to write the text of.
#[derive(Debug, Clone, PartialEq)]
pub struct Work {
    pub file: PathBuf,
    /// The text before this second is written.
    pub from: f64,
    /// The last second, `None`: the recording goes on, and is followed.
    pub to: Option<f64>,
    /// ISO code of the language spoken.
    pub language: String,
    /// Names and words of the user, spelled their way.
    pub vocabulary: Vec<String>,
    /// The silence that ends a sentence.
    pub silence_ms: u32,
}

/// A sentence, in seconds of the recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub t0: f64,
    pub t1: f64,
    pub text: String,
}

/// Dropping a future of an engine stops what it was doing.
#[async_trait]
pub trait Engine: Send + Sync + 'static {
    /// Waits until a text can be written here (its model is there), and names what writes it.
    async fn ready(&self) -> String;

    /// Writes the text of `work`, sentence after sentence, in order.
    async fn write(&self, work: Work, said: UnboundedSender<Said>) -> Result<()>;

    /// Who speaks when.
    async fn speakers(&self, file: &Path) -> Result<Vec<Turn>>;
}
