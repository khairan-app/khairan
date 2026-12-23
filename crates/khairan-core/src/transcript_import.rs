//! Import of a transcript made by another tool as a meeting (`docs/contracts.md` §5 and §9,
//! "Transcript import", issue #1049): a WebVTT, SubRip, text or Markdown file becomes an ended
//! meeting, with its sentences, its speakers' names and, for Markdown, its notes.
//!
//! The file is read and parsed by `inbound::transcript` (bounded, decoded, cleaned); its sentences
//! are data only. Nothing is transcribed and no audio is kept: the meeting has none to play or
//! transcribe again. It is created in one transaction (`db::ImportedRecording`) with its origin
//! (`meeting_origins`); a file that gives its meeting an id (a Markdown front matter) is recognised
//! when it is imported again, and the meeting already there is returned. No summary is written: the
//! user asks for one when they want it, and a confidential meeting or project gets one from the
//! local model only (D-001).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::events::CoreEvent;
use crate::inbound::transcript::{self, Format, Transcript, TranscriptFile};

/// Extensions of the files offered for import (any case): the file dialog's filter.
pub const EXTENSIONS: &[&str] = transcript::EXTENSIONS;

/// Most speaker names a preview lists.
const PREVIEW_SPEAKERS: usize = 20;

/// Longest note made of a Markdown file's block: what a prompt takes of one note.
const MAX_NOTE_CHARS: usize = 5_000;

/// Whether `path` names a transcript Khairan imports (by its extension).
pub fn is_transcript_path(path: &std::path::Path) -> bool {
    Format::of(path).is_some()
}

/// What the import window shows of a transcript before importing it ([`Core::inspect_transcript`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranscriptPreview {
    /// Absolute path, symbolic links resolved.
    pub path: String,
    pub file_name: String,
    pub size: u64,
    /// `vtt`, `srt`, `txt` or `md`.
    pub format: String,
    /// Title the file gives, else from its name (editable).
    pub title: String,
    /// Start of the meeting: the date the file gives, else the file's creation date (else its last
    /// change), local time (editable). `None` when neither is known.
    pub started_at: Option<String>,
    /// Sentences of its transcript (0: notes only).
    pub sentences: usize,
    /// Names of its speakers, in order of first appearance (at most 20).
    pub speakers: Vec<String>,
    /// It has notes (Markdown).
    pub notes: bool,
    /// Its sentences are timed.
    pub timed: bool,
    /// Length of the meeting in seconds (estimated from its words when untimed).
    pub duration: f64,
    /// The meeting already imported from a file that gave the same id.
    pub existing: Option<String>,
}

/// An import asked by the user ([`Core::import_transcript`]).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TranscriptImportRequest {
    pub path: String,
    /// Title of the meeting; the file's (or its name's) when empty.
    #[serde(default)]
    pub title: Option<String>,
    /// Start of the meeting (RFC 3339); the file's date when empty.
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub project_id: Option<i64>,
    #[serde(default)]
    pub confidential: bool,
    /// Context of the meeting, as in the context window.
    #[serde(default)]
    pub context: Option<String>,
}

/// The meeting an import made, or found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranscriptImported {
    pub meeting_id: String,
    /// `false`: the meeting was already imported from a file that gave the same id; nothing was
    /// written.
    pub created: bool,
}

/// Labels of a transcript's speakers.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Speakers {
    /// One label per sentence: `Moi`, `Eux` or `Eux-N`.
    pub labels: Vec<String>,
    /// The name of each `Eux-N`, in order.
    pub names: Vec<(String, String)>,
}

/// Names that stand for the user (Granola's `Me`, its microphone, `You` in some exports), lowercase.
const ME: &[&str] = &["me", "moi", "you", "microphone", "mic"];
/// Names that stand for nobody in particular (Granola's `Them`, its system audio), lowercase.
const THEM: &[&str] = &["them", "eux", "system", "speaker", "unknown", "inconnu", "intervenant"];

