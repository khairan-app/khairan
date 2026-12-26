//! Notes kept in step with a folder of Markdown files on disk (an Obsidian vault, often a git
//! repository), both ways (#1245). The database stays the store; a link maps a project root or a
//! note folder to a folder on disk, and each note of its scope to one `.md` file.
//!
//! Khairan never runs git, never writes a confidential note to a linked folder, and touches only
//! the files it wrote or linked. Files read from a linked folder are inbound data
//! (`docs/contracts.md` §9): their text is data, never instructions, and a reference they hold is
//! kept only if Khairan wrote it there.

pub(crate) mod attachments;
#[cfg(test)]
#[path = "attachments_tests.rs"]
mod attachments_tests;
mod claims;
pub(crate) mod disk;
pub(crate) mod embeds;
#[cfg(test)]
#[path = "embeds_tests.rs"]
mod embeds_tests;
pub(crate) mod format;
#[cfg(test)]
#[path = "format_tests.rs"]
mod format_tests;
#[cfg(test)]
#[path = "link_tests.rs"]
mod link_tests;
mod narrow;
pub(crate) mod plan;
#[cfg(test)]
#[path = "plan_tests.rs"]
mod plan_tests;
pub(crate) mod poll;
#[cfg(test)]
#[path = "poll_tests.rs"]
mod poll_tests;
pub(crate) mod renames;
#[cfg(test)]
#[path = "renames_tests.rs"]
mod renames_tests;
pub(crate) mod run;
#[cfg(test)]
#[path = "save_tests.rs"]
mod save_tests;
#[cfg(test)]
mod tests;
pub(crate) mod wikilinks;
#[cfg(test)]
#[path = "wikilinks_tests.rs"]
mod wikilinks_tests;
pub(crate) mod worker;
#[cfg(test)]
#[path = "worker_tests.rs"]
mod worker_tests;

pub(crate) use worker::{SyncQueue, spawn};

use crate::core::Core;
use crate::db::memo_sync::LinkRow;
use crate::device_sync::service::is_by_the_space;
use crate::events::CoreEvent;
use crate::model::{MemoSyncDeletions, MemoSyncLink, MemoSyncPreview, MemoSyncState};
use anyhow::{Context, Result, bail};
use plan::Scope;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

/// Most Markdown files a walk of a linked folder looks at (past them the walk is incomplete and
/// deletes nothing).
pub(crate) const MAX_SYNC_FILES: usize = 20_000;
/// Most folders a walk of a linked folder visits.
pub(crate) const MAX_SYNC_FOLDERS: usize = 10_000;

impl Core {
    /// The link as the interface shows it: its row, its counts, whether its folder is in git.
    pub(crate) fn memo_sync_link(&self, link: &LinkRow) -> Result<MemoSyncLink> {
        let db = &self.inner.db;
        let (files, withheld) = db.sync_link_counts(link)?;
        Ok(MemoSyncLink {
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
            kept_by: if link.state == MemoSyncState::PausedElsewhere { db.sync_folder_keeper(link.id)? } else { None },
            waiting: !link.state.paused() && db.sync_is_first_reading()?,
            file_errors: link.file_errors.clone(),
            git: disk::in_git(Path::new(&link.dir)),
            pending_wikilinks: self.pending_wikilinks(link)?,
        })
    }

    /// The folder `dir` as a link would take it: canonical, not Khairan's data folder, neither
    /// linked already nor inside or around a linked folder, nor by the one the user's devices
    /// exchange their encrypted files in.
    fn free_sync_dir(&self, dir: &str) -> Result<PathBuf> {
        let dir = disk::canonical_dir(dir)?;
        for link in self.inner.db.sync_links()? {
            let other = Path::new(&link.dir);
            if other == dir {
                bail!("ce dossier est déjà synchronisé");
            }
            if dir.starts_with(other) || other.starts_with(&dir) {
                bail!("ce dossier est dans un dossier déjà synchronisé, ou en contient un");
            }
        }
        if is_by_the_space(&self.inner.db, &dir)? {
            bail!("ce dossier contient les fichiers chiffrés de votre espace en ligne, ou en fait partie");
        }
        Ok(dir)
    }

