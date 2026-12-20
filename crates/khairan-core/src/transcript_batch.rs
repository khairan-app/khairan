//! Import of many transcripts at once (`docs/contracts.md` §5 and §9, "Transcript batches", issue
//! #1050): a folder of transcript files (the Markdown or text files a Granola exporter writes, or
//! any of the formats of `transcript_import`), or the CSV file Granola sends when its notes are
//! exported. Each file or row becomes an ended meeting, as one transcript does
//! (`Core::import_transcript`), and is recognised when imported again by the id it gives.
//!
//! Khairan never reads Granola's own files (encrypted since 2026) and never calls its service: only
//! what the user exported is read, here, on this computer.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::events::CoreEvent;
use crate::inbound::granola;
use crate::inbound::transcript::{self, Format, Transcript};
use crate::transcript_import::{Target, local_time};

/// Most files of a folder read (the rest is left out, and said so).
const MAX_FILES: usize = 2_000;
/// Deepest sub-folder read: 3 levels below the folder chosen.
const MAX_DEPTH: usize = 3;
/// Most folders visited, so a huge tree is not walked for long.
const MAX_FOLDERS: usize = 5_000;

/// What the batch window shows before importing ([`Core::inspect_transcript_batch`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranscriptBatchPreview {
    /// Absolute path, symbolic links resolved.
    pub path: String,
    /// Name of the folder or file.
    pub name: String,
    /// `folder` or `granola_csv`.
    pub source: String,
    /// One per file or row, in order: by path in a folder, by line in a CSV.
    pub items: Vec<TranscriptBatchItem>,
    /// Files or rows were left out past the limits (2,000 files, 5,000 rows).
    pub truncated: bool,
}

/// A file or a row of a batch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranscriptBatchItem {
    /// What names it in [`TranscriptBatchRequest::keys`]: its path in the folder (`/` between folders), or `row-N` (its
    /// row in the CSV, the header being row 1).
    pub key: String,
    pub title: String,
    /// Start of the meeting, local time, when known.
    pub started_at: Option<String>,
    pub sentences: usize,
    pub notes: bool,
    pub participants: usize,
    /// It comes from Granola (a CSV row, or a file that gives a Granola id).
    pub granola: bool,
    /// The meeting already imported from it.
    pub existing: Option<String>,
    /// Why it cannot be imported (in the interface's language); nothing else is set then but the
    /// key and the title.
    pub error: Option<String>,
}

/// A batch import asked by the user ([`Core::import_transcript_batch`]).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TranscriptBatchRequest {
    pub path: String,
    /// The items to import, by key. Empty: every item that can be.
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub project_id: Option<i64>,
    #[serde(default)]
    pub confidential: bool,
}

/// What a batch import did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TranscriptBatchOutcome {
    /// Meetings created, in order.
    pub created: Vec<String>,
    /// Items already imported, left as they were.
    pub existing: usize,
    pub failed: Vec<TranscriptBatchFailure>,
}

/// An item a batch import could not import.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranscriptBatchFailure {
    pub key: String,
    pub title: String,
    /// Why, in the interface's language.
    pub error: String,
}

/// What a batch is read from.
enum Source {
    Folder(PathBuf),
    GranolaCsv(PathBuf),
}

/// A file or a row, read.
struct Entry {
    key: String,
    /// File it came from (the origin's name).
    name: String,
    /// Title when the transcript gives none.
    title: String,
    /// Date when the transcript gives none.
    created: Option<jiff::Timestamp>,
    note: Result<Transcript>,
}

/// Checks the path of a batch: an absolute path to a folder, or to a `.csv` file.
fn source(path: &str) -> Result<Source> {
    let raw = Path::new(path.trim());
    if path.trim().is_empty() || !raw.is_absolute() {
        bail!("chemin de l'import invalide");
    }
    let path = raw.canonicalize().context("dossier ou fichier introuvable")?;
    if path.is_dir() {
        return Ok(Source::Folder(path));
    }
    let csv = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("csv"));
    if path.is_file() && csv {
        return Ok(Source::GranolaCsv(path));
    }
    bail!("ni un dossier ni un export Granola (.csv)");
}

/// When a file was created (else last modified), if the system tells.
fn created(meta: &std::fs::Metadata) -> Option<jiff::Timestamp> {
    meta.created().or_else(|_| meta.modified()).ok().and_then(|t| jiff::Timestamp::try_from(t).ok())
}

/// The transcript files of a folder and its sub-folders (at most [`MAX_DEPTH`] below), sorted by
/// path, hidden files and folders skipped, symbolic links not followed; and whether files were
/// left out past [`MAX_FILES`].
fn transcript_files(root: &Path) -> (Vec<PathBuf>, bool) {
    let mut files = vec![];
    let mut folders = vec![(root.to_path_buf(), 0)];
    let mut visited = 0;
    let mut truncated = false;
    while let Some((dir, depth)) = folders.pop() {
        visited += 1;
        if visited > MAX_FOLDERS {
            truncated = true;
            break;
        }
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        for entry in read.flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() && depth < MAX_DEPTH {
                folders.push((path, depth + 1));
            } else if kind.is_file() && Format::of(&path).is_some() {
                files.push(path);
            }
        }
    }
    files.sort();
    if files.len() > MAX_FILES {
        files.truncate(MAX_FILES);
        truncated = true;
    }
    (files, truncated)
}

