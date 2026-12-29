//! File operations of a linked folder: a bounded walk that never follows a symbolic link, bounded
//! reads, atomic writes (a temporary file renamed, confidentiality checked again just before),
//! removal to the vault's `.trash/`, and the checks of a folder given to link. Never a database
//! call here: the sync calls these with no connection held.

use super::format::{name_key, parse_file};
use super::plan::{DiskStat, DiskView, ReadFile};
use super::{MAX_SYNC_FILES, MAX_SYNC_FOLDERS};
use crate::core::MAX_BODY_BYTES;
use crate::inbound::text::{Max, checked_block, checked_line};
use crate::memo_import::{MAX_DEPTH, MAX_RAW_NOTE_BYTES, is_markdown_ext, normalize_confined_path, sha256_hex};
use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Characters of a note's title.
const MAX_TITLE_CHARS: usize = 500;

/// Suffix of the temporary file an atomic write renames (hidden: a walk never sees it).
const TMP_SUFFIX: &str = ".khairan-tmp";

/// Modification time of `meta`, in nanoseconds since 1970 (negative before).
fn mtime_ns(meta: &std::fs::Metadata) -> i64 {
    match meta.modified() {
        Ok(t) => match t.duration_since(UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_nanos()).unwrap_or(i64::MAX),
            Err(e) => -i64::try_from(e.duration().as_nanos()).unwrap_or(i64::MAX),
        },
        Err(_) => 0,
    }
}

fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// Every Markdown file (`.md`, `.markdown`) of `root` and its sub-folders: hidden files and folders
/// skipped, symbolic links never followed, bounded ([`MAX_SYNC_FILES`] files, [`MAX_SYNC_FOLDERS`]
/// folders, [`MAX_DEPTH`] levels). A cut walk, or a sub-folder that cannot be read, is
/// `complete: false`; a root gone or not a folder is `root_missing`.
pub(crate) fn walk(root: &Path) -> DiskView {
    walk_for(root, &HashSet::new())
}

/// [`walk`], with the size and modification time of the files the notes embed: those that are not
/// Markdown and whose name ([`name_key`]) is one of `embedded`. No other file is looked at.
pub(crate) fn walk_for(root: &Path, embedded: &HashSet<String>) -> DiskView {
    match std::fs::symlink_metadata(root) {
        Ok(m) if m.is_dir() => {}
        _ => return DiskView { root_missing: true, ..DiskView::default() },
    }
    #[cfg(test)]
    {
        probe::walking(root);
    }
    let mut view = DiskView { complete: true, bare: true, ..DiskView::default() };
    let mut folders = 0usize;
    // (folder, its path from the root, its depth)
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, rel, depth)) = stack.pop() {
        folders += 1;
        if folders > MAX_SYNC_FOLDERS {
            view.complete = false;
            break;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) if depth == 0 => return DiskView { root_missing: true, ..DiskView::default() },
            Err(_) => {
                view.complete = false;
                continue;
            }
        };
        for entry in entries {
            view.bare = false;
            #[cfg(test)]
            {
                probe::look(root);
            }
            let Ok(entry) = entry else {
                view.complete = false;
                continue;
            };
            let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
            if hidden(&name) {
                // A temporary file of a write that never ended (a crash): removed at the pass.
                if name.ends_with(TMP_SUFFIX) && entry.file_type().is_ok_and(|k| k.is_file()) {
                    view.leftovers.push(if rel.is_empty() { name } else { format!("{rel}/{name}") });
                }
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                view.complete = false;
                continue;
            };
            let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if kind.is_dir() {
                if depth + 1 > MAX_DEPTH {
                    view.complete = false;
                } else {
                    stack.push((entry.path(), path, depth + 1));
                }
            } else if kind.is_file() && is_markdown_ext(&name) {
                if view.stats.len() >= MAX_SYNC_FILES {
                    view.complete = false;
                    break;
                }
                let Ok(meta) = entry.metadata() else {
                    view.complete = false;
                    continue;
                };
                view.stats.push(DiskStat { rel_path: path, size: meta.len(), mtime_ns: mtime_ns(&meta) });
            } else if kind.is_file()
                && !embedded.is_empty()
                && view.files.len() < MAX_SYNC_FILES
                && embedded.contains(&name_key(&name))
                && let Ok(meta) = entry.metadata()
            {
                view.files.push(DiskStat { rel_path: path, size: meta.len(), mtime_ns: mtime_ns(&meta) });
            }
        }
        if view.stats.len() >= MAX_SYNC_FILES && !stack.is_empty() {
            view.complete = false;
            break;
        }
    }
    view.stats.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    view.files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    view
}

/// What one folder holds, as a walk takes it: the names only, no file looked at.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    /// Markdown files.
    pub files: HashSet<String>,
    pub dirs: HashSet<String>,
    /// Temporary files of writes a crash interrupted.
    pub leftovers: Vec<String>,
}

/// The folder `dir` of `root` (`""`: the root itself), not its sub-folders. `None`: it cannot all be
/// read.
pub(crate) fn list(root: &Path, dir: &str) -> Option<Listing> {
    let mut listing = Listing::default();
    for entry in std::fs::read_dir(root.join(dir)).ok()? {
        #[cfg(test)]
        {
            probe::look(root);
        }
        let entry = entry.ok()?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
        let kind = entry.file_type().ok()?;
        if hidden(&name) {
            if name.ends_with(TMP_SUFFIX) && kind.is_file() {
                listing.leftovers.push(name);
            }
        } else if kind.is_dir() {
            listing.dirs.insert(name);
        } else if kind.is_file() && is_markdown_ext(&name) {
            listing.files.insert(name);
        }
    }
    Some(listing)
}

