//! The core behind an exchange: the database it reads and writes, the interface and the AI runs that
//! hear of what it changed, and the group it asks about.

use super::direct::{Address, Member, Newcomer, Peer, Peers};
use super::engine::Host;
use super::identity::{Group, hex};
use super::questions::Answers;
use super::stamp::DeviceId;
use crate::core::{Core, Inner};
use crate::db::Db;
use crate::db::device_sync::{Applied, group::Described, group::DeviceRow};
use crate::events::{CoreEvent, MemoChangeKind, MemosChanged};
use crate::i18n::tr;
use crate::inbound::device_sync::key_bytes;
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

/// Most notes told one by one.
const FEW: usize = 5;
/// The least time between two such readings of the lists, while a lot comes in.
const APART: Duration = Duration::from_secs(1);

/// What the engine and the direct way need of the core.
pub(crate) struct CoreHost {
    db: Db,
    /// The core holds what holds this.
    inner: Weak<Inner>,
    group: Group,
    telling: Mutex<Telling>,
}

/// What the interface is still to hear.
#[derive(Default)]
struct Telling {
    /// When it was last told something.
    last: Option<Instant>,
    /// Several notes changed.
    notes: bool,
    /// The lists of meetings and of projects did.
    meetings: bool,
    /// The meetings some of whose sentences did.
    transcripts: BTreeSet<String>,
}

impl CoreHost {
    /// The core `inner`, in `group`.
    pub(crate) fn new(db: Db, inner: Weak<Inner>, group: Group) -> CoreHost {
        CoreHost { db, inner, group, telling: Mutex::default() }
    }

    /// `None` once Khairan quits.
    pub(super) fn core(&self) -> Option<Arc<Inner>> {
        self.inner.upgrade()
    }

    fn telling(&self) -> MutexGuard<'_, Telling> {
        self.telling.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `what` changed here. A few notes are told one by one: the one on screen shows its new text, the
    /// lists change a row. More, or some that follow at once, have the lists read again once in a while.
    pub(crate) fn tell(&self, what: Applied) {
        let Some(inner) = self.inner.upgrade() else { return };
        for withdrawn in &what.withdrawn {
            inner.settle(withdrawn);
        }
        crate::memo_files::release(&self.db, &what.released);
        if !what.meetings_gone.is_empty() {
            Core { inner: inner.clone() }.forget_deleted_meetings(&what.meetings_gone);
        }
        if what.devices {
            inner.device_sync.group_changed();
        }
        let (some, now) = (what.notes.len() + what.notes_gone.len(), Instant::now());
        let (busy, one_by_one) = {
            let mut t = self.telling();
            let busy = t.last.is_some_and(|last| now - last < APART);
            let one_by_one = some > 0 && some <= FEW && !what.folders && !t.notes && !busy;
            t.notes |= what.folders || (some > 0 && !one_by_one);
            t.meetings |= what.projects || !(what.meetings.is_empty() && what.meetings_gone.is_empty());
            t.transcripts.extend(what.transcripts);
            if one_by_one {
                t.last = Some(now);
            }
            (busy, one_by_one)
        };
        if one_by_one {
            let core = Core { inner };
            for id in &what.notes {
                core.emit_memo(*id, MemoChangeKind::Body, None, true);
            }
            for id in &what.notes_gone {
                core.inner.emit(CoreEvent::Memos(MemosChanged::deleted(*id)));
            }
        }
        if !busy {
            self.tell_the_rest();
        }
    }

    /// Tells what was held back: a lot comes in as many small transactions.
    pub(crate) fn tell_the_rest(&self) {
        let (notes, meetings, transcripts) = {
            let mut t = self.telling();
            if t.notes || t.meetings {
                t.last = Some(Instant::now());
            }
            (std::mem::take(&mut t.notes), std::mem::take(&mut t.meetings), std::mem::take(&mut t.transcripts))
        };
        let Some(inner) = self.inner.upgrade() else { return };
        if meetings {
            inner.emit(CoreEvent::MeetingsChanged);
        }
        for meeting_id in transcripts {
            inner.emit(CoreEvent::Transcript { meeting_id });
        }
        if notes {
            inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
    }
}

impl Host for CoreHost {
    fn db(&self) -> &Db {
        &self.db
    }

    fn lang(&self) -> &'static str {
        self.inner.upgrade().map_or("fr", |inner| inner.lang())
    }

    fn applied(&self, what: Applied) {
        self.tell(what);
    }
}

impl Peers for CoreHost {
    fn known(&self, key: &[u8; 32]) -> Result<Member> {
        let key = hex(key);
        Ok(match self.db.sync_devices()?.into_iter().find(|d| d.key == key) {
            Some(d) if d.removed => Member::Removed,
            Some(d) => Member::Here(d.id),
            None => Member::Unknown,
        })
    }

    fn visited(&self, id: DeviceId) {
        if let Some(inner) = self.inner.upgrade() {
            inner.device_sync.visited(id);
        }
    }

    fn answers(&self) -> Option<&dyn Answers> {
        self.core().filter(|inner| inner.device.has_agents()).map(|_computer| self as &dyn Answers)
    }

    fn welcome(&self, newcomer: &Newcomer) -> Result<Group> {
        let lang = self.lang();
        // What the other devices would not take in their turn is not told them.
        let kind = if newcomer.kind == "phone" { "phone" } else { "computer" };
        let unnamed = if kind == "phone" { tr(lang, "Téléphone", "Phone") } else { tr(lang, "Ordinateur", "Computer") };
        self.db.sync_welcome(&Described {
            id: DeviceId::of_key(&newcomer.key),
            key: &hex(&newcomer.key),
            name: if newcomer.name.is_empty() { &unnamed } else { &newcomer.name },
            kind,
            addresses: &as_json(&newcomer.addresses)?,
            port: newcomer.port,
        })?;
        Ok(self.group.clone())
    }
}

/// `addresses`, as the tables hold them.
pub(super) fn as_json(addresses: &[Address]) -> Result<String> {
    serde_json::to_string(addresses).context("adresses illisibles")
}

/// Where the device `d` is gone to. `None` when it listens nowhere.
pub(super) fn peer_of(d: &DeviceRow) -> Option<Peer> {
    let port = d.port?;
    let key = key_bytes(&d.key)?;
    // Those of a kind a later version adds are left aside.
    let addresses: Vec<serde_json::Value> = serde_json::from_str(&d.addresses).ok()?;
    let addresses: Vec<Address> = addresses.into_iter().filter_map(|a| serde_json::from_value(a).ok()).collect();
    (!addresses.is_empty()).then_some(Peer { id: d.id, key, port, addresses })
}
