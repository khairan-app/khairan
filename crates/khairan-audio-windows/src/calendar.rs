//! Upcoming meetings on Windows: the `.ics` files and `https://` addresses of `calendars.txt`, in the data folder. Settings writes
//! the list (the core), and it may be edited by hand: each entry is checked again here, and one that is refused is neither opened
//! nor fetched. Reading, fetching and formatting are `khairan_audio_common::calendar`, shared with Linux.
//!
//! No address or path is ever written to the log: each entry is named by its id.

use std::path::Path;
use std::time::Duration;

use jiff::ZonedDateTime;
#[cfg(any(windows, test))]
use jiff::tz::TimeZone;
#[cfg(any(windows, test))]
use jiff::{SignedDuration, Timestamp};
use khairan_audio_common::calendar::{Fetched, Source, UrlCache, calname, list_entries, to_events, warn_source};
#[cfg(any(windows, test))]
use khairan_audio_common::calendar::{MAX_LIST_BYTES, own_addresses, read_bounded_text};
use khairan_audio_common::ical;
use khairan_protocol::calendar_list::{self, Entry, PathStyle, Refusal, entry_id};
use khairan_protocol::{CalendarEvent, CalendarSourceStatus, PermissionValue};

/// The entries of `list`; some editors begin a file with a byte order mark.
fn entries(list: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut entries = list_entries(list.trim_start_matches('\u{feff}'));
    // Written twice by hand, or as `webcal://` and `https://`: one calendar.
    entries.retain(|e| seen.insert(entry_id(e)));
    entries
}

/// `granted` once the list holds a calendar that is accepted (nothing to grant on Windows).
pub fn status(list: &str) -> PermissionValue {
    let some = entries(list).iter().any(|e| calendar_list::check(e, PathStyle::Windows).is_ok());
    if some { PermissionValue::Granted } else { PermissionValue::Unknown }
}

/// The whole path of `written` (`~/` = the user's folder, which a company may keep on a server: checked again).
fn whole_path(written: &str, home: &Path) -> Result<String, Refusal> {
    let path = match written.strip_prefix("~/").or_else(|| written.strip_prefix("~\\")) {
        Some(rest) => format!("{}\\{rest}", home.to_string_lossy()),
        None => written.to_owned(),
    };
    match calendar_list::check(&path, PathStyle::Windows)? {
        Entry::File(path) => Ok(path),
        Entry::Address(_) => Err(Refusal::NotLocal),
    }
}

/// The list at `path`: empty when there is none, `None` when it cannot be read (held a moment by an antivirus, being saved by
/// hand), which says nothing of what it holds.
#[cfg(any(windows, test))]
fn read_list(path: &Path) -> Option<String> {
    let read = match std::fs::File::open(path) {
        Ok(file) => read_bounded_text(file, MAX_LIST_BYTES),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(String::new()),
        Err(_) => Err("unreadable"),
    };
    read.map_err(|why| warn_source("calendars.txt", why, MAX_LIST_BYTES)).ok()
}

