//! Everything a phone holds, written to `.zip` archives for whoever has no computer linked (#1457):
//! its notes with their images and attached files, in the folders of the app (a project is a folder
//! of its own), and its finished meetings in Markdown, as « Importer des notes… » reads them on a
//! computer. Asides and what is in the trash are never written; what is confidential is, only when
//! asked.
//!
//! One note and one file are in memory at a time: a large history goes to the disk as it is read,
//! cut in as many archives as the computer's import accepts.

use crate::core::Core;
use crate::export::{LinkRendering, memo_text_title, memo_title, render_memo_body, render_memo_files, vault::yaml};
use crate::inbound::file_name::{disk_name, distinct};
use crate::inbound::links::{escape_label, file_references, percent_encode, rewrite_references};
use crate::memo_sync::format::{folder_dir_name, note_file_name};
use crate::model::{LinkKind, Memo, MemoFolder};
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Where the attached files are in an archive: the import reads what is there as files, never as
/// notes (`memo_import`).
pub(crate) const FILES_DIR: &str = "_khairan-files";

/// The line of a file's front matter that keeps it confidential once imported.
const CONFIDENTIAL: &str = "confidential: true\n";

/// The temporary folders of the archives, in the cache's folder of copies made to be shared.
const PREFIX: &str = "takeout-";

/// How much an export would write, and what it leaves out unless asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TakeoutCounts {
    pub notes: usize,
    pub meetings: usize,
    pub confidential_notes: usize,
    pub confidential_meetings: usize,
}

/// The archives written, and what they hold.
#[derive(Debug)]
pub struct Takeout {
    pub files: Vec<PathBuf>,
    pub notes: usize,
    pub meetings: usize,
}

/// What one archive holds at most.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub notes: usize,
    pub entries: usize,
    /// Before compression.
    pub bytes: u64,
}

/// Under what « Importer des notes… » accepts (`memo_import`: 5,000 notes, 20,000 entries, 256 MB).
const LIMITS: Limits = Limits { notes: 5_000, entries: 20_000, bytes: 240 * 1024 * 1024 };

/// How full an archive is.
#[derive(Debug, Clone, Copy, Default)]
struct Held {
    notes: usize,
    entries: usize,
    bytes: u64,
}

impl Held {
    /// Whether a note with `entries` entries of `bytes` in all would go past `limits`. An empty
    /// archive takes any note.
    fn full_for(&self, limits: Limits, entries: usize, bytes: u64) -> bool {
        self.notes > 0 && (self.notes + 1 > limits.notes || self.entries + entries > limits.entries || self.bytes + bytes > limits.bytes)
    }

    fn take(&mut self, entries: usize, bytes: u64) {
        self.notes += 1;
        self.entries += entries;
        self.bytes += bytes;
    }
}

/// Where a note goes: its path in its archive.
struct Place {
    id: i64,
    dir: String,
    path: String,
    part: usize,
}

/// The names of the folders and files of the archives, distinct in each folder.
#[derive(Default)]
struct Names {
    taken: HashMap<String, HashSet<String>>,
    dirs: HashMap<(Option<i64>, Option<i64>), String>,
}

impl Names {
    fn taken(&mut self, dir: &str) -> &mut HashSet<String> {
        self.taken.entry(dir.to_lowercase()).or_default()
    }

    fn folder_in(&mut self, parent: &str, name: &str) -> String {
        join(parent, &folder_dir_name(name, self.taken(parent)))
    }

