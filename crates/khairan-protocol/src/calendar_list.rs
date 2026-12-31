//! `calendars.txt`, the list of `.ics` files and `https://` addresses that the Linux and Windows sidecars read, and what the
//! core accepts to write in it (docs/contracts.md §9).
//!
//! A private calendar address is a secret: nothing here gives it back in a message, and [`entry_id`] names an entry without
//! revealing it.
//!
//! A file must be on this computer: merely opening `\\server\share\team.ics` sends the user's Windows identity to the server
//! ([`check`] reads the path, [`local_file`] follows its links).

use std::path::PathBuf;

use sha2::{Digest, Sha256};

/// Largest `calendars.txt` read, in bytes. A larger one is left out.
pub const MAX_LIST_BYTES: u64 = 64 * 1024;
/// Most entries read from `calendars.txt`: the first ones are kept.
pub const MAX_LIST_ENTRIES: usize = 100;
/// Longest entry accepted.
pub const MAX_ENTRY_CHARS: usize = 2048;

/// The entries of a `calendars.txt`: one per line, trimmed, without blank lines and `#` comments, not cut at
/// [`MAX_LIST_ENTRIES`].
pub fn entries(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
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

/// The computer an address names (never its user name, path or query), when `entry` is an address.
pub fn host(entry: &str) -> Option<&str> {
    let (scheme, rest) = entry.trim().split_once("://")?;
    if !["https", "webcal", "http"].iter().any(|s| scheme.eq_ignore_ascii_case(s)) {
        return None;
    }
    let name = authority(rest.split('\\').next().unwrap_or_default()).rsplit('@').next().unwrap_or_default();
    (!name.is_empty() && !name.contains(char::is_whitespace)).then_some(name)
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
        assert_eq!(host(r"C:\agendas\team.ics"), None);
        assert_eq!(host("ftp://calendar.example.org/a"), None);
        assert_eq!(file_name(r"C:\agendas\team.ics", WIN), "team.ics");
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
