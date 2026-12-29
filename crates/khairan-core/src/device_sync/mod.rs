//! Sync between the user's own devices (D-023): the projects, note folders, notes and finished
//! meetings of one person on several computers, directly from one to another or through encrypted
//! files in a folder of their online space. No account, no server of the project, nothing on by
//! default.
//!
//! What never leaves: audio (attachments included), what is confidential, private or echo sentences,
//! private lines of the notepad, meetings that are not finished, but for the title of the one a computer listens to
//! ([`listening`]). What is received starts nothing: no AI call, no notification, no export. A question the user puts from
//! their phone is apart ([`questions`]).
//!
//! - [`stamp`], [`value`], [`state`]: what a device knows of each object, and how what two devices know
//!   is merged; [`transcript`]: how the sentences of a meeting are. No database, no network.
//! - [`wire`]: what they send each other.
//! - [`exchange`]: how one reads the other, whatever links them; [`later`]: when the contents of attachments come to a phone.
//! - [`engine`]: what this device's own database answers to it (`db::device_sync`).
//! - [`identity`]: the key that names this device, and the group it is in.
//! - [`direct`]: the direct way, over a connection between two devices.
//! - [`space`]: the other one, through encrypted files in a folder of their online space.
//! - [`questions`]: what a phone asks the AI of a computer, by the direct way, and [`answers`]: those a computer was asked;
//!   [`listening`]: the meeting a computer listens to, as it tells a phone.
//! - [`host`]: what both need of the core.
//! - [`service`]: when each device is gone to, what the settings page shows, and what it asks.

pub(crate) mod answers;
pub(crate) mod direct;
pub(crate) mod engine;
pub(crate) mod exchange;
pub(crate) mod host;
pub(crate) mod identity;
pub(crate) mod later;
pub(crate) mod listening;
#[cfg(test)]
pub(crate) mod memory;
pub(crate) mod questions;
pub(crate) mod service;
pub(crate) mod space;
pub(crate) mod stamp;
pub(crate) mod state;
pub(crate) mod transcript;
pub(crate) mod value;
pub(crate) mod wire;