/// What the tests watch of the disk operations, per linked folder (tests run side by side, each
/// with its own folder): the files read, and a check run while a walk is going on.
#[cfg(test)]
pub(crate) mod probe {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    type Check = Arc<dyn Fn() + Send + Sync>;

    static READS: Mutex<Option<HashMap<PathBuf, usize>>> = Mutex::new(None);
    static WALKS: Mutex<Option<HashMap<PathBuf, usize>>> = Mutex::new(None);
    static LOOKED: Mutex<Option<HashMap<PathBuf, usize>>> = Mutex::new(None);
    static ON_WALK: Mutex<Option<HashMap<PathBuf, Check>>> = Mutex::new(None);

    fn count(of: &Mutex<Option<HashMap<PathBuf, usize>>>, root: &Path) {
        *of.lock().unwrap().get_or_insert_with(HashMap::new).entry(root.to_path_buf()).or_default() += 1;
    }

    fn counted(of: &Mutex<Option<HashMap<PathBuf, usize>>>, root: &Path) -> usize {
        of.lock().unwrap().as_ref().and_then(|m| m.get(root).copied()).unwrap_or(0)
    }

    pub(crate) fn read(root: &Path) {
        count(&READS, root);
    }

    /// A file of `root` whose size and date were asked, or a name seen in one of its folders.
    pub(crate) fn look(root: &Path) {
        count(&LOOKED, root);
    }

    pub(crate) fn looked(root: &Path) -> usize {
        counted(&LOOKED, root)
    }

    /// Walks of the whole of `root` so far.
    pub(crate) fn walks(root: &Path) -> usize {
        counted(&WALKS, root)
    }

    /// Files read under `root` so far (notes and raw reads before a write).
    pub(crate) fn reads(root: &Path) -> usize {
        counted(&READS, root)
    }

    pub(crate) fn walking(root: &Path) {
        count(&WALKS, root);
        let check = ON_WALK.lock().unwrap().as_ref().and_then(|m| m.get(root).cloned());
        if let Some(check) = check {
            check();
        }
    }

    /// Runs `check` each time `root` is walked.
    pub(crate) fn on_walk(root: &Path, check: impl Fn() + Send + Sync + 'static) {
        ON_WALK.lock().unwrap().get_or_insert_with(HashMap::new).insert(root.to_path_buf(), Arc::new(check));
    }
}

/// `rel` when it is a plain relative path inside the folder (no absolute path, no `..`, no hidden
/// segment).
fn confined(rel: &str) -> Result<&str> {
    if normalize_confined_path("", rel).as_deref() != Some(rel) {
        bail!("chemin du fichier invalide");
    }
    Ok(rel)
}

/// The path of `rel` under `root`, its parent folders created, none of them a symbolic link (a
/// write never leaves the linked folder).
fn confined_parent(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel = confined(rel)?;
    let mut dir = root.to_path_buf();
    let segments: Vec<&str> = rel.split('/').collect();
    for seg in &segments[..segments.len().saturating_sub(1)] {
        dir.push(seg);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => bail!("chemin du fichier invalide"),
            Err(_) => std::fs::create_dir(&dir).with_context(|| format!("impossible de créer {}", dir.display()))?,
        }
    }
    Ok(root.join(rel))
}

fn stat_of(rel: &str, path: &Path) -> Result<DiskStat> {
    let meta = std::fs::symlink_metadata(path)?;
    Ok(DiskStat { rel_path: rel.to_string(), size: meta.len(), mtime_ns: mtime_ns(&meta) })
}

/// Reads the file `rel` of `root` for a pass: at most 2 MiB, its title, body and tags checked as a
/// note's (a refusal is the file's error, in French).
pub(crate) fn read_note(root: &Path, rel: &str) -> ReadFile {
    read_note_bytes(root, rel).0
}

/// [`read_note`], with the bytes read when there were any.
pub(crate) fn read_note_bytes(root: &Path, rel: &str) -> (ReadFile, Option<Vec<u8>>) {
    #[cfg(test)]
    {
        probe::read(root);
    }
    let path = root.join(rel);
    let bytes = match crate::inbound::bytes::read_bounded_file(&path, MAX_RAW_NOTE_BYTES) {
        Ok(b) => b,
        Err(e) if crate::inbound::refusal(&e).is_some() => {
            return (ReadFile { rel_path: rel.to_string(), sha256: String::new(), note: Err("le fichier dépasse 1 Mo".into()) }, None);
        }
        Err(e) => {
            return (ReadFile { rel_path: rel.to_string(), sha256: String::new(), note: Err(format!("chemin illisible : {e}")) }, None);
        }
    };
    let sha256 = sha256_hex(&bytes);
    let mut note = parse_file(&bytes);
    let checked = (|| -> Result<()> {
        if let Some(t) = &note.title {
            note.title = Some(checked_line("titre de la note", t, MAX_TITLE_CHARS)?);
        }
        note.body = checked_block("texte de la note", &note.body, Max::Bytes(MAX_BODY_BYTES))?;
        note.tags = crate::inbound::tags::checked_memo(&note.tags)?;
        Ok(())
    })();
    (ReadFile { rel_path: rel.to_string(), sha256, note: checked.map(|()| note).map_err(|e| e.to_string()) }, Some(bytes))
}

/// The raw bytes of the file `rel` (at most 2 MiB), for a minimal edit.
pub(crate) fn read_raw(root: &Path, rel: &str) -> Result<Vec<u8>> {
    #[cfg(test)]
    {
        probe::read(root);
    }
    crate::inbound::bytes::read_bounded_file(&root.join(confined(rel)?), MAX_RAW_NOTE_BYTES)
}

