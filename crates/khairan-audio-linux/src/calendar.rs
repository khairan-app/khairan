//! Calendrier : événements à venir et participants invités (préparation des réunions, noms des
//! intervenants). Lecture seule ; rien n'est écrit. L'équivalent d'EventKit sous Linux :
//!
//! 1. **Evolution Data Server** (GNOME Agenda, Evolution, comptes en ligne Google / Microsoft 365
//!    / Nextcloud de GNOME) : cache local des calendriers distants
//!    (`~/.cache/evolution/calendar/<source>/cache.db`) et calendriers locaux
//!    (`~/.local/share/evolution/calendar/<source>/calendar.ics`), noms lus dans
//!    `~/.config/evolution/sources/<source>.source` ;
//! 2. **fichiers ou adresses `.ics`** listés dans `~/.local/share/Khairan/calendars.txt` (une
//!    entrée par ligne : chemin ou adresse https, `#` pour un commentaire) — par exemple
//!    l'adresse iCal secrète d'un agenda Google ou un calendrier Outlook publié. Les adresses
//!    sont relues au plus toutes les 10 minutes.
//!
//! Reading, fetching and formatting are `khairan_audio_common::calendar`, shared with Windows: a request never waits long for an
//! address.
//!
//! Addresses are only fetched over HTTPS (`webcal://` is an alias of `https://`): a secret
//! calendar address carries its secret in the URL, so a plain `http://` entry is ignored, with a
//! warning in the log naming only its host (`entry_source`).
//!
//! « moi » : participant dont l'adresse est celle d'un compte en ligne de GNOME
//! (`~/.config/goa-1.0/accounts.conf`), de `KHAIRAN_EMAIL` ou, à défaut, du seul agenda Google dont l'adresse secrète est dans la liste.

use std::path::{Path, PathBuf};
use std::time::Instant;

use jiff::ZonedDateTime;

use khairan_audio_common::calendar::{
    self, MAX_LIST_BYTES, MAX_SOURCE_BYTES, Source, UrlCache, calname, list_entries, own_addresses, to_events, warn_source,
};
use khairan_audio_common::calendar::{URL_TIMEOUT, URL_WAIT, read_source_file};
use khairan_audio_common::ical;
use khairan_protocol::{CalendarEvent, PermissionValue};

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_default()
}

fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| home().join(".config"))
}

fn cache_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(|| home().join(".cache"))
}

fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| home().join(".local/share"))
}

/// Liste des `.ics` de l'utilisateur.
pub(crate) fn list_file() -> PathBuf {
    match khairan_audio_common::env::var_os("HOME") {
        Some(h) => PathBuf::from(h).join("calendars.txt"),
        None => khairan_audio_common::env::app_dir(&data_dir()).join("calendars.txt"),
    }
}

fn user_entries() -> Vec<String> {
    read_source_file(&list_file(), MAX_LIST_BYTES, "calendars.txt").map(|s| list_entries(&s)).unwrap_or_default()
}

/// `DisplayName=…` de la section `[Data Source]` d'un fichier `.source` d'EDS.
pub(crate) fn source_display_name(text: &str) -> Option<String> {
    let mut in_main = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_main = l == "[Data Source]";
        } else if in_main && let Some(v) = l.strip_prefix("DisplayName=") {
            return Some(v.trim().to_string()).filter(|v| !v.is_empty());
        }
    }
    None
}

/// Adresses des comptes en ligne de GNOME.
pub(crate) fn goa_emails(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| matches!(k.trim(), "Identity" | "PresentationIdentity" | "EmailAddress"))
        .map(|(_, v)| v.trim().to_lowercase())
        .filter(|v| v.contains('@'))
        .collect()
}

fn my_emails() -> Vec<String> {
    let accounts = std::fs::read_to_string(config_dir().join("goa-1.0/accounts.conf")).map(|t| goa_emails(&t)).unwrap_or_default();
    own_addresses(accounts, khairan_audio_common::env::var("EMAIL").as_deref(), &user_entries())
}

fn eds_name(uid: &str) -> Option<String> {
    std::fs::read_to_string(config_dir().join("evolution/sources").join(format!("{uid}.source"))).ok().and_then(|t| source_display_name(&t))
}

