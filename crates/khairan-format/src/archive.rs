//! Several meetings or projects shared at once (issue #552): a `.zip` holding one Khairan file per
//! meeting, or per project with its meetings. Each file is exactly the one shared alone (same
//! format, same optional password, each file protected on its own), so that each one can also be
//! opened on its own once the archive is unzipped. Khairan writes the files at the top of the archive,
//! stored as they are (they are compressed already, or encrypted), each name used once.
//!
//! The archive comes from someone else: `read_within` bounds its size, its number of entries and
//! what its entries decompress, and only reads the entries named `*.steno` (a folder, a note, or the
//! copies macOS adds under `__MACOSX/` are ignored); an archive inside it (an entry named `*.zip`)
//! refuses it. `open` then checks each file as a file received alone (`super::read`), within a bound on
//! what all of them decompress. A file that cannot be read is listed as such (its reason given);
//! only a problem of the archive itself refuses it as a whole.

use super::SharedFile;
use super::crypt;
use super::error::{Error, ErrorKind, kind_of, marked};
use super::internal::{Bounds, Entry};
use super::limits::MAX_INPUT_BYTES;
use anyhow::{Context, Result, anyhow, bail};
use khairan_inbound::zip::{Limits, NotZip};
use khairan_inbound::{self as inbound, Refusal};
use std::collections::HashSet;
use std::io::{Cursor, Write};

/// Extension of an archive of Khairan files.
pub const ARCHIVE_EXTENSION: &str = "zip";
/// Largest archive read or written (bytes): a single Khairan file's own limit, so that an archive
/// goes through the same ways in as a file (read in base64 by the interface, the body of the HTTP
/// backend). Hundreds of meetings fit, with their transcripts.
pub const MAX_ARCHIVE_BYTES: usize = super::limits::MAX_FILE_BYTES;
/// Khairan files of an archive: the items one archive shares.
pub const MAX_ARCHIVE_FILES: usize = 500;
/// Entries of an archive, those that are not read included: its files, the copy of each one that
/// macOS adds under `__MACOSX/` when it compresses them, and room for folders and notes.
pub const MAX_ARCHIVE_ENTRIES: usize = 2 * MAX_ARCHIVE_FILES + 100;
/// Bytes decompressed from the Khairan entries of an archive, in all (each one within
/// [`MAX_INPUT_BYTES`]): once past it, the archive is refused.
pub const MAX_ARCHIVE_UNZIPPED: u64 = 64 * 1024 * 1024;
/// Bytes decompressed from the content of the archive's files, in all (each file within its own
/// limit, 128 MB): once past it, the archive is refused.
pub const MAX_ARCHIVE_CONTENT: u64 = 512 * 1024 * 1024;
/// Characters of an entry's name kept to show it.
const MAX_SHOWN_NAME: usize = 120;
/// Bytes a zip archive adds for one entry besides its name and content (local and central headers),
/// with room to spare: the archive's size is checked as it is written, then exactly once finished.
const ENTRY_OVERHEAD: usize = 128;
const MB: u64 = 1024 * 1024;

