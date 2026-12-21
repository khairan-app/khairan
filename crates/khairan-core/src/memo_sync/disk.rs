//! File operations of a linked folder: a bounded walk that never follows a symbolic link, bounded
//! reads, atomic writes (a temporary file renamed, confidentiality checked again just before),
//! removal to the vault's `.trash/`, and the checks of a folder given to link. Never a database
//! call here: the sync calls these with no connection held.

use super::format::parse_file;
use super::plan::{DiskStat, DiskView, ReadFile};
use super::{MAX_SYNC_FILES, MAX_SYNC_FOLDERS};
use crate::core::MAX_BODY_BYTES;
use crate::inbound::text::{Max, checked_block, checked_line};
use crate::memo_import::{MAX_DEPTH, MAX_RAW_NOTE_BYTES, is_markdown_ext, normalize_confined_path, sha256_hex};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Characters of a note's title.
const MAX_TITLE_CHARS: usize = 500;

/// Suffix of the temporary file an atomic write renames (hidden: a walk never sees it).
const TMP_SUFFIX: &str = ".khairan-tmp";

/// Modification time of `meta`, in nanoseconds since 1970 (negative before).
fn mtime_ns(meta: &std::fs::Metadata) -> i64 {
    match meta.modified() {
        Ok(t) => match t.duration_since(UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_nanos()).unwrap_or(i64::MAX),
            Err(e) => -i64::try_from(e.duration().as_nanos()).unwrap_or(i64::MAX),
        },
        Err(_) => 0,
    }
}

fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// Every Markdown file (`.md`, `.markdown`) of `root` and its sub-folders: hidden files and folders
/// skipped, symbolic links never followed, bounded ([`MAX_SYNC_FILES`] files, [`MAX_SYNC_FOLDERS`]
/// folders, [`MAX_DEPTH`] levels). A cut walk, or a sub-folder that cannot be read, is
/// `complete: false`; a root gone or not a folder is `root_missing`.
pub(crate) fn walk(root: &Path) -> DiskView {
    match std::fs::symlink_metadata(root) {
        Ok(m) if m.is_dir() => {}
        _ => return DiskView { stats: Vec::new(), complete: false, root_missing: true },
    }
    let mut view = DiskView { stats: Vec::new(), complete: true, root_missing: false };
    let mut folders = 0usize;
    // (folder, its path from the root, its depth)
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, rel, depth)) = stack.pop() {
        folders += 1;
        if folders > MAX_SYNC_FOLDERS {
            view.complete = false;
            break;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) if depth == 0 => return DiskView { stats: Vec::new(), complete: false, root_missing: true },
            Err(_) => {
                view.complete = false;
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                view.complete = false;
                continue;
            };
            let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
            if hidden(&name) {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                view.complete = false;
                continue;
            };
            let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if kind.is_dir() {
                if depth + 1 > MAX_DEPTH {
                    view.complete = false;
                } else {
                    stack.push((entry.path(), path, depth + 1));
                }
            } else if kind.is_file() && is_markdown_ext(&name) {
                if view.stats.len() >= MAX_SYNC_FILES {
                    view.complete = false;
                    break;
                }
                let Ok(meta) = entry.metadata() else {
                    view.complete = false;
                    continue;
                };
                view.stats.push(DiskStat { rel_path: path, size: meta.len(), mtime_ns: mtime_ns(&meta) });
            }
        }
        if view.stats.len() >= MAX_SYNC_FILES && !stack.is_empty() {
            view.complete = false;
            break;
        }
    }
    view.stats.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    view
}

/// `rel` when it is a plain relative path inside the folder (no absolute path, no `..`, no hidden
/// segment).
fn confined(rel: &str) -> Result<&str> {
    if normalize_confined_path("", rel).as_deref() != Some(rel) {
        bail!("chemin du fichier invalide");
    }
    Ok(rel)
}

/// The path of `rel` under `root`, its parent folders created, none of them a symbolic link (a
/// write never leaves the linked folder).
fn confined_parent(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel = confined(rel)?;
    let mut dir = root.to_path_buf();
    let segments: Vec<&str> = rel.split('/').collect();
    for seg in &segments[..segments.len().saturating_sub(1)] {
        dir.push(seg);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => bail!("chemin du fichier invalide"),
            Err(_) => std::fs::create_dir(&dir).with_context(|| format!("impossible de créer {}", dir.display()))?,
        }
    }
    Ok(root.join(rel))
}

