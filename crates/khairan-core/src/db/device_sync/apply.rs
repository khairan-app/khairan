//! What other devices changed, merged into what is known and written to the ordinary tables.
//!
//! An object is taken in whole before anything is written to it: what was typed here meanwhile gets its
//! stamp first. What the tables cannot hold (a folder whose name is taken, a project not here yet, a
//! lock kept here) is recorded next to the value, so that reading it again is no change of the user's.

use super::capture::{self, Mark, Since, take_in_or_apart, unmark};
use super::conflicts::{self, Other};
use super::ids::{self, Part};
use super::objects::{self, Counters, Known, Mode};
use super::snapshot::{self, Snapshot};
use super::waits::{self, Wait};
use super::{days, derived, devices, folders, joining, links, meetings, notepad, notes, past, projects, tracking};
use crate::db::Db;
use crate::db::memo_versions::had_text;
use crate::db::privacy::{TrashedRun, Withdrawn, make_confidential, notes_rev};
use crate::device_sync::exchange::LeftOut;
use crate::device_sync::stamp::{DeviceId, Stamp};
use crate::device_sync::state::{
    Absorbed, BODY, Field, Kind, LINES, Lost, ObjectState, PLACE, PROJECT, Reading, SECRET, Side, TRANSCRIPT, TRASHED, Why,
};
use crate::device_sync::transcript::{self, Sentence, Told};
use crate::device_sync::value::Digest;
use crate::device_sync::wire::{FieldValue, Object};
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
    /// Meetings created or changed, those of the trash included.
    pub meetings: BTreeSet<String>,
    /// Those, here before, some of whose sentences were added, changed, hidden or deleted.
    pub transcripts: BTreeSet<String>,
    /// Meetings deleted for good, with what is left to forget of their runs. Before `meetings`: the id of
    /// one may have been given again.
    pub meetings_gone: Vec<TrashedRun>,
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
        let stays = |id: &String| !later.meetings_gone.iter().any(|run| run.id == *id);
        self.meetings.retain(stays);
        self.transcripts.retain(stays);
        self.withdrawn.extend(later.withdrawn);
        self.notes.extend(later.notes);
        self.notes_gone.extend(later.notes_gone);
        self.meetings.extend(later.meetings);
        self.transcripts.extend(later.transcripts);
        self.meetings_gone.extend(later.meetings_gone);
        self.projects |= later.projects;
        self.folders |= later.folders;
        self.devices |= later.devices;
        self.released.extend(later.released);
        self.gave |= later.gave;
        self
    }

    /// Nothing the interface shows changed.
    pub(crate) fn is_empty(&self) -> bool {
        let Applied { withdrawn, notes, notes_gone, meetings, transcripts, meetings_gone, projects, folders, devices, released, gave: _ } =
            self;
        let nothing_new = notes.is_empty() && meetings.is_empty() && transcripts.is_empty();
        let nothing_gone = notes_gone.is_empty() && meetings_gone.is_empty() && released.is_empty();
        withdrawn.is_empty() && nothing_new && nothing_gone && !(*projects || *folders || *devices)
    }
}

/// Values to write to the tables, by path; `null` takes one away.
#[derive(Debug, Default)]
pub(super) struct Values {
    all: BTreeMap<String, Value>,
    /// Something typed here under the lock is about to be kept in the object: it stays locked.
    pub stays_locked: bool,
    /// The note or the meeting is in the trash for the group, and stays out of it here.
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

    /// The paths that `wanted` selects.
    pub(super) fn paths(&self, wanted: impl Fn(&str) -> bool) -> Vec<String> {
        self.all.keys().filter(|path| wanted(path)).cloned().collect()
    }

    /// Nothing is to be written at `path` any more: what was.
    pub(super) fn take(&mut self, path: &str) -> Option<Value> {
        self.all.remove(path)
    }

