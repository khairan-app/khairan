//! What the agent CLIs keep of a meeting's runs in their own session history, and how it is
//! removed when the meeting is deleted (`AgentAdapter::forget_sessions`).
//!
//! Best effort and conservative: an adapter only removes, inside its CLI's own session folder,
//! regular files that are unambiguously one of these runs (the session id Khairan recorded, or the
//! run folder the CLI itself recorded as its working directory). Symbolic links are neither
//! followed nor removed. What stays is logged, and told when everything is deleted ([`Forgotten`]):
//! deleting a meeting does not depend on it.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// A run folder whose agent sessions are forgotten.
#[derive(Debug, Clone)]
pub(crate) struct RunTrace {
    /// The run folder (`runs/<meeting>`), still on disk: its resolved path is read too.
    pub run_dir: PathBuf,
    /// Session Khairan recorded for it: agent id, session id.
    pub session: Option<(String, String)>,
}

impl RunTrace {
    pub(crate) fn new(run_dir: PathBuf, provider: Option<&str>, session_id: Option<&str>) -> RunTrace {
        let session = provider.zip(session_id).map(|(p, s)| (p.to_string(), s.to_string()));
        RunTrace { run_dir, session }
    }

    /// The recorded session id, when it was made by `agent` and can only name a file (never a
    /// path).
    pub(crate) fn session_of(&self, agent: &str) -> Option<&str> {
        self.session.as_ref().filter(|(p, s)| p == agent && valid_session_id(s)).map(|(_, s)| s.as_str())
    }

    /// Paths of the run folder an agent may have recorded as its working directory: as given,
    /// and resolved (symbolic links in a parent folder).
    pub(crate) fn dir_forms(&self) -> Vec<String> {
        let mut v: Vec<String> = self.run_dir.to_str().map(String::from).into_iter().collect();
        if let Some(real) = std::fs::canonicalize(&self.run_dir).ok().and_then(|p| p.to_str().map(String::from))
            && !v.contains(&real)
        {
            v.push(real);
        }
        v
    }
}

/// A session id that can only name a file, and never be read as an option once on an agent's
/// command line: 1 to 128 characters among `A-Z a-z 0-9 _ -`, starting with a letter or a digit.
pub(crate) fn valid_session_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// What became of the sessions of some runs.
#[derive(Debug, Default)]
pub(crate) struct Forgotten {
    /// How many were removed.
    pub removed: usize,
    /// The first file or folder that stays, and why.
    pub stays: Option<(PathBuf, std::io::Error)>,
}

impl Forgotten {
    /// Removes the session kept in `file`, then the `folder` that goes with it, never a link (those met inside are not followed
    /// either). One that resists does not keep the others.
    pub(crate) fn forget(&mut self, file: &Path, folder: Option<&Path>) {
        let found = |path: &Path| std::fs::symlink_metadata(path).ok();
        if !found(file).is_some_and(|m| m.is_file()) {
            return;
        }
        // What is held for a moment only is waited for once: there may be hundreds of sessions.
        let removed = if self.stays.is_none() { crate::paths::remove_file(file) } else { std::fs::remove_file(file) };
        if let Err(e) = crate::paths::gone(removed) {
            return self.keep(file, e);
        }
        self.removed += 1;
        if let Some(folder) = folder.filter(|folder| found(folder).is_some_and(|m| m.is_dir()))
            && let Err(e) = crate::paths::remove_folder(folder)
        {
            self.keep(folder, e);
        }
    }

    fn keep(&mut self, path: &Path, e: std::io::Error) {
        tracing::warn!("agent session not removed ({}): {e}", path.display());
        self.stays.get_or_insert((path.to_path_buf(), e));
    }
}

/// Entries of `dir` that are themselves directories (links skipped), or files when `files`.
pub(crate) fn entries(dir: &Path, files: bool) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| if files { t.is_file() } else { t.is_dir() }))
        .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
        .collect()
}

/// The first JSON lines of a session file (at most `max_lines`, within the first 4 MiB).
pub(crate) fn first_json_lines(path: &Path, max_lines: usize) -> Vec<serde_json::Value> {
    let Ok(f) = std::fs::File::open(path) else { return vec![] };
    BufReader::new(f.take(4 << 20))
        .lines()
        .take(max_lines)
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_str(l.trim()).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_id_never_names_a_path() {
        for bad in ["", "..", "../x", "a/b", "a\\b", "x.jsonl", "a b", "-x", "--resume", "_x", &"a".repeat(129)] {
            assert!(!valid_session_id(bad), "{bad:?}");
        }
        assert!(valid_session_id("0b6f4c1e-9d2a-4f7e-8c3b-5a1d2e3f4a5b"));
        let t = RunTrace::new(PathBuf::from("/r"), Some("codex"), Some("../x"));
        assert_eq!(t.session_of("codex"), None);
        let t = RunTrace::new(PathBuf::from("/r"), Some("codex"), Some("abc"));
        assert_eq!(t.session_of("codex"), Some("abc"));
        assert_eq!(t.session_of("claude-code"), None, "made by another agent");
    }

    #[cfg(unix)]
    #[test]
    fn links_are_never_removed_nor_followed() {
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("target.jsonl");
        std::fs::write(&target, "x").unwrap();
        let link = d.path().join("link.jsonl");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let mut forgotten = Forgotten::default();
        forgotten.forget(&link, None);
        assert!(link.exists() && target.exists());
        // A session whose folder is a link: it goes alone.
        let (session, kept) = (d.path().join("session.jsonl"), d.path().join("kept"));
        std::fs::write(&session, "x").unwrap();
        std::fs::create_dir(&kept).unwrap();
        let folder = d.path().join("session");
        std::os::unix::fs::symlink(&kept, &folder).unwrap();
        forgotten.forget(&session, Some(&folder));
        assert!(!session.exists() && folder.exists() && kept.exists());
        assert!(forgotten.removed == 1 && forgotten.stays.is_none());
        assert!(entries(d.path(), true).iter().all(|(n, _)| n != "link.jsonl"));
    }
}