    /// The folder of a note: its project's, then its note folders'.
    fn dir(&mut self, core: &Core, folders: &[MemoFolder], project: Option<i64>, folder: Option<i64>) -> Result<String> {
        if let Some(dir) = self.dirs.get(&(project, folder)) {
            return Ok(dir.clone());
        }
        let dir = match folder.and_then(|id| folders.iter().find(|f| f.id == id)) {
            Some(f) => {
                let parent = self.dir(core, folders, project, f.parent_id)?;
                self.folder_in(&parent, &f.name)
            }
            None => match project.map(|p| core.db().get_project(p)).transpose()?.flatten() {
                Some(p) => self.folder_in("", &p.name),
                None => String::new(),
            },
        };
        self.dirs.insert((project, folder), dir.clone());
        Ok(dir)
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

/// `target`, a path of the archive, as a link of a note in the folder `dir` writes it.
fn relative(dir: &str, target: &str) -> String {
    let up = if dir.is_empty() { 0 } else { dir.split('/').count() };
    let down: Vec<String> = target.split('/').map(percent_encode).collect();
    format!("{}{}", "../".repeat(up), down.join("/"))
}

/// The files of a note that its text shows: `(id, name, path on the disk, size)`.
fn shown_files(core: &Core, m: &Memo) -> Result<Vec<(i64, String, PathBuf, u64)>> {
    let shown: HashSet<i64> = file_references(&m.body).iter().map(|r| r.link).collect();
    let mut out = Vec::new();
    let mut taken = HashSet::new();
    if shown.is_empty() {
        return Ok(out);
    }
    for file in core.db().memo_files(m.id)?.into_iter().filter(|f| shown.contains(&f.id)) {
        // A file whose content is not on this phone reads as its name.
        let Ok((_, path)) = core.stored_file(file.id) else { continue };
        let size = path.metadata()?.len();
        out.push((file.id, distinct(&disk_name(&file.name), &mut taken), path, size));
    }
    Ok(out)
}

/// The file of a note: what the import reads back, then its text, its links to the notes of the same
/// archive and to its own files made relative.
fn note_markdown(
    core: &Core,
    m: &Memo,
    dir: &str,
    lang: &str,
    files: &HashMap<i64, String>,
    others: &HashMap<i64, (&str, bool)>,
) -> Result<String> {
    let title = m.title.trim();
    let mut out = format!("---\ntitle: {}\ncreated: {}\nupdated: {}\n", yaml(title), m.created_at, m.updated_at);
    if !m.tags.is_empty() {
        out.push_str("tags:\n");
        for tag in &m.tags {
            out.push_str(&format!("  - {}\n", yaml(tag)));
        }
    }
    if m.confidential {
        out.push_str(CONFIDENTIAL);
    }
    out.push_str("---\n");
    let body = rewrite_references(&m.body, |r| {
        let target = (r.link.kind == LinkKind::Note && !r.embed).then(|| r.link.target.parse::<i64>().ok()).flatten();
        match target.and_then(|id| others.get(&id)) {
            // A public note never says where a confidential one is.
            Some((path, secret)) if m.confidential || !secret => format!("[{}]({})", escape_label(&r.label), relative(dir, path)),
            _ => m.body[r.span.clone()].to_string(),
        }
    });
    let body = render_memo_files(core.db(), m.id, &body, lang, LinkRendering::Export, Some(files))?;
    out.push_str(&render_memo_body(core.db(), &body, lang, LinkRendering::Export, !m.confidential)?);
    Ok(out)
}

/// The archive being written.
struct Archive {
    zip: zip::ZipWriter<BufWriter<File>>,
    held: Held,
}

impl Archive {
    fn create(dir: &Path, part: usize) -> Result<Self> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(part_path(dir, part))?;
        Ok(Archive { zip: zip::ZipWriter::new(BufWriter::new(file)), held: Held::default() })
    }

    fn text(&mut self, name: &str, text: &str, at: Option<&str>) -> Result<()> {
        let mut options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        if let Some(at) = at.and_then(zip_time) {
            options = options.last_modified_time(at);
        }
        self.zip.start_file(name, options)?;
        self.zip.write_all(text.as_bytes())?;
        Ok(())
    }

    /// An attached file, copied from the disk; stored as it is, most are compressed already.
    fn file(&mut self, name: &str, path: &Path) -> Result<()> {
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        self.zip.start_file(name, options)?;
        std::io::copy(&mut File::open(path)?, &mut self.zip)?;
        Ok(())
    }

    fn finish(self) -> Result<()> {
        self.zip.finish()?.flush()?;
        Ok(())
    }
}

fn part_path(dir: &Path, part: usize) -> PathBuf {
    dir.join(format!("part-{part}.zip"))
}

/// The date of an entry, which the import gives to a file without one of its own.
fn zip_time(at: &str) -> Option<zip::DateTime> {
    let t = khairan_protocol::parse_rfc3339(at)?.with_time_zone(jiff::tz::TimeZone::system());
    let part = |v: i8| u8::try_from(v).ok();
    zip::DateTime::from_date_and_time(
        u16::try_from(t.year()).ok()?,
        part(t.month())?,
        part(t.day())?,
        part(t.hour())?,
        part(t.minute())?,
        part(t.second())?,
    )
    .ok()
}

/// The temporary folder of an export, deleted when it is left before its end.
struct Temporary(PathBuf, bool);

impl Temporary {
    fn create() -> Result<Self> {
        let opened = crate::paths::opened_files_dir();
        let dir = opened.join(format!("{PREFIX}{}", uuid::Uuid::new_v4()));
        crate::paths::create_private_dir(&opened)?;
        crate::paths::create_private_dir(&dir)?;
        Ok(Temporary(dir, false))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        if !self.1
            && let Err(e) = std::fs::remove_dir_all(&self.0)
        {
            tracing::warn!("temporary files of an export not deleted: {e}");
        }
    }
}

impl Core {
    /// What an export would write.
    ///
    /// # Errors
    ///
    /// The database cannot be read.
    pub fn takeout_counts(&self) -> Result<TakeoutCounts> {
        let notes = self.db().takeout_memos()?;
        let meetings = self.db().takeout_meetings()?;
        let secret_notes = notes.iter().filter(|n| n.1).count();
        let secret_meetings = meetings.iter().filter(|m| m.1).count();
        Ok(TakeoutCounts {
            notes: notes.len() - secret_notes,
            meetings: meetings.len() - secret_meetings,
            confidential_notes: secret_notes,
            confidential_meetings: secret_meetings,
        })
    }