fn stat_of(rel: &str, path: &Path) -> Result<DiskStat> {
    let meta = std::fs::symlink_metadata(path)?;
    Ok(DiskStat { rel_path: rel.to_string(), size: meta.len(), mtime_ns: mtime_ns(&meta) })
}

/// Reads the file `rel` of `root` for a pass: at most 2 MiB, its title, body and tags checked as a
/// note's (a refusal is the file's error, in French).
pub(crate) fn read_note(root: &Path, rel: &str) -> ReadFile {
    let path = root.join(rel);
    let bytes = match crate::inbound::bytes::read_bounded_file(&path, MAX_RAW_NOTE_BYTES) {
        Ok(b) => b,
        Err(e) if crate::inbound::refusal(&e).is_some() => {
            return ReadFile { rel_path: rel.to_string(), sha256: String::new(), note: Err("le fichier dépasse 1 Mo".into()) };
        }
        Err(e) => return ReadFile { rel_path: rel.to_string(), sha256: String::new(), note: Err(format!("chemin illisible : {e}")) },
    };
    let sha256 = sha256_hex(&bytes);
    let mut note = parse_file(&bytes);
    let checked = (|| -> Result<()> {
        if let Some(t) = &note.title {
            note.title = Some(checked_line("titre de la note", t, MAX_TITLE_CHARS)?);
        }
        note.body = checked_block("texte de la note", &note.body, Max::Bytes(MAX_BODY_BYTES))?;
        note.tags = crate::inbound::tags::checked_memo(&note.tags)?;
        Ok(())
    })();
    ReadFile { rel_path: rel.to_string(), sha256, note: checked.map(|()| note).map_err(|e| e.to_string()) }
}

/// The raw bytes of the file `rel` (at most 2 MiB), for a minimal edit.
pub(crate) fn read_raw(root: &Path, rel: &str) -> Result<Vec<u8>> {
    crate::inbound::bytes::read_bounded_file(&root.join(confined(rel)?), MAX_RAW_NOTE_BYTES)
}

/// Writes `text` to the file `rel` of `root` atomically: a hidden temporary file next to it, then
/// renamed over it, but only if `still_public()` says the note may still be written when the
/// rename comes (otherwise the temporary file is removed and nothing is written). Returns the
/// written file's stat.
///
/// # Errors
///
/// A path outside the folder, a parent that is a symbolic link, an I/O error, and a note that
/// became confidential.
pub(crate) fn write_atomic(root: &Path, rel: &str, text: &str, still_public: impl Fn() -> bool) -> Result<DiskStat> {
    let path = confined_parent(root, rel)?;
    let name = path.file_name().and_then(|n| n.to_str()).context("chemin du fichier invalide")?;
    let tmp = path.with_file_name(format!(".{name}{TMP_SUFFIX}"));
    std::fs::write(&tmp, text.as_bytes()).with_context(|| format!("impossible d'écrire {}", tmp.display()))?;
    if !still_public() {
        let _ = std::fs::remove_file(&tmp);
        bail!("note confidentielle : fichier non écrit");
    }
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("impossible d'écrire {}", path.display()));
    }
    stat_of(rel, &path)
}

/// Renames the file `from` of `root` to `to` (parent folders created). Refused when `to` exists.
pub(crate) fn move_file(root: &Path, from: &str, to: &str) -> Result<DiskStat> {
    let src = root.join(confined(from)?);
    let dest = confined_parent(root, to)?;
    if std::fs::symlink_metadata(&dest).is_ok() {
        bail!("un fichier porte déjà ce nom");
    }
    std::fs::rename(&src, &dest).with_context(|| format!("impossible de renommer {}", src.display()))?;
    stat_of(to, &dest)
}

/// The vault's trash for a file of `root`: `.trash/` of the nearest of `root` and its parents that
/// holds `.obsidian` (an Obsidian vault), else `root`'s own `.trash/`; only when it exists.
fn trash_dir(root: &Path) -> Option<PathBuf> {
    let vault = root.ancestors().find(|a| a.join(".obsidian").is_dir()).unwrap_or(root);
    let trash = vault.join(".trash");
    std::fs::symlink_metadata(&trash).ok().filter(std::fs::Metadata::is_dir).map(|_| trash)
}

