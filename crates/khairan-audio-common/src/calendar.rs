//! What the Linux and Windows sidecars do with calendars: the `.ics` files and `https://` addresses of `calendars.txt`, and the
//! occurrences they give. Read only; nothing is written to a calendar. Where the list is, what is accepted in it and the other
//! calendar sources are each sidecar's.
//!
//! Addresses are fetched in a background thread ([`UrlCache`]): a calendar request waits at most a few seconds for them, then
//! uses the last copy of each, so an unreachable address never makes the request time out. After a failure an address is tried
//! again 1, 5, then 15 minutes later.

use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use khairan_protocol::{CalendarAttendee, CalendarEvent, iso8601};

use crate::ical;

pub use khairan_protocol::calendar_list::{MAX_LIST_BYTES, MAX_LIST_ENTRIES};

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
    let file = std::fs::File::open(path).ok()?;
    read_bounded_text(file, max).map_err(|why| warn_source(what, why, max)).ok()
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
    entries: Mutex<std::collections::HashMap<String, UrlEntry>>,
    changed: std::sync::Condvar,
    fetch: Box<FetchFn>,
    clock: Box<ClockFn>,
    /// Each address in a thread of its own.
    apart: bool,
    /// Fetches started so far.
    started: AtomicU64,
}

impl UrlCacheInner {
    fn fetch_in_turn(&self, urls: Vec<(String, u64)>) {
        for (url, generation) in urls {
            let text = (self.fetch)(&url);
            let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            // Gone when the address was taken out of the list meanwhile.
            if let Some(entry) = entries.get_mut(&url).filter(|e| e.generation == generation) {
                entry.finish(text, (self.clock)());
            }
            self.changed.notify_all();
        }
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
/// the background (one address after the other, or each apart: [`UrlCache::apart`]) when stale (10 min) and not in a failure's
/// backoff. An unreachable address never holds a calendar request longer than [`URL_WAIT`].
pub struct UrlCache(std::sync::Arc<UrlCacheInner>);

/// Never its addresses: they are secrets.
impl std::fmt::Debug for UrlCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UrlCache")
    }
}

impl UrlCache {
    pub fn new(fetch: Box<TextFetchFn>, clock: Box<ClockFn>) -> UrlCache {
        UrlCache::with(Box::new(move |url| fetch(url).into()), clock, false)
    }

    /// Each address is fetched apart, so that a slow one holds no other (at most one fetch of each, and the list is bounded).
    /// An address that a later request no longer names is forgotten with its copy.
    pub fn apart(fetch: Box<FetchFn>, clock: Box<ClockFn>) -> UrlCache {
        UrlCache::with(fetch, clock, true)
    }

    fn with(fetch: Box<FetchFn>, clock: Box<ClockFn>, apart: bool) -> UrlCache {
        let changed = std::sync::Condvar::new();
        UrlCache(std::sync::Arc::new(UrlCacheInner { entries: Mutex::default(), changed, fetch, clock, apart, started: AtomicU64::new(0) }))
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
        if inner.apart {
            entries.retain(|url, _| urls.contains(url));
        }
        let mut due = vec![];
        for url in urls {
            let entry = entries.entry(url.clone()).or_default();
            if entry.due(now) {
                entry.in_flight = true;
                entry.generation = inner.started.fetch_add(1, Ordering::Relaxed);
                due.push((url.clone(), entry.generation));
            }
        }
        let turns: Vec<Vec<(String, u64)>> = if inner.apart {
            due.into_iter().map(|one| vec![one]).collect()
        } else if due.is_empty() {
            vec![]
        } else {
            vec![due]
        };
        for turn in turns {
            let worker = std::sync::Arc::clone(inner);
            let queue = turn.clone();
            let spawned = std::thread::Builder::new().name("steno.calendar".into()).spawn(move || worker.fetch_in_turn(queue));
            if spawned.is_err() {
                // No thread: the addresses stay as they were, tried again at the next request.
                for (url, _) in &turn {
                    if let Some(e) = entries.get_mut(url) {
                        e.in_flight = false;
                    }
                }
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
pub fn fetch_url(agent: &ureq::Agent, url: &str) -> Option<String> {
    match fetch_answer(agent, url) {
        Fetch::Text(text) => Some(text),
        Fetch::Unusable | Fetch::Failed => None,
    }
}

#[cfg(feature = "web")]
fn fetch_answer(agent: &ureq::Agent, url: &str) -> Fetch {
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
        Ok(agent) => fetch_answer(&agent.timeout(URL_TIMEOUT).build(), url),
        Err(e) => {
            crate::log::warn(&format!("calendar: no HTTPS client: {e}"));
            Fetch::Failed
        }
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
        assert_eq!(fetch_url(&open, &closed), None);
        assert_eq!(fetch_url(&strict, &closed), None);
        assert_eq!(fetch_url(&open, &server(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n\xff\xfe")), None);
        assert_eq!(fetch_url(&open, &server(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")), None);
        let said = crate::log::SAID.lock().unwrap_or_else(|e| e.into_inner()).join("\n");
        assert!(said.contains("redirects to http://") && said.contains("injoignable"), "{said}");
        assert!(!said.contains(SECRET) && !said.contains("127.0.0.1"), "{said}");
    }
}
