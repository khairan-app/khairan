//! Live detection of the changes made in a linked folder while Khairan runs (another editor, a
//! `git pull`, a sync client). Every [`POLL_INTERVAL`] the heartbeat owner walks the folder of each
//! link that syncs, reading only names, sizes and modification times (no file opened, no database
//! connection held), and compares them with what the link's last pass left there ([`LinkPoll`],
//! kept in memory and read again from the link's rows after each pass).
//!
//! A file new or changed is read once it has settled: the same size and modification time on two
//! polls in a row, or a modification time more than [`SETTLE_AGE`] old. A file gone counts as
//! removed only when it is still gone [`DELETE_GRACE`] after it was first missed (an editor that
//! saves by deleting then writing, a `git checkout` in progress), and not while other files of the
//! folder are still changing (at most [`DELETE_MAX_WAIT`]). Then one pass of the link over those
//! files ([`Scope::Paths`]): the same reconcile as every other pass, with its guards.
//!
//! Polling, not file-system events: no new dependency, the same behaviour on macOS, Linux and
//! Windows, changes seen in network and cloud-synced folders where events are unreliable, no watch
//! limit, and the start-up check is needed anyway. Its cost is a walk of names and stats.

use super::disk;
use super::plan::{DiskStat, DiskView, Scope};
use crate::core::Core;
use crate::db::memo_sync::FileStat;
use crate::model::MemoSyncState;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::Instant;

/// How often the linked folders are walked.
pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(5);
/// The next poll waits at least this many times as long as the last one's walks took: a huge
/// folder or a slow disk is never walked back to back.
pub(crate) const POLL_COST_FACTOR: u32 = 10;
/// A file changed longer ago than this has settled (it is read at the first poll that sees it).
pub(crate) const SETTLE_AGE: Duration = Duration::from_secs(1);
/// A file gone counts as removed once it has been missing this long (seen gone on a later poll).
pub(crate) const DELETE_GRACE: Duration = Duration::from_secs(4);
/// Files of the folder still changing hold the removals back (a rename still being written), at
/// most this long.
pub(crate) const DELETE_MAX_WAIT: Duration = Duration::from_secs(30);

/// A file's size and modification time (nanoseconds).
type Stat = (u64, i64);

/// What the polls know of one link's folder.
#[derive(Debug, Default)]
pub(crate) struct LinkPoll {
    /// The files the link's rows hold, with their size and modification time at the last sync
    /// (`None`: unknown, read at the next change). `None`: to read again from the rows.
    index: Option<HashMap<String, Option<Stat>>>,
    /// Files a pass read and could not sync, as that pass saw them: not read again until they
    /// change.
    unsynced: HashMap<String, Stat>,
    /// Files new or changed, as the last poll saw them.
    changing: HashMap<String, Stat>,
    /// Files of the index missing, since when.
    gone: HashMap<String, Instant>,
}

/// What one poll of a link found.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Polled {
    /// Files settled or gone past their grace: the pass to run is about them. Sorted.
    pub ready: Vec<String>,
    /// Files gone and still within their grace (or held back by files still changing). Sorted.
    pub gone_later: Vec<String>,
    /// The folder is gone, or is not a folder any more.
    pub root_missing: bool,
}

/// Now, in nanoseconds since 1970, to tell how old a modification time is.
pub(crate) fn wall_ns() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
}

impl LinkPoll {
    /// Whether the index is to be read again from the link's rows.
    pub(crate) fn needs_index(&self) -> bool {
        self.index.is_none()
    }

    /// The index, from the link's rows: `(path, size, modification time)`.
    pub(crate) fn set_index(&mut self, rows: Vec<FileStat>) {
        let index: HashMap<String, Option<Stat>> = rows
            .into_iter()
            .map(|(path, size, mtime)| {
                let stat = match (size.and_then(|s| u64::try_from(s).ok()), mtime) {
                    (Some(s), Some(m)) => Some((s, m)),
                    _ => None,
                };
                (path, stat)
            })
            .collect();
        self.gone.retain(|p, _| index.contains_key(p));
        self.index = Some(index);
    }

    /// Compares the walk `view` with what the link's last pass left, at `now` (`wall_ns`: the
    /// same moment in nanoseconds since 1970, for modification times).
    pub(crate) fn poll(&mut self, view: &DiskView, now: Instant, wall_ns: i64) -> Polled {
        let mut out = Polled::default();
        if view.root_missing {
            out.root_missing = true;
            self.changing.clear();
            return out;
        }
        let empty = HashMap::new();
        let index = self.index.as_ref().unwrap_or(&empty);
        let settle_age = i64::try_from(SETTLE_AGE.as_nanos()).unwrap_or(i64::MAX);
        let mut seen: HashSet<&str> = HashSet::with_capacity(view.stats.len());
        let mut changing: HashMap<String, Stat> = HashMap::new();
        let mut unsettled = false;
        for st in &view.stats {
            let path = st.rel_path.as_str();
            let stat = (st.size, st.mtime_ns);
            seen.insert(path);
            if let Some(left) = self.unsynced.get(path) {
                if *left == stat {
                    continue;
                }
                self.unsynced.remove(path);
            }
            if index.get(path).copied().flatten() == Some(stat) {
                continue;
            }
            // New, or changed since the last sync (or back after it was missed).
            self.gone.remove(path);
            let settled = self.changing.get(path) == Some(&stat) || wall_ns.saturating_sub(st.mtime_ns) > settle_age;
            changing.insert(path.to_string(), stat);
            if settled {
                out.ready.push(path.to_string());
            } else {
                unsettled = true;
            }
        }
        self.changing = changing;
        self.unsynced.retain(|p, _| seen.contains(p.as_str()));
        // A walk that did not see everything never counts a file gone.
        if view.complete {
            for path in index.keys().filter(|p| !seen.contains(p.as_str())) {
                let first = *self.gone.entry(path.clone()).or_insert(now);
                let waited = now.saturating_duration_since(first);
                if waited >= DELETE_GRACE && (!unsettled || waited >= DELETE_MAX_WAIT) {
                    out.ready.push(path.clone());
                } else {
                    out.gone_later.push(path.clone());
                }
            }
        }
        self.gone.retain(|p, _| index.contains_key(p) && !seen.contains(p.as_str()));
        out.ready.sort();
        out.gone_later.sort();
        out
    }
}