/// Removes the file `rel` of `root`: with `to_trash`, into the vault's `.trash/` when there is
/// one (as Obsidian does; its name made distinct there), otherwise deleted. A file already gone is
/// no error.
pub(crate) fn remove_file(root: &Path, rel: &str, to_trash: bool) -> Result<()> {
    let path = root.join(confined(rel)?);
    if std::fs::symlink_metadata(&path).is_err() {
        return Ok(());
    }
    if to_trash && let Some(trash) = trash_dir(root) {
        let name = path.file_name().and_then(|n| n.to_str()).context("chemin du fichier invalide")?.to_string();
        let mut taken: std::collections::HashSet<String> = std::fs::read_dir(&trash)
            .map(|it| it.filter_map(|e| e.ok()?.file_name().to_str().map(str::to_lowercase)).collect())
            .unwrap_or_default();
        let dest = trash.join(crate::inbound::file_name::distinct(&name, &mut taken));
        if std::fs::rename(&path, &dest).is_ok() {
            return Ok(());
        }
    }
    std::fs::remove_file(&path).with_context(|| format!("impossible de supprimer {}", path.display()))
}

/// Whether `dir` or one of its parents is a git repository (holds `.git`, a folder or a file).
pub(crate) fn in_git(dir: &Path) -> bool {
    dir.ancestors().any(|a| std::fs::symlink_metadata(a.join(".git")).is_ok())
}

