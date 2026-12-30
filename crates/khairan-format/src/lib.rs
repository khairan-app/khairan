//! `.khairan` files (`.steno` before the rename): a meeting, or a whole project, shared with another
//! Khairan user (issue #539).
//!
//! Format, version 1: a zip archive (deflate) holding
//! - `manifest.json`: a [`Manifest`], whose `kind` is [`KIND_MEETING`] or [`KIND_PROJECT`];
//! - `project.json` (a `project` file only): a [`SharedProject`], the project's share id and its
//!   template (the fields of `export_project`);
//! - `meetings/<share_id>.json`: one [`SharedMeeting`] per meeting the manifest lists (one for a
//!   `meeting` file, up to [`MAX_PROJECT_MEETINGS`] for a `project` file).
//!
//! Unknown fields are ignored, so a later writer of version 1 may add some; a higher `version` is
//! refused, and so is an unknown `kind`. The file comes from someone else: [`read`] bounds its
//! size, its number of entries and what it decompresses, only reads the entries it needs, and
//! checks every field (identifiers, dates, counts, lengths, links) before anything is written.
//! Single-line fields lose their control characters and line breaks: they end up in agent
//! prompts. Multi-line texts (summary, sentences, a project's base context) keep only `\n` and
//! `\t`. Links are https only. The sender's name is free text: it is shown, never trusted. The
//! checks come from `crate::inbound`, with the limits below.
//!
//! A file may be protected by a password ([`crypt`]): the zip above, encrypted. Such a file starts
//! with [`crypt::MAGIC`]; [`unlock`] gives back the zip, which [`read`] then checks as any other.

pub mod archive;
pub mod crypt;
pub mod limits;
mod template;

use anyhow::{Context, Result, anyhow, bail};
use khairan_inbound::list::bounded;
use khairan_inbound::text::Max;
use khairan_inbound::zip::{Limits, NotZip};
use khairan_inbound::{self as inbound, Refusal};
use limits::*;
use serde::{Deserialize, Deserializer, Serialize};
use std::borrow::{Borrow, Cow};
use std::cell::Cell;
use std::io::{Cursor, Seek, SeekFrom, Write};
use std::path::Path;
use std::rc::Rc;

pub use crypt::{PasswordRequired, WrongPassword};
pub use template::{ProjectTemplate, TierChoice, TierChoices};

/// Kind of a line of text of a meeting's notes.
pub const NOTE_TEXT: &str = "text";
/// Kind of a "mark this moment" line of a meeting's notes.
pub const NOTE_MARK: &str = "mark";

/// How far after the reader's clock an export date, or the date of an action's check, may be.
const MAX_CLOCK_AHEAD: jiff::SignedDuration = jiff::SignedDuration::from_secs(MAX_CLOCK_AHEAD_SECONDS);

/// `format` of every `.steno` manifest.
pub const FORMAT: &str = "steno";
/// Version written, and the highest one read.
pub const VERSION: u32 = 1;
/// `kind` of a file holding one meeting.
pub const KIND_MEETING: &str = "meeting";
/// `kind` of a file holding a project: its template and its meetings.
pub const KIND_PROJECT: &str = "project";
/// Extension of the files written by Khairan.
pub const EXTENSION: &str = "khairan";
/// Legacy extension still read everywhere for compatibility with earlier installs.
pub const LEGACY_EXTENSION: &str = "steno";
/// All accepted share-file extensions (current first, legacy second).
pub const EXTENSIONS: &[&str] = &[EXTENSION, LEGACY_EXTENSION];

/// Notes of a meeting.
pub(crate) const MAX_SHARED_NOTES: usize = 5_000;
/// Decisions, actions.
pub(crate) const MAX_ITEMS: usize = 5_000;
/// Tags of a meeting, as read: more are refused (only the first 30, cleaned, are kept).
pub(crate) const MAX_FILE_TAGS: usize = 1_000;
/// Entries of the zip archive: those of the largest `project` file (the manifest, `project.json`
/// and [`MAX_PROJECT_MEETINGS`] meetings), with room for a few more (entries the manifest does not
/// name are never read).
const MAX_ENTRIES: usize = MAX_PROJECT_MEETINGS + 100;
/// Bytes decompressed from all the entries read.
const MAX_UNZIPPED_BYTES: u64 = 128 * 1024 * 1024;
/// Bytes decompressed from `manifest.json`.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
/// Bytes decompressed from `project.json`: a base context at its limit (60,000 characters) fits,
/// whatever its script, written as JSON.
const MAX_PROJECT_BYTES: u64 = 1024 * 1024;
/// `manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    /// Always [`FORMAT`].
    pub format: String,
    pub version: u32,
    /// [`KIND_MEETING`] or [`KIND_PROJECT`].
    pub kind: String,
    /// When the file was written (RFC 3339, UTC): the revision of what it holds.
    pub exported_at: String,
    /// Version of Khairan that wrote it.
    #[serde(default)]
    pub app_version: String,
    /// Name of the person who shared it (`profile.name`), if they gave one.
    #[serde(default)]
    pub sender: Option<String>,
    /// The meetings come with their transcript.
    #[serde(default)]
    pub transcript: bool,
    /// Share ids of the meetings, one `meetings/<share_id>.json` each, each listed once.
    #[serde(default, deserialize_with = "listed_meetings")]
    pub meetings: Vec<String>,
}

