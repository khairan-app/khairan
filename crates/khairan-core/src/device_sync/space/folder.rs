//! The folder the user picked, and what says whose space it holds.

use super::error::SpaceError;
use super::names::{self, DEVICES, Files, MARKER, Part};
use super::record::MAX_BYTES;
use super::seal::Keys;
use super::{disk, services};
use crate::device_sync::stamp::DeviceId;
use crate::inbound::bytes::read_bounded_file;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The sub-folder Khairan works in.
const FOLDER: &str = "Khairan";
/// The format of the files, and the highest one read.
const FORMAT: u32 = 1;
/// The largest marker read.
const MARKER_BYTES: u64 = 4096;

/// What `khairan-sync.json` says.
#[derive(Serialize, Deserialize)]
struct Marker {
    format: u32,
    group: String,
}

/// What a user who opens the folder reads.
const READMES: [(&str, &str); 2] = [
    (
        "LISEZ-MOI.txt",
        "Khairan garde dans ce dossier, chiffrés, les projets et les notes que vos ordinateurs se partagent.

- Ces fichiers ne se lisent qu'avec la clé de vos ordinateurs reliés : ni l'hébergeur de ce dossier, ni
  Khairan n'en ont une copie.
- Ce n'est pas une sauvegarde : si vous perdez tous ces ordinateurs, plus rien ne les ouvre.
- Ne modifiez, ne renommez et ne supprimez rien ici. Pour arrêter la synchronisation, passez par les réglages
  de Khairan.
",
    ),
    (
        "READ-ME.txt",
        "Khairan keeps in this folder, encrypted, the projects and the notes your computers share.

- These files can only be read with the key of your linked computers: neither the provider of this folder nor
  Khairan has a copy of it.
- This is not a backup: if you lose all these computers, nothing opens them any more.
- Do not change, rename or delete anything here. To stop syncing, use Khairan's settings.
",
    ),
];

/// The folder of the space in `dir`, the one the user picked: `dir` itself when it is the space, else its
/// `Khairan` sub-folder, that may not be there yet.
pub(crate) fn root_in(dir: &Path) -> Result<PathBuf> {
    disk::look_in(dir)?;
    let is_space = [MARKER, DEVICES].iter().any(|name| disk::is_there(&dir.join(name)));
    Ok(if is_space { dir.to_path_buf() } else { services::files_of(dir).join(FOLDER) })
}

/// The id of the group whose space `root` is; `None`: nothing says so.
pub(super) fn group_of(root: &Path) -> Result<Option<String>> {
    #[derive(Deserialize)]
    struct Format {
        format: u32,
    }
    let path = root.join(MARKER);
    let bytes = match read_bounded_file(&path, MARKER_BYTES).map_err(disk::unreadable) {
        Ok(bytes) => bytes,
        Err(e) if SpaceError::of(&e) == Some(SpaceError::Denied) || disk::is_kept(&path) => return Err(e),
        Err(_) => return Ok(None),
    };
    // Cut, or empty: the drive has not brought it whole.
    let found: Format = serde_json::from_slice(&bytes).context(SpaceError::NotReady)?;
    if found.format > FORMAT {
        return Err(SpaceError::Later.into());
    }
    let marker: Marker = serde_json::from_slice(&bytes).context(SpaceError::NotReady)?;
    Ok(Some(marker.group))
}

/// Makes `root` the space of the group of `keys`, in a folder that is there.
pub(super) fn make(root: &Path, keys: &Keys) -> Result<()> {
    if !root.is_dir() {
        disk::make_folder(root)?;
    }
    // Files, and nothing that says whose: another group's, unless one of them opens.
    if !is_ours(root, keys)? {
        return Err(SpaceError::NotReady.into());
    }
    for (name, text) in READMES {
        if !disk::is_there(&root.join(name)) {
            disk::put(root, name, text.as_bytes())?;
        }
    }
    // Last: a folder without it is made again.
    disk::put(root, MARKER, &serde_json::to_vec(&Marker { format: FORMAT, group: keys.group().to_string() })?)
}

/// Whether no device wrote anything in `root`, or one of those of the group did.
fn is_ours(root: &Path, keys: &Keys) -> Result<bool> {
    let mut is_empty = true;
    for device in devices(root)? {
        // One that is whole is enough: a device writes for one group.
        for part in files_of(root, device)?.parts().take(3) {
            is_empty = false;
            if read_part(root, keys, device, part).is_some() {
                return Ok(true);
            }
        }
    }
    Ok(is_empty)
}

/// The plain bytes of what `device` wrote as `part`; `None`: it is not all there, or was not sealed for that.
pub(super) fn read_part(root: &Path, keys: &Keys, device: DeviceId, part: Part) -> Option<Vec<u8>> {
    let place = names::place_of(device, part);
    keys.open_record(&place, &disk::read(&disk::within(root, &place), MAX_BYTES)?)
}

/// The devices that have a folder in `root`.
pub(super) fn devices(root: &Path) -> Result<Vec<DeviceId>> {
    let folders = disk::list(&root.join(DEVICES))?.into_iter().filter(|entry| entry.is_dir);
    Ok(folders.filter_map(|entry| DeviceId::parse(&entry.name)).filter(|id| *id != DeviceId::BEFORE).collect())
}

/// The folder of the files of `device`.
pub(super) fn dir_of(root: &Path, device: DeviceId) -> PathBuf {
    root.join(DEVICES).join(device.to_string())
}

/// The files of `device`, as their names say.
pub(super) fn files_of(root: &Path, device: DeviceId) -> Result<Files> {
    let files = disk::list(&dir_of(root, device))?.into_iter().filter(|entry| !entry.is_dir);
    Ok(Files::of(files.map(|entry| (entry.name, entry.size))))
}

/// Deletes everything Khairan wrote in `root`, and the folder itself when nothing else is in it.
pub(super) fn erase(root: &Path) -> Result<()> {
    let devices = root.join(DEVICES);
    for entry in disk::list(&devices)? {
        if entry.is_dir && DeviceId::parse(&entry.name).is_some() {
            erase_files(&devices.join(entry.name))?;
        }
    }
    let contents = root.join(names::CONTENTS);
    for entry in disk::list(&contents)? {
        if entry.is_dir && entry.name.len() == 2 {
            erase_files(&contents.join(entry.name))?;
        }
    }
    disk::remove_folder(&devices);
    disk::remove_folder(&contents);
    erase_files(&root.join(names::JOIN))?;
    for (name, _) in READMES {
        disk::remove(&root.join(name));
    }
    // Last: what is left is still the group's.
    disk::remove(&root.join(MARKER));
    erase_files(root)
}

/// Deletes the sealed files of the folder `dir`, with the copies the drive made of them and what was being written,
/// then the folder when nothing else is in it.
pub(super) fn erase_files(dir: &Path) -> Result<()> {
    for entry in disk::list(dir)? {
        if !entry.is_dir && (entry.name.contains(names::SEALED) || disk::is_aside(&entry.name)) {
            disk::remove(&dir.join(entry.name));
        }
    }
    disk::remove_folder(dir);
    Ok(())
}

#[cfg(test)]
#[path = "folder_tests.rs"]
mod tests;
