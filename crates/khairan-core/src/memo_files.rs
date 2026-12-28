//! Files attached to notes outside meetings (#1095). The maintainer's decision on the issue: the
//! files live in the data folder, not in the database.
//!
//! - **Storage.** Each file is `files/<sha256>` next to `khairan.db` (folder 0700, files 0600 on Unix;
//!   on Windows the data folder's owner-only access list), named by the SHA-256 of its content: the
//!   same content attached twice is stored once. A file is written to a temporary name, then
//!   renamed in the transaction that writes its row ([`crate::db::Db`]'s `insert_memo_file`).
//! - **Deletion.** Deleting an attachment, or its note, removes the file at once when no attachment
//!   names it any more (checked in a transaction, after the deletion). The cleanup of each
//!   maintenance pass, the first one 20 seconds after the start, removes a file no row names and a
//!   temporary file left by a crash. « Tout supprimer » removes `files/`.
//! - **Reading.** The database connection is never held while a file is read or written: the row
//!   is read, then the file. Text is extracted as for a meeting's documents
//!   (`crate::context::extract`: same formats, same 60,000-character cap) before the row is
//!   written, and kept in `memo_files.text` with its own search index.
//! - **Serving.** Only PNG, JPEG, GIF and WebP, recognised from their content, are served inline
//!   with their type (`INLINE_TYPES`); any other file as `application/octet-stream` with
//!   `Content-Disposition: attachment`, and every answer with `X-Content-Type-Options: nosniff`
//!   and `Content-Security-Policy: sandbox; default-src 'none'` ([`ServedFile::headers`]).
//! - **Opening.** A temporary copy in a private folder of the cache, under a cleaned name, opened
//!   by the app in the system's default app, only for documents and media
//!   (`crate::inbound::file_name::openable`); the copies are removed when Khairan quits.
//! - **Never** in the database backups (only the rows are), never sent to an agent, never read by
//!   `steno mcp` (which lists a public note's attachments by name and size only).

use crate::core::Core;
use crate::db::memo_files::NewMemoFile;
use crate::device_sync::exchange::LeftOut;
use crate::events::MemoChangeKind;
use crate::inbound::file_name;
use crate::inbound::photo_place::without_place;
use crate::model::{AwaitedFile, MemoFile, MemoFilesUsage};
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

/// Largest attached file, as for a meeting's documents (20 MB).
pub const MAX_BYTES: usize = crate::context::MAX_FILE_BYTES;

/// The media types shown inline in a note, each recognised from the file's first bytes (never from
/// its name): anything else is served as a download.
pub(crate) const INLINE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// Start of the name of a file being written to `files/`.
const TEMP_PREFIX: &str = "tmp-";

/// Age past which the cleanup removes a temporary file (another process may be writing a recent
/// one) and an opened copy (an app may still be reading it).
const STALE: Duration = Duration::from_secs(3600);

