//! The files the notes of a linked folder embed by their path (`![[image.png]]`,
//! `![](attachments/image.png)`, #1277): each becomes an attachment of its note, read from the
//! folder. The note's text stays as typed on both sides; `memo_embeds` says which attachment an
//! embed means.
//!
//! A file is read when it was never read for that embed, or when its size or modification time is
//! not what it was then: a pass or a poll with nothing changed opens none, and an attachment the
//! user deletes, or a file refused, is not taken again until the file changes. A file gone from the
//! folder leaves its attachment in the note.

use super::disk;
use super::format::name_key;
use super::plan::{DiskStat, DiskView};
use crate::core::Core;
use crate::db::embeds::{EmbedRead, EmbedRow};
use crate::memo_files::MAX_BYTES;
use crate::memo_import::{normalize_confined_path, sha256_hex};
use crate::model::MemoSyncFileError;
use anyhow::Result;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// Files one pass reads at most, and their bytes: a first link of a folder full of images leaves
/// the others to the next polls, so a note saved meanwhile reaches its file.
pub(super) const MAX_FILES: usize = if cfg!(test) { 3 } else { 200 };
pub(super) const MAX_PASS_BYTES: u64 = 256 << 20;

pub(super) fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// The names of the files the notes embed, as [`disk::walk_for`] takes them.
pub(super) fn names(rows: &[EmbedRow]) -> HashSet<String> {
    rows.iter().map(|r| name_key(name_of(&r.target))).collect()
}

/// The files a walk saw, by what an embed may name them.
struct Files<'a> {
    by_path: HashMap<String, &'a DiskStat>,
    /// `None`: several files have that name.
    by_name: HashMap<String, Option<&'a DiskStat>>,
}

impl<'a> Files<'a> {
    fn new(view: &'a DiskView) -> Files<'a> {
        let mut files = Files { by_path: HashMap::new(), by_name: HashMap::new() };
        for f in &view.files {
            files.by_path.insert(name_key(&f.rel_path), f);
            // A walk cut short may have missed another file of that name.
            if view.complete {
                files.by_name.entry(name_key(name_of(&f.rel_path))).and_modify(|e| *e = None).or_insert(Some(f));
            }
        }
        files
    }

    /// The file `target` means in the note at `note_path`: next to the note, else from the root of
    /// the folder, else the only file of that name. Never one outside the folder.
    fn meant(&self, note_path: &str, target: &str) -> Option<&'a DiskStat> {
        let dir = note_path.rsplit_once('/').map_or("", |(d, _)| d);
        let at = |base: &str| self.by_path.get(&name_key(&normalize_confined_path(base, target)?)).copied();
        at(dir).or_else(|| at("")).or_else(|| {
            let inside = !target.starts_with('/') && !target.split(['/', '\\']).any(|p| p == "..");
            self.by_name.get(&name_key(name_of(target))).copied().flatten().filter(|_| inside)
        })
    }
}

/// The files that the notes show, by [`name_key`]: those read for them, and those of `view` still to be ([`MAX_FILES`]).
pub(super) fn shown(rows: &[EmbedRow], view: &DiskView) -> HashSet<String> {
    let files = Files::new(view);
    let read = rows.iter().filter_map(|row| Some(name_key(&row.read.as_ref()?.0)));
    let meant = rows.iter().filter_map(|row| Some(name_key(&files.meant(&row.note_path, &row.target)?.rel_path)));
    read.chain(meant).collect()
}

/// The embeds whose file is to be read, by file. `retry`: those refused too.
pub(super) fn due<'a>(rows: &'a [EmbedRow], view: &'a DiskView, retry: bool) -> BTreeMap<&'a str, (&'a DiskStat, Vec<&'a EmbedRow>)> {
    let mut out: BTreeMap<&str, (&DiskStat, Vec<&EmbedRow>)> = BTreeMap::new();
    if view.files.is_empty() {
        return out;
    }
    let files = Files::new(view);
    for row in rows {
        let Some(f) = files.meant(&row.note_path, &row.target) else { continue };
        let known = row.read.as_ref().is_some_and(|(p, s, m)| (p.as_str(), *s, *m) == (f.rel_path.as_str(), f.size, f.mtime_ns));
        if !known || (retry && row.error.is_some()) {
            out.entry(&f.rel_path).or_insert_with(|| (f, Vec::new())).1.push(row);
        }
    }
    out
}