/// An archive being written by [`Writer::add`]: the files in the order given, stored.
#[derive(Debug)]
pub struct Writer {
    zip: zip::ZipWriter<Cursor<Vec<u8>>>,
    /// Names given so far, in lowercase: a name is used once, whatever its case.
    names: HashSet<String>,
    files: usize,
    /// Bytes written so far, headers counted generously.
    size: usize,
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl Writer {
    /// An empty archive.
    pub fn new() -> Self {
        Self { zip: zip::ZipWriter::new(Cursor::new(Vec::new())), names: HashSet::new(), files: 0, size: 0 }
    }

    /// Adds the Khairan file `data` under `name`, made unique (`-2`, `-3`…); returns the
    /// name given.
    ///
    /// # Errors
    ///
    /// Refused once the archive would hold more than [`MAX_ARCHIVE_FILES`] files or
    /// [`MAX_ARCHIVE_BYTES`] bytes (the recipient would refuse it); fails when it cannot be written.
    pub fn add(&mut self, name: &str, data: &[u8]) -> Result<String, Error> {
        self.put(name, data).map_err(Error::of)
    }

    fn put(&mut self, name: &str, data: &[u8]) -> Result<String> {
        if self.files >= MAX_ARCHIVE_FILES {
            return Err(too_many_files());
        }
        let name = self.unique(name);
        // Kept only once the file is written: one that is refused leaves nothing behind.
        let size = self.size.saturating_add(data.len()).saturating_add(2 * name.len() + ENTRY_OVERHEAD);
        if size > MAX_ARCHIVE_BYTES {
            return Err(too_large_to_write());
        }
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        self.zip.start_file(name.as_str(), options).context("écriture de l'archive").map_err(|e| marked(ErrorKind::Other, e))?;
        self.zip.write_all(data).context("écriture de l'archive")?;
        self.names.insert(name.to_lowercase());
        self.size = size;
        self.files += 1;
        Ok(name)
    }

    /// `name`, or the first of `<stem>-2.<ext>`, `<stem>-3.<ext>`… not given yet (compared
    /// without case: two files that differ only by it would overwrite each other once unzipped on
    /// most computers).
    fn unique(&self, name: &str) -> String {
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
        let mut candidate = name.to_string();
        let mut n = 2;
        while self.names.contains(&candidate.to_lowercase()) {
            candidate = if ext.is_empty() { format!("{stem}-{n}") } else { format!("{stem}-{n}.{ext}") };
            n += 1;
        }
        candidate
    }

    /// The archive written.
    ///
    /// # Errors
    ///
    /// Refused without any file, or over [`MAX_ARCHIVE_BYTES`]; fails when it cannot be written.
    pub fn finish(self) -> Result<Vec<u8>, Error> {
        self.bytes().map_err(Error::of)
    }

    fn bytes(self) -> Result<Vec<u8>> {
        if self.files == 0 {
            bail!("aucun élément à partager");
        }
        let bytes = self.zip.finish().context("écriture de l'archive").map_err(|e| marked(ErrorKind::Other, e))?.into_inner();
        if bytes.len() > MAX_ARCHIVE_BYTES {
            return Err(too_large_to_write());
        }
        Ok(bytes)
    }
}

/// The path names an archive of Khairan files: its extension is `zip`, whatever the case.
#[must_use]
pub fn has_archive_extension(path: &std::path::Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ARCHIVE_EXTENSION))
}

/// Decodes an archive sent in base64. Its size is checked before decoding: an oversized archive is
/// never decoded in memory.
///
/// # Errors
///
/// Fails when the text is longer than the base64 of [`MAX_ARCHIVE_BYTES`] or is not base64.
pub fn decode_base64(data: &str) -> Result<Vec<u8>, Error> {
    decoded(data).map_err(Error::of)
}

fn decoded(data: &str) -> Result<Vec<u8>> {
    inbound::bytes::decode_base64(data, MAX_ARCHIVE_BYTES).map_err(|e| match inbound::refusal(&e) {
        Some(Refusal::TooLarge { .. }) => too_large_to_read(),
        _ => e,
    })
}

/// Reads the archive at `path` (a path the user gave: untrusted) with a bound, whatever size the
/// file system reports: only a regular file is opened (a folder, a device or a pipe is refused
/// before it is opened, so nothing blocks on it), at most [`MAX_ARCHIVE_BYTES`] are accepted and
/// one more byte is read. Its content is checked when the archive is inspected or imported.
///
/// # Errors
///
/// Fails for a path that is not a regular file, a file that cannot be read, and a file over
/// [`MAX_ARCHIVE_BYTES`].
pub fn read_file(path: &std::path::Path) -> Result<Vec<u8>, Error> {
    file_bytes(path).map_err(Error::of)
}

