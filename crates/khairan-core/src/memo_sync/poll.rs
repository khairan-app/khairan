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

use super::attachments;
use super::disk;
use super::embeds;
use super::plan::{DiskStat, DiskView, Scope};
use crate::core::Core;
use crate::db::embeds::EmbedRow;
use crate::db::memo_sync::FileStat;
use crate::db::memo_sync_attachments::CopyRow;
use crate::model::MemoSyncState;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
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
/// A file a pass was about and left as it was (unreadable for a moment, too large, out of the
/// link's notes) is not passed again before it changes, or before this long.
pub(crate) const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);
/// Notes trashed because their file disappeared count for the mass-deletion guard this long: a
/// removal trickling over many polls counts as one.
pub(crate) const TRASH_WINDOW: Duration = Duration::from_secs(10 * 60);

/// A file's size and modification time (nanoseconds).
type Stat = (u64, i64);

/// What the polls know of one link's folder.
#[derive(Debug, Default)]
pub(crate) struct LinkPoll {
    /// The files the link's rows hold, with their size and modification time at the last sync
    /// (`None`: unknown, read at the next change). `None`: to read again from the rows.
    index: Option<HashMap<String, Option<Stat>>>,
    /// The files the link's notes embed, and what was read of them, read with the index.
    embeds: Vec<EmbedRow>,
    /// The copies of the notes' attachments, read with the index.
    copies: Vec<CopyRow>,
    /// Files a pass was about and left as they were, as it saw them, and since when: not passed
    /// again until they change, or [`RETRY_AFTER`].
    unsynced: HashMap<String, (Stat, Instant)>,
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
    /// The folder is gone, is not a folder any more, or holds none of its Markdown files (an
    /// empty mount point): a full pass tells.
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

    /// The files the link's notes embed ([`embeds::due`]).
    pub(crate) fn set_embeds(&mut self, rows: Vec<EmbedRow>) {
        self.embeds = rows;
    }

    /// The copies of the attachments the folder holds ([`attachments::due`]).
    pub(crate) fn set_copies(&mut self, rows: Vec<CopyRow>) {
        self.copies = rows;
    }

    /// The names the walk is to look for, for these embeds and copies.
    fn embedded_names(&self) -> HashSet<String> {
        let mut names = embeds::names(&self.embeds);
        names.extend(attachments::names(&self.copies));
        names
    }

    /// How many files the notes embed, or copies of their attachments, are new or changed in `view`, and settled (`wall_ns`: now): one
    /// still being written waits for a later poll. Nothing without an index, as [`LinkPoll::poll`].
    fn embeds_due(&self, view: &DiskView, wall_ns: i64) -> usize {
        if self.index.is_none() {
            return 0;
        }
        let settle_age = u64::try_from(SETTLE_AGE.as_nanos()).unwrap_or(u64::MAX);
        let settled = |st: &DiskStat| wall_ns.abs_diff(st.mtime_ns) > settle_age;
        embeds::due(&self.embeds, view, false).values().filter(|(st, _)| settled(st)).count()
            + attachments::due(&self.copies, view, false).values().filter(|(st, _)| settled(st)).count()
    }

