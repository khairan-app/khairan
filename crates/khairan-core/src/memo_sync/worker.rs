//! The background loop of the links: a saved note is written to its file a little after the last
//! save (never at each keystroke), every link is checked in full a few seconds after the start,
//! and once more when something changed many notes at once; in between, the folders are polled
//! for the changes made on disk (`poll`). Only the heartbeat owner (the app or `khairan serve`)
//! syncs: a second core or the CLI leaves the folders alone.

use super::plan::Scope;
use super::poll::{POLL_COST_FACTOR, POLL_INTERVAL, Polls, poll_links, wall_ns};
use super::renames::RENAME_SETTLED;
use crate::core::{Core, Inner};
use crate::events::CoreEvent;
use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::Instant;

/// A saved note is written this long after its last save…
pub(crate) const WRITE_DEBOUNCE: Duration = Duration::from_secs(2);
/// …and at the latest this long after its first save not written yet (continuous typing).
pub(crate) const WRITE_MAX_DELAY: Duration = Duration::from_secs(10);
/// Wait after the start before the full check of every link.
pub(crate) const STARTUP_DELAY: Duration = Duration::from_secs(3);
/// While another process owns the heartbeat, or this computer waits for word of the user's others, how often it looks again.
const WAIT_RETRY: Duration = Duration::from_secs(2);

/// What the loop has to sync: notes saved and not written yet, links to check in full.
#[derive(Debug, Default)]
pub(crate) struct SyncQueue {
    /// Per note: its first and its last save not written yet.
    notes: Mutex<HashMap<i64, (Instant, Instant)>>,
    /// Links to check in full.
    all: Mutex<HashSet<i64>>,
    /// Every link to check in full, after changes to many notes at once: the first and the last
    /// of them (a burst makes one full pass, [`WRITE_DEBOUNCE`] after the last).
    every: Mutex<Option<(Instant, Instant)>>,
    /// Every link to check in full now (the start, events missed).
    every_now: AtomicBool,
    /// Changes to many notes the sync made itself, not seen by the loop yet: they start no pass.
    own: Mutex<usize>,
    /// What the polls know of each link's folder.
    pub(crate) polls: Mutex<Polls>,
    /// Per link, the lock its passes hold.
    pass_locks: Mutex<HashMap<i64, Arc<Mutex<()>>>>,
    /// Links whose last pass failed outright: no word of it is in the link.
    failed: Mutex<HashSet<i64>>,
    /// Full passes run (tests).
    #[cfg(test)]
    pub(crate) full_passes: std::sync::atomic::AtomicUsize,
    pub(crate) wake: Notify,
}

impl SyncQueue {
    /// The note `id` was saved.
    pub(crate) fn note_changed(&self, id: i64) {
        let now = Instant::now();
        self.notes.lock().unwrap_or_else(|e| e.into_inner()).entry(id).and_modify(|(_, last)| *last = now).or_insert((now, now));
        self.wake.notify_one();
    }

    /// The link `link_id` is to be checked in full (linked, resumed, a file of it gone).
    pub(crate) fn link_dirty(&self, link_id: i64) {
        self.all.lock().unwrap_or_else(|e| e.into_inner()).insert(link_id);
        self.wake.notify_one();
    }

    /// Many notes changed at once (a project made confidential, merged or deleted…): every link
    /// is checked in full once the burst is over.
    pub(crate) fn all_dirty(&self) {
        let now = Instant::now();
        let mut every = self.every.lock().unwrap_or_else(|e| e.into_inner());
        *every = Some(every.map_or((now, now), |(first, _)| (first, now)));
        drop(every);
        self.wake.notify_one();
    }

    /// Every link is to be checked in full now.
    fn all_dirty_now(&self) {
        self.every_now.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// The sync is about to tell that it changed many notes: that change starts no pass.
    pub(crate) fn own_change(&self) {
        *self.own.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    }

    /// When the next work is due: a note [`WRITE_DEBOUNCE`] after its last save or
    /// [`WRITE_MAX_DELAY`] after its first, the full passes after many changes likewise; now for
    /// a link to check in full.
    fn next_due(&self) -> Option<Instant> {
        if self.every_now.load(Ordering::SeqCst) || !self.all.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
            return Some(Instant::now());
        }
        let due = |(first, last): (Instant, Instant)| (last + WRITE_DEBOUNCE).min(first + WRITE_MAX_DELAY);
        let every = self.every.lock().unwrap_or_else(|e| e.into_inner()).map(due);
        let notes = self.notes.lock().unwrap_or_else(|e| e.into_inner());
        notes.values().copied().map(due).chain(every).min()
    }