/// Composants iCalendar d'un cache SQLite d'EDS (toutes colonnes texte qui en contiennent).
fn read_eds_cache(path: &Path) -> Option<String> {
    let conn =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)
            .ok()?;
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table'")
        .ok()?
        .query_map([], |r| r.get(0))
        .ok()?
        .filter_map(Result::ok)
        .collect();
    let mut out = String::new();
    let max = usize::try_from(MAX_SOURCE_BYTES).unwrap_or(usize::MAX);
    for t in tables {
        let Ok(mut stmt) = conn.prepare(&format!("SELECT * FROM \"{}\"", t.replace('"', ""))) else { continue };
        let cols: Vec<String> = stmt.column_names().map(|c| c.to_string()).collect();
        // ECacheState = 3 : supprimé localement, pas encore synchronisé.
        let state_col = cols.iter().position(|c| c.eq_ignore_ascii_case("ECacheState"));
        let Ok(mut rows) = stmt.query([]) else { continue };
        while let Ok(Some(row)) = rows.next() {
            if let Some(i) = state_col
                && row.get::<_, i64>(i).ok() == Some(3)
            {
                continue;
            }
            for i in 0..cols.len() {
                if let Ok(s) = row.get::<_, String>(i)
                    && s.contains("BEGIN:VEVENT")
                {
                    if out.len() + s.len() + 1 > max {
                        warn_source("an Evolution calendar cache", "too large", MAX_SOURCE_BYTES);
                        return None;
                    }
                    out.push_str(&s);
                    out.push('\n');
                }
            }
        }
    }
    Some(out)
}

fn eds_sources() -> Vec<Source> {
    let mut out = vec![];
    for (base, file) in [(cache_dir().join("evolution/calendar"), "cache.db"), (data_dir().join("evolution/calendar"), "calendar.ics")] {
        let Ok(rd) = std::fs::read_dir(&base) else { continue };
        for e in rd.flatten() {
            let path = e.path().join(file);
            if !path.is_file() {
                continue;
            }
            let uid = e.file_name().to_string_lossy().to_string();
            let text = if file == "cache.db" {
                read_eds_cache(&path)
            } else {
                read_source_file(&path, MAX_SOURCE_BYTES, "an Evolution calendar file")
            };
            if let Some(text) = text.filter(|t| t.contains("BEGIN:VEVENT")) {
                let name = eds_name(&uid).or_else(|| (uid == "system").then(|| "Personnel".to_string()));
                out.push(Source { name, text });
            }
        }
    }
    out
}

/// The client of [`calendar::fetch_url`]: proxy from the environment, bounded request, and HTTPS only on
/// every hop, so a redirect to `http://` is refused before anything is sent in clear.
fn url_agent() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new().https_only(true).try_proxy_from_env(true).timeout(URL_TIMEOUT)
}

static URLS: std::sync::LazyLock<UrlCache> =
    std::sync::LazyLock::new(|| UrlCache::new(Box::new(|url| calendar::fetch_url(&url_agent().build(), url)), Box::new(Instant::now)));

/// Where a `calendars.txt` entry is read from.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum EntrySource {
    /// Address fetched over HTTPS.
    Url(String),
    /// Local `.ics` file.
    File(PathBuf),
    /// Plain `http://` address, refused: its secret and the agenda would travel unencrypted.
    /// Only the host is kept, the rest of the address may be the secret.
    Insecure { host: String },
}

/// `rest` when `entry` starts with `scheme` (any letter case).
fn strip_scheme<'a>(entry: &'a str, scheme: &str) -> Option<&'a str> {
    let head = entry.get(..scheme.len())?;
    head.eq_ignore_ascii_case(scheme).then(|| &entry[scheme.len()..])
}

/// Host of an address without its scheme (no user info, path, query or fragment).
fn host_of(rest: &str) -> String {
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    authority.rsplit('@').next().unwrap_or_default().to_string()
}

/// Pure decision (tested): `https://` is fetched as is, `webcal://` over HTTPS, `http://` is
/// refused, anything else is a file path (`~/` = the home folder).
pub(crate) fn entry_source(entry: &str, home: &Path) -> EntrySource {
    if let Some(rest) = strip_scheme(entry, "https://") {
        EntrySource::Url(format!("https://{rest}"))
    } else if let Some(rest) = strip_scheme(entry, "webcal://") {
        EntrySource::Url(format!("https://{rest}"))
    } else if let Some(rest) = strip_scheme(entry, "http://") {
        EntrySource::Insecure { host: host_of(rest) }
    } else {
        EntrySource::File(entry.strip_prefix("~/").map(|r| home.join(r)).unwrap_or_else(|| PathBuf::from(entry)))
    }
}

/// Warns about refused `http://` entries at most once an hour per host (the calendar is read
/// on every planning refresh).
fn warn_insecure(host: &str) {
    static WARNED: std::sync::LazyLock<khairan_audio_common::log::RateLimiter> =
        std::sync::LazyLock::new(|| khairan_audio_common::log::RateLimiter::new(3600));
    if WARNED.allow(host) {
        khairan_audio_common::log::warn(&format!(
            "calendar: ignoring the http:// address for host {host} in calendars.txt: secret calendar addresses are only fetched over https:// (replace http:// with https://)"
        ));
    }
}