/// The folder a user gave to link, as an absolute canonical path: refused when it is not absolute,
/// is missing or not a folder, and when it is Khairan's data folder, inside it or holds it.
pub(crate) fn canonical_dir(raw: &str) -> Result<PathBuf> {
    let raw = raw.trim();
    let given = Path::new(raw);
    if raw.is_empty() || !given.is_absolute() {
        bail!("le chemin du dossier doit être absolu");
    }
    let dir = std::fs::canonicalize(given).with_context(|| format!("dossier introuvable : {raw}"))?;
    if !dir.is_dir() {
        bail!("ce chemin n'est pas un dossier : {raw}");
    }
    let home = crate::paths::home();
    let home = std::fs::canonicalize(&home).unwrap_or(home);
    if dir.starts_with(&home) || home.starts_with(&dir) {
        bail!("le dossier de données de Khairan ne peut pas être synchronisé");
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn paths(v: &DiskView) -> Vec<&str> {
        v.stats.iter().map(|s| s.rel_path.as_str()).collect()
    }

    #[test]
    fn walk_skips_hidden_non_markdown_and_symlinks() {
        let d = tmp();
        let r = d.path();
        put(r, "Budget.md", "a");
        put(r, "Notes/Recette.markdown", "b");
        put(r, "Notes/plan.png", "c");
        put(r, "README.txt", "d");
        put(r, ".obsidian/app.md", "e");
        put(r, ".trash/vieux.md", "f");
        put(r, "Notes/.cachée.md", "g");
        let outside = tmp();
        put(outside.path(), "dehors.md", "h");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), r.join("Lien")).unwrap();
            std::os::unix::fs::symlink(outside.path().join("dehors.md"), r.join("lien.md")).unwrap();
        }
        let v = walk(r);
        assert!(v.complete && !v.root_missing);
        assert_eq!(paths(&v), vec!["Budget.md", "Notes/Recette.markdown"]);
        assert_eq!(v.stats[0].size, 1);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_subfolder_is_an_incomplete_walk() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp();
        put(d.path(), "Budget.md", "a");
        put(d.path(), "Fermé/x.md", "b");
        let closed = d.path().join("Fermé");
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
        let v = walk(d.path());
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Running as root reads it anyway: nothing to check then.
        if std::fs::read_dir(&closed).is_ok() && v.complete {
            return;
        }
        assert!(!v.complete);
        assert!(!v.root_missing);
        assert_eq!(paths(&v), vec!["Budget.md"]);
    }

    #[test]
    fn a_missing_root_is_reported_missing() {
        let d = tmp();
        let v = walk(&d.path().join("absent"));
        assert!(v.root_missing);
        put(d.path(), "fichier.md", "x");
        assert!(walk(&d.path().join("fichier.md")).root_missing);
    }

    #[test]
    fn write_atomic_leaves_no_temp_file() {
        let d = tmp();
        let st = write_atomic(d.path(), "Lectures/Dune.md", "---\nkhairan_id: x\n---\nTexte", || true).unwrap();
        assert_eq!(st.rel_path, "Lectures/Dune.md");
        assert_eq!(std::fs::read_to_string(d.path().join("Lectures/Dune.md")).unwrap(), "---\nkhairan_id: x\n---\nTexte");
        let names: Vec<String> =
            std::fs::read_dir(d.path().join("Lectures")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["Dune.md"]);
        assert!(write_atomic(d.path(), "../dehors.md", "x", || true).is_err());
        assert!(write_atomic(d.path(), "/tmp/x.md", "x", || true).is_err());
        assert!(write_atomic(d.path(), ".obsidian/x.md", "x", || true).is_err());
    }

    #[test]
    fn write_atomic_does_not_rename_once_the_note_is_secret() {
        let d = tmp();
        put(d.path(), "Budget.md", "ancien");
        let err = write_atomic(d.path(), "Budget.md", "nouveau", || false).unwrap_err();
        assert_eq!(err.to_string(), "note confidentielle : fichier non écrit");
        assert_eq!(std::fs::read_to_string(d.path().join("Budget.md")).unwrap(), "ancien");
        let names: Vec<String> =
            std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["Budget.md"]);
        assert!(write_atomic(d.path(), "Neuf.md", "x", || false).is_err());
        assert!(!d.path().join("Neuf.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn writes_never_go_through_a_symlinked_folder() {
        let d = tmp();
        let outside = tmp();
        std::os::unix::fs::symlink(outside.path(), d.path().join("Lien")).unwrap();
        assert!(write_atomic(d.path(), "Lien/x.md", "x", || true).is_err());
        assert!(std::fs::read_dir(outside.path()).unwrap().next().is_none());
    }

    #[test]
    fn move_file_refuses_an_existing_name() {
        let d = tmp();
        put(d.path(), "A.md", "a");
        put(d.path(), "B.md", "b");
        assert!(move_file(d.path(), "A.md", "B.md").is_err());
        let st = move_file(d.path(), "A.md", "Dossier/C.md").unwrap();
        assert_eq!(st.rel_path, "Dossier/C.md");
        assert!(!d.path().join("A.md").exists());
    }

    #[test]
    fn remove_to_trash_uses_the_vaults_trash() {
        let d = tmp();
        let vault = d.path().join("Vault");
        std::fs::create_dir_all(vault.join(".obsidian")).unwrap();
        std::fs::create_dir_all(vault.join(".trash")).unwrap();
        put(&vault, ".trash/Budget.md", "plus ancien");
        let link = vault.join("Projets");
        put(&link, "Budget.md", "à jeter");
        remove_file(&link, "Budget.md", true).unwrap();
        assert!(!link.join("Budget.md").exists());
        assert_eq!(std::fs::read_to_string(vault.join(".trash/Budget (2).md")).unwrap(), "à jeter");
        assert_eq!(std::fs::read_to_string(vault.join(".trash/Budget.md")).unwrap(), "plus ancien");
        // Already gone: no error.
        remove_file(&link, "Budget.md", true).unwrap();
    }

    #[test]
    fn remove_without_a_trash_deletes() {
        let d = tmp();
        put(d.path(), "Budget.md", "x");
        remove_file(d.path(), "Budget.md", true).unwrap();
        assert!(!d.path().join("Budget.md").exists());
        // A confidential note's file never goes to the trash.
        std::fs::create_dir_all(d.path().join(".trash")).unwrap();
        put(d.path(), "Secret.md", "x");
        remove_file(d.path(), "Secret.md", false).unwrap();
        assert!(std::fs::read_dir(d.path().join(".trash")).unwrap().next().is_none());
    }

    #[test]
    fn in_git_finds_a_parent_repository() {
        let d = tmp();
        let sub = d.path().join("Coffre/Projets");
        std::fs::create_dir_all(&sub).unwrap();
        assert!(!in_git(&sub));
        std::fs::create_dir_all(d.path().join("Coffre/.git")).unwrap();
        assert!(in_git(&sub));
    }

    #[test]
    fn the_data_folder_cannot_be_linked() {
        let home = crate::paths::home();
        std::fs::create_dir_all(home.join("sub")).unwrap();
        let msg = "le dossier de données de Khairan ne peut pas être synchronisé";
        assert_eq!(canonical_dir(&home.to_string_lossy()).unwrap_err().to_string(), msg);
        assert_eq!(canonical_dir(&home.join("sub").to_string_lossy()).unwrap_err().to_string(), msg);
        if let Some(parent) = home.parent() {
            assert_eq!(canonical_dir(&parent.to_string_lossy()).unwrap_err().to_string(), msg);
        }
        let d = tmp();
        assert!(canonical_dir(&d.path().to_string_lossy()).is_ok());
        assert!(canonical_dir("relatif/dossier").is_err());
        assert!(canonical_dir(&d.path().join("absent").to_string_lossy()).is_err());
    }
}