/// The path of the file `rel` of `root`: a regular file reached through no symbolic link, so nothing
/// outside the linked folder is ever read.
fn plain_file(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    let mut parts = confined(rel)?.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        let meta = std::fs::symlink_metadata(&path)?;
        if !(if parts.peek().is_some() { meta.is_dir() } else { meta.is_file() }) {
            bail!("chemin du fichier invalide");
        }
    }
    Ok(path)
}

/// Reads the file `rel` a note embeds, `max` bytes at most ([`plain_file`]).
pub(crate) fn read_embedded(root: &Path, rel: &str, max: u64) -> Result<Vec<u8>> {
    #[cfg(test)]
    {
        probe::read(root);
    }
    crate::inbound::bytes::read_bounded_file(&plain_file(root, rel)?, max)
}

/// The size and modification time of the file `rel` of `root`; `None`: not there ([`plain_file`]).
pub(crate) fn stat_embedded(root: &Path, rel: &str) -> Option<DiskStat> {
    #[cfg(test)]
    {
        probe::look(root);
    }
    stat_of(rel, &plain_file(root, rel).ok()?).ok()
}

/// What [`write_atomic`] may write over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expect<'a> {
    /// Nothing: a file already at that name (one the walk did not see, made since, a symbolic
    /// link, the same name in another case or Unicode form) is never written over.
    New,
    /// The file Khairan last synced, still with this SHA-256 (else it changed since it was read).
    Sha(&'a str),
}

/// Why [`write_atomic`] wrote nothing, for the caller to choose another name or keep both texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteRefused {
    /// [`Expect::New`] and something is at that name.
    Taken,
    /// [`Expect::Sha`] and the file is not what was synced any more.
    Changed,
}

impl std::fmt::Display for WriteRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            WriteRefused::Taken => "un fichier porte déjà ce nom",
            WriteRefused::Changed => "le fichier a changé sur le disque pendant la synchronisation",
        })
    }
}

impl std::error::Error for WriteRefused {}

/// Why nothing is written for a note that became confidential.
const CONFIDENTIAL: &str = "note confidentielle : fichier non écrit";

/// The refusal of a [`write_atomic`], if that is why it failed.
pub(crate) fn refused(e: &anyhow::Error) -> Option<WriteRefused> {
    e.downcast_ref::<WriteRefused>().copied()
}

/// Puts the written temporary file `tmp` at `path` when nothing is there: a hard link, which the
/// system refuses when the name is taken (in any case or Unicode form the folder's file system
/// treats as the same), then the temporary name removed. A file system without hard links falls
/// back to a check then a rename.
fn put_new(tmp: &Path, path: &Path, still_public: impl Fn() -> bool) -> Result<()> {
    match std::fs::hard_link(tmp, path) {
        Ok(()) => {
            // A failure leaves a second name of the same file, removed at the next pass.
            let _ = std::fs::remove_file(tmp);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(WriteRefused::Taken.into()),
        Err(_) => put_over(tmp, path, still_public, || std::fs::symlink_metadata(path).is_err(), WriteRefused::Taken),
    }
}

/// Renames the written temporary file `tmp` to `path`, while `as_expected()` (else `refusal`) and
/// `still_public()`: both asked right before, and again before each try when another program holds
/// one of the two files on Windows, which may be the user's editor saving the note.
fn put_over(tmp: &Path, path: &Path, still_public: impl Fn() -> bool, as_expected: impl Fn() -> bool, refusal: WriteRefused) -> Result<()> {
    let put = crate::paths::rename_if(tmp, path, || still_public() && as_expected());
    if put.with_context(|| format!("impossible d'écrire {}", path.display()))? {
        return Ok(());
    }
    if !still_public() {
        bail!(CONFIDENTIAL);
    }
    Err(refusal.into())
}

/// Writes `text` to the file `rel` of `root` atomically: a hidden temporary file next to it, then
/// put in its place. `still_public()` is asked before anything is written and again just before
/// the file is put in place (a note that became confidential meanwhile writes nothing). `expect`
/// says what may be there: nothing ([`Expect::New`]), or the file last synced, checked by its
/// SHA-256 right before ([`Expect::Sha`]; a file gone since counts as nothing). A file written
/// over is flushed to the disk first, so that a crash never leaves it empty. Returns the written
/// file's stat.
///
/// # Errors
///
/// A path outside the folder, a parent that is a symbolic link, an I/O error, a note that became
/// confidential, and [`WriteRefused`].
pub(crate) fn write_atomic(root: &Path, rel: &str, text: &str, expect: Expect<'_>, still_public: impl Fn() -> bool) -> Result<DiskStat> {
    let (staged, file) = stage_file(root, rel, text.as_bytes(), &still_public)?;
    if matches!(expect, Expect::Sha(_))
        && std::fs::symlink_metadata(&staged.path).is_ok()
        && let Err(e) = file.sync_all()
    {
        let _ = std::fs::remove_file(&staged.tmp);
        return Err(e).with_context(|| format!("impossible d'écrire {}", staged.tmp.display()));
    }
    drop(file);
    put_staged(&staged, expect, false, still_public)
}

/// Writes the new file `rel` of `root` (the copy of an attachment), never over one already there
/// ([`WriteRefused::Taken`]). Handed to the drive first: cut short by a crash, it would be read back
/// as a new content of the attachment. The drive's own cache is not flushed on macOS (10 ms and more
/// for each file): the attachment itself is safe in Khairan's data folder.
///
/// # Errors
///
/// [`write_atomic`]'s.
pub(crate) fn write_copy(root: &Path, rel: &str, bytes: &[u8], still_public: impl Fn() -> bool) -> Result<DiskStat> {
    let (staged, file) = stage_file(root, rel, bytes, &still_public)?;
    #[cfg(target_vendor = "apple")]
    let handed = fsync_to_device(&file);
    #[cfg(not(target_vendor = "apple"))]
    let handed = file.sync_all();
    if let Err(e) = handed {
        let _ = std::fs::remove_file(&staged.tmp);
        return Err(e).with_context(|| format!("impossible d'écrire {}", staged.tmp.display()));
    }
    drop(file);
    put_staged(&staged, Expect::New, false, still_public)
}

/// A file's new text written to its temporary name, not put in place yet: [`stage`], then
/// [`flush_staged`] for a batch of them, then [`commit_staged`] each.
#[derive(Debug)]
pub(crate) struct Staged {
    rel: String,
    path: PathBuf,
    tmp: PathBuf,
}

/// Writes `text` to the hidden temporary file of `rel` (asking `still_public()` first), nothing
/// flushed. Returns it with its handle, still open for writing (Windows flushes only such a one).
fn stage_file(root: &Path, rel: &str, bytes: &[u8], still_public: &impl Fn() -> bool) -> Result<(Staged, std::fs::File)> {
    if !still_public() {
        bail!(CONFIDENTIAL);
    }
    let path = confined_parent(root, rel)?;
    let name = path.file_name().and_then(|n| n.to_str()).context("chemin du fichier invalide")?;
    let tmp = path.with_file_name(format!(".{name}{TMP_SUFFIX}"));
    let written = (|| -> std::io::Result<std::fs::File> {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        Ok(f)
    })();
    match written {
        Ok(f) => Ok((Staged { rel: rel.to_string(), path, tmp }, f)),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e).with_context(|| format!("impossible d'écrire {}", tmp.display()))
        }
    }
}