    /// What the tables of this device hold of `known` at `path` stays, and is given to the others again.
    pub(super) fn keep_ours(&mut self, known: &mut Known, path: &str) {
        self.all.remove(path);
        if let Some(f) = known.state.f.get_mut(path) {
            (f.l, f.v) = (None, None);
        }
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
    /// The transcripts of a meeting that did not: what they alone have is added to the one that did.
    transcripts: Vec<LostTranscript>,
    /// The sentences of a meeting that came: they are among those that were exchanged, though none is said to be when a
    /// locked one is read.
    heard: Told,
    /// It is a meeting that is not finished here: nothing of it is read nor written, what arrives waits.
    pub busy: bool,
}

/// The transcript of a meeting that did not stay.
pub(super) struct LostTranscript {
    pub sentences: Vec<Sentence>,
    /// Something was said or typed in it here under a lock.
    private: bool,
    /// See [`Lost::s`].
    s: Option<Stamp>,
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
    /// The objects and the parts of them that have just come here: what waits for them is to be written again.
    arrived: Vec<(&'static str, String)>,
    waits: Vec<Wait>,
}

impl Db {
    /// Merges `objects` (checked by `inbound::device_sync`) and writes what changed, in transactions of
    /// about [`SLICE`]. `done` gets what each one did, once it is committed.
    pub(crate) fn sync_apply(&self, objects: &[Object], lang: &str, done: &mut dyn FnMut(Applied)) -> Result<()> {
        let mut order: Vec<&Object> = objects.iter().filter(|o| o.k != Kind::Unknown).collect();
        // An object comes after those it may be in, and the locks before what follows from them: a decision stays replaced
        // in a meeting that is confidential here too, though the others are told that it stands again.
        order.sort_by_key(|o| (o.k, o.lock().is_none()));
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
        if met.busy {
            self.put_off(&mut met, o)?;
        } else {
            self.merge(&mut met, o)?;
        }
        self.write(met)
    }

    /// Keeps `o` until the meeting `met` is finished here. But a lock does not wait: what follows (a summary,
    /// for one) would be asked of an agent.
    fn put_off(&mut self, met: &mut Met, o: &Object) -> Result<()> {
        if let Some(lock) = o.lock()
            && let Some(id) = met.known.here_as().map(String::from)
            && !snapshot::is_locked(self.t, met.known.kind, &id)?
        {
            let alone = Object { k: o.k, u: o.u.clone(), all: false, d: None, f: [(SECRET.to_string(), lock.clone())].into() };
            // Not known to the others yet, it is read whole once it is finished: locked, then.
            let locks = met.known.state.is_unread() || {
                let done = met.known.state.absorb(&alone);
                met.news |= done.changed;
                !done.taken.is_empty()
            };
            if locks {
                self.with_what_follows(Some(lock.s), |w| {
                    let mut withdrawn = Withdrawn::default();
                    make_confidential(w.t, &id, &mut withdrawn)?;
                    derived::withdraw(w, &id, withdrawn, Some(lock.s))
                })?;
                // It was not locked by the user of this device: another one may open it again.
                met.known.state.opened(true);
                self.out.meetings.insert(id);
            }
        }
        met.known.state.put_off(o, self.counters.mode != Mode::Steady);
        Ok(())
    }

    /// Runs `f`, which does to an object what another device did `at`: what that changes in the meetings is as
    /// old ([`Since::With`]).
    pub(super) fn with_what_follows(&mut self, at: Option<Stamp>, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let Some(at) = at else { return f(self) };
        let outer = tracking::follow_from(self.t, Some(at))?;
        let was = notes_rev(self.t)?;
        f(self)?;
        let now = notes_rev(self.t)?;
        if now != was {
            derived::keep_what_came_since(self, at, was, now)?;
        }
        tracking::follow_from(self.t, outer)?;
        Ok(())
    }