fn file_bytes(path: &std::path::Path) -> Result<Vec<u8>> {
    let cannot_read = || format!("impossible de lire {}", path.display());
    if !std::fs::metadata(path).with_context(cannot_read)?.is_file() {
        bail!("ce fichier n'est pas une archive de fichiers Khairan");
    }
    let file = std::fs::File::open(path).with_context(cannot_read)?;
    // Checked again on the opened file: the path may have been replaced in between.
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        bail!("ce fichier n'est pas une archive de fichiers Khairan");
    }
    inbound::bytes::read_bounded(file, MAX_ARCHIVE_BYTES as u64).map_err(|e| match inbound::refusal(&e) {
        Some(Refusal::TooLarge { .. }) => too_large_to_read(),
        _ => e.context(cannot_read()),
    })
}

/// An archive over [`MAX_ARCHIVE_BYTES`], as the recipient is told.
fn too_large_to_read() -> anyhow::Error {
    marked(ErrorKind::TooLarge, anyhow!("archive trop volumineuse (plus de {} Mo)", MAX_ARCHIVE_BYTES as u64 / MB))
}

/// Files that would make the archive too large, as the sender is told.
fn too_large_to_write() -> anyhow::Error {
    let message = anyhow!(
        "archive trop volumineuse (plus de {} Mo) : partagez moins d'éléments à la fois, ou sans les transcriptions",
        MAX_ARCHIVE_BYTES as u64 / MB
    );
    marked(ErrorKind::TooLarge, message)
}

fn too_many_files() -> anyhow::Error {
    marked(ErrorKind::TooLarge, anyhow!("trop de fichiers Khairan dans l'archive (plus de {MAX_ARCHIVE_FILES})"))
}

/// A file of an archive, as [`open`] gives it.
#[derive(Debug)]
pub struct OpenedEntry {
    /// A name to show, not its path in the archive: the last part of that path, on one line, cut
    /// (ending with `…`) past 120 characters. Two entries may have the same one (the same file name
    /// in two folders, for instance), so it does not identify an entry.
    pub name: String,
    /// The file read and checked, as [`read`](crate::read) does, or why it cannot be.
    pub file: Result<SharedFile, Error>,
}

/// The entry named `name` is a Khairan file of the archive: its file name ends with `.khairan`
/// or `.steno` (any case) and has something before it, it is not a folder, and it is not one of the copies
/// macOS adds (`__MACOSX/`, `._<name>`).
pub(crate) fn is_steno_entry(name: &str) -> bool {
    file_name(name).is_some_and(|f| super::EXTENSIONS.iter().any(|ext| has_extension(f, ext)))
}

/// The entry named `name` is an archive (`*.zip`), not one of the copies macOS adds.
fn is_nested_archive(name: &str) -> bool {
    file_name(name).is_some_and(|f| has_extension(f, ARCHIVE_EXTENSION))
}

/// The last part of an entry's path (`/` or `\` between folders), when it is a file of its own:
/// `None` for a folder and for what macOS adds when it compresses files.
fn file_name(name: &str) -> Option<&str> {
    if name.split(['/', '\\']).any(|part| part == "__MACOSX") {
        return None;
    }
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    (!file.is_empty() && !file.starts_with("._")).then_some(file)
}

/// `file` ends with `.<ext>` (any case), with something before it.
fn has_extension(file: &str, ext: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(stem, e)| !stem.is_empty() && e.eq_ignore_ascii_case(ext))
}

/// The bounds of every archive read: [`MAX_ARCHIVE_UNZIPPED`] and [`MAX_ARCHIVE_CONTENT`].
pub(crate) const BOUNDS: Bounds = Bounds { unzipped: MAX_ARCHIVE_UNZIPPED, content: MAX_ARCHIVE_CONTENT };