/// Counter that makes each temporary name of this process its own.
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Whether `name` is the name of a stored file: 64 lowercase hexadecimal digits.
fn stored_name(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Path of the stored file whose content has the SHA-256 `sha` (`None` for anything else).
fn stored_path(sha: &str) -> Option<PathBuf> {
    stored_name(sha).then(|| crate::paths::files_dir().join(sha))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The image type of `bytes` read from their first bytes, among `INLINE_TYPES`.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// The media type Khairan records for a file: an inline image type only when its content is one,
/// else a type from its extension (shown in lists, never trusted to serve it), else
/// `application/octet-stream`.
fn media_type(name: &str, bytes: &[u8]) -> &'static str {
    if let Some(image) = image_type(bytes) {
        return image;
    }
    match file_name::extension(name).as_str() {
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "json" => "application/json",
        "html" | "htm" => "text/html",
        "svg" => "image/svg+xml",
        "rtf" => "application/rtf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// The text of a file, as a meeting's documents have it, when its format is one Khairan reads; empty
/// for any other file and for one it cannot read (an image, a scanned PDF).
fn extracted_text(name: &str, bytes: &[u8]) -> (String, bool) {
    if crate::context::kind_of(name).is_err() {
        return (String::new(), false);
    }
    match crate::context::extract(name, bytes) {
        Ok((_, text, truncated)) => (text, truncated),
        Err(e) => {
            tracing::info!("attachment text not extracted: {e:#}");
            (String::new(), false)
        }
    }
}

/// Whether the attachment `name`, whose content has the SHA-256 `sha`, is a sound or a video: it never
/// leaves the computer. By its name alone when its content is not here.
pub(crate) fn is_recording(name: &str, sha: &str) -> bool {
    let mut start = Vec::new();
    if let Some(file) = stored_path(sha).and_then(|path| File::open(path).ok()) {
        let _ = file.take(crate::inbound::recording::START_BYTES as u64).read_to_end(&mut start);
    }
    crate::inbound::recording::is_recording(name, &start)
}

/// Whether the content whose SHA-256 is `sha` is stored here.
pub(crate) fn is_stored(sha: &str) -> bool {
    stored_path(sha).is_some_and(|path| path.is_file())
}

/// The content `sha` for another device of the user (D-023): `None` when it is not here or was damaged,
/// when only confidential notes hold it, and when it is a sound or a video.
pub(crate) fn for_device(db: &crate::Db, sha: &str) -> Result<Option<Vec<u8>>> {
    let Some(path) = stored_path(sha) else { return Ok(None) };
    let content = match File::open(path) {
        Ok(file) => crate::inbound::bytes::read_bounded(file, MAX_BYTES as u64)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if sha256_hex(&content) != sha {
        tracing::warn!("sync: the attachment {sha} is damaged here, another device may have it whole");
        return Ok(None);
    }
    // Asked last: what was made confidential while it was read stays here.
    let names = db.sync_public_names(sha)?;
    let sent = names.iter().any(|name| !crate::inbound::recording::is_recording(name, &content));
    Ok(sent.then_some(content))
}

/// Stores `bytes`, received from another device of the user as the content `sha`, for the attachments
/// that wait for it. `done` gets what that did, once it is committed.
///
/// # Errors
///
/// [`LeftOut`] when it is not that content, when it is over [`MAX_BYTES`], for a sound or a video, and
/// when a note that waited for it could not be written.
pub(crate) fn from_device(
    db: &crate::Db,
    sha: &str,
    bytes: &[u8],
    lang: &str,
    done: &mut dyn FnMut(crate::db::device_sync::Applied),
) -> Result<()> {
    if sha256_hex(bytes) != sha || bytes.len() > MAX_BYTES || crate::inbound::recording::is_recording("", bytes) {
        tracing::warn!("sync: what was received as the attachment {sha} is not one it can be");
        return Err(LeftOut(1).into());
    }
    let dir = crate::paths::files_dir();
    let temp = write_temp(&dir, sha, bytes)?;
    let placed = || place(&temp, &dir.join(sha), bytes.len() as u64);
    let added = db.sync_add_content(sha, lang, done, |name| extracted_text(name, bytes), placed);
    if added.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    added
}

/// Writes `bytes` to a new temporary file of `dir`, owner-only, flushed to the disk.
fn write_temp(dir: &Path, sha: &str, bytes: &[u8]) -> Result<PathBuf> {
    crate::paths::create_private_dir(dir)?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("{TEMP_PREFIX}{sha}-{}-{seq}", std::process::id()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let written = opts.open(&path).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&path);
        return Err(e).context("impossible d'enregistrer la pièce jointe");
    }
    Ok(path)
}

/// Puts the temporary file `temp` in place as the stored file `stored` of `size` bytes: renamed,
/// or removed when that content is already stored.
fn place(temp: &Path, stored: &Path, size: u64) -> Result<()> {
    if std::fs::metadata(stored).is_ok_and(|m| m.is_file() && m.len() == size) {
        std::fs::remove_file(temp)?;
        return Ok(());
    }
    std::fs::rename(temp, stored).context("impossible d'enregistrer la pièce jointe")?;
    Ok(())
}

/// Removes the stored file of each of `shas` that no attachment names any more.
pub(crate) fn release(db: &crate::Db, shas: &[String]) {
    let removed = db.release_memo_files(shas, |sha| {
        if let Some(path) = stored_path(sha)
            && let Err(e) = std::fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("attached file not deleted: {e}");
        }
    });
    if let Err(e) = removed {
        tracing::warn!("attached files not released: {e:#}");
    }
}

/// Whether `entry` was last changed more than [`STALE`] ago.
fn stale(entry: &std::fs::DirEntry) -> bool {
    entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|age| age > STALE)
}

/// Maintenance: removes the stored files no attachment names (a crash between a deletion and the
/// removal of its file, a database restored from a backup older than the files), the temporary
/// files of `files/` older than an hour (a crash while a file was written), and the opened copies
/// older than an hour (a crash before Khairan could remove them when quitting).
pub(crate) fn sweep(inner: &crate::core::Inner) -> Result<()> {
    let dir = crate::paths::files_dir();
    match std::fs::read_dir(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
        Ok(_) => {
            let removed = inner.db.with_named_memo_files(|named| {
                let mut removed = 0;
                for entry in std::fs::read_dir(&dir)?.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let keep = if stored_name(&name) { named.contains(&name) } else { !stale(&entry) };
                    // A folder is never Khairan's: left alone.
                    if keep || entry.file_type().is_ok_and(|t| t.is_dir()) {
                        continue;
                    }
                    match std::fs::remove_file(entry.path()) {
                        Ok(()) => removed += 1,
                        Err(e) => tracing::warn!("attached file without a note not deleted: {e}"),
                    }
                }
                Ok(removed)
            })?;
            if removed > 0 {
                tracing::info!(removed, "attached files without a note deleted");
            }
        }
    }
    remove_opened_copies(Some(STALE));
    Ok(())
}

