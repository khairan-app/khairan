//! The files of the space on this computer's disk. They are only written whole, under a name nobody reads
//! first, then renamed: no file is ever changed, and nobody reads one being written.

use super::error::SpaceError;
use super::names::NOT_HERE;
use crate::device_sync::identity::random;
use crate::inbound::bytes::read_bounded_file;
use anyhow::Result;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How the name of a file being written starts and ends: the clients of the online drives leave such names
/// alone, as they do for the files an office application is saving.
const ASIDE: (&str, &str) = ("~$", ".tmp");
/// Past it, a file still being written was left by an app that was killed.
const STALE: Duration = Duration::from_secs(24 * 3600);

/// Called before each change on the disk: the tests kill the app there.
fn before_change() {
    #[cfg(test)]
    {
        crate::db::device_sync::testing::may_be_killed(1);
    }
}

/// The path of `place` (written with `/`) under `root`.
pub(super) fn within(root: &Path, place: &str) -> PathBuf {
    place.split('/').fold(root.to_path_buf(), |path, part| path.join(part))
}

/// Whether something is at `path`, on this computer or known by its name alone.
pub(super) fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Where a client of Nextcloud that does not keep the file `path` on this computer says that it exists.
fn elsewhere(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(NOT_HERE);
    name.into()
}

/// Whether the drive has the file `path`, on this computer or not.
pub(super) fn is_kept(path: &Path) -> bool {
    is_there(path) || is_there(&elsewhere(path))
}

/// The size of a file, and when it last changed: what tells whether it is still the one that was read. `None`: it is not
/// there.
pub(super) type State = Option<(u64, Option<SystemTime>)>;

pub(super) fn state_of(path: &Path) -> State {
    fs::metadata(path).ok().map(|meta| (meta.len(), meta.modified().ok()))
}

/// Makes the folder `dir` in one that is there.
pub(super) fn make_folder(dir: &Path) -> Result<()> {
    before_change();
    match fs::create_dir(dir) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => Err(refused(e, dir.parent().unwrap_or(dir))),
        _ => Ok(()),
    }
}

/// Writes `bytes` at `place`, where nothing is, and makes the folders it is in. `root` itself is never made:
/// without it, the drive is not running.
pub(super) fn put(root: &Path, place: &str, bytes: &[u8]) -> Result<()> {
    let path = within(root, place);
    if !root.is_dir() {
        return Err(SpaceError::Missing.into());
    }
    let mut dir = root.to_path_buf();
    let folders = place.rsplit_once('/').map_or("", |(folders, _)| folders);
    for folder in folders.split('/').filter(|f| !f.is_empty()) {
        dir.push(folder);
        make_folder(&dir)?;
    }
    let aside = dir.join(format!("{}{}{}", ASIDE.0, super::seal::to_hex(&random::<8>()?), ASIDE.1));
    let written = write(&aside, bytes).and_then(|()| settle(&aside, &path));
    if written.is_err() {
        let _ = fs::remove_file(&aside);
    }
    written.map_err(|e| refused(e, root))
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    before_change();
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    // The tests cut no power, and write thousands of files.
    if cfg!(test) {
        return Ok(());
    }
    // What the database is about to say must be there after a power cut. Some network folders cannot tell.
    match flush(&file) {
        Err(e) if !matches!(e.kind(), ErrorKind::Unsupported | ErrorKind::InvalidInput) => Err(e),
        _ => Ok(()),
    }
}

/// Hands the bytes of `file` to the drive.
fn flush(file: &File) -> io::Result<()> {
    #[cfg(target_vendor = "apple")]
    return crate::memo_sync::disk::fsync_to_device(file);
    #[cfg(not(target_vendor = "apple"))]
    file.sync_all()
}

/// Puts the file written `aside` in its place, where nothing may be. On Windows, the client of the drive may
/// be looking at it ([`crate::paths::rename_if`]).
fn settle(aside: &Path, path: &Path) -> io::Result<()> {
    before_change();
    let free = || fs::symlink_metadata(path).is_err();
    if crate::paths::rename_if(aside, path, free)? { Ok(()) } else { Err(ErrorKind::AlreadyExists.into()) }
}

/// Why nothing could be written under `root`.
fn refused(e: io::Error, root: &Path) -> anyhow::Error {
    let why = if root.is_dir() { SpaceError::Unwritable } else { SpaceError::Missing };
    anyhow::Error::new(e).context(why)
}

/// `e`, met while reading what is there, with what it means for the space.
pub(super) fn unreadable(e: anyhow::Error) -> anyhow::Error {
    let is_denied = e.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == ErrorKind::PermissionDenied);
    e.context(if is_denied { SpaceError::Denied } else { SpaceError::NotReady })
}

/// Whether `dir` is a folder that is there, and that this app may look in.
///
/// # Errors
///
/// Fails when it is not, or may not.
pub(super) fn look_in(dir: &Path) -> Result<()> {
    if !dir.is_dir() {
        return Err(SpaceError::Missing.into());
    }
    fs::read_dir(dir).map(drop).map_err(|e| unreadable(e.into()))
}

/// The bytes at `path`, `max` at most; `None` when they cannot be had now: nothing is there, it is larger, or
/// the drive did not bring it to this computer yet.
pub(super) fn read(path: &Path, max: u64) -> Option<Vec<u8>> {
    match read_bounded_file(path, max) {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            // Tried again soon: nothing for a log to say each time.
            if e.downcast_ref::<io::Error>().is_none_or(|e| e.kind() != ErrorKind::NotFound) {
                tracing::debug!("online space: a file cannot be read: {e:#}");
            }
            None
        }
    }
}