/// Every calendar of `list` as it could be read, and what became of each. Addresses are waited for at most `wait`.
pub fn read(
    list: Option<&str>,
    home: &Path,
    urls: &UrlCache,
    wait: Duration,
    open: impl Fn(&str) -> Result<Option<String>, Refusal>,
) -> (Vec<Source>, Vec<CalendarSourceStatus>) {
    // A list that could not be read asks for no address, so that none is forgotten.
    let Some(list) = list else { return (vec![], vec![]) };
    let entries: Vec<(String, Result<Entry, Refusal>)> = entries(list)
        .into_iter()
        .map(|e| {
            let checked = calendar_list::check(&e, PathStyle::Windows);
            (entry_id(&e), checked)
        })
        .collect();
    let addresses: Vec<String> =
        entries.iter().filter_map(|(_, e)| if let Ok(Entry::Address(a)) = e { Some(a.clone()) } else { None }).collect();
    let mut fetched = urls.snapshot(&addresses, wait).into_iter();
    let (mut sources, mut statuses) = (vec![], vec![]);
    for (id, entry) in entries {
        let (text, state) = match entry {
            Ok(Entry::Address(_)) => {
                let Fetched { text, failed, unusable, pending } = fetched.next().unwrap_or_default();
                let state = match &text {
                    // Being tried again: not yet a failure, whatever the last try said.
                    _ if (failed || unusable) && pending => "pending",
                    _ if failed => "unreachable",
                    // It answers: too large, or not UTF-8.
                    _ if unusable => "unreadable",
                    Some(t) if is_calendar(t) => "ok",
                    Some(_) => "unreadable",
                    None if pending => "pending",
                    None => "unreachable",
                };
                (text, state)
            }
            Ok(Entry::File(written)) => match whole_path(&written, home) {
                Ok(path) => match open(&path) {
                    Ok(Some(text)) if is_calendar(&text) => (Some(text), "ok"),
                    Ok(_) => (None, "unreadable"),
                    Err(_) => (None, refused()),
                },
                Err(_) => (None, refused()),
            },
            Err(_) => (None, refused()),
        };
        let text = text.filter(|t| is_calendar(t));
        let name = text.as_deref().and_then(calname);
        statuses.push(CalendarSourceStatus { id, name: name.clone(), state: state.to_owned() });
        sources.extend(text.map(|text| Source { name, text }));
    }
    (sources, statuses)
}

/// Says once an hour that an entry is refused (never which text it holds).
fn refused() -> &'static str {
    warn_source("an entry of calendars.txt", "refused: not an https address or a file of this computer", 0);
    "refused"
}

/// A page that asks to sign in, or any other file, is no calendar.
fn is_calendar(text: &str) -> bool {
    // As the parser reads it: whole lines, in any case.
    ical::unfold(text).iter().any(|l| l.eq_ignore_ascii_case("BEGIN:VCALENDAR") || l.eq_ignore_ascii_case("BEGIN:VEVENT"))
}

/// The events of `sources` between `from` and `to`; `me` holds the user's addresses.
pub fn events(sources: &[Source], from: &ZonedDateTime, to: &ZonedDateTime, me: &[String]) -> Vec<CalendarEvent> {
    let mut occurrences = vec![];
    for s in sources {
        let components = ical::vevents(&s.text);
        occurrences.extend(ical::expand(&components, from, to).into_iter().map(|o| (s.name.clone(), o)));
    }
    to_events(occurrences, me)
}

/// The range of a `calendar_events` request in this computer's time: from now, for 7 days, as on Linux.
#[cfg(any(windows, test))]
fn range(from: Option<Timestamp>, to: Option<Timestamp>) -> (ZonedDateTime, ZonedDateTime) {
    let zone = TimeZone::system();
    let start = from.map_or_else(ZonedDateTime::now, |t| t.to_zoned_datetime(zone.clone()));
    let end = to.map_or_else(|| start.saturating_add(SignedDuration::from_hours(7 * 24)), |t| t.to_zoned_datetime(zone));
    (start, end)
}

/// What answers `calendar_events` on Windows.
#[cfg(windows)]
mod live {
    use std::path::PathBuf;
    use std::sync::LazyLock;
    use std::time::Instant;

    use crossbeam_channel::Sender;
    use khairan_audio_common::calendar::{MAX_SOURCE_BYTES, URL_WAIT, fetch_through_system_proxy, read_source_file};
    use khairan_audio_common::log;
    use khairan_audio_common::protocol::Outgoing;
    use khairan_protocol::calendar_list::Drive;

    use super::*;

    static URLS: LazyLock<UrlCache> = LazyLock::new(|| UrlCache::apart(Box::new(fetch_through_system_proxy), Box::new(Instant::now)));

