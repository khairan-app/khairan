//! What the Linux and Windows sidecars do with calendars: the `.ics` files and `https://` addresses of `calendars.txt`, and the
//! occurrences they give. Read only; nothing is written to a calendar. Where the list is, what is accepted in it and the other
//! calendar sources are each sidecar's.
//!
//! Addresses are fetched in a background thread ([`UrlCache`]): a calendar request waits at most a few seconds for them, then
//! uses the last copy of each, so an unreachable address never makes the request time out. After a failure an address is tried
//! again 1, 5, then 15 minutes later.

use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use khairan_protocol::calendar_list::{Entry, Refusal};
use khairan_protocol::{CalendarAttendee, CalendarEvent, CalendarSourceStatus, iso8601};

use crate::ical;

pub use khairan_protocol::calendar_list::{MAX_LIST_BYTES, MAX_LIST_ENTRIES, MAX_LISTED};

/// Largest calendar source read, in bytes: a `.ics` file or address, or the events of one Evolution
/// Data Server cache. Years of a busy calendar fit many times over. A larger one is left out.
pub const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

/// The text `reader` holds, when it is UTF-8 of at most `max` bytes (at most `max + 1` are read).
pub fn read_bounded_text(reader: impl Read, max: u64) -> Result<String, &'static str> {
    let mut buf = Vec::new();
    reader.take(max.saturating_add(1)).read_to_end(&mut buf).ok().ok_or("unreadable")?;
    if buf.len() as u64 > max {
        return Err("too large");
    }
    String::from_utf8(buf).ok().ok_or("not UTF-8")
}

/// The text of the file at `path`, read as [`read_bounded_text`] does; `None` when there is none.
/// Any other failure is logged at most once an hour per `what` and per reason, without the path.
pub fn read_source_file(path: &Path, max: u64, what: &str) -> Option<String> {
    // Looked at before it is opened: merely opening a named pipe waits for whoever writes in it, and a device may act.
    let found = std::fs::metadata(path).ok()?;
    let read = if !found.is_file() {
        Err("not a file")
    } else if found.len() > max {
        Err("too large")
    } else {
        read_bounded_text(std::fs::File::open(path).ok()?, max)
    };
    read.map_err(|why| warn_source(what, why, max)).ok()
}

/// Reads files apart, so that one on a disk that no longer answers (a share whose server is gone) holds neither the other
/// calendars nor the request. It is not read twice at once: the thread that waits for it is the only one. What is read too late
/// for a request is kept for the next one, which a file that is always slow would otherwise never have.
#[derive(Default)]
pub struct FilesApart(std::sync::Arc<Mutex<Readings>>);

#[derive(Default)]
struct Readings {
    /// Whether what each reading gives is still wanted: not once its file has left the list, even if it is back since.
    under_way: HashMap<PathBuf, bool>,
    /// What the last reading of a file gave, when no request was there to take it.
    late: HashMap<PathBuf, Option<String>>,
}

/// Never its paths.
impl std::fmt::Debug for FilesApart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FilesApart")
    }
}

impl FilesApart {
    fn held(&self) -> std::sync::MutexGuard<'_, Readings> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What `read` gives of each of `paths`. Of one that is not read within `wait`, which they share, what an earlier reading gave
    /// too late, if any.
    pub fn read(&self, paths: Vec<PathBuf>, wait: Duration, read: fn(&Path) -> Option<String>) -> HashMap<PathBuf, String> {
        let paths: BTreeSet<PathBuf> = paths.into_iter().collect();
        {
            let mut held = self.held();
            held.late.retain(|path, _| paths.contains(path));
            held.under_way.iter_mut().for_each(|(path, wanted)| *wanted &= paths.contains(path));
        }
        // All of them before any is waited for: a slow file takes nothing from the time of the others.
        let started: Vec<_> = paths.into_iter().map(|path| (self.start(&path, read), path)).collect();
        let deadline = Instant::now() + wait;
        let mut texts = HashMap::new();
        for (done, path) in started {
            let in_time = done.is_some_and(|done| done.recv_timeout(deadline.saturating_duration_since(Instant::now())).is_ok());
            let mut held = self.held();
            let text = if in_time { held.late.remove(&path) } else { held.late.get(&path).cloned() };
            drop(held);
            match text {
                Some(Some(text)) => {
                    texts.insert(path, text);
                }
                Some(None) => {}
                None => warn_late(),
            }
        }
        texts
    }