    /// Writes the archives in a temporary folder of the cache, the earlier ones deleted first;
    /// `confidential`: what is confidential too. `progress` is told how many notes and meetings are
    /// written, out of how many. `None` when `cancel` was set meanwhile: nothing is left then, nor
    /// after a failure. The archives are deleted by [`Core::discard_takeouts`].
    ///
    /// # Errors
    ///
    /// A write that fails (full disk), and a database that cannot be read.
    pub fn write_takeout(&self, confidential: bool, progress: impl FnMut(usize, usize), cancel: &AtomicBool) -> Result<Option<Takeout>> {
        self.write_takeout_within(LIMITS, confidential, progress, cancel)
    }

    pub(crate) fn write_takeout_within(
        &self,
        limits: Limits,
        confidential: bool,
        progress: impl FnMut(usize, usize),
        cancel: &AtomicBool,
    ) -> Result<Option<Takeout>> {
        self.discard_takeouts();
        let mut temporary = Temporary::create().context("impossible d'écrire l'export")?;
        let written = self.write_archives(&temporary.0, limits, confidential, progress, cancel).context("impossible d'écrire l'export")?;
        temporary.1 = written.is_some();
        Ok(written)
    }

    /// Deletes the archives of the exports, and what one that was interrupted left.
    pub fn discard_takeouts(&self) {
        let Ok(entries) = std::fs::read_dir(crate::paths::opened_files_dir()) else { return };
        for entry in entries.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(PREFIX)) {
            if let Err(e) = std::fs::remove_dir_all(entry.path()) {
                tracing::warn!("temporary files of an export not deleted: {e}");
            }
        }
    }

