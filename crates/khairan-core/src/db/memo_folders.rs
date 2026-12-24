//! Nested folders of notes outside meetings (#1221): inside a project or outside any project.
//!
//! A folder carries no confidentiality of its own. Its project is its parent's, and its notes are
//! its project's: moving a folder to another project moves its sub-folders and its notes (trashed
//! ones included, so that a restored note never lands in another project's folder), with the
//! project rules of a note's move (a confidential project makes them confidential; leaving one never
//! makes anything public). Deleting a folder moves its notes, those of its sub-folders included, to
//! the 30-day trash (D-018) and removes the folders; a note restored later goes back to its
//! project's root.

use super::Db;
use super::links::{MEMO_CONFIDENTIAL, Seeds, spread};
use super::privacy::{Withdrawn, memos_withdrawn, project_flags};
use crate::model::{MemoFolder, MemoFolderRoot, MemoFolderTree};
use crate::now_iso;
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, Transaction};
use std::collections::HashMap;

/// Deepest folder: a folder at the root of a project (or of « No project ») is at depth 1.
pub(crate) const MAX_FOLDER_DEPTH: usize = 24;

/// Whether the database `c` has migration 046 (`memo_folders`, `memos.folder_id`): always true when
/// opened to write, checked on a read-only database (`steno mcp` does not migrate).
pub(crate) fn has_folders(c: &Connection) -> rusqlite::Result<bool> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok(true);
    }
    c.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'memo_folders')", [], |r| r.get(0))
}

/// A `SELECT` of the ids of the folder given as parameter `?{arg}` and of all its sub-folders: a walk
/// of `memo_folders_parent` from it.
pub(super) fn subtree_sql(arg: usize) -> String {
    format!(
        "WITH RECURSIVE sub(id) AS (SELECT ?{arg} UNION ALL SELECT f.id FROM memo_folders f JOIN sub ON f.parent_id = sub.id) SELECT id FROM sub"
    )
}

/// The ids of the folder `id` and of all its sub-folders (`id` first).
pub(super) fn subtree(c: &Connection, id: i64) -> rusqlite::Result<Vec<i64>> {
    let mut st = c.prepare_cached(&subtree_sql(1))?;
    let rows = st.query_map([id], |r| r.get(0))?;
    rows.collect()
}