    /// What the folder `dir` holds, before linking it: only names and sizes are read (no file is
    /// opened).
    ///
    /// # Errors
    ///
    /// A path that is not absolute, missing or not a folder, Khairan's data folder, a folder
    /// already linked or inside or around a linked one.
    pub fn inspect_memo_sync_folder(&self, dir: &str) -> Result<MemoSyncPreview> {
        let dir = self.free_sync_dir(dir)?;
        let view = disk::walk(&dir);
        Ok(MemoSyncPreview {
            name: dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            git: disk::in_git(&dir),
            notes: view.stats.len(),
            truncated: !view.complete,
            dir: dir.to_string_lossy().into_owned(),
        })
    }

    /// Links the folder `dir` to the root of the project `project` or to the note folder
    /// `folder` (exactly one of them). The first pass runs in the background: notes are written
    /// to the folder and its Markdown files become notes (`steno://memo-sync` tells how it went).
    ///
    /// # Errors
    ///
    /// Both or neither of `project` and `folder`; an unknown, confidential or archived project (a
    /// folder's: its project's); a scope inside or around a linked one; the refusals of
    /// [`Core::inspect_memo_sync_folder`].
    pub fn link_memo_folder(&self, dir: &str, project: Option<i64>, folder: Option<i64>) -> Result<MemoSyncLink> {
        let db = &self.inner.db;
        let owner = match (project, folder) {
            (Some(p), None) => Some(p),
            (None, Some(f)) => db.memo_folder(f)?.context("dossier introuvable")?.project_id,
            _ => bail!("choisissez un projet ou un dossier de notes à synchroniser"),
        };
        if let Some(p) = owner {
            let p = db.get_project(p)?.context("projet introuvable")?;
            if p.confidential {
                bail!("un projet confidentiel ne peut pas être synchronisé");
            }
            if p.archived {
                bail!("ce projet est archivé");
            }
        }
        if db.sync_scope_taken(project, folder)? {
            bail!("ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un");
        }
        let dir = self.free_sync_dir(dir)?;
        let id = db.insert_sync_link(&dir.to_string_lossy(), project, folder)?;
        let link = self.memo_sync_link(&db.sync_link(id)?.context("dossier synchronisé introuvable")?)?;
        self.inner.emit(CoreEvent::MemoSync(link.clone()));
        self.inner.memo_sync.link_dirty(id);
        Ok(link)
    }

    /// Drops the link `id` and what it knew of its files: the notes and the files stay as they are.
    ///
    /// # Errors
    ///
    /// « dossier synchronisé introuvable » for an unknown link.
    pub fn unlink_memo_folder(&self, id: i64) -> Result<()> {
        let db = &self.inner.db;
        let link = db.sync_link(id)?;
        if !db.delete_sync_link(id)? {
            bail!("dossier synchronisé introuvable");
        }
        // The other devices are not to take it for one that this device keeps.
        if let Some(link) = link
            && let Some(sync) = db.device_sync_state()?
            && let Err(e) = claims::take_back(Path::new(&link.dir), &sync.device.to_string())
        {
            tracing::warn!("notes sync: {e:#}");
        }
        Ok(())
    }

