//! The sound a watch recorded with its own microphone, on its way to the phone. The watch sends it in pieces, as often as it has
//! to: a link that drops in the middle is the usual case. A piece is on the disk of the phone before the watch is told so, and only
//! then does the watch erase it.
//!
//! What came is kept in a folder of files, not in the database: on Android a piece may come while the app is closed, and is taken
//! without opening the data. The meeting itself is made by the core once the app runs (`Core::take_in_wrist`).

mod meetings;
mod notes;
mod questions;

pub use crate::inbound::wrist::{Head, Piece, Refused, SoundKind, Stretch, Why};
pub use meetings::{Join, OnWatch, Sound, SoundStretch};
pub use notes::Said;

use crate::inbound::wrist as inbound;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

/// How long the phone remembers a recording that is over: said again, it is not a new one.
const REMEMBERED: Duration = Duration::from_secs(60 * 24 * 3600);
/// Recordings under way at once: more than a watch ever keeps.
const MAX_KEPT: usize = 200;
/// Names of the recordings that are over, at most: the oldest are forgotten first, far more than 60 days of notes.
const MAX_REMEMBERED: usize = 1_000;
/// Bytes that must be free before a refused sound is asked for again: a few pieces.
const ROOM: usize = 1 << 20;

const HEAD: &str = "head.json";
const KNOWN: &str = "phone.json";

/// What the phone answers: said again as often as it is asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    pub v: u32,
    pub id: String,
    /// The pieces that are on the disk of the phone: the watch may erase them.
    pub have: Vec<u32>,
    /// Everything is: the watch may forget the recording.
    pub all: bool,
    /// The meeting is confidential: the watch says no more of it than that, and its time.
    pub secret: bool,
    /// The phone has no room left.
    pub full: bool,
}

/// What the phone knows of a recording and the watch does not.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    /// Chosen before the meeting is made: an app stopped in between does not make two.
    meeting: Option<String>,
    made: bool,
    secret: bool,
    /// The user no longer waits for what is missing.
    without: bool,
    /// Its sound is a recording of the phone like any other.
    over: bool,
}

/// One recording, as far as it came.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    head: Option<Head>,
    known: Known,
    pieces: BTreeSet<u32>,
}

impl Kept {
    fn missing(&self, head: &Head) -> usize {
        (0..head.pieces).filter(|n| !self.pieces.contains(n) && !head.lost.contains(n)).count()
    }

    /// The watch stopped, and all that it can give is here.
    fn is_whole(&self, head: &Head) -> bool {
        head.over && self.missing(head) == 0
    }

    fn told(&self, id: &str, full: bool) -> Told {
        let all = self.known.over || self.head.as_ref().is_some_and(|h| self.is_whole(h));
        Told { v: inbound::VERSION, id: id.into(), have: self.pieces.iter().copied().collect(), all, secret: self.known.secret, full }
    }
}

/// The folder where what a watch sends waits.
#[derive(Debug, Clone)]
pub struct Inbox {
    folder: PathBuf,
}

/// The app and what the system starts without it are in one process.
fn alone() -> MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    ALONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The folders that a sound was refused in, for want of room.
fn refused() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    static REFUSED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    REFUSED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn no_room(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded)
}

fn read<T: DeserializeOwned>(file: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
}

/// Written whole, or not at all, and on the disk when it returns.
fn write(file: &Path, what: &impl Serialize) -> io::Result<()> {
    let new = file.with_extension("new");
    let mut to = std::fs::File::create(&new)?;
    to.write_all(&serde_json::to_vec(what)?)?;
    to.sync_all()?;
    std::fs::rename(new, file)
}

impl Inbox {
    #[must_use]
    pub fn new(folder: PathBuf) -> Inbox {
        Inbox { folder }
    }

    fn dir(&self, id: &str) -> PathBuf {
        self.folder.join(id)
    }