/// `project.json` of a `project` file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedProject {
    /// Random UUID that stays the same from one export of the project to the next.
    pub share_id: String,
    /// The fields of `export_project`: never repositories, connectors, documents, meetings or dates.
    /// Read from a file, they are narrowed when a project is made of them, as `import_project` does.
    pub template: ProjectTemplate,
}

/// `meetings/<share_id>.json`: what is shared of a meeting. Never its audio, questions, drafts,
/// context, documents, private sentences or notes, echoes or participants' emails; its notes only
/// with its transcript; its summary's references only with an https link.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedMeeting {
    /// Random UUID that stays the same from one export of the meeting to the next.
    pub share_id: String,
    pub title: String,
    pub started_at: String,
    #[serde(default)]
    pub ended_at: Option<String>,
    #[serde(default)]
    pub call_app: Option<String>,
    #[serde(default)]
    pub summary: Option<SharedSummary>,
    /// Links of the summary to code and tools, each with an https link. Absent from files written
    /// before they were shared: none then.
    #[serde(default, deserialize_with = "references")]
    pub refs: Vec<SharedRef>,
    #[serde(default, deserialize_with = "items")]
    pub decisions: Vec<SharedDecision>,
    #[serde(default, deserialize_with = "items")]
    pub actions: Vec<SharedAction>,
    /// Display names by label. Khairan writes none: the names are already those of the sentences
    /// (`SharedSegment::speaker`). Read from a file, they rename those labels.
    #[serde(default, deserialize_with = "people")]
    pub speakers: Vec<SharedSpeaker>,
    /// Names only, never emails.
    #[serde(default, deserialize_with = "people")]
    pub participants: Vec<SharedParticipant>,
    /// Transcript (only when the manifest says so), private sentences and echoes left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "segments")]
    pub segments: Vec<SharedSegment>,
    /// The sender's notes (only with the transcript), those typed during an aside left out. Absent
    /// from files written before notes were shared: none then.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "shared_notes")]
    pub notes: Vec<SharedNote>,
    /// The chapters of the transcript, written by its summary (only with the transcript and a
    /// summary). Absent from files written before chapters were shared: none then.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "shared_chapters")]
    pub chapters: Vec<SharedChapter>,
    /// The sender's tags on the meeting (#1034). Read from a file, they are added to the meeting
    /// (never removing the recipient's). Absent from files written before tags were shared, or
    /// when the meeting has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "shared_tags")]
    pub tags: Vec<String>,
}

/// A chapter of the transcript (issue #1030): the sentence it starts at, as its position in
/// `segments` (from 0), and its title.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedChapter {
    pub segment: usize,
    pub title: String,
}

