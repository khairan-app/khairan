//! The reconcile planner (pure: no I/O, no database): what the database held at the last sync,
//! what the disk holds now and what was read of it → the actions that bring both sides in step.
//!
//! Rules: the Khairan side of a note changed when its revision is not the synced one or its file
//! is not where its title and folder put it; the disk side changed when the file's SHA-256 is not
//! the synced one. Both changed: a conflict (both versions kept). An edit beats a deletion on the
//! other side. A confidential note is never written. A partial view of the folder (truncated walk,
//! unreadable sub-folder, root gone) never trashes anything, and neither does a pass that sees
//! many files disappear at once (the link pauses and asks).

pub(crate) mod taking;

use super::format::{DiskNote, folder_dir_name, name_key, note_file_name};
use crate::db::memo_sync::{LinkRow, ScopeNote, Stray, SyncRow};
use crate::model::{MemoFolder, MemoSyncFileError, MemoSyncState};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Files gone in one pass above which (and above [`MASS_DELETION_SHARE`]) the link pauses.
pub(crate) const MASS_DELETION_FILES: usize = 20;
/// Part of a link's files (one in five) gone in one pass above which (and above
/// [`MASS_DELETION_FILES`]) the link pauses.
const MASS_DELETION_SHARE: usize = 5;

/// A Markdown file of a linked folder, as a walk saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiskStat {
    /// POSIX, relative to the linked folder.
    pub rel_path: String,
    pub size: u64,
    pub mtime_ns: i64,
}

/// What a walk of a linked folder saw.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DiskView {
    pub stats: Vec<DiskStat>,
    /// `false`: the walk was cut (limits) or a sub-folder could not be read: what it did not see
    /// may still be there.
    pub complete: bool,
    /// The folder is gone or is not a folder.
    pub root_missing: bool,
    /// Nothing at all is in the folder, not even a hidden file.
    pub bare: bool,
    /// The other files whose name the walk was asked for ([`super::disk::walk_for`]).
    pub files: Vec<DiskStat>,
    /// Temporary files of writes a crash interrupted (`.<name>.khairan-tmp`), removed at the pass.
    pub leftovers: Vec<String>,
    /// Of a save's pass ([`super::narrow`]), which has the stat of the saved notes' files only: the
    /// other paths that are taken, and the folders that are there.
    pub names: Vec<String>,
    pub dirs: Vec<String>,
}

/// A file read for a pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadFile {
    pub rel_path: String,
    /// SHA-256 of its bytes.
    pub sha256: String,
    /// What it says, or why it is refused (localized).
    pub note: Result<DiskNote, String>,
}

impl ReadFile {
    /// What the plan needs of it (its hash, its id, whether it could be read), without its text:
    /// a pass keeps thousands of files in hand, and reads again the few it applies.
    pub(crate) fn light(mut self) -> ReadFile {
        if let Ok(n) = &mut self.note {
            n.body = String::new();
            n.extras = Vec::new();
            n.tags = Vec::new();
            n.title = None;
        }
        self
    }
}

/// A synced note of another link whose id a file of this one holds: moved between linked folders
/// when its file there is gone, a copy of it otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Elsewhere {
    pub memo: i64,
    pub link: i64,
    /// The revision it was synced at there.
    pub revision: i64,
    pub deleted: bool,
    /// Its file in the other folder is still there.
    pub present: bool,
}

/// What the database holds for a link, read before the disk.
#[derive(Debug, Clone)]
pub(crate) struct Snapshot {
    pub link: LinkRow,
    pub notes: Vec<ScopeNote>,
    pub rows: Vec<SyncRow>,
    pub folders: Vec<MemoFolder>,
    /// Ids of the files read that a note of another link holds.
    pub elsewhere: HashMap<String, Elsewhere>,
    /// Of a folder taken from another device ([`taking`]): the other ids of the files read that a note has or had.
    pub strays: HashMap<String, Stray>,
    /// First pass only: notes an import made from a file of this folder, by its path: the note,
    /// the file's SHA-256 then, and when it was imported.
    pub origins: HashMap<String, (i64, String, String)>,
    /// The user chose to trash the notes of the files gone at once (`resume_memo_sync`): the
    /// mass-deletion guard does not pause this pass.
    pub deletions_confirmed: bool,
    /// Notes this link sent to the trash lately because their file disappeared
    /// ([`TRASH_WINDOW`](super::poll::TRASH_WINDOW)): a removal trickling over many passes counts
    /// as one for the mass-deletion guard.
    pub recently_trashed: usize,
}

