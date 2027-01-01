//! The calendar files and addresses of this computer (Settings on Windows and Linux), which the core writes in the data folder and
//! the Windows and Linux sidecars read (docs/contracts.md §2 and §9): in `calendars.txt`, and on Linux in `calendars-added.txt`,
//! since `calendars.txt` is there the user's own file, shown in Settings and never written (`Lists`).
//!
//! A private calendar address is a secret. It is kept in that file only, readable by the user alone: not in the database, so no
//! backup, export, synchronization, search, `khairan mcp` or agent request can hold it. Nothing here gives it back once saved:
//! a calendar is named by an id, its computer's name and its own name, and no error repeats what was typed.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use anyhow::{Result, bail};
use khairan_protocol::CalendarSourceStatus;
use khairan_protocol::calendar_list::{self, ADDED_FILE, Entry, LIST_FILE, MAX_LIST_BYTES, MAX_LIST_ENTRIES, PathStyle, Refusal};
use serde::Serialize;

use crate::core::{Core, DeviceKind};
use crate::live::LiveCmd;
use crate::paths::Stays;

/// One calendar of the list, as the interface shows it: never its address or its path.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CalendarSource {
    pub id: String,
    /// `address`, `file`, `refused` (written by hand: neither fetched nor opened), or `list`: the user's own list on Linux, when
    /// it cannot be read.
    pub kind: String,
    /// The computer's name of an address, the file's name; `None` when neither is sure, even for one added in Settings.
    pub label: Option<String>,
    /// The calendar's own name, once read.
    pub name: Option<String>,
    /// What the sidecar made of it (`ok`, `unreadable`, `unreachable`, `pending`, `refused`), `None` when it has not said.
    pub state: Option<String>,
    /// Linux: written in `calendars.txt` by the user, and for them alone to remove.
    pub by_hand: bool,
}

/// The lists of this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lists {
    /// `calendars.txt`, which Settings writes and the user may edit.
    One(PathStyle),
    /// Linux: `calendars.txt`, the user's own, never written nor removed; what Settings adds is in `calendars-added.txt`.
    Apart,
}

impl Lists {
    /// Those of the system `os`, as `std::env::consts::OS` names it.
    fn of(os: &str) -> Lists {
        match os {
            "linux" => Lists::Apart,
            "windows" => Lists::One(PathStyle::Windows),
            _ => Lists::One(PathStyle::Unix),
        }
    }

    fn host() -> Lists {
        Lists::of(std::env::consts::OS)
    }

    /// The list that Settings writes.
    fn written(self) -> PathBuf {
        crate::paths::home().join(if self == Lists::Apart { ADDED_FILE } else { LIST_FILE })
    }

    /// How the paths of this computer are written.
    fn style(self) -> PathStyle {
        match self {
            Lists::One(style) => style,
            Lists::Apart => PathStyle::Unix,
        }
    }

    /// What the user wrote by hand beside the list of Settings. `None` when it cannot be read, which keeps nothing of Settings from
    /// working.
    fn by_hand(self) -> Option<String> {
        if self == Lists::Apart { read_list(&list_file()).ok() } else { Some(String::new()) }
    }
}

/// One writer of the list at a time.
static WRITING: Mutex<()> = Mutex::new(());

fn list_file() -> PathBuf {
    crate::paths::home().join(LIST_FILE)
}

/// The list that Settings writes on this computer.
#[cfg(all(test, unix))]
pub(crate) fn settings_list() -> PathBuf {
    Lists::host().written()
}