/// The folders of the copies this process opened ([`private_copy`]).
static OPENED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// An empty file `name`, alone in a private folder, for what another app is about to be given. Removed when this process
/// quits, or by the cleanup.
pub(crate) fn private_copy(name: &str) -> Result<(PathBuf, File)> {
    let opened = crate::paths::opened_files_dir();
    let dir = opened.join(uuid::Uuid::new_v4().to_string());
    crate::paths::create_private_dir(&opened)?;
    crate::paths::create_private_dir(&dir)?;
    OPENED.lock().unwrap_or_else(|e| e.into_inner()).push(dir.clone());
    let copy = dir.join(name);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let file = opts.open(&copy)?;
    Ok((copy, file))
}

/// Removes the temporary copies this process opened in other apps (when Khairan quits): another
/// process of the computer (the `steno` CLI) never removes those of the app.
pub(crate) fn remove_own_opened_copies() {
    // One folder for the whole program, except in the unit tests, which run side by side with a folder each
    // (`paths::user_dir`): one that ends leaves the copies of the others.
    let opened = crate::paths::opened_files_dir();
    let dirs: Vec<PathBuf> = OPENED.lock().unwrap_or_else(|e| e.into_inner()).extract_if(.., |dir| dir.starts_with(&opened)).collect();
    for dir in dirs {
        if let Err(e) = std::fs::remove_dir_all(&dir)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("temporary copy of an attached file not deleted: {e}");
        }
    }
}

/// Removes the temporary copies of attached files opened in another app: all of them
/// (`older_than` `None`, « Tout supprimer »), or those older than that (the cleanup).
pub(crate) fn remove_opened_copies(older_than: Option<Duration>) {
    let dir = crate::paths::opened_files_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    for entry in entries.flatten() {
        if older_than.is_some_and(|_| !stale(&entry)) {
            continue;
        }
        let path = entry.path();
        let removed =
            if entry.file_type().is_ok_and(|t| t.is_dir()) { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        if let Err(e) = removed {
            tracing::warn!("temporary copy of an attached file not deleted: {e}");
        }
    }
}

/// « Tout supprimer »: the stored files and the opened copies.
pub(crate) fn remove_all() -> Result<()> {
    remove_opened_copies(None);
    let dir = crate::paths::files_dir();
    match std::fs::remove_dir_all(&dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("impossible d'effacer les pièces jointes ({})", dir.display()))
        }
        _ => Ok(()),
    }
}

/// Whether an attached file is asked for paper, or for a PDF: `paper` in the query of its address (`…/<id>?paper`).
#[must_use]
pub fn for_paper(query: Option<&str>) -> bool {
    query.is_some_and(|query| query.split('&').any(|part| part == "paper"))
}

