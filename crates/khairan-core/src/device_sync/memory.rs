//! An engine without a database, to test the ways of exchanging: it holds any object as it is.

use super::exchange::{ANSWER_BYTES, Engine, LeftOut, PAGE_OBJECTS, Remote, Shut, Source};
use super::later::Later;
use super::stamp::{DeviceId, Stamp, next_clock};
use super::state::{Kind, ObjectState};
use super::value::Digest;
use super::wire::{FieldValue, Object, Page, Place, Want, WantedFile};
use anyhow::Result;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard};

/// A repeatable source of choices (SplitMix64).
pub(crate) struct Dice(pub u64);

impl Dice {
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % n
    }

    pub(crate) fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }

    /// One of `all`, `None` when there is none.
    pub(crate) fn pick<T: Copy>(&mut self, all: &[T]) -> Option<T> {
        let n = u64::try_from(all.len()).ok().filter(|&n| n > 0)?;
        all.get(usize::try_from(self.below(n)).ok()?).copied()
    }
}

#[derive(Debug, Clone, Default)]
struct Held {
    state: ObjectState,
    values: BTreeMap<String, Value>,
    seq: u64,
}

#[derive(Debug, Clone, Default)]
struct Inner {
    epoch: String,
    seq: u64,
    clock: u64,
    objects: BTreeMap<(Kind, String), Held>,
    read: HashMap<Source, Place>,
    told: HashMap<DeviceId, u64>,
    files: HashMap<String, Vec<u8>>,
    /// The name of an object it cannot save.
    refused: Option<String>,
    /// Values asked of it so far.
    asked: usize,
    /// The devices that are not in the group any more.
    out: BTreeSet<DeviceId>,
    /// How many more things may be asked of it before it closes. `None`: it does not.
    left: Option<usize>,
}

pub(crate) struct Memory {
    id: DeviceId,
    inner: Mutex<Inner>,
    later: Option<Later>,
}

pub(crate) fn sha256(content: &[u8]) -> String {
    Sha256::digest(content).iter().map(|b| format!("{b:02x}")).collect()
}

impl Memory {
    pub(crate) fn new(n: u32) -> Memory {
        let id = DeviceId::parse(&format!("{n:08x}")).unwrap();
        Memory { id, inner: Mutex::new(Inner { epoch: format!("epoch of {n}"), ..Default::default() }), later: None }
    }

    /// One where the contents of attachments come when `later` says.
    pub(crate) fn phone(n: u32, later: Later) -> Memory {
        Memory { later: Some(later), ..Memory::new(n) }
    }

    /// The same device, as it is now.
    pub(crate) fn copy(&self) -> Memory {
        Memory { id: self.id, inner: Mutex::new(self.lock().clone()), later: None }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap()
    }

    pub(crate) fn id(&self) -> DeviceId {
        self.id
    }

    pub(crate) fn write(&self, k: Kind, u: &str, path: &str, v: Value) {
        let mut i = self.lock();
        i.clock = next_clock(i.clock, 1_766_500_000_000);
        i.seq += 1;
        let (s, seq) = (Stamp { clock: i.clock, device: self.id }, i.seq);
        let held = i.objects.entry((k, u.to_string())).or_default();
        held.state.set_here(k, [(path.to_string(), Digest::of(&v))], s, false);
        held.values.insert(path.to_string(), v);
        held.seq = seq;
    }

    pub(crate) fn delete(&self, k: Kind, u: &str) {
        let mut i = self.lock();
        i.clock = next_clock(i.clock, 1_766_500_000_000);
        i.seq += 1;
        let (s, seq) = (Stamp { clock: i.clock, device: self.id }, i.seq);
        let held = i.objects.get_mut(&(k, u.to_string())).unwrap();
        held.state.bury(s);
        held.values.clear();
        held.seq = seq;
    }

    /// The values of an object, those removed aside; empty when it is deleted or unknown.
    pub(crate) fn read(&self, k: Kind, u: &str) -> BTreeMap<String, Value> {
        let i = self.lock();
        let Some(held) = i.objects.get(&(k, u.to_string())) else { return BTreeMap::new() };
        held.values.iter().filter(|(_, v)| !v.is_null()).map(|(p, v)| (p.clone(), v.clone())).collect()
    }

