//! `calendars.txt`, the list of `.ics` files and `https://` addresses that the Linux and Windows sidecars read, and what the
//! core accepts to write in it (docs/contracts.md §9).
//!
//! A private calendar address is a secret: nothing here gives it back in a message, and [`entry_id`] names an entry without
//! revealing it.
//!
//! A file must be on this computer: merely opening `\\server\share\team.ics` sends the user's Windows identity to the server
//! ([`check`] reads the path, [`local_file`] follows its links).
//!
//! On Windows, Settings and the user's hand write the same list. On Linux, `calendars.txt` was there before Settings had calendars:
//! it is the user's own, never written by Khairan, and what Settings adds is in a list beside it ([`ADDED_FILE`]), which
//! "Delete everything" removes ([`of_linux`] reads both).

use std::path::PathBuf;

use sha2::{Digest, Sha256};

/// The list, in the data folder.
pub const LIST_FILE: &str = "calendars.txt";
/// Linux: the calendars added in Settings, in the data folder, apart from those the user wrote by hand.
pub const ADDED_FILE: &str = "calendars-added.txt";
/// Largest `calendars.txt` read, in bytes. A larger one is left out.
pub const MAX_LIST_BYTES: u64 = 64 * 1024;
/// Most entries read from a list: the first ones are kept.
pub const MAX_LIST_ENTRIES: usize = 100;
/// Most calendars of a computer: Linux has two lists.
pub const MAX_LISTED: usize = 2 * MAX_LIST_ENTRIES;
/// Longest entry accepted.
pub const MAX_ENTRY_CHARS: usize = 2048;

/// The entries of a `calendars.txt`: one per line, trimmed, without blank lines and `#` comments, not cut at
/// [`MAX_LIST_ENTRIES`].
pub fn entries(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// Those of a list that are read: the first [`MAX_LIST_ENTRIES`].
pub fn read_entries(text: &str) -> impl Iterator<Item = &str> {
    entries(text).take(MAX_LIST_ENTRIES)
}

/// How the paths of a system are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStyle {
    Windows,
    Unix,
}

impl PathStyle {
    pub fn host() -> PathStyle {
        if cfg!(windows) { PathStyle::Windows } else { PathStyle::Unix }
    }
}

/// An entry that is accepted.
#[derive(Clone, PartialEq, Eq)]
pub enum Entry {
    /// Fetched over HTTPS (`webcal://` already read as `https://`).
    Address(String),
    /// A file of this computer, as written (`~/` not expanded).
    File(String),
}

/// Says which kind it is, never the secret.
impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Entry::Address(_) => "Address(…)",
            Entry::File(_) => "File(…)",
        })
    }
}

/// Why an entry is refused. None of them holds any part of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    /// Too long, or holding a line break or another control character.
    Invalid,
    /// `http://`: the secret and the agenda would travel unencrypted.
    Insecure,
    /// Another scheme (`ftp:`, `file:`…).
    Scheme,
    /// `https://name:password@…`.
    Credentials,
    /// A network or device path, or one that is not whole.
    NotLocal,
}

/// `rest` when `entry` starts with `scheme` (any letter case).
fn strip_scheme<'a>(entry: &'a str, scheme: &str) -> Option<&'a str> {
    let head = entry.get(..scheme.len())?;
    head.eq_ignore_ascii_case(scheme).then(|| &entry[scheme.len()..])
}

/// The part of an address, without its scheme, that names the computer (with a user name and a port if any).
fn authority(rest: &str) -> &str {
    rest.split(['/', '?', '#']).next().unwrap_or_default()
}

/// Whether `entry` starts as an address does. A single letter is a drive, not a scheme.
fn has_scheme(entry: &str) -> bool {
    entry.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

/// What `entry` (one line, as typed or as written in the file) is, or why it is refused.
pub fn check(entry: &str, style: PathStyle) -> Result<Entry, Refusal> {
    let entry = entry.trim();
    if entry.is_empty() {
        return Err(Refusal::Empty);
    }
    if entry.chars().count() > MAX_ENTRY_CHARS || entry.chars().any(char::is_control) || entry.starts_with('#') {
        return Err(Refusal::Invalid);
    }
    if let Some(rest) = strip_scheme(entry, "https://").or_else(|| strip_scheme(entry, "webcal://")) {
        // A `\` ends the computer's name for what fetches, not for what reads it here: refused, as a space is.
        if rest.contains('\\') || rest.contains(char::is_whitespace) {
            return Err(Refusal::Invalid);
        }
        let name = authority(rest);
        if name.contains('@') {
            return Err(Refusal::Credentials);
        }
        if name.is_empty() || name.starts_with(':') {
            return Err(Refusal::Invalid);
        }
        return Ok(Entry::Address(format!("https://{rest}")));
    }
    if strip_scheme(entry, "http://").is_some() {
        return Err(Refusal::Insecure);
    }
    if has_scheme(entry) {
        return Err(Refusal::Scheme);
    }
    let local = match style {
        PathStyle::Windows => entry.strip_prefix("~/").or_else(|| entry.strip_prefix("~\\")).is_some() || windows_local(entry),
        PathStyle::Unix => entry.starts_with("~/") || (entry.starts_with('/') && !entry.starts_with("//")),
    };
    if local { Ok(Entry::File(entry.to_owned())) } else { Err(Refusal::NotLocal) }
}

/// What a line that the user of Linux wrote by hand is. Read as it always was, more widely than what Settings accepts ([`check`]):
/// an address with a user name, a path from the current folder. Only what is fetched in clear or by another scheme is refused.
pub fn check_by_hand(entry: &str) -> Result<Entry, Refusal> {
    let entry = entry.trim();
    if let Some(rest) = strip_scheme(entry, "https://").or_else(|| strip_scheme(entry, "webcal://")) {
        return Ok(Entry::Address(format!("https://{rest}")));
    }
    if strip_scheme(entry, "http://").is_some() {
        return Err(Refusal::Insecure);
    }
    match entry {
        "" => Err(Refusal::Empty),
        _ if entry.contains("://") => Err(Refusal::Scheme),
        _ => Ok(Entry::File(entry.to_owned())),
    }
}

/// One calendar of the two lists of a Linux computer.
#[derive(Clone, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub entry: Result<Entry, Refusal>,
    /// What the interface may show of it ([`label`]).
    pub label: Option<String>,
    /// In the user's own list only: Settings shows it and leaves it alone.
    pub by_hand: bool,
}