/// A line of the sender's notepad (`notes`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedNote {
    /// When it was started (RFC 3339).
    pub ts: String,
    /// Seconds on the transcript's timeline (that of `SharedSegment::t0`), if written while listening.
    #[serde(default)]
    pub at_s: Option<f64>,
    /// `text` or `mark` (anything else is read as `text`).
    #[serde(default)]
    pub kind: String,
    /// Markdown as typed (a heading, a list item); may be empty for a `mark`.
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedSummary {
    pub markdown: String,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedDecision {
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedAction {
    #[serde(default)]
    pub owner: Option<String>,
    pub text: String,
    #[serde(default)]
    pub due: Option<String>,
    /// `open` or `done` (anything else is read as `open`).
    #[serde(default)]
    pub status: String,
    /// The agent's last check of the action, if any (absent from files written before checks were
    /// shared).
    #[serde(default)]
    pub check: Option<SharedCheck>,
}

/// A link of the summary to code or a tool (`report_refs`). A reference without an https link is
/// never written: it may name something only the sender can reach.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedRef {
    #[serde(default)]
    pub kind: Option<String>,
    /// Identifier of what it points to (a ticket key, a commit…).
    #[serde(rename = "ref", default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    /// An https link.
    pub url: String,
    /// The agent found it in a readable source.
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub note: Option<String>,
}

/// The agent's check of an action (`check_project_actions`): a suggestion, never applied by itself.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedCheck {
    /// `done`, `in_progress`, `not_started` or `unknown`.
    pub status: String,
    #[serde(default)]
    pub evidence: Option<String>,
    /// An https link, or none.
    #[serde(default)]
    pub url: Option<String>,
    /// When the agent checked it (RFC 3339).
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedSpeaker {
    pub label: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedParticipant {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedSegment {
    pub ts: String,
    #[serde(default)]
    pub t0: Option<f64>,
    #[serde(default)]
    pub t1: Option<f64>,
    /// Name shown for whoever said it.
    pub speaker: String,
    pub text: String,
}

/// A `.steno` file read and checked by [`read`].
#[derive(Debug, Clone, PartialEq)]
pub struct SharedFile {
    pub manifest: Manifest,
    /// The project of a `project` file; `None` for a `meeting` file.
    pub project: Option<SharedProject>,
    /// In the order of the manifest.
    pub meetings: Vec<SharedMeeting>,
}

/// Decodes a file sent in base64. Its size is checked before decoding: an oversized file is never
/// decoded in memory.
///
/// # Errors
///
/// Fails when the text is longer than the base64 of [`MAX_INPUT_BYTES`] or is not base64.
pub fn decode_base64(data: &str) -> Result<Vec<u8>> {
    inbound::bytes::decode_base64(data, MAX_INPUT_BYTES).map_err(|e| match inbound::refusal(&e) {
        Some(Refusal::TooLarge { .. }) => too_large(),
        _ => e,
    })
}

/// The path names a `.steno` file: its extension is `steno`, whatever the case.
#[must_use]
pub fn has_extension(path: &Path) -> bool {
    path.extension().is_some_and(|e| EXTENSIONS.iter().any(|ext| e.eq_ignore_ascii_case(ext)))
}

/// Reads the `.steno` file at `path` (a path the OS or the user gave: untrusted), with a bound
/// whatever size the file system reports: only a regular file named `*.steno` is opened (a folder,
/// a device or a pipe is refused before it is opened, so nothing blocks on it), at most
/// [`MAX_INPUT_BYTES`] are accepted and one more byte is read. Its content is not checked here:
/// [`unlock`] and [`read`] do it.
///
/// # Errors
///
/// Fails for a path without the `.steno` extension, one that is not a regular file, a file that
/// cannot be read, and a file over [`MAX_INPUT_BYTES`].
pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    if !has_extension(path) {
        bail!("ce fichier n'est pas un fichier Khairan");
    }
    if !std::fs::metadata(path).with_context(|| format!("impossible de lire {}", path.display()))?.is_file() {
        bail!("ce fichier n'est pas un fichier Khairan");
    }
    let file = std::fs::File::open(path).with_context(|| format!("impossible de lire {}", path.display()))?;
    // Checked again on the opened file: the path may have been replaced in between.
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        bail!("ce fichier n'est pas un fichier Khairan");
    }
    inbound::bytes::read_bounded(file, MAX_INPUT_BYTES as u64).map_err(|e| match inbound::refusal(&e) {
        Some(Refusal::TooLarge { .. }) => too_large(),
        _ => e.context(format!("impossible de lire {}", path.display())),
    })
}

/// The file is over [`MAX_FILE_BYTES`] (plain) or [`MAX_INPUT_BYTES`] (protected).
fn too_large() -> anyhow::Error {
    anyhow!("fichier Khairan trop volumineux (plus de {} Mo)", MAX_FILE_BYTES / 1024 / 1024)
}

/// The plain file (the zip) that `bytes` hold: `bytes` themselves when the file is not protected
/// (`password` is then not used), otherwise the file decrypted with `password` ([`crypt`]). What it
/// gives back is never a protected file again: [`read`] checks it as any plain file.
///
/// # Errors
///
/// For a protected file: [`PasswordRequired`] without a password, « mot de passe incorrect ou
/// fichier endommagé » when it does not open with this one, and the refusals of its header (size,
/// version, costs) and of the password's length.
pub fn unlock<'a>(bytes: &'a [u8], password: Option<&str>) -> Result<Cow<'a, [u8]>> {
    if !crypt::is_protected(bytes) {
        return Ok(Cow::Borrowed(bytes));
    }
    let plain = crypt::decrypt(bytes, password)?;
    if crypt::is_protected(&plain) {
        bail!("ce fichier n'est pas un fichier Khairan");
    }
    Ok(Cow::Owned(plain))
}