    /// How many objects it holds, those deleted aside.
    pub(crate) fn count(&self) -> usize {
        self.lock().objects.values().filter(|h| !h.state.is_dead()).count()
    }

    /// How far its own numbering goes.
    pub(crate) fn place(&self) -> Place {
        let i = self.lock();
        Place { epoch: i.epoch.clone(), next: i.seq }
    }

    /// It cannot save the object `u` from now on.
    pub(crate) fn refuse(&self, u: Option<&str>) {
        self.lock().refused = u.map(String::from);
    }

    /// `peer` is taken out of the group.
    pub(crate) fn take_out(&self, peer: DeviceId) {
        self.lock().out.insert(peer);
    }

    /// It closes once `calls` more things were asked of it.
    pub(crate) fn shut_after(&self, calls: usize) {
        self.lock().left = Some(calls);
    }

    /// What it holds, for one more thing asked of it.
    fn open(&self) -> Result<MutexGuard<'_, Inner>> {
        let mut inner = self.lock();
        if let Some(left) = &mut inner.left {
            *left = left.checked_sub(1).ok_or(Shut)?;
        }
        Ok(inner)
    }

    pub(crate) fn asked(&self) -> usize {
        self.lock().asked
    }

    pub(crate) fn add_file(&self, content: &[u8]) -> String {
        let sha = sha256(content);
        self.lock().files.insert(sha.clone(), content.to_vec());
        sha
    }

    /// It has `content` where that of `sha` should be.
    pub(crate) fn forge(&self, sha: &str, content: &[u8]) {
        self.lock().files.insert(sha.into(), content.to_vec());
    }

    pub(crate) fn forget_file(&self, sha: &str) {
        self.lock().files.remove(sha);
    }

    /// Adds an attachment to the note `u`. Returns its SHA-256.
    pub(crate) fn attach(&self, u: &str, path: &str, content: &[u8]) -> String {
        let sha = self.add_file(content);
        self.write(Kind::Note, u, path, json!({"sha256": sha, "size": content.len()}));
        sha
    }
}

impl Engine for Memory {
    fn is_with(&self, peer: DeviceId) -> Result<bool> {
        Ok(!self.open()?.out.contains(&peer))
    }

    fn met(&self, peer: DeviceId, read: Option<&Place>) -> Result<()> {
        let mut i = self.open()?;
        let told = i.told.get(&peer).copied().unwrap_or(0);
        if read.is_some_and(|r| r.epoch == i.epoch && r.next > told) {
            i.epoch.push('+');
            i.told.clear();
        }
        Ok(())
    }

    fn read_so_far(&self, from: Source) -> Result<Option<Place>> {
        Ok(self.open()?.read.get(&from).cloned())
    }

    fn set_read(&self, from: Source, at: &Place) -> Result<()> {
        self.open()?.read.insert(from, at.clone());
        Ok(())
    }

    fn changes(&self, peer: DeviceId, since: Option<&Place>, limit: usize) -> Result<Page> {
        let mut i = self.open()?;
        let since = since.filter(|s| s.epoch == i.epoch).map_or(0, |s| s.next);
        let mut changed: Vec<(&(Kind, String), &Held)> = i.objects.iter().filter(|(_, h)| h.seq > since).collect();
        changed.sort_by_key(|(_, h)| h.seq);
        let left = changed.len().saturating_sub(limit);
        changed.truncate(limit);
        let next = if left == 0 { i.seq } else { changed.last().map_or(since, |(_, h)| h.seq) };
        let objects = changed.into_iter().map(|((k, u), h)| h.state.header(*k, u, |_| true)).collect();
        let told = i.told.entry(peer).or_default();
        *told = (*told).max(next);
        Ok(Page { epoch: i.epoch.clone(), objects, next, left: u64::try_from(left)? })
    }

