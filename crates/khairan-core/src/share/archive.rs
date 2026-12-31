//! Archives of `.khairan` files, the app's side: what is selected, what is left out and what its
//! API answers. The archive itself is `khairan_format::archive`, re-exported here.

use super::{ImportOutcome, LeftOutMeeting, ProjectImportOutcome, SharePreview};
use serde::Serialize;

pub use khairan_format::archive::{
    ARCHIVE_EXTENSION, MAX_ARCHIVE_BYTES, MAX_ARCHIVE_CONTENT, MAX_ARCHIVE_FILES, MAX_ARCHIVE_UNZIPPED, has_archive_extension,
};
pub(crate) use khairan_format::archive::{Writer, open};

#[cfg(test)]
pub(crate) use khairan_format::testing::{BOUNDS, Bounds, MAX_ARCHIVE_ENTRIES, open_within, read_within};

/// Decodes an archive sent in base64: `khairan_format::archive::decode_base64`.
///
/// # Errors
///
/// As there.
pub fn decode_base64(data: &str) -> anyhow::Result<Vec<u8>> {
    khairan_format::archive::decode_base64(data).map_err(super::refused)
}

/// Reads the archive at `path`, with a bound: `khairan_format::archive::read_file`.
///
/// # Errors
///
/// As there.
pub fn read_file(path: &std::path::Path) -> anyhow::Result<Vec<u8>> {
    khairan_format::archive::read_file(path).map_err(super::refused)
}

/// The items shared in one archive: meetings (one file each), or projects (one file each, with
/// their meetings), by id, as checked in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Meetings(Vec<String>),
    Projects(Vec<i64>),
}

/// The id of a selected item: a meeting's (text) or a project's (number).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum SelectedId {
    Meeting(String),
    Project(i64),
}

/// Why a selected item is left out of the archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionLeftOutReason {
    /// A confidential meeting (a meeting of a confidential project is) or project is never shared.
    Confidential,
    /// A meeting that has not taken place yet.
    Planned,
    /// A meeting being listened to has not ended.
    Live,
    /// No such meeting or project: an unknown id, or one deleted in the meantime.
    NotFound,
}

/// A selected item left out of the archive, named to the sender before it is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectionLeftOut {
    pub id: SelectedId,
    /// The meeting's title or the project's name; `None` for a meeting without a title, or an item
    /// not found.
    pub title: Option<String>,
    pub reason: SelectionLeftOutReason,
}

/// What sharing a selection does: before the archive is written (`preview_share_selection`, nothing
/// written), or once it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SelectionShare {
    /// `.steno` files in the archive: one per meeting, or per project.
    pub files: usize,
    /// Selected items left out, in the order given.
    pub left_out: Vec<SelectionLeftOut>,
    /// Projects only: their meetings left out of their files (confidential, being listened to), as
    /// for a project shared alone.
    pub meetings_left_out: Vec<LeftOutMeeting>,
}

/// An archive of a selection (`export_selection_archive`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionArchive {
    pub bytes: Vec<u8>,
    /// Name proposed for it (`steno-reunions-<date>.zip`, `steno-projets-<date>.zip`).
    pub name: String,
    pub share: SelectionShare,
}

/// [`SelectionArchive`] as the API answers it: the archive in base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EncodedSelectionArchive {
    pub data: String,
    pub name: String,
    #[serde(flatten)]
    pub share: SelectionShare,
}

impl SelectionArchive {
    /// The archive in base64 ([`super::encode_base64`]).
    #[must_use]
    pub fn encoded(self) -> EncodedSelectionArchive {
        EncodedSelectionArchive { data: super::encode_base64(&self.bytes), name: self.name, share: self.share }
    }
}

/// An archive saved by the app (`save_selection_archive`): where, and what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SavedSelectionArchive {
    pub path: String,
    #[serde(flatten)]
    pub share: SelectionShare,
}

/// What an archive of `.steno` files holds (`inspect_archive`): nothing is written.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArchivePreview {
    /// Each `.steno` file of the archive, in its order.
    pub files: Vec<ArchiveFilePreview>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArchiveFilePreview {
    /// Its file name in the archive (on one line, cut).
    pub name: String,
    /// What it holds, as `inspect_meeting_file` says it (without merge candidates: an archive is not
    /// merged); `None` when it cannot be read.
    pub preview: Option<SharePreview>,
    /// Why it cannot be read, in the interface's language; `None` when it is read.
    pub error: Option<String>,
}

/// What importing an archive did (`import_archive`), file by file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArchiveImportOutcome {
    /// Each `.steno` file of the archive, in its order.
    pub files: Vec<ArchiveFileOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArchiveFileOutcome {
    pub name: String,
    /// A meeting file: what its import did.
    pub meeting: Option<ImportOutcome>,
    /// A project file: what its import did.
    pub project: Option<ProjectImportOutcome>,
    /// Why it was not imported (it cannot be read, or its import failed: nothing of it was written),
    /// in the interface's language.
    pub error: Option<String>,
}