/// The label of each sentence's speaker: `Moi` for the user (a name of [`ME`], or the user's own
/// name in the settings), `Eux` for none or one of [`THEM`], and `Eux-1`, `Eux-2`… for the others in
/// order of first appearance, names compared without case.
pub(crate) fn speakers(sentences: &[transcript::Sentence], my_name: &str) -> Speakers {
    let mine = my_name.trim().to_lowercase();
    let mut out = Speakers::default();
    let mut seen: Vec<String> = vec![];
    for s in sentences {
        let label = match s.speaker.as_deref() {
            None => "Eux".to_string(),
            Some(name) => {
                let key = name.trim().to_lowercase();
                if ME.contains(&key.as_str()) || (!mine.is_empty() && key == mine) {
                    "Moi".to_string()
                } else if THEM.contains(&key.as_str()) {
                    "Eux".to_string()
                } else {
                    let i = match seen.iter().position(|k| *k == key) {
                        Some(i) => i,
                        None => {
                            seen.push(key);
                            out.names.push((format!("Eux-{}", seen.len()), name.to_string()));
                            seen.len() - 1
                        }
                    };
                    format!("Eux-{}", i + 1)
                }
            }
        };
        out.labels.push(label);
    }
    out
}

/// A Markdown file's notes, one per block: blocks are separated by blank lines, a heading alone
/// joins the block after it, and a block is cut at [`MAX_NOTE_CHARS`].
pub(crate) fn note_blocks(notes: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut heading_alone = false;
    for block in notes.split("\n\n").map(str::trim).filter(|b| !b.is_empty()) {
        match out.last_mut() {
            Some(last) if heading_alone => {
                last.push('\n');
                last.push_str(block);
                *last = crate::inbound::text::block(last, MAX_NOTE_CHARS);
            }
            _ => out.push(crate::inbound::text::block(block, MAX_NOTE_CHARS)),
        }
        heading_alone = !block.contains('\n') && block.starts_with('#');
    }
    out
}

impl Core {
    /// What the import window shows of a transcript: reads and parses it, writes nothing.
    ///
    /// # Errors
    ///
    /// Refused when the file is not a transcript Khairan imports, cannot be read, or holds nothing to
    /// import (see `inbound::transcript`).
    pub fn inspect_transcript(&self, path: &str) -> Result<TranscriptPreview> {
        let file = transcript::checked(path)?;
        let t = transcript::read(&file)?;
        let mut names: Vec<String> = vec![];
        for s in &t.sentences {
            if let Some(n) = &s.speaker
                && !names.iter().any(|x| x.to_lowercase() == n.to_lowercase())
                && names.len() < PREVIEW_SPEAKERS
            {
                names.push(n.clone());
            }
        }
        Ok(TranscriptPreview {
            path: file.path.to_string_lossy().into_owned(),
            format: file.format.as_str().into(),
            title: title_of(&t, &file),
            started_at: t.started_at.or(file.created).map(local_time),
            size: file.size,
            sentences: t.sentences.len(),
            speakers: names,
            notes: !t.notes.is_empty(),
            timed: t.sentences.iter().any(|s| s.t0.is_some()),
            duration: t.duration(),
            existing: self.imported_meeting(&t)?,
            file_name: file.name,
        })
    }

    /// Imports a transcript as an ended meeting: its sentences (`Moi` for the user, the others'
    /// names kept), its notes, its participants, its context, in its project, confidential when
    /// asked, when its title has an excluded word or when its project is. A file that gives the id
    /// of a meeting already imported returns that meeting and writes nothing.
    ///
    /// # Errors
    ///
    /// Refused, writing nothing, when the file is not a transcript Khairan imports or holds nothing to
    /// import, the date is not RFC 3339, or the project does not exist or is archived.
    pub fn import_transcript(&self, request: &TranscriptImportRequest) -> Result<TranscriptImported> {
        let file = transcript::checked(&request.path)?;
        let t = transcript::read(&file)?;
        let target = Target {
            title: request.title.as_deref(),
            started_at: request.started_at.as_deref(),
            project_id: request.project_id,
            confidential: request.confidential,
            context: request.context.as_deref().unwrap_or(""),
        };
        let found = self.save_transcript(&t, &file.name, &title_of(&t, &file), file.created, &target)?;
        if found.created {
            tracing::info!(
                meeting = found.meeting_id,
                format = file.format.as_str(),
                "transcript imported ({} sentences)",
                t.sentences.len()
            );
            self.inner.emit(CoreEvent::MeetingsChanged);
        }
        Ok(found)
    }

