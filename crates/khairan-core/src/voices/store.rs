//! `voices/` in the data folder: `people.json` and one file per meeting in `waiting/`, both
//! readable by the user only. Nothing they hold is ever logged.

use crate::inbound::voices_file::{FORMAT, PeopleFile, Person, ReadError, Waiting, WaitingFile, read_people, read_waiting};
use anyhow::{Result, anyhow};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Days what waits for a name is kept, from the moment the voices were told apart.
pub(super) const KEEP_DAYS: i64 = 7;
/// Added to the name of a file that cannot be read.
const UNREADABLE: &str = ".unreadable";

/// The lock of the voices' files: one reader or writer at a time.
#[derive(Default)]
pub(crate) struct Voices {
    lock: Mutex<()>,
}

impl Voices {
    pub(super) fn open(&self) -> Store<'_> {
        Store { _held: self.lock.lock().unwrap_or_else(|e| e.into_inner()), dir: crate::paths::home().join("voices") }
    }
}

pub(super) struct Store<'a> {
    _held: MutexGuard<'a, ()>,
    dir: PathBuf,
}

/// Removes a file that may not be there; a failure is only said, with the file's name.
fn remove(path: &Path) {
    if let Err(e) = std::fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!("remembered voices: {} not removed: {e}", path.display());
    }
}

fn set_aside(path: &Path) {
    let mut aside = path.as_os_str().to_owned();
    aside.push(UNREADABLE);
    tracing::warn!("remembered voices: {} cannot be read, set aside", path.display());
    if let Err(e) = std::fs::rename(path, &aside) {
        tracing::warn!("remembered voices: {} not set aside: {e}", path.display());
    }
}

/// Makes a set-aside file count its days from now: a rename keeps the date it was written.
fn date_from_now(path: &Path) {
    let aside = path.with_extension("json.unreadable");
    let dated = std::fs::File::options().write(true).open(&aside).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    if let Err(e) = dated {
        tracing::warn!("remembered voices: {} not dated: {e}", aside.display());
    }
}

/// Written to a temporary file, then renamed: never half of a file.
fn write(path: &Path, value: &impl serde::Serialize) -> Result<()> {
    let data = serde_json::to_vec(value)?;
    if let Some(parent) = path.parent() {
        // The parent first, so that both folders are the user's only.
        if let Some(home) = parent.parent().filter(|_| parent.ends_with("waiting")) {
            crate::paths::create_private_dir(home)?;
        }
        crate::paths::create_private_dir(parent)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);
    let written = crate::paths::write_private(&temporary, &data).and_then(|()| crate::paths::rename(&temporary, path));
    if written.is_err() {
        remove(&temporary);
    }
    Ok(written?)
}

/// `false` when `told_apart_at` is more than [`KEEP_DAYS`] ago, or is not a time.
fn still_waits(told_apart_at: &str) -> bool {
    told_apart_at
        .parse::<jiff::Timestamp>()
        .is_ok_and(|at| jiff::Timestamp::now().duration_since(at) < jiff::SignedDuration::from_hours(KEEP_DAYS * 24))
}

impl Store<'_> {
    fn people_path(&self) -> PathBuf {
        self.dir.join("people.json")
    }

    fn waiting_dir(&self) -> PathBuf {
        self.dir.join("waiting")
    }

    /// The waiting file of a meeting, for an id that can be one.
    fn waiting_path(&self, meeting_id: &str) -> Option<PathBuf> {
        let dir = self.waiting_dir();
        crate::paths::meeting_subdir(&dir, meeting_id)?;
        Some(dir.join(format!("{meeting_id}.json")))
    }

    /// The remembered people; fails when their file is there and cannot be read right now, so
    /// that nothing is written over it.
    pub(super) fn people(&self) -> Result<Vec<Person>> {
        let path = self.people_path();
        match read_people(&path) {
            Ok(people) => Ok(people),
            Err(ReadError::Missing) => Ok(Vec::new()),
            Err(ReadError::Unreadable) => {
                set_aside(&path);
                date_from_now(&path);
                Ok(Vec::new())
            }
            Err(ReadError::Unavailable(kind)) => Err(anyhow!("voix mémorisées illisibles : {kind}")),
        }
    }

    /// Saves the people who still have a sample; without any, there is no file.
    pub(super) fn set_people(&self, mut people: Vec<Person>) -> Result<()> {
        people.retain(|p| !p.samples.is_empty());
        if people.is_empty() {
            remove(&self.people_path());
            return Ok(());
        }
        write(&self.people_path(), &PeopleFile { version: FORMAT, people })
    }

    /// What waits for a name in this meeting. Past its days, it is deleted here.
    pub(super) fn waiting(&self, meeting_id: &str) -> Option<Waiting> {
        let path = self.waiting_path(meeting_id)?;
        match read_waiting(&path) {
            Ok(w) if still_waits(&w.told_apart_at) => Some(w),
            Ok(_) => {
                remove(&path);
                None
            }
            Err(ReadError::Unreadable) => {
                set_aside(&path);
                None
            }
            Err(ReadError::Missing | ReadError::Unavailable(_)) => None,
        }
    }

    /// Writes what waits in a meeting; `None`, or no voice, removes it.
    pub(super) fn set_waiting(&self, meeting_id: &str, waiting: Option<Waiting>) -> Result<()> {
        let Some(path) = self.waiting_path(meeting_id) else { return Ok(()) };
        match waiting.filter(|w| !w.voices.is_empty()) {
            Some(waiting) => write(&path, &WaitingFile { version: FORMAT, waiting }),
            None => {
                remove(&path);
                let mut aside = path.into_os_string();
                aside.push(UNREADABLE);
                remove(Path::new(&aside));
                Ok(())
            }
        }
    }

    /// The meetings something waits in.
    pub(super) fn waiting_ids(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.waiting_dir()) else { return Vec::new() };
        entries.flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_string)).collect()
    }

    pub(super) fn drop_all_waiting(&self) -> Result<()> {
        remove_dir(&self.waiting_dir())
    }

    pub(super) fn forget_people(&self) -> Result<()> {
        for name in ["people.json", "people.json.unreadable"] {
            let path = self.dir.join(name);
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn erase(&self) -> Result<()> {
        remove_dir(&self.dir)
    }

    /// What a crash or an unreadable file left: temporary files, and set-aside files past their
    /// days.
    pub(super) fn tidy(&self) {
        let old = std::time::Duration::from_secs(KEEP_DAYS as u64 * 24 * 3600);
        for dir in [self.dir.clone(), self.waiting_dir()] {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let expired = name.ends_with(UNREADABLE)
                    && entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|a| a > old));
                if name.ends_with(".tmp") || expired {
                    remove(&entry.path());
                }
            }
        }
    }
}

fn remove_dir(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
