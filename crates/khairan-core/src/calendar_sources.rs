//! The calendar files and addresses of this computer (Settings on Windows): `calendars.txt`, in the data folder, which the core
//! writes and the Windows and Linux sidecars read (docs/contracts.md §2 and §9).
//!
//! A private calendar address is a secret. It is kept in that file only, readable by the user alone: not in the database, so no
//! backup, export, synchronization, search, `khairan mcp` or agent request can hold it. Nothing here gives it back once saved:
//! a calendar is named by an id, its computer's name and its own name, and no error repeats what was typed.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use anyhow::{Result, bail};
use khairan_protocol::CalendarSourceStatus;
use khairan_protocol::calendar_list::{self, Entry, MAX_LIST_BYTES, MAX_LIST_ENTRIES, PathStyle, Refusal};
use serde::Serialize;

use crate::core::{Core, DeviceKind};
use crate::live::LiveCmd;

/// One calendar of the list, as the interface shows it: never its address or its path.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CalendarSource {
    pub id: String,
    /// `address`, `file`, or `refused` (written by hand: neither fetched nor opened).
    pub kind: String,
    /// The computer's name of an address, the file's name; `None` when a refused entry names neither.
    pub label: Option<String>,
    /// The calendar's own name, once read.
    pub name: Option<String>,
    /// What the sidecar made of it (`ok`, `unreadable`, `unreachable`, `pending`, `refused`), `None` when it has not said.
    pub state: Option<String>,
}

/// One writer of the list at a time.
static WRITING: Mutex<()> = Mutex::new(());

pub(crate) fn list_file() -> PathBuf {
    crate::paths::home().join("calendars.txt")
}

/// The list as it is (empty when there is none). One that cannot be read is an error: writing over it would lose it.
fn read_list() -> Result<String> {
    use std::io::Read;
    let file = match std::fs::File::open(list_file()) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(_) => bail!("la liste des calendriers (calendars.txt) est illisible"),
    };
    let mut text = String::new();
    let read = file.take(MAX_LIST_BYTES + 1).read_to_string(&mut text);
    if read.is_err() || text.len() as u64 > MAX_LIST_BYTES {
        bail!("la liste des calendriers (calendars.txt) est illisible");
    }
    // Some editors begin a file with a byte order mark; all of them go, as the sidecar drops them.
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

/// Replaces the list at once, readable by the user only.
fn write_list(text: &str) -> Result<()> {
    crate::paths::ensure_dirs()?;
    let dest = list_file();
    let new = dest.with_extension("txt.new");
    replace(&dest, &new, |new| crate::paths::write_private(new, text.as_bytes()))?;
    Ok(())
}

/// `dest` replaced by what `write` puts in `new`, which never stays behind: it holds addresses, even cut short.
fn replace(dest: &Path, new: &Path, write: impl FnOnce(&Path) -> std::io::Result<()>) -> std::io::Result<()> {
    let done = write(new).and_then(|()| crate::paths::rename(new, dest));
    if done.is_err() {
        let _ = std::fs::remove_file(new);
    }
    done
}

/// The list without the secrets: what the interface may hold.
fn listed(text: &str, style: PathStyle, statuses: &[CalendarSourceStatus]) -> Vec<CalendarSource> {
    let mut seen = std::collections::HashSet::new();
    calendar_list::entries(text)
        .take(MAX_LIST_ENTRIES)
        .map(|entry| (calendar_list::entry_id(entry), entry))
        // Written twice by hand: one calendar, removed with all its lines.
        .filter(|(id, _)| seen.insert(id.clone()))
        .map(|(id, entry)| {
            let (kind, label) = match calendar_list::check(entry, style) {
                Ok(Entry::Address(address)) => ("address", calendar_list::host(&address).map(String::from)),
                Ok(Entry::File(path)) => ("file", Some(calendar_list::file_name(&path, style).to_owned())),
                Err(_) => ("refused", calendar_list::host(entry).map(String::from)),
            };
            let said = statuses.iter().find(|s| s.id == id);
            CalendarSource {
                id,
                kind: kind.to_owned(),
                label,
                name: said.and_then(|s| s.name.clone()),
                state: said.map(|s| s.state.clone()),
            }
        })
        .collect()
}

/// Why an entry is refused, in the words of the settings: never what was typed.
fn refusal(why: Refusal) -> &'static str {
    match why {
        Refusal::Empty => "indiquez l'adresse ou le fichier d'un calendrier",
        Refusal::Invalid => "cette adresse de calendrier n'est pas lisible : copiez-la de nouveau en entier",
        Refusal::Insecure => "les adresses en http:// sont refusées, le calendrier circulerait en clair : utilisez l'adresse en https://",
        Refusal::Scheme => "seules les adresses en https:// ou webcal:// sont lues",
        Refusal::Credentials => "les adresses qui contiennent un identifiant ou un mot de passe sont refusées",
        Refusal::NotLocal => "choisissez un fichier .ics de cet ordinateur (pas un dossier du réseau), ou une adresse en https://",
    }
}

