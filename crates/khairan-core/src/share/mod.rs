//! The app's side of `.khairan` files (issue #539): what its API answers about them and what its
//! database does with them. The format itself (reading, writing, checks, passwords, archives) is
//! `khairan-format`, re-exported here. Khairan only writes and reads the file; the user passes it on
//! as they like, nothing is sent anywhere.
//!
//! A `meeting` file may also be merged into one of the recipient's meetings instead of becoming a
//! new one (`merge` holds the rules of what the meeting already has).

pub mod archive;
#[cfg(test)]
mod archive_tests;
pub mod crypt;
pub(crate) mod merge;
#[cfg(test)]
mod merge_tests;
#[cfg(test)]
mod project_tests;
#[cfg(test)]
mod tests;

use crate::model::{Meeting, Project};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::borrow::{Borrow, Cow};
use std::path::Path;

pub use crypt::{Password, PasswordRequired, WrongPassword};
pub(crate) use khairan_format::limits::{
    LINK_SCHEMES, MAX_CHAPTER_TITLE, MAX_CHAPTERS, MAX_ITEM_TEXT, MAX_NAME, MAX_NOTE, MAX_NOTE_TEXT, MAX_PEOPLE, MAX_REF_KEY,
    MAX_REF_TITLE, MAX_REFS, MAX_SEGMENT_TEXT, MAX_SEGMENTS, MAX_SUMMARY_BYTES, MAX_TITLE, MAX_URL,
};
pub use khairan_format::limits::{MAX_FILE_BYTES, MAX_INPUT_BYTES, MAX_PROJECT_MEETINGS};
pub use khairan_format::{
    EXTENSION, EXTENSIONS, FORMAT, KIND_MEETING, KIND_PROJECT, LEGACY_EXTENSION, Manifest, SharedAction, SharedChapter, SharedCheck,
    SharedDecision, SharedFile, SharedMeeting, SharedNote, SharedParticipant, SharedProject, SharedRef, SharedSegment, SharedSpeaker,
    SharedSummary, VERSION, has_extension,
};

/// How far after the reader's clock an export date, or the date of an action's check, may be.
pub(crate) const MAX_CLOCK_AHEAD: jiff::SignedDuration = jiff::SignedDuration::from_secs(khairan_format::limits::MAX_CLOCK_AHEAD_SECONDS);

#[cfg(test)]
use crate::inbound::list::bounded;
#[cfg(test)]
pub(crate) use khairan_format::testing::{MAX_ENTRIES, MAX_ITEMS, MAX_MANIFEST_BYTES, MAX_UNZIPPED_BYTES, offsets, read_at, read_counted};
#[cfg(test)]
use std::io::Cursor;

/// A refusal of the format, as the app tells it apart: [`PasswordRequired`] and [`WrongPassword`]
/// are found behind the error, and the message is the format's.
pub(crate) fn refused(e: khairan_format::Error) -> anyhow::Error {
    match e.kind() {
        khairan_format::ErrorKind::PasswordRequired => PasswordRequired.into(),
        khairan_format::ErrorKind::WrongPassword => WrongPassword.into(),
        _ => e.into(),
    }
}

/// Reads and checks a file (untrusted input): `khairan_format::read`.
///
/// # Errors
///
/// As there.
pub fn read(bytes: &[u8]) -> Result<SharedFile> {
    khairan_format::read(bytes).map_err(refused)
}

/// The plain file that `bytes` hold: `khairan_format::unlock`.
///
/// # Errors
///
/// [`PasswordRequired`] without a password, [`WrongPassword`] when the file does not open with this
/// one, and the refusals of its header and of the password's length.
pub fn unlock<'a>(bytes: &'a [u8], password: Option<&str>) -> Result<Cow<'a, [u8]>> {
    khairan_format::unlock(bytes, password).map_err(refused)
}

/// The plain file `plain` protected by `password`: `khairan_format::protect`.
///
/// # Errors
///
/// As there.
pub fn protect(plain: &[u8], password: &str) -> Result<Vec<u8>> {
    khairan_format::protect(plain, password).map_err(refused)
}

/// Decodes a file sent in base64: `khairan_format::decode_base64`.
///
/// # Errors
///
/// As there.
pub fn decode_base64(data: &str) -> Result<Vec<u8>> {
    khairan_format::decode_base64(data).map_err(refused)
}

