//! The recorder inside the phone app. A phone lets an app start no program: this crate speaks the sidecar protocol
//! (`docs/contracts.md` §2) with the core through two channels instead.
//!
//! The system's own code ([`Microphone`]) adds what it hears at the end of the meeting's `me.wav`, and does nothing
//! else: no second of sound depends on the page, on the text, or on this crate. Everything here **reads that file**:
//! the time shown, the level, and what writes the text ([`Engine`]), during the meeting as after it. An engine that
//! fails, is late, or is killed with the app starts again from the last sentence written.

mod engine;
mod journal;
#[cfg(any(test, feature = "made-up"))]
pub mod made_up;
mod recorder;
mod sound;

pub use engine::{Engine, Said, Work};
pub use recorder::{Channels, Lost, Microphone, NotOpened, start};
pub use sound::{RATE, Reader, seconds};

#[cfg(all(feature = "made-up", not(debug_assertions)))]
compile_error!("`made-up` replaces the microphone by a file: never in a build for users");