    /// Takes the work due at `now` (all of it when `flush`): the notes, the links to check in
    /// full, and whether every link is.
    fn take_due(&self, now: Instant, flush: bool) -> (Vec<i64>, HashSet<i64>, bool) {
        let is_due = |first: Instant, last: Instant| flush || now >= last + WRITE_DEBOUNCE || now >= first + WRITE_MAX_DELAY;
        let mut notes = self.notes.lock().unwrap_or_else(|e| e.into_inner());
        let due: Vec<i64> = notes.iter().filter(|(_, (first, last))| is_due(*first, *last)).map(|(id, _)| *id).collect();
        for id in &due {
            notes.remove(id);
        }
        drop(notes);
        let links = std::mem::take(&mut *self.all.lock().unwrap_or_else(|e| e.into_inner()));
        let mut every = self.every.lock().unwrap_or_else(|e| e.into_inner());
        let every_due = every.is_some_and(|(first, last)| is_due(first, last));
        if every_due {
            *every = None;
        }
        drop(every);
        (due, links, self.every_now.swap(false, Ordering::SeqCst) || every_due)
    }

    fn on_event(&self, e: &CoreEvent) {
        // Only notes matter: a meeting or a project made confidential, merged or deleted that
        // changes notes says so with `steno://memos` (several notes).
        if let CoreEvent::Memos(c) = e {
            match c.id {
                Some(id) => self.note_changed(id),
                None if self.take_own() => {}
                None => self.all_dirty(),
            }
        }
    }

    /// Counts a full pass (tests).
    #[cfg(test)]
    fn count_full_pass(&self) {
        self.full_passes.fetch_add(1, Ordering::SeqCst);
    }

    #[cfg(not(test))]
    fn count_full_pass(&self) {}

    /// A pass of the link `link` ran (`unsynced`: the files it could not sync): the polls read
    /// what the links' rows hold again before comparing the folders with it.
    pub(crate) fn passed(&self, link: i64, unsynced: &[super::plan::DiskStat]) {
        self.polls.lock().unwrap_or_else(|e| e.into_inner()).passed(link, unsynced, Instant::now());
    }

    /// The link's pass trashed `n` notes whose file disappeared.
    pub(crate) fn record_trashes(&self, link: i64, n: usize) {
        self.polls.lock().unwrap_or_else(|e| e.into_inner()).record_trashes(link, n, Instant::now());
    }

    /// Notes the link trashed lately because their file disappeared.
    pub(crate) fn recent_trashes(&self, link: i64) -> usize {
        self.polls.lock().unwrap_or_else(|e| e.into_inner()).recent_trashes(link, Instant::now())
    }

    /// The user chose what to do with the link's files gone: earlier trashes count no more.
    pub(crate) fn reset_trashes(&self, link: i64) {
        self.polls.lock().unwrap_or_else(|e| e.into_inner()).reset_trashes(link);
    }

    /// The pass of the link `link` failed: the next one looks at everything.
    pub(crate) fn pass_failed(&self, link: i64) {
        self.failed.lock().unwrap_or_else(|e| e.into_inner()).insert(link);
    }

    /// The link `link` had a pass that ran to its end.
    pub(crate) fn pass_succeeded(&self, link: i64) {
        self.failed.lock().unwrap_or_else(|e| e.into_inner()).remove(&link);
    }

    /// Whether the last pass of the link `link` failed.
    pub(crate) fn had_failed(&self, link: i64) -> bool {
        self.failed.lock().unwrap_or_else(|e| e.into_inner()).contains(&link)
    }

    /// The lock a pass of the link `link` holds: two passes of one link never run at once (the
    /// background loop's and a resume asked by the user, say).
    pub(crate) fn pass_lock(&self, link: i64) -> Arc<Mutex<()>> {
        self.pass_locks.lock().unwrap_or_else(|e| e.into_inner()).entry(link).or_default().clone()
    }

    /// Whether a change to many notes is the sync's own (then counted as seen).
    fn take_own(&self) -> bool {
        let mut own = self.own.lock().unwrap_or_else(|e| e.into_inner());
        let mine = *own > 0;
        *own = own.saturating_sub(1);
        mine
    }

    /// Events were missed: whatever they were, every link is checked now.
    fn lagged(&self) {
        *self.own.lock().unwrap_or_else(|e| e.into_inner()) = 0;
        self.all_dirty_now();
    }
}

/// One round of passes: every link due in full over all of it, the links of the due notes over
/// those notes. Returns the links a pass of some notes asks a full pass for. What a full pass
/// leaves to the next one is done at once, and what that one leaves waits: never one after the
/// other, whatever keeps changing.
fn run_passes(core: &Core, notes: &[i64], links: &HashSet<i64>, every: bool) -> Vec<i64> {
    let db = &core.inner.db;
    let full: Vec<i64> = if every {
        match db.sync_links() {
            Ok(all) => all.into_iter().map(|l| l.id).collect(),
            Err(e) => {
                tracing::warn!("notes sync: links not read: {e:#}");
                return Vec::new();
            }
        }
    } else {
        let mut v: Vec<i64> = links.iter().copied().collect();
        v.sort_unstable();
        v
    };
    for &link in &full {
        for _ in 0..2 {
            core.inner.memo_sync.count_full_pass();
            match core.reconcile_link(link, &Scope::All) {
                Ok(r) if r.needs_full => {}
                Ok(_) => break,
                Err(e) => {
                    tracing::warn!(link, "notes sync: {e:#}");
                    break;
                }
            }
        }
    }
    if notes.is_empty() {
        return Vec::new();
    }
    let by_link = match db.sync_links_of_memos(notes) {
        Ok(m) => m,
        Err(e) => {
            tracing::warn!("notes sync: links of the saved notes not read: {e:#}");
            return Vec::new();
        }
    };
    let mut again = Vec::new();
    let mut by_link: Vec<(i64, Vec<i64>)> = by_link.into_iter().filter(|(l, _)| !full.contains(l)).collect();
    by_link.sort_unstable_by_key(|(l, _)| *l);
    for (link, ids) in by_link {
        match core.reconcile_link(link, &Scope::Notes(ids)) {
            Ok(r) if r.needs_full => again.push(link),
            Ok(_) => {}
            Err(e) => tracing::warn!(link, "notes sync: {e:#}"),
        }
    }
    again
}