fn user_sources() -> Vec<Source> {
    let home = home();
    let entries: Vec<EntrySource> = user_entries().iter().map(|e| entry_source(e, &home)).collect();
    let urls: Vec<String> = entries.iter().filter_map(|e| if let EntrySource::Url(u) = e { Some(u.clone()) } else { None }).collect();
    let mut fetched = URLS.texts(&urls, URL_WAIT).into_iter();
    entries
        .into_iter()
        .filter_map(|e| {
            let text = match e {
                EntrySource::Url(_) => fetched.next().flatten()?,
                EntrySource::File(p) => read_source_file(&p, MAX_SOURCE_BYTES, "a .ics file of calendars.txt")?,
                EntrySource::Insecure { host } => {
                    warn_insecure(&host);
                    return None;
                }
            };
            Some(Source { name: calname(&text), text })
        })
        .collect()
}

fn sources_available() -> bool {
    let home = home();
    if user_entries().iter().any(|e| !matches!(entry_source(e, &home), EntrySource::Insecure { .. })) {
        return true;
    }
    [(cache_dir().join("evolution/calendar"), "cache.db"), (data_dir().join("evolution/calendar"), "calendar.ics")]
        .iter()
        .any(|(base, f)| std::fs::read_dir(base).map(|rd| rd.flatten().any(|e| e.path().join(f).is_file())).unwrap_or(false))
}

/// `granted` dès qu'une source de calendrier existe (pas d'autorisation à accorder sous Linux).
pub(crate) fn status() -> PermissionValue {
    if sources_available() { PermissionValue::Granted } else { PermissionValue::Unknown }
}

/// Événements entre `from` et `to` (hors journées entières), triés par début.
pub(crate) fn events(from: &ZonedDateTime, to: &ZonedDateTime) -> Vec<CalendarEvent> {
    let mut occ = vec![];
    for s in eds_sources().into_iter().chain(user_sources()) {
        let comps = ical::vevents(&s.text);
        occ.extend(ical::expand(&comps, from, to).into_iter().map(|o| (s.name.clone(), o)));
    }
    to_events(occ, &my_emails())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fichiers_de_configuration() {
        assert_eq!(
            source_display_name("[Data Source]\nDisplayName=Travail\nEnabled=true\n[Calendar]\nColor=#fff\n"),
            Some("Travail".into())
        );
        assert_eq!(
            goa_emails("[Account account_1]\nProvider=google\nIdentity=Moi@Exemple.fr\nPresentationIdentity=moi@exemple.fr\n"),
            vec!["moi@exemple.fr", "moi@exemple.fr"]
        );
    }

    #[test]
    fn calendar_addresses_are_only_fetched_over_https() {
        let home = Path::new("/home/someone");
        let url = |u: &str| EntrySource::Url(u.into());
        assert_eq!(
            entry_source("https://calendar.example.org/private-1a2b3c/basic.ics", home),
            url("https://calendar.example.org/private-1a2b3c/basic.ics")
        );
        assert_eq!(entry_source("webcal://calendar.example.org/team.ics", home), url("https://calendar.example.org/team.ics"));
        assert_eq!(entry_source("WEBCAL://calendar.example.org/team.ics", home), url("https://calendar.example.org/team.ics"));
        // Plain http is refused, and only the host is kept (never the secret path or user info).
        assert_eq!(
            entry_source("http://calendar.example.org/private-1a2b3c/basic.ics", home),
            EntrySource::Insecure { host: "calendar.example.org".into() }
        );
        assert_eq!(
            entry_source("HTTP://user:s3cret@calendar.example.org:8080?token=abc", home),
            EntrySource::Insecure { host: "calendar.example.org:8080".into() }
        );
        assert_eq!(entry_source("~/agendas/team.ics", home), EntrySource::File("/home/someone/agendas/team.ics".into()));
        assert_eq!(entry_source("/srv/agendas/team.ics", home), EntrySource::File("/srv/agendas/team.ics".into()));
    }

    /// ureq checks `https_only` on each hop, redirects included: refusing a plain request is what
    /// keeps a redirect from `https://` from going out in clear.
    #[test]
    fn the_calendar_client_never_sends_a_plain_http_request() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/private-1a2b3c/basic.ics", listener.local_addr().unwrap());
        let agent = url_agent().try_proxy_from_env(false).build();
        let error = agent.get(&url).call().expect_err("plain http is refused");
        assert_eq!(error.kind(), ureq::ErrorKind::InsecureRequestHttpsOnly, "{error}");
        assert!(listener.accept().is_err(), "nothing may reach the server");
    }
}
