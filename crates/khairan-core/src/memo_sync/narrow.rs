//! What a save's pass looks at (#1386): the rows of the saved notes and, on disk, their files, the
//! folders they are in or go to (names only) and the files they embed. The planner then works from
//! that as it works from the whole folder. As soon as something is not as the rows know it, there is
//! no such view: the pass looks at everything, and settles it.

use super::attachments;
use super::disk;
use super::plan::{DiskView, Snapshot, folder_dirs};
use crate::core::Core;
use crate::db::memo_sync::{LinkRow, ScopeNote, SyncRow};
use crate::db::memo_sync_attachments::{CopyRow, CopyState};
use crate::model::{MemoFolder, MemoSyncState};
use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// What the plan of a save's pass works from.
pub(super) struct Narrow {
    pub notes: Vec<ScopeNote>,
    pub rows: Vec<SyncRow>,
    pub folders: Vec<MemoFolder>,
    pub copies: Vec<CopyRow>,
    pub view: DiskView,
}

fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

/// The folders listed so far, and what they hold, added to the view.
struct Listed<'a> {
    root: &'a Path,
    folders: HashMap<String, disk::Listing>,
}

impl Listed<'_> {
    /// Lists the folder `dir` (`""`: the root), the folders above it listed already; one that is not there holds nothing.
    /// Whether it was not listed yet. `None`: it cannot be read.
    fn open(&mut self, dir: &str, view: &mut DiskView) -> Option<bool> {
        if self.folders.contains_key(dir) {
            return Some(false);
        }
        let (parent, name) = dir.rsplit_once('/').unwrap_or(("", dir));
        let is_there = dir.is_empty() || self.folders.get(parent).is_some_and(|p| p.dirs.contains(name));
        let listing = if is_there { disk::list(self.root, dir)? } else { disk::Listing::default() };
        let under = |name: &String| if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
        view.dirs.extend(listing.dirs.iter().map(under));
        view.names.extend(listing.files.iter().map(under));
        view.leftovers.extend(listing.leftovers.iter().map(under));
        self.folders.insert(dir.to_string(), listing);
        Some(is_there)
    }

    /// Whether the file `rel` is there, spelled as such: it and every folder above it.
    fn holds(&mut self, rel: &str, view: &mut DiskView) -> bool {
        let mut at = String::new();
        let mut parts = rel.split('/').peekable();
        while let Some(part) = parts.next() {
            if self.open(&at, view).is_none() {
                return false;
            }
            let Some(listing) = self.folders.get(&at) else { return false };
            if parts.peek().is_none() {
                return listing.files.contains(part);
            }
            if !listing.dirs.contains(part) {
                return false;
            }
            at = if at.is_empty() { part.to_string() } else { format!("{at}/{part}") };
        }
        false
    }
}

/// Whether the file `rel` still has this size and modification time.
fn is_as(root: &Path, rel: &str, size: u64, mtime_ns: i64) -> bool {
    disk::stat_embedded(root, rel).is_some_and(|s| (s.size, s.mtime_ns) == (size, mtime_ns))
}