/// Where a folder is: its parent and its project; `None` when it does not exist.
fn place(c: &Connection, id: i64) -> rusqlite::Result<Option<(Option<i64>, Option<i64>)>> {
    c.prepare_cached("SELECT parent_id, project_id FROM memo_folders WHERE id=?1")?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

/// The project of the folder `id` (`None`: « No project »).
///
/// # Errors
///
/// « dossier introuvable » for an unknown folder.
pub(super) fn folder_project(c: &Connection, id: i64) -> Result<Option<i64>> {
    Ok(place(c, id)?.context("dossier introuvable")?.1)
}

/// Refuses a folder that is not one of `project`'s (`None`: « No project »).
pub(super) fn check_folder_in(c: &Connection, folder: i64, project: Option<i64>) -> Result<()> {
    if folder_project(c, folder)? != project {
        bail!("ce dossier n'est pas dans ce projet");
    }
    Ok(())
}

/// How deep the folder `id` is: 1 at a root.
pub(super) fn depth(c: &Connection, id: i64) -> rusqlite::Result<usize> {
    let n: i64 = c
        .prepare_cached(
            "WITH RECURSIVE up(id) AS (SELECT ?1 UNION ALL SELECT f.parent_id FROM memo_folders f JOIN up ON f.id = up.id \
             WHERE f.parent_id IS NOT NULL) SELECT count(*) FROM up",
        )?
        .query_row([id], |r| r.get(0))?;
    Ok(usize::try_from(n).unwrap_or(usize::MAX))
}

/// How many levels the folder `id` and its sub-folders take: 1 for a folder without sub-folders.
pub(super) fn height(c: &Connection, id: i64) -> rusqlite::Result<usize> {
    let n: i64 = c
        .prepare_cached(
            "WITH RECURSIVE sub(id, level) AS (SELECT ?1, 1 UNION ALL SELECT f.id, sub.level + 1 FROM memo_folders f \
             JOIN sub ON f.parent_id = sub.id) SELECT max(level) FROM sub",
        )?
        .query_row([id], |r| r.get(0))?;
    Ok(usize::try_from(n).unwrap_or(usize::MAX))
}

/// The folders directly under `parent` (`None`: at the root of `project`), but `except`, in their
/// order: ids and names.
pub(super) fn siblings(
    c: &Connection,
    parent: Option<i64>,
    project: Option<i64>,
    except: Option<i64>,
) -> rusqlite::Result<Vec<(i64, String)>> {
    let mut st = c.prepare_cached(
        "SELECT id, name FROM memo_folders WHERE parent_id IS ?1 AND (?1 IS NOT NULL OR project_id IS ?2) AND id IS NOT ?3 \
         ORDER BY position, id",
    )?;
    let rows = st.query_map(rusqlite::params![parent, project, except], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

/// Two folder names are the same one, case aside.
pub(super) fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Refuses `name` where a sibling already has it (case aside).
fn check_name_free(c: &Connection, parent: Option<i64>, project: Option<i64>, name: &str, except: Option<i64>) -> Result<()> {
    if siblings(c, parent, project, except)?.iter().any(|(_, n)| same_name(n, name)) {
        bail!("un dossier porte déjà ce nom ici");
    }
    Ok(())
}

/// Refuses an unknown or archived project as a folder's new place.
fn check_project_open(c: &Connection, project: Option<i64>) -> Result<()> {
    if let Some(p) = project {
        let (_, archived) = project_flags(c, p)?.context("projet introuvable")?;
        if archived {
            bail!("ce projet est archivé");
        }
    }
    Ok(())
}

fn too_deep() -> anyhow::Error {
    anyhow::anyhow!("dossiers trop imbriqués ({MAX_FOLDER_DEPTH} niveaux au plus)")
}

/// The project a new place gives: `parent`'s, or `project` at a root. A `project` given with a
/// `parent` must be the parent's.
fn target_project(c: &Connection, parent: Option<i64>, project: Option<i64>) -> Result<Option<i64>> {
    match parent {
        Some(p) => {
            let fp = folder_project(c, p)?;
            if project.is_some_and(|wanted| Some(wanted) != fp) {
                bail!("ce dossier n'est pas dans ce projet");
            }
            Ok(fp)
        }
        None => Ok(project),
    }
}

/// Inserts a folder at the end of its siblings; the caller checked its name and its place.
fn insert(t: &Connection, parent: Option<i64>, project: Option<i64>, name: &str) -> rusqlite::Result<i64> {
    let position: i64 = t
        .prepare_cached(
            "SELECT coalesce(max(position) + 1, 0) FROM memo_folders WHERE parent_id IS ?1 AND (?1 IS NOT NULL OR project_id IS ?2)",
        )?
        .query_row(rusqlite::params![parent, project], |r| r.get(0))?;
    // As private as the one it is in.
    t.prepare_cached(
        "INSERT INTO memo_folders (parent_id, project_id, name, position, created_at, private) \
         VALUES (?1, ?2, ?3, ?4, ?5, coalesce((SELECT private FROM memo_folders WHERE id=?1), 0))",
    )?
    .execute(rusqlite::params![parent, project, name, position, now_iso()])?;
    Ok(t.last_insert_rowid())
}

fn folder_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoFolder> {
    Ok(MemoFolder {
        id: r.get(0)?,
        parent_id: r.get(1)?,
        project_id: r.get(2)?,
        name: r.get(3)?,
        position: r.get(4)?,
        created_at: r.get(5)?,
        notes: 0,
        total: 0,
    })
}

const FOLDER_COLS: &str = "id, parent_id, project_id, name, position, created_at";

/// What [`Db::move_memo_folder`] did.
#[derive(Debug, Default)]
pub(crate) struct FolderMoved {
    /// The notes the move made confidential (a confidential project), and those citing them.
    pub withdrawn: Withdrawn,
}

/// What [`Db::delete_memo_folder`] did.
#[derive(Debug)]
pub(crate) struct FolderDeleted {
    /// Notes moved to the trash, those of the sub-folders included.
    pub trashed: usize,
    /// What their trashing withdrew, for the core to stop their runs.
    pub withdrawn: Withdrawn,
}

impl Db {
    /// Every folder, in its order among its siblings, without counts (`notes` and `total` 0); none
    /// in a database older than them.
    pub(crate) fn memo_folders(&self) -> Result<Vec<MemoFolder>> {
        self.with(|c| {
            if !has_folders(c)? {
                return Ok(Vec::new());
            }
            let mut st = c.prepare_cached(&format!("SELECT {FOLDER_COLS} FROM memo_folders ORDER BY position, id"))?;
            let rows = st.query_map([], folder_row)?;
            rows.collect()
        })
    }

    /// The path of every folder from its root (`Lectures/Romans`), with its project: what
    /// `steno mcp` names a folder with.
    pub fn memo_folder_paths(&self) -> Result<HashMap<i64, (Option<i64>, String)>> {
        let folders = self.memo_folders()?;
        let by_id: HashMap<i64, &MemoFolder> = folders.iter().map(|f| (f.id, f)).collect();
        let mut out = HashMap::with_capacity(folders.len());
        for f in &folders {
            let mut names = vec![f.name.as_str()];
            let mut parent = f.parent_id;
            // Bounded: a cycle (never written by the core) cannot loop.
            while let Some(p) = parent.and_then(|p| by_id.get(&p)) {
                if names.len() > MAX_FOLDER_DEPTH {
                    break;
                }
                names.push(p.name.as_str());
                parent = p.parent_id;
            }
            names.reverse();
            out.insert(f.id, (f.project_id, names.join("/")));
        }
        Ok(out)
    }

    /// The folders a third-party tool (`steno mcp`) may name, with their project and path: those
    /// holding a public note (`PUBLIC_MEMO`, out of the trash) directly or in a
    /// sub-folder. A folder of a confidential project never holds one, and neither does a folder
    /// left with confidential notes only (one of a project deleted while confidential included):
    /// a name the agent could not read in a public note's path is never confirmed to it. None in a
    /// database older than folders.
    pub fn public_memo_folder_paths(&self) -> Result<HashMap<i64, (Option<i64>, String)>> {
        let holding: Vec<i64> = self.with(|c| {
            if !has_folders(c)? {
                return Ok(Vec::new());
            }
            let mut st = c.prepare_cached(&format!(
                "SELECT DISTINCT m.folder_id FROM memos m WHERE m.folder_id IS NOT NULL AND m.deleted_at IS NULL AND {}",
                super::memos::PUBLIC_MEMO
            ))?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect()
        })?;
        if holding.is_empty() {
            return Ok(HashMap::new());
        }
        let folders = self.memo_folders()?;
        let parents: HashMap<i64, Option<i64>> = folders.iter().map(|f| (f.id, f.parent_id)).collect();
        let mut visible = std::collections::HashSet::new();
        for f in holding {
            let mut at = Some(f);
            let mut steps = 0;
            while let Some(id) = at {
                steps += 1;
                if !visible.insert(id) || steps > MAX_FOLDER_DEPTH + 1 {
                    break;
                }
                at = parents.get(&id).copied().flatten();
            }
        }
        let mut paths = self.memo_folder_paths()?;
        paths.retain(|id, _| visible.contains(id));
        Ok(paths)
    }

    /// Every folder with its counts, and the counts of each project's root (#1221). One walk of the
    /// active notes on `memos_place` (covering), whatever their number, and one of the folders.
    pub(crate) fn memo_folder_tree(&self) -> Result<MemoFolderTree> {
        let mut folders = self.memo_folders()?;
        let counts: Vec<(Option<i64>, Option<i64>, i64)> = self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT project_id, folder_id, count(*) FROM memos WHERE deleted_at IS NULL GROUP BY project_id, folder_id",
            )?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect()
        })?;
        let mut in_folder: HashMap<i64, i64> = HashMap::new();
        let mut roots: Vec<MemoFolderRoot> = vec![MemoFolderRoot { project_id: None, notes: 0, total: 0 }];
        for (project, folder, n) in counts {
            if let Some(f) = folder {
                *in_folder.entry(f).or_default() += n;
            }
            let root = match roots.iter_mut().find(|r| r.project_id == project) {
                Some(r) => r,
                None => {
                    roots.push(MemoFolderRoot { project_id: project, notes: 0, total: 0 });
                    let last = roots.len() - 1;
                    &mut roots[last]
                }
            };
            root.total += n;
            if folder.is_none() {
                root.notes += n;
            }
        }
        let index: HashMap<i64, usize> = folders.iter().enumerate().map(|(i, f)| (f.id, i)).collect();
        for f in &mut folders {
            f.notes = in_folder.get(&f.id).copied().unwrap_or(0);
            f.total = f.notes;
        }
        // Each folder's notes count for every ancestor (bounded: a cycle cannot loop).
        for i in 0..folders.len() {
            let n = folders[i].notes;
            let mut parent = folders[i].parent_id;
            let mut steps = 0;
            while let Some(&j) = parent.and_then(|p| index.get(&p)) {
                steps += 1;
                if n == 0 || steps > MAX_FOLDER_DEPTH {
                    break;
                }
                folders[j].total += n;
                parent = folders[j].parent_id;
            }
        }
        Ok(MemoFolderTree { folders, roots })
    }

    /// The folder `id` with its counts, `None` when it does not exist.
    pub(crate) fn memo_folder(&self, id: i64) -> Result<Option<MemoFolder>> {
        self.with(|c| {
            let Some(mut f) =
                c.prepare_cached(&format!("SELECT {FOLDER_COLS} FROM memo_folders WHERE id=?1"))?.query_row([id], folder_row).optional()?
            else {
                return Ok(None);
            };
            f.notes =
                c.prepare_cached("SELECT count(*) FROM memos WHERE folder_id=?1 AND deleted_at IS NULL")?.query_row([id], |r| r.get(0))?;
            f.total = c
                .prepare_cached(&format!("SELECT count(*) FROM memos WHERE folder_id IN ({}) AND deleted_at IS NULL", subtree_sql(1)))?
                .query_row([id], |r| r.get(0))?;
            Ok(Some(f))
        })
    }

    /// Creates a folder named `name` (already cleaned by the core) under `parent`, or at the root of
    /// `project` (`None`: « No project »), at the end of its siblings. Returns its id.
    ///
    /// # Errors
    ///
    /// An unknown parent or project, an archived project, a `project` that is not the parent's, a
    /// name a sibling already has (case aside), and a folder deeper than [`MAX_FOLDER_DEPTH`].
    pub(crate) fn create_memo_folder(&self, name: &str, parent: Option<i64>, project: Option<i64>) -> Result<i64> {
        self.try_tx(|t| {
            let project = target_project(t, parent, project)?;
            check_project_open(t, project)?;
            if let Some(p) = parent
                && depth(t, p)? >= MAX_FOLDER_DEPTH
            {
                return Err(too_deep());
            }
            check_name_free(t, parent, project, name, None)?;
            Ok(insert(t, parent, project, name)?)
        })
    }

    /// Renames the folder `id` (`name` already cleaned by the core). Returns whether it changed.
    pub(crate) fn rename_memo_folder(&self, id: i64, name: &str) -> Result<bool> {
        self.try_tx(|t| {
            let (parent, project) = place(t, id)?.context("dossier introuvable")?;
            check_name_free(t, parent, project, name, Some(id))?;
            Ok(t.prepare_cached("UPDATE memo_folders SET name=?2, updated_at=?3 WHERE id=?1 AND name IS NOT ?2")?
                .execute(rusqlite::params![id, name, now_iso()])?
                > 0)
        })
    }

    /// Moves the folder `id` under `parent`, or to the root of `project` (`None`: « No project »),
    /// at `position` among its new siblings (the end when `None`). A folder that changes project
    /// takes its sub-folders and its notes (trashed ones included) with it, with the project rules:
    /// a confidential project makes the notes confidential (their jobs are cancelled and what cites
    /// them is flagged, in the same transaction); leaving one never makes them public. The notes'
    /// revision goes up, not their `updated_at` (as for a project merge).
    ///
    /// # Errors
    ///
    /// An unknown folder, parent or project, an archived project (as the new one), a parent that is
    /// the folder or one of its sub-folders, a name a new sibling already has, and a tree deeper
    /// than [`MAX_FOLDER_DEPTH`].
    pub(crate) fn move_memo_folder(
        &self,
        id: i64,
        parent: Option<i64>,
        project: Option<i64>,
        position: Option<i64>,
    ) -> Result<FolderMoved> {
        self.try_tx(|t| {
            let (old_parent, old_project) = place(t, id)?.context("dossier introuvable")?;
            let sub = subtree(t, id)?;
            if parent.is_some_and(|p| sub.contains(&p)) {
                bail!("un dossier ne peut pas aller dans l'un de ses sous-dossiers");
            }
            let new_project = target_project(t, parent, project)?;
            let project_changes = new_project != old_project;
            if project_changes {
                check_project_open(t, new_project)?;
            }
            let above = match parent {
                Some(p) => depth(t, p)?,
                None => 0,
            };
            if above + height(t, id)? > MAX_FOLDER_DEPTH {
                return Err(too_deep());
            }
            if parent != old_parent || project_changes {
                let name: String = t.query_row("SELECT name FROM memo_folders WHERE id=?1", [id], |r| r.get(0))?;
                check_name_free(t, parent, new_project, &name, Some(id))?;
            }
            // Its new siblings, renumbered with it at its place.
            let mut order: Vec<i64> = siblings(t, parent, new_project, Some(id))?.into_iter().map(|(sid, _)| sid).collect();
            let at = position.map_or(order.len(), |p| usize::try_from(p.max(0)).unwrap_or(0).min(order.len()));
            order.insert(at, id);
            for (i, sid) in order.iter().enumerate() {
                t.prepare_cached("UPDATE memo_folders SET position=?2 WHERE id=?1 AND position IS NOT ?2")?
                    .execute(rusqlite::params![sid, i64::try_from(i).unwrap_or(i64::MAX)])?;
            }
            if parent != old_parent || project_changes {
                t.prepare_cached("UPDATE memo_folders SET parent_id=?2, updated_at=?3 WHERE id=?1")?.execute(rusqlite::params![
                    id,
                    parent,
                    now_iso()
                ])?;
            }
            if !project_changes {
                return Ok(FolderMoved::default());
            }
            Ok(FolderMoved { withdrawn: move_notes(t, &sub, new_project)? })
        })
    }

    /// Deletes the folder `id` and its sub-folders, moving their notes to the 30-day trash (D-018):
    /// their jobs are removed and their waiting AI proposals dropped, `notes_rev` goes up when one of
    /// them was public, and a note restored later goes back to its project's root (its folder is
    /// gone: `ON DELETE SET NULL`).
    ///
    /// # Errors
    ///
    /// « dossier introuvable » for an unknown folder.
    pub(crate) fn delete_memo_folder(&self, id: i64) -> Result<FolderDeleted> {
        let now = now_iso();
        self.try_tx(|t| {
            place(t, id)?.context("dossier introuvable")?;
            let sub = serde_json::to_string(&subtree(t, id)?)?;
            let notes: Vec<(i64, bool)> = {
                let mut st = t.prepare_cached(&format!(
                    "SELECT id, {MEMO_CONFIDENTIAL} FROM memos WHERE folder_id IN (SELECT value FROM json_each(?1)) AND deleted_at IS NULL"
                ))?;
                let rows = st.query_map([&sub], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let ids: Vec<i64> = notes.iter().map(|(n, _)| *n).collect();
            // A confidential note could not have been read by an agent: its trashing alone never
            // makes an answer stale.
            let unread: Vec<i64> = notes.iter().filter(|(_, secret)| *secret).map(|(n, _)| *n).collect();
            t.prepare_cached(
                "UPDATE memos SET deleted_at=?2, revision=revision+1 WHERE folder_id IN (SELECT value FROM json_each(?1)) AND deleted_at IS NULL",
            )?
            .execute(rusqlite::params![sub, now])?;
            let ids_json = serde_json::to_string(&ids)?;
            t.prepare_cached("DELETE FROM memo_rewrites WHERE memo_id IN (SELECT value FROM json_each(?1))")?.execute([&ids_json])?;
            t.prepare_cached("DELETE FROM memo_assists WHERE memo_id IN (SELECT value FROM json_each(?1))")?.execute([&ids_json])?;
            let raised = memos_withdrawn(t, &[], &ids, &unread)?;
            // Its sub-folders go with it (`ON DELETE CASCADE`), and every note of them, trashed
            // earlier or now, loses its folder (`ON DELETE SET NULL`).
            t.prepare_cached("DELETE FROM memo_folders WHERE id=?1")?.execute([id])?;
            Ok(FolderDeleted { trashed: ids.len(), withdrawn: Withdrawn::notes(Vec::new(), ids, raised) })
        })
    }

    /// The project of the folder `id` (`None`: « No project »), without counting its notes.
    ///
    /// # Errors
    ///
    /// « dossier introuvable » for an unknown folder.
    pub(crate) fn memo_folder_project(&self, id: i64) -> Result<Option<i64>> {
        self.try_tx(|t| folder_project(t, id))
    }

    /// The folder at `path` (names from `base`, already cleaned by the core) below the folder
    /// `base`, or from the root of `project` (`None`: « No project ») without one, created with the
    /// missing ones (#1221: a note import keeps its folders, #1243: under the folder chosen as its
    /// destination). An existing folder is reused when its name is the same, case aside. A path that
    /// would go deeper than [`MAX_FOLDER_DEPTH`] stops there. `base` for an empty path.
    ///
    /// # Errors
    ///
    /// An unknown or archived project, an unknown `base`, and a `base` that is not `project`'s.
    pub(crate) fn memo_folder_for_path(&self, project: Option<i64>, base: Option<i64>, path: &[String]) -> Result<Option<i64>> {
        if path.is_empty() {
            return Ok(base);
        }
        self.try_tx(|t| {
            check_project_open(t, project)?;
            let room = match base {
                Some(b) => {
                    check_folder_in(t, b, project)?;
                    MAX_FOLDER_DEPTH.saturating_sub(depth(t, b)?)
                }
                None => MAX_FOLDER_DEPTH,
            };
            let mut parent: Option<i64> = base;
            for name in path.iter().take(room) {
                let found = siblings(t, parent, project, None)?.into_iter().find(|(_, n)| same_name(n, name)).map(|(id, _)| id);
                parent = Some(match found {
                    Some(id) => id,
                    None => insert(t, parent, project, name)?,
                });
            }
            Ok(parent)
        })
    }
}

/// Moves the folders `sub` and their notes (trashed ones included) to `project`: the notes' revision goes
/// up, and a confidential project makes them confidential (their jobs cancelled, what cites them
/// flagged: `links::spread`). Taken out of a confidential one, they stay so, and the folders private.
pub(super) fn move_notes(t: &Transaction<'_>, sub: &[i64], project: Option<i64>) -> Result<Withdrawn> {
    let sub = serde_json::to_string(sub)?;
    let secret = match project {
        Some(p) => project_flags(t, p)?.context("projet introuvable")?.0,
        None => false,
    };
    t.prepare_cached(
        "UPDATE memo_folders SET project_id=?2, private=CASE WHEN ?3 THEN private \
         ELSE max(private, coalesce((SELECT p.confidential <> 0 FROM projects p WHERE p.id = memo_folders.project_id), 0)) END \
         WHERE id IN (SELECT value FROM json_each(?1))",
    )?
    .execute(rusqlite::params![sub, project, secret])?;
    // The notes the project makes confidential, out of the trash or in it.
    let made: Vec<(i64, bool)> = if secret {
        let mut st = t.prepare_cached(
            "SELECT id, deleted_at IS NOT NULL FROM memos WHERE folder_id IN (SELECT value FROM json_each(?1)) AND confidential=0",
        )?;
        let rows = st.query_map([&sub], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    } else {
        Vec::new()
    };
    t.prepare_cached(
        "UPDATE memos SET project_id=?2, confidential=MAX(confidential, ?3), revision=revision+1 \
         WHERE folder_id IN (SELECT value FROM json_each(?1))",
    )?
    .execute(rusqlite::params![sub, project, secret])?;
    if made.is_empty() {
        return Ok(Withdrawn::default());
    }
    let seeds: Vec<i64> = made.iter().map(|(id, _)| *id).collect();
    // A trashed note could not have been read by an agent.
    let trashed: Vec<i64> = made.iter().filter(|(_, trashed)| *trashed).map(|(id, _)| *id).collect();
    let flagged = spread(t, &Seeds { memos: seeds.clone(), ..Default::default() })?;
    let mut all = seeds;
    all.extend(flagged);
    all.sort_unstable();
    all.dedup();
    let raised = memos_withdrawn(t, &all, &[], &trashed)?;
    Ok(Withdrawn::notes(all, Vec::new(), raised))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The count of the tree walks `memos_place` without reading a note, and the notes of a folder
    /// and its sub-folders come from `memos_folder` (#1221).
    #[test]
    fn counts_and_folder_filters_walk_their_indexes() {
        let db = Db::open_in_memory().unwrap();
        let plan = |sql: &str| -> Vec<String> {
            db.with(|c| {
                let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
                let rows = st.query_map([], |r| r.get(3))?;
                rows.collect()
            })
            .unwrap()
        };
        let counts = plan("SELECT project_id, folder_id, count(*) FROM memos WHERE deleted_at IS NULL GROUP BY project_id, folder_id");
        assert!(counts.iter().any(|p| p.contains("COVERING INDEX memos_place")), "{counts:?}");
        assert!(!counts.iter().any(|p| p.contains("TEMP B-TREE")), "{counts:?}");
        let filtered = plan(&format!(
            "SELECT count(*) FROM memos m WHERE m.folder_id IN ({}) AND m.deleted_at IS NULL",
            subtree_sql(1).replace("?1", "7")
        ));
        assert!(filtered.iter().any(|p| p.contains("memos_folder")), "{filtered:?}");
        assert!(!filtered.iter().any(|p| p.starts_with("SCAN m")), "{filtered:?}");
    }
}