/// What a pass looks at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Everything: the start-up check, a new link, a resume.
    All,
    /// These notes only (saved in Khairan): no import, no trash.
    Notes(Vec<i64>),
    /// These files changed on disk and settled, or stayed gone past their grace (live detection,
    /// `poll`): only they are read, and only the notes they belong to (by their row or by the id
    /// a file read holds) are planned; a file gone is trashed only if it is among `paths`.
    Paths {
        paths: Vec<String>,
        /// Files gone and still within their grace: never trashed by this pass, but counted by
        /// the mass-deletion guard with the files gone of `paths`.
        gone_later: Vec<String>,
    },
}

/// One step of a pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// Render the note to its file.
    Write { memo: i64, rel_path: String },
    /// Rename the note's file (its title or folder changed).
    Move { memo: i64, from: String, to: String },
    /// Remove the note's file: into the vault's `.trash/` or deleted; its row kept without a file,
    /// or dropped.
    Remove { memo: i64, rel_path: String, to_trash: bool, keep_row: bool },
    /// A new file: a new note (its id when it is free).
    Import { rel_path: String, uid: Option<String> },
    /// A note an import made from this file, unchanged on both sides since: linked to it.
    Adopt { memo: i64, rel_path: String },
    /// The file's version goes to the note (made on `base_revision`).
    ApplyDisk { memo: i64, rel_path: String, base_revision: i64 },
    /// Both changed: the note keeps its text, the file's becomes a copy.
    Conflict { memo: i64, rel_path: String },
    /// The file was removed: the note goes to the trash.
    Trash { memo: i64 },
    /// The file of a note another device deleted is gone too: nothing is kept of it.
    Forget { memo: i64 },
    /// The note is in the trash but its file changed: it comes back.
    Restore { memo: i64, rel_path: String, apply_disk: bool },
    /// The file moved to another folder: the note goes to the matching note folder.
    MoveNote { memo: i64, dir: String },
    /// Write the note's id into its file (nothing else changes).
    WriteId { memo: i64, rel_path: String },
    /// The file is the note's, whoever wrote it last and whenever ([`taking`]).
    Meet { memo: i64, rel_path: String },
    /// The file is not the one of a note of the link ([`taking`]): `memo` is somewhere else, is confidential or has another file.
    /// `is_ours`: a device wrote it. Any other one is a copy that the user made.
    Leave { memo: i64, rel_path: String, is_ours: bool },
    /// Another device deleted the note of the file for good ([`taking`]): into the vault's `.trash/` or deleted.
    PutAway { rel_path: String, to_trash: bool },
    /// The note's file is not where its row says ([`taking`]).
    Lose { memo: i64 },
}

impl Action {
    /// The note it is about (`None` for a new file).
    pub(crate) fn memo(&self) -> Option<i64> {
        match self {
            Action::Import { .. } | Action::PutAway { .. } => None,
            Action::Write { memo, .. }
            | Action::Move { memo, .. }
            | Action::Remove { memo, .. }
            | Action::Adopt { memo, .. }
            | Action::ApplyDisk { memo, .. }
            | Action::Conflict { memo, .. }
            | Action::Trash { memo }
            | Action::Forget { memo }
            | Action::Restore { memo, .. }
            | Action::MoveNote { memo, .. }
            | Action::WriteId { memo, .. }
            | Action::Meet { memo, .. }
            | Action::Leave { memo, .. }
            | Action::Lose { memo } => Some(*memo),
        }
    }
}

/// The outcome of [`plan`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Plan {
    pub actions: Vec<Action>,
    /// The link pauses in this state.
    pub pause: Option<MemoSyncState>,
    /// Files gone that wait for the user ([`MemoSyncState::PausedDeletions`]).
    pub pending_deletions: i64,
    /// Files that could not be read.
    pub errors: Vec<MemoSyncFileError>,
    /// A pass for some notes saw something only a full pass can settle (a file gone).
    pub needs_full: bool,
    /// The note folder of each folder of the disk the plan knows (`""`: the link's root).
    pub dirs: HashMap<String, Option<i64>>,
    /// Notes matched to their file by the import that made them (first pass).
    pub origins: HashSet<i64>,
}

fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

fn file_name_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or(rel, |(_, f)| f)
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

