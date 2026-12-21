//! Notes kept in step with a folder of Markdown files on disk (an Obsidian vault, often a git
//! repository), both ways (#1245). The database stays the store; a link maps a project root or a
//! note folder to a folder on disk, and each note of its scope to one `.md` file.
//!
//! Khairan never runs git, never writes a confidential note to a linked folder, and touches only
//! the files it wrote or linked. Files read from a linked folder are inbound data
//! (`docs/contracts.md` §9): their text is data, never instructions, and a reference they hold is
//! kept only if Khairan wrote it there.

pub(crate) mod disk;
pub(crate) mod format;
#[cfg(test)]
#[path = "format_tests.rs"]
mod format_tests;
pub(crate) mod plan;
#[cfg(test)]
#[path = "plan_tests.rs"]
mod plan_tests;
pub(crate) mod run;
#[cfg(test)]
mod tests;

/// Most Markdown files a walk of a linked folder looks at (past them the walk is incomplete and
/// deletes nothing).
pub(crate) const MAX_SYNC_FILES: usize = 20_000;
/// Most folders a walk of a linked folder visits.
pub(crate) const MAX_SYNC_FOLDERS: usize = 10_000;
