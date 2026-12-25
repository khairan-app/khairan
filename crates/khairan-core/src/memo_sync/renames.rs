//! The wikilinks of a linked folder follow the notes Khairan renames (#1279). When a pass is about to
//! rename a note's file, the notes that name it by a `[[Name]]` are recorded; once the title has
//! settled (it is saved while it is typed), the name is written again in them: the name only, its
//! heading and its label kept. A file renamed on disk changes nothing here: the tool that renamed
//! it (Obsidian) updates its links itself.
//!
//! Past [`MAX_UNASKED`] notes, nothing is changed before the user says so
//! ([`Core::update_renamed_wikilinks`]). The notes are changed in the database like by any edit
//! (their revision checked), and their files follow at the next passes.

use super::format::name_key;
use super::plan::Action;
use super::run::{SETTINGS_ROUTE, now_secs};
use super::wikilinks::{Files, path_key, stem_of};
use crate::core::{Core, MemoConflict, checked_body};
use crate::db::memo_sync::{LinkRow, SyncRow};
use crate::db::memos::MemoChange;
use crate::db::wikilink_renames::LeftBehind;
use crate::events::{CoreEvent, MemosChanged};
use crate::i18n::tr;
use crate::inbound::links::{rename_wikilinks, strip_markdown_ext};
use crate::model::{MemoSyncLink, MemoSyncState, PendingWikilinks};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

/// A note's wikilinks follow its new name this long after its last rename.
pub(crate) const RENAME_SETTLED: Duration = Duration::from_secs(15);

/// Most notes changed at once without asking.
pub(crate) const MAX_UNASKED: usize = 10;

/// Times a note is read again when it is saved while its links are being written.
const MAX_TRIES: usize = 3;

/// The files a pass renames or moves, and what their old names meant before it.
#[derive(Debug)]
pub(crate) struct Renamed {
    /// Every note whose file is renamed.
    notes: Vec<i64>,
    /// Those that had their old name long enough for a link to mean them by it: that name's key.
    named: Vec<(i64, String)>,
    /// The files as they were named, those a wikilink could mean.
    files: Files,
}

/// A name to write instead of an old one, and the note both mean.
#[derive(Debug)]
struct NewName {
    memo: i64,
    name: String,
}

/// What to write in the notes that name a renamed note by its old name.
#[derive(Debug, Default)]
struct Edits {
    /// Per note to change: the old names it holds (as `memo_wikilinks.target`).
    notes: BTreeMap<i64, HashMap<String, NewName>>,
    /// The renamed notes these names are about, the last renamed first.
    renamed: Vec<i64>,
}

/// What became of one note to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Renaming {
    Changed,
    /// It holds none of the old names, or none that may be written.
    Nothing,
    TooLong,
    /// Saved by someone else at every try.
    Busy,
}

/// What became of the notes to change.
#[derive(Debug, Default)]
struct Written {
    changed: usize,
    /// Not changed: saved all the time meanwhile, or a database error. To try again.
    failed: Vec<i64>,
    /// Not changed, and will not be: too long with the new name.
    refused: Vec<i64>,
}

/// The shortest end of `path` (no `.md`) that means the note `memo` among `files`, of `parts`
/// folders and name at least: a name typed with its folder keeps one.
pub(super) fn name_for(files: &Files, path: &str, memo: i64, parts: usize) -> Option<String> {
    let path = strip_markdown_ext(path);
    // Its ends, the shortest first: the name, then with one folder more each time.
    let mut ends: Vec<&str> = path.rmatch_indices('/').map(|(at, _)| &path[at + 1..]).collect();
    ends.push(path);
    let first = parts.clamp(1, ends.len()) - 1;
    ends[first..].iter().find(|n| files.meant(&name_key(n)) == Some(memo)).map(ToString::to_string)
}

