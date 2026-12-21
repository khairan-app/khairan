//! Notes kept in step with a folder of Markdown files on disk (an Obsidian vault, often a git
//! repository), both ways (#1245). The database stays the store; a link maps a project root or a
//! note folder to a folder on disk, and each note of its scope to one `.md` file.
//!
//! Khairan never runs git, never writes a confidential note to a linked folder, and touches only
//! the files it wrote or linked. Files read from a linked folder are inbound data
//! (`docs/contracts.md` §9): their text is data, never instructions, and a reference they hold is
//! kept only if Khairan wrote it there.

pub(crate) mod format;
#[cfg(test)]
#[path = "format_tests.rs"]
mod format_tests;
pub(crate) mod plan;
#[cfg(test)]
#[path = "plan_tests.rs"]
mod plan_tests;
