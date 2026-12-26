//! The files attached in Khairan to the notes of a linked folder (#1277): each one a note's text
//! cites (`steno:file/<id>`) gets a copy in the folder, and the note's file cites that copy by its
//! path relative to the note, so that Obsidian and any other editor show it. The database keeps the
//! `steno:` address: it is turned into the path when the file is rendered ([`Copies::place`]) and
//! back when it is read ([`Copies::read_back`]).
//!
//! Khairan never writes over a file of the folder it did not write, nor removes one: a name taken
//! gives way to the next free one, and a file already there with the same content is used as it is.
//! A copy changed on disk becomes a new attachment of its note; one removed there is not written
//! again, unless the note's file went too and is, and the attachment stays in the note.

use super::disk::{self, WriteRefused};
use super::embeds::{MAX_FILES, MAX_PASS_BYTES, name_of};
use super::format::{addresses, name_key};
use super::plan::{DiskStat, DiskView};
use crate::core::{Core, MemoConflict, checked_body};
use crate::db::Db;
use crate::db::device_sync::Written;
use crate::db::embeds::EmbedRow;
use crate::db::memo_sync::{Stray, SyncRow};
use crate::db::memo_sync_attachments::{CopyRow, CopyState};
use crate::db::memos::MemoChange;
use crate::inbound::file_name::{disk_name, distinct};
use crate::inbound::links::{destination_path, destinations, file_references, parse_file_address, path_destination, rewrite_destinations};
use crate::memo_files::MAX_BYTES;
use crate::memo_import::{is_markdown_ext, normalize_confined_path, sha256_hex};
use crate::model::{Memo, MemoFile, MemoSyncFileError};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The folder of the copies in a linked folder that shows no habit of its own.
const DEFAULT_DIR: &str = "attachments";

/// Names tried when the one chosen turns out to be taken on disk.
const MAX_NAME_TRIES: usize = 20;

/// Times a note saved meanwhile is read again before its text is left for the next pass.
const MAX_TRIES: usize = 5;

/// A note saved less than this ago may still be being typed in: its text is not changed for a copy
/// changed on disk yet (its editor's next save would be refused as a conflict).
pub(super) const QUIET: Duration = if cfg!(test) { Duration::ZERO } else { Duration::from_secs(10) };

const FILE_ADDRESS: &str = "steno:file/";

fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

/// The path of `path` seen from the folder `dir` (both relative to the linked folder).
fn relative(dir: &str, path: &str) -> String {
    let from: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    let to: Vec<&str> = path.split('/').collect();
    let shared = from.iter().zip(&to[..to.len() - 1]).take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n("..", from.len() - shared);
    up.chain(to[shared..].iter().copied()).collect::<Vec<_>>().join("/")
}

/// The file of the linked folder a destination written in a note of `dir` names, exactly: not one
/// with a scheme, a `#`, or out of the folder.
fn resolved(dir: &str, dest: &str) -> Option<String> {
    if dest.contains('#') {
        return None;
    }
    normalize_confined_path(dir, &destination_path(dest)?)
}

/// The attachments `body` cites, once each.
fn cited(body: &str) -> Vec<i64> {
    if !body.contains(FILE_ADDRESS) {
        return Vec::new();
    }
    let mut ids: Vec<i64> = file_references(body).iter().map(|r| r.link).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Whether the text of the note `memo` cites its attachment `file`.
pub(super) fn is_cited(db: &Db, memo: i64, file: i64) -> Result<bool> {
    Ok(db.memo(memo)?.is_some_and(|m| cited(&m.body).contains(&file)))
}

/// Whether an attachment of that name gets a copy: a Markdown file would come back as a note.
fn copied(name: &str) -> bool {
    !is_markdown_ext(name)
}

/// Whether an attachment that `body`, the text of note `memo`, cites is to have a copy and has none among `rows`.
pub(super) fn waits_for_a_copy(db: &Db, memo: i64, body: &str, rows: &[CopyRow]) -> Result<bool> {
    let has_one = |id: &i64| rows.iter().any(|r| r.memo_id == memo && r.file_id == *id);
    let ids: Vec<i64> = cited(body).into_iter().filter(|id| !has_one(id)).collect();
    Ok(db.owned_memo_files(memo, &ids)?.values().any(|(f, _)| copied(&f.name)))
}

/// The most common of `dirs`, the first in the alphabet among equals.
fn usual<'a>(dirs: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for d in dirs {
        *count.entry(d).or_default() += 1;
    }
    count.into_iter().rev().max_by_key(|(_, n)| *n).map(|(d, _)| d.to_string())
}