/// Runs the due work off the async runtime (it reads and writes files).
async fn run_due(inner: &Arc<Inner>, flush: bool) {
    let (notes, links, every) = inner.memo_sync.take_due(Instant::now(), flush);
    if notes.is_empty() && links.is_empty() && !every {
        return;
    }
    let core = Core { inner: inner.clone() };
    match tokio::task::spawn_blocking(move || run_passes(&core, &notes, &links, every)).await {
        Ok(again) => {
            for link in again {
                inner.memo_sync.link_dirty(link);
            }
        }
        Err(e) => tracing::error!("notes sync interrupted: {e}"),
    }
}

/// Polls the linked folders off the async runtime (it walks them, then runs the passes of the
/// files changed), then has the wikilinks of the notes renamed follow. Returns when the next poll is due.
async fn poll_now(inner: &Arc<Inner>) -> Instant {
    let core = Core { inner: inner.clone() };
    let round = move || {
        let polled = poll_links(&core, &|| (Instant::now(), wall_ns()));
        core.settle_renames(RENAME_SETTLED);
        polled
    };
    match tokio::task::spawn_blocking(round).await {
        Ok((walked, _)) => Instant::now() + POLL_INTERVAL.max(walked * POLL_COST_FACTOR),
        Err(e) => {
            tracing::error!("notes sync poll interrupted: {e}");
            Instant::now() + POLL_INTERVAL
        }
    }
}

/// Whether no folder is touched yet. One of the user's other computers may keep it: that is not known before the end of the
/// first reading of the group, nor once this one was off or slept before it hears from them again.
async fn is_too_early(inner: &Arc<Inner>) -> bool {
    let inner = inner.clone();
    let look = move || -> Result<bool> {
        let Some(state) = inner.db.device_sync_state()? else { return Ok(false) };
        Ok(state.mode.is_first_reading() || inner.device_sync.is_catching_up())
    };
    match tokio::task::spawn_blocking(look).await {
        Ok(Ok(is_early)) => is_early,
        Ok(Err(e)) => {
            tracing::warn!("notes sync: not known whether the devices are in step: {e:#}");
            true
        }
        Err(e) => {
            tracing::error!("notes sync interrupted: {e}");
            true
        }
    }
}

/// Starts the loop (one tracked task). At the shutdown it writes the notes saved and not written
/// yet, then ends.
pub(crate) fn spawn(inner: Arc<Inner>) {
    let mut events = inner.events.subscribe();
    let tasks = inner.tasks.clone();
    tasks.spawn(async move {
        let start = Instant::now() + STARTUP_DELAY;
        let mut started = false;
        let mut idle_until = start;
        let mut next_poll = start + POLL_INTERVAL;
        loop {
            let deadline =
                if started { inner.memo_sync.next_due().map_or(next_poll, |due| due.min(next_poll)).max(idle_until) } else { start };
            tokio::select! {
                biased;
                () = inner.shutdown.cancelled() => {
                    // What is left is written at the next start.
                    if inner.owns_heartbeat.load(Ordering::SeqCst) && !is_too_early(&inner).await {
                        run_due(&inner, true).await;
                    }
                    return;
                }
                e = events.recv() => {
                    match e {
                        Ok(e) => inner.memo_sync.on_event(&e),
                        Err(RecvError::Lagged(_)) => inner.memo_sync.lagged(),
                        Err(RecvError::Closed) => return,
                    }
                    continue;
                }
                () = inner.memo_sync.wake.notified() => continue,
                () = tokio::time::sleep_until(deadline) => {}
            }
            if !started {
                if Instant::now() < start {
                    continue;
                }
                started = true;
                inner.memo_sync.all_dirty_now();
            }
            if !inner.owns_heartbeat.load(Ordering::SeqCst) || is_too_early(&inner).await {
                // The queue stays: the notes are written once this process owns the heartbeat, and may.
                idle_until = Instant::now() + WAIT_RETRY;
                continue;
            }
            run_due(&inner, false).await;
            if Instant::now() >= next_poll && !inner.shutdown.is_cancelled() {
                next_poll = poll_now(&inner).await;
            }
        }
    });
}