/// Reads the file at `path`, with a bound: `khairan_format::read_file`.
///
/// # Errors
///
/// As there.
pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    khairan_format::read_file(path).map_err(refused)
}

/// `khairan_format::check`.
pub(crate) fn check(bytes: &[u8]) -> Result<()> {
    khairan_format::check(bytes).map_err(refused)
}

/// `khairan_format::write`.
pub(crate) fn write(manifest: &Manifest, project: Option<&SharedProject>, meetings: &[SharedMeeting]) -> Result<Vec<u8>> {
    khairan_format::write(manifest, project, meetings).map_err(refused)
}

/// `khairan_format::write_each`.
pub(crate) fn write_each<M: Borrow<SharedMeeting>>(
    manifest: &Manifest,
    project: Option<&SharedProject>,
    meetings: impl IntoIterator<Item = Result<M>>,
    max: usize,
) -> Result<Vec<u8>> {
    khairan_format::write_each(manifest, project, meetings, max)
}

/// What a `.steno` file holds (`inspect_meeting_file`), of either kind: nothing is written.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharePreview {
    /// [`KIND_MEETING`] or [`KIND_PROJECT`].
    pub kind: String,
    pub sender: Option<String>,
    pub exported_at: String,
    pub transcript: bool,
    pub meetings: Vec<SharedMeetingPreview>,
    /// A `meeting` file: the local meeting it already is (the user's own or one imported before),
    /// if any. Always `None` for a `project` file (each meeting says it).
    pub existing: Option<ExistingMeeting>,
    /// A `project` file: its project, and the local project it already is; `None` for a `meeting`
    /// file.
    pub project: Option<SharedProjectPreview>,
    /// A `meeting` file that is not here yet: the user's meetings that took place at the same time,
    /// where it may be merged (the longest overlap first, at most 5). Empty otherwise.
    #[serde(default)]
    pub merge_candidates: Vec<MergeCandidate>,
}

/// A meeting of the user's that took place while the file's meeting did (`SharePreview::merge_candidates`):
/// neither planned nor being listened to.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MergeCandidate {
    pub meeting_id: String,
    pub title: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    /// Whole seconds both meetings lasted at the same time (more than 0).
    pub overlap_seconds: u64,
    pub confidential: bool,
}

/// A `meeting` file merged into one of the user's meetings (`merge_meeting_file`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MergeOutcome {
    /// The meeting merged into: it keeps its id, title, project and confidentiality.
    pub meeting_id: String,
    /// Sentences of the file added to its transcript.
    pub sentences_added: usize,
    /// Sentences of the file it already had (left out: its own are kept).
    pub sentences_skipped_as_duplicates: usize,
    pub actions_added: usize,
    pub decisions_added: usize,
    /// Links of the summary added.
    pub refs_added: usize,
    /// A new summary was queued, as « Régénérer » queues one: only when sentences, actions or
    /// decisions were added, and for a confidential meeting only when the local AI writes it.
    pub summary_queued: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedMeetingPreview {
    pub share_id: String,
    pub title: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub segments: usize,
    pub decisions: usize,
    pub actions: usize,
    /// References of the summary.
    pub refs: usize,
    /// The local meeting it already is (the user's own or one imported before), if any.
    pub existing: Option<ExistingMeeting>,
}

/// The project of a `project` file, as previewed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SharedProjectPreview {
    pub share_id: String,
    pub name: String,
    /// The local project that has this share id (imported before from a file of the same project,
    /// or the user's own), if any: where the meetings go by default.
    pub existing: Option<ExistingProject>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExistingProject {
    pub project_id: i64,
    pub name: String,
    /// An archived project takes no meeting: the import then needs another target.
    pub archived: bool,
}

/// A `.steno` file read from a path (`open_meeting_file`): its content, so that the import uses
/// exactly what was previewed, and what it holds.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OpenedFile {
    /// The file as read, in base64 (what `import_meeting_file` takes).
    pub data: String,
    pub preview: SharePreview,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExistingMeeting {
    pub meeting_id: String,
    /// The file is a newer export of a meeting imported (or merged) before: importing it with
    /// `update` replaces its content, or merges its new content when it was merged.
    pub newer: bool,
    /// Sender named by the file it was imported from (`None` for the user's own meeting or a file
    /// without one), to show next to the new file's before the user agrees to an update. A name is
    /// free text: it is informative only and proves nothing about who wrote either file.
    pub from: Option<String>,
    /// The file was merged into this meeting (`merge_meeting_file`): an update merges the new
    /// content of a newer export, never replaces anything.
    #[serde(default)]
    pub merged: bool,
}

