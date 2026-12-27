//! Several chosen files as one import: what a phone's picker gives (#1531). Each `.zip` is a source of
//! its own, read from the disk; the other files are notes by their name, whatever folder they were in,
//! so that two of the same name both count and the same files given again create nothing.

use super::*;

const NOT_READ: &str = "seuls les fichiers .txt, .md et .zip sont lus";

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// An empty file is of no use to bring in: listed as such. The computer's own import keeps it.
fn without_blank(mut loaded: LoadedSource) -> LoadedSource {
    for note in &mut loaded.notes {
        if note.parsed.as_ref().is_ok_and(|parsed| parsed.blank) {
            note.parsed = Err(anyhow::anyhow!("la note est vide"));
        }
    }
    loaded
}

/// The files that are not archives.
fn loose(paths: &[PathBuf]) -> LoadedSource {
    let mut budget = MAX_FOLDER_TOTAL_BYTES;
    let mut notes = Vec::new();
    let mut others = HashMap::new();
    let mut truncated = false;
    for path in paths.iter().filter(|p| !is_zip_ext(p)) {
        let name = name_of(path);
        if !is_note_ext(&name) {
            others.insert(name, path.clone());
        } else if notes.len() < MAX_NOTE_FILES {
            notes.push(discover_note_file(path, &name, &mut budget));
        } else {
            truncated = true;
        }
    }
    let mut attachment_keys: Vec<String> = others.keys().cloned().collect();
    attachment_keys.sort();
    without_blank(LoadedSource {
        source: Source::Loose(others),
        notes,
        attachment_keys,
        zip_entries: HashMap::new(),
        folder_budget: budget,
        truncated,
    })
}

/// Each archive among `paths`, loaded in turn (one in memory at a time), or why it cannot be.
fn archives(paths: &[PathBuf]) -> impl Iterator<Item = (String, Result<LoadedSource>)> {
    paths.iter().filter(|p| is_zip_ext(p)).map(|p| (name_of(p), load_source(&p.to_string_lossy()).map(without_blank)))
}

impl Core {
    /// What [`Core::import_memo_files`] would import from the files at `paths`. Writes nothing. A file
    /// that cannot be read is listed with its reason, it refuses nothing else.
    ///
    /// # Errors
    ///
    /// Only when the database cannot be read.
    pub fn inspect_memo_files(&self, paths: &[PathBuf]) -> Result<MemoImportPreview> {
        let lang = self.settings().lang();
        let mut preview = MemoImportPreview::named(String::new(), String::new(), "files");
        let mut seen = HashSet::new();
        let files = loose(paths);
        let shown = self.preview_source(lang, &files, &mut seen, &mut preview)?;
        for key in files.attachment_keys.iter().filter(|k| !shown.contains(*k)) {
            preview.refuse(key, key, lang, NOT_READ);
        }
        for (name, loaded) in archives(paths) {
            match loaded {
                Ok(loaded) => {
                    self.preview_source(lang, &loaded, &mut seen, &mut preview)?;
                }
                Err(e) => preview.refuse(&name, &name, lang, &e.to_string()),
            }
        }
        Ok(preview)
    }

    /// Imports every note of the files at `paths`, to where `request` says (its `path` and `keys` are
    /// not read). `progress` is told the number of notes dealt with; `cancel` stops before the next one,
    /// keeping what is in.
    ///
    /// # Errors
    ///
    /// Refused (writing nothing) for an unknown destination, as [`Core::import_memos`].
    pub fn import_memo_files(
        &self,
        paths: &[PathBuf],
        request: &MemoImportRequest,
        progress: &mut dyn FnMut(usize),
        cancel: &AtomicBool,
    ) -> Result<MemoImportOutcome> {
        let (project_id, base_folder) = self.import_destination(request)?;
        let lang = self.settings().lang();
        let everything = MemoImportRequest { keys: Vec::new(), ..request.clone() };
        let mut run = ImportRun::new(project_id, base_folder, &everything, progress, cancel);
        let files = loose(paths);
        self.import_source(&files, &mut run)?;
        // What no note showed is not read.
        let index = ImportIndex::of(&files);
        let mut shown = HashSet::new();
        let mut reader = NoteReader::default();
        for entry in files.notes.iter().filter(|n| n.parsed.is_ok()) {
            let Ok(note) = reader.read(&files, entry) else { continue };
            scan_and_rewrite_links(&note.key, &note.body, &index, |resolved| {
                if let ResolvedRef::File { file_key, .. } = resolved {
                    shown.insert(file_key.clone());
                }
                None
            });
        }
        for key in files.attachment_keys.iter().filter(|k| !shown.contains(*k)) {
            run.fail(key, key, lang, NOT_READ);
        }
        for (name, loaded) in archives(paths) {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            match loaded {
                Ok(loaded) => self.import_source(&loaded, &mut run)?,
                Err(e) => run.fail(&name, &name, lang, &e.to_string()),
            }
        }
        Ok(self.end_import(run))
    }
}