/// The names of the copies, as [`disk::walk_for`] takes them.
pub(super) fn names(rows: &[CopyRow]) -> impl Iterator<Item = String> + '_ {
    rows.iter().map(|r| name_key(name_of(&r.path)))
}

/// The copies whose file changed in `view`, by file. `retry`: those refused too.
pub(super) fn due<'a>(rows: &'a [CopyRow], view: &'a DiskView, retry: bool) -> BTreeMap<&'a str, (&'a DiskStat, Vec<&'a CopyRow>)> {
    let mut out: BTreeMap<&str, (&DiskStat, Vec<&CopyRow>)> = BTreeMap::new();
    if rows.is_empty() || view.files.is_empty() {
        return out;
    }
    let files: HashMap<String, &DiskStat> = view.files.iter().map(|f| (name_key(&f.rel_path), f)).collect();
    for row in rows.iter().filter(|r| matches!(r.state, CopyState::Live | CopyState::Secret)) {
        let Some(f) = files.get(&name_key(&row.path)) else { continue };
        if (row.size, row.mtime_ns) != (f.size, f.mtime_ns) || (retry && row.error.is_some()) {
            out.entry(&f.rel_path).or_insert_with(|| (f, Vec::new())).1.push(row);
        }
    }
    out
}

/// The copies refused, for the link's errors: one per file.
pub(super) fn refusals(rows: &[CopyRow], lang: &str) -> Vec<MemoSyncFileError> {
    let live = rows.iter().filter(|r| r.state == CopyState::Live);
    let refused: BTreeMap<&str, &str> = live.filter_map(|r| Some((r.path.as_str(), r.error.as_deref()?))).collect();
    refused.into_iter().map(|(p, e)| MemoSyncFileError { path: p.to_string(), error: crate::i18n_messages::localize(lang, e) }).collect()
}

/// Whether the file `path` still holds what `row` says was last written or read there.
fn holds(root: &Path, path: &str, size: u64, sha256: &str) -> bool {
    disk::stat_embedded(root, path).is_some_and(|s| s.size == size)
        && disk::read_embedded(root, path, MAX_BYTES as u64).is_ok_and(|b| sha256_hex(&b) == sha256)
}

/// The copies of a linked folder during a pass.
pub(super) struct Copies {
    link: i64,
    root: PathBuf,
    /// By note and attachment: those whose attachment is there.
    rows: HashMap<(i64, i64), CopyRow>,
    /// The folder new copies go to, and the names taken there; read when the first one is written.
    place: Option<(String, HashSet<String>)>,
    /// The usual folder of the files the vault's notes embed, and their names.
    vault_dir: Option<String>,
    vault_names: HashSet<String>,
    /// The files that Khairan wrote, for one note or another: two that show the same image have the same copy.
    ours: HashSet<String>,
    /// What the copies hold that another of the user's devices wrote there, when it kept the folder (SHA-256): Khairan's too.
    theirs: HashSet<String>,
    /// Of these, those of no attachment any more ([`Self::take_over`]).
    orphans: Vec<CopyRow>,
}

impl Copies {
    pub(super) fn new(link: i64, root: &Path, rows: &[CopyRow], embeds: &[EmbedRow], there: &[Written]) -> Copies {
        let kept = rows.iter().filter(|r| r.state != CopyState::Stale);
        Copies {
            link,
            root: root.to_path_buf(),
            rows: kept.map(|r| ((r.memo_id, r.file_id), r.clone())).collect(),
            place: None,
            vault_dir: usual(embeds.iter().filter_map(|e| Some(dir_of(&e.read.as_ref()?.0))).filter(|d| !d.is_empty())),
            vault_names: super::embeds::names(embeds),
            ours: rows.iter().filter(|r| r.written).map(|r| name_key(&r.path)).collect(),
            theirs: there.iter().map(|w| w.is.clone()).collect(),
            orphans: Vec::new(),
        }
    }

    pub(super) fn orphans(self) -> Vec<CopyRow> {
        self.orphans
    }

    fn of(&self, memo: i64) -> impl Iterator<Item = &CopyRow> {
        self.rows.values().filter(move |r| r.memo_id == memo)
    }

