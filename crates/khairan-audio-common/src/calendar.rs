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
    /// When `text` was fetched.
    fetched_at: Option<Instant>,
    /// Failures in a row since the last success.
    failures: u32,
    /// Not fetched again before this time (after a failure).
    retry_at: Option<Instant>,
    /// A fetch is under way.
    in_flight: bool,
}

impl UrlEntry {
    /// Pure decision (tested): fetch the address now?
    fn due(&self, now: Instant) -> bool {
        !self.in_flight
            && self.fetched_at.is_none_or(|at| now.saturating_duration_since(at) >= URL_FRESH_FOR)
            && self.retry_at.is_none_or(|r| now >= r)
    }

    fn finish(&mut self, text: Option<String>, now: Instant) {
        self.in_flight = false;
        match text {
            Some(t) => {
                self.text = Some(t);
                self.fetched_at = Some(now);
                self.failures = 0;
                self.retry_at = None;
            }
            None => {
                self.failures = self.failures.saturating_add(1);
                self.retry_at = Some(now + url_backoff(self.failures));
            }
        }
    }
}

pub type FetchFn = dyn Fn(&str) -> Option<String> + Send + Sync;
pub type ClockFn = dyn Fn() -> Instant + Send + Sync;

struct UrlCacheInner {
    entries: Mutex<std::collections::HashMap<String, UrlEntry>>,
    changed: std::sync::Condvar,
    fetch: Box<FetchFn>,
    clock: Box<ClockFn>,
}

/// The `.ics` addresses of `calendars.txt`: answered from the last copy of each, fetched again in
/// a background thread, one address at a time, when stale (10 min) and not in a failure's backoff.
/// An unreachable address never holds a calendar request longer than [`URL_WAIT`].
pub struct UrlCache(std::sync::Arc<UrlCacheInner>);

/// Never its addresses: they are secrets.
impl std::fmt::Debug for UrlCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UrlCache")
    }
}

impl UrlCache {
    pub fn new(fetch: Box<FetchFn>, clock: Box<ClockFn>) -> UrlCache {
        UrlCache(std::sync::Arc::new(UrlCacheInner { entries: Mutex::default(), changed: std::sync::Condvar::new(), fetch, clock }))
    }

    /// The last copy of each of `urls` (`None` when never fetched), after starting the fetches that
    /// are due and waiting at most `wait` for those under way.
    pub fn texts(&self, urls: &[String], wait: Duration) -> Vec<Option<String>> {
        let inner = &self.0;
        let mut entries = inner.entries.lock().unwrap_or_else(|e| e.into_inner());
        let now = (inner.clock)();
        let mut due = vec![];
        for url in urls {
            let entry = entries.entry(url.clone()).or_default();
            if entry.due(now) {
                entry.in_flight = true;
                due.push(url.clone());
            }
        }
        if !due.is_empty() {
            let worker = std::sync::Arc::clone(inner);
            let queue = due.clone();
            let spawned = std::thread::Builder::new().name("steno.calendar".into()).spawn(move || {
                for url in queue {
                    let text = (worker.fetch)(&url);
                    let mut entries = worker.entries.lock().unwrap_or_else(|e| e.into_inner());
                    entries.entry(url).or_default().finish(text, (worker.clock)());
                    worker.changed.notify_all();
                }
            });
            if spawned.is_err() {
                // No thread: the addresses stay as they were, tried again at the next request.
                for url in &due {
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
        urls.iter().map(|u| entries.get(u).and_then(|e| e.text.clone())).collect()
    }

    /// Whether the last fetch of `url` failed, and whether one is under way.
    pub fn state(&self, url: &str) -> (bool, bool) {
        let entries = self.0.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.get(url).map_or((false, false), |e| (e.failures > 0, e.in_flight))
    }
}

/// One fetch of an address with `agent` (run in the background by [`UrlCache`]).
#[cfg(feature = "web")]
pub fn fetch_url(agent: &ureq::Agent, url: &str) -> Option<String> {
    let response = agent.get(url).call().map_err(|e| {
        if e.kind() == ureq::ErrorKind::InsecureRequestHttpsOnly {
            crate::log::warn("calendar: a .ics address of calendars.txt redirects to http://, refused");
        }
    });
    let body = response.ok().and_then(|r| match read_bounded_text(r.into_reader(), MAX_SOURCE_BYTES) {
        Ok(text) => Some(text),
        Err(why) => {
            warn_source("a .ics address of calendars.txt", why, MAX_SOURCE_BYTES);
            None
        }
    });
    if body.is_none() {
        crate::log::warn("calendrier : adresse .ics injoignable");
    }
    body
}

/// The fetch of the sidecar on Windows: HTTPS only on every hop, through the proxy that Windows is set to use for that computer
/// (asked with its name only, never the rest of the address), trusting a company's authority as the downloads do.
#[cfg(feature = "web")]
pub fn fetch_through_system_proxy(url: &str) -> Option<String> {
    let place = khairan_protocol::calendar_list::host(url).and_then(|host| khairan_protocol::proxy::for_url(&format!("https://{host}/")));
    let agent = crate::web::https_agent(place.and_then(|p| crate::web::proxy_at(&p)));
    match agent {
        Ok(agent) => fetch_url(&agent.timeout(URL_TIMEOUT).build(), url),
        Err(e) => {
            crate::log::warn(&format!("calendar: no HTTPS client: {e}"));
            None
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
        use std::sync::atomic::{AtomicUsize, Ordering};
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
    fn a_failed_address_is_retried_after_a_backoff_and_its_last_copy_kept() {
        use std::sync::atomic::Ordering;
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
        use std::sync::atomic::Ordering;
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
}
