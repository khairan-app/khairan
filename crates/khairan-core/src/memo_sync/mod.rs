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
pub(crate) mod worker;
#[cfg(test)]
#[path = "worker_tests.rs"]
mod worker_tests;

pub(crate) use worker::{SyncQueue, spawn};

/// Most Markdown files a walk of a linked folder looks at (past them the walk is incomplete and
/// deletes nothing).
pub(crate) const MAX_SYNC_FILES: usize = 20_000;
/// Most folders a walk of a linked folder visits.
pub(crate) const MAX_SYNC_FOLDERS: usize = 10_000;

impl crate::core::Core {
    /// The link as the interface shows it: its row, its counts, whether its folder is in git.
    pub(crate) fn memo_sync_link(&self, link: &crate::db::memo_sync::LinkRow) -> anyhow::Result<crate::model::MemoSyncLink> {
        let db = &self.inner.db;
        let (files, withheld) = db.sync_link_counts(link)?;
        Ok(crate::model::MemoSyncLink {
            id: link.id,
            project_id: link.project_id,
            folder_id: link.folder_id,
            dir: link.dir.clone(),
            state: link.state,
            last_sync_at: link.last_sync_at.clone(),
            last_error: link.last_error.clone(),
            files,
            conflicts: db.sync_conflicts(link.id)?,
            withheld,
            pending_deletions: link.pending_deletions,
            file_errors: link.file_errors.clone(),
            git: disk::in_git(std::path::Path::new(&link.dir)),
        })
    }
}