/// Its entry says which kind it is, never the secret.
impl std::fmt::Debug for Listed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listed").field("id", &self.id).field("entry", &self.entry).field("by_hand", &self.by_hand).finish_non_exhaustive()
    }
}

/// The calendars of a Linux computer: those of `by_hand` (`calendars.txt`), then those of `added` ([`ADDED_FILE`]), the first
/// [`MAX_LIST_ENTRIES`] of each: however many a hand writes, a calendar added in Settings can be seen and removed there. One
/// written twice is one calendar, and one that is in both lists is that of Settings.
pub fn of_linux(by_hand: &str, added: &str) -> Vec<Listed> {
    let mut listed: Vec<Listed> = vec![];
    let lines = |list| read_entries(without_marks(list));
    for (written, by_hand) in lines(by_hand).map(|e| (e, true)).chain(lines(added).map(|e| (e, false))) {
        let id = entry_id(written);
        if let Some(known) = listed.iter_mut().find(|l| l.id == id) {
            known.by_hand &= by_hand;
        } else {
            let entry = if by_hand { check_by_hand(written) } else { check(written, PathStyle::Unix) };
            listed.push(Listed { id, entry, label: label(written, PathStyle::Unix), by_hand });
        }
    }
    listed
}

/// A list without the byte order marks that some editors begin a file with.
pub fn without_marks(text: &str) -> &str {
    text.trim_start_matches('\u{feff}')
}

/// What may be shown of an entry: the computer's name of an address, the name of a file. Nothing of a line that is neither: an
/// address written without its `https://` would show its secret.
pub fn label(entry: &str, style: PathStyle) -> Option<String> {
    match check(entry, style) {
        // `/https://camille:s3cret@…` is a path, but no file of anybody's.
        Ok(Entry::File(path)) => (!path.contains("://")).then(|| file_name(&path, style).to_owned()),
        _ => sure_host(entry).map(String::from),
    }
}

/// Sites whose addresses often hold an `@` in their path (`…/calendar/ical/camille@example.org/…`). Their names are nobody's user
/// name: they are sure with a user name or the port of HTTPS before that `@` too, where any other name is not.
const KNOWN_SITES: [&str; 5] = ["calendar.google.com", "www.google.com", "outlook.office365.com", "outlook.office.com", "outlook.live.com"];

/// The [`host`] of an address when it cannot be a piece of a password, whichever way a badly written line is read: a `\`, a `/`, a
/// `?` or a `#` of a password (`http://camille:12#3@…`) ends the computer's name before the `@` that it waits for. A password comes
/// after a `:`: a name without any is no piece of one.
///
/// Many addresses hold an `@` in their path alone (`https://mail.example.org/owa/calendar/…@example.org/…`), so a domain name is
/// then shown. Accepted: `https://camille.dupont/secret@…` shows `camille.dupont`, a user name maybe, never the password. It is also
/// the computer that would be asked.
fn sure_host(entry: &str) -> Option<&str> {
    let name = host(entry)?;
    let (_, rest) = entry.trim().split_once("://")?;
    if rest.contains(|c: char| c == '\\' || c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (site, port) = match name.rsplit_once(':') {
        Some((site, port)) if !name.ends_with(']') => (site, Some(port)),
        _ => (name, None),
    };
    let named = match site.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        Some(inner) => inner.parse::<std::net::Ipv6Addr>().is_ok(),
        None => site.chars().all(|c| c.is_alphanumeric() || "-._".contains(c)),
    };
    if !named || port.is_some_and(|p| p.parse::<u16>().is_err()) {
        return None;
    }
    if port.is_none_or(|p| p == "443") && KNOWN_SITES.iter().any(|known| site.eq_ignore_ascii_case(known)) {
        return Some(name);
    }
    let (before, after) = rest.split_at(authority(rest).len());
    let alone = port.is_none() && !before.contains('@');
    let sure =
        if after.contains('@') { alone && is_domain(site) } else { before.matches('@').count() <= 1 && (alone || !after.contains("%40")) };
    sure.then_some(name)
}