/// The plain file `plain` protected by `password` ([`crypt`]: a key derived with Argon2id and
/// [`crypt::KdfParams::EXPORT`], then XChaCha20-Poly1305).
///
/// # Errors
///
/// Fails for a password of fewer than [`crypt::MIN_PASSWORD_CHARS`] or more than
/// [`crypt::MAX_PASSWORD_CHARS`] characters, and when the system's random generator fails.
pub fn protect(plain: &[u8], password: &str) -> Result<Vec<u8>> {
    crypt::encrypt(plain, password)
}

/// Writes a `.steno` file: the manifest, the project of a `project` file, then each meeting.
pub fn write(manifest: &Manifest, project: Option<&SharedProject>, meetings: &[SharedMeeting]) -> Result<Vec<u8>> {
    write_each(manifest, project, meetings.iter().map(Ok), MAX_FILE_BYTES)
}

/// [`write`], one meeting at a time: `meetings` gives each one when the file gets to it, and it is
/// dropped once written, so a project of thousands of meetings is never whole in memory. Given up
/// as too large as soon as the file passes `max` bytes.
pub fn write_each<M: Borrow<SharedMeeting>>(
    manifest: &Manifest,
    project: Option<&SharedProject>,
    meetings: impl IntoIterator<Item = Result<M>>,
    max: usize,
) -> Result<Vec<u8>> {
    let written = Rc::new(Cell::new(0));
    let mut zip = zip::ZipWriter::new(Counted { data: Cursor::new(Vec::new()), written: written.clone() });
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut add = |name: String, json: Vec<u8>| -> Result<()> {
        zip.start_file(name, options)?;
        zip.write_all(&json)?;
        Ok(())
    };
    add("manifest.json".into(), serde_json::to_vec_pretty(manifest)?).context("écriture du fichier Khairan")?;
    if let Some(p) = project {
        add("project.json".into(), serde_json::to_vec_pretty(p)?).context("écriture du fichier Khairan")?;
    }
    for m in meetings {
        let m = m?;
        let m: &SharedMeeting = m.borrow();
        add(format!("meetings/{}.json", m.share_id), serde_json::to_vec(m)?).context("écriture du fichier Khairan")?;
        if written.get() > max {
            return Err(too_large());
        }
    }
    Ok(zip.finish().context("écriture du fichier Khairan")?.data.into_inner())
}

/// The file being written, and how far it got (the zip writer does not say).
struct Counted {
    data: Cursor<Vec<u8>>,
    written: Rc<Cell<usize>>,
}

impl Write for Counted {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.data.write(buf)?;
        self.written.set(self.data.get_ref().len());
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Seek for Counted {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.data.seek(pos)
    }
}

/// Reads and checks a `.steno` file (untrusted input): see the module's documentation.
///
/// # Errors
///
/// Fails when the bytes are not a Khairan file, when it comes from a newer version of Khairan or holds
/// another kind of content, when it is too large (as is or once decompressed) or has too many
/// entries, when a meeting it lists is missing or listed twice, when a `project` file has no
/// `project.json`, and when one of the fields is invalid.
pub fn read(bytes: &[u8]) -> Result<SharedFile> {
    read_at(bytes, jiff::Timestamp::now())
}

/// [`read`] without keeping what is read: the same refusals, one meeting in memory at a time. What
/// a file just written is checked with.
///
/// # Errors
///
/// As [`read`].
pub fn check(bytes: &[u8]) -> Result<()> {
    read_each(bytes, jiff::Timestamp::now(), &mut |_| {}).0.map(drop)
}

/// [`read`], `now` being the current time (an export date further than [`MAX_CLOCK_AHEAD`] after
/// it is refused).
pub(crate) fn read_at(bytes: &[u8], now: jiff::Timestamp) -> Result<SharedFile> {
    read_counted(bytes, now).0
}

/// [`read_at`], and the bytes its reading decompressed, whether it succeeded or not: an archive of
/// `.steno` files ([`archive`]) bounds what all of its files decompress.
pub(crate) fn read_counted(bytes: &[u8], now: jiff::Timestamp) -> (Result<SharedFile>, u64) {
    let mut meetings = vec![];
    let (file, unzipped) = read_each(bytes, now, &mut |m| meetings.push(m));
    (file.map(|(manifest, project)| SharedFile { manifest, project, meetings }), unzipped)
}