    /// The meeting already imported with the id a transcript gives, if any.
    pub(crate) fn imported_meeting(&self, t: &Transcript) -> Result<Option<String>> {
        match &t.external_id {
            Some(id) => self.inner.db.origin_meeting(origin_kind(t), id),
            None => Ok(None),
        }
    }

    /// Writes a transcript as an ended meeting, in one transaction, without telling the interface:
    /// the caller emits `MeetingsChanged` once. `name` is the file it came from, `title` and
    /// `created` what stands for the title and the date when the transcript gives none.
    pub(crate) fn save_transcript(
        &self,
        t: &Transcript,
        name: &str,
        title: &str,
        created: Option<jiff::Timestamp>,
        target: &Target<'_>,
    ) -> Result<TranscriptImported> {
        if let Some(meeting_id) = self.imported_meeting(t)? {
            // In the trash: importing it again brings it back (#1258).
            self.restore_meetings(std::slice::from_ref(&meeting_id))?;
            return Ok(TranscriptImported { meeting_id, created: false });
        }
        let settings = self.settings();
        let title = target
            .title
            .map(|t| crate::inbound::text::single_line(t, 199))
            .filter(|t| !t.is_empty())
            .or_else(|| t.title.clone())
            .unwrap_or_else(|| title.to_string());
        let tz = jiff::tz::TimeZone::system();
        let started_at = match target.started_at.map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => crate::inbound::date::rfc3339("started_at", s)?,
            None => t.started_at.or(created).unwrap_or_else(jiff::Timestamp::now),
        }
        .to_zoned_datetime(tz);
        let project_confidential = match target.project_id {
            Some(id) => self.inner.db.get_project(id)?.context("projet introuvable")?.confidential,
            None => false,
        };
        let confidential = target.confidential || settings.privacy.title_excluded(&title) || project_confidential;
        let (context, _) = crate::context::cap(target.context.trim(), crate::context::MAX_FILE_CHARS);
        let who = speakers(&t.sentences, &settings.profile.name);
        let record = crate::db::ImportedRecording {
            title,
            started_at,
            duration: t.duration(),
            project_id: target.project_id,
            confidential,
            correlation: settings.correlation.mode,
            context,
            sentences: t.sentences.iter().zip(who.labels).map(|(s, label)| (s.t0, s.t1, label, s.text.clone())).collect(),
            names: who.names,
            notes: note_blocks(&t.notes),
            participants: t.participants.clone(),
            origin: Some(crate::db::Origin { kind: origin_kind(t).into(), name: name.to_string(), external_id: t.external_id.clone() }),
        };
        let (meeting_id, flagged) = self.inner.db.insert_imported_recording(&record)?;
        self.inner.notes_flagged(flagged);
        Ok(TranscriptImported { meeting_id, created: true })
    }
}

/// Where an import puts its meeting and how: what the user chose in the import window.
#[derive(Debug, Default)]
pub(crate) struct Target<'a> {
    /// Title of the meeting, replacing the transcript's.
    pub title: Option<&'a str>,
    /// Start of the meeting (RFC 3339), replacing the transcript's.
    pub started_at: Option<&'a str>,
    pub project_id: Option<i64>,
    pub confidential: bool,
    pub context: &'a str,
}

/// Kind of a meeting's origin (`meeting_origins.kind`): `granola` for a Granola export, `file`
/// otherwise. Ids are compared within a kind.
pub(crate) fn origin_kind(t: &Transcript) -> &'static str {
    if t.granola { "granola" } else { "file" }
}

/// A date as the interface shows it: RFC 3339, local time.
pub(crate) fn local_time(at: jiff::Timestamp) -> String {
    khairan_protocol::iso8601(&at.to_zoned_datetime(jiff::tz::TimeZone::system()))
}

/// Title of the meeting a file makes: the one it gives, else from its name.
fn title_of(t: &Transcript, file: &TranscriptFile) -> String {
    t.title.clone().unwrap_or_else(|| transcript::title_from_name(&file.name))
}

#[cfg(test)]
#[path = "transcript_import_tests.rs"]
mod tests;