/// The list at `path` as it is (empty when there is none). One that cannot be read is an error: writing over it would lose it.
fn read_list(path: &Path) -> Result<String> {
    use std::io::Read;
    let unreadable = || anyhow::anyhow!("la liste des calendriers ({}) est illisible", path.file_name().unwrap_or_default().display());
    let found = match std::fs::metadata(path) {
        Ok(found) => found,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(_) => return Err(unreadable()),
    };
    // Opening a named pipe would wait for whoever writes in it.
    if !found.is_file() {
        return Err(unreadable());
    }
    let mut text = String::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(MAX_LIST_BYTES + 1).read_to_string(&mut text));
    if read.is_err() || text.len() as u64 > MAX_LIST_BYTES {
        return Err(unreadable());
    }
    // Some editors begin a file with a byte order mark; all of them go, as the sidecar drops them.
    Ok(calendar_list::without_marks(&text).to_owned())
}

/// Replaces the list `dest` at once, readable by the user only, whatever the rights of the one it replaces.
fn write_list(dest: &Path, text: &str) -> Result<()> {
    crate::paths::ensure_dirs()?;
    let new = dest.with_extension("txt.new");
    replace(dest, &new, |new| crate::paths::write_private(new, text.as_bytes()))?;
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

/// The calendars of `text`, the list of Settings, and of the user's own one, without the secrets: what the interface may hold.
fn listed(lists: Lists, by_hand: Option<&str>, text: &str, statuses: &[CalendarSourceStatus]) -> Vec<CalendarSource> {
    let named = |id: String, entry: &std::result::Result<Entry, Refusal>, label: Option<String>, by_hand: bool| {
        let kind = match entry {
            Ok(Entry::Address(_)) => "address",
            Ok(Entry::File(_)) => "file",
            Err(_) => "refused",
        };
        let said = statuses.iter().find(|s| s.id == id);
        let (name, state) = (said.and_then(|s| s.name.clone()), said.map(|s| s.state.clone()));
        CalendarSource { id, kind: kind.to_owned(), label, name, state, by_hand }
    };
    match lists {
        Lists::One(style) => {
            let mut seen = std::collections::HashSet::new();
            calendar_list::read_entries(text)
                .map(|entry| (calendar_list::entry_id(entry), entry))
                // Written twice by hand: one calendar, removed with all its lines.
                .filter(|(id, _)| seen.insert(id.clone()))
                .map(|(id, entry)| named(id, &calendar_list::check(entry, style), calendar_list::label(entry, style), false))
                .collect()
        }
        Lists::Apart => {
            let unread = by_hand.is_none().then(|| CalendarSource {
                id: LIST_FILE.into(),
                kind: "list".into(),
                label: Some(LIST_FILE.into()),
                name: None,
                state: Some("unreadable".into()),
                by_hand: true,
            });
            let read = calendar_list::of_linux(by_hand.unwrap_or_default(), text);
            unread.into_iter().chain(read.into_iter().map(|l| named(l.id, &l.entry, l.label, l.by_hand))).collect()
        }
    }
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

/// `text` with `source` added, `by_hand` being the user's own list beside it. Paths are written as they are on this computer
/// (`style`).
fn added(text: &str, by_hand: &str, source: &str, style: PathStyle) -> Result<String> {
    // « Copy as path » of Windows' file explorer puts quotes around it.
    let source = source.trim();
    let source = source.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(source).trim();
    if let Err(why) = calendar_list::check(source, style) {
        bail!(refusal(why));
    }
    let id = calendar_list::entry_id(source);
    // A line of the user's own list that is not read, past the first ones, takes nothing from Settings.
    if calendar_list::entries(text).chain(calendar_list::read_entries(by_hand)).any(|e| calendar_list::entry_id(e) == id) {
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

/// Whether `said` names a calendar that is no longer read from any list: the answer was read before it was taken out. Not when a list
/// cannot be read.
pub(crate) fn names_a_removed_calendar(said: &[CalendarSourceStatus]) -> bool {
    names_a_calendar_removed_from(Lists::host(), said)
}

fn names_a_calendar_removed_from(lists: Lists, said: &[CalendarSourceStatus]) -> bool {
    if said.is_empty() {
        return false;
    }
    let (Ok(text), Some(by_hand)) = (read_list(&lists.written()), lists.by_hand()) else { return false };
    let held: std::collections::HashSet<String> =
        calendar_list::read_entries(&text).chain(calendar_list::read_entries(&by_hand)).map(calendar_list::entry_id).collect();
    said.iter().any(|s| !held.contains(&s.id))
}

/// Forgets every calendar added in Settings ("Delete everything"), private addresses being secrets, with what was read of them. The
/// list that a user of Linux writes by hand stays. A copy left by an interrupted write goes everywhere.
pub(crate) fn erase(inner: &crate::core::Inner) -> std::result::Result<(), Stays> {
    let erased = erase_lists(Lists::host());
    forget_events(inner);
    if Lists::host() == Lists::Apart {
        // There may be no calendar left to read: the interface then leads to the setting.
        inner.send_live(LiveCmd::RefreshPermissions);
    }
    erased
}

fn erase_lists(lists: Lists) -> std::result::Result<(), Stays> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let list = crate::paths::remove_file(&lists.written());
    let mut copies = vec![list_file(), lists.written()];
    copies.dedup();
    copies.iter().fold(list, |done, list| done.and(crate::paths::remove_file(&list.with_extension("txt.new"))))
}

/// Forgets the events read so far, and those of a request not answered yet (`live::calendar`).
fn forget_events(inner: &crate::core::Inner) {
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

    /// The calendars of the lists, and what the sidecar says of each (it reads them to answer, a few seconds at most).
    pub async fn calendar_sources(&self) -> Result<Vec<CalendarSource>> {
        self.calendar_sources_in(Lists::host()).await
    }

    async fn calendar_sources_in(&self, lists: Lists) -> Result<Vec<CalendarSource>> {
        self.calendar_list_is_here()?;
        let (text, by_hand) = (read_list(&lists.written())?, lists.by_hand());
        // Whatever the sidecar cannot say is left unknown: the list itself is shown all the same.
        let mut asked = true;
        if calendar_list::entries(&text).chain(calendar_list::entries(by_hand.as_deref().unwrap_or_default())).next().is_some()
            && let Err(e) = crate::planning::calendar_events(&self.inner, None, None).await
        {
            tracing::warn!("calendar: state of the calendars unknown: {e:#}");
            asked = false;
        }
        let statuses = self.inner.calendar_statuses.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut list = listed(lists, by_hand.as_deref(), &text, &statuses);
        if !asked {
            // The names read before still stand; a state said before would pass for today's.
            list.iter_mut().filter(|s| s.kind != "list").for_each(|s| s.state = None);
        }
        Ok(list)
    }

    pub fn add_calendar_source(&self, source: &str) -> Result<Vec<CalendarSource>> {
        self.add_calendar_source_in(Lists::host(), source)
    }

    fn add_calendar_source_in(&self, lists: Lists, source: &str) -> Result<Vec<CalendarSource>> {
        self.calendar_list_is_here()?;
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let by_hand = lists.by_hand();
        let text = added(&read_list(&lists.written())?, by_hand.as_deref().unwrap_or_default(), source, lists.style())?;
        write_list(&lists.written(), &text)?;
        // The sidecar says again whether there is a calendar to read.
        self.inner.send_live(LiveCmd::RefreshPermissions);
        Ok(listed(lists, by_hand.as_deref(), &text, &[]))
    }

    pub fn remove_calendar_source(&self, id: &str) -> Result<Vec<CalendarSource>> {
        self.remove_calendar_source_in(Lists::host(), id)
    }

    fn remove_calendar_source_in(&self, lists: Lists, id: &str) -> Result<Vec<CalendarSource>> {
        self.calendar_list_is_here()?;
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let before = read_list(&lists.written())?;
        let text = removed(&before, id);
        if text != before {
            write_list(&lists.written(), &text)?;
            // Its events must not stay proposed until the next reading.
            forget_events(&self.inner);
            self.inner.send_live(LiveCmd::RefreshPermissions);
        }
        Ok(listed(lists, lists.by_hand().as_deref(), &text, &[]))
    }
}

#[cfg(test)]
mod tests;
