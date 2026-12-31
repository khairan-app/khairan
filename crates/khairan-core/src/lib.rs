//! Cœur de Khairan : base SQLite, réglages, file de tâches, adaptateurs d'agent,
//! détection du mot d'appel, compte rendu et corrélation.
//!
//! Aucun nom de fournisseur d'IA ne doit apparaître hors de `agents/`.
// The core is a library: it reports through `tracing` or its return values, and leaves the
// standard error stream to the program that embeds it.
#![deny(clippy::print_stderr)]

pub(crate) mod action_check;
pub mod agents;
pub mod api;
pub(crate) mod assist;
pub mod calendar_sources;
pub mod context;
pub mod core;
pub(crate) mod correlate;
pub(crate) mod day_text;
pub mod db;
pub(crate) mod device_sync;
pub mod doctor;
pub(crate) mod echo;
pub mod events;
pub mod export;
pub mod i18n;
pub mod i18n_messages;
pub(crate) mod inbound;
pub(crate) mod instructions;
pub(crate) mod jobs;
pub mod live;
pub mod local_model;
pub(crate) mod local_summary;
pub mod logs;
pub(crate) mod maintenance;
pub mod meeting_audio;
pub mod memo_files;
pub mod memo_import;
pub(crate) mod memo_sync;
pub mod model;
pub mod old_app;
pub mod outside;
pub mod paths;
pub mod permissions;
pub mod planning;
pub(crate) mod points;
pub mod policy;
pub(crate) mod project_status;
pub(crate) mod prompts;
pub mod quota;
pub mod recording_import;
pub mod report;
pub(crate) mod rewrite;
pub mod settings;
pub mod share;
pub mod sidecar;
#[cfg(all(test, unix))]
mod test_programs;
pub(crate) mod text;
pub(crate) mod time_limit;
pub mod transcript_batch;
pub mod transcript_import;
pub(crate) mod translate;
mod translate_transcript;
pub mod updates;
pub(crate) mod voices;
pub mod wake;
#[cfg(windows)]
pub(crate) mod win32;
pub mod wrist;

pub(crate) use db::Db;
/// Bounded file reads for the programs built on the core (the `steno` CLI): the same check as the
/// core's own inputs (`docs/contracts.md` §9).
pub use inbound::bytes::read_bounded_file;
/// Bounded line reads and text checks for the programs built on the core (the MCP server of the
/// `steno` CLI): the same checks as the core's own inputs (`docs/contracts.md` §9).
pub use inbound::{
    lines::read_bounded_line,
    text::{MAX_MEETING_TITLE_CHARS, checked_line, meeting_title_arg},
};

/// Horodatage courant au format ISO 8601 avec fuseau local.
pub fn now_iso() -> String {
    khairan_protocol::iso8601(&jiff::ZonedDateTime::now())
}