/// An attached file as the interface's file servers answer it (the app's `khairanfile:` scheme,
/// `steno serve`'s `/api/files/<id>`): where it is, and the answer's headers. Its content is read
/// by the server, off the database connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedFile {
    pub path: PathBuf,
    /// Bytes.
    pub size: u64,
    /// `Content-Type`: the image type of an inline file, else `application/octet-stream`.
    pub content_type: String,
    /// `Content-Disposition`: `inline` for an inline image, else `attachment`, with the file's name.
    pub disposition: String,
}

impl ServedFile {
    fn new(file: &MemoFile, path: PathBuf) -> ServedFile {
        let (content_type, kind) = if file.inline && INLINE_TYPES.contains(&file.mime.as_str()) {
            (file.mime.clone(), "inline")
        } else {
            ("application/octet-stream".to_string(), "attachment")
        };
        ServedFile {
            path,
            size: u64::try_from(file.size).unwrap_or_default(),
            content_type,
            disposition: content_disposition(kind, &file.name),
        }
    }

    /// Every header of the answer (names in lowercase): its type and disposition, `nosniff`, a
    /// sandboxing content security policy (a document opened from it runs no script and loads
    /// nothing), no caching, and readable by its own origin only.
    #[must_use]
    pub fn headers(&self) -> Vec<(&'static str, String)> {
        vec![
            ("content-type", self.content_type.clone()),
            ("content-disposition", self.disposition.clone()),
            ("content-length", self.size.to_string()),
            ("x-content-type-options", "nosniff".into()),
            ("content-security-policy", "sandbox; default-src 'none'".into()),
            ("cache-control", "no-store".into()),
            ("cross-origin-resource-policy", "same-origin".into()),
        ]
    }

    /// The whole file (the app's scheme answers with one body), 20 MB at most, as the `query` of its address asks for it: when it
    /// is for paper ([`for_paper`]), a photo comes without what it says besides its picture, such as the place where it was taken.
    /// What makes a PDF copies a photo (JPEG) as it is into it, and draws the other kinds of images again.
    ///
    /// # Errors
    ///
    /// A read error, and a file grown past [`MAX_BYTES`].
    pub fn read(&self, query: Option<&str>) -> Result<Vec<u8>> {
        let bytes = crate::inbound::bytes::read_bounded(File::open(&self.path)?, MAX_BYTES as u64)?;
        Ok(if for_paper(query) && self.content_type == "image/jpeg" { crate::inbound::jpeg::picture_alone(&bytes) } else { bytes })
    }

    /// The file opened for reading in chunks (`steno serve` streams it).
    ///
    /// # Errors
    ///
    /// The file cannot be opened.
    pub fn open(&self) -> Result<std::io::Take<File>> {
        Ok(File::open(&self.path)?.take(MAX_BYTES as u64))
    }
}

/// A `Content-Disposition` naming `name`: an ASCII `filename` (anything else, quotes and
/// backslashes made `_`) and the exact name as `filename*` (RFC 6266, UTF-8, percent-encoded).
fn content_disposition(kind: &str, name: &str) -> String {
    let ascii: String = name.chars().map(|c| if (c.is_ascii_graphic() && c != '"' && c != '\\') || c == ' ' { c } else { '_' }).collect();
    let mut encoded = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
            encoded.push(char::from(b));
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    format!("{kind}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

/// The archive of a note with its attachments ([`Core::save_memo_archive`]): `<title>.md` and
/// `files/<name>`, written to `dest` through a temporary file next to it.
fn write_archive(dest: &Path, markdown_name: &str, markdown: &str, files: &[(String, PathBuf)]) -> Result<()> {
    let dir = dest.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let temp = dir.join(format!(".steno-{}-{}.zip.tmp", std::process::id(), TEMP_SEQ.fetch_add(1, Ordering::Relaxed)));
    let written = (|| -> Result<()> {
        let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(File::create(&temp)?));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(markdown_name, options)?;
        zip.write_all(markdown.as_bytes())?;
        for (entry, path) in files {
            zip.start_file(format!("files/{entry}"), options)?;
            std::io::copy(&mut File::open(path)?.take(MAX_BYTES as u64), &mut zip)?;
        }
        zip.finish()?.flush()?;
        Ok(())
    })();
    match written.and_then(|()| Ok(std::fs::rename(&temp, dest)?)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e).context("impossible d'écrire l'archive de la note")
        }
    }
}

