//! What another app shared with a phone (#1459), made into one note. Nothing else happens: no AI call, nothing
//! sent. The phone leaves it in a folder (`inbound::shared`), deleted by the app once the note has its files.

use super::{Core, MemoInput};
use crate::inbound::links::escape_label;
use crate::inbound::shared;
use crate::model::MemoFile;
use anyhow::{Result, anyhow};
use std::path::{Path, PathBuf};

/// A share, read and checked.
#[derive(Debug, Default, Clone)]
pub struct Share {
    /// The note is to be shown once made (Android).
    pub show: bool,
    pub title: String,
    pub text: String,
    /// A web address (`http`, `https`).
    pub url: Option<String>,
    /// The files that can be kept, in their order, in the folder of the share.
    pub files: Vec<PathBuf>,
    /// What cannot be kept: said to the user.
    pub refused: Vec<SharedFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedFailure {
    /// Empty: not about one file.
    pub name: String,
    /// In French, as the core says it.
    pub why: String,
}

impl Share {
    /// Files of notes and nothing else: « Importer des notes » takes them instead of one note.
    #[must_use]
    pub fn is_for_import(&self) -> bool {
        !self.files.is_empty() && self.text.is_empty() && self.url.is_none() && self.files.iter().all(|f| shared::imported(f))
    }
}

/// `[example.org](https://www.example.org/page)`, as an address pasted in a note.
fn link(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = host.strip_prefix("www.").unwrap_or(host);
    format!("[{}]({})", escape_label(host), url.replace('(', "%28").replace(')', "%29"))
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Core {
    /// Reads the share left in `folder`.
    ///
    /// # Errors
    ///
    /// No `share.json`, or one that cannot be understood.
    pub fn read_share(&self, folder: &Path) -> Result<Share> {
        shared::read(folder)
    }

    /// The note of the share in `folder`, made once: its number and whether it is still there (not thrown away).
    /// `None`: nothing to keep.
    pub(crate) fn begin_share(&self, folder: &Path, share: &Share) -> Result<Option<(i64, bool)>> {
        // Recorded with the note, in the same transaction: the folder is never a second note.
        let key = format!("share:{}", name_of(folder));
        if let Some(made) = self.inner.db.memo_of_share(&key)? {
            return Ok(Some(made));
        }
        let mut body = share.url.as_deref().map(link).unwrap_or_default();
        if !share.text.is_empty() {
            if !body.is_empty() {
                body.push_str("\n\n");
            }
            body.push_str(&share.text);
        }
        let mut title = share.title.clone();
        if title.is_empty() && body.is_empty() {
            // As a new note that a file is added to.
            let Some(first) = share.files.first() else { return Ok(None) };
            title = first.file_stem().map(|s| s.to_string_lossy().chars().take(500).collect()).unwrap_or_default();
        }
        let input = MemoInput { title: Some(title), body: Some(body), ..MemoInput::default() };
        let memo = self.create_memo_once(input, None, None, Some(&key))?;
        Ok(Some((memo.id, true)))
    }

    /// Makes the note of `share` with its files, or finishes it if the app ended in the middle. `None`: no note
    /// (nothing to keep, or it was thrown away since). A file that cannot be attached joins `share.refused`.
    ///
    /// # Errors
    ///
    /// The note cannot be written, or there is no room left: the folder is to be kept for another turn.
    pub fn take_share(&self, folder: &Path, share: &mut Share) -> Result<Option<i64>> {
        let Some((id, true)) = self.begin_share(folder, share)? else { return Ok(None) };
        let mut there: Vec<MemoFile> = self.list_memo_files(id)?;
        for path in &share.files {
            let name = name_of(path);
            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or_default();
            // Attached before the app ended.
            if let Some(at) = there.iter().position(|f| f.name == name && u64::try_from(f.size) == Ok(size)) {
                there.remove(at);
                continue;
            }
            let path = path.to_str().ok_or_else(|| anyhow!("chemin du fichier invalide"));
            if let Err(e) = path.and_then(|path| self.add_memo_file_path(id, path)) {
                if crate::db::no_room(&e) {
                    return Err(e);
                }
                share.refused.push(SharedFailure { name, why: format!("{e:#}") });
            }
        }
        self.cite_files(id)?;
        Ok(Some(id))
    }

    /// Puts at the end of the note the files its text does not show yet.
    fn cite_files(&self, id: i64) -> Result<()> {
        let body = self.memo(id)?.body;
        let missing: Vec<MemoFile> =
            self.list_memo_files(id)?.into_iter().filter(|f| !body.contains(&format!("(steno:file/{})", f.id))).collect();
        if missing.is_empty() {
            return Ok(());
        }
        let images = missing.iter().any(|f| f.inline);
        let cited: Vec<String> = missing
            .iter()
            .map(|f| format!("{}[{}](steno:file/{})", if f.inline { "!" } else { "" }, escape_label(&f.name), f.id))
            .collect();
        let cited = cited.join(if images { "\n" } else { " " });
        let body = if body.is_empty() { cited } else { format!("{body}\n\n{cited}") };
        self.update_memo(id, MemoInput { body: Some(body), ..MemoInput::default() })?;
        Ok(())
    }
}