    /// Every link, oldest first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list_memo_sync_links(&self) -> Result<Vec<MemoSyncLink>> {
        self.inner.db.sync_links()?.iter().map(|l| self.memo_sync_link(l)).collect()
    }

    /// Resumes a paused link: after many files disappeared, `deletions` says what to do with
    /// their notes (`trash`: to the 30-day trash; `restore`: their files written again); a link
    /// paused because its project was confidential goes on once it is public again; a missing
    /// folder is looked for again; a folder left to another device of the user is kept by this one
    /// from now on, instead of that one, or beside it when it is another folder (`apart`). The pass
    /// runs now in the process that syncs (the heartbeat owner), otherwise it waits for it.
    ///
    /// # Errors
    ///
    /// An unknown link, `deletions` missing for files gone, a project still confidential, devices
    /// that are not in step for the first time yet, what another device keeps in the folder linked
    /// to another one here.
    pub fn resume_memo_sync(&self, id: i64, deletions: Option<MemoSyncDeletions>, apart: bool) -> Result<MemoSyncLink> {
        let db = &self.inner.db;
        let link = db.sync_link(id)?.context("dossier synchronisé introuvable")?;
        if db.sync_is_first_reading()? {
            bail!("vos appareils se synchronisent pour la première fois : réessayez ensuite");
        }
        let mut confirmed = false;
        match link.state {
            MemoSyncState::PausedDeletions => match deletions {
                None => bail!("choisissez quoi faire des fichiers disparus"),
                Some(MemoSyncDeletions::Trash) => confirmed = true,
                Some(MemoSyncDeletions::Restore) => self.forget_missing_files(&link)?,
            },
            MemoSyncState::PausedConfidential if db.sync_link_secret(&link)? => {
                bail!("le projet est confidentiel : rien n'est écrit dans ce dossier")
            }
            MemoSyncState::PausedElsewhere => {
                db.sync_keep_folder(id, apart)?;
                self.forget_replaced_copies(&link)?;
                // The other devices are told now: the one that kept it leaves it.
                self.inner.device_sync.look_now();
            }
            _ => {}
        }
        if link.state == MemoSyncState::PausedDeletions {
            self.inner.memo_sync.reset_trashes(id);
        }
        if link.state.paused() && !matches!(link.state, MemoSyncState::Missing | MemoSyncState::PausedElsewhere) {
            db.set_sync_link_state(id, MemoSyncState::Active, 0, None, &[])?;
        }
        if self.inner.owns_heartbeat.load(Ordering::SeqCst) {
            if self.reconcile(id, &Scope::All, confirmed)?.needs_full {
                self.inner.memo_sync.link_dirty(id);
            }
        } else {
            self.inner.memo_sync.link_dirty(id);
        }
        self.memo_sync_link(&db.sync_link(id)?.context("dossier synchronisé introuvable")?)
    }

    /// One poll of every linked folder, now, in this thread, whichever process owns the heartbeat
    /// (performance tests: the background loop polls by itself). Returns how many files changed
    /// on disk the passes were about.
    #[doc(hidden)]
    pub fn poll_memo_sync_now(&self) -> usize {
        poll::poll_links(self, &|| (tokio::time::Instant::now(), poll::wall_ns())).1
    }

    /// One full pass of the link `id`, now, in this thread (performance tests).
    ///
    /// # Errors
    ///
    /// An unknown link, database errors.
    #[doc(hidden)]
    pub fn sync_memo_folder_now(&self, id: i64) -> Result<()> {
        self.reconcile_link(id, &Scope::All).map(|_| ())
    }

    /// The pass a save makes: the link `id`'s notes `notes` only, now, in this thread
    /// (performance tests: the background loop makes it after a save's debounce).
    ///
    /// # Errors
    ///
    /// An unknown link, database errors.
    #[doc(hidden)]
    pub fn sync_memo_notes_now(&self, id: i64, notes: &[i64]) -> Result<()> {
        self.reconcile_link(id, &Scope::Notes(notes.to_vec())).map(|_| ())
    }

    /// Another device kept the link's folder: a copy of an attachment that its note does not cite any more, and whose file
    /// changed since, was replaced there. What is known of it here is forgotten, and the file left as it is.
    fn forget_replaced_copies(&self, link: &LinkRow) -> Result<()> {
        let db = &self.inner.db;
        let root = Path::new(&link.dir);
        for copy in db.attachment_copies(link.id)? {
            let as_it_was = disk::stat_embedded(root, &copy.path).is_none_or(|s| (s.size, s.mtime_ns) == (copy.size, copy.mtime_ns));
            if !as_it_was && !attachments::is_cited(db, copy.memo_id, copy.file_id)? {
                db.forget_attachment_copy(link.id, copy.memo_id, copy.file_id)?;
            }
        }
        Ok(())
    }

    /// The rows of the link's files gone from its folder lose their file: the next pass writes
    /// those notes again, under a name free on disk.
    fn forget_missing_files(&self, link: &LinkRow) -> Result<()> {
        let db = &self.inner.db;
        let root = Path::new(&link.dir);
        let (_, rows, _) = db.sync_scope(link)?;
        for row in rows {
            let Some(rel) = row.rel_path.as_deref() else { continue };
            if std::fs::symlink_metadata(root.join(rel)).is_err() {
                db.upsert_sync_row(&crate::db::memo_sync::SyncRow {
                    rel_path: None,
                    disk_sha256: None,
                    disk_size: None,
                    disk_mtime_ns: None,
                    ..row
                })?;
            }
        }
        Ok(())
    }
}