impl Core {
    /// Attaches a file (content in base64) to note `memo_id`: stored in `files/` under its SHA-256
    /// (once per content), its text extracted as for a meeting's documents. A photo is stored without
    /// the place where it was taken. Tells the lists (`steno://memos`, [`MemoChangeKind::Meta`]).
    ///
    /// # Errors
    ///
    /// « note introuvable », a name refused by `file_name::checked`, content that is not base64
    /// or over 20 MB (« « `<name>` » dépasse 20 Mo »), and a write that fails (full disk).
    pub fn add_memo_file(&self, memo_id: i64, name: &str, data_base64: &str) -> Result<MemoFile> {
        let name = file_name::checked(name)?;
        self.memo_summary_or_fail(memo_id)?;
        let too_large = || anyhow::anyhow!("« {name} » dépasse {} Mo", MAX_BYTES / 1024 / 1024);
        let bytes = crate::inbound::bytes::decode_base64(data_base64, MAX_BYTES).map_err(|e| {
            if matches!(crate::inbound::refusal(&e), Some(crate::inbound::Refusal::TooLarge { .. })) { too_large() } else { e }
        })?;
        if bytes.len() > MAX_BYTES {
            return Err(too_large());
        }
        self.store_memo_file(memo_id, &name, &bytes)
    }

    /// Attaches the file at `path` (a file dropped on the note, app only) to note `memo_id`, as
    /// [`Core::add_memo_file`]. The path is checked by `file_name::checked_path`.
    ///
    /// # Errors
    ///
    /// Those of [`Core::add_memo_file`], and a path that is not that of a readable regular file.
    pub fn add_memo_file_path(&self, memo_id: i64, path: &str) -> Result<MemoFile> {
        let (path, name) = file_name::checked_path(path)?;
        self.memo_summary_or_fail(memo_id)?;
        let bytes = crate::inbound::bytes::read_bounded_file(&path, MAX_BYTES as u64).map_err(|e| {
            if crate::inbound::refusal(&e).is_some() { anyhow::anyhow!("« {name} » dépasse {} Mo", MAX_BYTES / 1024 / 1024) } else { e }
        })?;
        self.store_memo_file(memo_id, &name, &bytes)
    }

    fn memo_summary_or_fail(&self, memo_id: i64) -> Result<()> {
        if self.inner.db.memo_summary(memo_id)?.is_none() {
            bail!("note introuvable");
        }
        Ok(())
    }

    /// Stores `bytes` as they are and writes their row without emitting `steno://memos`: for a linked
    /// folder, whose files stay the same on both sides, and for bulk note import (#1096), which emits
    /// a single `MemosChanged::many()` at the end.
    pub(crate) fn store_memo_file_quiet(&self, memo_id: i64, name: &str, bytes: &[u8]) -> Result<MemoFile> {
        let name = file_name::checked(name)?;
        if bytes.len() > MAX_BYTES {
            bail!("« {name} » dépasse {} Mo", MAX_BYTES / 1024 / 1024);
        }
        self.store_memo_file_row(memo_id, &name, bytes)
    }

    /// Stores `bytes`, a photo without its place ([`without_place`]), and writes their row. The file is
    /// hashed, its text extracted and the file written without the database; only the rename happens in
    /// the row's transaction (a note deleted meanwhile is refused there, and the temporary file removed).
    fn store_memo_file(&self, memo_id: i64, name: &str, bytes: &[u8]) -> Result<MemoFile> {
        let file = self.store_memo_file_row(memo_id, name, &without_place(bytes))?;
        self.emit_memo(memo_id, MemoChangeKind::Meta, None, false);
        Ok(file)
    }

    fn store_memo_file_row(&self, memo_id: i64, name: &str, bytes: &[u8]) -> Result<MemoFile> {
        let sha = sha256_hex(bytes);
        let mime = media_type(name, bytes);
        let (text, truncated) = extracted_text(name, bytes);
        let dir = crate::paths::files_dir();
        let temp = write_temp(&dir, &sha, bytes)?;
        let stored = dir.join(&sha);
        let size = bytes.len() as u64;
        let new = NewMemoFile { memo_id, name, mime, size: i64::try_from(bytes.len())?, sha256: &sha, text: &text, truncated };
        match self.inner.db.insert_memo_file(&new, || place(&temp, &stored, size)) {
            Ok(file) => Ok(file),
            Err(e) => {
                let _ = std::fs::remove_file(&temp);
                Err(e)
            }
        }
    }

