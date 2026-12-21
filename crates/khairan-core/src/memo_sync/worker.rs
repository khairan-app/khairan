//! The background loop of the links: a saved note is written to its file a little after the last
//! save (never at each keystroke), every link is checked in full a few seconds after the start,
//! and once more when something changed many notes at once. Only the heartbeat owner (the app or
//! `khairan serve`) syncs: a second core or the CLI leaves the folders alone.

use super::plan::Scope;
use crate::core::{Core, Inner};
use crate::events::CoreEvent;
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
/// While another process owns the heartbeat, how often this one looks again.
const NOT_OWNER_RETRY: Duration = Duration::from_secs(5);

/// What the loop has to sync: notes saved and not written yet, links to check in full.
#[derive(Debug, Default)]
pub(crate) struct SyncQueue {
    /// Per note: its first and its last save not written yet.
    notes: Mutex<HashMap<i64, (Instant, Instant)>>,
    /// Links to check in full.
    all: Mutex<HashSet<i64>>,
    /// Every link to check in full.
    every: AtomicBool,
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

    /// Every link is to be checked in full (many notes changed at once, events missed).
    pub(crate) fn all_dirty(&self) {
        self.every.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// When the next note is due: [`WRITE_DEBOUNCE`] after its last save, or
    /// [`WRITE_MAX_DELAY`] after its first. Now when a link waits for a full check.
    fn next_due(&self) -> Option<Instant> {
        if self.every.load(Ordering::SeqCst) || !self.all.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
            return Some(Instant::now());
        }
        let notes = self.notes.lock().unwrap_or_else(|e| e.into_inner());
        notes.values().map(|&(first, last)| (last + WRITE_DEBOUNCE).min(first + WRITE_MAX_DELAY)).min()
    }

    /// Takes the work due at `now` (every note when `flush`): the notes, the links to check in
    /// full, and whether every link is.
    fn take_due(&self, now: Instant, flush: bool) -> (Vec<i64>, HashSet<i64>, bool) {
        let mut notes = self.notes.lock().unwrap_or_else(|e| e.into_inner());
        let due: Vec<i64> = notes
            .iter()
            .filter(|(_, (first, last))| flush || now >= *last + WRITE_DEBOUNCE || now >= *first + WRITE_MAX_DELAY)
            .map(|(id, _)| *id)
            .collect();
        for id in &due {
            notes.remove(id);
        }
        drop(notes);
        let links = std::mem::take(&mut *self.all.lock().unwrap_or_else(|e| e.into_inner()));
        (due, links, self.every.swap(false, Ordering::SeqCst))
    }

    fn on_event(&self, e: &CoreEvent) {
        match e {
            CoreEvent::Memos(c) => match c.id {
                Some(id) => self.note_changed(id),
                None => self.all_dirty(),
            },
            CoreEvent::MeetingsChanged => self.all_dirty(),
            _ => {}
        }
    }
}

/// One round of passes: every link due in full over all of it, the links of the due notes over
/// those notes. Returns the links a pass of some notes asks a full pass for.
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
        if let Err(e) = core.reconcile_link(link, &Scope::All) {
            tracing::warn!(link, "notes sync: {e:#}");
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

/// Starts the loop (one tracked task). At the shutdown it writes the notes saved and not written
/// yet, then ends.
pub(crate) fn spawn(inner: Arc<Inner>) {
    let mut events = inner.events.subscribe();
    let tasks = inner.tasks.clone();
    tasks.spawn(async move {
        let start = Instant::now() + STARTUP_DELAY;
        let mut started = false;
        let mut idle_until = start;
        loop {
            let deadline = if started {
                inner.memo_sync.next_due().unwrap_or_else(|| Instant::now() + Duration::from_secs(3600)).max(idle_until)
            } else {
                start
            };
            tokio::select! {
                biased;
                () = inner.shutdown.cancelled() => {
                    if inner.owns_heartbeat.load(Ordering::SeqCst) {
                        run_due(&inner, true).await;
                    }
                    return;
                }
                e = events.recv() => {
                    match e {
                        Ok(e) => inner.memo_sync.on_event(&e),
                        Err(RecvError::Lagged(_)) => inner.memo_sync.all_dirty(),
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
                inner.memo_sync.all_dirty();
            }
            if !inner.owns_heartbeat.load(Ordering::SeqCst) {
                // The queue stays: the notes are written once this process owns the heartbeat.
                idle_until = Instant::now() + NOT_OWNER_RETRY;
                continue;
            }
            run_due(&inner, false).await;
        }
    });
}