/// Whether `name` is written as a domain name: two parts at least, the last one of letters (`192.168.1.10` is none).
fn is_domain(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(parts, last)| {
        !last.is_empty() && last.chars().all(char::is_alphabetic) && parts.split('.').all(|part| !part.is_empty())
    })
}

/// `C:\…` or `C:/…` naming a file: no network (`\\server\…`, `\\?\UNC\…`) or device (`\\.\…`, `\\?\…`, `NUL`, `COM1`) path,
/// no alternate stream, nothing relative to a current folder.
fn windows_local(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
        && !path[3..].contains(':')
        && !path[3..].split(['\\', '/']).any(is_device_name)
}

/// Names that Windows reads as a device in any folder, whatever their extension.
fn is_device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|port| {
            stem.strip_prefix(port)
                .is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
        })
}

/// Names an entry without revealing it: the same for `webcal://` and `https://`.
pub fn entry_id(entry: &str) -> String {
    let entry = entry.trim();
    let same = match strip_scheme(entry, "https://").or_else(|| strip_scheme(entry, "webcal://")) {
        Some(rest) => format!("https://{rest}"),
        None => entry.to_owned(),
    };
    let digest = Sha256::digest(same.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The computer that is asked for an address (never its user name, path or query), when `entry` is one. None when what follows
/// `:` is no port: a password that holds a `/` (`https://camille:s3/cret@…`) would be read as one. Not to be shown nor logged:
/// [`label`] is.
pub fn host(entry: &str) -> Option<&str> {
    let (scheme, rest) = entry.trim().split_once("://")?;
    if !["https", "webcal", "http"].iter().any(|s| scheme.eq_ignore_ascii_case(s)) {
        return None;
    }
    let name = authority(rest.split('\\').next().unwrap_or_default()).rsplit('@').next().unwrap_or_default();
    // `[::1]:8443`: the colons of the brackets are the address's own.
    let port = name.rsplit_once(']').map_or(name, |(_, after)| after).split_once(':').map(|(_, port)| port);
    let plain = port.is_none_or(|p| p.chars().all(|c| c.is_ascii_digit()));
    (plain && !name.is_empty() && !name.contains(char::is_whitespace)).then_some(name)
}

/// Whose calendar a secret address of Google is, when it is somebody's own one: its path holds their e-mail address
/// (`https://calendar.google.com/calendar/ical/camille%40example.org/private-…/basic.ics`). One made beside their own
/// (`…@group.calendar.google.com`) or a public one says nothing of who reads it.
pub fn owner(entry: &str) -> Option<String> {
    let site = host(entry)?;
    if !["calendar.google.com", "www.google.com"].iter().any(|g| site.eq_ignore_ascii_case(g)) {
        return None;
    }
    let (_, rest) = entry.trim().split_once("://")?;
    let mut path = rest.split('/').skip(1);
    if (path.next(), path.next()) != (Some("calendar"), Some("ical")) {
        return None;
    }
    let address = percent_decoded(path.next()?)?.to_lowercase();
    let (name, domain) = address.split_once('@')?;
    let somebody = !name.is_empty() && !domain.is_empty() && !domain.contains('@') && !domain.ends_with("calendar.google.com");
    (somebody && path.next()?.starts_with("private-")).then_some(address)
}

/// `camille%40example.org` as it reads; `None` when it is badly written.
fn percent_decoded(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        bytes.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        bytes.extend_from_slice(&part.as_bytes()[2..]);
    }
    String::from_utf8(bytes).ok()
}

/// The last part of a path: `\` separates names on Windows only.
pub fn file_name(path: &str, style: PathStyle) -> &str {
    let separator = |c: char| c == '/' || (c == '\\' && style == PathStyle::Windows);
    path.rsplit(separator).find(|p| !p.is_empty()).unwrap_or(path)
}

/// Most links followed from one path.
const MAX_LINKS: usize = 16;

/// `C:\a\..\b` without its `.` and `..`, as Windows reads it before it follows any link: the drive, then the names.
fn parts(path: &str) -> (String, Vec<String>) {
    let mut names = vec![];
    for name in path[3..].split(['\\', '/']) {
        match name {
            "" | "." => {}
            ".." => {
                names.pop();
            }
            name => names.push(name.to_owned()),
        }
    }
    (format!("{}\\", &path[..2]), names)
}

/// What a drive is to the reading of a calendar file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    /// One of this computer.
    Local,
    /// Nothing there: an unplugged USB stick, a letter without a root. Nothing is opened, and nothing is wrong with the entry.
    Absent,
    /// A network one, or one Windows cannot tell.
    Refused,
}

/// What `kind` is, as Windows' `GetDriveTypeW` gives it: without a root (1) it is absent; removable (2), fixed (3), CD (5) and
/// RAM disk (6) are of this computer; a network one (4) and an unknown one (0) are refused.
pub fn drive_of(kind: u32) -> Drive {
    match kind {
        1 => Drive::Absent,
        2 | 3 | 5 | 6 => Drive::Local,
        _ => Drive::Refused,
    }
}

