//! One pass of a link: snapshot the database (short reads), walk and read the folder with no
//! connection held, plan, then apply: each note's database write in its own short transaction
//! through the core, the file operations between them, never inside one.

mod taking;

use super::attachments::{self, Copies, with_paths};
use super::claims;
use super::disk;
use super::disk::{Expect, WriteRefused};
use super::embeds;
use super::format::{
    DiskNote, RenderInput, addresses, conflict_title, insert_uid, is_named_after, keep_known_references, name_key, render_file,
};
use super::plan::taking::plan_taking;
use super::plan::{Action, DiskStat, DiskView, Elsewhere, Plan, ReadFile, Scope, Snapshot, files_to_read, instant, plan};
use super::wikilinks::path_key;
use crate::core::{Core, MemoConflict};
use crate::db::memo_sync::{LinkRow, SyncRow};
use crate::db::memo_sync_attachments::CopyRow;
use crate::db::memos::{ImportedMemo, NewMemo};
use crate::events::{CoreEvent, MemosChanged};
use crate::i18n::tr;
use crate::inbound::file_name::distinct;
use crate::memo_import::{decode_text, fence_unknown_front_matter, sha256_hex, title_from_key};
use crate::model::{Memo, MemoSyncFileError, MemoSyncState};
use anyhow::{Context, Result, anyhow, bail};
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

/// Files read at a time.
const READ_BATCH: usize = 500;

/// Ids written back at a time (`Pass::write_id`): the files of a batch are made durable with one
/// flush of the drive (about 5 ms on macOS) instead of one each, before any of them is replaced.
/// Small in the tests, so that every pass that writes ids back goes over several batches.
const ID_BATCH: usize = if cfg!(test) { 3 } else { 500 };

/// New notes inserted in one transaction when a pass imports files (a few milliseconds each).
const IMPORT_BATCH: usize = if cfg!(test) { 2 } else { 50 };

/// Bytes of files a batch keeps in hand at most, whatever its count: a batch ends there.
const BATCH_BYTES: usize = 8 << 20;

/// Names a new file tries when the one it was given is taken on disk.
const MAX_NAME_TRIES: usize = 20;

/// Route of the notifications about a link.
pub(crate) const SETTINGS_ROUTE: &str = "/settings?section=notes-sync";

/// What one pass of a link did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PassReport {
    /// Files written, moved or removed.
    pub wrote: usize,
    /// Notes changed from their file.
    pub applied: usize,
    /// Notes made from new files.
    pub imported: usize,
    /// Notes sent to the trash because their file was removed.
    pub trashed: usize,
    /// Embeds that got an attachment from the folder.
    pub attached: usize,
    /// Conflicts: the note, and the copy holding the file's version.
    pub conflicts: Vec<(i64, i64)>,
    /// Notes whose file was removed because they became confidential.
    pub removed_secret: usize,
    /// The link's state after the pass.
    pub state: MemoSyncState,
    /// A full pass is to follow: a pass of some notes saw a file gone, or this one left the next one something that nothing
    /// else asks for (the file of a conflict's copy, the new name of a note's file).
    pub needs_full: bool,
    /// Files read and not synced (an error), as the pass's walk saw them: the polls leave them
    /// until they change.
    pub unsynced: Vec<DiskStat>,
}

impl PassReport {
    fn new(state: MemoSyncState) -> PassReport {
        PassReport {
            wrote: 0,
            applied: 0,
            imported: 0,
            trashed: 0,
            attached: 0,
            conflicts: Vec::new(),
            removed_secret: 0,
            state,
            needs_full: false,
            unsynced: Vec::new(),
        }
    }

    /// Whether the pass changed a note in the database.
    pub(crate) fn changed_notes(&self) -> bool {
        self.applied > 0 || self.imported > 0 || self.trashed > 0 || self.attached > 0 || !self.conflicts.is_empty()
    }
}

/// A local date for a conflict copy's title (« 2026-03-12 10-00 »).
fn local_stamp() -> String {
    jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H-%M").to_string()
}

/// Now, in Unix seconds.
pub(super) fn now_secs() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// When a file Khairan takes from `old` to `new` got its name (`SyncRow::named_at`), given when it
/// got the old one: a change of case or Unicode form is the same name.
fn named_at(old: &str, new: &str, since: Option<i64>) -> Option<i64> {
    if path_key(old) == path_key(new) { since } else { Some(now_secs()) }
}

fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

fn file_name_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or(rel, |(_, f)| f)
}

fn stem_of(rel: &str) -> String {
    title_from_key(rel)
}

/// RFC 3339 local time of a modification time in nanoseconds.
fn mtime_iso(ns: i64) -> Option<String> {
    jiff::Timestamp::from_nanosecond(i128::from(ns)).ok().map(crate::transcript_import::local_time)
}

/// Whether the note `id` may still be written, just before its file is renamed into place: a
/// failed read writes nothing (it is logged, and the next pass tries again).
fn writable_now(db: &crate::db::Db, id: i64) -> bool {
    match db.memo_writable(id) {
        Ok(w) => w,
        Err(e) => {
            tracing::warn!("notes sync: note {id} not checked before writing its file: {e:#}");
            false
        }
    }
}

/// The body to render: without the fenced block of unknown keys an import put at its top
/// (`memo_import`), when those keys are the file's own front matter now.
fn rendered_body<'a>(body: &'a str, extras: &str) -> &'a str {
    if extras.is_empty() {
        return body;
    }
    let lines: Vec<String> = extras.lines().map(str::to_string).collect();
    match fence_unknown_front_matter(&lines) {
        Some(fenced) => body.strip_prefix(fenced.as_str()).map_or(body, |rest| rest.trim_start_matches('\n')),
        None => body,
    }
}

/// What a pass applies with: the link, its folder, what it read.
struct Pass<'a> {
    core: &'a Core,
    link: &'a LinkRow,
    root: PathBuf,
    project: Option<i64>,
    rows: HashMap<i64, SyncRow>,
    /// The title of each note when the pass was planned: the names it gives the files come from them.
    titles: HashMap<i64, &'a str>,
    reads: HashMap<String, ReadFile>,
    stats: HashMap<String, DiskStat>,
    plan: &'a Plan,
    report: PassReport,
    errors: Vec<MemoSyncFileError>,
    lang: &'static str,
    /// Ids to write back into their files, waiting for their batch (`Pass::flush_ids`).
    ids: Vec<PendingId>,
    /// Bytes of their texts.
    ids_bytes: usize,
    /// Notes whose id could not be written back since the pass last asked.
    ids_failed: HashSet<i64>,
    /// The file the action applied last read, and its bytes.
    last_read: Option<(String, Vec<u8>)>,
    /// The copies of the notes' attachments.
    copies: Copies,
}

/// A file to be imported as a new note, read and checked (`Pass::prepare_import`).
struct NewFile {
    rel: String,
    /// The note it calls its own is confidential, or was: so is this one.
    confidential: bool,
    title: String,
    body: String,
    created: String,
    updated: String,
    tags: Vec<String>,
    sha256: String,
    folder_id: Option<i64>,
    uid: String,
    /// Whether the file does not hold `uid` yet.
    write_id: bool,
    row: SyncRow,
    /// The bytes read, for the id written back.
    bytes: Option<Vec<u8>>,
}

/// An id to write back into a file, waiting for its batch (`Pass::flush_ids`).
struct PendingId {
    memo: i64,
    rel: String,
    /// The file's text with the id.
    text: String,
    /// SHA-256 of the file it replaces, checked again just before.
    replaces: String,
    /// SHA-256 of `text`.
    sha: String,
}

/// Threads a batch of file operations runs on at most.
const FILE_THREADS: usize = 4;