impl Core {
    /// The files of `link` that `actions` rename or move because their note was, in Khairan; `None`
    /// when there are none. A file already renamed on disk is not one of them.
    pub(crate) fn renamed_files(&self, link: &LinkRow, actions: &[Action], rows: &[SyncRow]) -> Result<Option<Renamed>> {
        let from_disk: HashSet<i64> =
            actions.iter().filter_map(|a| if let Action::ApplyDisk { memo, .. } = a { Some(*memo) } else { None }).collect();
        let mut goes: HashMap<i64, &str> = HashMap::new();
        for a in actions {
            match a {
                // A `Write` elsewhere than its row's file: the file was gone, and the note's edit wins.
                Action::Move { memo, to: path, .. } | Action::Write { memo, rel_path: path } if !from_disk.contains(memo) => {
                    goes.insert(*memo, path);
                }
                _ => {}
            }
        }
        if goes.is_empty() {
            return Ok(None);
        }
        let now = now_secs();
        let settled = i64::try_from(RENAME_SETTLED.as_secs()).unwrap_or(i64::MAX);
        let (mut notes, mut named) = (Vec::new(), Vec::new());
        for row in rows {
            let (Some(to), Some(from)) = (goes.get(&row.memo_id), row.rel_path.as_deref()) else { continue };
            let from = path_key(from);
            // A name changed in case or Unicode form only still means the note.
            if from == path_key(to) {
                continue;
            }
            notes.push(row.memo_id);
            // A title is saved while it is typed: a name it only went through is not what a link
            // that happens to hold it meant.
            if !row.named_at.is_some_and(|at| (0..settled).contains(&(now - at))) {
                named.push((row.memo_id, from));
            }
        }
        if notes.is_empty() {
            return Ok(None);
        }
        let files = self.files_named(link, &named.iter().map(|(_, from)| stem_of(from)).collect())?;
        Ok(Some(Renamed { notes, named, files }))
    }

    /// Records which notes of `link` name the files of `renamed` by their old name, as their texts
    /// are now. Nothing is recorded twice.
    pub(crate) fn record_renames(&self, link: &LinkRow, renamed: &Renamed) -> Result<()> {
        let db = &self.inner.db;
        let mut targets: HashMap<&str, Vec<String>> = HashMap::new();
        let mut meant: Vec<(i64, String)> = Vec::new();
        for (id, from) in &renamed.named {
            let stem = stem_of(from);
            if !targets.contains_key(stem) {
                targets.insert(stem, db.wikilink_targets(stem)?);
            }
            let named = targets.get(stem).into_iter().flatten();
            meant.extend(named.filter(|t| renamed.files.meant(t) == Some(*id)).map(|t| (*id, t.clone())));
        }
        db.record_wikilink_renames(link, &renamed.notes, &meant)
    }

    /// What to write in the notes of `link` that name one of the notes `memos` by an old name.
    /// Nothing for a note that has that name again, or that a wikilink may no longer mean (in the
    /// trash, confidential, out of the link).
    fn wikilink_edits(&self, link: &LinkRow, memos: &[i64]) -> Result<Edits> {
        let db = &self.inner.db;
        let left: Vec<LeftBehind> = db.wikilinks_left_behind(link, memos)?;
        if left.is_empty() {
            return Ok(Edits::default());
        }
        let wanted: HashSet<i64> = left.iter().map(|l| l.memo).collect();
        let paths: HashMap<i64, String> = db.synced_paths(link.id)?.into_iter().filter(|(id, _)| wanted.contains(id)).collect();
        let stems: HashSet<String> =
            paths.values().map(|p| path_key(stem_of(p))).chain(left.iter().map(|l| stem_of(&l.target).to_string())).collect();
        let files = self.files_named(link, &stems.iter().map(String::as_str).collect())?;
        let mut edits = Edits::default();
        let mut seen: HashSet<i64> = HashSet::new();
        for l in left {
            let Some(path) = paths.get(&l.memo) else { continue };
            if files.meant(&l.target) == Some(l.memo) {
                continue;
            }
            if let Some(name) = name_for(&files, path, l.memo, l.target.split('/').count()) {
                if seen.insert(l.memo) {
                    edits.renamed.push(l.memo);
                }
                edits.notes.entry(l.citer).or_default().insert(l.target, NewName { memo: l.memo, name });
            }
        }
        Ok(edits)
    }

    /// What waits for the user's choice in `link` ([`Core::update_renamed_wikilinks`]); `None` when
    /// nothing is left to write.
    pub(crate) fn pending_wikilinks(&self, link: &LinkRow) -> Result<Option<PendingWikilinks>> {
        let asked = self.inner.db.asked_renames(link.id)?;
        if asked.is_empty() {
            return Ok(None);
        }
        self.waiting_for_user(link, &self.wikilink_edits(link, &asked)?)
    }