impl Core {
    /// Reads the files the notes of the link embed and that are new or changed in `view`, and makes
    /// them attachments of these notes. Returns how many embeds got an attachment.
    pub(super) fn take_embeds(&self, root: &Path, view: &DiskView, rows: &[EmbedRow], retry: bool) -> Result<usize> {
        let (mut taken, mut bytes_read) = (0, 0);
        let mut replaced: Vec<String> = Vec::new();
        for (path, (stat, rows)) in due(rows, view, retry).into_iter().take(MAX_FILES) {
            if self.inner.shutdown.is_cancelled() || (bytes_read > 0 && bytes_read + stat.size > MAX_PASS_BYTES) {
                break;
            }
            // Too large: refused on its size, without reading it.
            let read = if stat.size > MAX_BYTES as u64 {
                Err(format!("« {} » dépasse {} Mo", name_of(path), MAX_BYTES / 1024 / 1024))
            } else {
                bytes_read += stat.size;
                disk::read_embedded(root, path, MAX_BYTES as u64).map_err(|e| format!("chemin illisible : {e}"))
            };
            let sha = read.as_ref().ok().map(|b| sha256_hex(b));
            for row in rows {
                let file = match (&read, &sha) {
                    (Ok(bytes), Some(sha)) => self.attach_embedded(row, name_of(path), bytes, sha),
                    (Err(e), _) => Err(e.clone()),
                    (Ok(_), None) => continue,
                };
                let error = file.as_ref().err().map(String::as_str);
                let done = EmbedRead { file: file.as_ref().ok().copied(), path, size: stat.size, mtime_ns: stat.mtime_ns, error };
                let kept = self.inner.db.set_embed(row.memo_id, &row.target, &done)?;
                let now = done.file.filter(|_| kept).map(|(id, _)| id);
                taken += usize::from(now.is_some() && now != row.file_id);
                // The attachment it meant before, or the one just made for an embed gone meanwhile.
                let old = if kept { row.file_id.filter(|_| row.made) } else { done.file.filter(|(_, made)| *made).map(|(id, _)| id) };
                if let Some(old) = old.filter(|old| error.is_none() && now != Some(*old)) {
                    replaced.extend(self.inner.db.delete_replaced_file(old)?);
                }
            }
        }
        if !replaced.is_empty() {
            crate::memo_files::release(&self.inner.db, &replaced);
            crate::maintenance::backups_outdated(&self.inner.db);
        }
        Ok(taken)
    }

    /// The attachment of `row`'s note holding `bytes`, and whether the sync made it: the one it has
    /// already with that content, else a new one.
    fn attach_embedded(&self, row: &EmbedRow, name: &str, bytes: &[u8], sha: &str) -> Result<(i64, bool), String> {
        let had = self.inner.db.memo_file_of_content(row.memo_id, sha).map_err(|e| e.to_string())?;
        if let Some(id) = had {
            // Two embeds of one image share its attachment, whoever made it.
            let made = self.inner.db.made_by_sync(id).map_err(|e| e.to_string())?;
            return Ok((id, made));
        }
        self.store_memo_file_quiet(row.memo_id, name, bytes).map(|f| (f.id, true)).map_err(|e| e.to_string())
    }
}

/// The files refused, for the link's errors: one per file.
pub(super) fn refusals(rows: &[EmbedRow], lang: &str) -> Vec<MemoSyncFileError> {
    let refused: BTreeMap<&str, &str> = rows.iter().filter_map(|r| Some((r.read.as_ref()?.0.as_str(), r.error.as_deref()?))).collect();
    refused.into_iter().map(|(p, e)| MemoSyncFileError { path: p.to_string(), error: crate::i18n_messages::localize(lang, e) }).collect()
}