/// Reads an archive of `.steno` files (untrusted): its `.steno` entries in its order, each one's
/// content or why it cannot be read (over [`MAX_INPUT_BYTES`] once decompressed, or damaged).
/// Nothing is decrypted or checked yet ([`open`] does it).
///
/// # Errors
///
/// Refuses, as a whole: more than [`MAX_ARCHIVE_BYTES`] bytes; bytes that are not a zip archive;
/// more than [`MAX_ARCHIVE_ENTRIES`] entries; an entry named `*.zip` (an archive inside it); no
/// `.steno` entry, or more than [`MAX_ARCHIVE_FILES`]; entries that decompress to more than
/// `bounds.unzipped` bytes in all.
pub(crate) fn read_within(bytes: &[u8], bounds: Bounds) -> Result<Vec<Entry>> {
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(too_large_to_read());
    }
    // The total `Archive` bounds is a backstop: the reading below stops once past
    // `bounds.unzipped`, before any entry can reach it.
    let limits = Limits {
        max_entries: MAX_ARCHIVE_ENTRIES,
        max_total_unzipped: bounds.unzipped.saturating_add(MAX_INPUT_BYTES as u64 + 1),
        max_entry: MAX_INPUT_BYTES as u64,
    };
    let mut zip = match inbound::zip::open(bytes, limits, NotZip::Refuse) {
        Ok(Some(zip)) => zip,
        Ok(None) => bail!("ce fichier n'est pas une archive de fichiers Khairan"),
        Err(e) => {
            return Err(match inbound::refusal(&e) {
                Some(Refusal::NotZip) => anyhow!("ce fichier n'est pas une archive de fichiers Khairan"),
                Some(Refusal::TooManyEntries { .. }) => marked(ErrorKind::TooLarge, e),
                _ => e,
            });
        }
    };
    // Every name first: nothing is decompressed from an archive that is refused.
    let names: Vec<Option<String>> = (0..zip.len()).map(|i| zip.name(i)).collect();
    if names.iter().flatten().any(|n| is_nested_archive(n)) {
        bail!("archive dans l'archive : décompressez-la, puis ouvrez ses fichiers Khairan");
    }
    let files: Vec<(usize, String)> =
        names.iter().enumerate().filter_map(|(i, n)| n.as_ref().filter(|n| is_steno_entry(n)).map(|n| (i, n.clone()))).collect();
    if files.len() > MAX_ARCHIVE_FILES {
        return Err(too_many_files());
    }
    if files.is_empty() {
        if names.iter().flatten().any(|n| n == "manifest.json") {
            bail!("ce fichier est un fichier Khairan, pas une archive : renommez-le en .khairan pour l'ouvrir");
        }
        bail!("aucun fichier Khairan dans cette archive");
    }
    let mut out = Vec::with_capacity(files.len());
    for (index, name) in files {
        too_much_unzipped(zip.unzipped(), bounds.unzipped)?;
        let data = zip.entry_at(index, MAX_INPUT_BYTES as u64).map_err(|e| match inbound::refusal(&e) {
            Some(Refusal::TooLarge { .. }) => super::too_large(),
            _ => anyhow!("fichier endommagé dans l'archive"),
        });
        out.push(Entry { name: shown_name(&name), data });
    }
    too_much_unzipped(zip.unzipped(), bounds.unzipped)?;
    Ok(out)
}

/// Refuses the archive once its entries decompressed more than `bound` bytes.
fn too_much_unzipped(unzipped: u64, bound: u64) -> Result<()> {
    if unzipped > bound {
        return Err(marked(ErrorKind::TooLarge, anyhow!("archive trop volumineuse une fois décompressée (plus de {} Mo)", bound / MB)));
    }
    Ok(())
}

/// The file name of an entry, to show it: the last part of its path, on one line, cut.
fn shown_name(name: &str) -> String {
    inbound::text::single_line(name.rsplit(['/', '\\']).next().unwrap_or(name), MAX_SHOWN_NAME)
}