/// What the polls know of every link.
#[derive(Debug, Default)]
pub(crate) struct Polls {
    links: HashMap<i64, LinkPoll>,
}

impl Polls {
    /// A pass of the link `link` ran: every link's index is read again from its rows before the
    /// next poll (a pass writes, moves and removes files, of another link too when a note changed
    /// link), and the files it could not sync (`unsynced`) are not read again until they change.
    pub(crate) fn passed(&mut self, link: i64, unsynced: &[DiskStat]) {
        for l in self.links.values_mut() {
            l.index = None;
        }
        let l = self.links.entry(link).or_default();
        for st in unsynced {
            l.unsynced.insert(st.rel_path.clone(), (st.size, st.mtime_ns));
        }
    }

    pub(crate) fn link(&mut self, link: i64) -> &mut LinkPoll {
        self.links.entry(link).or_default()
    }

    /// The link `link` is not polled (paused, missing, gone): what was known of it is dropped.
    pub(crate) fn forget(&mut self, link: i64) {
        self.links.remove(&link);
    }

    /// Only the links `ids` are kept.
    pub(crate) fn retain(&mut self, ids: &HashSet<i64>) {
        self.links.retain(|id, _| ids.contains(id));
    }
}

/// One poll of every link that syncs, at `now` (`wall_ns`: the same moment in nanoseconds since
/// 1970) (blocking: it walks folders, then runs a pass of
/// each link where files changed). A link paused or not synced yet is not walked; a missing one
/// only has its folder looked for, and gets a full pass once it is back. Returns how long the
/// walks took and how many files the passes were about.
pub(crate) fn poll_links(core: &Core, now: Instant, wall_ns: i64) -> (Duration, usize) {
    let inner = &core.inner;
    let links = match inner.db.sync_links() {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("notes sync: links not read for the poll: {e:#}");
            return (Duration::ZERO, 0);
        }
    };
    let polls = &inner.memo_sync.polls;
    let ids: HashSet<i64> = links.iter().map(|l| l.id).collect();
    polls.lock().unwrap_or_else(|e| e.into_inner()).retain(&ids);
    let mut walked = Duration::ZERO;
    let mut files = 0;
    for link in &links {
        if inner.shutdown.is_cancelled() {
            break;
        }
        match link.state {
            MemoSyncState::Active | MemoSyncState::Syncing if link.last_sync_at.is_some() => {}
            MemoSyncState::Missing => {
                polls.lock().unwrap_or_else(|e| e.into_inner()).forget(link.id);
                if std::fs::symlink_metadata(&link.dir).is_ok_and(|m| m.is_dir()) && std::fs::read_dir(&link.dir).is_ok() {
                    inner.memo_sync.link_dirty(link.id);
                }
                continue;
            }
            // Paused (it waits for the user), or its first pass is still to come.
            _ => {
                polls.lock().unwrap_or_else(|e| e.into_inner()).forget(link.id);
                continue;
            }
        }
        // The index from the rows: a short read, before the walk.
        if polls.lock().unwrap_or_else(|e| e.into_inner()).link(link.id).needs_index() {
            match inner.db.sync_file_stats(link.id) {
                Ok(rows) => polls.lock().unwrap_or_else(|e| e.into_inner()).link(link.id).set_index(rows),
                Err(e) => {
                    tracing::warn!(link = link.id, "notes sync: files not read for the poll: {e:#}");
                    continue;
                }
            }
        }
        // The folder: names and stats only, no connection held.
        let started = std::time::Instant::now();
        let view = disk::walk(Path::new(&link.dir));
        walked += started.elapsed();
        let polled = polls.lock().unwrap_or_else(|e| e.into_inner()).link(link.id).poll(&view, now, wall_ns);
        if polled.root_missing {
            // A full pass tells the user and pauses the link as missing.
            inner.memo_sync.link_dirty(link.id);
            continue;
        }
        if polled.ready.is_empty() {
            continue;
        }
        files += polled.ready.len();
        let scope = Scope::Paths { paths: polled.ready, gone_later: polled.gone_later };
        if let Err(e) = core.reconcile_link(link.id, &scope) {
            tracing::warn!(link = link.id, "notes sync: {e:#}");
        }
    }
    (walked, files)
}