/// Reads a batch: every file or row, each with its transcript or why it cannot be imported.
fn entries(source: &Source) -> Result<(Vec<Entry>, bool)> {
    match source {
        Source::Folder(root) => {
            let (files, truncated) = transcript_files(root);
            let entries = files
                .iter()
                .map(|path| {
                    // `/` between folders on every system, so a key reads the same everywhere.
                    let relative = path.strip_prefix(root).unwrap_or(path);
                    let key = relative.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    match transcript::checked(&path.to_string_lossy()) {
                        Ok(file) => Entry {
                            key,
                            title: transcript::title_from_name(&file.name),
                            created: file.created,
                            note: transcript::read(&file),
                            name,
                        },
                        Err(e) => Entry { key, title: transcript::title_from_name(&name), created: None, note: Err(e), name },
                    }
                })
                .collect();
            Ok((entries, truncated))
        }
        Source::GranolaCsv(path) => {
            let meta = std::fs::metadata(path).context("dossier ou fichier introuvable")?;
            if meta.len() > granola::MAX_BYTES {
                bail!("export Granola trop volumineux (plus de 256 Mo)");
            }
            let bytes =
                crate::inbound::bytes::read_bounded_file(path, granola::MAX_BYTES).map_err(|e| match crate::inbound::refusal(&e) {
                    Some(_) => anyhow::anyhow!("export Granola trop volumineux (plus de 256 Mo)"),
                    None => e.context("lecture de l'export impossible"),
                })?;
            let (rows, truncated) = granola::rows(&transcript::decode(&bytes)?)?;
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let at = created(&meta);
            let entries = rows
                .into_iter()
                .map(|row| Entry {
                    key: format!("row-{}", row.line),
                    name: name.clone(),
                    title: format!("Note Granola {}", row.line - 1),
                    created: at,
                    note: row.note,
                })
                .collect();
            Ok((entries, truncated))
        }
    }
}

fn source_parts(source: &Source) -> (&Path, &'static str) {
    match source {
        Source::Folder(p) => (p, "folder"),
        Source::GranolaCsv(p) => (p, "granola_csv"),
    }
}

impl Core {
    /// What the batch window shows of a folder or a Granola CSV export: reads and parses every
    /// file or row, writes nothing.
    ///
    /// # Errors
    ///
    /// Refused when the path is neither a folder nor a `.csv` file, or the CSV is not a Granola
    /// export. A file or a row that cannot be imported is listed with its error instead.
    pub fn inspect_transcript_batch(&self, path: &str) -> Result<TranscriptBatchPreview> {
        let source = source(path)?;
        let (entries, truncated) = entries(&source)?;
        let lang = self.inner.lang();
        let mut items = Vec::with_capacity(entries.len());
        for e in entries {
            let item = match &e.note {
                Ok(t) => TranscriptBatchItem {
                    title: t.title.clone().unwrap_or_else(|| e.title.clone()),
                    started_at: t.started_at.or(e.created).map(local_time),
                    sentences: t.sentences.len(),
                    notes: !t.notes.is_empty(),
                    participants: t.participants.len(),
                    granola: t.granola,
                    existing: self.imported_meeting(t)?,
                    error: None,
                    key: e.key,
                },
                Err(err) => TranscriptBatchItem {
                    title: e.title,
                    started_at: None,
                    sentences: 0,
                    notes: false,
                    participants: 0,
                    granola: false,
                    existing: None,
                    error: Some(crate::i18n_messages::localize(lang, &format!("{err:#}"))),
                    key: e.key,
                },
            };
            items.push(item);
        }
        let (path, kind) = source_parts(&source);
        Ok(TranscriptBatchPreview {
            path: path.to_string_lossy().into_owned(),
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            source: kind.into(),
            items,
            truncated,
        })
    }

    /// Imports the chosen files or rows of a folder or a Granola CSV export, each as one meeting
    /// written in its own transaction, in the project chosen, confidential when asked (or when its
    /// title or its project asks for it). An item already imported is left as it was; one that
    /// fails is reported and the others are imported. The interface is told once, at the end.
    ///
    /// # Errors
    ///
    /// Refused, writing nothing, when the path is neither a folder nor a Granola CSV export, or the
    /// project does not exist or is archived.
    pub fn import_transcript_batch(&self, request: &TranscriptBatchRequest) -> Result<TranscriptBatchOutcome> {
        let source = source(&request.path)?;
        if let Some(id) = request.project_id {
            let project = self.inner.db.get_project(id)?.context("projet introuvable")?;
            if project.archived {
                bail!("ce projet est archivé");
            }
        }
        let (entries, _) = entries(&source)?;
        let lang = self.inner.lang();
        let target = Target { project_id: request.project_id, confidential: request.confidential, ..Target::default() };
        let mut outcome = TranscriptBatchOutcome::default();
        for e in entries {
            if !request.keys.is_empty() && !request.keys.contains(&e.key) {
                continue;
            }
            let title = e.note.as_ref().ok().and_then(|t| t.title.clone()).unwrap_or_else(|| e.title.clone());
            let saved = e.note.and_then(|t| self.save_transcript(&t, &e.name, &e.title, e.created, &target));
            match saved {
                Ok(found) if found.created => outcome.created.push(found.meeting_id),
                Ok(_) => outcome.existing += 1,
                Err(err) => outcome.failed.push(TranscriptBatchFailure {
                    key: e.key,
                    title,
                    error: crate::i18n_messages::localize(lang, &format!("{err:#}")),
                }),
            }
        }
        let (_, kind) = source_parts(&source);
        tracing::info!(
            source = kind,
            created = outcome.created.len(),
            existing = outcome.existing,
            failed = outcome.failed.len(),
            "transcripts imported"
        );
        if !outcome.created.is_empty() {
            self.inner.emit(CoreEvent::MeetingsChanged);
        }
        Ok(outcome)
    }
}

#[cfg(test)]
#[path = "transcript_batch_tests.rs"]
mod tests;