    pub(super) fn has(&self, memo: i64) -> bool {
        self.of(memo).next().is_some()
    }

    /// Whether Khairan wrote the file `path`, which holds what `sha` says.
    fn is_ours(&self, path: &str, sha: &str) -> bool {
        self.theirs.contains(sha) || self.ours.contains(&name_key(path))
    }

    fn keep(&mut self, db: &Db, row: CopyRow) -> Result<()> {
        db.put_attachment_copy(self.link, &row)?;
        if row.written {
            self.ours.insert(name_key(&row.path));
        }
        self.rows.insert((row.memo_id, row.file_id), row);
        Ok(())
    }

    /// The attachments `body` cites that note `memo` owns and that have no copy, though they are to
    /// have one. `is_back`: a copy that went from the folder with the note's file is written again with it.
    fn missing(&self, db: &Db, memo: i64, body: &str, is_back: bool) -> Result<Vec<(MemoFile, String)>> {
        let has_one = |r: &CopyRow| !is_back || disk::stat_embedded(&self.root, &r.path).is_some();
        let ids: Vec<i64> = cited(body).into_iter().filter(|id| !self.rows.get(&(memo, *id)).is_some_and(has_one)).collect();
        let mut owned = db.owned_memo_files(memo, &ids)?;
        Ok(ids.iter().filter_map(|id| owned.remove(id)).filter(|(f, _)| copied(&f.name)).collect())
    }

    /// Whether the note `memo`, whose file last held the addresses `refs`, still waits for a copy.
    pub(super) fn waits(&self, db: &Db, memo: i64, refs: &[String]) -> Result<bool> {
        let ids: Vec<i64> = refs.iter().filter_map(|r| parse_file_address(r)).filter(|id| !self.rows.contains_key(&(memo, *id))).collect();
        Ok(db.owned_memo_files(memo, &ids)?.values().any(|(f, _)| copied(&f.name)))
    }

    /// Writes the copies the attachments cited by `memo` do not have yet, and says what the note's
    /// file, in the folder `dir`, writes for each attachment. One that could not be written is left
    /// out (its address stays in the file) and told in `errors`. Second: how many files were written.
    /// `is_back`: the note had no file in the folder any more ([`Self::missing`]).
    pub(super) fn place(
        &mut self,
        core: &Core,
        memo: &Memo,
        dir: &str,
        is_back: bool,
        errors: &mut Vec<(String, anyhow::Error)>,
    ) -> Result<(HashMap<i64, String>, usize)> {
        let ids = cited(&memo.body);
        if ids.is_empty() {
            return Ok((HashMap::new(), 0));
        }
        let mut wrote = 0;
        for (file, sha) in self.missing(&core.inner.db, memo.id, &memo.body, is_back)? {
            match self.write(core, memo.id, &file, &sha) {
                Ok(new) => wrote += usize::from(new),
                Err(e) => {
                    if self.rows.remove(&(memo.id, file.id)).is_some() {
                        // The one it had is gone: it waits for another, as any that never had one.
                        core.inner.db.forget_attachment_copy(self.link, memo.id, file.id)?;
                    }
                    errors.push((file.name, e));
                }
            }
        }
        let dest = |id: &i64| Some((*id, path_destination(&relative(dir, &self.rows.get(&(memo.id, *id))?.path))?));
        Ok((ids.iter().filter_map(dest).collect(), wrote))
    }