    fn waiting_for_user(&self, link: &LinkRow, edits: &Edits) -> Result<Option<PendingWikilinks>> {
        let Some(&last) = edits.renamed.first() else { return Ok(None) };
        let count = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
        let title = self.inner.db.nameable_title(link, last)?;
        Ok(title.map(|title| PendingWikilinks { notes: count(edits.notes.len()), renamed: count(edits.renamed.len()), title }))
    }

    /// Writes the new names in the notes of `edits`, each on the revision just read. A note that
    /// cannot be saved keeps its links; the others are written all the same.
    fn write_renamed(&self, link: &LinkRow, edits: &Edits) -> Written {
        let mut written = Written::default();
        for (&id, names) in &edits.notes {
            match self.rename_in(link, id, names) {
                Ok(Renaming::Changed) => {
                    written.changed += 1;
                    self.inner.memo_sync.note_changed(id);
                }
                Ok(Renaming::Nothing) => {}
                Ok(Renaming::TooLong) => {
                    tracing::warn!("notes sync: wikilinks of note {id} not updated: too long with the new name");
                    written.refused.push(id);
                }
                Ok(Renaming::Busy) => written.failed.push(id),
                Err(e) => {
                    tracing::warn!("notes sync: wikilinks of note {id} not updated: {e:#}");
                    written.failed.push(id);
                }
            }
        }
        if written.changed > 0 {
            // Their files are queued just above: no full pass for this one.
            self.inner.memo_sync.own_change();
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        written
    }

    fn rename_in(&self, link: &LinkRow, id: i64, names: &HashMap<String, NewName>) -> Result<Renaming> {
        for _ in 0..MAX_TRIES {
            // Read just before each write: a note made confidential since gives its name to nobody.
            let mut ids: Vec<i64> = names.values().map(|n| n.memo).collect();
            ids.sort_unstable();
            ids.dedup();
            let nameable = self.inner.db.nameable_memos(link, &ids)?;
            let Some(memo) = self.inner.db.memo(id)? else { return Ok(Renaming::Nothing) };
            let body = rename_wikilinks(&memo.body, |name| {
                names.get(&name_key(name)).filter(|n| nameable.contains(&n.memo)).map(|n| n.name.clone())
            });
            if body == memo.body {
                return Ok(Renaming::Nothing);
            }
            let Ok(body) = checked_body(&body) else { return Ok(Renaming::TooLong) };
            let change = MemoChange { body: Some(&body), base_revision: Some(memo.revision), keep_date: true, ..Default::default() };
            match self.inner.db.update_memo(id, &change) {
                Ok((_, write)) => {
                    self.inner.stop_runs(&write.withdrawn);
                    return Ok(if write.changed { Renaming::Changed } else { Renaming::Nothing });
                }
                // Saved in between: read again.
                Err(e) if MemoConflict::find(&e) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(Renaming::Busy)
    }

    /// Writes the wikilinks of the notes renamed at least `settled` ago, link by link; past
    /// [`MAX_UNASKED`] notes in one link, asks the user instead. Paused links wait.
    pub(crate) fn settle_renames(&self, settled: Duration) {
        let due = match self.inner.db.settled_renames(settled) {
            Ok(due) => due,
            Err(e) => {
                tracing::warn!("notes sync: renamed notes not read: {e:#}");
                return;
            }
        };
        for (link, memos) in due {
            if let Err(e) = self.settle_link(link, &memos, settled) {
                tracing::warn!(link, "notes sync: wikilinks of renamed notes not updated: {e:#}");
            }
        }
    }

    fn settle_link(&self, link_id: i64, memos: &[i64], settled: Duration) -> Result<()> {
        let db = &self.inner.db;
        // No pass renames a file meanwhile.
        let lock = self.inner.memo_sync.pass_lock(link_id);
        let _one_at_a_time = lock.lock().unwrap_or_else(|e| e.into_inner());
        let Some(link) = db.sync_link(link_id)? else { return Ok(()) };
        if link.state != MemoSyncState::Active {
            return Ok(());
        }
        let mut edits = self.wikilink_edits(&link, memos)?;
        if edits.notes.len() <= MAX_UNASKED {
            // A note being typed in is left for later: changed now, its editor's next save would be
            // refused as a conflict.
            let mut later = db.memos_saved_within(&edits.notes.keys().copied().collect::<Vec<_>>(), settled)?;
            edits.notes.retain(|id, _| !later.contains(id));
            let written = self.write_renamed(&link, &edits);
            if written.changed > 0 {
                tracing::info!(link = link_id, "notes sync: wikilinks of {} notes follow the notes renamed", written.changed);
            }
            later.extend(written.failed);
            return db.forget_wikilink_renames(link_id, memos, &later);
        }
        // Asked about the notes with something to write only: the others have nothing left behind.
        let asked: HashSet<i64> = edits.renamed.iter().copied().collect();
        let nothing: Vec<i64> = memos.iter().copied().filter(|m| !asked.contains(m)).collect();
        db.forget_wikilink_renames(link_id, &nothing, &[])?;
        db.ask_wikilink_renames(link_id, &edits.renamed)?;
        let view = self.memo_sync_link(&link)?;
        if let Some(p) = &view.pending_wikilinks {
            let lang = self.settings().lang();
            self.inner.emit(CoreEvent::Notify {
                title: tr(lang, "Liens à mettre à jour", "Links to update"),
                body: tr(
                    lang,
                    "« {title} » a été renommée : {n} notes la citent encore par son ancien nom. Khairan attend votre accord pour les modifier.",
                    "“{title}” was renamed: {n} notes still cite it by its old name. Khairan waits for your go-ahead to change them.",
                )
                .replace("{n}", &p.notes.to_string())
                .replace("{title}", &p.title),
                route: Some(SETTINGS_ROUTE.into()),
            });
        }
        self.inner.emit(CoreEvent::MemoSync(view));
        Ok(())
    }

    /// The user's choice about the wikilinks that still name renamed notes by their old name in the
    /// link `id` (`MemoSyncLink::pending_wikilinks`): written with the new name (`update`), or left
    /// as they are for good. Nothing waiting: nothing changes. The notes that could not be written
    /// still wait in the link given back.
    ///
    /// # Errors
    ///
    /// « dossier synchronisé introuvable » for an unknown link, and database errors.
    pub fn update_renamed_wikilinks(&self, id: i64, update: bool) -> Result<MemoSyncLink> {
        let db = &self.inner.db;
        let lock = self.inner.memo_sync.pass_lock(id);
        let _one_at_a_time = lock.lock().unwrap_or_else(|e| e.into_inner());
        let link = db.sync_link(id)?.context("dossier synchronisé introuvable")?;
        let memos = db.asked_renames(id)?;
        let mut left = Vec::new();
        if update {
            let written = self.write_renamed(&link, &self.wikilink_edits(&link, &memos)?);
            left = written.failed;
            left.extend(written.refused);
        }
        db.forget_wikilink_renames(id, &memos, &left)?;
        let view = self.memo_sync_link(&link)?;
        self.inner.emit(CoreEvent::MemoSync(view.clone()));
        Ok(view)
    }

    /// Writes now the wikilinks of the notes renamed, as [`Core::settle_renames`] does a little
    /// after the last rename (performance tests).
    #[doc(hidden)]
    pub fn settle_renames_now(&self) {
        self.settle_renames(Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::MemoInput;
    use crate::memo_sync::plan::Scope;

    #[test]
    fn a_note_made_confidential_while_the_links_are_written_gives_its_name_to_nobody() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let project = core.create_project("Cygne").unwrap().project.id;
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::write(root.join("Budget.md"), "a\n").unwrap();
        std::fs::write(root.join("Journal.md"), "[[Budget]]\n").unwrap();
        let id = core.db().insert_sync_link(&root.to_string_lossy(), Some(project), None).unwrap();
        core.reconcile_link(id, &Scope::All).unwrap();
        let of = |rel: &str| core.db().synced_paths(id).unwrap().into_iter().find(|(_, p)| p == rel).unwrap().0;
        let (budget, journal) = (of("Budget.md"), of("Journal.md"));
        core.update_memo(budget, MemoInput { title: Some("Entretien".into()), ..Default::default() }).unwrap();
        core.reconcile_link(id, &Scope::All).unwrap();
        let link = core.db().sync_link(id).unwrap().unwrap();
        let edits = core.wikilink_edits(&link, &[budget]).unwrap();
        assert_eq!(edits.notes.len(), 1);
        core.update_memo(budget, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
        assert_eq!(core.write_renamed(&link, &edits).changed, 0);
        assert_eq!(core.db().memo(journal).unwrap().unwrap().body, "[[Budget]]\n");
    }
}
