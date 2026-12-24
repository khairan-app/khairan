//! What other devices changed, merged into what is known and written to the ordinary tables.
//!
//! An object is taken in whole before anything is written to it: what was typed here meanwhile gets its
//! stamp first. What the tables cannot hold (a folder whose name is taken, a project not here yet, a
//! lock kept here) is recorded next to the value, so that reading it again is no change of the user's.

use super::capture::{self, Mark, Since, take_in, unmark};
use super::conflicts::{self, Other};
use super::ids;
use super::objects::{self, Counters, Known, Mode};
use super::snapshot::{self, Snapshot};
use super::waits::{self, Wait};
use super::{devices, folders, joining, links, notes, projects};
use crate::db::Db;
use crate::db::memo_versions::had_text;
use crate::db::privacy::Withdrawn;
use crate::device_sync::exchange::LeftOut;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::{Absorbed, BODY, Field, Kind, ObjectState, PLACE, Reading, Side, TRASHED};
use crate::device_sync::value::Digest;
use crate::device_sync::wire::{FieldValue, Object};
use crate::model::MemoVersionReason;
use anyhow::{Context, Result, bail};
use rusqlite::Transaction;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// How long a transaction that applies changes lasts, about: the interface writes too.
pub(crate) const SLICE: Duration = Duration::from_millis(50);

/// What a transaction changed, for the core to tell the interface and to stop the runs that read
/// something now withdrawn, once it is committed.
#[derive(Debug, Default)]
pub(crate) struct Applied {
    pub withdrawn: Vec<Withdrawn>,
    /// Notes created or changed.
    pub notes: BTreeSet<i64>,
    /// Notes thrown away or deleted.
    pub notes_gone: BTreeSet<i64>,
    pub projects: bool,
    pub folders: bool,
    pub devices: bool,
    /// Contents (their SHA-256) an attachment no longer names.
    pub released: Vec<String>,
    /// Something was given here meanwhile, that no other device says: what was written here in an object
    /// that came, the user's answer about the deletions…
    pub gave: bool,
}

impl Applied {
    /// This, then `later`.
    fn then(mut self, later: Applied) -> Applied {
        self.notes.retain(|id| !later.notes_gone.contains(id));
        self.notes_gone.retain(|id| !later.notes.contains(id));
        self.withdrawn.extend(later.withdrawn);
        self.notes.extend(later.notes);
        self.notes_gone.extend(later.notes_gone);
        self.projects |= later.projects;
        self.folders |= later.folders;
        self.devices |= later.devices;
        self.released.extend(later.released);
        self.gave |= later.gave;
        self
    }

    /// Nothing the interface shows changed.
    pub(crate) fn is_empty(&self) -> bool {
        let Applied { withdrawn, notes, notes_gone, projects, folders, devices, released, gave: _ } = self;
        withdrawn.is_empty() && notes.is_empty() && notes_gone.is_empty() && released.is_empty() && !(*projects || *folders || *devices)
    }
}

/// Values to write to the tables, by path; `null` takes one away.
#[derive(Debug, Default)]
pub(super) struct Values {
    all: BTreeMap<String, Value>,
    /// Something typed here under the lock is about to be kept in the object: it stays locked.
    pub stays_locked: bool,
    /// The note is in the trash for the group, and stays out of it here.
    pub stays_out: bool,
}

impl Values {
    pub(super) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub(super) fn has(&self, path: &str) -> bool {
        self.all.contains_key(path)
    }

    pub(super) fn get(&self, path: &str) -> Option<&Value> {
        self.all.get(path)
    }

    pub(super) fn insert(&mut self, path: impl Into<String>, value: Value) {
        self.all.insert(path.into(), value);
    }

    /// The text to write at `path`, empty when it is taken away; `None`: nothing to write there.
    pub(super) fn text(&self, path: &str) -> Option<&str> {
        self.all.get(path).map(|v| v.as_str().unwrap_or_default())
    }

    pub(super) fn flag(&self, path: &str) -> Option<bool> {
        self.all.get(path).map(|v| v.as_bool().unwrap_or(false))
    }

