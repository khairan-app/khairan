//! Reads and writes `.khairan` files.

pub mod limits;
mod template;

pub use template::{ProjectTemplate, TierChoice, TierChoices};

/// Kind of a line of text of a meeting's notes.
pub const NOTE_TEXT: &str = "text";
/// Kind of a "mark this moment" line of a meeting's notes.
pub const NOTE_MARK: &str = "mark";