    fn missing(&self, page: &Page) -> Result<Vec<Want>> {
        let i = self.open()?;
        let blank = ObjectState::default();
        let state = |k: Kind, u: &str| i.objects.get(&(k, u.to_string())).map_or(&blank, |h| &h.state);
        Ok(page.objects.iter().filter_map(|h| state(h.k, &h.u).wants(h)).collect())
    }

    fn values(&self, wants: &[Want], max_bytes: usize) -> Result<Vec<Object>> {
        let mut i = self.open()?;
        i.asked += wants.len();
        let mut out: Vec<Object> = Vec::new();
        let mut bytes = 0;
        for w in wants {
            let mut o = Object { k: w.k, u: w.u.clone(), all: w.all, d: None, f: BTreeMap::new() };
            if let Some(h) = i.objects.get(&(w.k, w.u.clone())) {
                o.d = h.state.d.clone();
                for p in &w.p {
                    if let (Some(f), Some(v)) = (h.state.f.get(p), h.values.get(p)) {
                        o.f.insert(p.clone(), FieldValue { s: f.s, v: v.clone(), b: f.b.clone(), o: f.o.clone(), a: f.a.clone() });
                    }
                }
            }
            bytes += serde_json::to_string(&o)?.len();
            if !out.is_empty() && bytes > max_bytes {
                break;
            }
            out.push(o);
        }
        Ok(out)
    }

    fn apply(&self, objects: &[Object]) -> Result<()> {
        let mut i = self.open()?;
        let mut left_out = 0;
        for o in objects.iter().filter(|o| o.d.is_some() || !o.f.is_empty()) {
            if i.refused.as_ref() == Some(&o.u) {
                left_out += 1;
                continue;
            }
            let seq = i.seq + 1;
            let held = i.objects.entry((o.k, o.u.clone())).or_default();
            if held.state.lacks_the_rest(o) {
                left_out += 1;
                continue;
            }
            let done = held.state.absorb(o);
            for p in done.taken {
                held.values.insert(p.clone(), o.f[&p].v.clone());
            }
            let latest = held.state.latest_clock();
            if held.state.is_dead() {
                held.state.f.clear();
                held.values.clear();
            }
            if done.changed {
                held.seq = seq;
                i.seq = seq;
            }
            // What is written here from now on comes after it.
            i.clock = i.clock.max(latest);
        }
        if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) }
    }

    fn finish(&self) -> Result<()> {
        self.open().map(drop)
    }

    fn wanted_files(&self, limit: usize) -> Result<Vec<WantedFile>> {
        let i = self.open()?;
        let named = i.objects.values().flat_map(|h| h.values.iter()).filter(|(p, _)| p.starts_with("files/"));
        let mut out: Vec<WantedFile> = named.filter_map(|(_, v)| serde_json::from_value(v.clone()).ok()).collect();
        out.retain(|f| !i.files.contains_key(&f.sha256));
        out.sort_by(|a, b| a.sha256.cmp(&b.sha256));
        out.dedup();
        out.truncate(limit);
        Ok(out)
    }

    fn later(&self) -> Option<&Later> {
        self.later.as_ref()
    }

    fn is_told(&self, peer: DeviceId) -> Result<bool> {
        let i = self.open()?;
        Ok(i.told.get(&peer).is_some_and(|told| *told >= i.seq))
    }

    fn file(&self, sha256: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.open()?.files.get(sha256).cloned())
    }

    fn store_file(&self, sha: &str, content: &[u8]) -> Result<()> {
        if sha256(content) != sha {
            return Err(LeftOut(1).into());
        }
        self.add_file(content);
        Ok(())
    }
}

/// The other device of a test, in the same process, and the one that asks.
pub(crate) struct Direct<'a>(pub &'a dyn Engine, pub DeviceId);

impl Remote for Direct<'_> {
    fn changes(&mut self, since: Option<&Place>) -> Result<Page> {
        self.0.changes(self.1, since, PAGE_OBJECTS)
    }

    fn values(&mut self, wants: &[Want]) -> Result<Vec<Object>> {
        self.0.values(wants, ANSWER_BYTES)
    }

    fn file(&mut self, sha256: &str) -> Result<Option<Vec<u8>>> {
        self.0.file(sha256)
    }
}