    /// What the drive `root` (`C:\`) is.
    fn drive(root: &str) -> Drive {
        use windows::Win32::Storage::FileSystem::GetDriveTypeW;
        let wide: Vec<u16> = root.encode_utf16().chain([0]).collect();
        #[expect(unsafe_code, reason = "GetDriveTypeW: the standard library has no call for it")]
        // SAFETY: `wide` ends with a zero and lives until the call returns, which only reads it.
        let kind = unsafe { GetDriveTypeW(windows::core::PCWSTR(wide.as_ptr())) };
        calendar_list::drive_of(kind)
    }

    /// The text of the file at `path` (whole), its links followed without leaving the computer.
    fn read_local(path: &str) -> Result<Option<String>, Refusal> {
        let path = calendar_list::local_file(path, drive)?;
        Ok(path.and_then(|path| read_source_file(&path, MAX_SOURCE_BYTES, "a .ics file of calendars.txt")))
    }

    fn home() -> PathBuf {
        dirs::home_dir().unwrap_or_default()
    }

    /// The text of `calendars.txt`, in the data folder that the core writes it in; see [`read_list`].
    pub(crate) fn list() -> Option<String> {
        let folder = match khairan_audio_common::env::var_os("HOME") {
            Some(h) => PathBuf::from(h),
            None => khairan_audio_common::env::app_dir(&dirs::data_local_dir().unwrap_or_else(home)),
        };
        read_list(&folder.join("calendars.txt"))
    }

    fn answer(from: &ZonedDateTime, to: &ZonedDateTime) -> Outgoing {
        let list = list();
        let (sources, statuses) = read(list.as_deref(), &home(), &URLS, URL_WAIT, read_local);
        // Windows' accounts are not read.
        let me = own_addresses(vec![], khairan_audio_common::env::var("EMAIL").as_deref(), &entries(list.as_deref().unwrap_or_default()));
        Outgoing::Calendar { events: events(&sources, from, to, &me), sources: statuses }
    }

    /// One thread answers the requests in the order they come.
    pub(crate) struct Worker(Sender<(Option<Timestamp>, Option<Timestamp>)>);

    impl Worker {
        pub(crate) fn start() -> Worker {
            let (tx, rx) = crossbeam_channel::unbounded::<(Option<Timestamp>, Option<Timestamp>)>();
            let spawned = std::thread::Builder::new().name("steno.calendar-requests".into()).spawn(move || {
                for (from, to) in rx {
                    let (start, end) = range(from, to);
                    log::send(&answer(&start, &end));
                }
            });
            if let Err(e) = spawned {
                log::warn(&format!("calendar: no thread to read it: {e}"));
            }
            Worker(tx)
        }

        /// Exactly one `calendar` line answers each request.
        pub(crate) fn ask(&self, from: Option<Timestamp>, to: Option<Timestamp>) {
            if self.0.send((from, to)).is_err() {
                log::send(&Outgoing::Calendar { events: vec![], sources: vec![] });
            }
        }
    }
}

