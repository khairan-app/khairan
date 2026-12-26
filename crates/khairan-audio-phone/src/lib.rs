//! The recorder inside the phone app. A phone lets an app start no program: this crate speaks the sidecar protocol
//! (`docs/contracts.md` §2) with the core through two channels instead.
//!
//! The system's own code ([`Microphone`]) adds what it hears at the end of the meeting's `me.wav`, and does nothing
//! else: no second of sound depends on the page, on the text, or on this crate. Everything here **reads that file**:
//! the time shown, the level, and what writes the text ([`Engine`]), during the meeting as after it. An engine that
//! fails, is late, or is killed with the app starts again from the last sentence written.

mod engine;
mod journal;
#[cfg(feature = "models")]
mod local;
#[cfg(any(test, feature = "made-up"))]
pub mod made_up;
#[cfg(feature = "models")]
mod phones;
mod recorder;
mod sound;
#[cfg(feature = "models")]
mod system;
#[cfg(feature = "models")]
mod utterances;
#[cfg(feature = "models")]
mod voices;
#[cfg(feature = "models")]
mod words;
#[cfg(feature = "models")]
pub mod wrist;

pub use engine::{Engine, Said, Work};
#[cfg(feature = "models")]
pub use khairan_audio_common::models::{Asset, install, keep_in, models_dir};
#[cfg(all(feature = "models", feature = "made-up"))]
pub use phones::Scripted;
#[cfg(feature = "models")]
pub use phones::{Android, Iphone, WithoutVoices};
pub use recorder::{Channels, Lost, Microphone, NotOpened, sound_left, start};
pub use sound::{RATE, Reader, seconds};
#[cfg(feature = "models")]
pub use system::{Come, SystemEngine, Words};
#[cfg(feature = "models")]
pub use words::Heard;

#[cfg(all(feature = "made-up", not(debug_assertions)))]
compile_error!("`made-up` replaces the microphone by a file: never in a build for users");