/// The manifest and the project of a file, each meeting going to `meeting` once read and checked,
/// and the bytes decompressed.
fn read_each(
    bytes: &[u8],
    now: jiff::Timestamp,
    meeting: &mut dyn FnMut(SharedMeeting),
) -> (Result<(Manifest, Option<SharedProject>)>, u64) {
    if bytes.len() > MAX_FILE_BYTES {
        return (Err(too_large()), 0);
    }
    let limits = Limits { max_entries: MAX_ENTRIES, max_total_unzipped: MAX_UNZIPPED_BYTES, max_entry: MAX_UNZIPPED_BYTES };
    let mut zip = match inbound::zip::open(bytes, limits, NotZip::Refuse) {
        Ok(Some(zip)) => zip,
        Ok(None) => return (Err(anyhow!("ce fichier n'est pas un fichier Khairan")), 0),
        Err(e) => return (Err(archive_refused(e)), 0),
    };
    let file = read_entries(&mut zip, now, meeting);
    (file, zip.unzipped())
}

/// The content of a `.steno` file opened by [`read_each`], checked.
fn read_entries(
    zip: &mut inbound::zip::InMemory<'_>,
    now: jiff::Timestamp,
    meeting: &mut dyn FnMut(SharedMeeting),
) -> Result<(Manifest, Option<SharedProject>)> {
    let Some(raw) = entry(zip, "manifest.json", MAX_MANIFEST_BYTES)? else {
        bail!("ce fichier n'est pas un fichier Khairan");
    };
    // Format, version and kind first: another program's `manifest.json`, or a newer Khairan's,
    // is told apart from a damaged file.
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&raw) else {
        bail!("ce fichier n'est pas un fichier Khairan");
    };
    if value.get("format").and_then(serde_json::Value::as_str) != Some(FORMAT) {
        bail!("ce fichier n'est pas un fichier Khairan");
    }
    let Some(version) = value.get("version").and_then(serde_json::Value::as_u64).filter(|v| *v >= 1) else {
        bail!("ce fichier n'est pas un fichier Khairan");
    };
    inbound::version::check_format_version(version, VERSION)?;
    if !matches!(value.get("kind").and_then(serde_json::Value::as_str), Some(KIND_MEETING | KIND_PROJECT)) {
        bail!("ce type de fichier Khairan n'est pas encore pris en charge");
    }
    let manifest = checked_manifest(serde_json::from_value(value).map_err(|e| unreadable("manifest.json", e))?, now)?;
    let project = if manifest.kind == KIND_PROJECT {
        let raw = entry(zip, "project.json", MAX_PROJECT_BYTES)?.ok_or_else(|| invalid("project.json absent".into()))?;
        let p: SharedProject = serde_json::from_slice(&raw).map_err(|e| unreadable("project.json", e))?;
        Some(checked_project(p)?)
    } else {
        None
    };
    for id in &manifest.meetings {
        let name = format!("meetings/{id}.json");
        let raw = entry(zip, &name, MAX_UNZIPPED_BYTES)?.ok_or_else(|| invalid(format!("réunion {id} absente")))?;
        let m: SharedMeeting = serde_json::from_slice(&raw).map_err(|e| unreadable(&name, e))?;
        let m = checked_meeting(m, now)?;
        if m.share_id != *id {
            return Err(invalid("identifiant de partage invalide".into()));
        }
        meeting(m);
    }
    Ok((manifest, project))
}

/// Content of the entry `name`, decompressed up to `limit` bytes within what is left of the bytes
/// the whole read may decompress; `None` when the archive has no such entry.
fn entry(zip: &mut inbound::zip::InMemory<'_>, name: &str, limit: u64) -> Result<Option<Vec<u8>>> {
    zip.entry(name, limit).map_err(|e| if inbound::refusal(&e).is_some() { archive_refused(e) } else { unreadable(name, e) })
}

/// A refusal of the archive reader, worded for a `.steno` file.
fn archive_refused(e: anyhow::Error) -> anyhow::Error {
    match inbound::refusal(&e) {
        Some(Refusal::NotZip) => anyhow!("ce fichier n'est pas un fichier Khairan"),
        Some(Refusal::TooManyEntries { count }) => anyhow!("fichier Khairan trop complexe ({count} fichiers internes)"),
        Some(Refusal::TooLarge { max }) => {
            anyhow!("fichier Khairan trop volumineux une fois décompressé (plus de {} Mo)", max.div_ceil(1024 * 1024))
        }
        None => e,
    }
}

fn invalid(detail: String) -> anyhow::Error {
    anyhow!("fichier Khairan invalide : {detail}")
}

/// A field check's refusal (it names the field), as an invalid file.
fn bad_field(e: anyhow::Error) -> anyhow::Error {
    invalid(e.to_string())
}

/// The entry `name` cannot be read or decoded. The cause may quote the file (a value of the wrong
/// type): it is cut short and kept on one line.
fn unreadable(name: &str, cause: impl std::fmt::Display) -> anyhow::Error {
    invalid(format!("contenu de {name} illisible ({})", inbound::text::single_line(&cause.to_string(), 300)))
}