#[cfg(windows)]
pub(crate) use live::{Worker, list};

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use khairan_audio_common::calendar::Fetch;

    use super::*;

    const WAIT: Duration = Duration::from_secs(5);

    fn ics(name: &str, uid: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nX-WR-CALNAME:{name}\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:Point {uid}\r\nDTSTART:20261201T090000Z\r\n\
             DTEND:20261201T093000Z\r\nRRULE:FREQ=WEEKLY;COUNT=2\r\nATTENDEE;CN=Camille Martin:mailto:camille@example.org\r\n\
             END:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    }

    /// Addresses answer from the last part of their path; `down` does not.
    fn cache() -> UrlCache {
        let fetch = |url: &str| match url.rsplit('/').next() {
            Some("team.ics") => Some(ics("Équipe", "web")),
            Some("login") => Some("<html>Sign in</html>".to_owned()),
            _ => None,
        };
        UrlCache::new(Box::new(fetch), Box::new(Instant::now))
    }

    fn at(s: &str) -> ZonedDateTime {
        s.parse::<Timestamp>().unwrap().to_zoned_datetime(TimeZone::UTC)
    }

    #[test]
    fn a_file_and_an_address_give_their_meetings_and_an_unreachable_one_holds_nothing() {
        let list = "C:\\agendas\\work.ics\nhttps://calendar.example.org/team.ics\nhttps://down.example.org/private-1a2b/basic.ics\n\
                    https://calendar.example.org/login\n~/missing.ics\n";
        let open = |p: &str| Ok((p == "C:\\agendas\\work.ics").then(|| ics("Travail", "file")));
        let (sources, statuses) = read(Some(list), Path::new("C:\\Users\\camille"), &cache(), WAIT, open);
        let states: Vec<&str> = statuses.iter().map(|s| s.state.as_str()).collect();
        assert_eq!(states, ["ok", "ok", "unreachable", "unreadable", "unreadable"]);
        assert_eq!(statuses[1].name.as_deref(), Some("Équipe"));
        assert_eq!(statuses[2].id, entry_id("https://down.example.org/private-1a2b/basic.ics"));
        assert!(!format!("{statuses:?}").contains("private-1a2b"));
        let found = events(&sources, &at("2026-12-01T00:00:00Z"), &at("2026-12-15T00:00:00Z"), &[]);
        assert_eq!(found.len(), 4, "two series of two");
        assert!(found.iter().all(|e| e.series.is_some() && e.attendees[0].name.as_deref() == Some("Camille Martin")));
    }

    #[test]
    fn whoever_reads_their_own_google_calendar_is_not_their_own_guest() {
        let own = "https://calendar.google.com/calendar/ical/Camille%40example.org/private-1a2b/basic.ics";
        let list = format!("{own}\nhttps://calendar.example.org/team.ics\n");
        let cache = UrlCache::new(
            Box::new(|url: &str| Some(ics("Équipe", if url.contains("google") { "own" } else { "team" }))),
            Box::new(Instant::now),
        );
        let (sources, _) = read(Some(&list), Path::new("C:\\Users\\camille"), &cache, WAIT, |_| Ok(None));
        let (from, to) = (at("2026-12-01T00:00:00Z"), at("2026-12-08T00:00:00Z"));
        let found = events(&sources, &from, &to, &own_addresses(vec![], None, &entries(&list)));
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|e| e.attendees[0].me), "in their team's calendar too: {found:?}");
        let found = events(&sources, &from, &to, &own_addresses(vec![], None, &entries("https://calendar.example.org/team.ics\n")));
        assert!(found.iter().all(|e| !e.attendees[0].me));
    }

    #[test]
    fn a_network_path_written_by_hand_is_never_opened() {
        let list = "\\\\server\\share\\a.ics\n//server/share/b.ics\n\\\\?\\UNC\\server\\share\\c.ics\n\\\\.\\pipe\\d\n\
                    http://calendar.example.org/private-1a2b\nhttps://camille:s3cret@calendar.example.org/e.ics\n~/f.ics\n";
        let opened = std::sync::Mutex::new(vec![]);
        let open = |p: &str| {
            opened.lock().unwrap().push(p.to_owned());
            Ok(None)
        };
        // A company keeps the user's folder on a server: `~/` leads there.
        let (sources, statuses) = read(Some(list), Path::new("\\\\server\\homes\\camille"), &cache(), WAIT, open);
        assert!(sources.is_empty() && opened.into_inner().unwrap().is_empty());
        assert!(statuses.iter().all(|s| s.state == "refused"), "{statuses:?}");
        assert_eq!(statuses.len(), 7);
    }

    #[test]
    fn a_path_that_leads_to_the_network_is_said_refused() {
        let (sources, statuses) = read(Some("Z:\\team.ics\n"), Path::new("C:\\Users\\camille"), &cache(), WAIT, |_| Err(Refusal::NotLocal));
        assert!(sources.is_empty());
        assert_eq!(statuses[0].state, "refused");
    }

    #[test]
    fn a_byte_order_mark_does_not_hide_the_first_entry() {
        let list = "\u{feff}https://calendar.example.org/team.ics\n";
        assert_eq!(status(list), PermissionValue::Granted);
        let (_, statuses) = read(Some(list), Path::new("C:\\Users\\camille"), &cache(), WAIT, |_| Ok(None));
        assert_eq!((statuses[0].id.clone(), statuses[0].state.as_str()), (entry_id("https://calendar.example.org/team.ics"), "ok"));
    }

    #[test]
    fn an_address_tried_again_after_a_failure_is_said_pending() {
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let (release, held) = std::sync::mpsc::channel::<()>();
        let held = std::sync::Mutex::new(held);
        let fetch = move |_: &str| {
            if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                return Fetch::Failed;
            }
            let _ = held.lock().unwrap().recv();
            Fetch::Text(ics("Équipe", "web"))
        };
        let start = Instant::now();
        let later = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let shift = std::sync::Arc::clone(&later);
        let clock = move || start + Duration::from_secs(shift.load(std::sync::atomic::Ordering::SeqCst));
        let urls = UrlCache::apart(Box::new(fetch), Box::new(clock));
        let list = "https://calendar.example.org/team.ics\n";
        let state = |wait| read(Some(list), Path::new("C:\\Users\\camille"), &urls, wait, |_| Ok(None)).1[0].state.clone();
        assert_eq!(state(WAIT), "unreachable");
        later.store(120, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(state(Duration::from_millis(50)), "pending");
        release.send(()).unwrap();
        assert_eq!(state(WAIT), "ok");
    }

    #[test]
    fn an_address_that_answers_with_what_cannot_be_read_is_unreadable_not_unreachable() {
        let urls = UrlCache::apart(Box::new(|_: &str| Fetch::Unusable), Box::new(Instant::now));
        let list = "https://calendar.example.org/huge.ics\n";
        let (sources, statuses) = read(Some(list), Path::new("C:\\Users\\camille"), &urls, WAIT, |_| Ok(None));
        assert!(sources.is_empty());
        assert_eq!(statuses[0].state, "unreadable");
    }

    #[test]
    fn an_unreadable_address_being_tried_again_is_said_pending() {
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let (release, held) = std::sync::mpsc::channel::<()>();
        let held = std::sync::Mutex::new(held);
        let fetch = move |_: &str| {
            if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                return Fetch::Unusable;
            }
            let _ = held.lock().unwrap().recv();
            Fetch::Text(ics("Équipe", "web"))
        };
        let start = Instant::now();
        let later = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let shift = std::sync::Arc::clone(&later);
        let clock = move || start + Duration::from_secs(shift.load(std::sync::atomic::Ordering::SeqCst));
        let urls = UrlCache::apart(Box::new(fetch), Box::new(clock));
        let list = "https://calendar.example.org/team.ics\n";
        let state = |wait| read(Some(list), Path::new("C:\\Users\\camille"), &urls, wait, |_| Ok(None)).1[0].state.clone();
        assert_eq!(state(WAIT), "unreadable");
        later.store(700, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(state(Duration::from_millis(50)), "pending");
        release.send(()).unwrap();
        assert_eq!(state(WAIT), "ok");
    }

    #[test]
    fn a_list_that_cannot_be_read_forgets_no_address() {
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let fetch = move |_: &str| match calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
            0 => Fetch::Text(ics("Équipe", "web")),
            _ => Fetch::Failed,
        };
        let start = Instant::now();
        let later = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let shift = std::sync::Arc::clone(&later);
        let clock = move || start + Duration::from_secs(shift.load(std::sync::atomic::Ordering::SeqCst));
        let urls = UrlCache::apart(Box::new(fetch), Box::new(clock));
        let dir = std::env::temp_dir().join(format!("khairan-list-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("calendars.txt");
        std::fs::write(&file, "https://calendar.example.org/team.ics\n").unwrap();
        let ask = |list: Option<String>| read(list.as_deref(), Path::new("C:\\Users\\camille"), &urls, WAIT, |_| Ok(None));
        assert_eq!(ask(read_list(&file)).1[0].state, "ok");
        later.store(700, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(ask(read_list(&file)).1[0].state, "unreachable");
        // A folder in its place: there, but not read.
        assert_eq!(read_list(&dir), None);
        ask(read_list(&dir));
        assert_eq!(ask(read_list(&file)).0.len(), 1, "the last copy is still there");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(read_list(&file), Some(String::new()), "no file: no calendar");
    }

    #[test]
    fn a_range_without_end_lasts_seven_days() {
        let from: Timestamp = "2026-12-01T00:00:00Z".parse().unwrap();
        let (start, end) = range(Some(from), None);
        assert_eq!((start.timestamp(), end.timestamp().duration_since(from).as_hours()), (from, 7 * 24));
    }

    #[test]
    fn component_names_are_read_in_any_case_and_an_entry_written_twice_once() {
        let lower = ics("Travail", "file").replace("BEGIN:", "begin:").replace("END:", "end:");
        let list = "C:\\a.ics\nC:\\a.ics\nhttps://calendar.example.org/team.ics\nwebcal://calendar.example.org/team.ics\n";
        let (sources, statuses) = read(Some(list), Path::new("C:\\Users\\camille"), &cache(), WAIT, |_| Ok(Some(lower.clone())));
        assert_eq!(statuses.iter().map(|s| s.state.as_str()).collect::<Vec<_>>(), ["ok", "ok"]);
        assert_eq!(sources.len(), 2);
    }

    /// The first fetch ends between the reading of the copies and that of the state: a file read in between lets it.
    #[test]
    fn a_fetch_that_ends_while_the_list_is_read_is_not_said_unreachable() {
        let (release, held) = std::sync::mpsc::channel::<()>();
        let held = std::sync::Mutex::new(held);
        let fetch = move |_: &str| {
            let _ = held.lock().unwrap().recv();
            Some(ics("Équipe", "web"))
        };
        let urls = UrlCache::new(Box::new(fetch), Box::new(Instant::now));
        let address = "https://calendar.example.org/team.ics";
        let open = |_: &str| {
            release.send(()).unwrap();
            urls.texts(&[address.to_owned()], WAIT);
            Ok(None)
        };
        let list = format!("C:\\a.ics\n{address}\n");
        let (_, statuses) = read(Some(&list), Path::new("C:\\Users\\camille"), &urls, Duration::from_millis(20), open);
        assert_eq!(statuses[1].state, "pending");
    }

    #[test]
    fn a_very_slow_address_does_not_hide_the_others() {
        let (release, held) = std::sync::mpsc::channel::<()>();
        let held = std::sync::Mutex::new(held);
        let fetch = move |url: &str| {
            if url.contains("slow") {
                let _ = held.lock().unwrap().recv();
            }
            Fetch::Text(ics("Équipe", "web"))
        };
        let urls = UrlCache::apart(Box::new(fetch), Box::new(Instant::now));
        let list = "https://slow.example.org/a.ics\nhttps://calendar.example.org/team.ics\n";
        let (sources, statuses) = read(Some(list), Path::new("C:\\Users\\camille"), &urls, Duration::from_millis(500), |_| Ok(None));
        drop(release);
        assert_eq!(statuses.iter().map(|s| s.state.as_str()).collect::<Vec<_>>(), ["pending", "ok"]);
        assert_eq!(sources.len(), 1);
    }

    #[test]
    fn a_calendar_is_announced_only_when_the_list_holds_one() {
        assert_eq!(status(""), PermissionValue::Unknown);
        assert_eq!(status("# rien\n\\\\server\\share\\a.ics\n"), PermissionValue::Unknown);
        assert_eq!(status("https://calendar.example.org/team.ics\n"), PermissionValue::Granted);
    }
}