pub(super) fn instant(s: &str) -> Option<jiff::Timestamp> {
    khairan_protocol::parse_rfc3339(s).map(|z| z.timestamp())
}

fn in_scope(scope: &Scope, memo: i64) -> bool {
    match scope {
        Scope::Notes(ids) => ids.contains(&memo),
        Scope::All | Scope::Paths { .. } => true,
    }
}

/// The files a [`Scope::Paths`] pass is about (`None` for the other scopes).
fn scope_paths(scope: &Scope) -> Option<HashSet<&str>> {
    match scope {
        Scope::Paths { paths, .. } => Some(paths.iter().map(String::as_str).collect()),
        Scope::All | Scope::Notes(_) => None,
    }
}

/// The files a pass must read: those without a row, and those whose size or modification time is
/// not the synced one (for a pass of some notes: their files only). Sorted.
pub(crate) fn files_to_read(s: &Snapshot, d: &DiskView, scope: &Scope) -> Vec<String> {
    let by_path: HashMap<&str, &SyncRow> = s.rows.iter().filter_map(|r| Some((r.rel_path.as_deref()?, r))).collect();
    let only = scope_paths(scope);
    let mut out: Vec<String> = d
        .stats
        .iter()
        .filter(|st| only.as_ref().is_none_or(|o| o.contains(st.rel_path.as_str())))
        .filter(|st| match by_path.get(st.rel_path.as_str()) {
            Some(row) => {
                in_scope(scope, row.memo_id)
                    && (row.disk_size != i64::try_from(st.size).ok() || row.disk_mtime_ns != Some(st.mtime_ns) || row.disk_sha256.is_none())
            }
            None => !matches!(scope, Scope::Notes(_)),
        })
        .map(|st| st.rel_path.clone())
        .collect();
    out.sort();
    out
}

/// The paths that are taken: the files of the folder and those the rows have.
fn paths_of<'a>(s: &'a Snapshot, d: &'a DiskView) -> impl Iterator<Item = &'a str> {
    let files = d.stats.iter().map(|st| st.rel_path.as_str()).chain(d.names.iter().map(String::as_str));
    files.chain(s.rows.iter().filter_map(|r| r.rel_path.as_deref()))
}

/// The disk folder of each note folder of the link (`""`: the link's root), the existing disk
/// folders of the same name (case aside) kept as they are spelled.
pub(super) fn folder_dirs(s: &Snapshot, d: &DiskView) -> HashMap<Option<i64>, String> {
    let mut existing: HashSet<String> = d.dirs.iter().cloned().collect();
    let paths = paths_of(s, d);
    for p in paths {
        let mut dir = dir_of(p);
        while !dir.is_empty() {
            existing.insert(dir.to_string());
            dir = dir_of(dir);
        }
    }
    let root = s.link.folder_id;
    let mut children: HashMap<Option<i64>, Vec<&MemoFolder>> = HashMap::new();
    for f in &s.folders {
        if Some(f.id) == root {
            continue;
        }
        children.entry(f.parent_id).or_default().push(f);
    }
    for list in children.values_mut() {
        list.sort_by_key(|f| (f.position, f.id));
    }
    let mut out: HashMap<Option<i64>, String> = HashMap::new();
    out.insert(root, String::new());
    let mut queue = vec![root];
    while let Some(parent) = queue.pop() {
        let Some(list) = children.get(&parent) else { continue };
        let base = out.get(&parent).cloned().unwrap_or_default();
        // The disk folders directly under `base`.
        let mut under: Vec<&str> = existing.iter().filter(|e| dir_of(e) == base).map(|e| file_name_of(e)).collect();
        under.sort_unstable();
        let mut taken: HashSet<String> = under.iter().map(|n| name_key(n)).collect();
        let mut used: HashSet<String> = HashSet::new();
        let mut pending = Vec::new();
        for f in list {
            let safe = name_key(&crate::export::vault::safe_title(&f.name));
            let matched = under.iter().find(|n| {
                let key = name_key(n);
                !used.contains(&key)
                    && (crate::core::imported_folder_name(n).is_some_and(|m| name_key(&m) == name_key(&f.name)) || key == safe)
            });
            match matched {
                Some(n) => {
                    used.insert(name_key(n));
                    out.insert(Some(f.id), join(&base, n));
                    queue.push(Some(f.id));
                }
                None => pending.push(*f),
            }
        }
        for f in pending {
            let name = folder_dir_name(&f.name, &mut taken);
            out.insert(Some(f.id), join(&base, &name));
            queue.push(Some(f.id));
        }
    }
    out
}