/// Removes the file at `path` from the drive; one that is gone already is no failure, and one that stays is tried
/// again another day.
pub(super) fn remove(path: &Path) {
    before_change();
    for path in [path, &elsewhere(path)] {
        if let Err(e) = fs::remove_file(path)
            && e.kind() != ErrorKind::NotFound
        {
            tracing::warn!("online space: a file cannot be deleted: {e}");
        }
    }
}

/// Removes the folder `dir` when nothing is in it.
pub(super) fn remove_folder(dir: &Path) {
    before_change();
    // What a system leaves in the folders it shows.
    let _ = fs::remove_file(dir.join(".DS_Store"));
    // Refused when something else is there.
    let _ = fs::remove_dir(dir);
}

/// An entry of a folder.
#[derive(Debug)]
pub(super) struct Entry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub changed: Option<SystemTime>,
}

impl Entry {
    pub(super) fn is_older_than(&self, age: Duration) -> bool {
        let changed = self.changed.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        changed.is_some_and(|at| super::is_past(at.as_secs(), age))
    }
}

/// What the folder `dir` holds, by name; nothing when it is not there.
///
/// # Errors
///
/// Fails when the folder is there and cannot be listed: nothing is deduced from what it does not show.
pub(super) fn list(dir: &Path) -> Result<Vec<Entry>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(unreadable(e.into())),
    };
    let mut all = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| unreadable(e.into()))?;
        // A name that is no text is none of ours.
        let Ok(name) = entry.file_name().into_string() else { continue };
        // Gone since: it is not there.
        let Ok(meta) = entry.metadata() else { continue };
        all.push(Entry { name, size: meta.len(), is_dir: meta.is_dir(), changed: meta.modified().ok() });
    }
    all.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(all)
}

/// Whether `name` is that of a file being written.
pub(super) fn is_aside(name: &str) -> bool {
    let digits = name.strip_prefix(ASIDE.0).and_then(|rest| rest.strip_suffix(ASIDE.1));
    digits.is_some_and(|digits| digits.len() == 16 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Removes from `dir` what an app that was killed was writing.
pub(super) fn clean_aside(dir: &Path) {
    for entry in list(dir).unwrap_or_default() {
        if is_aside(&entry.name) && !entry.is_dir && entry.is_older_than(STALE) {
            remove(&dir.join(entry.name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_written_whole_once_and_leaves_nothing_aside() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "devices/0000000a/x.kdat", b"sealed").unwrap();
        let folder = dir.path().join("devices").join("0000000a");
        assert_eq!(read(&folder.join("x.kdat"), 100).unwrap(), b"sealed");
        // Never over another one.
        let again = put(dir.path(), "devices/0000000a/x.kdat", b"other").unwrap_err();
        assert_eq!(SpaceError::of(&again), Some(SpaceError::Unwritable));
        assert_eq!(read(&folder.join("x.kdat"), 100).unwrap(), b"sealed");
        assert_eq!(list(&folder).unwrap().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["x.kdat"]);
        // Larger than what is read.
        assert_eq!(read(&folder.join("x.kdat"), 5), None);
        assert_eq!(read(&folder.join("y.kdat"), 5), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_the_client_of_the_drive_holds_is_put_in_its_place_once_it_lets_go() {
        let dir = tempfile::tempdir().unwrap();
        let (aside, path) = (dir.path().join("~$0011223344556677.tmp"), dir.path().join("x.kdat"));
        fs::write(&aside, b"sealed").unwrap();
        let holder = crate::paths::hold(&aside, Duration::from_millis(400));
        settle(&aside, &path).unwrap();
        holder.join().unwrap();
        assert_eq!(read(&path, 100).unwrap(), b"sealed");
        assert!(!is_there(&aside));
    }

    #[test]
    fn a_file_can_be_handed_to_the_disk() {
        let file = tempfile::tempfile().unwrap();
        (&file).write_all(b"sealed").unwrap();
        flush(&file).unwrap();
    }

    #[test]
    fn a_file_the_drive_keeps_elsewhere_is_there_and_can_be_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.kdat");
        assert!(!is_kept(&path));
        fs::write(dir.path().join("x.kdat.nextcloud"), b"").unwrap();
        assert!(is_kept(&path) && !is_there(&path));
        remove(&path);
        assert!(!is_kept(&path) && list(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn the_folder_of_a_drive_that_is_not_running_is_not_made() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Cloud").join("Khairan");
        let e = put(&root, "files/ab/x.kdat", b"sealed").unwrap_err();
        assert_eq!(SpaceError::of(&e), Some(SpaceError::Missing));
        assert_eq!(list(dir.path()).unwrap().len(), 0);
        assert!(list(&root).unwrap().is_empty());
    }

    #[test]
    fn what_a_killed_app_was_writing_goes_after_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let old = |name: &str| {
            let path = dir.path().join(name);
            fs::write(&path, b"half").unwrap();
            let yesterday = SystemTime::now() - STALE - Duration::from_secs(60);
            File::options().write(true).open(&path).unwrap().set_modified(yesterday).unwrap();
        };
        old("~$0011223344556677.tmp");
        old("~$Budget.docx");
        old("~$Budget.tmp");
        fs::write(dir.path().join("~$8899aabbccddeeff.tmp"), b"half").unwrap();
        clean_aside(dir.path());
        let left: Vec<String> = list(dir.path()).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(left, ["~$8899aabbccddeeff.tmp", "~$Budget.docx", "~$Budget.tmp"]);
    }
}
