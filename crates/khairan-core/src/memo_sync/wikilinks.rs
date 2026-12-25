//! Obsidian's `[[Name]]` in the notes of a linked folder (#1276): which note a name means, and
//! which notes name one. Nothing here writes a note or a file (`super::renames` updates the names of
//! the notes Khairan renames).
//!
//! A name means a note of the same link by its file: the one at that path from the linked folder,
//! else the only one whose path ends with it (`[[Budget]]`, `[[Cygne/Budget]]`), case and Unicode
//! form aside. No file, or several: it stays text. A confidential note, a note in the trash and
//! anything outside the link are never meant.

use super::format::name_key;
use super::renames::name_for;
use crate::core::Core;
use crate::db::memo_sync::LinkRow;
use crate::inbound::links::{MAX_LABEL, strip_markdown_ext, wikilink_to};
use crate::model::{LinkKind, LinkRef, LinkStatus, ResolvedLink};
use anyhow::{Result, bail};
use std::collections::{HashMap, HashSet};

/// Most names `resolve_wikilinks` takes at once.
const MAX_NAMES: usize = 500; // also written in the error message

/// The path of a file as wikilink names are compared with it: without its `.md`.
pub(super) fn path_key(path: &str) -> String {
    name_key(strip_markdown_ext(path))
}

/// The last part of a key: the file's name.
pub(crate) fn stem_of(key: &str) -> &str {
    key.rsplit_once('/').map_or(key, |(_, name)| name)
}

/// Files a wikilink may mean, by what may name them. `None`: several files, so none is meant.
#[derive(Debug, Default)]
pub(super) struct Files {
    by_path: HashMap<String, Option<i64>>,
    /// By each end of a path after a `/` (a path is a few folders deep).
    by_end: HashMap<String, Option<i64>>,
}

impl Files {
    fn add(&mut self, id: i64, key: String) {
        for (at, _) in key.match_indices('/') {
            self.by_end.entry(key[at + 1..].to_string()).and_modify(|e| *e = None).or_insert(Some(id));
        }
        self.by_path.entry(key).and_modify(|e| *e = None).or_insert(Some(id));
    }

    /// The note the name `target` means: the file at that path, else the only one that ends with it.
    pub(super) fn meant(&self, target: &str) -> Option<i64> {
        self.by_path.get(target).or_else(|| self.by_end.get(target)).copied().flatten()
    }
}

/// What the notes of a link that name one of its notes are found by (`BacklinkScope::Note`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedBy {
    /// The names that mean it, as `memo_wikilinks` holds them.
    pub targets: Vec<String>,
    pub stem: String,
    /// The link's scope: one of them.
    pub project_id: Option<i64>,
    pub folder_id: Option<i64>,
}

impl Core {
    /// The files of `link` named as one of `stems`: only notes a wikilink may mean now.
    pub(super) fn files_named(&self, link: &LinkRow, stems: &HashSet<&str>) -> Result<Files> {
        let db = &self.inner.db;
        let mut named: Vec<(i64, String)> = Vec::new();
        for (id, path) in db.synced_paths(link.id)? {
            if stems.contains(path_key(stem_of(&path)).as_str()) {
                named.push((id, path_key(&path)));
            }
        }
        let ids: Vec<i64> = named.iter().map(|(id, _)| *id).collect();
        let nameable = db.nameable_memos(link, &ids)?;
        let mut files = Files::default();
        for (id, key) in named.into_iter().filter(|(id, _)| nameable.contains(id)) {
            files.add(id, key);
        }
        Ok(files)
    }

    /// The note each wikilink name of the note `memo_id` means, in the order given: what its chip
    /// shows, as [`Core::resolve_links`] gives it; `None` for a name that stays text (no note of
    /// that name in the linked folder, several, a confidential one), and for all of them when the
    /// note is in no linked folder.
    ///
    /// # Errors
    ///
    /// Refused for more than 500 names.
    pub fn resolve_wikilinks(&self, memo_id: i64, names: &[String]) -> Result<Vec<Option<ResolvedLink>>> {
        if names.len() > MAX_NAMES {
            bail!("trop de liens à la fois (500 au plus)");
        }
        let nothing = || vec![None; names.len()];
        let Some(link) = self.inner.db.sync_link_of_memo(memo_id)? else { return Ok(nothing()) };
        let keys: Vec<String> = names.iter().map(|n| if n.len() > MAX_LABEL { String::new() } else { name_key(n.trim()) }).collect();
        let stems: HashSet<&str> = keys.iter().map(|k| stem_of(k)).filter(|s| !s.is_empty()).collect();
        if stems.is_empty() {
            return Ok(nothing());
        }
        let files = self.files_named(&link, &stems)?;
        let ids: Vec<Option<i64>> = keys.iter().map(|k| files.meant(k)).collect();
        let distinct: Vec<i64> = ids.iter().flatten().copied().collect::<HashSet<_>>().into_iter().collect();
        let refs: Vec<LinkRef> = distinct.iter().map(|id| LinkRef { kind: LinkKind::Note, target: id.to_string() }).collect();
        // Read once more: made confidential or deleted in between, a note is not given.
        let shown: HashMap<i64, ResolvedLink> = distinct
            .into_iter()
            .zip(self.resolve_links(&refs)?)
            .filter(|(_, r)| r.status == LinkStatus::Found && !r.confidential)
            .collect();
        Ok(ids.into_iter().map(|id| shown.get(&id?).cloned()).collect())
    }

    /// What to type between `[[` and `]]` in the note `from` to name each of the notes `ids`: the
    /// shortest end of its file's path that means it alone. Nothing for a note with no file in the
    /// linked folder of `from` (yet), one a wikilink may not mean, or a path it cannot hold; nothing
    /// at all when `from` is in no linked folder, or has no file there (confidential).
    pub(crate) fn wikilink_names(&self, from: i64, ids: &[i64]) -> Result<HashMap<i64, String>> {
        let db = &self.inner.db;
        if ids.is_empty() || !db.memo_writable(from)? {
            return Ok(HashMap::new());
        }
        let Some(link) = db.sync_link_of_memo(from)? else { return Ok(HashMap::new()) };
        let paths: Vec<(i64, String)> = db.synced_paths(link.id)?.into_iter().filter(|(id, _)| ids.contains(id)).collect();
        let stems: HashSet<String> = paths.iter().map(|(_, p)| path_key(stem_of(p))).collect();
        let files = self.files_named(&link, &stems.iter().map(String::as_str).collect())?;
        Ok(paths.iter().filter_map(|(id, p)| Some((*id, wikilink_to(&name_for(&files, p, *id, 1)?)?))).collect())
    }

    /// How the notes of its linked folder name the note `memo_id`; `None` when none can.
    pub(crate) fn named_by(&self, memo_id: i64) -> Result<Option<NamedBy>> {
        let db = &self.inner.db;
        let Some((row, _)) = db.sync_row(memo_id)? else { return Ok(None) };
        let Some(path) = row.rel_path else { return Ok(None) };
        let stem = path_key(stem_of(&path));
        let mut targets = db.wikilink_targets(&stem)?;
        if targets.is_empty() {
            return Ok(None);
        }
        let Some(link) = db.sync_link(row.link_id)? else { return Ok(None) };
        let files = self.files_named(&link, &HashSet::from([stem.as_str()]))?;
        targets.retain(|t| files.meant(t) == Some(memo_id));
        Ok((!targets.is_empty()).then_some(NamedBy { targets, stem, project_id: link.project_id, folder_id: link.folder_id }))
    }
}