/// Opens the files of an archive (untrusted): its `.khairan` and `.steno` entries are read, then each file decrypted with `password` when
/// it is protected ([`super::unlock`]) and checked as a file received alone ([`super::read`]). A file
/// that cannot be read is given with its reason, the others are still read.
///
/// The password: an archive holding a protected file needs it ([`ErrorKind::PasswordRequired`], before anything
/// is decrypted), and it must open the first protected file it is tried on; otherwise the archive is
/// refused with « mot de passe incorrect ou fichier endommagé ». Once a protected file opened with it,
/// a protected file it does not open is listed as such.
///
/// # Errors
///
/// The archive is refused as a whole over [`MAX_ARCHIVE_BYTES`] or [`MAX_ARCHIVE_ENTRIES`], when it
/// is not a zip, holds an archive, holds no Khairan file or more than [`MAX_ARCHIVE_FILES`], or
/// decompresses more than [`MAX_ARCHIVE_UNZIPPED`]; [`ErrorKind::PasswordRequired`]; a password outside its bounds; the first
/// protected file not opened ([`ErrorKind::WrongPassword`]); files whose contents decompress to more than
/// [`MAX_ARCHIVE_CONTENT`] bytes in all.
pub fn open(bytes: &[u8], password: Option<&str>) -> Result<Vec<OpenedEntry>, Error> {
    open_within(bytes, password, jiff::Timestamp::now(), BOUNDS).map_err(Error::of)
}

/// [`open`] within `bounds`, `now` being the current time (see `super::read_at`).
pub(crate) fn open_within(bytes: &[u8], password: Option<&str>, now: jiff::Timestamp, bounds: Bounds) -> Result<Vec<OpenedEntry>> {
    let entries = read_within(bytes, bounds)?;
    if entries.iter().any(|e| e.data.as_ref().is_ok_and(|d| crypt::is_protected(d))) {
        let Some(p) = password else { return Err(crypt::password_required()) };
        crypt::check_password(p).map_err(anyhow::Error::new)?;
    }
    let mut unlocked = false;
    let mut content = 0u64;
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        too_much_content(content, bounds.content)?;
        let file = entry.data.and_then(|data| {
            let protected = crypt::is_protected(&data);
            let plain = super::plain_file(&data, password)?;
            unlocked |= protected;
            let (file, unzipped) = super::read_counted(&plain, now);
            content = content.saturating_add(unzipped);
            file
        });
        if let Err(e) = &file
            && kind_of(e) == ErrorKind::WrongPassword
            && !unlocked
        {
            return Err(marked(ErrorKind::WrongPassword, anyhow!("mot de passe incorrect ou fichier endommagé")));
        }
        out.push(OpenedEntry { name: entry.name, file: file.map_err(Error::of) });
    }
    too_much_content(content, bounds.content)?;
    Ok(out)
}

/// Refuses the archive once its files' contents decompressed more than `bound` bytes.
fn too_much_content(content: u64, bound: u64) -> Result<()> {
    if content > bound {
        return Err(marked(
            ErrorKind::TooLarge,
            anyhow!("fichiers de l'archive trop volumineux une fois décompressés (plus de {} Mo)", bound / MB),
        ));
    }
    Ok(())
}

#[cfg(feature = "test-hooks")]
#[allow(missing_docs, reason = "test hooks, not part of the interface")]
pub(crate) mod testing {
    use super::{Bounds, Entry, OpenedEntry};
    use anyhow::Result;

    pub const BOUNDS: Bounds = super::BOUNDS;
    pub const MAX_ARCHIVE_ENTRIES: usize = super::MAX_ARCHIVE_ENTRIES;

    pub fn read_within(bytes: &[u8], bounds: Bounds) -> Result<Vec<Entry>> {
        super::read_within(bytes, bounds)
    }

    pub fn open_within(bytes: &[u8], password: Option<&str>, now: jiff::Timestamp, bounds: Bounds) -> Result<Vec<OpenedEntry>> {
        super::open_within(bytes, password, now, bounds)
    }
}