    /// Gives the attachment `file` of note `memo` its copy: the file of its name already there with
    /// the same content, else a new one. Whether a file was written.
    fn write(&mut self, core: &Core, memo: i64, file: &MemoFile, sha: &str) -> Result<bool> {
        use unicode_normalization::UnicodeNormalization;
        let db = &core.inner.db;
        let bytes = core.memo_file_bytes(file.id)?;
        let name: String = disk_name(&file.name).nfc().collect();
        let (dir, mut taken) = match self.place.take() {
            Some(p) => p,
            None => self.new_place(),
        };
        let first = join(&dir, &name);
        let made = self.rows.get(&(memo, file.id)).is_some_and(|r| r.made);
        let row = |path: String, stat: &DiskStat, written: bool| CopyRow {
            memo_id: memo,
            file_id: file.id,
            path,
            sha256: sha.to_string(),
            size: stat.size,
            mtime_ns: stat.mtime_ns,
            written,
            made,
            error: None,
            state: CopyState::Live,
        };
        let done = (|| {
            // Two attachments of one note never share a file: read back, it would mean either.
            if taken.contains(&name_key(&name))
                && !self.of(memo).any(|r| name_key(&r.path) == name_key(&first))
                && let Some(stat) = disk::stat_embedded(&self.root, &first)
                && holds(&self.root, &first, bytes.len() as u64, sha)
            {
                return Ok((row(first.clone(), &stat, self.is_ours(&first, sha)), false));
            }
            let public = || match db.memo_writable(memo) {
                Ok(w) => w,
                Err(e) => {
                    tracing::warn!("notes sync: note {memo} not checked before copying its attachment: {e:#}");
                    false
                }
            };
            let mut tries = 0;
            loop {
                let rel = join(&dir, &distinct(&name, &mut taken));
                tries += 1;
                match disk::write_copy(&self.root, &rel, &bytes, public) {
                    Ok(stat) => return Ok((row(rel, &stat, true), true)),
                    Err(e) if disk::refused(&e) == Some(WriteRefused::Taken) && tries < MAX_NAME_TRIES => {}
                    Err(e) => return Err(e),
                }
            }
        })();
        self.place = Some((dir, taken));
        let (row, new) = done?;
        self.keep(db, row)?;
        Ok(new)
    }

    /// Where new copies go: with the others, else where the vault keeps the files its notes embed.
    fn new_place(&self) -> (String, HashSet<String>) {
        let dir = usual(self.rows.values().map(|r| dir_of(&r.path))).or_else(|| self.vault_dir.clone());
        let dir = dir.unwrap_or_else(|| DEFAULT_DIR.to_string());
        // A name the vault's notes embed keeps meaning the one file it means.
        let mut taken = self.vault_names.clone();
        if let Ok(entries) = std::fs::read_dir(self.root.join(&dir)) {
            taken.extend(entries.filter_map(|e| Some(name_key(e.ok()?.file_name().to_str()?))));
        }
        (dir, taken)
    }

    /// `body`, read from the file `rel` of note `memo`, with the address of each attachment in place
    /// of the path of its copy. `base`: the note's row, for a file that moved since. Second: whether
    /// the file names a copy as from the folder it was in: it is to be written again.
    pub(super) fn read_back(&mut self, db: &Db, body: &str, memo: &Memo, rel: &str, base: Option<&SyncRow>) -> Result<(String, bool)> {
        let dir = dir_of(rel);
        // Where its file was: the copies of another linked folder when it came from there.
        let old_dir = base.and_then(|b| b.rel_path.as_deref()).map(dir_of);
        let mut before: HashMap<String, i64> = HashMap::new();
        if let (Some(old), Some(base)) = (old_dir, base) {
            if base.link_id != self.link {
                let rows = db.attachment_copies(base.link_id)?;
                before = rows.into_iter().filter(|r| r.memo_id == memo.id).map(|r| (name_key(&r.path), r.file_id)).collect();
            } else if old != dir {
                before = self.of(memo.id).map(|r| (name_key(&r.path), r.file_id)).collect();
            }
        }
        if before.is_empty() && !self.has(memo.id) && cited(&memo.body).is_empty() {
            return Ok((body.to_string(), false));
        }
        self.recognize(db, body, memo, dir)?;
        let here: HashMap<String, i64> = self.of(memo.id).map(|r| (name_key(&r.path), r.file_id)).collect();
        let meant = |dest: &str| resolved(dir, dest).and_then(|p| here.get(&name_key(&p))).copied();
        let moved = |dest: &str| resolved(old_dir?, dest).and_then(|p| before.get(&name_key(&p))).copied();
        let stale = std::cell::Cell::new(false);
        let out = rewrite_destinations(body, |dest| {
            let id = meant(dest).or_else(|| {
                let id = moved(dest)?;
                stale.set(true);
                Some(id)
            })?;
            Some(format!("{FILE_ADDRESS}{id}"))
        });
        Ok((out, stale.get()))
    }