    pub(super) fn number(&self, path: &str) -> Option<Option<i64>> {
        self.all.get(path).map(Value::as_i64)
    }

    /// The instant to write at `path`, as the tables write it.
    pub(super) fn time(&self, path: &str) -> Option<Option<String>> {
        self.all.get(path).map(|v| v.as_str().map(crate::db::shares::local_text))
    }

    /// The members whose path starts with `prefix`, by what follows it.
    pub(super) fn members<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a Value)> {
        self.all.range(prefix.to_string()..).map_while(move |(path, v)| path.strip_prefix(prefix).map(|key| (key, v)))
    }

    /// Adds the values of `state` that wait: each time the object is written, they are tried again.
    fn add_waiting(&mut self, state: &ObjectState) {
        for (path, f) in state.f.iter().filter(|(path, f)| f.l.is_some() && !f.x && *path != projects::KEEP_DAYS) {
            self.all.entry(path.clone()).or_insert_with(|| f.v.clone().unwrap_or(Value::Null));
        }
    }
}

/// An object being written, with what is to be written to it.
pub(super) struct Met {
    pub known: Known,
    pub values: Values,
    /// The other devices are to hear of it.
    pub news: bool,
    /// The user said it may go to the trash.
    pub agreed: bool,
    /// Another device heard of it, or tells of it now.
    told: bool,
    /// It was here before the devices were linked, and another one tells of it for the first time.
    first: bool,
    /// The texts that did not stay.
    lost: Vec<Other>,
}

/// The content of an attachment, and what it says under each name it is attached by.
pub(super) struct Content {
    pub sha256: String,
    pub texts: BTreeMap<String, (String, bool)>,
}

/// A transaction that applies what was received.
pub(super) struct Work<'t> {
    pub t: &'t Transaction<'t>,
    pub counters: &'t mut Counters,
    /// The language of the names this device gives.
    pub lang: &'t str,
    pub out: Applied,
    /// The content of an attachment that has just been stored.
    pub content: Option<Content>,
    /// All that another device has was read: what is still missing is not about to come.
    pub all_read: bool,
    again: Again,
    /// How many objects could not be written.
    failed: usize,
}

/// What is to be written again, because what it waited for is here.
#[derive(Default)]
struct Again {
    /// The objects that have just come here: what waits for them is to be written again.
    arrived: Vec<(Kind, String)>,
    waits: Vec<Wait>,
}

impl Db {
    /// Merges `objects` (checked by `inbound::device_sync`) and writes what changed, in transactions of
    /// about [`SLICE`]. `done` gets what each one did, once it is committed.
    pub(crate) fn sync_apply(&self, objects: &[Object], lang: &str, done: &mut dyn FnMut(Applied)) -> Result<()> {
        let mut order: Vec<&Object> = objects.iter().filter(|o| o.k != Kind::Unknown).collect();
        // An object comes after those it may be in.
        order.sort_by_key(|o| o.k);
        self.sync_each(&order, lang, done, |w, o| w.receive(o))
    }