/// What is at a step of a path: `is_link` is what its attributes say, `target` reads where the link points. Refused when either
/// cannot be read, for it may lead to the network; a step that is not there is left to the opening, which finds nothing.
fn link_at(is_link: std::io::Result<bool>, target: impl FnOnce() -> std::io::Result<PathBuf>) -> Result<Option<String>, Refusal> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    match is_link {
        Ok(false) => Ok(None),
        Ok(true) => target().map(|t| Some(t.to_string_lossy().into_owned())).map_err(|_unread| Refusal::NotLocal),
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => Ok(None),
        Err(_) => Err(Refusal::NotLocal),
    }
}

/// Where the Windows path `path` leads once its links are followed (`link` reads where one points, `drive` says what a drive
/// is): refused when any step leaves this computer, `None` when one is on a drive that is not there. Nothing is looked at past
/// either.
pub fn follow_links(
    path: &str,
    link: impl Fn(&str) -> Result<Option<String>, Refusal>,
    drive_at: impl Fn(&str) -> Drive,
) -> Result<Option<String>, Refusal> {
    let mut path = path.to_owned();
    for _ in 0..=MAX_LINKS {
        if !windows_local(&path) {
            return Err(Refusal::NotLocal);
        }
        let (drive, names) = parts(&path);
        match drive_at(&drive) {
            Drive::Local => {}
            Drive::Absent => return Ok(None),
            Drive::Refused => return Err(Refusal::NotLocal),
        }
        let mut at = drive;
        let mut next = None;
        for (i, name) in names.iter().enumerate() {
            if !at.ends_with('\\') {
                at.push('\\');
            }
            at.push_str(name);
            let Some(target) = link(&at)? else { continue };
            // A junction is read back as `\\?\C:\…` or `\??\C:\…`; `\\?\UNC\…` stays refused.
            let target = target
                .strip_prefix(r"\\?\")
                .or_else(|| target.strip_prefix(r"\??\"))
                .filter(|inner| inner.get(1..2) == Some(":"))
                .unwrap_or(&target);
            let absolute = target.starts_with(['\\', '/']) || target.get(1..2) == Some(":");
            let mut whole = if absolute {
                target.to_owned()
            } else {
                let parent = &at[..at.len() - name.len()];
                format!("{parent}{target}")
            };
            for rest in &names[i + 1..] {
                whole.push('\\');
                whole.push_str(rest);
            }
            next = Some(whole);
            break;
        }
        match next {
            Some(n) => path = n,
            None => return Ok(Some(at)),
        }
    }
    Err(Refusal::NotLocal)
}

/// The file of this computer that `path` (whole, `~/` expanded) leads to: [`follow_links`] on the disk, `drive` saying what a
/// drive is. Refused, without being opened, when it is on the network; `None` when its drive is not there.
pub fn local_file(path: &str, drive: impl Fn(&str) -> Drive) -> Result<Option<PathBuf>, Refusal> {
    // A cloud file kept online (OneDrive) is not a link to Windows' eyes: `is_symlink` is for those that name another path.
    let link = |p: &str| link_at(std::fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()), || std::fs::read_link(p));
    Ok(follow_links(path, link, drive)?.map(PathBuf::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: PathStyle = PathStyle::Windows;

    fn refused(entry: &str, style: PathStyle) -> Refusal {
        match check(entry, style) {
            Err(why) => why,
            Ok(_) => panic!("accepted: {entry}"),
        }
    }

    #[test]
    fn a_secret_address_of_google_says_whose_own_calendar_it_is() {
        let secret = "private-0123456789abcdef0123456789abcdef/basic.ics";
        let at = |id: &str| owner(&format!("https://calendar.google.com/calendar/ical/{id}/{secret}"));
        assert_eq!(at("camille.martin%40example.org").as_deref(), Some("camille.martin@example.org"));
        assert_eq!(at("Camille%2Bteam%40Example.org").as_deref(), Some("camille+team@example.org"));
        assert_eq!(at("camille@example.org").as_deref(), Some("camille@example.org"));
        let old = format!(" webcal://WWW.google.com/calendar/ical/camille%40example.org/{secret}");
        assert_eq!(owner(&old).as_deref(), Some("camille@example.org"));
        // A calendar made beside one's own, a room, holidays, and what is no address: nobody's.
        for id in [
            "0a1b2c%40group.calendar.google.com",
            "room-1%40resource.calendar.google.com",
            "fr.french%23holiday%40group.v.calendar.google.com",
            "%40",
            "a%40",
            "%4",
            "%zz%40example.org",
            "a%40b%40c",
            "",
        ] {
            assert_eq!(at(id), None, "{id}");
        }
        // Public, it may be anybody's.
        assert_eq!(owner("https://calendar.google.com/calendar/ical/camille%40example.org/public/basic.ics"), None);
        for other in [
            format!("https://calendar.example.org/calendar/ical/camille%40example.org/{secret}"),
            format!("https://calendar.google.com.example.org/calendar/ical/camille%40example.org/{secret}"),
            "https://calendar.google.com/calendar/ical/camille%40example.org".into(),
            "https://calendar.google.com/".into(),
            "C:\\agendas\\team.ics".into(),
        ] {
            assert_eq!(owner(&other), None, "{other}");
        }
    }

    #[test]
    fn network_and_device_paths_are_refused() {
        for path in [
            r"\\server\share\team.ics",
            "//server/share/team.ics",
            r"\/server\share\team.ics",
            r"/\server\share\team.ics",
            r"\\?\UNC\server\share\team.ics",
            "//?/UNC/server/share/team.ics",
            r"\??\UNC\server\share\team.ics",
            r"\\?\C:\agendas\team.ics",
            r"\\.\C:\agendas\team.ics",
            r"\\.\pipe\agenda",
            r"\\?\Volume{0}\team.ics",
            r"\agendas\team.ics",
            r"C:team.ics",
            r"agendas\team.ics",
            "team.ics",
            "CON",
            r"C:\agendas\NUL",
            r"C:\agendas\com1.ics",
            r"C:\agendas\LPT9 .txt",
            r"C:\agendas\team.ics:stream",
        ] {
            assert_eq!(refused(path, WIN), Refusal::NotLocal, "{path}");
        }
        for path in
            [r"C:\Users\camille\agendas\team.ics", "d:/agendas/team.ics", "~/agendas/team.ics", r"~\team.ics", r"C:\console\team.ics"]
        {
            assert!(matches!(check(path, WIN), Ok(Entry::File(_))), "{path}");
        }
        assert!(matches!(check("/home/camille/team.ics", PathStyle::Unix), Ok(Entry::File(_))));
        assert_eq!(refused("//server/share/team.ics", PathStyle::Unix), Refusal::NotLocal);
    }

    #[test]
    fn only_https_addresses_without_credentials_are_accepted() {
        let address = |e: &str| match check(e, WIN) {
            Ok(Entry::Address(a)) => a,
            _ => panic!("{e}"),
        };
        assert_eq!(address(" https://calendar.example.org/private-1a2b/basic.ics "), "https://calendar.example.org/private-1a2b/basic.ics");
        assert_eq!(address("WebCal://calendar.example.org/a.ics"), "https://calendar.example.org/a.ics");
        assert_eq!(address("https://calendar.example.org/u@example.org/a.ics"), "https://calendar.example.org/u@example.org/a.ics");
        assert_eq!(refused("", WIN), Refusal::Empty);
        assert_eq!(refused("   ", WIN), Refusal::Empty);
        assert_eq!(refused("http://calendar.example.org/a.ics", WIN), Refusal::Insecure);
        assert_eq!(refused("HTTP://calendar.example.org/a.ics", WIN), Refusal::Insecure);
        for e in ["ftp://calendar.example.org/a.ics", "file://server/share/a.ics", "smb://server/a.ics", "mailto:camille@example.org"] {
            assert_eq!(refused(e, WIN), Refusal::Scheme, "{e}");
        }
        assert_eq!(refused("https://camille:s3cret@calendar.example.org/a.ics", WIN), Refusal::Credentials);
        assert_eq!(refused("webcal://camille@calendar.example.org/a.ics", WIN), Refusal::Credentials);
        for e in ["https://", "https:///a.ics", "https://calendar.example.org\\@other.example.org/a", "https://a.example.org/a\nhttps://b"]
        {
            assert_eq!(refused(e, WIN), Refusal::Invalid, "{e:?}");
        }
        assert_eq!(refused(&format!("https://a.example.org/{}", "a".repeat(MAX_ENTRY_CHARS)), WIN), Refusal::Invalid);
        assert_eq!(refused("# https://a.example.org/a.ics", WIN), Refusal::Invalid);
    }

    #[test]
    fn an_entry_is_named_without_being_revealed() {
        let secret = "https://calendar.example.org/private-1a2b3c4d/basic.ics";
        let id = entry_id(secret);
        assert_eq!(id.len(), 16);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(id, entry_id("webcal://calendar.example.org/private-1a2b3c4d/basic.ics"));
        assert_ne!(id, entry_id("https://calendar.example.org/private-1a2b3c4e/basic.ics"));
        assert_eq!(host(secret), Some("calendar.example.org"));
        assert_eq!(host("https://u:p@calendar.example.org:8443?token=1a2b"), Some("calendar.example.org:8443"));
        assert_eq!(host("https://[2001:db8::1]:8443/a.ics"), Some("[2001:db8::1]:8443"));
        // A password cut by its own `/` is not taken for a port.
        assert_eq!(host("https://camille:s3/cret@calendar.example.org/a.ics"), None);
        assert_eq!(host(r"C:\agendas\team.ics"), None);
        assert_eq!(host("ftp://calendar.example.org/a"), None);
        assert_eq!(file_name(r"C:\agendas\team.ics", WIN), "team.ics");
    }

    #[test]
    fn a_line_written_by_hand_is_read_as_it_always_was_and_shown_without_its_secret() {
        const SECRET: &str = "private-7f3a9c1e5b";
        let shown = |line: &str| {
            let listed = of_linux(line, "").remove(0);
            assert!(listed.by_hand && !format!("{listed:?}{:?}", listed.label).contains(SECRET), "{line}");
            (listed.entry, listed.label)
        };
        let address = |a: &str| Ok(Entry::Address(a.to_owned()));
        let file = |p: &str| Ok(Entry::File(p.to_owned()));
        let some = |l: &str| Some(l.to_owned());
        let host = "calendar.example.org";
        assert_eq!(shown(&format!("WEBCAL://{host}/{SECRET}/a.ics")), (address(&format!("https://{host}/{SECRET}/a.ics")), some(host)));
        // Settings refuses it; a list that had it goes on.
        let with_name = format!("https://camille:{SECRET}@{host}/a.ics");
        assert_eq!(shown(&with_name), (address(&with_name), some(host)));
        assert_eq!(shown("~/agendas/team.ics"), (file("~/agendas/team.ics"), some("team.ics")));
        assert_eq!(shown("/srv/agendas/team.ics"), (file("/srv/agendas/team.ics"), some("team.ics")));
        // From the current folder, or an address without its `https:`: nothing tells them apart, so neither is named.
        for line in
            ["agendas/team.ics".to_owned(), format!("{host}/{SECRET}"), format!("//{host}/{SECRET}"), format!("https//{host}/{SECRET}")]
        {
            assert_eq!(shown(&line), (file(&line), None), "{line}");
        }
        assert_eq!(shown(&format!("http://{host}:8080/{SECRET}")), (Err(Refusal::Insecure), some("calendar.example.org:8080")));
        assert_eq!(shown(&format!("http://camille:{SECRET}@{host}?token={SECRET}")), (Err(Refusal::Insecure), some(host)));
        assert_eq!(shown(&format!("http://camille:{SECRET}/x@{host}/a.ics")), (Err(Refusal::Insecure), None));
        assert_eq!(shown(&format!("http://camille:12/{SECRET}@{host}/a.ics")), (Err(Refusal::Insecure), None));
        assert_eq!(shown(&format!("http://{host}:8080/camille@example.org/a.ics")).1, None);
        assert_eq!(shown(&format!("https://{host}/camille@example.org/a.ics")).1, some(host));
        // Nothing tells it from `https://camille/s3cret@…`: still read, but not named.
        let with_at = "https://agenda/camille@example.org/a.ics";
        assert_eq!(shown(with_at), (address(with_at), None));
        assert_eq!(shown(&format!("ftp://{host}/{SECRET}")), (Err(Refusal::Scheme), None));
    }

    /// Lines that hold a user name and a password, well written or not: their computer is named when it is sure, else nothing is.
    #[test]
    fn no_piece_of_a_user_name_or_a_password_is_ever_shown() {
        const PIECES: [&str; 3] = ["camille", "1234", "s3cret"];
        const HOST: &str = "calendar.example.org";
        let sure = [
            "camille:s3cret@calendar.example.org/a.ics",
            "camille@calendar.example.org",
            "camille:1234%5Cs3cret%40@calendar.example.org/a.ics",
            "camille:1234%2Fs3cret@calendar.example.org?key=s3cret#s3cret",
        ];
        let unsure = [
            // A backslash, which ends the computer's name for some readers only.
            r"camille:1234\s3cret@calendar.example.org/a.ics",
            r"camille\s3cret@calendar.example.org/a.ics",
            r"camille:1234\@calendar.example.org/a.ics",
            r"\camille:1234@calendar.example.org/a.ics",
            // Several `@`.
            "camille@1234:s3cret@calendar.example.org/a.ics",
            "camille:s3cret@1234@calendar.example.org/a.ics",
            "camille:s3@1234/s3cret@calendar.example.org/a.ics",
            "calendar.example.org@camille@1234/a.ics",
            // What ends the computer's name, before the `@`.
            "camille:1234/s3cret@calendar.example.org/a.ics",
            "camille/s3cret@calendar.example.org/a.ics",
            "camille:1234#s3cret@calendar.example.org/a.ics",
            "camille#s3cret@calendar.example.org/a.ics",
            "camille:1234?s3cret@calendar.example.org/a.ics",
            "camille?s3cret@calendar.example.org/a.ics",
            // A user name that reads as a computer's name, and its password.
            "camille.dupont:1234/s3cret@calendar.example.org/a.ics",
            "camille.dupont:1234#s3cret@calendar.example.org/a.ics",
            "camille.dupont:1234?s3cret@calendar.example.org/a.ics",
            r"camille.dupont:1234\s3cret@calendar.example.org/a.ics",
            "camille.dupont:1234 s3cret@calendar.example.org/a.ics",
            "camille.dupont:443/s3cret@calendar.example.org/a.ics",
            "camille.dupont:/s3cret@calendar.example.org/a.ics",
            "camille.dupont:s3cret/x@calendar.example.org/a.ics",
            "camille.dupont:s3cret@pass.word/x@calendar.example.org/a.ics",
            "camille.dupont%3A1234/s3cret@calendar.example.org/a.ics",
            "camille.dupont:1234/s3cret%40calendar.example.org/a.ics",
            r"camille.dupont\s3cret@calendar.example.org/a.ics",
            // No computer's name for sure.
            "camille.1234/s3cret@calendar.example.org/a.ics",
            "camille.dupont2/s3cret@calendar.example.org/a.ics",
            "camille./s3cret@calendar.example.org/a.ics",
            ".camille/s3cret@calendar.example.org/a.ics",
            "camille..dupont/s3cret@calendar.example.org/a.ics",
            "192.168.1.10/camille@example.org/s3cret.ics",
            "[2001:db8::1]/camille@example.org/s3cret.ics",
            "calendar.example.org:8443/camille@example.org/s3cret.ics",
            "calendar.google.com:1234/s3cret@calendar.example.org/a.ics",
            // Written with `%`.
            "camille%3A1234%40calendar.example.org/a.ics",
            "camille:1234%40calendar.example.org/a.ics",
            "camille:1234%2Fs3cret%40calendar.example.org/a.ics",
            "camille:1234/s3cret%40calendar.example.org/a.ics",
            "camille%00@1234%40calendar.example.org/a.ics",
            "camille:s3cret@1234/x%40calendar.example.org/a.ics",
            // Blanks and control characters.
            "camille:1234 s3cret@calendar.example.org/a.ics",
            "camille 1234@calendar.example.org/a.ics",
            "camille:1234\ts3cret@calendar.example.org/a.ics",
            "camille:1234\u{a0}@calendar.example.org/a.ics",
            "camille:1234\0/s3cret",
            "camille:1234\r@calendar.example.org/a.ics",
            "camille\u{7f}/s3cret",
            "camille\u{200b}/s3cret",
            // IPv6, and brackets that are not.
            "[camille:1234]/s3cret@calendar.example.org/a.ics",
            "[camille:1234/s3cret",
            "[::1]camille:1234/s3cret",
            "camille:1234@[s3cret]/a.ics",
            "[::1%25camille]:1234/s3cret",
            // No port: too long a number, or none.
            "camille:123456/s3cret",
            "camille:/s3cret",
            "camille:s3cret",
            // Other signs that look like `@`, `/` and `:`.
            "camille\u{ff20}calendar.example.org/a.ics",
            "camille:1234\u{2044}s3cret",
            "camille\u{ff1a}1234/a.ics",
            // An address in an address.
            "https://camille:1234@calendar.example.org/a.ics",
            "/camille:1234@calendar.example.org/a.ics",
        ];
        let check = |line: &str, name: Option<&str>| {
            let shown = [
                label(line, PathStyle::Windows),
                label(line, PathStyle::Unix),
                of_linux(line, "").remove(0).label,
                of_linux("", line).remove(0).label,
            ];
            for shown in shown {
                assert!(!PIECES.iter().any(|piece| shown.as_ref().is_some_and(|s| s.contains(piece))), "{line:?} shows {shown:?}");
                assert_eq!(shown.as_deref(), name, "{line:?}");
            }
        };
        for scheme in ["http", "HTTP", "https", "hTTpS", "webcal", "WebCal"] {
            sure.iter().for_each(|rest| check(&format!("{scheme}://{rest}"), Some(HOST)));
            unsure.iter().for_each(|rest| check(&format!("{scheme}://{rest}"), None));
            for (rest, name) in [
                ("camille:s3cret@[2001:db8::1]:8443/a.ics", "[2001:db8::1]:8443"),
                ("[2001:db8::1]/a.ics", "[2001:db8::1]"),
                ("calendar.example.org:8443/s3cret/a.ics", "calendar.example.org:8443"),
                ("agenda_1.exämple.org/s3cret/a.ics", "agenda_1.exämple.org"),
                ("calendar.example.org/camille%40example.org/a.ics", HOST),
                // An `@` in the path alone: a company's Exchange, Nextcloud.
                ("mail.example.org/owa/calendar/s3cret@example.org/s3cret/calendar.ics", "mail.example.org"),
                ("cloud.example.org/remote.php/dav/calendars/camille@example.org/s3cret?export", "cloud.example.org"),
                ("agenda.exämple.org/camille@example.org/a.ics?user=camille@example.org#s3cret", "agenda.exämple.org"),
                // A known site is nobody's user name.
                ("calendar.google.com:443/calendar/ical/camille@example.org/private-s3cret/basic.ics", "calendar.google.com:443"),
                ("camille:s3cret@Calendar.Google.com/calendar/ical/camille@example.org/a.ics", "Calendar.Google.com"),
                ("calendar.google.com/calendar/ical/camille@example.org/private-s3cret/basic.ics", "calendar.google.com"),
                ("outlook.office365.com/owa/calendar/s3cret@example.org/s3cret/calendar.ics", "outlook.office365.com"),
            ] {
                check(&format!("{scheme}://{rest}"), Some(name));
            }
        }
        // Accepted: a user name that reads as a computer's name, which is also what is asked for. Its password never.
        for end in ['/', '?', '#'] {
            let line = format!("https://camille.dupont{end}s3cret@calendar.example.org/a.ics");
            assert_eq!(label(&line, PathStyle::host()).as_deref(), Some("camille.dupont"), "{line}");
        }
        // Neither a file nor an address for sure.
        for line in ["~/https://camille:1234@calendar.example.org", "camille:1234@calendar.example.org", "https:/camille:1234@s3cret"] {
            check(line, None);
        }
        assert_eq!(label("/https://camille:1234@calendar.example.org", PathStyle::Unix), None);
    }

    #[test]
    fn a_calendar_added_in_settings_stays_listed_whatever_a_hand_writes() {
        let many = |folder: &str| (0..MAX_LIST_ENTRIES + 20).map(|i| format!("/srv/{folder}/{i}.ics\n")).collect::<String>();
        let listed = of_linux(&many("team"), "https://calendar.example.org/a.ics\n");
        assert_eq!(listed.iter().filter(|l| l.by_hand).count(), MAX_LIST_ENTRIES, "the hand's list is cut where it always was");
        let last = listed.last().unwrap();
        assert_eq!((last.by_hand, last.label.as_deref()), (false, Some("calendar.example.org")));
        assert_eq!(of_linux(&many("team"), &many("added")).len(), 2 * MAX_LIST_ENTRIES);
    }

    #[test]
    fn the_two_lists_of_linux_are_one_and_a_calendar_in_both_is_that_of_settings() {
        let by_hand = "\u{feff}# mine\n/srv/agendas/team.ics\nwebcal://calendar.example.org/a.ics\n";
        let added = "https://calendar.example.org/a.ics\nhttps://calendar.example.org/b.ics\nhttps://u:p@calendar.example.org/c.ics\n";
        let listed = of_linux(by_hand, added);
        assert_eq!(listed.iter().map(|l| l.by_hand).collect::<Vec<_>>(), [true, false, false, false]);
        // What Settings refuses is not fetched from its list either.
        assert_eq!(listed[3].entry, Err(Refusal::Credentials));
    }

    #[test]
    fn a_link_that_leaves_the_computer_is_not_followed() {
        let link = |p: &str| {
            Ok(match p {
                r"C:\agendas\share" => Some(r"\\server\share".to_owned()),
                r"C:\agendas\unc" => Some(r"\\?\UNC\server\share".to_owned()),
                r"C:\agendas\here" => Some(r"\\?\D:\real".to_owned()),
                r"C:\agendas\near" => Some(r"..\other".to_owned()),
                r"C:\agendas\loop" => Some(r"C:\agendas\loop".to_owned()),
                _ => None,
            })
        };
        let remote = |drive: &str| if drive == r"Z:\" { Drive::Refused } else { Drive::Local };
        for path in [r"C:\agendas\share\a.ics", r"C:\agendas\unc\a.ics", r"C:\agendas\loop\a.ics", r"Z:\team.ics"] {
            assert_eq!(follow_links(path, link, remote), Err(Refusal::NotLocal), "{path}");
        }
        assert_eq!(follow_links(r"C:\agendas\here\a.ics", link, remote), Ok(Some(r"D:\real\a.ics".into())));
        assert_eq!(follow_links("C:/agendas/near/a.ics", link, remote), Ok(Some(r"C:\other\a.ics".into())));
        assert_eq!(follow_links(r"C:\x\..\agendas\.\a.ics", link, remote), Ok(Some(r"C:\agendas\a.ics".into())));
    }

    #[test]
    fn only_a_drive_of_this_computer_is_read_and_one_that_is_not_there_is_not_refused() {
        use Drive::{Absent, Local, Refused};
        assert_eq!((0..8).map(drive_of).collect::<Vec<_>>(), [Refused, Absent, Local, Local, Refused, Local, Local, Refused]);
        let looked = std::cell::Cell::new(false);
        let link = |_: &str| {
            looked.set(true);
            Ok(None)
        };
        assert_eq!(follow_links(r"E:\agendas\a.ics", link, |_| Absent), Ok(None));
        assert!(!looked.get());
        assert_eq!(follow_links(r"E:\agendas\a.ics", link, |_| Refused), Err(Refusal::NotLocal));
    }

    #[test]
    fn a_step_that_cannot_be_looked_at_is_refused_and_one_that_is_not_there_is_not() {
        use std::io::ErrorKind;
        let no_target = || Err(ErrorKind::PermissionDenied.into());
        assert_eq!(link_at(Err(ErrorKind::PermissionDenied.into()), no_target), Err(Refusal::NotLocal));
        assert_eq!(link_at(Ok(true), no_target), Err(Refusal::NotLocal));
        assert_eq!(link_at(Err(ErrorKind::NotFound.into()), no_target), Ok(None));
        assert_eq!(link_at(Ok(false), no_target), Ok(None));
        assert_eq!(link_at(Ok(true), || Ok(PathBuf::from("D:"))), Ok(Some("D:".into())));
        let refused = |_: &str| Err(Refusal::NotLocal);
        assert_eq!(follow_links(r"C:\agendas\a.ics", refused, |_| Drive::Local), Err(Refusal::NotLocal));
    }
}