/// `text` with `source` added. Paths are written as they are on this computer (`style`).
fn added(text: &str, source: &str, style: PathStyle) -> Result<String> {
    // « Copy as path » of Windows' file explorer puts quotes around it.
    let source = source.trim();
    let source = source.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(source).trim();
    if let Err(why) = calendar_list::check(source, style) {
        bail!(refusal(why));
    }
    let id = calendar_list::entry_id(source);
    if calendar_list::entries(text).any(|e| calendar_list::entry_id(e) == id) {
        bail!("ce calendrier est déjà dans la liste");
    }
    let mut out = text.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(source);
    out.push('\n');
    if calendar_list::entries(&out).count() > MAX_LIST_ENTRIES || out.len() as u64 > MAX_LIST_BYTES {
        bail!("la liste des calendriers est pleine : retirez-en un");
    }
    Ok(out)
}

/// `text` without the entries that `id` names; its comments and other lines are kept.
fn removed(text: &str, id: &str) -> String {
    text.split_inclusive('\n').filter(|line| calendar_list::entries(line).next().is_none_or(|e| calendar_list::entry_id(e) != id)).collect()
}

/// Whether `said` names a calendar that the list no longer holds: the answer was read before it was taken out. Not when the
/// list cannot be read.
pub(crate) fn names_a_removed_calendar(said: &[CalendarSourceStatus]) -> bool {
    if said.is_empty() {
        return false;
    }
    let Ok(text) = read_list() else { return false };
    let held: std::collections::HashSet<String> = calendar_list::entries(&text).map(calendar_list::entry_id).collect();
    said.iter().any(|s| !held.contains(&s.id))
}

/// Forgets every calendar ("Delete everything"), private addresses being secrets. On Linux (`os`, as `std::env::consts::OS`) the
/// list stays: the user writes it by hand, and Settings does not show it. A copy left by an interrupted write goes everywhere.
pub(crate) fn erase(os: &str) -> std::io::Result<()> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let list = (os != "linux").then(list_file);
    for file in list.into_iter().chain([list_file().with_extension("txt.new")]) {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Forgets the events read so far, and those of a request not answered yet (`live::calendar`).
pub(crate) fn forget_events(inner: &crate::core::Inner) {
    let mut cache = inner.calendar_cache.lock().unwrap_or_else(|e| e.into_inner());
    // Under the lock of the events: an answer is kept or not on one side of this or the other.
    inner.calendar_list_changes.fetch_add(1, Ordering::SeqCst);
    cache.clear();
}

impl Core {
    /// Only a computer reads this list.
    fn calendar_list_is_here(&self) -> Result<()> {
        if self.inner.device != DeviceKind::Computer {
            bail!("les calendriers se gèrent sur l'ordinateur");
        }
        Ok(())
    }

    /// The calendars of the list, and what the sidecar says of each (it reads them to answer, a few seconds at most).
    pub async fn calendar_sources(&self) -> Result<Vec<CalendarSource>> {
        self.calendar_list_is_here()?;
        let text = read_list()?;
        // Whatever the sidecar cannot say is left unknown: the list itself is shown all the same.
        let mut asked = true;
        if calendar_list::entries(&text).next().is_some()
            && let Err(e) = crate::planning::calendar_events(&self.inner, None, None).await
        {
            tracing::warn!("calendar: state of the calendars unknown: {e:#}");
            asked = false;
        }
        let statuses = self.inner.calendar_statuses.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut list = listed(&text, PathStyle::host(), &statuses);
        if !asked {
            // The names read before still stand; a state said before would pass for today's.
            list.iter_mut().for_each(|s| s.state = None);
        }
        Ok(list)
    }

    pub fn add_calendar_source(&self, source: &str) -> Result<Vec<CalendarSource>> {
        self.add_calendar_source_as(source, PathStyle::host())
    }

    fn add_calendar_source_as(&self, source: &str, style: PathStyle) -> Result<Vec<CalendarSource>> {
        self.calendar_list_is_here()?;
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let text = added(&read_list()?, source, style)?;
        write_list(&text)?;
        // The sidecar says again whether there is a calendar to read.
        self.inner.send_live(LiveCmd::RefreshPermissions);
        Ok(listed(&text, style, &[]))
    }

    pub fn remove_calendar_source(&self, id: &str) -> Result<Vec<CalendarSource>> {
        self.calendar_list_is_here()?;
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let before = read_list()?;
        let text = removed(&before, id);
        if text != before {
            write_list(&text)?;
            // Its events must not stay proposed until the next reading.
            forget_events(&self.inner);
            self.inner.send_live(LiveCmd::RefreshPermissions);
        }
        Ok(listed(&text, PathStyle::host(), &[]))
    }
}

#[cfg(test)]
mod tests;