    /// Compares the walk `view` with what the link's last pass left, at `now` (`wall_ns`: the
    /// same moment in nanoseconds since 1970, for modification times). Without an index (a pass
    /// just ran, in this thread or another), nothing: the next poll reads it again first.
    pub(crate) fn poll(&mut self, view: &DiskView, now: Instant, wall_ns: i64) -> Polled {
        let mut out = Polled::default();
        if view.root_missing {
            out.root_missing = true;
            self.changing.clear();
            return out;
        }
        let Some(index) = self.index.as_ref() else { return out };
        if view.complete && view.stats.is_empty() && !index.is_empty() {
            // Not one Markdown file left: a drive not mounted far more often than a removal of
            // everything. Nothing is counted gone.
            out.root_missing = true;
            self.changing.clear();
            return out;
        }
        let settle_age = i64::try_from(SETTLE_AGE.as_nanos()).unwrap_or(i64::MAX);
        let mut seen: HashSet<&str> = HashSet::with_capacity(view.stats.len());
        let mut changing: HashMap<String, Stat> = HashMap::new();
        let mut unsettled = false;
        for st in &view.stats {
            let path = st.rel_path.as_str();
            let stat = (st.size, st.mtime_ns);
            seen.insert(path);
            if let Some((left, since)) = self.unsynced.get(path) {
                if *left == stat && now.saturating_duration_since(*since) < RETRY_AFTER {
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

    /// A pass was about the files `ready` of the walk `view`: those still there are not passed
    /// again before they change (or [`RETRY_AFTER`]), whatever the pass made of them. A file it
    /// synced is in the index again, one it could not sync or left alone waits.
    pub(crate) fn tried(&mut self, ready: &[String], view: &DiskView, now: Instant) {
        let ready: HashSet<&str> = ready.iter().map(String::as_str).collect();
        for st in view.stats.iter().filter(|st| ready.contains(st.rel_path.as_str())) {
            self.unsynced.insert(st.rel_path.clone(), ((st.size, st.mtime_ns), now));
        }
    }
}

/// What the polls know of every link.
#[derive(Debug, Default)]
pub(crate) struct Polls {
    links: HashMap<i64, LinkPoll>,
    /// Per link, the notes trashed lately because their file disappeared: when, how many.
    trashed: HashMap<i64, Vec<(Instant, usize)>>,
    /// Per missing link, a digest of what its folder held at the last look: a full pass is asked
    /// only when it changed.
    missing: HashMap<i64, u64>,
}

impl Polls {
    /// A pass of the link `link` ran at `now`: every link's index is read again from its rows
    /// before the next poll (a pass writes, moves and removes files, of another link too when a
    /// note changed link), and the files it could not sync (`unsynced`) wait.
    pub(crate) fn passed(&mut self, link: i64, unsynced: &[DiskStat], now: Instant) {
        for l in self.links.values_mut() {
            l.index = None;
        }
        let l = self.links.entry(link).or_default();
        for st in unsynced {
            l.unsynced.insert(st.rel_path.clone(), ((st.size, st.mtime_ns), now));
        }
    }

    pub(crate) fn link(&mut self, link: i64) -> &mut LinkPoll {
        self.links.entry(link).or_default()
    }

    /// The link `link` is not polled (paused, missing): what was known of its folder is dropped.
    pub(crate) fn forget(&mut self, link: i64) {
        self.links.remove(&link);
    }

    /// Only the links `ids` are kept.
    pub(crate) fn retain(&mut self, ids: &HashSet<i64>) {
        self.links.retain(|id, _| ids.contains(id));
        self.trashed.retain(|id, _| ids.contains(id));
        self.missing.retain(|id, _| ids.contains(id));
    }

    /// The link's pass at `now` trashed `n` notes whose file disappeared.
    pub(crate) fn record_trashes(&mut self, link: i64, n: usize, now: Instant) {
        if n > 0 {
            self.trashed.entry(link).or_default().push((now, n));
        }
    }

    /// Notes the link trashed within [`TRASH_WINDOW`] before `now`.
    pub(crate) fn recent_trashes(&mut self, link: i64, now: Instant) -> usize {
        let Some(list) = self.trashed.get_mut(&link) else { return 0 };
        list.retain(|(at, _)| now.saturating_duration_since(*at) < TRASH_WINDOW);
        list.iter().map(|(_, n)| n).sum()
    }

    /// The user chose what to do with the files gone: earlier trashes count no more.
    pub(crate) fn reset_trashes(&mut self, link: i64) {
        self.trashed.remove(&link);
    }

    /// Whether the folder of the missing link `link` holds something else than at the last look
    /// (`digest`).
    fn missing_changed(&mut self, link: i64, digest: u64) -> bool {
        self.missing.insert(link, digest) != Some(digest)
    }
}

/// A digest of the names, sizes and modification times a walk saw.
fn digest(view: &DiskView) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for st in &view.stats {
        (&st.rel_path, st.size, st.mtime_ns).hash(&mut h);
    }
    h.finish()
}

/// What a poll goes by: the instant (for the grace of deletions) and the same moment in
/// nanoseconds since 1970 (for modification times), taken for each link just before its walk.
pub(crate) type Clock<'a> = &'a dyn Fn() -> (Instant, i64);

/// One poll of every link that syncs (blocking: it walks folders, then runs a pass of each link
/// where files changed). A link paused or not synced yet is not walked; a missing one is looked at
/// only when its folder is there, and gets a full pass when what it holds changed. Returns how
/// long the walks took and how many files the passes were about.
pub(crate) fn poll_links(core: &Core, clock: Clock<'_>) -> (Duration, usize) {
    let inner = &core.inner;
    let links = match inner.db.sync_links() {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("notes sync: links not read for the poll: {e:#}");
            return (Duration::ZERO, 0);
        }
    };
    let polls = &inner.memo_sync.polls;
    let lock = || polls.lock().unwrap_or_else(|e| e.into_inner());
    let ids: HashSet<i64> = links.iter().map(|l| l.id).collect();
    lock().retain(&ids);
    let mut walked = Duration::ZERO;
    let mut files = 0;
    for link in &links {
        if inner.shutdown.is_cancelled() {
            break;
        }
        match link.state {
            MemoSyncState::Active | MemoSyncState::Syncing if link.last_sync_at.is_some() => {}
            MemoSyncState::Missing => {
                lock().forget(link.id);
                let dir = Path::new(&link.dir);
                if !(std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) && std::fs::read_dir(dir).is_ok()) {
                    continue;
                }
                let started = std::time::Instant::now();
                let view = disk::walk(dir);
                walked += started.elapsed();
                if !view.root_missing && lock().missing_changed(link.id, digest(&view)) {
                    inner.memo_sync.link_dirty(link.id);
                }
                continue;
            }
            // Paused (it waits for the user), or its first pass is still to come.
            _ => {
                lock().forget(link.id);
                continue;
            }
        }
        lock().missing.remove(&link.id);
        // The index from the rows: a short read, before the walk.
        if lock().link(link.id).needs_index() {
            let read = inner
                .db
                .sync_file_stats(link.id)
                .and_then(|rows| Ok((rows, inner.db.link_embeds(link.id)?, inner.db.attachment_copies(link.id)?)));
            match read {
                Ok((rows, embeds, copies)) => {
                    let mut polls = lock();
                    polls.link(link.id).set_index(rows);
                    polls.link(link.id).set_embeds(embeds);
                    polls.link(link.id).set_copies(copies);
                }
                Err(e) => {
                    tracing::warn!(link = link.id, "notes sync: files not read for the poll: {e:#}");
                    continue;
                }
            }
        }
        // The folder: names and stats only, no connection held.
        let embedded = lock().link(link.id).embedded_names();
        let (now, wall) = clock();
        let started = std::time::Instant::now();
        let view = disk::walk_for(Path::new(&link.dir), &embedded);
        walked += started.elapsed();
        let polled = lock().link(link.id).poll(&view, now, wall);
        if polled.root_missing {
            // A full pass tells the user and pauses the link as missing.
            inner.memo_sync.link_dirty(link.id);
            continue;
        }
        let embeds = lock().link(link.id).embeds_due(&view, wall);
        if polled.ready.is_empty() && embeds == 0 {
            continue;
        }
        files += polled.ready.len() + embeds;
        let ready = polled.ready.clone();
        let scope = Scope::Paths { paths: polled.ready, gone_later: polled.gone_later };
        match core.reconcile_link(link.id, &scope) {
            Ok(r) if r.needs_full => inner.memo_sync.link_dirty(link.id),
            Ok(_) => {}
            Err(e) => tracing::warn!(link = link.id, "notes sync: {e:#}"),
        }
        lock().link(link.id).tried(&ready, &view, now);
    }
    (walked, files)
}