/// Where each live, public note of the link's scope belongs: its folder's disk folder, and its
/// row's file name while its title is the synced one, else a name from its title free in that
/// folder (never one a file on disk has).
fn expected_paths(s: &Snapshot, d: &DiskView, dirs: &HashMap<Option<i64>, String>) -> HashMap<i64, String> {
    let rows: HashMap<i64, &SyncRow> = s.rows.iter().map(|r| (r.memo_id, r)).collect();
    let mut taken: HashMap<String, HashSet<String>> = HashMap::new();
    for p in paths_of(s, d) {
        taken.entry(name_key(dir_of(p))).or_default().insert(name_key(file_name_of(p)));
    }
    let mut notes: Vec<&ScopeNote> = s.notes.iter().filter(|n| !n.deleted && !n.secret).collect();
    notes.sort_by_key(|n| n.id);
    let mut out = HashMap::new();
    let mut later = Vec::new();
    // Files that keep their name where they are first, then those that move, then new names.
    for n in &notes {
        let Some(dir) = dirs.get(&n.folder_id) else { continue };
        match rows.get(&n.id).and_then(|r| Some((r, r.rel_path.as_deref()?))) {
            Some((r, rel)) if r.synced_title == n.title && dir_of(rel) == dir => {
                out.insert(n.id, rel.to_string());
            }
            _ => later.push((*n, dir.clone())),
        }
    }
    let mut fresh = Vec::new();
    for (n, dir) in later {
        let names = taken.entry(name_key(&dir)).or_default();
        match rows.get(&n.id).and_then(|r| Some((r, r.rel_path.as_deref()?))) {
            Some((r, rel)) if r.synced_title == n.title && !names.contains(&name_key(file_name_of(rel))) => {
                names.insert(name_key(file_name_of(rel)));
                out.insert(n.id, join(&dir, file_name_of(rel)));
            }
            _ => fresh.push((n, dir)),
        }
    }
    for (n, dir) in fresh {
        let names = taken.entry(name_key(&dir)).or_default();
        let own =
            rows.get(&n.id).and_then(|r| r.rel_path.as_deref()).filter(|rel| dir_of(rel) == dir).map(|rel| name_key(file_name_of(rel)));
        if let Some(own) = &own {
            names.remove(own);
        }
        let name = note_file_name(&n.title, &n.display_title, names);
        // Its current file stays taken for the others of this pass: it is moved, not freed, first.
        if let Some(own) = own {
            names.insert(own);
        }
        out.insert(n.id, join(&dir, &name));
    }
    out
}

/// The note `memo`'s file on disk this pass: its row's file, or the file its id moved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found<'a> {
    At(&'a str),
    None,
}

/// The notes an import made from a file of the folder, each with that file (`matches`): linked to it.
fn plan_origins(
    s: &Snapshot,
    reads: &BTreeMap<&str, &ReadFile>,
    notes: &HashMap<i64, &ScopeNote>,
    mut matches: Vec<(&str, i64)>,
    p: &mut Plan,
) {
    matches.sort_unstable();
    for (path, m) in matches {
        let Some(n) = notes.get(&m) else { continue };
        let Some((_, sha, imported_at)) = s.origins.get(path) else { continue };
        let disk_changed = reads.get(path).is_some_and(|r| &r.sha256 != sha);
        let note_changed = match (instant(&n.updated_at), instant(imported_at)) {
            (Some(u), Some(i)) => u > i,
            _ => false,
        };
        let rel_path = path.to_string();
        p.origins.insert(m);
        match (disk_changed, note_changed) {
            (false, false) => p.actions.push(Action::Adopt { memo: m, rel_path }),
            (true, false) => p.actions.push(Action::ApplyDisk { memo: m, rel_path, base_revision: n.revision }),
            (false, true) => {
                p.actions.push(Action::WriteId { memo: m, rel_path: rel_path.clone() });
                p.actions.push(Action::Write { memo: m, rel_path });
            }
            (true, true) => p.actions.push(Action::Conflict { memo: m, rel_path }),
        }
    }
}