    /// The files attached to note `memo_id`, in the order they were added.
    ///
    /// # Errors
    ///
    /// « note introuvable » for an unknown note.
    pub fn list_memo_files(&self, memo_id: i64) -> Result<Vec<MemoFile>> {
        self.memo_summary_or_fail(memo_id)?;
        self.inner.db.memo_files(memo_id)
    }

    /// The files attached to note `memo_id` on another of the user's devices, whose content has not come here yet.
    ///
    /// # Errors
    ///
    /// « note introuvable » for an unknown note.
    pub fn list_awaited_files(&self, memo_id: i64) -> Result<Vec<AwaitedFile>> {
        self.memo_summary_or_fail(memo_id)?;
        self.inner.db.sync_awaited_files(memo_id)
    }

    /// Deletes an attachment: its file is removed at once when no other attachment has the same
    /// content, and the backups are marked outdated (its text is in them). Tells the lists.
    ///
    /// # Errors
    ///
    /// « pièce jointe introuvable » for an unknown id.
    pub fn delete_memo_file(&self, id: i64) -> Result<()> {
        let Some((memo_id, sha)) = self.inner.db.delete_memo_file(id)? else { bail!("pièce jointe introuvable") };
        release(&self.inner.db, &[sha]);
        crate::maintenance::backups_outdated(&self.inner.db);
        self.emit_memo(memo_id, MemoChangeKind::Meta, None, false);
        Ok(())
    }

    /// What the interface's file servers answer for attachment `id`, `None` for an unknown one or
    /// one whose file is missing. Reads the row only: the server reads the file.
    pub fn memo_file_served(&self, id: i64) -> Result<Option<ServedFile>> {
        let Some(stored) = self.inner.db.stored_memo_file(id)? else { return Ok(None) };
        let Some(path) = stored_path(&stored.sha256) else { return Ok(None) };
        let Ok(meta) = std::fs::metadata(&path) else { return Ok(None) };
        let mut served = ServedFile::new(&stored.file, path);
        served.size = meta.len();
        Ok(Some(served))
    }

    /// The attachment `id` with its stored file's path.
    pub(crate) fn stored_file(&self, id: i64) -> Result<(MemoFile, PathBuf)> {
        let stored = self.inner.db.stored_memo_file(id)?.context("pièce jointe introuvable")?;
        let path = stored_path(&stored.sha256).filter(|p| p.is_file()).context("pièce jointe introuvable")?;
        Ok((stored.file, path))
    }

    /// The content of the attachment `id`, checked against its SHA-256.
    ///
    /// # Errors
    ///
    /// « pièce jointe introuvable » for an unknown id, a missing or a damaged file.
    pub(crate) fn memo_file_bytes(&self, id: i64) -> Result<Vec<u8>> {
        let (_, path) = self.stored_file(id)?;
        let bytes = crate::inbound::bytes::read_bounded_file(&path, MAX_BYTES as u64)?;
        if path.file_name().and_then(|n| n.to_str()) != Some(sha256_hex(&bytes).as_str()) {
            bail!("pièce jointe introuvable");
        }
        Ok(bytes)
    }

    /// The attachment `id` (its name, for the "Save as…" window).
    ///
    /// # Errors
    ///
    /// « pièce jointe introuvable » for an unknown id.
    pub fn memo_file(&self, id: i64) -> Result<MemoFile> {
        Ok(self.stored_file(id)?.0)
    }

    /// Copies attachment `id` to `dest`, a path the user chose in the app's "Save as…" window.
    ///
    /// # Errors
    ///
    /// « pièce jointe introuvable », and a write that fails.
    pub fn save_memo_file(&self, id: i64, dest: &Path) -> Result<()> {
        let (_, path) = self.stored_file(id)?;
        std::fs::copy(&path, dest).with_context(|| format!("impossible d'écrire {}", dest.display()))?;
        Ok(())
    }