    /// The `part` named `uid` of a meeting has just come here.
    pub(super) fn has_come(&mut self, part: Part, uid: &str) {
        self.again.arrived.push((part.as_str(), uid.to_string()));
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
            transcripts: Vec::new(),
            heard: Told::default(),
            busy: false,
        };
        if met.known.gone {
            met.news = capture::take_deletion(self.counters, &mut met.known);
        }
        if let Some(id) = met.known.here_as().map(String::from) {
            if self.is_busy(kind, &id)? {
                met.busy = true;
                return Ok(met);
            }
            let mark = unmark(self.t, kind, &id)?;
            let since = match mark {
                _ if met.known.state.is_unread() => Some(self.untold_since(kind, &id, mark)?),
                // Made again here while it was not finished, once deleted elsewhere: nothing of it was read yet.
                None if met.known.state.f.is_empty() => Some(Since::Written(0)),
                mark => mark.map(Mark::since),
            };
            if let Some(mut since) = since {
                met.first = since == Since::Before;
                // Unless it gives way, planned only: what was read of it for this device alone is as old as it was then.
                if since != Since::Always && met.known.bring_out() {
                    met.first = true;
                    // That it is confidential here, or in the trash, is news to them.
                    met.news = true;
                    since = mark.map_or(Since::Written(0), Mark::since);
                }
                self.take(&mut met, &id, since, mark.is_some_and(|mark| mark.fell_out))?;
            }
            self.merge_what_waited(&mut met)?;
            return Ok(met);
        }
        let Some((id, since)) = self.same_thing(&mut met.known, theirs)? else { return Ok(met) };
        if self.is_busy(kind, &id)? {
            if !met.known.state.is_blank() && !met.known.state.is_dead() {
                let waiting = waiting_object(&met.known);
                met.known.state = ObjectState::default();
                met.known.state.put_off(&waiting, self.counters.mode != Mode::Steady);
            }
            met.known.arrived(id);
            met.busy = true;
            return Ok(met);
        }
        let mark = unmark(self.t, kind, &id)?;
        let since = if since == Since::Before { self.untold_since(kind, &id, mark)? } else { since };
        if met.known.state.is_dead() {
            // Deleted, then made again here.
            self.take(&mut met, &id, Since::Written(mark.unwrap_or_default().at), false)?;
            return Ok(met);
        }
        let waiting = waiting_object(&met.known);
        met.known.state = ObjectState::default();
        met.first = since == Since::Before;
        self.take(&mut met, &id, since, false)?;
        if !waiting.f.is_empty() {
            self.merge(&mut met, &waiting)?;
        }
        Ok(met)
    }

    /// Whether nothing of the object is to be read nor written for now.
    fn is_busy(&self, kind: Kind, id: &str) -> Result<bool> {
        Ok(kind == Kind::Meeting && meetings::is_busy(self.t, id)?)
    }

    /// Merges what arrived while the meeting `met` was not finished here.
    fn merge_what_waited(&mut self, met: &mut Met) -> Result<()> {
        let to_ask = std::mem::take(&mut met.known.state.a);
        for waiting in std::mem::take(&mut met.known.state.q) {
            self.merge(met, &waiting)?;
        }
        if to_ask && (met.known.state.is_dead() || self.goes_to_the_trash(&met.known, &met.values)?) {
            // Asked about, as all that went then was.
            met.known.dying = true;
            self.t.prepare_cached("UPDATE sync_state SET held=1")?.execute([])?;
        }
        Ok(())
    }

    /// Since when the row `id`, which was never told, holds what it does. Another device speaks of it: it was
    /// there before, or it was made since the sync is on (the same file was imported on both, or this database is
    /// an older copy, taken before the object was told).
    fn untold_since(&self, kind: Kind, id: &str, mark: Option<Mark>) -> Result<Since> {
        Ok(match mark {
            // A meeting that is only planned here gives way to the one that took place.
            _ if kind == Kind::Meeting && meetings::is_planned(self.t, id)? => Since::Always,
            Some(Mark { made: true, at, .. }) => Since::Written(at),
            // The host, as its code gave it: it knows better what it is.
            _ if kind == Kind::Device => Since::Always,
            _ => Since::Before,
        })
    }