/// First half of a batch of atomic replacements (the ids written back into the files of a folder
/// being linked): `text` written to the temporary file of `rel`, which [`commit_staged`] puts in
/// place once [`flush_staged`] made the whole batch durable. `still_public()` is asked first.
///
/// # Errors
///
/// [`write_atomic`]'s, but [`WriteRefused`].
pub(crate) fn stage(root: &Path, rel: &str, text: &str, still_public: impl Fn() -> bool) -> Result<Staged> {
    let (staged, file) = stage_file(root, rel, text.as_bytes(), &still_public)?;
    #[cfg(target_vendor = "apple")]
    {
        // To the drive here, then its cache flushed once for the batch (`flush_staged`).
        if let Err(e) = fsync_to_device(&file) {
            let _ = std::fs::remove_file(&staged.tmp);
            return Err(e).with_context(|| format!("impossible d'écrire {}", staged.tmp.display()));
        }
    }
    drop(file);
    Ok(staged)
}

/// Makes the staged files' bytes durable before any of them replaces a file, so that a power cut
/// never leaves a file empty, for the cost of one flush per batch instead of one per file:
/// - macOS: each was pushed to the drive when staged (`fsync`), and the drive's cache is flushed
///   once here (`F_FULLFSYNC`, which is std's `sync_all` there and costs about 5 ms each time);
/// - Linux: one `syncfs` of the folder's file system;
/// - elsewhere: each file's `sync_all`.
///
/// # Errors
///
/// An I/O error: then none of them is to be put in place (the caller removes them with
/// [`discard_staged`]).
pub(crate) fn flush_staged<'a>(staged: impl IntoIterator<Item = &'a Staged>) -> std::io::Result<()> {
    let open = |s: &Staged| std::fs::OpenOptions::new().write(true).open(&s.tmp);
    let staged: Vec<&Staged> = staged.into_iter().collect();
    let Some(last) = staged.last() else { return Ok(()) };
    #[cfg(target_vendor = "apple")]
    {
        open(last)?.sync_all()
    }
    #[cfg(target_os = "linux")]
    {
        syncfs(&open(last)?)
    }
    #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
    {
        let _ = last;
        staged.iter().copied().try_for_each(|s| open(s)?.sync_all())
    }
}

/// Removes staged files that are not to be put in place.
pub(crate) fn discard_staged<'a>(staged: impl IntoIterator<Item = &'a Staged>) {
    for s in staged {
        let _ = std::fs::remove_file(&s.tmp);
    }
}

/// Second half of [`stage`], after [`flush_staged`]: puts the staged file in place of `rel` if
/// `still_public()` and if that file is still there with SHA-256 `sha` (a file changed or gone
/// since is refused, never created again). Returns the written file's stat.
///
/// # Errors
///
/// [`write_atomic`]'s; [`WriteRefused::Changed`] for a file changed or gone.
pub(crate) fn commit_staged(staged: &Staged, sha: &str, still_public: impl Fn() -> bool) -> Result<DiskStat> {
    put_staged(staged, Expect::Sha(sha), true, still_public)
}

/// Puts a staged file in place, as `expect` allows; `present`: with [`Expect::Sha`], a file gone
/// since is refused instead of written again. The temporary file is removed on any refusal.
fn put_staged(staged: &Staged, expect: Expect<'_>, present: bool, still_public: impl Fn() -> bool) -> Result<DiskStat> {
    let Staged { rel, path, tmp } = staged;
    let put = (|| -> Result<()> {
        if !still_public() {
            bail!(CONFIDENTIAL);
        }
        match expect {
            Expect::Sha(sha) => match std::fs::symlink_metadata(path) {
                Err(_) if present => Err(WriteRefused::Changed.into()),
                Err(_) => put_new(tmp, path, &still_public),
                Ok(m) if !m.is_file() => Err(WriteRefused::Taken.into()),
                Ok(_) => {
                    let unchanged =
                        || crate::inbound::bytes::read_bounded_file(path, MAX_RAW_NOTE_BYTES).is_ok_and(|b| sha256_hex(&b) == sha);
                    put_over(tmp, path, &still_public, unchanged, WriteRefused::Changed)
                }
            },
            Expect::New => put_new(tmp, path, &still_public),
        }
    })();
    if let Err(e) = put {
        let _ = std::fs::remove_file(tmp);
        return Err(e);
    }
    stat_of(rel, path)
}