/// How to import a `.steno` file (`import_meeting_file`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportOptions {
    /// Project the new meeting joins (refused when it does not exist or is archived).
    pub project_id: Option<i64>,
    /// The new meeting is confidential (it also is in a confidential project).
    pub confidential: bool,
    /// A newer export of a meeting imported before replaces its content.
    pub update: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ImportStatus {
    /// A new meeting.
    Created,
    /// Already there (the user's own meeting, or imported before and not newer, or `update` not
    /// asked): nothing was written.
    Existing,
    /// A meeting imported before got the content of this newer export (or, when the file was merged
    /// into it, or it took in a merge, the new content of this newer export was merged into it).
    Updated,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportOutcome {
    pub meeting_id: String,
    pub status: ImportStatus,
}

/// Where the meetings of a `project` file go (`import_project_file`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ProjectTarget {
    /// A new project, made of the file's template once narrowed (as `import_project` does).
    #[default]
    New,
    /// An existing project (refused when it does not exist or is archived), whose settings stay as
    /// they are: the file's template is not used.
    Existing(i64),
}

/// How to import a `project` file (`import_project_file`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectImportOptions {
    pub target: ProjectTarget,
    /// The new project (with [`ProjectTarget::New`]) and the new meetings are confidential.
    pub confidential: bool,
    /// A newer export of a meeting imported before replaces its content, as for a `meeting` file.
    pub update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectImportOutcome {
    pub project_id: i64,
    /// The project was created by this import ([`ProjectTarget::New`]).
    pub project_created: bool,
    /// Each meeting of the file, in its order.
    pub meetings: Vec<ImportOutcome>,
}

/// Why a meeting of a project is left out of its file.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LeftOutReason {
    /// A confidential meeting is never shared.
    Confidential,
    /// A meeting being listened to has not ended.
    Live,
}

/// A meeting of a project left out of its file, named to the sender before the file is written.
/// Planned meetings have not taken place: they are neither in the file nor listed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LeftOutMeeting {
    pub meeting_id: String,
    pub title: Option<String>,
    pub started_at: String,
    pub reason: LeftOutReason,
}

/// What a project's file would hold now (`preview_project_file`): nothing is written.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectFilePreview {
    /// Meetings that would be in the file.
    pub meetings: usize,
    pub left_out: Vec<LeftOutMeeting>,
}

/// A project's `.steno` file (`export_project_file`) and the meetings left out of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFileExport {
    pub bytes: Vec<u8>,
    pub left_out: Vec<LeftOutMeeting>,
}

/// [`ProjectFileExport`] as the API answers it: the file in base64.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EncodedProjectFile {
    pub data: String,
    pub left_out: Vec<LeftOutMeeting>,
}

impl ProjectFileExport {
    /// The file in base64 ([`encode_base64`]).
    #[must_use]
    pub fn encoded(self) -> EncodedProjectFile {
        EncodedProjectFile { data: encode_base64(&self.bytes), left_out: self.left_out }
    }
}

/// Name proposed for a meeting's file: `<meeting id>.steno`.
#[must_use]
pub fn file_name(meeting: &Meeting) -> String {
    format!("{}.{EXTENSION}", meeting.id)
}

/// Name proposed for a project's file: its name in lowercase ASCII words joined by `-`
/// (`refonte-du-site.steno`), `projet-<id>.steno` for a name without a letter or a digit.
#[must_use]
pub fn project_file_name(project: &Project) -> String {
    let slug = crate::text::slugify(&project.name);
    if slug.is_empty() { format!("projet-{}.{EXTENSION}", project.id) } else { format!("{slug}.{EXTENSION}") }
}

/// The file's content in base64 (API answer).
#[must_use]
pub fn encode_base64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(test)]
mod format_tests {
    /// `khairan-format` reads the statuses of a check without the core's type.
    #[test]
    fn the_format_knows_every_check_status() {
        assert_eq!(crate::model::CheckStatus::ALL.map(crate::model::CheckStatus::as_str), khairan_format::limits::CHECK_STATUSES);
    }
}