/// The manifest with its fields checked: a `meeting` file lists exactly one meeting, a `project`
/// file at most [`MAX_PROJECT_MEETINGS`] (none is valid: a project shared with its template only),
/// each one once.
fn checked_manifest(mut m: Manifest, now: jiff::Timestamp) -> Result<Manifest> {
    count("meetings", m.meetings.len(), MAX_PROJECT_MEETINGS)?;
    m.meetings = m.meetings.iter().map(|id| share_id(id)).collect::<Result<_>>()?;
    if m.kind == KIND_MEETING && m.meetings.len() != 1 {
        return Err(invalid("un fichier de réunion contient une seule réunion".into()));
    }
    let mut seen = std::collections::HashSet::new();
    if let Some(twice) = m.meetings.iter().find(|id| !seen.insert(id.as_str())) {
        return Err(invalid(format!("réunion {twice} listée deux fois")));
    }
    let exported = inbound::date::rfc3339("exported_at", &m.exported_at).map_err(bad_field)?;
    // An export dated in the future would look newer than every later export of the meeting, and
    // keep them from updating it. A day of margin for clocks that drift.
    inbound::date::not_after("exported_at", exported, now, MAX_CLOCK_AHEAD)
        .map_err(|_too_late| invalid("date d'export dans le futur".into()))?;
    m.exported_at = exported.to_string();
    m.app_version = line("app_version", &m.app_version, MAX_NAME)?;
    m.sender = opt_line("sender", m.sender, MAX_NAME)?;
    Ok(m)
}

/// `project.json` with every field checked: a UUID share id, a name on one line of at most 120
/// characters (as a project created by hand) and not empty, a base context of at most 60,000
/// characters (its limit) rid of control characters, the other texts on one line of at most 200
/// characters. What they mean (format, language, correlation, retention, agent) is narrowed when a
/// project is made of them, never trusted here.
fn checked_project(p: SharedProject) -> Result<SharedProject> {
    let share_id = share_id(&p.share_id)?;
    let t = p.template;
    let name = line("name", &t.name, MAX_PROJECT_NAME_CHARS)?;
    if name.is_empty() {
        return Err(invalid("nom du projet vide".into()));
    }
    let choice = |c: TierChoice| -> Result<TierChoice> {
        Ok(TierChoice {
            agent: line("agent", &c.agent, MAX_NAME)?,
            model: line("model", &c.model, MAX_NAME)?,
            effort: line("effort", &c.effort, MAX_NAME)?,
        })
    };
    let agent = match t.agent {
        Some(a) => Some(TierChoices { search: choice(a.search)?, summary: choice(a.summary)?, quick: choice(a.quick)? }),
        None => None,
    };
    Ok(SharedProject {
        share_id,
        template: ProjectTemplate {
            name,
            context: inbound::text::checked_block("context", &t.context, Max::Chars(MAX_CONTEXT_CHARS)).map_err(bad_field)?,
            template: opt_line("template", t.template, MAX_NAME)?,
            language: opt_line("language", t.language, MAX_NAME)?,
            correlation: opt_line("correlation", t.correlation, MAX_NAME)?,
            confidential: t.confidential,
            retention_days: t.retention_days,
            agent,
        },
    })
}