    /// The attachments `memo` cites that have no copy, or whose copy is gone, take the file of the
    /// same content its text names: the copy was moved by another editor, or the folder was linked
    /// before.
    fn recognize(&mut self, db: &Db, body: &str, memo: &Memo, dir: &str) -> Result<()> {
        let ids = cited(&memo.body);
        let lost: Vec<i64> = ids
            .into_iter()
            .filter(|id| self.rows.get(&(memo.id, *id)).is_none_or(|r| disk::stat_embedded(&self.root, &r.path).is_none()))
            .collect();
        if lost.is_empty() {
            return Ok(());
        }
        let mut files: Vec<(MemoFile, String)> =
            db.owned_memo_files_or_trashed(memo.id, &lost)?.into_values().filter(|(f, _)| copied(&f.name)).collect();
        files.sort_by_key(|(f, _)| f.id);
        let mut used: HashSet<String> = self.of(memo.id).filter(|r| !lost.contains(&r.file_id)).map(|r| name_key(&r.path)).collect();
        for path in destinations(body).iter().filter_map(|d| resolved(dir, d)) {
            if files.is_empty() {
                break;
            }
            if is_markdown_ext(&path) || !used.insert(name_key(&path)) {
                continue;
            }
            let Some(stat) = disk::stat_embedded(&self.root, &path) else { continue };
            let Some(at) =
                files.iter().position(|(f, sha)| u64::try_from(f.size) == Ok(stat.size) && holds(&self.root, &path, stat.size, sha))
            else {
                continue;
            };
            let (file, sha) = files.remove(at);
            let (had, is_ours) = (self.rows.get(&(memo.id, file.id)), self.is_ours(&path, &sha));
            let row = CopyRow {
                memo_id: memo.id,
                file_id: file.id,
                path,
                sha256: sha,
                size: stat.size,
                mtime_ns: stat.mtime_ns,
                written: is_ours || had.is_some_and(|r| r.written),
                made: had.is_some_and(|r| r.made),
                error: None,
                state: CopyState::Live,
            };
            self.keep(db, row)?;
        }
        Ok(())
    }

    /// The folder was taken from another device, which wrote the copies `there`: each is Khairan's here too, the one of the
    /// attachment of its note that holds the same. One of no attachment any more goes at the end of the pass, to the vault's trash,
    /// or for good when its note is confidential, or was. `rows`: the copies this device knows of.
    pub(super) fn take_over(&mut self, db: &Db, rows: &[CopyRow], there: &[Written]) -> Result<()> {
        if there.is_empty() {
            return Ok(());
        }
        let uids: HashSet<&String> = there.iter().map(|w| &w.of).collect();
        let notes = db.sync_strays(&uids.into_iter().cloned().collect::<Vec<_>>())?;
        // Where the attachments have theirs already.
        let is_there = |r: &&CopyRow| disk::stat_embedded(&self.root, &r.path).is_some();
        let mut at: HashMap<(i64, i64), String> =
            rows.iter().filter(is_there).map(|r| ((r.memo_id, r.file_id), name_key(&r.path))).collect();
        for w in there.iter().filter(|w| !is_markdown_ext(&w.at)) {
            let Some(stat) = disk::stat_embedded(&self.root, &w.at) else { continue };
            // Of a note that this device never heard of, nothing says what it became.
            let Some(note) = notes.get(&w.of) else { continue };
            let (memo, is_secret, files) = match note {
                Stray::Here(id) => (*id, db.is_memo_secret(*id)?, db.memo_files_of_content(*id, &w.is)?),
                Stray::Gone { was_secret, .. } => (0, *was_secret, Vec::new()),
            };
            let (key, name) = (name_key(&w.at), name_key(name_of(&w.at)));
            let has_it = files.iter().find(|(file, ..)| at.get(&(memo, *file)) == Some(&key));
            // Of those that hold the same and have none, the one that its name says.
            let mut without = files.iter().filter(|(file, ..)| !at.contains_key(&(memo, *file)));
            let named = without.clone().find(|(.., its)| name_key(&disk_name(its)) == name);
            let Some((file, size, _)) = has_it.or(named).or_else(|| without.next()) else {
                self.orphans.push(CopyRow {
                    memo_id: 0,
                    file_id: 0,
                    path: w.at.clone(),
                    sha256: w.is.clone(),
                    size: stat.size,
                    mtime_ns: stat.mtime_ns,
                    written: true,
                    made: false,
                    error: None,
                    state: if is_secret { CopyState::Secret } else { CopyState::Stale },
                });
                continue;
            };
            if u64::try_from(*size) != Ok(stat.size) {
                // The user put another file there.
                continue;
            }
            at.insert((memo, *file), key);
            let had = rows.iter().find(|r| (r.memo_id, r.file_id) == (memo, *file));
            let row = CopyRow {
                memo_id: memo,
                file_id: *file,
                path: w.at.clone(),
                sha256: w.is.clone(),
                size: stat.size,
                mtime_ns: stat.mtime_ns,
                written: true,
                made: had.is_some_and(|r| r.made),
                error: None,
                state: if is_secret { CopyState::Secret } else { CopyState::Live },
            };
            self.keep(db, row)?;
        }
        Ok(())
    }
}