    /// Takes the row `id` into what is known of the object. `fell_out`: see [`Mark::fell_out`].
    fn take(&mut self, met: &mut Met, id: &str, since: Since, fell_out: bool) -> Result<()> {
        let Some(mut now) = capture::written_here(self.t, id, &met.known)? else { return Ok(()) };
        now.fell_out = fell_out;
        if met.known.kind == Kind::Note {
            past::keep(self.t, id, &now)?;
        }
        let taken = take_in_or_apart(self.counters, &mut met.known, id, &now, since, met.told);
        self.counters.gave |= taken;
        met.news |= taken;
        Ok(())
    }

    /// The row of this device that is the same thing as `known`, not linked to it yet: one of the same
    /// name (a copied database, the same file imported on both), or, once the group is read for the first
    /// time, a project or a folder called the same.
    fn same_thing(&mut self, known: &mut Known, theirs: Option<&Object>) -> Result<Option<(String, Since)>> {
        if known.kind == Kind::Note {
            days::name_the_unnamed(self.t)?;
        }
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
            let now = self.names_in(&other)?;
            let given = other.state.said_anew(other.kind, &before, &now, |clock| self.counters.stamp_after(clock));
            other.save(self.t, self.counters, given)?;
        }
        self.again.arrived.push((known.kind.as_str(), known.uid.clone()));
        Ok(Some((id, since)))
    }

    /// The objects already read whose values name the folder or the project `id` (what is right in it, the notes
    /// and the meetings that cite it), and what they hold.
    fn naming(&self, kind: Kind, id: &str) -> Result<Vec<(Known, Reading)>> {
        let named: &[(Kind, &str)] = match kind {
            Kind::Folder => &[
                (Kind::Folder, "SELECT CAST(id AS TEXT) FROM memo_folders WHERE parent_id=?1"),
                (Kind::Note, "SELECT CAST(id AS TEXT) FROM memos WHERE folder_id=?1"),
            ],
            Kind::Project => &[
                (Kind::Folder, "SELECT CAST(id AS TEXT) FROM memo_folders WHERE project_id=?1 AND parent_id IS NULL"),
                (
                    Kind::Note,
                    "SELECT CAST(id AS TEXT) FROM memos WHERE project_id=?1 AND folder_id IS NULL \
                     UNION SELECT CAST(memo_id AS TEXT) FROM memo_links WHERE kind='project' AND target=?1",
                ),
                (
                    Kind::Meeting,
                    "SELECT id FROM meetings WHERE project_id=?1 \
                     UNION SELECT meeting_id FROM notes WHERE text LIKE '%steno:project/' || ?1 || '%'",
                ),
            ],
            Kind::Device | Kind::Note | Kind::Meeting | Kind::Unknown => &[],
        };
        let mut all = Vec::new();
        for (kind, ids) in named {
            let known = format!("kind='{}' AND here=1 AND state <> '{{}}' AND local_id IN ({ids})", kind.as_str());
            for known in objects::select(self.t, &known, [id])? {
                let now = self.names_in(&known)?;
                all.push((known, now));
            }
        }
        Ok(all)
    }

    /// What the tables hold of `known`: of a meeting, only what may name a project.
    fn names_in(&self, known: &Known) -> Result<Reading> {
        Ok(match known.here_as() {
            Some(id) if known.kind == Kind::Meeting => meetings::read_names(self.t, id, &known.uid)?.reading(),
            _ => self.read(known)?.unwrap_or_default().reading(),
        })
    }