    /// Runs `f` on each of `items`, in transactions of about [`SLICE`]. One that fails leaves nothing
    /// behind and does not stop the others: [`LeftOut`] once they are done.
    pub(super) fn sync_each<T>(
        &self,
        items: &[T],
        lang: &str,
        done: &mut dyn FnMut(Applied),
        mut f: impl FnMut(&mut Work<'_>, &T) -> Result<()>,
    ) -> Result<()> {
        let mut rest = items;
        let mut left_out = 0;
        while !rest.is_empty() {
            let (n, failed) = self.sync_work(lang, done, |w| {
                let start = Instant::now();
                let mut n = 0;
                for item in rest {
                    w.alone(|w| f(w, item))?;
                    n += 1;
                    if start.elapsed() >= SLICE {
                        break;
                    }
                }
                Ok(n)
            })?;
            rest = &rest[n..];
            left_out += failed;
        }
        if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) }
    }

    /// Runs `f` on what is received, in a transaction, then writes again what waited for what arrived, in as
    /// many as it takes. `done` gets what each one did, once it is committed. With how many objects could not
    /// be written.
    pub(super) fn sync_work<R>(
        &self,
        lang: &str,
        done: &mut dyn FnMut(Applied),
        f: impl FnOnce(&mut Work<'_>) -> Result<R>,
    ) -> Result<(R, usize)> {
        let (r, mut failed, mut again) = self.sync_turn(lang, done, Again::default(), f)?;
        while !(again.arrived.is_empty() && again.waits.is_empty()) {
            let ((), more, rest) = self.sync_turn(lang, done, again, |_| Ok(()))?;
            (failed, again) = (failed + more, rest);
        }
        Ok((r, failed))
    }

    /// One transaction of [`Db::sync_work`], with what is left to write again.
    fn sync_turn<R>(
        &self,
        lang: &str,
        done: &mut dyn FnMut(Applied),
        again: Again,
        f: impl FnOnce(&mut Work<'_>) -> Result<R>,
    ) -> Result<(R, usize, Again)> {
        let (r, out, failed, again) = self
            .with_sync(|t, counters| {
                let until = Instant::now() + SLICE;
                let mut w = Work { t, counters, lang, out: Applied::default(), content: None, all_read: false, again, failed: 0 };
                let r = f(&mut w)?;
                w.wake(until)?;
                w.out.gave = w.counters.gave;
                Ok((r, w.out, w.failed, w.again))
            })?
            .context(super::OFF)?;
        done(out);
        Ok((r, failed, again))
    }
}

/// Whether `e` says that nothing can be written any more, whatever the object.
fn stops_all(e: &anyhow::Error) -> bool {
    use rusqlite::ErrorCode as Code;
    let code = e.downcast_ref::<rusqlite::Error>().and_then(rusqlite::Error::sqlite_error_code);
    code.is_some_and(|code| {
        matches!(
            code,
            Code::DiskFull
                | Code::SystemIoFailure
                | Code::DatabaseCorrupt
                | Code::NotADatabase
                | Code::ReadOnly
                | Code::CannotOpen
                | Code::DatabaseBusy
                | Code::DatabaseLocked
                | Code::OutOfMemory
                | Code::OperationInterrupted
        )
    })
}

impl Work<'_> {
    /// Runs `f` on one object. When it fails nothing of it stays, the others may go on, and it is counted
    /// ([`Work::failed`]). Whether it went well.
    pub(super) fn alone(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<bool> {
        self.t.prepare_cached("SAVEPOINT sync_object")?.execute([])?;
        let (said, arrived) = (std::mem::take(&mut self.out), self.again.arrived.len());
        let went_well = match f(self) {
            Ok(()) => {
                self.out = said.then(std::mem::take(&mut self.out));
                true
            }
            // SQLite may have given the whole transaction up: there is nothing to go back to.
            Err(e) if stops_all(&e) || self.t.execute_batch("ROLLBACK TO sync_object").is_err() => return Err(e),
            Err(e) => {
                tracing::error!("sync: something received could not be saved: {e:#}");
                self.failed += 1;
                self.again.arrived.truncate(arrived);
                self.out = said;
                false
            }
        };
        self.t.prepare_cached("RELEASE sync_object")?.execute([])?;
        Ok(went_well)
    }

    /// Merges `o` and writes what it changes.
    fn receive(&mut self, o: &Object) -> Result<()> {
        // Nothing to give any more there (locked since).
        if o.d.is_none() && o.f.is_empty() {
            return Ok(());
        }
        let mut met = self.meet(o.k, &o.u, Some(o))?;
        if met.known.state.lacks_the_rest(o) {
            bail!("un élément supprimé ici entre-temps est à relire en entier");
        }
        self.merge(&mut met, o)?;
        self.write(met)
    }

    /// What is known of the object named `uid`, with what was written to it here taken in. `theirs`: the
    /// one received, for the object of this device it may be the same thing as.
    pub(super) fn meet(&mut self, kind: Kind, uid: &str, theirs: Option<&Object>) -> Result<Met> {
        let known = objects::by_uid(self.t, kind, uid)?.unwrap_or_else(|| Known::new(kind, uid.to_string()));
        let mut met = Met {
            told: theirs.is_some() || !known.state.is_blank(),
            known,
            values: Values::default(),
            news: false,
            agreed: false,
            first: false,
            lost: Vec::new(),
        };
        if met.known.gone {
            met.news = capture::take_deletion(self.counters, &mut met.known);
        }
        if let Some(id) = met.known.here_as().map(String::from) {
            let mark = unmark(self.t, kind, &id)?;
            let since = if met.known.state.is_blank() { Some(untold_since(kind, mark)) } else { mark.map(|m| Since::Written(m.at)) };
            if let Some(since) = since {
                met.first = since == Since::Before;
                self.take(&mut met, &id, since)?;
            }
            return Ok(met);
        }
        let Some((id, since)) = self.same_thing(&mut met.known, theirs)? else { return Ok(met) };
        let mark = unmark(self.t, kind, &id)?;
        let since = if since == Since::Before { untold_since(kind, mark) } else { since };
        if met.known.state.is_dead() {
            // Deleted, then made again here.
            self.take(&mut met, &id, Since::Written(mark.unwrap_or_default().at))?;
            return Ok(met);
        }
        let waiting = waiting_object(&met.known);
        met.known.state = ObjectState::default();
        met.first = since == Since::Before;
        self.take(&mut met, &id, since)?;
        if !waiting.f.is_empty() {
            self.merge(&mut met, &waiting)?;
        }
        Ok(met)
    }

    /// Takes the row `id` into what is known of the object. Of one that always was confidential, nothing is: nobody
    /// hears that it is there.
    fn take(&mut self, met: &mut Met, id: &str, since: Since) -> Result<()> {
        let Some(now) = capture::written_here(self.t, met.known.kind, id, &met.known.uid)? else { return Ok(()) };
        if !met.told && !now.worth {
            met.known.arrived(id.to_string());
            return Ok(());
        }
        let taken = take_in(self.counters, &mut met.known, id, &now, since);
        self.counters.gave |= taken;
        met.news |= taken;
        Ok(())
    }

    /// The row of this device that is the same thing as `known`, not linked to it yet: one of the same
    /// name (a copied database, the same file imported on both), or, once the group is read for the first
    /// time, a project or a folder called the same.
    fn same_thing(&mut self, known: &mut Known, theirs: Option<&Object>) -> Result<Option<(String, Since)>> {
        let (id, since) = match ids::local_of(self.t, known.kind, &known.uid)? {
            Some(id) => (id, Since::Before),
            None if self.counters.mode == Mode::Matching => {
                let waiting = |path: &str| known.state.f.get(path).and_then(|f| f.v.as_ref());
                let value = |path: &str| theirs.and_then(|o| o.f.get(path)).map(|f| &f.v).or_else(|| waiting(path));
                let Some(id) = joining::called_the_same(self.t, known.kind, &value)?.map(|id| id.to_string()) else { return Ok(None) };
                (id, Since::Always)
            }
            None => return Ok(None),
        };
        // Linked to another object of the group already: two things.
        if objects::by_local(self.t, known.kind, &id)?.is_some_and(|other| !other.state.is_blank()) {
            return Ok(None);
        }
        let naming = if since == Since::Always { self.naming(known.kind, &id)? } else { Vec::new() };
        // A name of its own that only links of this device knew.
        self.t
            .prepare_cached("DELETE FROM sync_objects WHERE kind=?1 AND local_id=?2 AND here=1")?
            .execute([known.kind.as_str(), id.as_str()])?;
        if since == Since::Always {
            ids::take_name(self.t, known.kind, &id, &known.uid)?;
            known.arrived(id.clone());
            known.save(self.t, self.counters, false)?;
        }
        for (mut other, before) in naming {
            let now = self.read(&other)?.unwrap_or_default().reading();
            let given = other.state.said_anew(other.kind, &before, &now, |clock| self.counters.stamp_after(clock));
            other.save(self.t, self.counters, given)?;
        }
        self.again.arrived.push((known.kind, known.uid.clone()));
        Ok(Some((id, since)))
    }

    /// The objects already read whose values name the folder or the project `id` (what is right in it, the notes
    /// that cite it), and what they hold.
    fn naming(&self, kind: Kind, id: &str) -> Result<Vec<(Known, Reading)>> {
        let (folders, notes) = match kind {
            Kind::Folder => {
                ("SELECT CAST(id AS TEXT) FROM memo_folders WHERE parent_id=?1", "SELECT CAST(id AS TEXT) FROM memos WHERE folder_id=?1")
            }
            Kind::Project => (
                "SELECT CAST(id AS TEXT) FROM memo_folders WHERE project_id=?1 AND parent_id IS NULL",
                "SELECT CAST(id AS TEXT) FROM memos WHERE project_id=?1 AND folder_id IS NULL \
                 UNION SELECT CAST(memo_id AS TEXT) FROM memo_links WHERE kind='project' AND target=?1",
            ),
            Kind::Device | Kind::Note | Kind::Meeting | Kind::Unknown => return Ok(Vec::new()),
        };
        let mut all = Vec::new();
        for (kind, ids) in [(Kind::Folder, folders), (Kind::Note, notes)] {
            let known = format!("kind='{}' AND here=1 AND state <> '{{}}' AND local_id IN ({ids})", kind.as_str());
            for known in objects::select(self.t, &known, [id])? {
                let now = self.read(&known)?.unwrap_or_default().reading();
                all.push((known, now));
            }
        }
        Ok(all)
    }

    /// Merges `o` into what is known.
    fn merge(&mut self, met: &mut Met, o: &Object) -> Result<()> {
        let mine = self.texts_at_stake(&met.known, o)?;
        if self.counters.mode.is_first_reading() {
            joining::keep_ones_own(&mut met.known, o);
        }
        if std::mem::take(&mut met.first) {
            joining::meet_the_group(&mut met.known, o, &mut met.values);
        }
        let private: BTreeSet<String> = met.known.state.f.iter().filter(|(_, f)| f.p).map(|(path, _)| path.clone()).collect();
        let before = if mine.is_empty() { BTreeMap::new() } else { met.known.state.f.clone() };
        let mut done = met.known.state.absorb(o);
        met.news |= done.changed;
        if let Some(lost) = done.lost.iter().position(|lost| lost.path == BODY) {
            self.ask_the_history(met, o, &before, &mut done, lost)?;
        }
        if !done.lost.is_empty() {
            let theirs = o.f.iter().map(|(path, f)| (path.clone(), f.v.clone())).collect();
            let whose = |side| if side == Side::Mine { &mine } else { &theirs };
            met.lost.extend(done.lost.iter().filter_map(|lost| Other::of(lost, whose(lost.side), &private)));
        }
        for path in done.taken {
            let value = o.f.get(&path).map(|f| f.v.clone()).unwrap_or_default();
            met.values.insert(path, value);
        }
        if met.known.state.is_missed(met.known.kind) {
            // Written again elsewhere since it was thrown away.
            let s = self.counters.stamp();
            met.known.state.set_here(met.known.kind, [(TRASHED.to_string(), Digest::none())], s, false);
            met.values.insert(TRASHED, Value::Null);
            met.news = true;
        }
        Ok(())
    }

    /// Of two texts of a note one of which was there before the devices were linked, nothing says whether one
    /// was written from the other, nor which is the later: the note may have been tagged since. Its history
    /// may: an earlier text of the note here does not come back, nor the title it was given with.
    fn ask_the_history(
        &mut self,
        met: &mut Met,
        o: &Object,
        before: &BTreeMap<String, Field>,
        done: &mut Absorbed,
        lost: usize,
    ) -> Result<()> {
        let id = met.known.number().filter(|_| met.known.here && met.known.kind == Kind::Note);
        let (Some(id), Some(theirs), Some(mine)) = (id, o.f.get(BODY), before.get(BODY)) else { return Ok(()) };
        if theirs.s.device != DeviceId::BEFORE && mine.s.device != DeviceId::BEFORE {
            return Ok(());
        }
        let text = links::to_local(self.t, id, theirs.v.as_str().unwrap_or_default())?.text;
        if !had_text(self.t, id, &text)? {
            return Ok(());
        }
        if done.lost.remove(lost).side == Side::Mine {
            let s = self.counters.stamp();
            for (path, f) in ["title", BODY].into_iter().filter_map(|path| Some((path, before.get(path)?))) {
                // A title given since the link is no earlier one.
                let earlier = path == BODY || o.f.get(path).is_some_and(|f| f.s.device == DeviceId::BEFORE);
                if let Some(taken) = done.taken.iter().position(|p| earlier && p == path) {
                    done.taken.swap_remove(taken);
                    met.known.state.set_here(met.known.kind, [(path.to_string(), f.h.clone())], s, f.p);
                }
            }
            met.news = true;
        }
        Ok(())
    }

    /// The values of `known` as they are now, when `o` has another version of one of its texts; else
    /// none: nothing is read.
    fn texts_at_stake(&self, known: &Known, o: &Object) -> Result<BTreeMap<String, Value>> {
        let differs = |path: &String| {
            let theirs = o.f.get(path).map(|f| Digest::of(&f.v));
            known.state.f.get(path).is_some_and(|f| !f.h.is_none() && Some(&f.h) != theirs.as_ref())
        };
        if !o.f.keys().any(|path| known.kind.is_text(path) && differs(path)) {
            return Ok(BTreeMap::new());
        }
        let mut values = self.read(known)?.map(|s| s.values).unwrap_or_default();
        for (path, f) in known.state.f.iter().filter(|(_, f)| f.l.is_some()) {
            values.insert(path.clone(), f.v.clone().unwrap_or_default());
        }
        Ok(values)
    }

    /// What the tables hold of `known`, `None` when it is not here.
    fn read(&self, known: &Known) -> Result<Option<Snapshot>> {
        match known.here_as() {
            Some(id) => Ok(snapshot::read(self.t, known.kind, id, &known.uid)?),
            None => Ok(None),
        }
    }

    /// Writes what is to be written to the object, with what waits, and records what the tables hold
    /// instead of a value.
    pub(super) fn write(&mut self, met: Met) -> Result<()> {
        let Met { mut known, mut values, mut news, agreed, mut lost, .. } = met;
        if known.here && known.state.is_dead() {
            // Deleted elsewhere: it goes once the whole reading is done (`deletions`), unless something kept in it
            // is not known there. Until then its row stays as it is.
            let kept = conflicts::keep_unseen(self, &known, std::mem::take(&mut lost))?;
            news |= (kept || !values.is_empty()) && self.settle(&mut known, &values)?;
        }
        if known.state.is_dead() {
            if known.here {
                known.dying = true;
            } else {
                known.state.f.clear();
                waits::forget(self.t, known.kind, &known.uid)?;
            }
            return known.save(self.t, self.counters, news);
        }
        let was_here = known.here;
        values.add_waiting(&known.state);
        values.stays_locked = known.state.has_private() || (known.kind == Kind::Project && lost.iter().any(|other| other.private));
        let thrown_away = known.kind == Kind::Note && values.get(TRASHED).is_some_and(|v| !v.is_null());
        let thrown_away = thrown_away && known.number().filter(|_| known.here).map_or(Ok(false), |id| notes::is_live(self.t, id))?;
        // Whoever threw it away had not seen what was typed here under a lock, which only this device has.
        let missed = thrown_away && known.state.is_missed_here(known.kind);
        // The first time the group is read, or after an older copy was put back, the user is asked.
        known.dying = thrown_away && !missed && !agreed && (known.dying || self.counters.mode != Mode::Steady);
        values.stays_out = missed || known.dying;
        // Something here may be the same thing: known once the whole group is read.
        let has_a_namesake = !known.here
            && self.counters.mode == Mode::Joining
            && joining::called_the_same(self.t, known.kind, &|path| values.get(path))?.is_some();
        if has_a_namesake {
            news |= self.settle(&mut known, &values)?;
        } else if !values.is_empty() {
            match known.kind {
                Kind::Device => devices::write(self, &mut known, &values)?,
                Kind::Project => projects::write(self, &mut known, &values)?,
                Kind::Folder => folders::write(self, &mut known, &values)?,
                Kind::Note => {
                    let replaced = lost.iter().any(|other| other.is_replaced_in(known.kind));
                    // The text of a backup may be what it was put back for: it stays within reach.
                    let kept = replaced || self.counters.mode == Mode::Restored;
                    let why = if kept { MemoVersionReason::Conflict } else { MemoVersionReason::Sync };
                    notes::write(self, &mut known, &values, why)?;
                }
                Kind::Meeting | Kind::Unknown => {}
            }
            news |= self.settle(&mut known, &values)?;
        }
        known.save(self.t, self.counters, news)?;
        // Once it is written: a copy goes where it is, and is as confidential.
        for other in &lost {
            conflicts::keep(self, &known, other)?;
        }
        if known.here && !was_here {
            self.again.arrived.push((known.kind, known.uid));
        }
        Ok(())
    }

    /// `values` were just written: what the tables hold instead of one is recorded, and what the write
    /// changed besides is a change of this device. Whether there was some.
    fn settle(&mut self, known: &mut Known, values: &Values) -> Result<bool> {
        let mut now = self.read(known)?.unwrap_or_default().reading();
        // A folder that is not here is held back by the lock of what it waits for.
        now.locked |= !known.here && folders::waits_for_something_locked(self.t, known)?;
        let other = known.state.settle(&now, |path| values.get(path).cloned());
        // Public again by another device: what little was given under the lock is told.
        let mut news = known.state.opened(now.locked);
        self.counters.gave |= news;
        if other {
            let mut stamp = None;
            let counters = &mut *self.counters;
            news |= known.state.notice(known.kind, &now, |_| *stamp.get_or_insert_with(|| counters.stamp()));
        }
        if let Some(id) = known.here_as() {
            unmark(self.t, known.kind, id)?;
        }
        Ok(news)
    }

    /// Another object leaves its value at `path` to one being written (a name, a place): `change` writes
    /// to its row, and what it holds instead is recorded.
    pub(super) fn yields(
        &mut self,
        kind: Kind,
        uid: &str,
        path: &str,
        change: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<()>,
    ) -> Result<()> {
        let mut met = self.meet(kind, uid, None)?;
        met.values.add_waiting(&met.known.state);
        if !met.values.has(path) {
            let value = self.read(&met.known)?.and_then(|mut s| s.values.remove(path)).unwrap_or_default();
            met.values.insert(path, value);
        }
        change(self.t)?;
        met.news |= self.settle(&mut met.known, &met.values)?;
        met.known.save(self.t, self.counters, met.news)
    }

    /// The folder or the note `id` cannot stay where the group has it: that is gone, or in the folder itself.
    /// Where it is now is its place, for every device.
    pub(super) fn is_there_now(&mut self, kind: Kind, id: i64) -> Result<()> {
        let Some(mut known) = objects::by_local(self.t, kind, &id.to_string())? else { return Ok(()) };
        self.give_place(&mut known)?;
        known.save(self.t, self.counters, false)
    }

    /// Gives the place `known` is at in the tables, instead of the one the group has.
    pub(super) fn give_place(&mut self, known: &mut Known) -> Result<()> {
        let (Some(id), Some(was)) = (known.here_as(), known.state.f.get(PLACE)) else { return Ok(()) };
        let place = folders::place_now(self.t, known.kind, id)?;
        let now = Digest::of(&place);
        if was.h != now {
            // Two devices may not know the same of it: a project counts for more than none.
            let s = self.counters.stamp_after(was.s.clock + u64::from(!place.is_null()));
            let locked = snapshot::is_locked(self.t, known.kind, id)?;
            known.state.set_here(known.kind, [(PLACE.to_string(), now)], s, locked);
            known.news = true;
        }
        Ok(())
    }

    /// The folder named `uid` was moved here: its name is looked at again among those now next to it.
    pub(super) fn name_again(&mut self, uid: &str) -> Result<()> {
        let mut met = self.meet(Kind::Folder, uid, None)?;
        met.values.add_waiting(&met.known.state);
        if !met.values.has("name")
            && let Some(name) = self.read(&met.known)?.and_then(|mut s| s.values.remove("name"))
        {
            met.values.insert("name", name);
        }
        self.write(met)
    }

    /// Tries again to write what waits in the object named `uid`, and the links of its text. Says what
    /// changed only when something did.
    pub(super) fn retry(&mut self, kind: Kind, uid: &str) -> Result<()> {
        let met = self.meet(kind, uid, None)?;
        if met.known.state.is_dead() || (met.known.state.is_blank() && !met.known.here) {
            return Ok(());
        }
        let known = met.known.clone();
        let before = self.read(&known)?.map(|s| s.values);
        let said = std::mem::take(&mut self.out);
        self.write(met)?;
        let id = known.number().filter(|_| known.here);
        if let Some(id) = id
            && self.read(&known)?.map(|s| s.values) == before
        {
            self.out.notes.remove(&id);
            (self.out.projects, self.out.folders, self.out.devices) = (false, false, false);
        }
        if let Some(id) = id.filter(|_| kind == Kind::Note)
            && let Some(local) = links::relink(self.t, id, &mut self.out.withdrawn)?
        {
            for (for_kind, for_uid) in &local.waits {
                waits::add(self.t, for_kind, for_uid, &known)?;
            }
            self.out.notes.insert(id);
        }
        self.out = said.then(std::mem::take(&mut self.out));
        Ok(())
    }

    /// What waits for the object named `uid` is to be written again, though it is not here.
    pub(super) fn look_again(&mut self, kind: Kind, uid: String) {
        self.again.arrived.push((kind, uid));
    }

    /// What `wait` waited for is here: it is written again. One that cannot be waits still.
    pub(super) fn write_again(&mut self, wait: &Wait) -> Result<()> {
        self.alone(|w| {
            waits::over(w.t, wait)?;
            w.retry(wait.kind, &wait.uid)
        })?;
        Ok(())
    }

    /// Writes again what waited for the objects that have just arrived, and so on, `until` others are to
    /// write: the rest is for another transaction.
    fn wake(&mut self, until: Instant) -> Result<()> {
        loop {
            while let Some(wait) = self.again.waits.pop() {
                self.write_again(&wait)?;
                if Instant::now() >= until {
                    return Ok(());
                }
            }
            let Some((kind, uid)) = self.again.arrived.pop() else { return Ok(()) };
            self.again.waits = waits::of(self.t, kind.as_str(), &uid)?;
        }
    }
}

/// Since when the row of an object that was never told holds what it does. Another device speaks of it: it was
/// there before, or it was made since the sync is on (the same file was imported on both, or this database is
/// an older copy, taken before the object was told).
fn untold_since(kind: Kind, mark: Option<Mark>) -> Since {
    match mark {
        Some(Mark { made: true, at, .. }) => Since::Written(at),
        // The host, as its code gave it: it knows better what it is.
        _ if kind == Kind::Device => Since::Always,
        _ => Since::Before,
    }
}

/// An object that is not here, as it was received: its values wait.
fn waiting_object(known: &Known) -> Object {
    let field = |f: &Field| FieldValue { s: f.s, v: f.v.clone().unwrap_or_default(), b: f.b.clone(), o: f.o.clone() };
    Object {
        k: known.kind,
        u: known.uid.clone(),
        all: true,
        d: known.state.d.clone(),
        f: known.state.f.iter().map(|(path, f)| (path.clone(), field(f))).collect(),
    }
}