    /// Starts reading `path` in a thread of its own, which says when it is done. `None` when one still waits for it since an earlier
    /// request, or when as many wait as the lists may name files: with fewer places, the files of a share that is gone would take
    /// those of the healthy ones.
    fn start(&self, path: &Path, read: fn(&Path) -> Option<String>) -> Option<Receiver<()>> {
        {
            let mut held = self.held();
            if held.under_way.len() >= MAX_LISTED || held.under_way.contains_key(path) {
                return None;
            }
            held.under_way.insert(path.to_owned(), true);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (readings, file) = (FilesApart(std::sync::Arc::clone(&self.0)), path.to_owned());
        let spawned = std::thread::Builder::new().name("steno.calendar-file".into()).spawn(move || {
            let text = read(&file);
            let mut held = readings.held();
            if held.under_way.remove(&file) == Some(true) {
                held.late.insert(file, text);
            }
            drop(held);
            let _ = tx.send(());
        });
        if spawned.is_err() {
            self.held().under_way.remove(path);
            return None;
        }
        Some(rx)
    }
}

/// Says once an hour that a file is not waited for any longer (never which).
fn warn_late() {
    warn_source("a .ics file of calendars.txt", "its disk does not answer", 0);
}

/// Notes in the log that a calendar source is left out, at most once an hour per source kind and
/// reason (the calendar is read on every planning refresh). Never its path or address.
pub fn warn_source(what: &str, why: &str, max: u64) {
    static WARNED: std::sync::LazyLock<crate::log::RateLimiter> = std::sync::LazyLock::new(|| crate::log::RateLimiter::new(3600));
    if WARNED.allow(&format!("{what}/{why}")) {
        let why = if why == "too large" { format!("over {} KB", max / 1024) } else { why.to_string() };
        crate::log::warn(&format!("calendar: {what} left out ({why})"));
    }
}

/// One calendar read: its name and its iCalendar text.
#[derive(Debug)]
pub struct Source {
    pub name: Option<String>,
    pub text: String,
}

/// The entries of a `calendars.txt`: one per line, trimmed, without blank lines and `#` comments,
/// the first [`MAX_LIST_ENTRIES`] only.
pub fn list_entries(text: &str) -> Vec<String> {
    let entries: Vec<String> = khairan_protocol::calendar_list::entries(text).map(String::from).collect();
    if entries.len() > MAX_LIST_ENTRIES {
        warn_source("calendars.txt entries", "beyond the first 100", 0);
    }
    entries.into_iter().take(MAX_LIST_ENTRIES).collect()
}

/// The user's own addresses, to tell them from the people they meet: those of the accounts of the computer (`known`) and those
/// `given` (`KHAIRAN_EMAIL`, separated by commas), else that of the Google calendar whose secret address is one of `entries`.
/// With those of two people, nothing says which is the user: somebody may have given them the address of their own calendar.
pub fn own_addresses(mut known: Vec<String>, given: Option<&str>, entries: &[String]) -> Vec<String> {
    known.extend(given.unwrap_or_default().split(',').map(|a| a.trim().to_lowercase()).filter(|a| a.contains('@')));
    if !known.is_empty() {
        return known;
    }
    let mut owners: Vec<String> = entries.iter().filter_map(|e| khairan_protocol::calendar_list::owner(e)).collect();
    owners.dedup();
    if owners.len() > 1 { vec![] } else { owners }
}

/// A fetched address is fetched again once this old.
const URL_FRESH_FOR: Duration = Duration::from_secs(600);
/// Longest wait for addresses being fetched while answering `calendar_events` (the core gives the
/// whole request 10 s); past it the last copy of each address is used, and the fetch goes on.
pub const URL_WAIT: Duration = Duration::from_secs(4);
/// Timeout of one fetch, in the background.
pub const URL_TIMEOUT: Duration = Duration::from_secs(20);

/// Delay before fetching an address again after `failures` failures in a row: 1, 5, then 15 min.
fn url_backoff(failures: u32) -> Duration {
    Duration::from_secs(match failures {
        0 | 1 => 60,
        2 => 300,
        _ => 900,
    })
}

/// What is known of one `.ics` address.
#[derive(Default)]
struct UrlEntry {
    /// Last copy fetched, even old.
    text: Option<String>,
    /// The address answered last with something that cannot be read (too large, not UTF-8).
    unusable: bool,
    /// When `text` was fetched.
    fetched_at: Option<Instant>,
    /// Failures in a row since the last success.
    failures: u32,
    /// Not fetched again before this time (after a failure).
    retry_at: Option<Instant>,
    /// A fetch is under way.
    in_flight: bool,
    /// Which fetch that is: one started for an entry since forgotten answers nothing about this one.
    generation: u64,
}

impl UrlEntry {
    /// Pure decision (tested): fetch the address now?
    fn due(&self, now: Instant) -> bool {
        !self.in_flight
            && self.fetched_at.is_none_or(|at| now.saturating_duration_since(at) >= URL_FRESH_FOR)
            && self.retry_at.is_none_or(|r| now >= r)
    }

    fn finish(&mut self, answer: Fetch, now: Instant) {
        self.in_flight = false;
        self.unusable = answer == Fetch::Unusable;
        match answer {
            Fetch::Text(t) => {
                self.text = Some(t);
                self.fetched_at = Some(now);
                self.failures = 0;
                self.retry_at = None;
            }
            // It did answer: asked again as after a success, not as after a failure, which would download it again and again.
            Fetch::Unusable => {
                self.fetched_at = Some(now);
                self.failures = 0;
                self.retry_at = None;
            }
            Fetch::Failed => {
                self.failures = self.failures.saturating_add(1);
                self.retry_at = Some(now + url_backoff(self.failures));
            }
        }
    }
}

/// What one fetch of an address came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fetch {
    Text(String),
    /// The address answered, but not with a text that is read: too large, or not UTF-8.
    Unusable,
    /// No answer, or a refusal.
    Failed,
}

impl From<Option<String>> for Fetch {
    fn from(text: Option<String>) -> Fetch {
        text.map_or(Fetch::Failed, Fetch::Text)
    }
}

impl Fetch {
    /// What `reader`, the body of an answer, holds; a connection lost on the way is a failure like any other.
    #[cfg(any(feature = "web", test))]
    fn read(reader: impl Read, max: u64) -> Fetch {
        match read_bounded_text(reader, max) {
            Ok(text) => Fetch::Text(text),
            Err(why) => {
                warn_source("a .ics address of calendars.txt", why, max);
                if why == "unreadable" { Fetch::Failed } else { Fetch::Unusable }
            }
        }
    }
}

pub type FetchFn = dyn Fn(&str) -> Fetch + Send + Sync;
/// A fetch that does not tell why it has no text: a failure, then.
pub type TextFetchFn = dyn Fn(&str) -> Option<String> + Send + Sync;
pub type ClockFn = dyn Fn() -> Instant + Send + Sync;

struct UrlCacheInner {
    entries: Mutex<HashMap<String, UrlEntry>>,
    changed: std::sync::Condvar,
    fetch: Box<FetchFn>,
    clock: Box<ClockFn>,
    /// Fetches started so far.
    started: AtomicU64,
}

impl UrlCacheInner {
    fn fetch_one(&self, url: &str, generation: u64) {
        let text = (self.fetch)(url);
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        // Gone when the address was taken out of the list meanwhile.
        if let Some(entry) = entries.get_mut(url).filter(|e| e.generation == generation) {
            entry.finish(text, (self.clock)());
        }
        self.changed.notify_all();
    }
}

/// An address as [`UrlCache::snapshot`] found it, all at the same moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fetched {
    /// The last copy, even old; `None` when never fetched.
    pub text: Option<String>,
    /// The last fetch failed.
    pub failed: bool,
    /// The address answered last with something that cannot be read.
    pub unusable: bool,
    /// A fetch is under way.
    pub pending: bool,
}

/// The `.ics` addresses of `calendars.txt`: answered from the last copy of each, fetched again in
/// the background when stale (10 min) and not in a failure's backoff, each apart, so that a slow one holds no other (at most one
/// fetch of each, and the list is bounded). An unreachable address never holds a calendar request longer than [`URL_WAIT`]. One
/// that a later request no longer names is forgotten with its copy.
pub struct UrlCache(std::sync::Arc<UrlCacheInner>);

/// Never its addresses: they are secrets.
impl std::fmt::Debug for UrlCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UrlCache")
    }
}