/// `f` of each of `items`, in order, on a few threads: most of a file operation is waiting on the
/// disk, and a batch's are independent.
fn on_threads<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get).min(FILE_THREADS);
    if threads < 2 || items.len() < 2 {
        return items.iter().map(&f).collect();
    }
    let f = &f;
    std::thread::scope(|scope| {
        let parts: Vec<_> =
            items.chunks(items.len().div_ceil(threads)).map(|part| scope.spawn(move || part.iter().map(f).collect::<Vec<R>>())).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

impl Pass<'_> {
    fn db(&self) -> &crate::db::Db {
        &self.core.inner.db
    }

    fn fail(&mut self, path: &str, e: &anyhow::Error) {
        tracing::warn!(link = self.link.id, "notes sync: {path}: {e:#}");
        let error = MemoSyncFileError { path: path.to_string(), error: crate::i18n_messages::localize(self.lang, &format!("{e:#}")) };
        // An attachment that cannot be copied fails each time its note is written.
        if !self.errors.contains(&error) {
            self.errors.push(error);
        }
    }

    /// The note folder of the disk folder `dir`, made with the folders it lacks.
    fn folder_for(&self, dir: &str) -> Result<Option<i64>> {
        if let Some(f) = self.plan.dirs.get(dir) {
            return Ok(*f);
        }
        // The nearest folder the plan knows, then the rest of the path created under it.
        let mut known = dir;
        let mut rest: Vec<&str> = Vec::new();
        loop {
            if let Some(f) = self.plan.dirs.get(known) {
                let names: Vec<String> = rest.iter().rev().filter_map(|s| crate::core::imported_folder_name(s)).collect();
                return self.db().memo_folder_for_path(self.project, *f, &names);
            }
            if known.is_empty() {
                break;
            }
            rest.push(known.rsplit_once('/').map_or(known, |(_, n)| n));
            known = dir_of(known);
        }
        let names: Vec<String> = dir.split('/').filter_map(crate::core::imported_folder_name).collect();
        self.db().memo_folder_for_path(self.project, self.link.folder_id, &names)
    }

    /// Renders the note `id` (`None`: confidential, never written) for a file of the folder `dir`,
    /// with what its row keeps of its file. The attachments it cites are copied first, and cited by
    /// the path of their copy.
    fn render(&mut self, id: i64, dir: &str, row: Option<&SyncRow>) -> Result<Option<(String, Memo)>> {
        let Some(memo) = self.db().public_memo(id)? else { return Ok(None) };
        let mut failed = Vec::new();
        let is_there = |old: &str| disk::stat_embedded(&self.root, old).is_some();
        let is_back = self.copies.has(id) && !row.and_then(|r| r.rel_path.as_deref()).is_some_and(is_there);
        let (dests, wrote) = self.copies.place(self.core, &memo, dir, is_back, &mut failed)?;
        self.report.wrote += wrote;
        for (name, e) in failed {
            self.fail(&name, &e);
        }
        let uid = self.db().ensure_memo_uid(id)?;
        let extras = row.map_or("", |r| r.extra_front_matter.as_str());
        let body = rendered_body(&memo.body, extras);
        let cited = if dests.is_empty() { String::new() } else { with_paths(body, &dests) };
        let text = render_file(&RenderInput {
            uid: &uid,
            title: &memo.title,
            title_key: row.is_some_and(|r| r.title_key),
            created: &memo.created_at,
            updated: &memo.updated_at,
            tags: &memo.tags,
            extras,
            body: if dests.is_empty() { body } else { &cited },
        });
        Ok(Some((text, memo)))
    }

    /// Writes the note `id` to `rel` and records its row. Nothing for a confidential note.
    fn write(&mut self, id: i64, rel: &str) -> Result<()> {
        self.write_as(id, rel, true)
    }

    /// [`Pass::write`]. A new file never replaces one already at that name (one the walk did not
    /// see, or made since): it takes the next free name. A synced file changed on disk since it was
    /// read is never written over: with `may_conflict`, both texts are kept as a conflict.
    fn write_as(&mut self, id: i64, rel: &str, may_conflict: bool) -> Result<()> {
        let row = self.rows.get(&id).cloned();
        if row.is_none()
            && let Some((other, dir)) = self.db().sync_row(id)?
            && other.link_id != self.link.id
            && let Some(old) = other.rel_path.as_deref()
        {
            // The note came from another link's scope: its file there goes to that vault's trash,
            // unless it was edited there since its last sync. Then it stays, and that link's next
            // pass makes it a note of its own: neither text is lost.
            let unchanged =
                disk::read_raw(Path::new(&dir), old).is_ok_and(|b| other.disk_sha256.as_deref() == Some(sha256_hex(&b).as_str()));
            if unchanged {
                disk::remove_file(Path::new(&dir), old, true)?;
            }
        }
        let Some((text, memo)) = self.render(id, dir_of(rel), row.as_ref())? else { return Ok(()) };
        if let Some(row) = &row
            && self.says_already(row, rel, &text)
        {
            return self.found_as_it_is(row, &memo);
        }
        let db = self.db().clone();
        let synced = row.as_ref().filter(|r| r.rel_path.as_deref() == Some(rel)).and_then(|r| r.disk_sha256.clone());
        let mut rel = rel.to_string();
        let given = file_name_of(&rel).to_string();
        let mut tried: HashSet<String> = HashSet::from([name_key(&given)]);
        let stat = loop {
            let expect = synced.as_deref().map_or(Expect::New, Expect::Sha);
            match disk::write_atomic(&self.root, &rel, &text, expect, || writable_now(&db, id)) {
                Ok(stat) => break stat,
                Err(e) => match disk::refused(&e) {
                    Some(WriteRefused::Taken) if synced.is_none() && tried.len() < MAX_NAME_TRIES => {
                        let next = distinct(&given, &mut tried);
                        rel = match rel.rsplit_once('/') {
                            Some((dir, _)) => format!("{dir}/{next}"),
                            None => next,
                        };
                    }
                    Some(WriteRefused::Changed) if may_conflict => {
                        // Edited on disk since it was read (or within the clock's resolution):
                        // read again, and both texts kept.
                        self.reads.insert(rel.clone(), disk::read_note(&self.root, &rel).light());
                        return self.conflict(id, &rel);
                    }
                    _ => return Err(e),
                },
            }
        };
        let rel = rel.as_str();
        let sha = sha256_hex(text.as_bytes());
        let base = row.unwrap_or_default();
        let new = SyncRow {
            memo_id: id,
            link_id: self.link.id,
            rel_path: Some(rel.to_string()),
            disk_sha256: Some(sha.clone()),
            disk_size: i64::try_from(stat.size).ok(),
            disk_mtime_ns: Some(stat.mtime_ns),
            note_sha256: Some(sha),
            synced_revision: memo.revision,
            synced_title: self.named_from(id, rel, Some(&base), &memo.title),
            refs: addresses(&memo.body),
            named_at: match base.rel_path.as_deref() {
                Some(old) => named_at(old, rel, base.named_at),
                // Its first file: a note made just now may still be getting its title.
                None if base.memo_id == 0 => instant(&memo.created_at).map(|t| t.as_second()),
                None => Some(now_secs()),
            },
            ..base
        };
        self.db().upsert_sync_row(&new)?;
        self.rows.insert(id, new);
        self.stats.insert(rel.to_string(), stat);
        self.report.wrote += 1;
        Ok(())
    }

    /// Writes the note's id into its file read for this pass (nothing else changes), if the file
    /// is still what was read. The file is written with the rest of its batch
    /// ([`Pass::flush_ids`]), before anything else is done to its note.
    fn write_id(&mut self, id: i64, rel: &str) -> Result<()> {
        if !self.db().memo_writable(id)? {
            return Ok(());
        }
        let uid = self.db().ensure_memo_uid(id)?;
        // The bytes this action read, else the file read again: what the id goes into. Whatever
        // changed since is seen just before it is replaced (`disk::commit_staged`).
        let raw = match self.last_read.take() {
            Some((path, bytes)) if path == rel => bytes,
            _ => disk::read_raw(&self.root, rel)?,
        };
        let replaces = sha256_hex(&raw);
        if self.reads.get(rel).is_some_and(|r| r.sha256 != replaces) {
            // Changed since it was read: the next pass sees it.
            return Ok(());
        }
        let text = match String::from_utf8(raw) {
            Ok(t) => t,
            Err(e) => decode_text(e.as_bytes()),
        };
        let text = insert_uid(&text, &uid);
        self.ids_bytes += text.len();
        self.ids.push(PendingId { memo: id, rel: rel.to_string(), sha: sha256_hex(text.as_bytes()), text, replaces });
        if self.ids.len() >= ID_BATCH || self.ids_bytes >= BATCH_BYTES {
            self.flush_ids();
        }
        Ok(())
    }

    /// Whether the note `id` has an id written back still waiting for its batch.
    fn id_pending(&self, id: i64) -> bool {
        self.ids.iter().any(|p| p.memo == id)
    }

    /// Writes the ids waiting into their files: each text to its temporary file, one flush that
    /// makes them all durable, then each put in place if its file is still what was read and its
    /// note still public (a few files at a time: most of it is waiting on the disk). A file changed
    /// or gone since is left as it is (the next pass sees it); a failure is the file's error.
    fn flush_ids(&mut self) {
        let pending = std::mem::take(&mut self.ids);
        self.ids_bytes = 0;
        if pending.is_empty() {
            return;
        }
        let db = self.db().clone();
        let root = self.root.clone();
        let staged = on_threads(&pending, |p| disk::stage(&root, &p.rel, &p.text, || writable_now(&db, p.memo)));
        let mut ready: Vec<(&PendingId, disk::Staged)> = Vec::new();
        for (p, s) in pending.iter().zip(staged) {
            match s {
                Ok(s) => ready.push((p, s)),
                Err(e) => {
                    self.fail(&p.rel, &e);
                    self.ids_failed.insert(p.memo);
                }
            }
        }
        let flushed = disk::flush_staged(ready.iter().map(|(_, s)| s));
        if let Err(e) = flushed {
            let e = anyhow::Error::from(e).context("les fichiers n'ont pas pu être écrits sur le disque");
            for (p, _) in &ready {
                self.fail(&p.rel, &e);
                self.ids_failed.insert(p.memo);
            }
            disk::discard_staged(ready.iter().map(|(_, s)| s));
            return;
        }
        let put = on_threads(&ready, |(p, s)| disk::commit_staged(s, &p.replaces, || writable_now(&db, p.memo)));
        let mut written: Vec<(String, SyncRow)> = Vec::new();
        for ((p, _), done) in ready.iter().zip(put) {
            let (memo, rel) = (p.memo, p.rel.clone());
            match done {
                Ok(stat) => {
                    if let Some(row) = self.rows.get_mut(&memo) {
                        row.disk_sha256 = Some(p.sha.clone());
                        row.disk_size = i64::try_from(stat.size).ok();
                        row.disk_mtime_ns = Some(stat.mtime_ns);
                        written.push((rel.clone(), row.clone()));
                    }
                    self.stats.insert(rel, stat);
                }
                // Changed or gone in the meantime: the next pass reads it again.
                Err(e) if disk::refused(&e).is_some() => {}
                Err(e) => {
                    self.fail(&rel, &e);
                    self.ids_failed.insert(memo);
                }
            }
        }
        // Their rows in one short transaction. Not recorded, a file with its id is only read
        // again at the next pass, which finds its text unchanged.
        let rows: Vec<SyncRow> = written.iter().map(|(_, r)| r.clone()).collect();
        if let Err(e) = self.db().upsert_sync_rows(&rows) {
            for (rel, row) in &written {
                self.fail(rel, &e);
                self.ids_failed.insert(row.memo_id);
            }
        }
    }

    /// The file `rel` as it is now, read again (a pass keeps only what it planned with): refused
    /// when it is not what was planned with any more (the next pass sees it).
    fn read_of(&mut self, rel: &str) -> Result<(ReadFile, DiskNote)> {
        let planned = self.reads.get(rel).with_context(|| format!("chemin illisible : {rel}"))?;
        let (r, bytes) = disk::read_note_bytes(&self.root, rel);
        if r.sha256 != planned.sha256 {
            bail!("le fichier a changé sur le disque pendant la synchronisation");
        }
        // Kept for the id written back into it just after, if any (`Pass::write_id`).
        self.last_read = bytes.map(|b| (rel.to_string(), b));
        let n = r.note.clone().map_err(|e| anyhow!(e))?;
        Ok((r, n))
    }

    /// The title that the name of the file `rel` comes from ([`SyncRow::synced_title`]): the one the note `id` had when this pass
    /// was planned (`title` for a note the plan did not have), unless the file kept the name that an earlier one gave it (`base`).
    /// A note that has another title by now gives its file another name at the next pass.
    fn named_from(&self, id: i64, rel: &str, base: Option<&SyncRow>, title: &str) -> String {
        let title = self.titles.get(&id).copied().unwrap_or(title);
        let kept = base.filter(|b| b.rel_path.as_deref().is_some_and(|old| file_name_of(old) == file_name_of(rel)));
        kept.filter(|_| !is_named_after(&stem_of(rel), title)).map_or(title, |b| b.synced_title.as_str()).to_string()
    }

    /// [`Pass::named_from`] for the file `n` of the note `memo`: a name that another device gave it does not last. That is one
    /// from an earlier title of the note, or any when the file came with no word of it here (`base`).
    fn named_since(&self, memo: &Memo, rel: &str, n: &DiskNote, base: Option<&SyncRow>) -> Result<String> {
        let (stem, named) = (stem_of(rel), self.named_from(memo.id, rel, base, &memo.title));
        if n.title.is_some() || is_named_after(&stem, &named) {
            return Ok(named);
        }
        let is_known = base.is_some() || self.plan.origins.contains(&memo.id) || memo.title.trim().is_empty();
        let is_late = (!is_known && self.db().device_sync_state()?.is_some()) || self.db().sync_past_of(memo.id)?.has_name(&stem);
        Ok(if is_late { stem } else { named })
    }

    /// The row a file's version is recorded with.
    fn row_for(&self, id: i64, rel: &str, read: &ReadFile, n: &DiskNote, base: Option<&SyncRow>, title: &str) -> SyncRow {
        let stat = self.stats.get(rel);
        SyncRow {
            memo_id: id,
            link_id: self.link.id,
            rel_path: Some(rel.to_string()),
            disk_sha256: Some(read.sha256.clone()),
            disk_size: stat.and_then(|s| i64::try_from(s.size).ok()),
            disk_mtime_ns: stat.map(|s| s.mtime_ns),
            note_sha256: base.and_then(|b| b.note_sha256.clone()),
            synced_revision: 0,
            synced_title: title.to_string(),
            title_key: n.title.is_some(),
            extra_front_matter: n.extras.join("\n"),
            refs: Vec::new(),
            conflict_at: base.and_then(|b| b.conflict_at.clone()),
            // A name changed on disk is the user's, whole at once.
            named_at: base.filter(|b| b.rel_path.as_deref() == Some(rel)).and_then(|b| b.named_at),
        }
    }

    /// The file `rel`'s version goes to the note `id`, made on `base_revision`. Without a base
    /// (the file came back with its id after the link was dropped and made again), a different
    /// text is a conflict: both are kept.
    fn apply_disk(&mut self, id: i64, rel: &str, base_revision: i64) -> Result<()> {
        let (read, n) = self.read_of(rel)?;
        let Some(memo) = self.db().memo(id)? else { bail!("note introuvable") };
        let base: Option<SyncRow> = match self.rows.get(&id) {
            Some(r) => Some(r.clone()),
            None => self.db().sync_row(id)?.map(|(r, _)| r),
        };
        let origin = self.plan.origins.contains(&id);
        let mut known: HashSet<String> = base.as_ref().map(|b| b.refs.iter().cloned().collect()).unwrap_or_default();
        known.extend(addresses(&memo.body));
        let db = self.db().clone();
        let (body, stale_paths) = self.copies.read_back(&db, &keep_known_references(&n.body, &known), &memo, rel, base.as_ref())?;
        let disk_changed = base.as_ref().is_none_or(|b| b.disk_sha256.as_deref() != Some(read.sha256.as_str()));
        if base.is_none() && !origin && body != memo.body {
            return self.conflict(id, rel);
        }
        // The title: the file's `title:` key, when the file is not as it was, else its name when it was renamed, else the note's.
        // A name changed in case or Unicode form only (a file system that ignores them) is no rename, nor is the one that
        // the note's new title gives: another device renamed both.
        let renamed = base.as_ref().is_some_and(|b| {
            let is_new = b.rel_path.as_deref().is_some_and(|old| name_key(&stem_of(old)) != name_key(&stem_of(rel)));
            is_new && (b.synced_title == memo.title || !is_named_after(&stem_of(rel), &memo.title))
        });
        let title = match &n.title {
            Some(t) => disk_changed.then(|| t.clone()),
            None if renamed => Some(crate::inbound::text::single_line(&stem_of(rel), 500)),
            None => None,
        }
        .filter(|t| *t != memo.title);
        let body_change = (disk_changed && body != memo.body).then_some(body.as_str());
        let tags = (disk_changed && n.has_front_matter).then_some(n.tags.as_slice());
        let named = title.clone().map_or_else(|| self.named_since(&memo, rel, &n, base.as_ref()), Ok)?;
        self.report.needs_full |= named != *title.as_ref().unwrap_or(&memo.title);
        let mut row = self.row_for(id, rel, &read, &n, base.as_ref(), &named);
        row.refs = addresses(body_change.unwrap_or(&memo.body));
        let (summary, write) = match self.db().apply_synced_edit(id, title.as_deref(), body_change, tags, base_revision, &row) {
            Ok(done) => done,
            Err(e) if MemoConflict::find(&e) => return self.conflict(id, rel),
            Err(e) => return Err(e),
        };
        self.core.inner.stop_runs(&write.withdrawn);
        row.synced_revision = summary.revision;
        self.rows.insert(id, row);
        if write.changed {
            self.report.applied += 1;
        }
        if stale_paths {
            // The file moved and still names its attachments as from its former folder.
            return self.write(id, rel);
        }
        if n.uid.as_deref() != Some(self.db().ensure_memo_uid(id)?.as_str()) {
            self.write_id(id, rel)?;
        }
        Ok(())
    }

    /// Both sides changed, and the file's text is not to be kept beside the note `memo`, that has it, or had it: the note
    /// takes the tags it lacks, and its file takes the rest from it. Nothing is written when they are the same (`is_same`: as
    /// far as their texts go).
    fn settle_on_note(&mut self, memo: &Memo, rel: &str, (read, n): (&ReadFile, &DiskNote), is_same: bool) -> Result<()> {
        let id = memo.id;
        let key = |tag: &String| crate::inbound::tags::key(tag);
        let has: HashSet<String> = memo.tags.iter().map(key).collect();
        let lacks: Vec<String> = n.tags.iter().filter(|tag| !has.contains(&key(tag))).cloned().collect();
        let is_same = is_same
            && n.title.as_ref().is_none_or(|title| *title == memo.title)
            && lacks.is_empty()
            && n.tags.iter().map(key).collect::<HashSet<_>>() == has;
        let tags: Option<Vec<String>> = (!lacks.is_empty()).then(|| memo.tags.iter().cloned().chain(lacks).collect());
        let base = self.rows.get(&id).cloned();
        let named = self.named_since(memo, rel, n, base.as_ref())?;
        self.report.needs_full |= named != memo.title;
        let mut row = self.row_for(id, rel, read, n, base.as_ref(), &named);
        row.refs = addresses(&memo.body);
        let (summary, write) = self.db().apply_synced_edit(id, None, None, tags.as_deref(), memo.revision, &row)?;
        self.core.inner.stop_runs(&write.withdrawn);
        self.report.applied += usize::from(write.changed);
        row.synced_revision = summary.revision;
        self.rows.insert(id, row);
        if !is_same {
            return self.write_as(id, rel, false);
        }
        if n.uid.as_deref() != Some(self.db().ensure_memo_uid(id)?.as_str()) {
            self.write_id(id, rel)?;
        }
        Ok(())
    }

    /// Both sides changed: the note keeps its text and is written to its file; a copy beside it
    /// (same project and folder) holds the file's version, and gets its own file at the next pass.
    /// No copy of a text the note has, or had while the user's devices exchange it.
    fn conflict(&mut self, id: i64, rel: &str) -> Result<()> {
        let (read, n) = self.read_of(rel)?;
        let memo = self.db().memo(id)?.context("note introuvable")?;
        let mut known: HashSet<String> = self.rows.get(&id).map(|b| b.refs.iter().cloned().collect()).unwrap_or_default();
        known.extend(addresses(&memo.body));
        // The attachments are the note's: the copy keeps the paths its file gives them, as any file
        // embedded in the folder.
        let body = keep_known_references(&n.body, &known);
        let (db, base) = (self.db().clone(), self.rows.get(&id).cloned());
        let (text, stale_paths) = self.copies.read_back(&db, &body, &memo, rel, base.as_ref())?;
        if text == memo.body || (db.device_sync_state()?.is_some() && self.is_late(&memo, &n, &text)?) {
            return self.settle_on_note(&memo, rel, (&read, &n), text == memo.body && !stale_paths);
        }
        self.keep_beside(&memo, rel, &n, &body)?;
        // The note's own row now holds the file's place, then its text goes to the file.
        let mut row = self.row_for(id, rel, &read, &n, base.as_ref(), &self.named_since(&memo, rel, &n, base.as_ref())?);
        row.synced_revision = memo.revision;
        self.rows.insert(id, row);
        self.write_as(id, rel, false)?;
        self.report.needs_full = true;
        Ok(())
    }

    /// A copy of the note `memo`, beside it, takes `body`, the text of its file `rel`, with the tags the file has.
    fn keep_beside(&mut self, memo: &Memo, rel: &str, n: &DiskNote, body: &str) -> Result<()> {
        let named = if memo.title.trim().is_empty() { stem_of(rel) } else { memo.title.clone() };
        let title = conflict_title(&named, &local_stamp(), self.lang);
        let inserted = self.db().insert_memo_in(
            &NewMemo { title: &title, body, project_id: memo.project_id, confidential: memo.confidential, source: "typed" },
            memo.folder_id,
        )?;
        self.core.inner.stop_runs(&inserted.withdrawn);
        let copy = inserted.memo.id;
        if !n.tags.is_empty() {
            self.db().set_memo_tags(copy, &n.tags)?;
        }
        // The copy's row has no file yet: it is written at the next pass, under its own name.
        let revision = self.db().memo(copy)?.map_or(0, |m| m.revision);
        self.db().upsert_sync_row(&SyncRow {
            memo_id: copy,
            link_id: self.link.id,
            synced_revision: revision,
            synced_title: title.clone(),
            extra_front_matter: n.extras.join("\n"),
            title_key: n.title.is_some(),
            conflict_at: Some(crate::now_iso()),
            ..Default::default()
        })?;
        self.report.conflicts.push((memo.id, copy));
        Ok(())
    }

    /// New notes from the files `items` (each with the id it holds, if not another note's), by
    /// batches of [`IMPORT_BATCH`] notes in one transaction each: a folder being linked holds
    /// thousands. Each file then gets its id written back. Returns the files not imported, and why.
    fn import_all(&mut self, items: &[(&str, Option<&str>)]) -> Vec<(String, anyhow::Error)> {
        let mut errors = Vec::new();
        let mut ready: Vec<NewFile> = Vec::new();
        let mut bytes = 0;
        for (rel, uid) in items {
            self.last_read = None;
            let taken: HashSet<&str> = ready.iter().map(|f| f.uid.as_str()).collect();
            match self.prepare_import(rel, *uid, &taken) {
                Ok(f) => {
                    bytes += f.bytes.as_ref().map_or(0, Vec::len);
                    ready.push(f);
                }
                Err(e) => errors.push(((*rel).to_string(), e)),
            }
            if ready.len() >= IMPORT_BATCH || bytes >= BATCH_BYTES {
                self.insert_new(std::mem::take(&mut ready), &mut errors);
                bytes = 0;
            }
        }
        self.insert_new(ready, &mut errors);
        errors
    }

    /// What a new note is made of a file.
    fn prepare_import(&mut self, rel: &str, uid: Option<&str>, taken: &HashSet<&str>) -> Result<NewFile> {
        let (read, n) = self.read_of(rel)?;
        let title = match &n.title {
            Some(t) => t.clone(),
            None => crate::inbound::text::single_line(&stem_of(rel), 500),
        };
        let body = keep_known_references(&n.body, &HashSet::new());
        let mtime = self.stats.get(rel).and_then(|s| mtime_iso(s.mtime_ns)).unwrap_or_else(crate::now_iso);
        let created = n.created.clone().or_else(|| n.updated.clone()).unwrap_or_else(|| mtime.clone());
        let mut updated = n.updated.clone().unwrap_or(mtime);
        if let (Some(c), Some(u)) = (khairan_protocol::parse_rfc3339(&created), khairan_protocol::parse_rfc3339(&updated))
            && u.timestamp() < c.timestamp()
        {
            updated.clone_from(&created);
        }
        let folder_id = self.folder_for(dir_of(rel))?;
        // An id another note holds, or another file of this batch, is not this file's.
        let uid = match uid {
            Some(u) if !taken.contains(u) && !self.db().uid_taken(u)? => u.to_string(),
            _ => uuid::Uuid::new_v4().to_string(),
        };
        let mut row = self.row_for(0, rel, &read, &n, None, &title);
        row.refs = addresses(&body);
        Ok(NewFile {
            rel: rel.to_string(),
            confidential: n.uid.as_deref().map(|its| self.db().is_uid_secret(its)).transpose()?.unwrap_or(false),
            title,
            body,
            created,
            updated,
            tags: n.tags,
            sha256: read.sha256,
            folder_id,
            write_id: n.uid.as_deref() != Some(uid.as_str()),
            uid,
            row,
            bytes: self.last_read.take().map(|(_, b)| b),
        })
    }

    /// Inserts the notes of `files` in one transaction (each one alone if that fails, so that
    /// one refused file leaves the others imported), then writes their ids back.
    fn insert_new(&mut self, files: Vec<NewFile>, errors: &mut Vec<(String, anyhow::Error)>) {
        if files.is_empty() {
            return;
        }
        let insert = |db: &crate::db::Db, files: &[NewFile]| {
            let items: Vec<(ImportedMemo<'_>, &str, &SyncRow)> = files
                .iter()
                .map(|f| {
                    let m = ImportedMemo {
                        title: &f.title,
                        body: &f.body,
                        project_id: self.project,
                        confidential: f.confidential,
                        created_at: &f.created,
                        updated_at: &f.updated,
                        tags: &f.tags,
                        source_path: &f.rel,
                        content_sha256: &f.sha256,
                        folder_id: f.folder_id,
                    };
                    (m, f.uid.as_str(), &f.row)
                })
                .collect();
            db.insert_synced_memos(&items)
        };
        let db = self.db().clone();
        let inserted: Vec<Result<(i64, i64, crate::db::Withdrawn)>> = match insert(&db, &files) {
            Ok(done) => done.into_iter().map(Ok).collect(),
            Err(e) if files.len() == 1 => vec![Err(e)],
            Err(_) => files
                .iter()
                .map(|f| insert(&db, std::slice::from_ref(f)).and_then(|v| v.into_iter().next().context("note non créée")))
                .collect(),
        };
        for (f, done) in files.into_iter().zip(inserted) {
            let (id, revision, withdrawn) = match done {
                Ok(done) => done,
                Err(e) => {
                    errors.push((f.rel, e));
                    continue;
                }
            };
            self.core.inner.stop_runs(&withdrawn);
            let mut row = f.row;
            row.memo_id = id;
            row.synced_revision = revision;
            self.rows.insert(id, row);
            self.report.imported += 1;
            if f.confidential {
                // What it says is in the note: nothing of it stays in the folder.
                if let Err(e) = self.put_away(&f.rel, false).and_then(|()| self.without_file(id)) {
                    errors.push((f.rel, e));
                }
            } else if f.write_id {
                self.last_read = f.bytes.map(|b| (f.rel.clone(), b));
                if let Err(e) = self.write_id(id, &f.rel) {
                    errors.push((f.rel, e));
                }
            }
        }
    }

    /// A note an earlier import made from this file, unchanged on both sides since: it takes the
    /// file's text (the import had moved its first heading into the title and its unknown keys
    /// into a block of its text), keeps its title, and the file gets its id.
    fn adopt(&mut self, id: i64, rel: &str) -> Result<()> {
        let (read, n) = self.read_of(rel)?;
        let memo = self.db().memo(id)?.context("note introuvable")?;
        let known: HashSet<String> = addresses(&memo.body).into_iter().collect();
        let body = keep_known_references(&n.body, &known);
        let mut row = self.row_for(id, rel, &read, &n, None, &memo.title);
        row.refs = addresses(&body);
        let change = (body != memo.body).then_some(body.as_str());
        let (summary, write) = self.db().apply_synced_edit(id, None, change, None, memo.revision, &row)?;
        self.core.inner.stop_runs(&write.withdrawn);
        row.synced_revision = summary.revision;
        self.rows.insert(id, row);
        self.write_id(id, rel)
    }

    fn apply(&mut self, a: &Action) -> Result<()> {
        // What an earlier action read is no use to this one.
        self.last_read = None;
        match a {
            Action::Write { memo, rel_path } => self.write(*memo, rel_path),
            Action::Move { memo, from, to } => {
                let stat = disk::move_file(&self.root, from, to)?;
                if let Some(row) = self.rows.get_mut(memo) {
                    row.rel_path = Some(to.clone());
                    if let Some(title) = self.titles.get(memo) {
                        row.synced_title = (*title).to_string();
                    }
                    row.named_at = named_at(from, to, row.named_at);
                    row.disk_size = i64::try_from(stat.size).ok();
                    row.disk_mtime_ns = Some(stat.mtime_ns);
                    let row = row.clone();
                    self.db().upsert_sync_row(&row)?;
                }
                self.stats.insert(to.clone(), stat);
                self.report.wrote += 1;
                if dir_of(from) != dir_of(to) && self.copies.has(*memo) {
                    // Its attachments are named from its new folder.
                    return self.write(*memo, to);
                }
                Ok(())
            }
            Action::Remove { memo, rel_path, to_trash, keep_row } => {
                // Nothing of a confidential note goes to the vault's trash, whatever else became of it.
                self.put_away(rel_path, *to_trash && !self.db().is_memo_secret(*memo)?)?;
                if *keep_row {
                    self.without_file(*memo)?;
                } else {
                    self.db().delete_sync_row(*memo)?;
                    self.rows.remove(memo);
                }
                Ok(())
            }
            Action::Import { rel_path, uid } => match self.import_all(&[(rel_path.as_str(), uid.as_deref())]).pop() {
                Some((_, e)) => Err(e),
                None => Ok(()),
            },
            Action::Adopt { memo, rel_path } => self.adopt(*memo, rel_path),
            Action::ApplyDisk { memo, rel_path, base_revision } => self.apply_disk(*memo, rel_path, *base_revision),
            Action::Conflict { memo, rel_path } => self.conflict(*memo, rel_path),
            Action::Trash { memo } => {
                self.core.delete_memo(*memo)?;
                // A blank note is deleted outright, its row with it.
                if self.db().sync_row(*memo)?.is_some() {
                    self.without_file(*memo)?;
                }
                self.report.trashed += 1;
                Ok(())
            }
            Action::Forget { memo } => {
                self.rows.remove(memo);
                self.db().delete_sync_row(*memo)
            }
            Action::Restore { memo, rel_path, apply_disk } => {
                self.core.restore_memo(*memo)?;
                self.report.applied += 1;
                if *apply_disk {
                    let revision = self.db().memo(*memo)?.context("note introuvable")?.revision;
                    self.apply_disk(*memo, rel_path, revision)?;
                }
                Ok(())
            }
            Action::MoveNote { memo, dir } => {
                let folder = self.folder_for(dir)?;
                let summary = self.core.move_memo(*memo, folder, self.project)?;
                if let Some(row) = self.rows.get_mut(memo) {
                    row.synced_revision = summary.revision;
                    let row = row.clone();
                    self.db().upsert_sync_row(&row)?;
                }
                self.report.applied += 1;
                Ok(())
            }
            Action::WriteId { memo, rel_path } => self.write_id(*memo, rel_path),
            Action::Meet { memo, rel_path } => self.meet(*memo, rel_path),
            Action::Leave { memo, rel_path, is_ours } => self.leave(*memo, rel_path, *is_ours),
            Action::PutAway { rel_path, to_trash } => self.put_away(rel_path, *to_trash),
            Action::Lose { memo } => self.without_file(*memo),
        }
    }

    /// The row of the note `memo` has no file any more.
    fn without_file(&mut self, memo: i64) -> Result<()> {
        let Some(row) = self.rows.get_mut(&memo) else { return Ok(()) };
        row.rel_path = None;
        row.disk_sha256 = None;
        row.disk_size = None;
        row.disk_mtime_ns = None;
        let row = row.clone();
        self.db().upsert_sync_row(&row)
    }

    /// Applies the actions of the plan, one note at a time. A note whose action failed gets none of the others of this pass
    /// (its file is never removed after its text could not be applied, say): those notes.
    fn apply_all(&mut self) -> HashSet<i64> {
        let actions = &self.plan.actions;
        let mut failed: HashSet<i64> = HashSet::new();
        let mut next = 0;
        while let Some(action) = actions.get(next) {
            next += 1;
            if matches!(action, Action::Import { .. }) {
                // The files to import that follow each other, in batches.
                let items: Vec<(&str, Option<&str>)> = actions
                    .iter()
                    .skip(next - 1)
                    .map_while(|a| match a {
                        Action::Import { rel_path, uid } => Some((rel_path.as_str(), uid.as_deref())),
                        _ => None,
                    })
                    .collect();
                next += items.len() - 1;
                for (path, e) in self.import_all(&items) {
                    self.fail(&path, &e);
                }
                continue;
            }
            // A note's id written back goes to its file before anything else is done to it.
            if action.memo().is_some_and(|m| self.id_pending(m)) {
                self.flush_ids();
            }
            failed.extend(self.ids_failed.drain());
            if action.memo().is_some_and(|m| failed.contains(&m)) {
                continue;
            }
            if let Err(e) = self.apply(action) {
                failed.extend(action.memo());
                let path = match action {
                    Action::Write { rel_path, .. }
                    | Action::Remove { rel_path, .. }
                    | Action::Import { rel_path, .. }
                    | Action::Adopt { rel_path, .. }
                    | Action::ApplyDisk { rel_path, .. }
                    | Action::Conflict { rel_path, .. }
                    | Action::Restore { rel_path, .. }
                    | Action::WriteId { rel_path, .. }
                    | Action::Meet { rel_path, .. }
                    | Action::Leave { rel_path, .. }
                    | Action::PutAway { rel_path, .. } => rel_path.clone(),
                    Action::Move { to, .. } => to.clone(),
                    Action::MoveNote { dir, .. } => dir.clone(),
                    Action::Trash { memo } | Action::Forget { memo } | Action::Lose { memo } => format!("#{memo}"),
                };
                self.fail(&path, &e);
            }
        }
        self.flush_ids();
        failed.extend(self.ids_failed.drain());
        failed
    }

    /// Writes again the files of the notes whose attachments have no copy yet: synced before the
    /// attachments were copied, or not written the last time.
    fn copy_missing(&mut self, failed: &HashSet<i64>) -> Result<()> {
        let mut waiting: Vec<(i64, String)> = Vec::new();
        for row in self.rows.values().filter(|r| !failed.contains(&r.memo_id) && !r.refs.is_empty()) {
            let Some(rel) = row.rel_path.clone() else { continue };
            if self.copies.waits(self.db(), row.memo_id, &row.refs)? {
                waiting.push((row.memo_id, rel));
            }
        }
        waiting.sort_unstable();
        for (id, rel) in waiting {
            if let Err(e) = self.write(id, &rel) {
                self.fail(&rel, &e);
            }
        }
        Ok(())
    }

    /// Files touched but not changed (same content, a new modification time): their row takes
    /// the new stat, so the next pass does not read them again.
    fn restat(&mut self) -> Result<()> {
        let by_path: HashMap<String, i64> = self.rows.values().filter_map(|r| Some((r.rel_path.clone()?, r.memo_id))).collect();
        for (path, r) in &self.reads {
            let (Some(memo), Some(stat)) = (by_path.get(path), self.stats.get(path)) else { continue };
            let Some(row) = self.rows.get(memo) else { continue };
            if row.disk_sha256.as_deref() == Some(r.sha256.as_str())
                && (row.disk_size != i64::try_from(stat.size).ok() || row.disk_mtime_ns != Some(stat.mtime_ns))
            {
                let row = SyncRow { disk_size: i64::try_from(stat.size).ok(), disk_mtime_ns: Some(stat.mtime_ns), ..row.clone() };
                self.core.inner.db.upsert_sync_row(&row)?;
            }
        }
        Ok(())
    }
}

/// What one step of a pass did ([`Core::step`]).
struct Done {
    /// It looked at what the saved notes need only ([`super::narrow`]): nothing is left to do of their embeds and attachments.
    is_narrow: bool,
    report: PassReport,
    errors: Vec<MemoSyncFileError>,
    /// The folder, as it was before.
    view: DiskView,
    /// The names of the files that notes embed, which the walk looked for.
    embedded: HashSet<String>,
    /// Copies of no attachment any more ([`Copies::take_over`]).
    orphans: Vec<CopyRow>,
}

impl Done {
    /// `first` was done just before.
    fn comes_after(&mut self, first: Done) {
        let (report, first_report) = (&mut self.report, first.report);
        report.wrote += first_report.wrote;
        report.applied += first_report.applied;
        report.imported += first_report.imported;
        report.trashed += first_report.trashed;
        report.attached += first_report.attached;
        report.conflicts.extend(first_report.conflicts);
        report.removed_secret += first_report.removed_secret;
        report.unsynced.extend(first_report.unsynced);
        self.orphans.extend(first.orphans);
        let new: Vec<_> = first.errors.into_iter().filter(|e| !self.errors.contains(e)).collect();
        self.errors.extend(new);
    }
}

impl Core {
    /// One pass of the link `link_id` over `scope`: brings its notes and its folder in step (see
    /// the module), records the link's state, and tells the lists when notes changed. A link whose
    /// project is confidential pauses (its files left as they are); a folder gone pauses it as
    /// `missing` and comes back by itself; a pass that sees many files disappear pauses it until
    /// the user says what to do.
    ///
    /// # Errors
    ///
    /// An unknown link (« dossier synchronisé introuvable ») and database errors. A file that
    /// cannot be read or written is no error: it is listed in the link's `file_errors`.
    pub(crate) fn reconcile_link(&self, link_id: i64, scope: &Scope) -> Result<PassReport> {
        self.reconcile(link_id, scope, false)
    }

    /// [`Core::reconcile_link`]; `deletions_confirmed`: the user chose to trash the notes of the
    /// files gone at once, so the mass-deletion guard does not pause this pass.
    pub(crate) fn reconcile(&self, link_id: i64, scope: &Scope, deletions_confirmed: bool) -> Result<PassReport> {
        let lock = self.inner.memo_sync.pass_lock(link_id);
        let _one_at_a_time = lock.lock().unwrap_or_else(|e| e.into_inner());
        let before = self.inner.db.sync_link(link_id)?;
        let report = self.reconcile_pass(link_id, scope, deletions_confirmed);
        // Whatever it did, the polls compare the folders with the rows as they are now: the
        // sync's own writes are never taken for changes made on disk.
        self.inner.memo_sync.passed(link_id, report.as_ref().map_or(&[][..], |r| r.unsynced.as_slice()));
        match &report {
            Ok(_) => self.inner.memo_sync.pass_succeeded(link_id),
            Err(_) => self.inner.memo_sync.pass_failed(link_id),
        }
        let report = report?;
        if !deletions_confirmed {
            // The user's own choice to trash them does not count against the next removals.
            self.inner.memo_sync.record_trashes(link_id, report.trashed);
        }
        // The settings' list of links follows: a state that moved, or something synced.
        if let Some(after) = self.inner.db.sync_link(link_id)? {
            let moved = before.as_ref().is_none_or(|b| {
                (b.state, b.pending_deletions, &b.last_error, &b.file_errors)
                    != (after.state, after.pending_deletions, &after.last_error, &after.file_errors)
            });
            if moved || report.wrote > 0 || report.changed_notes() {
                match self.memo_sync_link(&after) {
                    Ok(view) => self.inner.emit(CoreEvent::MemoSync(view)),
                    Err(e) => tracing::warn!(link = link_id, "notes sync: link not read back: {e:#}"),
                }
            }
        }
        Ok(report)
    }

    fn reconcile_pass(&self, link_id: i64, scope: &Scope, deletions_confirmed: bool) -> Result<PassReport> {
        let db = &self.inner.db;
        // Another device may keep this folder from now on.
        db.sync_settle_folders()?;
        let link = db.sync_link(link_id)?.context("dossier synchronisé introuvable")?;
        if db.sync_is_first_reading()? {
            // Nor is it known yet which device keeps it.
            return Ok(PassReport::new(link.state));
        }
        // A link's first pass looks at everything (imported notes are matched to their files then).
        let scope = if link.last_sync_at.is_none() { &Scope::All } else { scope };
        let lang = self.settings().lang();
        let before = link.state;
        if db.sync_link_secret(&link)? {
            if before != MemoSyncState::PausedConfidential {
                db.set_sync_link_state(link.id, MemoSyncState::PausedConfidential, 0, None, &[])?;
                self.notify_link(&link, MemoSyncState::PausedConfidential, 0, lang);
            }
            return Ok(PassReport::new(MemoSyncState::PausedConfidential));
        }
        if before.paused() && before != MemoSyncState::Missing {
            return Ok(PassReport::new(before));
        }
        let is_exchanged = db.device_sync_state()?.is_some();
        if is_exchanged && db.sync_heed(link.id, &claims::read(Path::new(&link.dir)))? {
            // The device that keeps it left word of it there: that comes with the files, and this one did not hear of it yet.
            return Ok(PassReport::new(MemoSyncState::PausedElsewhere));
        }
        // Another device may have written these files: whose each is, and what it says, is settled first.
        let taking = before == MemoSyncState::Syncing && is_exchanged;
        let taken = if taking {
            match self.step(&link, &Scope::All, false, true, lang)? {
                ControlFlow::Break(paused) => return Ok(paused),
                ControlFlow::Continue(done) => Some(done),
            }
        } else {
            None
        };
        let scope = if taking { &Scope::All } else { scope };
        let mut done = match self.step(&link, scope, deletions_confirmed, false, lang)? {
            ControlFlow::Break(paused) => return Ok(paused),
            ControlFlow::Continue(done) => done,
        };
        if let Some(taken) = taken {
            done.comes_after(taken);
        }
        let Done { is_narrow, mut report, mut errors, mut view, embedded, orphans } = done;
        let root = PathBuf::from(&link.dir);
        // (5) The images and files the notes embed, now that their texts are in.
        let rows = if is_narrow { Vec::new() } else { db.link_embeds(link.id)? };
        if !rows.is_empty() {
            let mut names = embeds::names(&rows);
            if !names.is_subset(&embedded) {
                // Texts that came in with this pass embed files the walk was not asked for.
                names.extend(attachments::names(&db.attachment_copies(link.id)?));
                view = disk::walk_for(&root, &names);
            }
            match self.take_embeds(&root, &view, &rows, matches!(scope, Scope::All)) {
                Ok(n) => report.attached = n,
                // The notes are in: the next poll tries the images again.
                Err(e) => tracing::warn!(link = link.id, "notes sync: embedded files not taken: {e:#}"),
            }
            errors.extend(embeds::refusals(&db.link_embeds(link.id)?, lang));
        }
        // The copies of the attachments: those changed on disk, then those to remove.
        let copies = if is_narrow { Vec::new() } else { db.attachment_copies(link.id)? };
        if !copies.is_empty() || !orphans.is_empty() {
            match self.sync_copies(&link, &root, &view, (&copies, orphans), matches!(scope, Scope::All)) {
                Ok((taken, removed)) => {
                    report.attached += taken;
                    report.wrote += removed;
                }
                Err(e) => tracing::warn!(link = link.id, "notes sync: copies of attachments not synced: {e:#}"),
            }
            errors.extend(attachments::refusals(&db.attachment_copies(link.id)?, lang));
        }
        // (6) The link's state.
        let last_error =
            (!errors.is_empty()).then(|| tr(lang, "certains fichiers n'ont pas été synchronisés", "some files were not synced"));
        db.set_sync_link_state(link.id, MemoSyncState::Active, 0, last_error.as_deref(), &errors)?;
        db.mark_link_synced(link.id, &crate::now_iso())?;
        if report.changed_notes() {
            // The background loop takes this one for the sync's own: no full pass again for it.
            self.inner.memo_sync.own_change();
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        self.notify_report(&link, &report, lang);
        Ok(report)
    }

    /// Looks at the notes of `link` and at its folder, plans what brings them in step, and does it. `Break`: the link pauses.
    /// `taking`: another device may have kept the folder until now ([`plan_taking`]).
    fn step(
        &self,
        link: &LinkRow,
        scope: &Scope,
        deletions_confirmed: bool,
        taking: bool,
        lang: &'static str,
    ) -> Result<ControlFlow<PassReport, Done>> {
        let db = &self.inner.db;
        let (mut link, before) = (link.clone(), link.state);
        let narrow = match scope {
            Scope::Notes(ids) if !taking => self.narrow_look(&link, ids)?,
            _ => None,
        };
        let is_narrow = narrow.is_some();
        let project = db.sync_link_project(&link)?;
        let root = PathBuf::from(&link.dir);
        let (notes, rows, folders, embedded_rows, copies, embedded, view) = if let Some(n) = narrow {
            (n.notes, n.rows, n.folders, Vec::new(), n.copies, HashSet::new(), n.view)
        } else {
            // (1) The database: short reads only.
            let (notes, rows, folders) = db.sync_scope(&link)?;
            // (2) The disk, with no connection held.
            let embedded_rows = db.link_embeds(link.id)?;
            let copies = db.attachment_copies(link.id)?;
            let mut embedded = embeds::names(&embedded_rows);
            embedded.extend(attachments::names(&copies));
            let view = disk::walk_for(&root, &embedded);
            (notes, rows, folders, embedded_rows, copies, embedded, view)
        };
        if view.root_missing {
            if before != MemoSyncState::Missing {
                db.set_sync_link_state(link.id, MemoSyncState::Missing, 0, None, &[])?;
                self.notify_link(&link, MemoSyncState::Missing, 0, lang);
            }
            return Ok(ControlFlow::Break(PassReport::new(MemoSyncState::Missing)));
        }
        if before == MemoSyncState::Missing {
            // The folder is back (a drive mounted again).
            link.state = MemoSyncState::Active;
        }
        let mut snapshot = Snapshot {
            link: link.clone(),
            notes,
            rows,
            folders,
            elsewhere: HashMap::new(),
            strays: HashMap::new(),
            origins: HashMap::new(),
            deletions_confirmed,
            recently_trashed: self.inner.memo_sync.recent_trashes(link.id),
        };
        // Only what the plan needs is kept of each file (not its text): the few applied are read
        // again, so memory stays small whatever the folder holds.
        let mut reads: Vec<ReadFile> = Vec::new();
        for batch in files_to_read(&snapshot, &view, scope).chunks(READ_BATCH) {
            reads.extend(batch.iter().map(|rel| disk::read_note(&root, rel).light()));
        }
        let uids = || reads.iter().filter_map(|r| r.note.as_ref().ok()?.uid.clone());
        if taking && link.last_sync_at.is_none() && db.sync_first_look(link.id, &uids().collect::<Vec<_>>())? {
            // Another of the user's devices writes these files.
            return Ok(ControlFlow::Break(PassReport::new(MemoSyncState::PausedElsewhere)));
        }
        disk::remove_leftovers(&root, &view.leftovers);
        // What the files read point at outside this link's notes: short reads again.
        let own: HashSet<&str> = snapshot.notes.iter().filter_map(|n| n.uid.as_deref()).collect();
        let uids: Vec<String> = uids().filter(|u| !own.contains(u.as_str())).collect();
        for u in db.sync_rows_by_uid(&uids)? {
            if u.link != link.id {
                let present = u.rel_path.as_deref().is_some_and(|rel| std::fs::symlink_metadata(Path::new(&u.dir).join(rel)).is_ok());
                // Of a folder that another device keeps, or that is not there, nothing says that the file left it.
                let is_kept = || Ok::<_, anyhow::Error>(db.sync_link(u.link)?.is_some_and(|l| l.state == MemoSyncState::Active));
                let present = present || (taking && !(is_kept()? && Path::new(&u.dir).is_dir()));
                let e = Elsewhere { memo: u.memo, link: u.link, revision: u.synced_revision, deleted: u.deleted, present };
                snapshot.elsewhere.insert(u.uid, e);
            }
        }
        if taking {
            let gone = snapshot.notes.iter().filter(|n| n.gone).filter_map(|n| n.uid.clone());
            snapshot.strays = db.sync_strays(&uids.into_iter().chain(gone).collect::<Vec<_>>())?;
        }
        if link.last_sync_at.is_none() {
            let rowed: HashSet<&str> = snapshot.rows.iter().filter_map(|r| r.rel_path.as_deref()).collect();
            let paths: Vec<String> = reads.iter().map(|r| r.rel_path.clone()).filter(|p| !rowed.contains(p.as_str())).collect();
            for (path, memo, sha, at) in db.memos_by_origin_path(&link, &paths)? {
                snapshot.origins.entry(path).or_insert((memo, sha, at));
            }
        }
        // (3) The plan.
        let planned = if taking { plan_taking(&snapshot, &view, &reads) } else { plan(&snapshot, &view, &reads, scope) };
        if let Some(state) = planned.pause {
            db.set_sync_link_state(link.id, state, planned.pending_deletions, None, &[])?;
            if state != before {
                self.notify_link(&link, state, planned.pending_deletions, lang);
            }
            return Ok(ControlFlow::Break(PassReport::new(state)));
        }
        if matches!(scope, Scope::All)
            && let Some(claim) = db.sync_claim(link.id)?
            && let Err(e) = claims::leave(&root, &claim)
        {
            // Before all the rest, that is to reach the other devices after it.
            tracing::warn!(link = link.id, "notes sync: {e:#}");
        }
        // Who names the notes whose file is about to be renamed: their wikilinks follow (#1279).
        let renamed = self.renamed_files(&link, &planned.actions, &snapshot.rows)?;
        if let Some(r) = &renamed {
            self.record_renames(&link, r)?;
        }
        // (4) Apply, one note at a time.
        let there = db.sync_copies_there(link.id)?;
        let gone: HashSet<i64> = snapshot.notes.iter().filter(|n| n.gone).map(|n| n.id).collect();
        let mut pass = Pass {
            core: self,
            link: &link,
            root: root.clone(),
            project,
            rows: snapshot.rows.iter().filter(|r| !gone.contains(&r.memo_id)).map(|r| (r.memo_id, r.clone())).collect(),
            titles: snapshot.notes.iter().map(|n| (n.id, n.title.as_str())).collect(),
            reads: reads.into_iter().map(|r| (r.rel_path.clone(), r)).collect(),
            stats: view.stats.iter().map(|s| (s.rel_path.clone(), s.clone())).collect(),
            plan: &planned,
            report: PassReport::new(MemoSyncState::Active),
            errors: planned
                .errors
                .iter()
                .map(|e| MemoSyncFileError { path: e.path.clone(), error: crate::i18n_messages::localize(lang, &e.error) })
                .collect(),
            lang,
            ids: Vec::new(),
            ids_bytes: 0,
            ids_failed: HashSet::new(),
            last_read: None,
            copies: Copies::new(link.id, &root, &copies, &embedded_rows, &there),
        };
        if taking {
            // Before any text is read: a file names the copies by where they are.
            pass.copies.take_over(db, &copies, &there)?;
        }
        let failed = pass.apply_all();
        if matches!(scope, Scope::All) && !taking {
            pass.copy_missing(&failed)?;
        }
        pass.restat()?;
        if let Some(r) = &renamed {
            // A link typed on disk before the rename may only have come in with this pass.
            self.record_renames(&link, r)?;
        }
        let unsynced: Vec<DiskStat> = pass.errors.iter().filter_map(|e| pass.stats.get(&e.path).cloned()).collect();
        let (mut report, errors, orphans) = (pass.report, pass.errors, pass.copies.orphans());
        report.needs_full |= planned.needs_full;
        report.unsynced = unsynced;
        Ok(ControlFlow::Continue(Done { is_narrow, report, errors, view, embedded, orphans }))
    }

    /// Takes the copies changed on disk, then removes those that are not to be there any more, and those of no attachment.
    /// Returns how many notes changed, and how many files were removed.
    fn sync_copies(
        &self,
        link: &LinkRow,
        root: &Path,
        view: &DiskView,
        (copies, orphans): (&[CopyRow], Vec<CopyRow>),
        retry: bool,
    ) -> Result<(usize, usize)> {
        let taken = self.take_copies(link.id, root, view, copies, retry, attachments::QUIET)?;
        let mut rows = self.inner.db.attachment_copies(link.id)?;
        rows.extend(orphans);
        let shown = embeds::shown(&self.inner.db.link_embeds(link.id)?, view);
        Ok((taken, self.drop_copies(link.id, root, &rows, shown)?))
    }

    /// Tells the user a link paused, or went on again.
    fn notify_link(&self, link: &LinkRow, state: MemoSyncState, pending: i64, lang: &str) {
        let dir = &link.dir;
        let body = match state {
            MemoSyncState::PausedConfidential => tr(
                lang,
                "Le projet est confidentiel : plus rien n'est écrit dans {dir}. Les fichiers déjà écrits y restent.",
                "The project is confidential: nothing more is written to {dir}. The files already written stay there.",
            ),
            MemoSyncState::PausedDeletions => tr(
                lang,
                "{n} fichiers ont disparu de {dir} d'un coup : la synchronisation attend votre choix, aucune note n'a été mise à la corbeille.",
                "{n} files disappeared from {dir} at once: syncing waits for your choice, no note was moved to the trash.",
            ),
            MemoSyncState::Missing => tr(
                lang,
                "Dossier introuvable : {dir}. La synchronisation reprendra quand il sera de retour.",
                "Folder not found: {dir}. Syncing resumes when it is back.",
            ),
            // What another device does is no news of this one's: the settings say it.
            MemoSyncState::Active | MemoSyncState::Syncing | MemoSyncState::PausedElsewhere => return,
        };
        self.inner.emit(CoreEvent::Notify {
            title: tr(lang, "Synchronisation en pause", "Sync paused"),
            body: body.replace("{dir}", dir).replace("{n}", &pending.to_string()),
            route: Some(SETTINGS_ROUTE.into()),
        });
    }

    /// Tells the user about the conflicts and the files removed because their note became
    /// confidential.
    fn notify_report(&self, link: &LinkRow, report: &PassReport, lang: &str) {
        for (_, copy) in &report.conflicts {
            let title = match self.inner.db.memo(*copy) {
                Ok(m) => m.map(|m| m.title).unwrap_or_default(),
                Err(e) => {
                    tracing::warn!(link = link.id, "notes sync: conflict copy {copy} not read: {e:#}");
                    String::new()
                }
            };
            self.inner.emit(CoreEvent::Notify {
                title: tr(lang, "Conflit de synchronisation", "Sync conflict"),
                body: tr(
                    lang,
                    "La note a changé dans Khairan et dans {dir} : la version du fichier est gardée dans « {title} ».",
                    "The note changed both in Khairan and in {dir}: the file's version is kept in “{title}”.",
                )
                .replace("{dir}", &link.dir)
                .replace("{title}", &title),
                route: Some(SETTINGS_ROUTE.into()),
            });
        }
        if report.removed_secret > 0 {
            self.inner.emit(CoreEvent::Notify {
                title: tr(lang, "Note confidentielle retirée du dossier", "Confidential note removed from the folder"),
                body: tr(
                    lang,
                    "Son fichier a été supprimé de {dir}. Si ce dossier est suivi par git ou sauvegardé, son historique peut encore en garder des versions.",
                    "Its file was deleted from {dir}. If this folder is tracked by git or backed up, its history may still hold earlier versions.",
                )
                .replace("{dir}", &link.dir),
                route: Some(SETTINGS_ROUTE.into()),
            });
        }
    }
}