/// The meeting with every field checked, its single-line fields cleaned and its multi-line texts
/// rid of control characters. `now`: the reader's clock (an action's check may not be dated more
/// than [`MAX_CLOCK_AHEAD`] after it).
fn checked_meeting(m: SharedMeeting, now: jiff::Timestamp) -> Result<SharedMeeting> {
    count("refs", m.refs.len(), MAX_REFS)?;
    count("decisions", m.decisions.len(), MAX_ITEMS)?;
    count("actions", m.actions.len(), MAX_ITEMS)?;
    count("speakers", m.speakers.len(), MAX_PEOPLE)?;
    count("participants", m.participants.len(), MAX_PEOPLE)?;
    count("segments", m.segments.len(), MAX_SEGMENTS)?;
    count("notes", m.notes.len(), MAX_SHARED_NOTES)?;
    count("chapters", m.chapters.len(), MAX_CHAPTERS)?;
    count("tags", m.tags.len(), MAX_FILE_TAGS)?;
    let summary = match m.summary {
        Some(s) => Some(SharedSummary {
            markdown: inbound::text::checked_block("summary", &s.markdown, Max::Bytes(MAX_SUMMARY_BYTES)).map_err(bad_field)?,
            provider: opt_line("provider", s.provider, MAX_NAME)?,
            model: opt_line("model", s.model, MAX_NAME)?,
        }),
        None => None,
    };
    let mut refs = vec![];
    for r in m.refs {
        refs.push(SharedRef {
            kind: opt_line("refs.kind", r.kind, MAX_REF_KEY)?,
            reference: opt_line("refs.ref", r.reference, MAX_REF_KEY)?,
            title: opt_line("refs.title", r.title, MAX_REF_TITLE)?,
            url: link("refs", &r.url)?,
            verified: r.verified,
            note: opt_line("refs.note", r.note, MAX_NOTE)?,
        });
    }
    let mut decisions = vec![];
    for d in m.decisions {
        let text = line("decision", &d.text, MAX_ITEM_TEXT)?;
        if !text.is_empty() {
            decisions.push(SharedDecision { text });
        }
    }
    let mut actions = vec![];
    for a in m.actions {
        let text = line("action", &a.text, MAX_ITEM_TEXT)?;
        if text.is_empty() {
            continue;
        }
        actions.push(SharedAction {
            owner: opt_line("owner", a.owner, MAX_NAME)?,
            text,
            due: opt_line("due", a.due, MAX_NAME)?,
            status: if a.status == "done" { "done".into() } else { "open".into() },
            check: a.check.map(|c| checked_check(c, now)).transpose()?,
        });
    }
    let mut speakers = vec![];
    for s in m.speakers {
        let label = line("speaker", &s.label, MAX_NAME)?;
        let display_name = line("speaker", &s.display_name, MAX_NAME)?;
        if !label.is_empty() && !display_name.is_empty() {
            speakers.push(SharedSpeaker { label, display_name });
        }
    }
    let mut participants = vec![];
    for p in m.participants {
        let name = line("participant", &p.name, MAX_NAME)?;
        if !name.is_empty() {
            participants.push(SharedParticipant { name });
        }
    }
    let mut segments = vec![];
    for s in m.segments {
        let text = inbound::text::checked_block("segment", &s.text, Max::Chars(MAX_SEGMENT_TEXT)).map_err(bad_field)?;
        let speaker = line("speaker", &s.speaker, MAX_NAME)?;
        offsets(s.t0, s.t1)?;
        segments.push(SharedSegment {
            ts: date(&s.ts, "segments")?,
            t0: s.t0,
            t1: s.t1,
            // Without a name: one of "them", as an unnamed voice of the call.
            speaker: if speaker.is_empty() { "Eux".into() } else { speaker },
            text,
        });
    }
    let mut notes = vec![];
    for n in m.notes {
        let text = inbound::text::checked_block("note", &n.text, Max::Chars(MAX_NOTE_TEXT)).map_err(bad_field)?;
        let kind = if n.kind == NOTE_MARK { NOTE_MARK } else { NOTE_TEXT };
        if n.at_s.is_some_and(|t| !t.is_finite() || t < 0.0) {
            return Err(invalid("horodatage invalide dans notes".into()));
        }
        if kind == NOTE_TEXT && text.trim().is_empty() {
            continue;
        }
        notes.push(SharedNote { ts: date(&n.ts, "notes")?, at_s: n.at_s, kind: kind.into(), text });
    }
    let mut chapters = vec![];
    for c in m.chapters {
        if c.segment >= segments.len() {
            return Err(invalid("chapitre hors de la transcription".into()));
        }
        let title = line("chapters.title", &c.title, MAX_CHAPTER_TITLE)?;
        if !title.is_empty() {
            chapters.push(SharedChapter { segment: c.segment, title });
        }
    }
    let started = inbound::date::rfc3339("started_at", &m.started_at).map_err(bad_field)?;
    let ended = m.ended_at.as_deref().map(|t| inbound::date::rfc3339("ended_at", t)).transpose().map_err(bad_field)?;
    if let Some(end) = ended {
        inbound::date::not_after("started_at", started, end, jiff::SignedDuration::ZERO)
            .map_err(|_before_start| invalid("fin de réunion avant son début".into()))?;
    }
    Ok(SharedMeeting {
        share_id: share_id(&m.share_id)?,
        title: line("title", &m.title, MAX_TITLE)?,
        // Kept as written.
        started_at: m.started_at,
        ended_at: m.ended_at,
        call_app: opt_line("call_app", m.call_app, MAX_NAME)?,
        summary,
        refs,
        decisions,
        actions,
        speakers,
        participants,
        segments,
        notes,
        chapters,
        tags: inbound::tags::from_file(&m.tags),
    })
}