impl UrlCache {
    /// With a fetch that does not tell why it has no text.
    pub fn new(fetch: Box<TextFetchFn>, clock: Box<ClockFn>) -> UrlCache {
        UrlCache::apart(Box::new(move |url| fetch(url).into()), clock)
    }

    pub fn apart(fetch: Box<FetchFn>, clock: Box<ClockFn>) -> UrlCache {
        let changed = std::sync::Condvar::new();
        UrlCache(std::sync::Arc::new(UrlCacheInner { entries: Mutex::default(), changed, fetch, clock, started: AtomicU64::new(0) }))
    }

    /// The last copy of each of `urls` (`None` when never fetched), after starting the fetches that
    /// are due and waiting at most `wait` for those under way.
    pub fn texts(&self, urls: &[String], wait: Duration) -> Vec<Option<String>> {
        self.snapshot(urls, wait).into_iter().map(|f| f.text).collect()
    }

    /// As [`UrlCache::texts`], with the state of each address at the moment its copy is taken.
    pub fn snapshot(&self, urls: &[String], wait: Duration) -> Vec<Fetched> {
        let inner = &self.0;
        let mut entries = inner.entries.lock().unwrap_or_else(|e| e.into_inner());
        let now = (inner.clock)();
        entries.retain(|url, _| urls.contains(url));
        let mut due = vec![];
        for url in urls {
            let entry = entries.entry(url.clone()).or_default();
            if entry.due(now) {
                entry.in_flight = true;
                entry.generation = inner.started.fetch_add(1, Ordering::Relaxed);
                due.push((url.clone(), entry.generation));
            }
        }
        for (url, generation) in due {
            let worker = std::sync::Arc::clone(inner);
            let asked = url.clone();
            let spawned = std::thread::Builder::new().name("steno.calendar".into()).spawn(move || worker.fetch_one(&asked, generation));
            // No thread: the address stays as it was, tried again at the next request.
            if spawned.is_err()
                && let Some(e) = entries.get_mut(&url)
            {
                e.in_flight = false;
            }
        }
        let deadline = Instant::now() + wait;
        loop {
            let pending = urls.iter().any(|u| entries.get(u).is_some_and(|e| e.in_flight));
            let left = deadline.saturating_duration_since(Instant::now());
            if !pending || left.is_zero() {
                break;
            }
            entries = inner.changed.wait_timeout(entries, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        let found = |e: &UrlEntry| Fetched { text: e.text.clone(), failed: e.failures > 0, unusable: e.unusable, pending: e.in_flight };
        urls.iter().map(|u| entries.get(u).map(found).unwrap_or_default()).collect()
    }
}

/// One fetch of an address with `agent` (run in the background by [`UrlCache`]).
#[cfg(feature = "web")]
pub fn fetch_url(agent: &ureq::Agent, url: &str) -> Fetch {
    let response = agent.get(url).call().map_err(|e| {
        if e.kind() == ureq::ErrorKind::InsecureRequestHttpsOnly {
            crate::log::warn("calendar: a .ics address of calendars.txt redirects to http://, refused");
        }
    });
    let body = response.map_or(Fetch::Failed, |r| Fetch::read(r.into_reader(), MAX_SOURCE_BYTES));
    if body == Fetch::Failed {
        crate::log::warn("calendrier : adresse .ics injoignable");
    }
    body
}

/// The fetch of the sidecar on Windows: HTTPS only on every hop, through the proxy that Windows is set to use for that computer
/// (asked with its name only, never the rest of the address), trusting a company's authority as the downloads do.
#[cfg(feature = "web")]
pub fn fetch_through_system_proxy(url: &str) -> Fetch {
    let place = khairan_protocol::calendar_list::host(url).and_then(|host| khairan_protocol::proxy::for_url(&format!("https://{host}/")));
    let agent = crate::web::https_agent(place.and_then(|p| crate::web::proxy_at(&p)));
    match agent {
        Ok(agent) => fetch_url(&agent.timeout(URL_TIMEOUT).build(), url),
        Err(e) => {
            crate::log::warn(&format!("calendar: no HTTPS client: {e}"));
            Fetch::Failed
        }
    }
}

/// Every calendar of `entries` (named by their ids) as it could be read, and what became of each: a state and a name, never an
/// address nor a path. Addresses are waited for at most `wait`; `open` reads a file (refused when it is not of this computer).
pub fn read(
    entries: Vec<(String, Result<Entry, Refusal>)>,
    urls: &UrlCache,
    wait: Duration,
    open: impl Fn(&str) -> Result<Option<String>, Refusal>,
) -> (Vec<Source>, Vec<CalendarSourceStatus>) {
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
            Ok(Entry::File(written)) => match open(&written) {
                Ok(Some(text)) if is_calendar(&text) => (Some(text), "ok"),
                Ok(_) => (None, "unreadable"),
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
pub fn events(sources: &[Source], from: &jiff::ZonedDateTime, to: &jiff::ZonedDateTime, me: &[String]) -> Vec<CalendarEvent> {
    let mut occurrences = vec![];
    for s in sources {
        let components = ical::vevents(&s.text);
        occurrences.extend(ical::expand(&components, from, to).into_iter().map(|o| (s.name.clone(), o)));
    }
    to_events(occurrences, me)
}

/// The calendars of a Linux computer that Khairan reads besides GNOME's: the user's own list, then that of Settings.
pub mod linux {
    use khairan_protocol::calendar_list::{self, ADDED_FILE, LIST_FILE, Listed};

    use super::*;

    /// Longest wait for the files of one request, past that of the addresses: the core gives 10 s in all.
    const FILES_WAIT: Duration = Duration::from_secs(3);

    /// What both lists of the data folder `folder` hold.
    pub fn listed(folder: &Path) -> Vec<Listed> {
        let list = |name| read_source_file(&folder.join(name), MAX_LIST_BYTES, name).unwrap_or_default();
        let (by_hand, added) = (list(LIST_FILE), list(ADDED_FILE));
        if [&by_hand, &added].into_iter().any(|l| calendar_list::entries(l).count() > MAX_LIST_ENTRIES) {
            warn_source("calendars.txt entries", "beyond the first 100", 0);
        }
        calendar_list::of_linux(&by_hand, &added)
    }

    /// Warns about refused `http://` entries at most once an hour per host (the calendar is read on every planning refresh), and
    /// as often for all those whose host is not sure, without it: it may be a piece of a password.
    pub fn warn_insecure(listed: &[Listed]) {
        static WARNED: std::sync::LazyLock<crate::log::RateLimiter> = std::sync::LazyLock::new(|| crate::log::RateLimiter::new(3600));
        for insecure in listed.iter().filter(|l| l.entry == Err(Refusal::Insecure)) {
            let host = insecure.label.as_deref();
            if WARNED.allow(host.unwrap_or_default()) {
                let which = host.map_or("an http:// address".into(), |h| format!("the http:// address for host {h}"));
                crate::log::warn(&format!(
                    "calendar: ignoring {which} in calendars.txt: secret calendar addresses are only fetched over https:// (replace http:// with https://)"
                ));
            }
        }
    }

    /// The addresses of `listed`, for [`own_addresses`].
    pub fn addresses(listed: &[Listed]) -> Vec<String> {
        listed.iter().filter_map(|l| if let Ok(Entry::Address(a)) = &l.entry { Some(a.clone()) } else { None }).collect()
    }

    /// The path of a file entry: `~/` is the user's folder.
    fn whole_path(written: &str, home: &Path) -> PathBuf {
        written.strip_prefix("~/").map_or_else(|| PathBuf::from(written), |rest| home.join(rest))
    }

    /// Every calendar of `listed` as it could be read, and what became of each.
    pub fn read(
        listed: Vec<Listed>,
        home: &Path,
        urls: &UrlCache,
        files: &FilesApart,
        wait: Duration,
    ) -> (Vec<Source>, Vec<CalendarSourceStatus>) {
        let entries: Vec<_> = listed.into_iter().map(|l| (l.id, l.entry)).collect();
        let paths = entries.iter().filter_map(|(_, e)| if let Ok(Entry::File(f)) = e { Some(whole_path(f, home)) } else { None });
        let text = |path: &Path| read_source_file(path, MAX_SOURCE_BYTES, "a .ics file of calendars.txt");
        let texts = files.read(paths.collect(), FILES_WAIT, text);
        super::read(entries, urls, wait, |written| Ok(texts.get(&whole_path(written, home)).cloned()))
    }
}

pub fn calname(text: &str) -> Option<String> {
    ical::unfold(text)
        .iter()
        .find_map(|l| l.strip_prefix("X-WR-CALNAME:").map(|v| ical::unescape(v).trim().to_string()))
        .filter(|v| !v.is_empty())
}

/// Mise en forme pure (testée) : occurrences triées, hors journées entières, sans doublon, 200 au plus.
pub fn to_events(mut occ: Vec<(Option<String>, ical::Occurrence)>, me: &[String]) -> Vec<CalendarEvent> {
    occ.retain(|(_, o)| !o.all_day);
    occ.sort_by_key(|(_, o)| o.start.timestamp());
    // Même réunion vue par deux sources (compte en ligne et .ics) : une seule fois.
    let mut seen: Vec<(String, jiff::Timestamp)> = vec![];
    let mut out = vec![];
    for (cal, o) in occ {
        let key = (if o.uid.is_empty() { o.summary.clone() } else { o.uid.clone() }, o.start.timestamp());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let id = if o.uid.is_empty() {
            format!("{}-{}", o.summary, o.start.timestamp().as_second())
        } else {
            format!("{}-{}", o.uid, o.start.timestamp().as_second())
        };
        out.push(CalendarEvent {
            id,
            title: o.summary.clone(),
            start: iso8601(&o.start),
            end: iso8601(&o.end),
            all_day: false,
            location: o.location.clone(),
            url: o.url.clone(),
            notes: o.description.clone(),
            calendar: cal,
            series: (o.recurring && !o.uid.is_empty()).then(|| o.uid.clone()),
            attendees: o
                .attendees
                .iter()
                .map(|a| CalendarAttendee {
                    name: a.name.clone(),
                    email: a.email.clone(),
                    status: a.status.clone(),
                    organizer: a.organizer,
                    me: a.email.as_ref().map(|e| me.contains(&e.to_lowercase())).unwrap_or(false),
                })
                .collect(),
        });
        if out.len() >= 200 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ics(name: &str, uid: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nX-WR-CALNAME:{name}\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:Point {uid}\r\nDTSTART:20261201T090000Z\r\n\
             DTEND:20261201T093000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    }

    /// The meetings of the two lists of a Linux computer, on 1 December 2026, and the state of each calendar.
    fn on_linux(folder: &Path, urls: &UrlCache, files: &FilesApart) -> (Vec<String>, Vec<CalendarSourceStatus>) {
        let at = |s: &str| s.parse::<jiff::Timestamp>().unwrap().to_zoned_datetime(jiff::tz::TimeZone::UTC);
        let (sources, statuses) = linux::read(linux::listed(folder), &folder.join("home"), urls, files, Duration::from_secs(5));
        let found = events(&sources, &at("2026-12-01T00:00:00Z"), &at("2026-12-02T00:00:00Z"), &[]);
        (found.into_iter().map(|e| e.title).collect(), statuses)
    }

    #[test]
    fn linux_reads_the_list_of_a_hand_and_that_of_settings_and_says_the_state_of_each_calendar() {
        const SECRET: &str = "private-7f3a9c1e5b";
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("home/agendas")).unwrap();
        std::fs::write(d.path().join("home/agendas/work.ics"), ics("Travail", "file")).unwrap();
        std::fs::write(d.path().join("home/added.ics"), ics("Chorale", "added")).unwrap();
        let by_hand = format!(
            "# mes agendas\n~/agendas/work.ics\nhttps://camille:{SECRET}@calendar.example.org/team.ics\nhttp://calendar.example.org/{SECRET}\n"
        );
        std::fs::write(d.path().join("calendars.txt"), &by_hand).unwrap();
        let fetched = std::sync::Arc::new(Mutex::new(vec![]));
        let seen = std::sync::Arc::clone(&fetched);
        let fetch = move |url: &str| {
            seen.lock().unwrap().push(url.to_owned());
            match url.rsplit('/').next() {
                Some("team.ics") => Fetch::Text(ics("Équipe", "web")),
                Some("login") => Fetch::Text("<html>Sign in</html>".into()),
                _ => Fetch::Failed,
            }
        };
        let urls = UrlCache::apart(Box::new(fetch), Box::new(Instant::now));
        let files = FilesApart::default();
        // By hand alone, as before Settings had calendars.
        let (titles, statuses) = on_linux(d.path(), &urls, &files);
        let states = |s: &[CalendarSourceStatus]| s.iter().map(|s| s.state.clone()).collect::<Vec<_>>();
        assert_eq!(
            (titles, states(&statuses)),
            (vec!["Point file".into(), "Point web".into()], vec!["ok".into(), "ok".into(), "refused".into()])
        );

        let down = format!("https://down.example.org/{SECRET}/basic.ics");
        let added = format!("~/added.ics\nhttps://calendar.example.org/login\n{down}\n~/gone.ics\n");
        std::fs::write(d.path().join("calendars-added.txt"), added).unwrap();
        let (titles, statuses) = on_linux(d.path(), &urls, &files);
        assert_eq!(titles.len(), 3, "{titles:?}");
        assert_eq!(states(&statuses), ["ok", "ok", "refused", "ok", "unreadable", "unreachable", "unreadable"]);
        assert_eq!((statuses[3].name.as_deref(), &statuses[5].id), (Some("Chorale"), &khairan_protocol::calendar_list::entry_id(&down)));
        assert!(!format!("{statuses:?}").contains(SECRET));
        assert!(fetched.lock().unwrap().iter().all(|url| url.starts_with("https://")), "never in clear");
        assert_eq!(std::fs::read_to_string(d.path().join("calendars.txt")).unwrap(), by_hand);
    }

    /// The lines of `no_piece_of_a_user_name_or_a_password_is_ever_shown` (khairan-protocol), one of each kind, in the log.
    #[test]
    fn the_log_holds_no_piece_of_the_user_name_or_the_password_of_a_refused_address() {
        let d = tempfile::tempdir().unwrap();
        let list = [
            r"http://zoe-log:1357\pa55@calendar.example.org/a.ics",
            "HTTP://zoe-log:pa55@1357@calendar.example.org/a.ics",
            "http://zoe-log#pa55@calendar.example.org/a.ics",
            "http://zoe-log:1357?pa55@calendar.example.org/a.ics",
            "http://zoe-log:1357/pa55@calendar.example.org/a.ics",
            "http://zoe-log:1357%2Fpa55%40calendar.example.org/a.ics",
            "http://zoe-log:1357 pa55@calendar.example.org/a.ics",
            "http://zoe-log:1357\tpa55@calendar.example.org/a.ics",
            "http://[zoe-log:1357]/pa55@calendar.example.org/a.ics",
            "http://zoe.log:1357/pa55@calendar.example.org/a.ics",
            "http://zoe.log:1357#pa55@calendar.example.org/a.ics",
            r"http://zoe.log:1357\pa55@calendar.example.org/a.ics",
            "http://zoe-log:pa55@named.example.org/a.ics",
        ];
        std::fs::write(d.path().join("calendars.txt"), list.join("\n")).unwrap();
        let listed = linux::listed(d.path());
        assert_eq!(listed.len(), list.len());
        linux::warn_insecure(&listed);
        let (_, statuses) = on_linux(d.path(), &UrlCache::new(Box::new(|_| None), Box::new(Instant::now)), &FilesApart::default());
        assert!(statuses.iter().all(|s| s.state == "refused"), "{statuses:?}");
        let said = crate::log::SAID.lock().unwrap_or_else(|e| e.into_inner()).join("\n");
        assert!(said.contains("http:// address for host named.example.org"), "{said}");
        assert!(said.contains("ignoring an http:// address in calendars.txt"), "one whose host is not sure is said too: {said}");
        for piece in ["zoe-log", "zoe.log", "1357", "pa55"] {
            assert!(!said.contains(piece) && !format!("{listed:?}{statuses:?}").contains(piece), "{piece}: {said}");
        }
    }

    /// Only a file is opened: a pipe that nobody writes in would hold whoever opens it for good.
    #[cfg(unix)]
    #[test]
    fn a_pipe_a_device_a_folder_or_a_huge_file_is_unreadable_and_holds_nothing() {
        let d = tempfile::tempdir().unwrap();
        let at = |name: &str| d.path().join(name);
        assert!(std::process::Command::new("mkfifo").arg(at("pipe.ics")).status().unwrap().success());
        std::os::unix::fs::symlink("/dev/zero", at("link.ics")).unwrap();
        std::os::unix::fs::symlink(at("loop.ics"), at("loop.ics")).unwrap();
        std::fs::create_dir(at("folder.ics")).unwrap();
        // Takes no room on the disk, and is not read.
        std::fs::File::create(at("huge.ics")).unwrap().set_len(1 << 40).unwrap();
        std::fs::write(at("work.ics"), ics("Travail", "file")).unwrap();
        let names = ["pipe.ics", "link.ics", "loop.ics", "folder.ics", "huge.ics", "work.ics"];
        let list: String = names.iter().map(|n| format!("{}\n", at(n).display())).collect();
        std::fs::write(at("calendars-added.txt"), format!("/dev/zero\n/dev/tty\n{list}")).unwrap();
        let urls = UrlCache::new(Box::new(|_| None), Box::new(Instant::now));
        let started = Instant::now();
        let (titles, statuses) = on_linux(d.path(), &urls, &FilesApart::default());
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
        assert_eq!(titles, ["Point file"]);
        assert_eq!(statuses.iter().filter(|s| s.state == "unreadable").count(), 7, "{statuses:?}");
        // Nor does a pipe in the place of a list.
        std::fs::remove_file(at("calendars-added.txt")).unwrap();
        std::fs::rename(at("pipe.ics"), at("calendars.txt")).unwrap();
        assert!(linux::listed(d.path()).is_empty());
    }

    /// Longest time the tests wait for what must happen: reached only when it does not.
    const MUST_HAPPEN: Duration = Duration::from_secs(30);

    /// A disk that answers only when the test says so, and tells how many readings have begun.
    struct Disk {
        now: Mutex<DiskNow>,
        changed: std::sync::Condvar,
    }

    struct DiskNow {
        begun: usize,
        answers: bool,
        text: Option<&'static str>,
    }

    impl Disk {
        const fn silent(text: Option<&'static str>) -> Disk {
            Disk { now: Mutex::new(DiskNow { begun: 0, answers: false, text }), changed: std::sync::Condvar::new() }
        }

        fn change(&self, change: impl FnOnce(&mut DiskNow)) {
            change(&mut self.now.lock().unwrap());
            self.changed.notify_all();
        }

        /// What the disk held when the reading began, once it answers.
        fn read(&self) -> Option<String> {
            let mut now = self.now.lock().unwrap();
            now.begun += 1;
            self.changed.notify_all();
            let text = now.text.map(String::from);
            let _now = self.changed.wait_timeout_while(now, MUST_HAPPEN, |now| !now.answers).unwrap();
            text
        }

        /// Once `count` readings in all have begun.
        fn has_begun(&self, count: usize) {
            let (now, _) = self.changed.wait_timeout_while(self.now.lock().unwrap(), MUST_HAPPEN, |now| now.begun < count).unwrap();
            assert_eq!(now.begun, count, "readings begun");
        }

        /// Lets the readings under way of `files` end, then is silent again.
        fn ends(&self, files: &FilesApart) {
            self.change(|now| now.answers = true);
            let started = Instant::now();
            while !files.held().under_way.is_empty() {
                assert!(started.elapsed() < MUST_HAPPEN, "a reading goes on");
                std::thread::sleep(Duration::from_millis(2));
            }
            self.change(|now| now.answers = false);
        }
    }

    /// The slow file is waited for first, until the time that it shares with the healthy one is spent.
    #[test]
    fn a_file_on_a_disk_that_no_longer_answers_holds_neither_the_request_nor_the_others_and_is_read_by_one_thread() {
        static STUCK: Disk = Disk::silent(Some("read"));
        fn slow(path: &Path) -> Option<String> {
            if path.ends_with("a-stuck.ics") {
                return STUCK.read();
            }
            // A healthy disk takes a moment too.
            std::thread::sleep(Duration::from_millis(20));
            Some("read".into())
        }
        let files = FilesApart::default();
        let started = Instant::now();
        for request in ["first", "second"] {
            // The healthy one is written twice: one reading gives both.
            let list = ["/srv/a-stuck.ics", "/srv/team.ics", "/srv/team.ics"].map(PathBuf::from).to_vec();
            let texts = files.read(list, Duration::from_secs(1), slow);
            assert_eq!(texts, HashMap::from([(PathBuf::from("/srv/team.ics"), "read".to_owned())]), "{request} request");
        }
        assert!(started.elapsed() < MUST_HAPPEN / 2, "{:?}", started.elapsed());
        STUCK.has_begun(1);
        STUCK.ends(&files);
    }

    #[test]
    fn a_file_that_is_always_slow_is_read_from_the_second_request_on() {
        static DISK: Disk = Disk::silent(Some("first"));
        let files = FilesApart::default();
        let path = PathBuf::from("/srv/slow.ics");
        let ask = |paths: &[&PathBuf], wait: Duration| {
            files.read(paths.iter().map(|p| (*p).clone()).collect(), wait, |_| DISK.read()).remove(&path)
        };
        let begun = std::cell::Cell::new(0);
        // A request that the disk does not answer in time, then the end of the reading that it began.
        let late = || {
            let text = ask(&[&path], Duration::from_millis(20));
            begun.set(begun.get() + 1);
            DISK.has_begun(begun.get());
            DISK.ends(&files);
            text
        };
        assert_eq!(late(), None);
        DISK.change(|now| now.text = Some("second"));
        assert_eq!(late().as_deref(), Some("first"), "what the late reading gave");
        assert_eq!(late().as_deref(), Some("second"), "each request reads it again");
        // The disk no longer answers at all: the last copy stays, however often it is asked for.
        for _ in 0..3 {
            assert_eq!(ask(&[&path], Duration::from_millis(20)).as_deref(), Some("second"));
        }
        begun.set(begun.get() + 1);
        DISK.has_begun(begun.get());
        DISK.ends(&files);
        // It can no longer be read: its copy goes once that is known.
        DISK.change(|now| now.text = None);
        assert_eq!(late().as_deref(), Some("second"));
        assert_eq!(late(), None);
        // Read in time, or taken out of the list: nothing of it is kept.
        DISK.change(|now| (now.text, now.answers) = (Some("third"), true));
        assert_eq!(ask(&[&path], MUST_HAPPEN).as_deref(), Some("third"));
        begun.set(begun.get() + 1);
        DISK.change(|now| now.answers = false);
        assert_eq!(late(), None);
        assert!(files.held().late.contains_key(&path));
        assert_eq!(ask(&[], Duration::ZERO), None);
        assert!(files.held().late.is_empty());
    }

    #[test]
    fn a_file_taken_out_of_the_list_while_it_is_read_leaves_nothing_for_when_it_is_back() {
        static DISK: Disk = Disk::silent(Some("before"));
        let files = FilesApart::default();
        let path = PathBuf::from("/srv/slow.ics");
        let ask = |paths: &[&PathBuf]| {
            files.read(paths.iter().map(|p| (*p).clone()).collect(), Duration::from_millis(20), |_| DISK.read()).remove(&path)
        };
        assert_eq!(ask(&[&path]), None);
        DISK.has_begun(1);
        DISK.change(|now| now.text = Some("after"));
        assert_eq!(ask(&[]), None);
        assert_eq!(files.held().under_way.len(), 1, "its thread still has its place");
        // Back while that reading goes on: no second one, and the first counts for nothing.
        assert_eq!(ask(&[&path]), None);
        DISK.ends(&files);
        DISK.has_begun(1);
        assert_eq!(ask(&[&path]), None, "what was read before it left");
        DISK.has_begun(2);
        DISK.ends(&files);
        assert_eq!(ask(&[&path]).as_deref(), Some("after"));
        // The same when it is back once that reading has ended.
        DISK.has_begun(3);
        ask(&[]);
        DISK.ends(&files);
        assert!(files.held().late.is_empty());
    }

    #[test]
    fn no_more_files_are_read_at_once_than_the_lists_may_name() {
        static STUCK: Disk = Disk::silent(None);
        let files = FilesApart::default();
        let list = (0..MAX_LISTED + 20).map(|i| PathBuf::from(format!("/srv/{i}.ics"))).collect();
        assert!(files.read(list, Duration::from_millis(50), |_| STUCK.read()).is_empty());
        assert_eq!(files.held().under_way.len(), MAX_LISTED);
        STUCK.has_begun(MAX_LISTED);
        STUCK.ends(&files);
    }

    #[test]
    fn a_calendar_is_named_as_it_names_itself() {
        assert_eq!(calname("BEGIN:VCALENDAR\r\nX-WR-CALNAME:Équipe\r\n"), Some("Équipe".into()));
    }

    #[test]
    fn the_user_has_the_addresses_known_and_given_else_that_of_the_only_google_calendar() {
        let google = |name: &str| format!("https://calendar.google.com/calendar/ical/{name}%40example.org/private-1a2b/basic.ics");
        let (team, camille, andrea) = ("/agendas/team.ics".to_string(), google("camille"), google("andrea"));
        for given in [None, Some(" , other")] {
            assert_eq!(own_addresses(vec![], given, &[team.clone(), camille.clone(), camille.clone()]), ["camille@example.org"]);
            assert!(own_addresses(vec![], given, std::slice::from_ref(&team)).is_empty());
            // Somebody may have given the user the secret address of their own calendar: nothing says whose is whose.
            assert!(own_addresses(vec![], given, &[camille.clone(), andrea.clone()]).is_empty());
        }
        // The accounts of the computer and the user have the last word.
        let camille = std::slice::from_ref(&camille);
        let known = || vec!["work@example.org".to_string()];
        assert_eq!(own_addresses(vec![], Some(" Me@example.org,, other"), camille), ["me@example.org"]);
        assert_eq!(own_addresses(known(), None, camille), ["work@example.org"]);
        assert_eq!(own_addresses(known(), Some("me@example.org"), camille), ["work@example.org", "me@example.org"]);
    }

    #[test]
    fn calendar_sources_are_read_with_a_bound() {
        assert_eq!(read_bounded_text(&b"BEGIN:VCALENDAR"[..], 15), Ok("BEGIN:VCALENDAR".into()));
        assert_eq!(read_bounded_text(&b"BEGIN:VCALENDAR"[..], 14), Err("too large"));
        assert_eq!(read_bounded_text(&b"BEGIN:\xff"[..], 100), Err("not UTF-8"));
        // Only the bound and one byte are read, whatever the source holds.
        let mut endless = std::io::repeat(b'x');
        assert_eq!(read_bounded_text(&mut endless, 1024), Err("too large"));

        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("team.ics");
        assert_eq!(read_source_file(&path, 10, "test"), None, "no file");
        std::fs::write(&path, "0123456789").unwrap();
        assert_eq!(read_source_file(&path, 10, "test").as_deref(), Some("0123456789"));
        assert_eq!(read_source_file(&path, 9, "test"), None);
    }

    /// A [`UrlCache`] whose fetch answers from `answers` (one per call, `None` = failure, then
    /// failures), sleeping `delay` first, on a clock the test moves; plus the number of fetches.
    fn url_cache(
        answers: Vec<Option<&str>>,
        delay: Duration,
    ) -> (UrlCache, std::sync::Arc<std::sync::atomic::AtomicUsize>, std::sync::Arc<Mutex<Instant>>) {
        use std::sync::atomic::AtomicUsize;
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let now = std::sync::Arc::new(Mutex::new(Instant::now()));
        let answers: Vec<Option<String>> = answers.into_iter().map(|a| a.map(String::from)).collect();
        let counter = std::sync::Arc::clone(&calls);
        let fetch = move |_: &str| {
            std::thread::sleep(delay);
            answers.get(counter.fetch_add(1, Ordering::SeqCst)).cloned().flatten()
        };
        let clock = std::sync::Arc::clone(&now);
        let cache = UrlCache::new(Box::new(fetch), Box::new(move || *clock.lock().unwrap()));
        (cache, calls, now)
    }

    #[test]
    fn an_answer_that_cannot_be_read_is_told_from_no_answer_and_is_not_downloaded_again_at_the_pace_of_failures() {
        struct Cut;
        impl Read for Cut {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::ConnectionReset.into())
            }
        }
        assert_eq!(Fetch::read(&b"BEGIN:VCALENDAR"[..], 14), Fetch::Unusable);
        assert_eq!(Fetch::read(&b"BEGIN:\xff"[..], 100), Fetch::Unusable);
        assert_eq!(Fetch::read(Cut, 100), Fetch::Failed);

        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = std::sync::Arc::clone(&calls);
        let now = std::sync::Arc::new(Mutex::new(Instant::now()));
        let clock = std::sync::Arc::clone(&now);
        let fetch = move |_: &str| {
            counter.fetch_add(1, Ordering::SeqCst);
            Fetch::Unusable
        };
        let cache = UrlCache::apart(Box::new(fetch), Box::new(move || *clock.lock().unwrap()));
        let urls = vec!["https://calendar.example.org/huge.ics".to_string()];
        let ask = || cache.snapshot(&urls, Duration::from_secs(5)).remove(0);
        assert_eq!(ask(), Fetched { text: None, failed: false, unusable: true, pending: false });
        *now.lock().unwrap() += Duration::from_secs(599);
        ask();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        *now.lock().unwrap() += Duration::from_secs(1);
        ask();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn an_address_taken_out_of_the_list_is_forgotten_with_its_copy() {
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = std::sync::Arc::clone(&calls);
        let fetch = move |_: &str| {
            counter.fetch_add(1, Ordering::SeqCst);
            Fetch::Text("v".into())
        };
        let cache = UrlCache::apart(Box::new(fetch), Box::new(Instant::now));
        let urls = vec!["https://calendar.example.org/team.ics".to_string()];
        let wait = Duration::from_secs(5);
        cache.texts(&urls, wait);
        cache.texts(&[], wait);
        assert!(cache.0.entries.lock().unwrap().is_empty());
        cache.texts(&urls, wait);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_fetch_started_before_an_address_was_taken_out_changes_nothing_once_it_is_back() {
        use std::sync::atomic::AtomicUsize;
        let (started, began) = std::sync::mpsc::channel::<()>();
        let (release, held) = std::sync::mpsc::channel::<()>();
        let held = Mutex::new(held);
        let calls = AtomicUsize::new(0);
        let fetch = move |_: &str| {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                started.send(()).unwrap();
                let _ = held.lock().unwrap().recv();
                return Fetch::Failed;
            }
            Fetch::Text("v".into())
        };
        let cache = UrlCache::apart(Box::new(fetch), Box::new(Instant::now));
        let urls = vec!["https://calendar.example.org/team.ics".to_string()];
        let wait = Duration::from_secs(5);
        cache.texts(&urls, Duration::ZERO);
        began.recv().unwrap();
        cache.texts(&[], Duration::ZERO);
        cache.texts(&urls, wait);
        release.send(()).unwrap();
        // Each fetching thread holds the cache until it has said what it found.
        let deadline = Instant::now() + wait;
        while std::sync::Arc::strong_count(&cache.0) > 1 && Instant::now() < deadline {
            std::thread::yield_now();
        }
        let found = cache.snapshot(&urls, Duration::ZERO).remove(0);
        assert_eq!(found, Fetched { text: Some("v".into()), failed: false, unusable: false, pending: false });
    }

    #[test]
    fn a_failed_address_is_retried_after_a_backoff_and_its_last_copy_kept() {
        let urls = vec!["https://agenda.exemple.fr/equipe.ics".to_string()];
        let wait = Duration::from_secs(5);
        let (cache, calls, now) = url_cache(vec![None, Some("v1"), None, Some("v2")], Duration::ZERO);
        let advance = |d: Duration| *now.lock().unwrap() += d;

        // First fetch fails: nothing to show, not tried again before 1 min.
        assert_eq!(cache.texts(&urls, wait), vec![None]);
        advance(Duration::from_secs(30));
        assert_eq!(cache.texts(&urls, wait), vec![None]);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        // After the backoff it answers, and that copy is used for 10 min without fetching.
        advance(Duration::from_secs(31));
        assert_eq!(cache.texts(&urls, wait), vec![Some("v1".into())]);
        advance(Duration::from_secs(599));
        assert_eq!(cache.texts(&urls, wait), vec![Some("v1".into())]);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        // Stale: fetched again; a failure keeps the last copy, the next try comes 1 min later.
        advance(Duration::from_secs(1));
        assert_eq!(cache.texts(&urls, wait), vec![Some("v1".into())]);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        advance(Duration::from_secs(60));
        assert_eq!(cache.texts(&urls, wait), vec![Some("v2".into())]);
        assert_eq!(calls.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn failures_in_a_row_back_off_longer() {
        assert_eq!(url_backoff(1), Duration::from_secs(60));
        assert_eq!(url_backoff(2), Duration::from_secs(300));
        assert_eq!(url_backoff(3), Duration::from_secs(900));
        assert_eq!(url_backoff(40), Duration::from_secs(900));
    }

    #[test]
    fn an_unreachable_address_does_not_hold_the_calendar_request() {
        let urls = vec!["https://10.255.255.1/equipe.ics".to_string()];
        let (cache, calls, _now) = url_cache(vec![Some("v1")], Duration::from_secs(1));
        let started = Instant::now();
        assert_eq!(cache.texts(&urls, Duration::from_millis(100)), vec![None]);
        assert!(started.elapsed() < Duration::from_millis(800), "the request waited for the slow fetch");
        // A request during the fetch does not start a second one; once done, its copy is used.
        assert_eq!(cache.texts(&urls, Duration::ZERO), vec![None]);
        assert_eq!(cache.texts(&urls, Duration::from_secs(10)), vec![Some("v1".into())]);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn calendar_list_keeps_its_first_entries() {
        assert_eq!(
            list_entries("# mes agendas\n\n  ~/agendas/team.ics  \r\nhttps://calendar.example.org/a.ics\n"),
            ["~/agendas/team.ics", "https://calendar.example.org/a.ics"]
        );
        let many: String = (0..MAX_LIST_ENTRIES + 5).map(|i| format!("/srv/agendas/{i}.ics\n")).collect();
        let kept = list_entries(&many);
        assert_eq!(kept.len(), MAX_LIST_ENTRIES);
        assert_eq!(kept[0], "/srv/agendas/0.ics");
    }

    #[test]
    fn mise_en_forme() {
        let t = |s: &str| s.parse::<jiff::Timestamp>().unwrap().to_zoned_datetime(jiff::tz::TimeZone::system());
        let occ = |uid: &str, start: &str, all_day: bool| ical::Occurrence {
            uid: uid.into(),
            summary: uid.into(),
            start: t(start),
            end: t(start).checked_add(jiff::SignedDuration::from_mins(30)).unwrap(),
            all_day,
            location: None,
            url: None,
            description: None,
            attendees: vec![ical::Attendee {
                name: Some("Moi".into()),
                email: Some("MOI@exemple.fr".into()),
                status: "accepted".into(),
                organizer: false,
            }],
            recurring: uid == "b",
        };
        let v = vec![
            (Some("B".into()), occ("b", "2026-11-27T11:00:00+01:00", false)),
            (Some("A".into()), occ("a", "2026-11-27T09:00:00+01:00", false)),
            (None, occ("a", "2026-11-27T09:00:00+01:00", false)),
            (None, occ("conge", "2026-11-27T00:00:00+01:00", true)),
        ];
        let e = to_events(v, &["moi@exemple.fr".into()]);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].title, "a");
        assert_eq!(e[0].calendar.as_deref(), Some("A"));
        assert!(e[0].attendees[0].me);
        // The series of a recurring event is its UID; a one-off event has none.
        assert_eq!((e[0].series.as_deref(), e[1].series.as_deref()), (None, Some("b")));
    }

    /// The errors of `ureq` print the whole address: none of them reaches the log.
    #[cfg(feature = "web")]
    #[test]
    fn the_log_never_holds_an_address() {
        use std::io::{Read as _, Write as _};
        const SECRET: &str = "private-5e1c9b7d";
        // Answers one request with `answer`.
        let server = |answer: &'static [u8]| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]);
                let _ = stream.write_all(answer);
            });
            format!("http://127.0.0.1:{port}/{SECRET}/basic.ics")
        };
        let closed = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://127.0.0.1:{}/{SECRET}/basic.ics", listener.local_addr().unwrap().port())
        };
        let open = ureq::AgentBuilder::new().try_proxy_from_env(false).timeout(Duration::from_secs(5)).build();
        let strict = ureq::AgentBuilder::new().try_proxy_from_env(false).https_only(true).build();
        // A network error, a redirect or a first request in clear, an answer that is not text, a refusal of the server.
        assert!(open.get(&closed).call().unwrap_err().to_string().contains(SECRET), "the client does print it");
        assert_eq!(fetch_url(&open, &closed), Fetch::Failed);
        assert_eq!(fetch_url(&strict, &closed), Fetch::Failed);
        assert_eq!(fetch_url(&open, &server(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n\xff\xfe")), Fetch::Unusable);
        assert_eq!(fetch_url(&open, &server(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")), Fetch::Failed);
        let said = crate::log::SAID.lock().unwrap_or_else(|e| e.into_inner()).join("\n");
        assert!(said.contains("redirects to http://") && said.contains("injoignable"), "{said}");
        assert!(!said.contains(SECRET) && !said.contains("127.0.0.1"), "{said}");
    }
}