    fn kept(&self, id: &str) -> Kept {
        let dir = self.dir(id);
        let names = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok());
        Kept {
            head: read(&dir.join(HEAD)),
            known: read(&dir.join(KNOWN)).unwrap_or_default(),
            pieces: names.filter_map(|n| n.strip_suffix(".aac")?.parse().ok()).collect(),
        }
    }

    /// The phone refused a sound for want of room, and still has none: the watch does not send it in vain.
    #[must_use]
    pub fn full(&self) -> bool {
        if !refused().contains(&self.folder) {
            return false;
        }
        let room = self.has_room();
        if room {
            refused().remove(&self.folder);
        }
        !room
    }

    fn has_room(&self) -> bool {
        let trial = self.folder.join("room");
        let room = std::fs::write(&trial, vec![1; ROOM]).is_ok();
        let _ = std::fs::remove_file(trial);
        room
    }

    fn cannot(&self, e: &io::Error) -> bool {
        let full = no_room(e);
        if full {
            refused().insert(self.folder.clone());
        }
        full
    }

    fn is_over(&self, id: &str) -> bool {
        read::<Known>(&self.dir(id).join(KNOWN)).is_some_and(|known| known.over)
    }

    fn room_for(&self, id: &str) -> io::Result<()> {
        let dir = self.dir(id);
        if !dir.is_dir() && self.ids().iter().filter(|id| !self.is_over(id)).count() >= MAX_KEPT {
            return Err(io::ErrorKind::QuotaExceeded.into());
        }
        std::fs::create_dir_all(dir)
    }

    /// The watch says where a recording is. The answer: what the phone has of it.
    ///
    /// # Errors
    ///
    /// [`Refused`]: not something this version understands.
    pub fn head(&self, text: &[u8]) -> Result<Told, Refused> {
        let head = inbound::head(text)?;
        let _alone = alone();
        let mut kept = self.kept(&head.id);
        if kept.known.over || kept.head.as_ref().is_some_and(|old| old.rev >= head.rev) {
            return Ok(kept.told(&head.id, false));
        }
        let id = head.id.clone();
        // Over without any sound, and nothing was said of it before: taken, and there is nothing to keep.
        if head.stretches.is_empty() && !self.dir(&id).is_dir() {
            kept.head = Some(head);
            return Ok(kept.told(&id, false));
        }
        let written = self.room_for(&id).and_then(|()| write(&self.dir(&id).join(HEAD), &head));
        match written {
            Ok(()) => kept.head = Some(head),
            Err(e) => {
                tracing::warn!("what a watch says of a recording is not kept: {e}");
                return Ok(kept.told(&id, self.cannot(&e)));
            }
        }
        Ok(kept.told(&id, self.full()))
    }

    /// A piece came, in `file`, which is taken away. The answer has it only if it is what the watch sent, and on the disk.
    ///
    /// # Errors
    ///
    /// [`Refused`]: not a piece, or damaged on its way.
    pub fn piece(&self, text: &[u8], file: &Path) -> Result<Told, Refused> {
        let taken = self.take(text, file);
        let _ = std::fs::remove_file(file);
        taken
    }

    fn take(&self, text: &[u8], file: &Path) -> Result<Told, Refused> {
        let piece = inbound::piece(text)?;
        if !inbound::same(file, &piece).map_err(|_unread| Refused::Damaged)? {
            // Cut short by a disk that is full, maybe: the watch is told so at its next word.
            if !self.has_room() {
                refused().insert(self.folder.clone());
            }
            return Err(Refused::Damaged);
        }
        let _alone = alone();
        let mut kept = self.kept(&piece.id);
        if kept.known.over || kept.pieces.contains(&piece.n) {
            return Ok(kept.told(&piece.id, false));
        }
        let to = self.dir(&piece.id).join(format!("{}.aac", piece.n));
        let written = self.room_for(&piece.id).and_then(|()| {
            // Copied, not moved: it may come from another disk, and it is whole under its name.
            let new = to.with_extension("new");
            std::fs::copy(file, &new)?;
            // Windows only does it for a file that is open for writing.
            std::fs::OpenOptions::new().write(true).open(&new)?.sync_all()?;
            std::fs::rename(new, &to)
        });
        match written {
            Ok(()) => {
                kept.pieces.insert(piece.n);
                Ok(kept.told(&piece.id, false))
            }
            Err(e) => {
                tracing::warn!("a piece of a watch is not kept: {e}");
                let _ = std::fs::remove_file(to.with_extension("new"));
                Ok(kept.told(&piece.id, self.cannot(&e)))
            }
        }
    }

    fn ids(&self) -> Vec<String> {
        let names = std::fs::read_dir(&self.folder).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok());
        let mut ids: Vec<String> = names.filter(|n| inbound::valid_id(n)).collect();
        ids.sort();
        ids
    }

    /// The meetings that a watch recorded lately, or still does.
    #[must_use]
    pub fn meetings(&self) -> Vec<String> {
        self.ids().iter().filter_map(|id| self.kept(id).known.meeting).collect()
    }

    /// The recordings that wait for something here.
    fn under_way(&self) -> Vec<(String, Kept)> {
        let ids = self.ids().into_iter().filter(|id| !self.is_over(id));
        ids.map(|id| (id.clone(), self.kept(&id))).collect()
    }

    /// The recordings under way whose meeting is confidential: the watch says no more of them than that.
    #[must_use]
    pub fn secrets(&self) -> Vec<String> {
        self.under_way().into_iter().filter(|(_, kept)| kept.known.secret).map(|(id, _)| id).collect()
    }

    fn known(&self, id: &str, known: &Known) -> io::Result<()> {
        write(&self.dir(id).join(KNOWN), known)
    }

    /// The sound is elsewhere, or nobody wants it: only the name of the recording stays.
    fn over(&self, id: &str, known: &Known) -> io::Result<()> {
        let _alone = alone();
        self.known(id, &Known { over: true, ..known.clone() })?;
        for n in self.kept(id).pieces {
            let _ = std::fs::remove_file(self.dir(id).join(format!("{n}.aac")));
        }
        let _ = std::fs::remove_file(self.dir(id).join(HEAD));
        Ok(())
    }

    /// Forgets the recordings that were over long before `now`, then the oldest ones if there are still too many.
    fn clean(&self, now: SystemTime) {
        let over = self.ids().into_iter().filter(|id| self.is_over(id));
        let since = |id: &String| std::fs::metadata(self.dir(id).join(KNOWN)).and_then(|m| m.modified()).ok();
        let mut over: Vec<_> = over.map(|id| (since(&id), id)).collect();
        over.sort_by(|a, b| b.cmp(a));
        for (n, (at, id)) in over.into_iter().enumerate() {
            let old = at.and_then(|at| now.duration_since(at).ok()).is_some_and(|d| d > REMEMBERED);
            if old || n >= MAX_REMEMBERED {
                let _ = std::fs::remove_dir_all(self.dir(&id));
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