/// An action's check: a known status, its evidence on one line, an https link or none, and a time
/// at most [`MAX_CLOCK_AHEAD`] after the reader's clock (kept as written).
fn checked_check(c: SharedCheck, now: jiff::Timestamp) -> Result<SharedCheck> {
    if !CHECK_STATUSES.contains(&c.status.as_str()) {
        return Err(invalid("statut inconnu dans check".into()));
    }
    let at = inbound::date::rfc3339("check.checked_at", &c.checked_at).map_err(bad_field)?;
    inbound::date::not_after("check.checked_at", at, now, MAX_CLOCK_AHEAD).map_err(bad_field)?;
    Ok(SharedCheck {
        status: c.status,
        evidence: opt_line("check.evidence", c.evidence, MAX_NOTE)?,
        url: c.url.map(|u| link("check", &u)).transpose()?,
        checked_at: c.checked_at,
    })
}

/// An https link of at most [`MAX_URL`] bytes, trimmed (`inbound::url::checked_url`); any other
/// link is refused.
fn link(field: &str, url: &str) -> Result<String> {
    inbound::url::checked_url(url, MAX_URL, LINK_SCHEMES).ok_or_else(|| invalid(format!("lien invalide dans {field}")))
}

/// A share id: a UUID, written in its usual lowercase form.
fn share_id(id: &str) -> Result<String> {
    uuid::Uuid::parse_str(id).map(|u| u.hyphenated().to_string()).map_err(|_not_a_uuid| invalid("identifiant de partage invalide".into()))
}

/// An RFC 3339 time, kept as written.
fn date(t: &str, field: &str) -> Result<String> {
    inbound::date::rfc3339(field, t).map(|_| t.to_string()).map_err(bad_field)
}

/// Offsets of a sentence in the recording (seconds): each one absent, or finite and not negative,
/// and the end not before the start.
fn offsets(t0: Option<f64>, t1: Option<f64>) -> Result<()> {
    let valid = |t: Option<f64>| t.is_none_or(|t| t.is_finite() && t >= 0.0);
    if !valid(t0) || !valid(t1) || matches!((t0, t1), (Some(start), Some(end)) if end < start) {
        return Err(invalid("horodatage invalide dans segments".into()));
    }
    Ok(())
}

fn count(field: &str, len: usize, max: usize) -> Result<()> {
    inbound::list::checked_len(field, len, max).map_err(bad_field)
}

/// A single-line field: at most `max` characters, on one line, without control characters, trimmed.
fn line(field: &str, s: &str, max: usize) -> Result<String> {
    inbound::text::checked_line(field, s, max).map_err(bad_field)
}

/// [`line`] for an optional field; an empty one is left out.
fn opt_line(field: &str, s: Option<String>, max: usize) -> Result<Option<String>> {
    Ok(s.map(|s| line(field, &s, max)).transpose()?.filter(|s| !s.is_empty()))
}

// Bounded lists (`inbound::list::bounded`), each with its limit.

fn listed_meetings<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    bounded(d, MAX_PROJECT_MEETINGS)
}

fn references<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    bounded(d, MAX_REFS)
}

fn items<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    bounded(d, MAX_ITEMS)
}

fn people<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    bounded(d, MAX_PEOPLE)
}

fn segments<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    bounded(d, MAX_SEGMENTS)
}

fn shared_notes<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    bounded(d, MAX_SHARED_NOTES)
}

fn shared_chapters<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    bounded(d, MAX_CHAPTERS)
}

fn shared_tags<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    bounded(d, MAX_FILE_TAGS)
}

/// What the tests of `khairan-core` reach for, not part of the interface (feature `test-hooks`).
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub mod testing {
    use super::*;

    pub use crate::archive::testing::{BOUNDS, Bounds, Entry, MAX_ARCHIVE_ENTRIES, open_within, read_within};
    pub use crate::crypt::testing::{HEADER_LEN, KdfParams, OVERHEAD, encrypt_with};

    pub const MAX_ENTRIES: usize = super::MAX_ENTRIES;
    pub const MAX_UNZIPPED_BYTES: u64 = super::MAX_UNZIPPED_BYTES;
    pub const MAX_MANIFEST_BYTES: u64 = super::MAX_MANIFEST_BYTES;
    pub const MAX_ITEMS: usize = super::MAX_ITEMS;

    pub fn offsets(t0: Option<f64>, t1: Option<f64>) -> Result<()> {
        super::offsets(t0, t1)
    }

    pub fn read_at(bytes: &[u8], now: jiff::Timestamp) -> Result<SharedFile> {
        super::read_at(bytes, now)
    }

    pub fn read_counted(bytes: &[u8], now: jiff::Timestamp) -> (Result<SharedFile>, u64) {
        super::read_counted(bytes, now)
    }
}