impl Core {
    /// What a pass of the notes `ids` of `link` needs to look at. `None`: only the whole folder tells what to do. That is the
    /// case of a link that did not end its last pass well; of a note that is not to be written, or whose file is not where its
    /// row says or does not look as the row knows it; and of an embed or an attachment still to be found, read or copied.
    pub(super) fn narrow_look(&self, link: &LinkRow, ids: &[i64]) -> Result<Option<Narrow>> {
        let db = &self.inner.db;
        let is_settled = link.state == MemoSyncState::Active
            && link.last_sync_at.is_some()
            && link.last_error.is_none()
            && link.file_errors.is_empty()
            && !self.inner.memo_sync.had_failed(link.id);
        let root = Path::new(&link.dir);
        if !is_settled || !std::fs::symlink_metadata(root).is_ok_and(|m| m.is_dir()) {
            return Ok(None);
        }
        let ids: Vec<i64> = ids.iter().copied().collect::<HashSet<_>>().into_iter().collect();
        let (notes, rows, folders) = db.sync_scope_of(link, &ids)?;
        if notes.len() != ids.len() || notes.iter().any(|n| n.deleted || n.secret) {
            return Ok(None);
        }

        let mut view = DiskView { complete: true, ..DiskView::default() };
        let mut listed = Listed { root, folders: HashMap::new() };
        if listed.open("", &mut view).is_none() {
            return Ok(None);
        }
        for row in &rows {
            let Some(rel) = row.rel_path.as_deref() else { continue };
            let Some(stat) = disk::stat_embedded(root, rel) else { return Ok(None) };
            let is_synced =
                row.disk_sha256.is_some() && row.disk_size == i64::try_from(stat.size).ok() && row.disk_mtime_ns == Some(stat.mtime_ns);
            if !is_synced || !listed.holds(rel, &mut view) {
                return Ok(None);
            }
            view.stats.push(stat);
        }
        // With no file of a saved note to show that the folder is the one linked (not an empty mount point), another one does.
        if view.stats.is_empty() {
            let some = db.sync_some_paths(link.id)?;
            if !some.is_empty() && !some.iter().any(|rel| disk::stat_embedded(root, rel).is_some()) {
                return Ok(None);
            }
        }

        // The folders from the root to each note's: what a folder is called on disk depends on those listed above it.
        let snapshot = Snapshot {
            link: link.clone(),
            notes,
            rows,
            folders,
            elsewhere: HashMap::new(),
            strays: HashMap::new(),
            origins: HashMap::new(),
            deletions_confirmed: false,
            recently_trashed: 0,
        };
        let parents: HashMap<i64, Option<i64>> = snapshot.folders.iter().map(|f| (f.id, f.parent_id)).collect();
        let dirs = loop {
            let dirs = folder_dirs(&snapshot, &view);
            let mut is_more = false;
            for note in &snapshot.notes {
                let mut chain = Vec::new();
                let mut at = note.folder_id;
                while at != link.folder_id && at.is_some() {
                    chain.push(at);
                    at = at.and_then(|f| parents.get(&f).copied().flatten());
                }
                chain.push(link.folder_id);
                for folder in chain.into_iter().rev() {
                    let Some(dir) = dirs.get(&folder) else { return Ok(None) };
                    let Some(is_new) = listed.open(dir, &mut view) else { return Ok(None) };
                    is_more |= is_new;
                }
            }
            if !is_more {
                break dirs;
            }
        };

        let copies = db.attachment_copies_of(link.id, &ids)?;
        let is_copy_there = |c: &CopyRow| c.state == CopyState::Live && c.error.is_none() && is_as(root, &c.path, c.size, c.mtime_ns);
        if !copies.iter().all(is_copy_there) {
            return Ok(None);
        }
        for note in &snapshot.notes {
            let row = snapshot.rows.iter().find(|r| r.memo_id == note.id);
            let rel = row.and_then(|r| r.rel_path.as_deref());
            let Some(dir) = dirs.get(&note.folder_id) else { return Ok(None) };
            let moves = rel.is_some_and(|rel| dir_of(rel) != dir);
            let embeds = db.memo_embed_reads(note.id)?;
            let are_read = embeds.iter().all(|e| match e {
                (Some((path, size, mtime)), None) => is_as(root, path, *size, *mtime),
                _ => false,
            });
            // What an embed means, and how a copy is cited, depend on where the note's file is.
            let has_files = !embeds.is_empty() || copies.iter().any(|c| c.memo_id == note.id);
            if !are_read || (has_files && (moves || rel.is_none())) {
                return Ok(None);
            }
            let Some(memo) = db.public_memo(note.id)? else { return Ok(None) };
            if attachments::waits_for_a_copy(db, note.id, &memo.body, &copies)? {
                return Ok(None);
            }
            // A new name: none that a row has, should its file be gone.
            if moves || rel.is_none() || row.is_some_and(|r| r.synced_title != note.title) {
                view.names.extend(db.sync_paths_in(link.id, dir)?);
            }
        }
        view.stats.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        view.stats.dedup();
        let Snapshot { notes, rows, folders, .. } = snapshot;
        Ok(Some(Narrow { notes, rows, folders, copies, view }))
    }
}