    fn write_archives(
        &self,
        dir: &Path,
        limits: Limits,
        confidential: bool,
        mut progress: impl FnMut(usize, usize),
        cancel: &AtomicBool,
    ) -> Result<Option<Takeout>> {
        let lang = self.settings().lang();
        let notes: Vec<i64> = self.db().takeout_memos()?.into_iter().filter(|n| confidential || !n.1).map(|n| n.0).collect();
        let meetings: Vec<String> = self.db().takeout_meetings()?.into_iter().filter(|m| confidential || !m.1).map(|m| m.0).collect();
        let total = notes.len() + meetings.len();

        // First the place of each note: a link to another one is written as a path to its file.
        let folders = self.db().memo_folders()?;
        let mut names = Names::default();
        let mut places = Vec::with_capacity(notes.len());
        let mut secret = HashSet::new();
        let (mut part, mut held) = (0, Held::default());
        for id in notes {
            if cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let Some(m) = self.db().memo(id)? else { continue };
            let folder = names.dir(self, &folders, m.project_id, m.folder_id)?;
            let shown = memo_text_title(&m.title, &m.body).unwrap_or_else(|| memo_title(&m, lang));
            let path = join(&folder, &note_file_name(&m.title, &shown, names.taken(&folder)));
            let files = shown_files(self, &m)?;
            let bytes = m.body.len() as u64 + files.iter().map(|f| f.3).sum::<u64>();
            if held.full_for(limits, 1 + files.len(), bytes) {
                (part, held) = (part + 1, Held::default());
            }
            held.take(1 + files.len(), bytes);
            if m.confidential {
                secret.insert(id);
            }
            places.push(Place { id, dir: folder, path, part });
        }

        let mut archive = Archive::create(dir, 0)?;
        let mut current = 0;
        let (mut done, mut notes_written, mut meetings_written) = (0, 0, 0);
        progress(0, total);
        // The notes of each archive come one after the other.
        for in_part in places.chunk_by(|a, b| a.part == b.part) {
            let others: HashMap<i64, (&str, bool)> = in_part.iter().map(|p| (p.id, (p.path.as_str(), secret.contains(&p.id)))).collect();
            for place in in_part {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                if place.part != current {
                    std::mem::replace(&mut archive, Archive::create(dir, place.part)?).finish()?;
                    current = place.part;
                }
                // Deleted or made confidential meanwhile: left out.
                if let Some(m) = self.db().memo(place.id)?.filter(|m| confidential || !m.confidential) {
                    let files = shown_files(self, &m)?;
                    let entries: Vec<(i64, String, &PathBuf)> =
                        files.iter().map(|f| (f.0, format!("{FILES_DIR}/{}/{}", m.id, f.1), &f.2)).collect();
                    let links: HashMap<i64, String> = entries.iter().map(|e| (e.0, relative(&place.dir, &e.1))).collect();
                    let text = note_markdown(self, &m, &place.dir, lang, &links, &others)?;
                    archive.text(&place.path, &text, Some(&m.updated_at))?;
                    for (_, name, path) in &entries {
                        archive.file(name, path)?;
                    }
                    archive.held.take(1 + files.len(), text.len() as u64 + files.iter().map(|f| f.3).sum::<u64>());
                    notes_written += 1;
                }
                done += 1;
                progress(done, total);
            }
        }

        let meetings_dir = names.folder_in("", crate::i18n::tr(lang, "Réunions", "Meetings").as_str());
        for id in meetings {
            if cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            if let Some(m) = self.db().get_meeting(&id)?.filter(|m| confidential || !m.confidential) {
                let mut text = crate::export::meeting_markdown(self.db(), &id, lang)?;
                if m.confidential {
                    text = format!("---\n{CONFIDENTIAL}---\n{text}");
                }
                if archive.held.full_for(limits, 1, text.len() as u64) {
                    current += 1;
                    std::mem::replace(&mut archive, Archive::create(dir, current)?).finish()?;
                }
                let name = distinct(&crate::export::file_name(self.db(), &id, "markdown")?, names.taken(&meetings_dir));
                archive.text(&join(&meetings_dir, &name), &text, Some(&m.started_at))?;
                archive.held.take(1, text.len() as u64);
                meetings_written += 1;
            }
            done += 1;
            progress(done, total);
        }
        archive.finish()?;

        // Named only now that their number is known.
        let day = crate::now_iso().chars().take(10).collect::<String>();
        let mut files = Vec::with_capacity(current + 1);
        for part in 0..=current {
            let name = if current == 0 { format!("khairan-{day}.zip") } else { format!("khairan-{day}-{}.zip", part + 1) };
            files.push(dir.join(name));
            std::fs::rename(part_path(dir, part), &files[part])?;
        }
        Ok(Some(Takeout { files, notes: notes_written, meetings: meetings_written }))
    }
}

#[cfg(test)]
#[path = "takeout_tests.rs"]
mod tests;