/// The actions that bring the link's notes and folder in step.
pub(crate) fn plan(s: &Snapshot, d: &DiskView, read: &[ReadFile], scope: &Scope) -> Plan {
    let mut p = Plan::default();
    if d.root_missing {
        p.pause = Some(MemoSyncState::Missing);
        return p;
    }
    if s.link.state.paused() {
        return p;
    }
    let dirs = folder_dirs(s, d);
    p.dirs = dirs.iter().map(|(f, dir)| (dir.clone(), *f)).collect();
    let expected = expected_paths(s, d, &dirs);
    let notes: HashMap<i64, &ScopeNote> = s.notes.iter().map(|n| (n.id, n)).collect();
    let by_uid: HashMap<&str, &ScopeNote> = s.notes.iter().filter_map(|n| Some((n.uid.as_deref()?, n))).collect();
    let rows: HashMap<i64, &SyncRow> = s.rows.iter().map(|r| (r.memo_id, r)).collect();
    let row_at: HashMap<&str, i64> = s.rows.iter().filter_map(|r| Some((r.rel_path.as_deref()?, r.memo_id))).collect();
    let on_disk: HashSet<&str> = d.stats.iter().map(|st| st.rel_path.as_str()).collect();
    let reads: BTreeMap<&str, &ReadFile> =
        read.iter().filter(|r| on_disk.contains(r.rel_path.as_str())).map(|r| (r.rel_path.as_str(), r)).collect();
    let first_pass = s.link.last_sync_at.is_none();
    // None of the link's files is there and no file read holds the id of one of its notes: an
    // empty mount point (a drive not mounted), not a removal of everything.
    let gone = |memo: i64| notes.get(&memo).is_some_and(|n| n.gone);
    let rowed: Vec<&str> = s.rows.iter().filter(|r| !gone(r.memo_id)).filter_map(|r| r.rel_path.as_deref()).collect();
    let ours = |r: &&ReadFile| r.note.as_ref().is_ok_and(|n| n.uid.as_deref().is_some_and(|u| by_uid.contains_key(u)));
    if d.complete && !s.deletions_confirmed && !rowed.is_empty() && !rowed.iter().any(|p| on_disk.contains(p)) && !reads.values().any(ours)
    {
        p.pause = Some(MemoSyncState::Missing);
        return p;
    }

    // Which note each file read belongs to (by id first, then by its row's path), which are new.
    let mut owner: HashMap<&str, i64> = HashMap::new();
    let mut imports: Vec<(&str, Option<String>)> = Vec::new();
    let mut origin_matches: Vec<(&str, i64)> = Vec::new();
    let mut foreign: Vec<(&str, Elsewhere)> = Vec::new();
    // Files claiming each note id, in path order.
    let mut claims: BTreeMap<i64, Vec<&str>> = BTreeMap::new();
    for (path, r) in &reads {
        let note = match &r.note {
            Ok(n) => n,
            Err(e) => {
                p.errors.push(MemoSyncFileError { path: (*path).to_string(), error: e.clone() });
                // Its note, if it has one, keeps its file: nothing is planned for it.
                if let Some(m) = row_at.get(path) {
                    owner.insert(path, *m);
                }
                continue;
            }
        };
        let by_id = note.uid.as_deref().and_then(|u| by_uid.get(u)).map(|n| n.id);
        match (by_id, note.uid.as_deref().and_then(|u| s.elsewhere.get(u))) {
            (Some(m), _) => claims.entry(m).or_default().push(path),
            (None, Some(e)) if !matches!(scope, Scope::Notes(_)) => foreign.push((path, *e)),
            _ => match row_at.get(path) {
                Some(m) => claims.entry(*m).or_default().push(path),
                None if matches!(scope, Scope::Notes(_)) => {}
                None => match s.origins.get(*path).filter(|_| first_pass && !rows.contains_key(&s.origins[*path].0)) {
                    Some((m, _, _)) if notes.get(m).is_some_and(|n| !n.deleted) => origin_matches.push((path, *m)),
                    _ => imports.push((path, note.uid.clone().filter(|u| !by_uid.contains_key(u.as_str())))),
                },
            },
        }
    }
    // A file not read is its row's note's (unchanged since the last sync).
    for st in &d.stats {
        if !reads.contains_key(st.rel_path.as_str())
            && let Some(m) = row_at.get(st.rel_path.as_str())
        {
            claims.entry(*m).or_default().push(st.rel_path.as_str());
        }
    }
    // One file per note: its row's own, else the first; the others are copies.
    for (m, mut paths) in claims {
        paths.sort_unstable();
        paths.dedup();
        let keep = rows.get(&m).and_then(|r| r.rel_path.as_deref()).filter(|rel| paths.contains(rel)).unwrap_or(paths[0]);
        owner.insert(keep, m);
        for path in paths.into_iter().filter(|p| *p != keep) {
            imports.push((path, None));
        }
    }
    let found: HashMap<i64, &str> = owner.iter().map(|(path, m)| (*m, *path)).collect();
    // A pass of some files: the notes they belong to, by their row or by the id a file holds.
    let touched: Option<HashSet<i64>> = scope_paths(scope).map(|only| {
        let by_row = s.rows.iter().filter(|r| r.rel_path.as_deref().is_some_and(|p| only.contains(p))).map(|r| r.memo_id);
        let by_file = owner.iter().filter(|(p, _)| only.contains(**p)).map(|(_, m)| *m);
        by_row.chain(by_file).collect()
    });
    let changed_on_disk = |path: &str, row: Option<&SyncRow>| -> bool {
        match reads.get(path) {
            Some(r) => r.note.is_ok() && row.and_then(|r| r.disk_sha256.as_deref()) != Some(r.sha256.as_str()),
            None => row.is_none(),
        }
    };

    let mut trashes = Vec::new();
    let mut ids: Vec<i64> = s.notes.iter().map(|n| n.id).chain(s.rows.iter().map(|r| r.memo_id)).collect();
    ids.sort_unstable();
    ids.dedup();
    let mut fresh_writes = Vec::new();
    for id in ids {
        if !in_scope(scope, id) || touched.as_ref().is_some_and(|t| !t.contains(&id)) {
            continue;
        }
        let row = rows.get(&id).copied();
        let file = found.get(&id).map_or(Found::None, |p| Found::At(p));
        if let Found::At(path) = file
            && reads.get(path).is_some_and(|r| r.note.is_err())
        {
            continue;
        }
        let Some(n) = notes.get(&id) else {
            // Out of the link's scope (moved elsewhere in Khairan): its file goes. One written in
            // since is looked at first: what the user typed there is a note of its own.
            if let (Some(r), Found::At(path)) = (row, file) {
                let rel_path = path.to_string();
                if changed_on_disk(path, Some(r)) {
                    p.actions.extend([Action::Leave { memo: id, rel_path, is_ours: true }, Action::Forget { memo: id }]);
                } else {
                    p.actions.push(Action::Remove { memo: id, rel_path, to_trash: true, keep_row: false });
                }
            }
            continue;
        };
        let note_changed = row.is_none_or(|r| r.synced_revision != n.revision);
        let Some(row) = row else {
            // No row: a note of Khairan not written yet, or one whose file came back with its id.
            match file {
                Found::At(path) if n.deleted => {
                    p.actions.push(Action::Restore { memo: id, rel_path: path.to_string(), apply_disk: true });
                }
                Found::At(path) => {
                    p.actions.push(Action::ApplyDisk { memo: id, rel_path: path.to_string(), base_revision: n.revision });
                    if n.secret {
                        p.actions.push(Action::Remove { memo: id, rel_path: path.to_string(), to_trash: false, keep_row: true });
                    }
                }
                Found::None if !n.deleted && !n.secret && !origin_matches.iter().any(|(_, m)| *m == id) => {
                    if let Some(to) = expected.get(&id) {
                        fresh_writes.push(Action::Write { memo: id, rel_path: to.clone() });
                    }
                }
                Found::None => {}
            }
            continue;
        };
        match file {
            Found::At(path) => {
                let disk_changed = changed_on_disk(path, Some(row));
                let disk_moved = row.rel_path.as_deref() != Some(path);
                if n.deleted {
                    if disk_changed && n.gone {
                        imports.push((path, n.uid.clone()));
                    } else if disk_changed {
                        p.actions.push(Action::Restore { memo: id, rel_path: path.to_string(), apply_disk: true });
                    } else {
                        p.actions.push(Action::Remove { memo: id, rel_path: path.to_string(), to_trash: true, keep_row: !n.gone });
                    }
                    continue;
                }
                if n.secret {
                    if disk_changed || disk_moved {
                        // Made on the synced revision: an edit in Khairan since makes it a conflict
                        // (both texts kept), never a text lost. The file goes only once applied.
                        let base_revision = if disk_changed { row.synced_revision } else { n.revision };
                        p.actions.push(Action::ApplyDisk { memo: id, rel_path: path.to_string(), base_revision });
                    }
                    p.actions.push(Action::Remove { memo: id, rel_path: path.to_string(), to_trash: false, keep_row: true });
                    continue;
                }
                if disk_changed && note_changed {
                    p.actions.push(Action::Conflict { memo: id, rel_path: path.to_string() });
                    continue;
                }
                if disk_moved {
                    p.actions.push(Action::ApplyDisk { memo: id, rel_path: path.to_string(), base_revision: n.revision });
                    let dir = dir_of(path);
                    if dirs.get(&n.folder_id).map(String::as_str) != Some(dir) {
                        p.actions.push(Action::MoveNote { memo: id, dir: dir.to_string() });
                    }
                    if note_changed {
                        p.actions.push(Action::Write { memo: id, rel_path: path.to_string() });
                    }
                    continue;
                }
                if disk_changed {
                    p.actions.push(Action::ApplyDisk { memo: id, rel_path: path.to_string(), base_revision: n.revision });
                    continue;
                }
                let Some(to) = expected.get(&id) else { continue };
                if to != path {
                    p.actions.push(Action::Move { memo: id, from: path.to_string(), to: to.clone() });
                }
                if note_changed {
                    p.actions.push(Action::Write { memo: id, rel_path: to.clone() });
                }
            }
            Found::None => {
                if row.rel_path.is_none() {
                    // No file yet (a note withheld while confidential, or trashed): written now.
                    if !n.deleted
                        && !n.secret
                        && let Some(to) = expected.get(&id)
                    {
                        p.actions.push(Action::Write { memo: id, rel_path: to.clone() });
                    }
                    continue;
                }
                if (n.deleted && !n.gone) || n.secret {
                    continue;
                }
                if matches!(scope, Scope::Notes(_)) {
                    // Gone, or renamed on disk: only a full pass can tell.
                    p.needs_full = true;
                    continue;
                }
                if !d.complete {
                    continue;
                }
                if n.gone {
                    p.actions.push(Action::Forget { memo: id });
                } else if note_changed {
                    // An edit in Khairan beats the file's removal.
                    if let Some(to) = expected.get(&id) {
                        p.actions.push(Action::Write { memo: id, rel_path: to.clone() });
                    }
                } else {
                    trashes.push(Action::Trash { memo: id });
                }
            }
        }
    }

    for (path, e) in foreign {
        if e.present {
            // Its file is still in the other folder: this one is a copy, a note of its own.
            imports.push((path, None));
            continue;
        }
        if e.deleted {
            p.actions.push(Action::Restore { memo: e.memo, rel_path: path.to_string(), apply_disk: true });
        } else {
            p.actions.push(Action::ApplyDisk { memo: e.memo, rel_path: path.to_string(), base_revision: e.revision });
        }
        p.actions.push(Action::MoveNote { memo: e.memo, dir: dir_of(path).to_string() });
    }
    plan_origins(s, &reads, &notes, origin_matches, &mut p);
    imports.sort();
    imports.dedup();
    for (path, uid) in imports {
        p.actions.push(Action::Import { rel_path: path.to_string(), uid });
    }
    p.actions.extend(fresh_writes);

    let with_file = s.rows.iter().filter(|r| r.rel_path.is_some()).count();
    // Files gone that a later pass of some files would trash (still within their grace, their
    // note found nowhere else): a removal spread over a few polls counts as one.
    let later = match scope {
        Scope::Paths { gone_later, .. } if !trashes.is_empty() => {
            let later: HashSet<&str> = gone_later.iter().map(String::as_str).collect();
            s.rows
                .iter()
                .filter(|r| r.rel_path.as_deref().is_some_and(|p| later.contains(p)) && !found.contains_key(&r.memo_id))
                .filter(|r| notes.get(&r.memo_id).is_some_and(|n| !n.deleted && !n.secret))
                .count()
        }
        _ => 0,
    };
    // And those trashed lately, out of the files the link had before them.
    let gone = trashes.len() + later + s.recently_trashed;
    let had = with_file + s.recently_trashed;
    if !s.deletions_confirmed && !trashes.is_empty() && gone > MASS_DELETION_FILES && gone * MASS_DELETION_SHARE > had {
        p.pause = Some(MemoSyncState::PausedDeletions);
        p.pending_deletions = i64::try_from(trashes.len() + later).unwrap_or(i64::MAX);
        p.actions.clear();
        return p;
    }
    p.actions.extend(trashes);
    p
}