    /// Merges `o` into what is known.
    fn merge(&mut self, met: &mut Met, o: &Object) -> Result<()> {
        let mut mine = self.texts_at_stake(met, o)?;
        let held = self.lines_held_back(met, o)?;
        if self.counters.mode.is_first_reading() {
            joining::keep_ones_own(&mut met.known, o);
        }
        let first = std::mem::take(&mut met.first);
        let untold = if first { joining::meet_the_group(&mut met.known, o, &mut met.values) } else { BTreeMap::new() };
        let private: BTreeSet<String> = met.known.state.f.iter().filter(|(_, f)| f.p).map(|(path, _)| path.clone()).collect();
        let before = if mine.is_empty() { BTreeMap::new() } else { met.known.state.f.clone() };
        let is_known = |path: &String, here: &Digest| {
            let theirs = o.f.get(path).map(|f| Digest::of(&f.v));
            theirs.as_ref() == Some(here) || met.known.state.f.get(path).is_some_and(|f| f.h == *here)
        };
        let only_here: Vec<String> =
            held.iter().filter(|(path, v)| !is_known(path, &Digest::of(v))).map(|(path, _)| path.clone()).collect();
        mine.extend(held);
        let mut done = met.known.state.absorb(o);
        if let Some(theirs) = o.f.get(TRANSCRIPT) {
            met.heard.join(transcript::from_value(&theirs.v).iter().map(|s| (s.print(), s.number())).collect());
        }
        for lost in done.lost.iter_mut().filter(|lost| lost.side == Side::Mine) {
            if untold.get(&lost.path).is_some_and(|s| !met.known.state.went_untold(&lost.path, *s)) {
                lost.s = None;
            }
        }
        let replaced = only_here.into_iter().filter(|path| done.taken.contains(path));
        done.lost.extend(replaced.map(|path| Lost { path, side: Side::Mine, why: Why::Conflict, s: None }));
        met.news |= done.changed;
        if done.took_back {
            self.counters.took_back();
        }
        if let Some(lost) = done.lost.iter().position(|lost| lost.path == BODY) {
            self.ask_the_history(met, o, &before, &mut done, lost)?;
        }
        days::put_together(self.counters, met, o, &before, &mine, &mut done)?;
        if !done.lost.is_empty() {
            let theirs = o.f.iter().map(|(path, f)| (path.clone(), f.v.clone())).collect();
            let whose = |side| if side == Side::Mine { &mine } else { &theirs };
            for lost in &done.lost {
                if met.known.kind == Kind::Meeting && lost.path == TRANSCRIPT {
                    met.transcripts.push(LostTranscript {
                        sentences: whose(lost.side).get(TRANSCRIPT).map(transcript::from_value).unwrap_or_default(),
                        private: lost.side == Side::Mine && private.contains(TRANSCRIPT),
                        s: lost.s,
                    });
                } else {
                    met.lost.extend(Other::of(lost, whose(lost.side), &private));
                }
            }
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

    /// The values of `met` as they are now, when `o` has another version of one of its texts; else none:
    /// nothing is read.
    fn texts_at_stake(&self, met: &Met, o: &Object) -> Result<BTreeMap<String, Value>> {
        let known = &met.known;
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
        // Received just before, and not written yet.
        values.extend(met.values.all.clone());
        Ok(values)
    }

    /// The lines of the meeting `met` that stay here for what they cite, as they are here, when `o` tells of lines.
    fn lines_held_back(&self, met: &Met, o: &Object) -> Result<BTreeMap<String, Value>> {
        match met.known.here_as().filter(|_| met.known.kind == Kind::Meeting && o.f.keys().any(|path| path.starts_with(LINES))) {
            Some(id) => Ok(notepad::held_back(self.t, id)?),
            None => Ok(BTreeMap::new()),
        }
    }

    /// What the tables hold of `known`, `None` when it is not here.
    fn read(&self, known: &Known) -> Result<Option<Snapshot>> {
        match known.here_as() {
            Some(id) => Ok(snapshot::read(self.t, id, known)?),
            None => Ok(None),
        }
    }

    /// Whether `values`, once written, put the note or the meeting `known` in the trash.
    fn goes_to_the_trash(&self, known: &Known, values: &Values) -> Result<bool> {
        let thrown_away = values.get(TRASHED).is_some_and(|v| !v.is_null());
        Ok(match known.here_as() {
            Some(id) if thrown_away => snapshot::is_live(self.t, known.kind, id)?,
            _ => false,
        })
    }

    /// Writes what is to be written to the object, with what waits, and records what the tables hold
    /// instead of a value.
    pub(super) fn write(&mut self, met: Met) -> Result<()> {
        let Met { mut known, mut values, mut news, agreed, mut lost, transcripts, heard, busy, .. } = met;
        if busy {
            return known.save(self.t, self.counters, news);
        }
        // One that whoever deleted the object for good had seen went with it, whatever brings the object back.
        lost.retain(|other| !other.went_with(&known));
        // A text that did not stay is kept in the object, but a note's.
        let kept_in_it = matches!(known.kind, Kind::Project | Kind::Meeting) && lost.iter().any(|other| other.private);
        values.stays_locked = known.state.has_private() || kept_in_it || transcripts.iter().any(|lost| lost.private);
        if known.here && known.state.is_dead() && transcripts.iter().any(|lost| !known.state.went(TRANSCRIPT, lost.s)) {
            // Whoever deleted the meeting had never seen what was said in one of them: it comes back.
            news |= known.state.say_again(known.kind, TRANSCRIPT, self.counters.stamp());
        }
        if known.here && known.state.is_dead() {
            // Deleted elsewhere: it goes once the whole reading is done (`deletions`), unless something kept in it
            // is not known there. Until then its row stays as it is.
            let kept = conflicts::keep_unseen(self, &known, std::mem::take(&mut lost))?;
            news |= (kept || !values.is_empty()) && self.settle(&mut known, &values, None)?;
        }
        if known.state.is_dead() {
            if known.here {
                known.dying = true;
            } else {
                known.state.leave();
                waits::forget(self.t, known.kind, &known.uid)?;
            }
            return known.save(self.t, self.counters, news);
        }
        let was_here = known.here;
        values.add_waiting(&known.state);
        days::keep_claim(self.t, &known, &mut values)?;
        values.stays_locked |= known.state.has_private();
        let thrown_away = self.goes_to_the_trash(&known, &values)?;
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
            news |= self.settle(&mut known, &values, None)?;
        } else if !values.is_empty() || !transcripts.is_empty() {
            // What may take something away from the AI, thus from other meetings.
            let given = [SECRET, TRASHED, PLACE, PROJECT].iter().filter(|path| values.has(path));
            let at = given.filter_map(|path| known.state.f.get(*path)).map(|f| f.s).max();
            self.with_what_follows(at, |w| match known.kind {
                Kind::Device => devices::write(w, &mut known, &values),
                Kind::Project => projects::write(w, &mut known, &values),
                Kind::Folder => folders::write(w, &mut known, &values),
                Kind::Note => {
                    let replaced = lost.iter().any(|other| other.is_replaced_in(known.kind));
                    // The text of a backup may be what it was put back for: it stays within reach.
                    let keep = replaced || w.counters.mode == Mode::Restored;
                    notes::write(w, &mut known, &values, keep)
                }
                Kind::Meeting => meetings::write(w, &mut known, &mut values, &transcripts),
                Kind::Unknown => Ok(()),
            })?;
            news |= self.settle(&mut known, &values, at)?;
        }
        if known.state.w && known.state.m.join(heard) && known.here {
            // What the user of this device took out of the meeting is said of it now, for them alone: it was done under the lock.
            values.stays_locked = true;
            news |= self.settle(&mut known, &values, None)?;
        }
        known.save(self.t, self.counters, news)?;
        // Once it is written: a copy goes where it is, and is as confidential.
        for other in &lost {
            conflicts::keep(self, &known, other)?;
        }
        if known.here && !was_here {
            self.again.arrived.push((known.kind.as_str(), known.uid));
        }
        Ok(())
    }

    /// `values` were just written: what the tables hold instead of one is recorded, and what the write
    /// changed besides is a change of this device, though nobody gave it now: it only comes from putting together what
    /// several did. A lock it brought, and what that deletes, follow from what another device did `at`. Whether there was
    /// some.
    fn settle(&mut self, known: &mut Known, values: &Values, at: Option<Stamp>) -> Result<bool> {
        let read = self.read(known)?.unwrap_or_default();
        known.remember(&read);
        if let Some(id) = known.here_as().filter(|_| known.kind == Kind::Note) {
            past::keep(self.t, id, &read)?;
        }
        let mut now = read.reading();
        // A folder that is not here is held back by the lock of what it waits for.
        now.locked |= !known.here && folders::waits_for_something_locked(self.t, known)?;
        let typed_under_a_lock = values.stays_locked || known.state.has_private();
        let left = known.state.follow(known.kind, &now);
        let other = known.state.settle(known.kind, &now, |path| values.get(path).cloned());
        // Public again by another device: what little was given under the lock is told.
        let mut news = known.state.opened(now.locked) | left;
        self.counters.gave |= news;
        if other {
            let (kind, mut stamp) = (known.kind, None);
            // Without a lock, what quotes sentences went with one of them.
            let went_with_it = |path: &str| now.locked || !kind.quotes_the_transcript(path);
            let ends = |path: &str| now.of(path).is_none() && kind.ends_with_the_lock(path) && went_with_it(path);
            let counters = &mut *self.counters;
            news |= known.state.notice(kind, &now, |path, was| match (at, was) {
                (Some(at), _) if path == SECRET || ends(path) => derived::following(at, was, counters),
                // What someone else gives meanwhile, not knowing, is later, and whoever deleted the object having seen
                // what it was misses nothing. Of a text, others take what this device gave it for all it had given before.
                (_, Some(was)) if !kind.is_text(path) => counters.stamp_instead_of(was),
                _ => match read.was_written_at(path) {
                    Some(at) => counters.stamp_of(at, 0),
                    None => *stamp.get_or_insert_with(|| counters.stamp()),
                },
            });
        }
        if !typed_under_a_lock && known.kind != Kind::Folder {
            // What a lock received changed besides was not typed here: it does not keep the object locked.
            known.state.unlock();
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
        met.news |= self.settle(&mut met.known, &met.values, None)?;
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
            // Two devices may not know the same of it: a project counts for more than none, as its digest does.
            let s = self.counters.stamp_instead_of(was.s);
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
        if met.known.state.is_blank() && !met.known.here {
            return Ok(());
        }
        if met.busy || met.known.state.is_dead() {
            return self.write(met);
        }
        let known = met.known.clone();
        let before = self.read(&known)?.map(|s| s.values);
        let said = std::mem::take(&mut self.out);
        self.write(met)?;
        let note = known.number().filter(|_| known.here && kind == Kind::Note);
        if let Some(row) = known.here_as()
            && self.read(&known)?.map(|s| s.values) == before
        {
            if let Some(id) = note {
                self.out.notes.remove(&id);
            }
            self.out.meetings.remove(row);
            (self.out.projects, self.out.folders, self.out.devices) = (false, false, false);
        }
        if let Some(id) = note
            && let Some(local) = links::relink(self.t, id, &mut self.out.withdrawn)?
        {
            for (for_kind, for_uid) in &local.waits {
                waits::add(self.t, for_kind, for_uid, &known)?;
            }
            self.out.notes.insert(id);
        }
        if let Some(row) = known.here_as().filter(|_| kind == Kind::Meeting)
            && notepad::relink(self.t, &known, row)?
        {
            self.out.meetings.insert(row.to_string());
        }
        self.out = said.then(std::mem::take(&mut self.out));
        Ok(())
    }

    /// What waits for the object named `uid` is to be written again, though it is not here.
    pub(super) fn look_again(&mut self, kind: Kind, uid: String) {
        self.again.arrived.push((kind.as_str(), uid));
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
            self.again.waits = waits::of(self.t, kind, &uid)?;
        }
    }
}

/// An object that is not here, as it was received: its values wait.
fn waiting_object(known: &Known) -> Object {
    let field = |f: &Field| FieldValue { s: f.s, v: f.v.clone().unwrap_or_default(), b: f.b.clone(), o: f.o.clone(), a: f.a.clone() };
    Object {
        k: known.kind,
        u: known.uid.clone(),
        all: true,
        d: known.state.d.clone(),
        f: known.state.f.iter().map(|(path, f)| (path.clone(), field(f))).collect(),
    }
}