/// `body` with what the note's file writes for each attachment of `dests`.
pub(super) fn with_paths(body: &str, dests: &HashMap<i64, String>) -> String {
    rewrite_destinations(body, |d| dests.get(&parse_file_address(d)?).cloned())
}

impl Core {
    /// The copies changed on disk in `view` become new attachments of their notes, whose text cites
    /// them instead of the former ones; an attachment made in Khairan stays in its note's list, one
    /// the sync had made is deleted. Notes saved less than `quiet` ago wait. Returns how many notes
    /// got a new attachment.
    pub(super) fn take_copies(
        &self,
        link: i64,
        root: &Path,
        view: &DiskView,
        rows: &[CopyRow],
        retry: bool,
        quiet: Duration,
    ) -> Result<usize> {
        let db = &self.inner.db;
        let (mut taken, mut bytes_read) = (0, 0);
        let mut replaced: Vec<String> = Vec::new();
        for (path, (stat, changed)) in due(rows, view, retry).into_iter().take(MAX_FILES) {
            if self.inner.shutdown.is_cancelled() || (bytes_read > 0 && bytes_read + stat.size > MAX_PASS_BYTES) {
                break;
            }
            let typed: Vec<i64> = changed.iter().filter(|r| r.state == CopyState::Live).map(|r| r.memo_id).collect();
            let typed = db.memos_saved_within(&typed, quiet)?;
            let read = if stat.size > MAX_BYTES as u64 {
                Err(format!("« {} » dépasse {} Mo", name_of(path), MAX_BYTES / 1024 / 1024))
            } else {
                bytes_read += stat.size;
                disk::read_embedded(root, path, MAX_BYTES as u64).map_err(|e| format!("chemin illisible : {e}"))
            };
            for row in changed {
                let mut now = CopyRow { size: stat.size, mtime_ns: stat.mtime_ns, error: None, ..row.clone() };
                let bytes = match &read {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        now.error = Some(e.clone());
                        db.put_attachment_copy(link, &now)?;
                        continue;
                    }
                };
                let sha = sha256_hex(bytes);
                if sha != row.sha256 {
                    if typed.contains(&row.memo_id) {
                        continue;
                    }
                    match self.replace_attachment(row, rows, name_of(path), bytes, &sha) {
                        Ok(Some((id, made))) => {
                            db.forget_attachment_copy(link, row.memo_id, row.file_id)?;
                            (now.file_id, now.made, now.sha256) = (id, made, sha);
                            taken += 1;
                        }
                        // Not cited any more: the attachment stays as it is.
                        Ok(None) => {}
                        Err(e) => now.error = Some(e.to_string()),
                    }
                }
                db.put_attachment_copy(link, &now)?;
                if now.file_id != row.file_id && row.made {
                    replaced.extend(db.delete_replaced_file(row.file_id)?);
                }
            }
        }
        if !replaced.is_empty() {
            crate::memo_files::release(db, &replaced);
            crate::maintenance::backups_outdated(db);
        }
        Ok(taken)
    }

    /// The attachment that takes the place of `row`'s in the text of its note, holding `bytes`, and
    /// whether the sync made it. `None`: the note does not cite it.
    fn replace_attachment(&self, row: &CopyRow, rows: &[CopyRow], name: &str, bytes: &[u8], sha: &str) -> Result<Option<(i64, bool)>> {
        let db = &self.inner.db;
        let memo = db.memo(row.memo_id)?.context("note introuvable")?;
        if !cited(&memo.body).contains(&row.file_id) {
            return Ok(None);
        }
        // The attachment that has this content already, unless it has a copy of its own.
        let had =
            db.memo_file_of_content(row.memo_id, sha)?.filter(|id| !rows.iter().any(|r| r.memo_id == row.memo_id && r.file_id == *id));
        let (id, made) = match had {
            Some(id) => (id, db.made_by_sync(id)?),
            None => (self.store_memo_file_quiet(row.memo_id, name, bytes)?.id, true),
        };
        let cites = self.cite_instead(row.memo_id, row.file_id, id);
        if had.is_none() && !matches!(cites, Ok(true)) {
            // Its text could not follow: the attachment just made goes.
            if let Some(sha) = db.delete_replaced_file(id)? {
                crate::memo_files::release(db, &[sha]);
            }
        }
        Ok(cites?.then_some((id, made)))
    }

    /// Writes `new` in place of the attachment `old` in the text of note `memo`, whose file stays as
    /// it is (it names the copy by its path). `false`: the note does not cite it any more.
    fn cite_instead(&self, memo: i64, old: i64, new: i64) -> Result<bool> {
        let db = &self.inner.db;
        let mut last = None;
        for _ in 0..MAX_TRIES {
            let Some(m) = db.memo(memo)? else { return Ok(false) };
            let body = rewrite_destinations(&m.body, |d| (parse_file_address(d) == Some(old)).then(|| format!("{FILE_ADDRESS}{new}")));
            if body == m.body {
                return Ok(false);
            }
            let body = checked_body(&body)?;
            let change = MemoChange { body: Some(&body), base_revision: Some(m.revision), keep_date: true, ..Default::default() };
            match db.update_memo(memo, &change) {
                Ok((summary, write)) => {
                    self.inner.stop_runs(&write.withdrawn);
                    if let Some((row, _)) = db.sync_row(memo)?
                        && row.synced_revision == m.revision
                    {
                        // In step before, in step now.
                        db.upsert_sync_row(&SyncRow { synced_revision: summary.revision, refs: addresses(&body), ..row })?;
                    }
                    return Ok(true);
                }
                // Saved in between: read again.
                Err(e) if MemoConflict::find(&e) => last = Some(e),
                Err(e) => return Err(e),
            }
        }
        last.map_or(Ok(false), Err)
    }

    /// Removes the copies that have no reason to be in the folder any more, among `rows`: into the
    /// vault's trash, or for good when their note is confidential. Only a file Khairan wrote, still
    /// as it was, and that no other note uses (`shown`: [`super::embeds::shown`]). Returns how many
    /// files were removed.
    pub(super) fn drop_copies(&self, link: i64, root: &Path, rows: &[CopyRow], shown: HashSet<String>) -> Result<usize> {
        let gone: Vec<&CopyRow> = rows.iter().filter(|r| matches!(r.state, CopyState::Stale | CopyState::Secret)).collect();
        if gone.is_empty() {
            return Ok(0);
        }
        let mut used = shown;
        used.extend(rows.iter().filter(|r| matches!(r.state, CopyState::Live | CopyState::Away)).map(|r| name_key(&r.path)));
        let mut removed = 0;
        for row in gone {
            if row.written && !used.contains(&name_key(&row.path)) && holds(root, &row.path, row.size, &row.sha256) {
                if let Err(e) = disk::remove_file(root, &row.path, row.state == CopyState::Stale) {
                    tracing::warn!(link, "notes sync: copy of an attachment not removed: {e:#}");
                    continue;
                }
                removed += 1;
            }
            self.inner.db.forget_attachment_copy(link, row.memo_id, row.file_id)?;
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_seen_from_a_folder() {
        for (dir, path, want) in [
            ("", "attachments/plan.png", "attachments/plan.png"),
            ("", "plan.png", "plan.png"),
            ("Lectures", "attachments/plan.png", "../attachments/plan.png"),
            ("Lectures/2026", "attachments/plan.png", "../../attachments/plan.png"),
            ("Lectures/2026", "Lectures/images/plan.png", "../images/plan.png"),
            ("Lectures", "Lectures/plan.png", "plan.png"),
            ("Lectures", "Lectures", "../Lectures"),
        ] {
            assert_eq!(relative(dir, path), want, "{path} from « {dir} »");
            assert_eq!(resolved(dir, &path_destination(want).unwrap()).as_deref(), Some(path));
        }
        assert_eq!(resolved("Lectures", "../../secret.png"), None);
        assert_eq!(resolved("", "https://exemple.fr/plan.png"), None);
        assert_eq!(resolved("", "doc.pdf#page=3"), None);
    }

    #[test]
    fn copies_go_where_most_files_are() {
        assert_eq!(usual(["b", "a", "b", "c"].into_iter()).as_deref(), Some("b"));
        assert_eq!(usual(["b", "a"].into_iter()).as_deref(), Some("a"));
        assert_eq!(usual(std::iter::empty()), None);
    }
}