    /// A temporary copy of attachment `id` to open in the system's default app: in a new private
    /// folder of the cache (0700), owner-only (0600), under its cleaned name
    /// (`file_name::disk_name`). Removed when this process quits, or by the cleanup an hour later.
    ///
    /// # Errors
    ///
    /// « pièce jointe introuvable », and a file that is not a document or a media file
    /// (`file_name::openable`): programs, scripts, web pages and archives are saved, never opened.
    pub fn memo_file_copy_to_open(&self, id: i64) -> Result<PathBuf> {
        if !self.memo_file_opens(id)? {
            bail!("ce type de fichier ne s'ouvre pas depuis Khairan : enregistrez-le pour l'ouvrir");
        }
        self.memo_file_copy_to_share(id)
    }

    /// Whether attachment `id` is a document or a media file, that an app may show.
    ///
    /// # Errors
    ///
    /// « pièce jointe introuvable ».
    pub fn memo_file_opens(&self, id: i64) -> Result<bool> {
        Ok(file_name::openable(&file_name::disk_name(&self.stored_file(id)?.0.name)))
    }

    /// The same copy of any attachment, for a phone's share sheet: the user saves it or sends it, and
    /// nothing opens it here.
    ///
    /// # Errors
    ///
    /// « pièce jointe introuvable », and a write that fails.
    pub fn memo_file_copy_to_share(&self, id: i64) -> Result<PathBuf> {
        let (file, path) = self.stored_file(id)?;
        let mut from = File::open(&path)?.take(MAX_BYTES as u64);
        let (copy, mut to) = private_copy(&file_name::disk_name(&file.name))?;
        std::io::copy(&mut from, &mut to)?;
        Ok(copy)
    }

    /// Default name of a note's archive: its title, cleaned, and `.zip`.
    ///
    /// # Errors
    ///
    /// « note introuvable ».
    pub fn memo_archive_name(&self, id: i64) -> Result<String> {
        let m = self.inner.db.memo(id)?.context("note introuvable")?;
        Ok(format!("{}.zip", file_name::disk_name(&crate::export::memo_title(&m, self.inner.lang()))))
    }

    /// Writes note `id` with its attachments to `dest` as a `.zip`: `<title>.md`, the note as
    /// [`Core::export_memo`] writes it but with its references to its own files made relative
    /// links (`files/<name>`), and each attachment as `files/<name>`, names cleaned
    /// (`file_name::disk_name`) and made distinct. A reference to another note's file reads as
    /// missing. Files are copied from disk in chunks.
    ///
    /// # Errors
    ///
    /// « note introuvable », and a write that fails.
    pub fn save_memo_archive(&self, id: i64, dest: &Path) -> Result<()> {
        let m = self.inner.db.memo(id)?.context("note introuvable")?;
        let lang = self.inner.lang();
        let markdown_name = format!("{}.md", file_name::disk_name(&crate::export::memo_title(&m, lang)));
        let mut taken: HashSet<String> = HashSet::new();
        let mut entries = Vec::new();
        let mut links = HashMap::new();
        for f in self.inner.db.memo_files(id)? {
            let Ok((_, path)) = self.stored_file(f.id) else { continue };
            let entry = file_name::distinct(&file_name::disk_name(&f.name), &mut taken);
            links.insert(f.id, format!("files/{}", crate::inbound::links::percent_encode(&entry)));
            entries.push((entry, path));
        }
        let markdown = crate::export::memo_markdown_with_files(&self.inner.db, id, lang, Some(&links))?;
        write_archive(dest, &markdown_name, &markdown, &entries)
    }

    /// Space the attached files take in `files/` (each content once), read from the folder.
    ///
    /// # Errors
    ///
    /// The folder cannot be read.
    pub fn memo_files_usage(&self) -> Result<MemoFilesUsage> {
        let mut usage = MemoFilesUsage::default();
        let entries = match std::fs::read_dir(crate::paths::files_dir()) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(usage),
            entries => entries?,
        };
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                usage.files += u64::from(stored_name(&entry.file_name().to_string_lossy()));
                usage.bytes += meta.len();
            }
        }
        Ok(usage)
    }
}

#[cfg(test)]
#[path = "memo_files_tests.rs"]
mod tests;