/// `fsync` itself: the file's bytes handed to the drive, its cache not flushed (std's `sync_all`
/// is `F_FULLFSYNC` on macOS, which also flushes the drive's whole cache, about 5 ms each).
#[cfg(target_vendor = "apple")]
#[expect(unsafe_code, reason = "std has no plain fsync on macOS: its sync_all and sync_data are F_FULLFSYNC")]
pub(crate) fn fsync_to_device(f: &std::fs::File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    loop {
        // SAFETY: fsync takes a file descriptor and no pointer; `f` keeps it open for the call.
        if unsafe { libc::fsync(f.as_raw_fd()) } == 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if e.kind() != std::io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

/// `syncfs`: every file of the file system holding `f` written to the disk, at once.
#[cfg(target_os = "linux")]
#[expect(unsafe_code, reason = "std has no syncfs")]
fn syncfs(f: &std::fs::File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: syncfs takes a file descriptor and no pointer; `f` keeps it open for the call.
    if unsafe { libc::syncfs(f.as_raw_fd()) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// Removes the temporary files `leftovers` (relative to `root`) that a write interrupted by a
/// crash left: only Khairan's own (`.<name>.khairan-tmp`), never followed through a link.
pub(crate) fn remove_leftovers(root: &Path, leftovers: &[String]) {
    for rel in leftovers {
        let name = rel.rsplit_once('/').map_or(rel.as_str(), |(_, n)| n);
        if !(name.starts_with('.') && name.ends_with(TMP_SUFFIX)) || rel.split('/').any(|seg| seg == ".." || seg.is_empty()) {
            continue;
        }
        let path = root.join(rel);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Whether `a` and `b` name the same file (a name in another case on a file system that ignores
/// case): the same device and inode on Unix, the same canonical path elsewhere.
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b)) {
            (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
    }
}

/// Renames the file `from` of `root` to `to` (parent folders created). Refused when another file
/// is at `to`; a change of case only (the same file on macOS and Windows) is a rename.
pub(crate) fn move_file(root: &Path, from: &str, to: &str) -> Result<DiskStat> {
    let src = root.join(confined(from)?);
    let dest = confined_parent(root, to)?;
    let free = || std::fs::symlink_metadata(&dest).is_err() || same_file(&src, &dest);
    if !crate::paths::rename_if(&src, &dest, free).with_context(|| format!("impossible de renommer {}", src.display()))? {
        bail!("un fichier porte déjà ce nom");
    }
    stat_of(to, &dest)
}

/// The vault's trash for a file of `root`: `.trash/` of the nearest of `root` and its parents that
/// holds `.obsidian` (an Obsidian vault), else `root`'s own `.trash/`; only when it exists.
fn trash_dir(root: &Path) -> Option<PathBuf> {
    let vault = root.ancestors().find(|a| a.join(".obsidian").is_dir()).unwrap_or(root);
    let trash = vault.join(".trash");
    std::fs::symlink_metadata(&trash).ok().filter(std::fs::Metadata::is_dir).map(|_| trash)
}

/// Removes the file `rel` of `root`: with `to_trash`, into the vault's `.trash/` when there is
/// one (as Obsidian does; its name made distinct there), otherwise deleted. A file already gone is
/// no error.
pub(crate) fn remove_file(root: &Path, rel: &str, to_trash: bool) -> Result<()> {
    let path = root.join(confined(rel)?);
    if std::fs::symlink_metadata(&path).is_err() {
        return Ok(());
    }
    if to_trash && let Some(trash) = trash_dir(root) {
        let name = path.file_name().and_then(|n| n.to_str()).context("chemin du fichier invalide")?.to_string();
        let mut taken: HashSet<String> = std::fs::read_dir(&trash)
            .map(|it| it.filter_map(|e| e.ok()?.file_name().to_str().map(str::to_lowercase)).collect())
            .unwrap_or_default();
        let dest = trash.join(crate::inbound::file_name::distinct(&name, &mut taken));
        if crate::paths::rename(&path, &dest).is_ok() {
            return Ok(());
        }
    }
    std::fs::remove_file(&path).with_context(|| format!("impossible de supprimer {}", path.display()))
}

/// Whether `dir` or one of its parents is a git repository (holds `.git`, a folder or a file).
pub(crate) fn in_git(dir: &Path) -> bool {
    dir.ancestors().any(|a| std::fs::symlink_metadata(a.join(".git")).is_ok())
}

/// The folder a user gave to link, by its real path ([`crate::paths::real_path`]): refused when it is not absolute,
/// is missing or not a folder, and when it is Khairan's data folder, inside it or holds it.
pub(crate) fn canonical_dir(raw: &str) -> Result<PathBuf> {
    let raw = raw.trim();
    let given = Path::new(raw);
    if raw.is_empty() || !given.is_absolute() {
        bail!("le chemin du dossier doit être absolu");
    }
    let dir = crate::paths::real_path(given).with_context(|| format!("dossier introuvable : {raw}"))?;
    if !dir.is_dir() {
        bail!("ce chemin n'est pas un dossier : {raw}");
    }
    let home = crate::paths::home();
    let home = crate::paths::real_path(&home).unwrap_or(home);
    if dir.starts_with(&home) || home.starts_with(&dir) {
        bail!("le dossier de données de Khairan ne peut pas être synchronisé");
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// An antivirus looks at the text just written, then a backup at the file it takes the place of.
    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_follows_its_note_once_it_lets_go() {
        let d = tmp();
        put(d.path(), "Budget.md", "1 200");
        for text in ["1 500", "1 700"] {
            let was = sha256_hex(&read_raw(d.path(), "Budget.md").unwrap());
            let staged = stage(d.path(), "Budget.md", text, || true).unwrap();
            let held = if text == "1 500" { &staged.tmp } else { &staged.path };
            let holder = crate::paths::hold(held, std::time::Duration::from_millis(400));
            commit_staged(&staged, &was, || true).unwrap();
            holder.join().unwrap();
            assert_eq!(read_raw(d.path(), "Budget.md").unwrap(), text.as_bytes());
            assert!(!staged.tmp.exists());
        }
    }

    /// What holds the file may be the user's editor, saving it.
    #[cfg(windows)]
    #[test]
    fn what_a_program_writes_in_the_file_it_holds_is_not_written_over() {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        let d = tmp();
        put(d.path(), "Budget.md", "1 200");
        let staged = stage(d.path(), "Budget.md", "1 500", || true).unwrap();
        let mut editor = std::fs::OpenOptions::new().write(true).share_mode(1 | 2).open(&staged.path).unwrap();
        let editor = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            editor.write_all(b"1 900").unwrap();
        });
        let e = commit_staged(&staged, &sha256_hex(b"1 200"), || true).unwrap_err();
        editor.join().unwrap();
        assert_eq!(refused(&e), Some(WriteRefused::Changed), "{e:#}");
        assert_eq!(read_raw(d.path(), "Budget.md").unwrap(), b"1 900");
        assert!(!staged.tmp.exists());
    }

    /// Asked once, before the first try, the text would be written after all.
    #[cfg(windows)]
    #[test]
    fn a_note_that_becomes_confidential_while_its_file_is_held_is_not_written() {
        let d = tmp();
        put(d.path(), "Budget.md", "1 200");
        let staged = stage(d.path(), "Budget.md", "1 500", || true).unwrap();
        let holder = crate::paths::hold(&staged.path, std::time::Duration::from_millis(400));
        let start = std::time::Instant::now();
        let public = || start.elapsed() < std::time::Duration::from_millis(100);
        let e = commit_staged(&staged, &sha256_hex(b"1 200"), public).unwrap_err();
        holder.join().unwrap();
        assert_eq!((refused(&e), e.to_string().as_str()), (None, CONFIDENTIAL));
        assert_eq!(read_raw(d.path(), "Budget.md").unwrap(), b"1 200");
        assert!(!staged.tmp.exists());
    }

    fn paths(v: &DiskView) -> Vec<&str> {
        v.stats.iter().map(|s| s.rel_path.as_str()).collect()
    }

    #[test]
    fn walk_skips_hidden_non_markdown_and_symlinks() {
        let d = tmp();
        let r = d.path();
        put(r, "Budget.md", "a");
        put(r, "Notes/Recette.markdown", "b");
        put(r, "Notes/plan.png", "c");
        put(r, "README.txt", "d");
        put(r, ".obsidian/app.md", "e");
        put(r, ".trash/vieux.md", "f");
        put(r, "Notes/.cachée.md", "g");
        let outside = tmp();
        put(outside.path(), "dehors.md", "h");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), r.join("Lien")).unwrap();
            std::os::unix::fs::symlink(outside.path().join("dehors.md"), r.join("lien.md")).unwrap();
        }
        let v = walk(r);
        assert!(v.complete && !v.root_missing);
        assert_eq!(paths(&v), vec!["Budget.md", "Notes/Recette.markdown"]);
        assert_eq!(v.stats[0].size, 1);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_subfolder_is_an_incomplete_walk() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp();
        put(d.path(), "Budget.md", "a");
        put(d.path(), "Fermé/x.md", "b");
        let closed = d.path().join("Fermé");
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
        let v = walk(d.path());
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Running as root reads it anyway: nothing to check then.
        if std::fs::read_dir(&closed).is_ok() && v.complete {
            return;
        }
        assert!(!v.complete);
        assert!(!v.root_missing);
        assert_eq!(paths(&v), vec!["Budget.md"]);
    }

    #[test]
    fn a_missing_root_is_reported_missing() {
        let d = tmp();
        let v = walk(&d.path().join("absent"));
        assert!(v.root_missing);
        put(d.path(), "fichier.md", "x");
        assert!(walk(&d.path().join("fichier.md")).root_missing);
    }

    #[test]
    fn write_atomic_leaves_no_temp_file() {
        let d = tmp();
        let st = write_atomic(d.path(), "Lectures/Dune.md", "---\nkhairan_id: x\n---\nTexte", Expect::New, || true).unwrap();
        assert_eq!(st.rel_path, "Lectures/Dune.md");
        assert_eq!(std::fs::read_to_string(d.path().join("Lectures/Dune.md")).unwrap(), "---\nkhairan_id: x\n---\nTexte");
        let names: Vec<String> =
            std::fs::read_dir(d.path().join("Lectures")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["Dune.md"]);
        assert!(write_atomic(d.path(), "../dehors.md", "x", Expect::New, || true).is_err());
        assert!(write_atomic(d.path(), "/tmp/x.md", "x", Expect::New, || true).is_err());
        assert!(write_atomic(d.path(), ".obsidian/x.md", "x", Expect::New, || true).is_err());
    }

    #[test]
    fn write_atomic_does_not_rename_once_the_note_is_secret() {
        let d = tmp();
        put(d.path(), "Budget.md", "ancien");
        let err = write_atomic(d.path(), "Budget.md", "nouveau", Expect::Sha(&sha256_hex(b"ancien")), || false).unwrap_err();
        assert_eq!(err.to_string(), "note confidentielle : fichier non écrit");
        assert_eq!(std::fs::read_to_string(d.path().join("Budget.md")).unwrap(), "ancien");
        let names: Vec<String> =
            std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["Budget.md"]);
        assert!(write_atomic(d.path(), "Neuf.md", "x", Expect::New, || false).is_err());
        assert!(!d.path().join("Neuf.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn writes_never_go_through_a_symlinked_folder() {
        let d = tmp();
        let outside = tmp();
        std::os::unix::fs::symlink(outside.path(), d.path().join("Lien")).unwrap();
        assert!(write_atomic(d.path(), "Lien/x.md", "x", Expect::New, || true).is_err());
        assert!(std::fs::read_dir(outside.path()).unwrap().next().is_none());
    }

    #[test]
    fn a_new_file_never_replaces_one_already_there() {
        let d = tmp();
        put(d.path(), "Budget.md", "le texte de quelqu'un");
        let err = write_atomic(d.path(), "Budget.md", "nouveau", Expect::New, || true).unwrap_err();
        assert_eq!(refused(&err), Some(WriteRefused::Taken));
        assert_eq!(std::fs::read_to_string(d.path().join("Budget.md")).unwrap(), "le texte de quelqu'un");
        // The same name in another case, on a file system that ignores case, is the same file.
        if d.path().join("budget.md").exists() {
            let err = write_atomic(d.path(), "budget.md", "nouveau", Expect::New, || true).unwrap_err();
            assert_eq!(refused(&err), Some(WriteRefused::Taken));
        }
        let names: Vec<String> =
            std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["Budget.md"], "no temporary file left");
    }

    #[test]
    fn a_synced_file_changed_since_it_was_read_is_not_written_over() {
        let d = tmp();
        put(d.path(), "Budget.md", "synchronisé");
        let synced = sha256_hex("synchronisé".as_bytes());
        put(d.path(), "Budget.md", "modifié à l'instant");
        let err = write_atomic(d.path(), "Budget.md", "Khairan", Expect::Sha(&synced), || true).unwrap_err();
        assert_eq!(refused(&err), Some(WriteRefused::Changed));
        assert_eq!(std::fs::read_to_string(d.path().join("Budget.md")).unwrap(), "modifié à l'instant");
        // Still what was synced: written over.
        let now = sha256_hex("modifié à l'instant".as_bytes());
        write_atomic(d.path(), "Budget.md", "Khairan", Expect::Sha(&now), || true).unwrap();
        assert_eq!(std::fs::read_to_string(d.path().join("Budget.md")).unwrap(), "Khairan");
    }

    #[test]
    fn a_confidential_note_never_reaches_a_temporary_file() {
        let d = tmp();
        let tmp_file = d.path().join(format!(".Secret.md{TMP_SUFFIX}"));
        let asked = std::cell::Cell::new(0);
        let err = write_atomic(d.path(), "Secret.md", "confidentiel", Expect::New, || {
            asked.set(asked.get() + 1);
            assert!(!tmp_file.exists(), "asked before anything is written");
            false
        })
        .unwrap_err();
        assert_eq!(err.to_string(), "note confidentielle : fichier non écrit");
        assert_eq!(asked.get(), 1);
        assert!(std::fs::read_dir(d.path()).unwrap().next().is_none());
    }

    #[test]
    fn leftover_temporary_files_are_found_and_removed() {
        let d = tmp();
        put(d.path(), "Budget.md", "x");
        put(d.path(), &format!("Lectures/.Dune.md{TMP_SUFFIX}"), "moitié");
        put(d.path(), ".obsidian/workspace.json", "{}");
        let v = walk(d.path());
        assert_eq!(v.leftovers, vec![format!("Lectures/.Dune.md{TMP_SUFFIX}")]);
        remove_leftovers(d.path(), &v.leftovers);
        remove_leftovers(d.path(), &["../.x.khairan-tmp".to_string(), "Budget.md".to_string()]);
        assert!(!d.path().join(format!("Lectures/.Dune.md{TMP_SUFFIX}")).exists());
        assert!(d.path().join("Budget.md").exists() && d.path().join(".obsidian/workspace.json").exists());
    }

    #[test]
    fn a_case_only_rename_is_a_rename() {
        let d = tmp();
        put(d.path(), "Budget.md", "b");
        let st = move_file(d.path(), "Budget.md", "budget.md").unwrap();
        assert_eq!(st.rel_path, "budget.md");
        let names: Vec<String> =
            std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["budget.md"]);
    }

    #[test]
    fn move_file_refuses_an_existing_name() {
        let d = tmp();
        put(d.path(), "A.md", "a");
        put(d.path(), "B.md", "b");
        assert!(move_file(d.path(), "A.md", "B.md").is_err());
        let st = move_file(d.path(), "A.md", "Dossier/C.md").unwrap();
        assert_eq!(st.rel_path, "Dossier/C.md");
        assert!(!d.path().join("A.md").exists());
    }

    #[test]
    fn remove_to_trash_uses_the_vaults_trash() {
        let d = tmp();
        let vault = d.path().join("Vault");
        std::fs::create_dir_all(vault.join(".obsidian")).unwrap();
        std::fs::create_dir_all(vault.join(".trash")).unwrap();
        put(&vault, ".trash/Budget.md", "plus ancien");
        let link = vault.join("Projets");
        put(&link, "Budget.md", "à jeter");
        remove_file(&link, "Budget.md", true).unwrap();
        assert!(!link.join("Budget.md").exists());
        assert_eq!(std::fs::read_to_string(vault.join(".trash/Budget (2).md")).unwrap(), "à jeter");
        assert_eq!(std::fs::read_to_string(vault.join(".trash/Budget.md")).unwrap(), "plus ancien");
        // Already gone: no error.
        remove_file(&link, "Budget.md", true).unwrap();
    }

    #[test]
    fn remove_without_a_trash_deletes() {
        let d = tmp();
        put(d.path(), "Budget.md", "x");
        remove_file(d.path(), "Budget.md", true).unwrap();
        assert!(!d.path().join("Budget.md").exists());
        // A confidential note's file never goes to the trash.
        std::fs::create_dir_all(d.path().join(".trash")).unwrap();
        put(d.path(), "Secret.md", "x");
        remove_file(d.path(), "Secret.md", false).unwrap();
        assert!(std::fs::read_dir(d.path().join(".trash")).unwrap().next().is_none());
    }

    #[test]
    fn in_git_finds_a_parent_repository() {
        let d = tmp();
        let sub = d.path().join("Coffre/Projets");
        std::fs::create_dir_all(&sub).unwrap();
        assert!(!in_git(&sub));
        std::fs::create_dir_all(d.path().join("Coffre/.git")).unwrap();
        assert!(in_git(&sub));
    }

    #[test]
    fn the_data_folder_cannot_be_linked() {
        let home = crate::paths::home();
        std::fs::create_dir_all(home.join("sub")).unwrap();
        let msg = "le dossier de données de Khairan ne peut pas être synchronisé";
        assert_eq!(canonical_dir(&home.to_string_lossy()).unwrap_err().to_string(), msg);
        assert_eq!(canonical_dir(&home.join("sub").to_string_lossy()).unwrap_err().to_string(), msg);
        if let Some(parent) = home.parent() {
            assert_eq!(canonical_dir(&parent.to_string_lossy()).unwrap_err().to_string(), msg);
        }
        let d = tmp();
        let linked = canonical_dir(&d.path().to_string_lossy()).unwrap();
        assert!(!linked.to_string_lossy().contains('?'), "shown as it is written: {}", linked.display());
        assert!(canonical_dir("relatif/dossier").is_err());
        assert!(canonical_dir(&d.path().join("absent").to_string_lossy()).is_err());
    }

    #[test]
    fn a_staged_batch_replaces_its_files_once_flushed() {
        let d = tmp();
        let names = ["Budget.md", "Carnet/Recette.md", "Carnet/Idées.md"];
        for n in names {
            put(d.path(), n, &format!("texte de {n}"));
        }
        let staged: Vec<Staged> = names.iter().map(|n| stage(d.path(), n, &format!("id + texte de {n}"), || true).unwrap()).collect();
        // Staged only: every file still has its text, its new one waits under a hidden name.
        for n in names {
            assert_eq!(std::fs::read_to_string(d.path().join(n)).unwrap(), format!("texte de {n}"));
        }
        assert_eq!(walk(d.path()).leftovers.len(), 3);
        flush_staged(&staged).unwrap();
        for (n, s) in names.iter().zip(&staged) {
            let was = sha256_hex(format!("texte de {n}").as_bytes());
            let stat = commit_staged(s, &was, || true).unwrap();
            assert_eq!(std::fs::read_to_string(d.path().join(n)).unwrap(), format!("id + texte de {n}"));
            assert_eq!(stat.size, format!("id + texte de {n}").len() as u64);
        }
        assert!(walk(d.path()).leftovers.is_empty());
    }

    #[test]
    fn a_staged_file_changed_gone_or_made_confidential_since_is_not_put_in_place() {
        let d = tmp();
        for n in ["Modifié.md", "Supprimé.md", "Secret.md"] {
            put(d.path(), n, "synchronisé");
        }
        let synced = sha256_hex("synchronisé".as_bytes());
        let staged: Vec<Staged> =
            ["Modifié.md", "Supprimé.md", "Secret.md"].iter().map(|n| stage(d.path(), n, "Khairan", || true).unwrap()).collect();
        put(d.path(), "Modifié.md", "modifié dans l'éditeur");
        std::fs::remove_file(d.path().join("Supprimé.md")).unwrap();
        flush_staged(&staged).unwrap();
        let err = commit_staged(&staged[0], &synced, || true).unwrap_err();
        assert_eq!(refused(&err), Some(WriteRefused::Changed));
        assert_eq!(std::fs::read_to_string(d.path().join("Modifié.md")).unwrap(), "modifié dans l'éditeur");
        // A file deleted meanwhile is never written again.
        let err = commit_staged(&staged[1], &synced, || true).unwrap_err();
        assert_eq!(refused(&err), Some(WriteRefused::Changed));
        assert!(!d.path().join("Supprimé.md").exists());
        let err = commit_staged(&staged[2], &synced, || false).unwrap_err();
        assert_eq!(err.to_string(), "note confidentielle : fichier non écrit");
        assert_eq!(std::fs::read_to_string(d.path().join("Secret.md")).unwrap(), "synchronisé");
        assert!(walk(d.path()).leftovers.is_empty(), "every temporary file removed");
    }

    #[test]
    fn a_confidential_note_is_never_staged_and_a_discarded_batch_leaves_nothing() {
        let d = tmp();
        put(d.path(), "Secret.md", "synchronisé");
        let err = stage(d.path(), "Secret.md", "confidentiel", || false).unwrap_err();
        assert_eq!(err.to_string(), "note confidentielle : fichier non écrit");
        assert!(walk(d.path()).leftovers.is_empty());
        let staged = stage(d.path(), "Secret.md", "Khairan", || true).unwrap();
        discard_staged([&staged]);
        assert!(walk(d.path()).leftovers.is_empty());
        assert_eq!(std::fs::read_to_string(d.path().join("Secret.md")).unwrap(), "synchronisé");
        flush_staged(std::iter::empty()).unwrap();
    }
}
