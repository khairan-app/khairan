//! What a device leaves in a linked folder that the user had it take from another one: one hidden file each, that no other device
//! writes. The one that kept the folder until then may get the files back before it hears anything from the group; all that it
//! would make of them would be wrong, as the folder is its own as far as it knows.
//!
//! Whoever can write in the folder can write there: what is read is checked as the rest of what comes from another device
//! (`inbound::device_sync`), and all it can do is have this one leave the folder until the user says otherwise.

use crate::db::device_sync::Claim;
use crate::inbound::bytes::read_bounded_file;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// Where they are, in the linked folder.
const DIR: &str = ".khairan";
/// Files looked at there: there is one for each device that ever took the folder.
const MAX_FILES: usize = 1_000;
/// Bytes of one.
const MAX_BYTES: u64 = 64 * 1024;

/// The folder they are in, when it is one: nothing is read nor written through a symbolic link.
fn dir_in(root: &Path) -> Option<PathBuf> {
    let dir = root.join(DIR);
    std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()).then_some(dir)
}

fn name_of(device: &str) -> String {
    format!("{device}.json")
}

/// Those that the folder `root` holds.
pub(super) fn read(root: &Path) -> Vec<Claim> {
    let Some(files) = dir_in(root).and_then(|dir| std::fs::read_dir(dir).ok()) else { return Vec::new() };
    let mut claims = Vec::new();
    for file in files.flatten().take(MAX_FILES) {
        let name = file.file_name();
        let Some(device) = name.to_str().and_then(|name| name.strip_suffix(".json")) else { continue };
        if !file.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let text = read_bounded_file(&file.path(), MAX_BYTES);
        match text.ok().and_then(|text| crate::inbound::device_sync::claim(device, &text)) {
            Some(claim) => claims.push(claim),
            None => tracing::warn!("notes sync: a file of {DIR} left out"),
        }
    }
    claims
}

/// Leaves `claim` in the folder `root`, unless it is there already.
pub(super) fn leave(root: &Path, claim: &Claim) -> Result<()> {
    let text = serde_json::to_vec(&claim.mirror)?;
    let dir = root.join(DIR);
    if dir_in(root).is_none() {
        std::fs::create_dir(&dir).with_context(|| format!("impossible de créer {}", dir.display()))?;
    }
    let path = dir.join(name_of(&claim.device));
    let is_a_file = std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
    if is_a_file && read_bounded_file(&path, MAX_BYTES).is_ok_and(|there| there == text) {
        return Ok(());
    }
    let aside = path.with_extension("tmp");
    // One left by a crash, or a link that somebody put there.
    if std::fs::symlink_metadata(&aside).is_ok() {
        std::fs::remove_file(&aside).with_context(|| format!("impossible d'effacer {}", aside.display()))?;
    }
    let written = (|| {
        use std::io::Write;
        std::fs::File::create_new(&aside)?.write_all(&text)?;
        crate::paths::rename(&aside, &path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&aside);
    }
    written.with_context(|| format!("impossible d'écrire {}", path.display()))
}

/// Takes back what the device `device` left in the folder `root`.
pub(super) fn take_back(root: &Path, device: &str) -> Result<()> {
    let Some(dir) = dir_in(root) else { return Ok(()) };
    let path = dir.join(name_of(device));
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        removed => removed.with_context(|| format!("impossible d'effacer {}", path.display()))?,
    }
    // Those of other devices may be there.
    let _ = std::fs::remove_dir(&dir);
    Ok(())
}
