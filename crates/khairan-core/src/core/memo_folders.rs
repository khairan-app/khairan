//! Nested folders of notes (#1221): created, renamed, moved and deleted by the user, inside a
//! project or outside any project. A folder has no confidentiality of its own: its notes follow
//! their project's rules (`db::memo_folders`). Every write tells the lists and the tree with
//! `steno://memos` ([`MemosChanged::many`]).

use super::Core;
use crate::events::{CoreEvent, MemosChanged};
use crate::inbound::text::{checked_line, single_line};
use crate::model::{MemoFolder, MemoFolderTree};
use anyhow::{Result, anyhow, bail};

/// Characters of a folder's name.
pub(crate) const MAX_FOLDER_NAME_CHARS: usize = 200;

/// A folder's name as the user typed it: one line, trimmed, 1 to 200 characters, without `/` (a
/// folder is named by its path, `Lectures/Romans`, in imports and in `steno mcp`).
///
/// # Errors
///
/// An empty name, one of more than 200 characters, and one with a `/`.
pub(crate) fn checked_folder_name(name: &str) -> Result<String> {
    let name = checked_line("nom du dossier", name, MAX_FOLDER_NAME_CHARS)?;
    if name.is_empty() {
        bail!("le nom du dossier est vide");
    }
    if name.contains('/') {
        bail!("le nom d'un dossier ne contient pas de « / »");
    }
    Ok(name)
}

/// A folder's name from a path segment of an import (#1221): one line, cut to 200 characters; `None`
/// when nothing is left. A segment never holds a `/` (the path is split on it); a `\` is kept.
pub(crate) fn imported_folder_name(segment: &str) -> Option<String> {
    let name: String = single_line(segment, usize::MAX).chars().take(MAX_FOLDER_NAME_CHARS).collect();
    let name = name.trim().replace('/', " ");
    (!name.is_empty()).then_some(name)
}

impl Core {
    /// Every folder with its note counts, and the counts of each project's root (#1221): the
    /// sidebar's tree. Confidential notes count (the user's own tree); trashed ones do not.
    ///
    /// # Errors
    ///
    /// A database error.
    pub fn memo_folder_tree(&self) -> Result<MemoFolderTree> {
        self.inner.db.memo_folder_tree()
    }

    fn folder_now(&self, id: i64) -> Result<MemoFolder> {
        self.inner.db.memo_folder(id)?.ok_or_else(|| anyhow!("dossier introuvable"))
    }

    /// Creates a folder under `parent`, or at the root of `project` (`None`: « No project »), after
    /// its siblings. A `project` given with a `parent` must be the parent's.
    ///
    /// # Errors
    ///
    /// The name's (`checked_folder_name`), an unknown parent or project, an archived project, a
    /// name a sibling already has (case aside), and a folder deeper than 24 levels.
    pub fn create_memo_folder(&self, name: &str, parent: Option<i64>, project: Option<i64>) -> Result<MemoFolder> {
        let name = checked_folder_name(name)?;
        let id = self.inner.db.create_memo_folder(&name, parent, project)?;
        self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        self.folder_now(id)
    }

    /// Renames a folder.
    ///
    /// # Errors
    ///
    /// The name's (`checked_folder_name`), an unknown folder, and a name a sibling already has.
    pub fn rename_memo_folder(&self, id: i64, name: &str) -> Result<MemoFolder> {
        let name = checked_folder_name(name)?;
        if self.inner.db.rename_memo_folder(id, &name)? {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        self.folder_now(id)
    }

    /// Moves a folder under `parent`, or to the root of `project` (`None`: « No project »), at
    /// `position` among its new siblings (after them when `None`). Its sub-folders and its notes go
    /// with it; another project's rules apply to the notes (a confidential project makes them
    /// confidential, and the runs about them stop; leaving one never makes them public).
    ///
    /// # Errors
    ///
    /// An unknown folder, parent or project, an archived project, a parent that is the folder or
    /// one of its sub-folders, a name a new sibling already has, a tree deeper than 24 levels, and
    /// a move that would put a folder synced with a folder on disk inside another synced scope.
    pub fn move_memo_folder(&self, id: i64, parent: Option<i64>, project: Option<i64>, position: Option<i64>) -> Result<MemoFolder> {
        if self.inner.db.folder_move_nests_links(id, parent, project)? {
            bail!("ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un");
        }
        let moved = self.inner.db.move_memo_folder(id, parent, project, position)?;
        self.inner.stop_runs(&moved.withdrawn);
        self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        self.folder_now(id)
    }

    /// Deletes a folder and its sub-folders: their notes go to the 30-day trash (D-018), their runs
    /// stop, and a note restored later goes back to its project's root. A link of the folder (or
    /// of a sub-folder) with a folder on disk is dropped with it; the files stay. Returns how many notes went
    /// to the trash.
    ///
    /// # Errors
    ///
    /// « dossier introuvable » for an unknown folder.
    pub fn delete_memo_folder(&self, id: i64) -> Result<u64> {
        let deleted = self.inner.db.delete_memo_folder(id)?;
        self.inner.stop_runs(&deleted.withdrawn);
        self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        Ok(u64::try_from(deleted.trashed).unwrap_or(u64::MAX))
    }
}
