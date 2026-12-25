//! Which of the user's computers keeps a folder of Markdown files (`crate::memo_sync`).
//!
//! A cloud drive, or git, may bring the same folder to two computers of the group. Were both to write it, each change
//! would come to each of them twice, by two ways of different speeds, and pass for a conflict. So each one says what it
//! keeps, with the rest of what a device says of itself (`devices.rs`), and a link here gives way to another device that
//! keeps the same: it is paused, its files left as they are, while its notes go on being exchanged.
//!
//! Two folders are taken for the same one when the files of this one hold notes that the other device keeps. Of two that
//! keep the same, the one that has for longer goes on, unless the user says otherwise. Nothing resumes by itself: the user
//! has this device keep the folder again ([`Db::sync_keep_folder`]).
//!
//! This is looked at before anything is written to a folder: a note that leaves what a link keeps has its file removed, and
//! one that comes to it gets one. So the first pass of a link reads the files, then asks ([`Db::sync_first_look`]); and no
//! folder is touched while the group is read for the first time, at the end of which the files say the same
//! ([`Db::sync_meet_folders`]).
//!
//! The user may have a device keep a folder while the one that did is off. That one gets the files back, from the cloud drive or
//! git, before it hears of it from the group, for as long as the two are not on at once: so it is left word of it in the folder
//! too ([`Claim`], [`Db::sync_heed`]).

use super::apply::{Applied, Work};
use super::folders::{self, Spot};
use super::ids;
use super::objects::{self, Mode};
use crate::core::imported_folder_name;
use crate::db::Db;
use crate::db::links::MEMO_CONFIDENTIAL;
use crate::db::memo_folders::{folder_for_path, subtree_sql};
use crate::db::memo_sync::scope_taken;
use crate::db::memos::{MemoChange, update_memo_in};
use crate::db::privacy::project_flags;
use crate::db::rows::{utc_in, utc_rfc3339};
use crate::device_sync::stamp::Stamp;
use crate::device_sync::state::Kind;
use crate::inbound::device_sync::{MAX_COPIES, MAX_MIRRORS, MAX_PLACE_CHARS, MAX_TAKEN, is_place};
use crate::model::MemoSyncState;
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

/// What a device keeps in a folder of Markdown files, as it tells the others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Mirror {
    /// The project or the folder of notes, as the group names it.
    pub of: String,
    /// Since when it keeps it, of those that say they do.
    pub since: String,
    /// The devices the user took it from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<String>,
    /// The copies of attachments that Khairan wrote there. Told from the user's own files, they are removed in their time (their
    /// note becomes confidential, say) by the device that takes the folder next.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrote: Vec<Written>,
}

/// A copy of an attachment that Khairan wrote in a folder.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Written {
    /// Its note, as the group names it.
    pub of: String,
    /// Where it is in the folder.
    pub at: String,
    /// The SHA-256 of what it holds.
    pub is: String,
}

/// What a device says it keeps in a folder: to the group, or in the folder itself (`crate::memo_sync::claims`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Claim {
    pub device: String,
    #[serde(flatten)]
    pub mirror: Mirror,
}

/// How far from now a device may say, in a folder, that it has kept it since, in seconds: no clock in use is a day ahead, and
/// anyone who can write in the folder can write that too.
const MAX_AHEAD: i64 = 24 * 60 * 60;

/// What the user said of a folder that the device `me`, which keeps `mine`, and the device `them`, which keeps `theirs`,
/// both keep: whether `me` leaves it. `None`: nothing. `apart`: the devices that keep the same notes in another folder.
fn as_told(mine: &Mirror, apart: &[String], me: &str, theirs: &Mirror, them: &str) -> Option<bool> {
    let is_one_of = |all: &[String], id: &str| all.iter().any(|one| one == id);
    if theirs.since > mine.since && is_one_of(&theirs.from, me) {
        return Some(true);
    }
    let is_ours = is_one_of(apart, them) || (mine.since > theirs.since && is_one_of(&mine.from, them));
    is_ours.then_some(false)
}

/// Whether `me` leaves the folder to `them` ([`as_told`]): the one that has it for less long, when nobody said.
pub(super) fn gives_way(mine: &Mirror, apart: &[String], me: &str, theirs: &Mirror, them: &str) -> bool {
    as_told(mine, apart, me, theirs, them).unwrap_or_else(|| (theirs.since.as_str(), them) < (mine.since.as_str(), me))
}

/// An instant later than all that `others` say, whatever their clocks: of two that keep a folder, that one came last.
fn later_than<'a>(others: impl Iterator<Item = &'a Mirror>) -> String {
    let seconds = |since: &str| khairan_protocol::parse_rfc3339(since).map_or(0, |at| at.timestamp().as_second());
    let last = others.map(|theirs| seconds(&theirs.since)).max().unwrap_or(0);
    let now = jiff::Timestamp::now().as_second();
    utc_in((last + 1 - now).max(0))
}

/// What a link keeps, by its id here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Root {
    Project(i64),
    Folder(i64),
}

impl Root {
    /// The project or the folder named `uid`, when it is here.
    fn named(t: &Connection, uid: &str) -> rusqlite::Result<Option<Root>> {
        let here = |kind| Ok::<_, rusqlite::Error>(ids::local_of(t, kind, uid)?.and_then(|id| id.parse().ok()));
        Ok(match here(Kind::Project)? {
            Some(id) => Some(Root::Project(id)),
            None => here(Kind::Folder)?.map(Root::Folder),
        })
    }

    /// The project it is in, or is.
    fn project(self, t: &Connection) -> rusqlite::Result<Option<i64>> {
        match self {
            Root::Project(id) => Ok(Some(id)),
            Root::Folder(id) => {
                Ok(t.prepare_cached("SELECT project_id FROM memo_folders WHERE id=?1")?.query_row([id], |r| r.get(0)).optional()?.flatten())
            }
        }
    }

    /// Whether it holds what is in `folder`, or at the root of `project`.
    fn holds(self, t: &Connection, project: Option<i64>, folder: Option<i64>) -> rusqlite::Result<bool> {
        match (self, folder) {
            (Root::Project(id), _) => Ok(project == Some(id)),
            (Root::Folder(id), Some(folder)) => {
                t.prepare_cached(&format!("SELECT ?2 IN ({})", subtree_sql(1)))?.query_row([id, folder], |r| r.get(0))
            }
            (Root::Folder(_), None) => Ok(false),
        }
    }

    /// Whether one of the two is the other, or is in it.
    fn meets(self, t: &Connection, other: Root) -> rusqlite::Result<bool> {
        let is_in = |one: Root, other: Root| match one {
            Root::Project(id) => Ok(other == Root::Project(id)),
            Root::Folder(id) => other.holds(t, one.project(t)?, Some(id)),
        };
        Ok(is_in(self, other)? || is_in(other, self)?)
    }

    /// The name it has in the tables, which it keeps when the group is left.
    fn kept_name(self, t: &Connection) -> rusqlite::Result<Option<String>> {
        let (kind, id) = match self {
            Root::Project(id) => (Kind::Project, id),
            Root::Folder(id) => (Kind::Folder, id),
        };
        ids::kept_name(t, kind, &id.to_string())
    }
}

/// What another device keeps.
struct Theirs {
    said: Claim,
    /// What the user calls that device.
    name: String,
    /// `None`: it is not here.
    root: Option<Root>,
}

/// What the other devices of the group keep, the one that has for the longest first.
fn others(t: &Connection, me: &str) -> Result<Vec<Theirs>> {
    let rows: Vec<(String, String, String)> = t
        .prepare_cached(
            "SELECT id, name, mirrors FROM sync_devices WHERE id <> ?1 AND removed_at IS NULL AND mirrors <> '[]' \
             AND EXISTS (SELECT 1 FROM sync_devices WHERE id = ?1 AND removed_at IS NULL)",
        )?
        .query_map([me], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut all = Vec::new();
    for (device, name, mirrors) in rows {
        for mirror in read_list::<Mirror>(&mirrors)? {
            let root = Root::named(t, &mirror.of)?;
            all.push(Theirs { said: Claim { device: device.clone(), mirror }, name: name.clone(), root });
        }
    }
    all.sort_by(|a, b| (&a.said.mirror.since, &a.said.device).cmp(&(&b.said.mirror.since, &b.said.device)));
    Ok(all)
}

/// Of `all`, that keep the same, the one that goes on once each has heard of the others: they may not have yet.
fn who_goes_on<'a>(all: impl IntoIterator<Item = &'a Theirs>) -> Option<&'a Theirs> {
    let leaves = |one: &Theirs, to: &Theirs| gives_way(&one.said.mirror, &[], &one.said.device, &to.said.mirror, &to.said.device);
    all.into_iter().reduce(|best, one| if leaves(best, one) { one } else { best })
}

const UNREADABLE: &str = "état de la synchronisation illisible";

fn read_list<T: serde::de::DeserializeOwned>(json: &str) -> Result<Vec<T>> {
    serde_json::from_str(json).context(UNREADABLE)
}

/// Whether `me` and the device `id` are both of the group still.
fn are_together(t: &Connection, me: &str, id: &str) -> rusqlite::Result<bool> {
    t.prepare_cached("SELECT count(*) = 2 FROM sync_devices WHERE id IN (?1, ?2) AND removed_at IS NULL")?.query_row([me, id], |r| r.get(0))
}

/// A link of this device, whose notes may be told.
struct Link {
    id: i64,
    root: Root,
    state: MemoSyncState,
    /// A pass of it ended: its files hold its notes.
    passed: bool,
    mirror: Mirror,
    /// The devices that keep the same notes in another folder.
    apart: Vec<String>,
    /// The device it gave way to, and what that one keeps there.
    left_to: Option<Claim>,
}

/// The copies that Khairan wrote in the folder of the link `link` ([`Mirror::wrote`]): this device, and `theirs`, those that it
/// was just taken from. Nothing is told of a confidential note.
fn copies_there(t: &Connection, link: i64, theirs: &str) -> rusqlite::Result<Vec<Written>> {
    let mut st = t.prepare_cached(&format!(
        "SELECT memos.uid, w.path, w.sha256 FROM memo_sync_attachments w JOIN memos ON memos.id = w.memo_id \
         WHERE w.link_id = ?1 AND w.written = 1 AND memos.uid IS NOT NULL AND NOT {MEMO_CONFIDENTIAL} \
         UNION SELECT w.value ->> 'of', w.value ->> 'at', w.value ->> 'is' FROM json_each(?2) w \
         LEFT JOIN memos ON memos.uid = w.value ->> 'of' WHERE memos.id IS NULL OR NOT {MEMO_CONFIDENTIAL} ORDER BY 2, 1"
    ))?;
    let all = st.query_map(params![link, theirs], |r| Ok(Written { of: r.get(0)?, at: r.get(1)?, is: r.get(2)? }))?;
    // A name that the others would refuse is not told: the rest would be refused with it.
    all.filter(|w| w.as_ref().map_or(true, |w| is_place(&w.at, MAX_PLACE_CHARS))).take(MAX_COPIES).collect()
}

fn links(t: &Connection) -> Result<Vec<Link>> {
    type Told = (String, String, String, Option<String>, String);
    type Row = (i64, Option<i64>, Option<i64>, String, bool, Told);
    let rows: Vec<Row> = t
        .prepare_cached(
            "SELECT l.id, l.project_id, l.folder_id, l.state, l.last_sync_at IS NOT NULL, coalesce(l.kept_since, l.created_at), \
             l.took_from, l.apart_from, l.left_to, coalesce(l.copies_there, '[]') \
             FROM memo_sync_links l LEFT JOIN memo_folders f ON f.id = l.folder_id \
             LEFT JOIN projects p ON p.id = coalesce(l.project_id, f.project_id) \
             WHERE coalesce(p.confidential, 0) = 0 AND coalesce(f.private, 0) = 0 ORDER BY l.id",
        )?
        .query_map([], |r| {
            let told = (r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?);
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, told))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut all = Vec::with_capacity(rows.len());
    for (id, project, folder, state, passed, (since, from, apart, left_to, copies)) in rows {
        let (root, kind, of) = match (project, folder) {
            (Some(project), _) => (Root::Project(project), Kind::Project, project),
            (None, Some(folder)) => (Root::Folder(folder), Kind::Folder, folder),
            (None, None) => continue,
        };
        let Some(of) = ids::uid_of(t, kind, &of.to_string())? else { continue };
        let since = khairan_protocol::parse_rfc3339(&since).map_or_else(|| utc_in(0), |at| utc_rfc3339(at.timestamp()));
        let mirror = Mirror { of, since, from: read_list(&from)?, wrote: copies_there(t, id, &copies)? };
        let left_to = left_to.as_deref().map(serde_json::from_str).transpose().context(UNREADABLE)?;
        all.push(Link { id, root, state: MemoSyncState::parse(&state), passed, mirror, apart: read_list(&apart)?, left_to });
    }
    Ok(all)
}

impl Link {
    /// Whether this device keeps the folder, as far as the others are to know.
    fn is_kept(&self) -> bool {
        !matches!(self.state, MemoSyncState::PausedElsewhere | MemoSyncState::PausedConfidential)
    }

    fn gives_way(&self, me: &str, theirs: &Theirs) -> bool {
        gives_way(&self.mirror, &self.apart, me, &theirs.said.mirror, &theirs.said.device)
    }

    /// Whether the user said that this device keeps its folder, whatever `theirs` is.
    fn is_ours(&self, me: &str, theirs: &Theirs) -> bool {
        as_told(&self.mirror, &self.apart, me, &theirs.said.mirror, &theirs.said.device) == Some(false)
    }

    fn meets(&self, t: &Connection, theirs: &Theirs) -> rusqlite::Result<bool> {
        theirs.root.map_or(Ok(false), |root| self.root.meets(t, root))
    }

    /// Leaves the folder to the device that said `claim`: its files stay as they are.
    fn give_way(&mut self, t: &Connection, claim: &Claim) -> Result<()> {
        self.state = MemoSyncState::PausedElsewhere;
        self.left_to = Some(claim.clone());
        t.prepare_cached(
            "UPDATE memo_sync_links SET state=?2, left_to=?3, pending_deletions=0, last_error=NULL, file_errors='[]' WHERE id=?1",
        )?
        .execute(params![self.id, self.state.as_str(), serde_json::to_string(claim)?])?;
        Ok(())
    }

    /// Goes on although `others` keep the same notes: beside them, in another folder (`apart`), and none of them gives way
    /// to it either; or instead of them, and of those that they took it from, with the copies they made there. Of each, what
    /// the user said last is what counts.
    fn goes_on(&mut self, t: &Connection, me: &str, others: &[&Claim], apart: bool) -> Result<()> {
        if others.is_empty() {
            return Ok(());
        }
        let mut named: Vec<String> = Vec::new();
        for theirs in others {
            // Another folder of the same notes is no part of this, whatever the device that keeps it had before.
            let before = theirs.mirror.from.iter().filter(|id| !apart && !self.apart.contains(id));
            named.extend(before.chain([&theirs.device]).cloned());
        }
        let (said, before) = if apart { (&mut self.apart, &mut self.mirror.from) } else { (&mut self.mirror.from, &mut self.apart) };
        for id in named.into_iter().filter(|id| id != me) {
            before.retain(|one| *one != id);
            said.retain(|one| *one != id);
            said.push(id);
        }
        // The last ones, when that is more than may be told.
        said.drain(..said.len().saturating_sub(MAX_TAKEN));
        if !apart {
            let wrote: BTreeSet<&Written> = others.iter().flat_map(|theirs| &theirs.mirror.wrote).chain(&self.mirror.wrote).collect();
            let wrote = serde_json::to_string(&wrote)?;
            t.prepare_cached("UPDATE memo_sync_links SET copies_there=?2 WHERE id=?1")?.execute(params![self.id, wrote])?;
            self.mirror.wrote = copies_there(t, self.id, &wrote)?;
        }
        let since = later_than(others.iter().map(|theirs| &theirs.mirror));
        self.mirror.since = since.max(std::mem::take(&mut self.mirror.since));
        t.prepare_cached("UPDATE memo_sync_links SET took_from=?2, apart_from=?3, kept_since=?4 WHERE id=?1")?.execute(params![
            self.id,
            serde_json::to_string(&self.mirror.from)?,
            serde_json::to_string(&self.apart)?,
            self.mirror.since
        ])?;
        Ok(())
    }

    /// What another device keeps there, or kept, when it is here.
    fn root_of_theirs(&self, t: &Connection) -> rusqlite::Result<Option<Root>> {
        self.left_to.as_ref().map(|claim| Root::named(t, &claim.mirror.of)).transpose().map(Option::flatten)
    }

    /// From now on it is of what another device kept there, once the notes that its files hold are in that, and none is
    /// where it was linked. `false`: another link here has it, or some of it.
    fn follows_its_notes(&mut self, t: &Connection) -> Result<bool> {
        let Some(root) = self.root_of_theirs(t)? else { return Ok(true) };
        if self.root.meets(t, root)? || Places::of_link(t, self.id)?.meet(t, Some(self.root))? {
            return Ok(true);
        }
        let (project, folder) = match root {
            Root::Project(id) => (Some(id), None),
            Root::Folder(id) => (None, Some(id)),
        };
        if scope_taken(t, project, folder)? {
            return Ok(false);
        }
        t.prepare_cached("UPDATE memo_sync_links SET project_id=?2, folder_id=?3 WHERE id=?1")?
            .execute(params![self.id, project, folder])?;
        self.root = root;
        Ok(true)
    }

    /// The user has this device, `me`, keep the folder again: instead of `others`, or beside them (`apart`).
    fn is_kept_again(&mut self, t: &Connection, me: &str, others: &[Theirs], apart: bool) -> Result<()> {
        // Another folder that never passed is of what it was linked to: no note here has its file in it.
        if (self.passed || !apart) && !self.follows_its_notes(t)? {
            bail!(TAKEN);
        }
        let left_to = self.left_to.take();
        // Whatever became of it since: what it left in the folder may be there still.
        let mut same: Vec<&Claim> = left_to.iter().collect();
        for theirs in others {
            if left_to.as_ref().is_some_and(|claim| claim.mirror.of == theirs.said.mirror.of) || self.meets(t, theirs)? {
                same.push(&theirs.said);
            }
        }
        // No other device wrote in another folder.
        t.prepare_cached("UPDATE memo_sync_links SET copies_there=NULL WHERE id=?1 AND ?2")?.execute(params![self.id, apart])?;
        self.goes_on(t, me, &same, apart)?;
        self.state = MemoSyncState::Syncing;
        t.prepare_cached("UPDATE memo_sync_links SET state=?2, left_to=NULL WHERE id=?1")?
            .execute(params![self.id, self.state.as_str()])?;
        Ok(())
    }

    /// Where the notes its files hold are for the group, which was just read: those it knows.
    fn places(&self, t: &Connection) -> Result<Places> {
        let mut st = t.prepare_cached(
            "SELECT DISTINCT json_type(o.state, '$.f.place.l') IS NOT NULL, json_extract(o.state, '$.f.place.v'), m.project_id, m.folder_id \
             FROM memo_sync_files f JOIN memos m ON m.id = f.memo_id \
             JOIN sync_objects o ON o.kind = 'note' AND o.local_id = CAST(f.memo_id AS TEXT) AND o.here = 1 \
             WHERE f.link_id=?1 AND f.rel_path IS NOT NULL AND json_type(o.state, '$.f.place') IS NOT NULL",
        )?;
        type Row = (bool, Option<String>, Place);
        let rows = st.query_map([self.id], |r| Ok((r.get(0)?, r.get(1)?, (r.get(2)?, r.get(3)?))))?;
        let mut places = Places::default();
        for row in rows {
            let (waits, place, here): Row = row?;
            if !waits {
                places.at.push(here);
            } else if let Some(place) = place
                && let Spot::Here { project, folder } = folders::find(t, &serde_json::from_str::<Value>(&place)?)?
            {
                places.at.push((project, folder));
            }
        }
        Ok(places)
    }

    /// The notes its files hold that the group does not know: each with the folder of its file, below that of the link.
    fn only_here(&self, t: &Connection) -> Result<Vec<(i64, String)>> {
        let mut st = t.prepare_cached(
            "SELECT m.id, f.rel_path, m.project_id, m.folder_id FROM memo_sync_files f JOIN memos m ON m.id = f.memo_id \
             LEFT JOIN sync_objects o ON o.kind = 'note' AND o.local_id = CAST(f.memo_id AS TEXT) AND o.here = 1 \
             WHERE f.link_id=?1 AND f.rel_path IS NOT NULL AND m.deleted_at IS NULL AND coalesce(o.state, '{}') = '{}' ORDER BY m.id",
        )?;
        let rows = st.query_map([self.id], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, (r.get(2)?, r.get(3)?))))?;
        let mut notes = Vec::new();
        for row in rows {
            let (id, path, (project, folder)): (i64, String, Place) = row?;
            if self.root.holds(t, project, folder)? {
                notes.push((id, path.rsplit_once('/').map_or(String::new(), |(dir, _)| dir.to_string())));
            }
        }
        Ok(notes)
    }
}

/// Why a link cannot be of what another device kept in its folder.
const TAKEN: &str = "ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un";

/// The project and the folder of a note.
type Place = (Option<i64>, Option<i64>);

/// Where the notes that some files hold are.
#[derive(Default)]
struct Places {
    /// Each place once.
    at: Vec<Place>,
    /// One of the notes is not here.
    is_one_unknown: bool,
}

impl Places {
    /// Of the notes `uids`, those in the trash included.
    fn of(t: &Connection, uids: &[String]) -> Result<Places> {
        let mut st = t.prepare_cached(
            "SELECT DISTINCT m.id IS NULL, m.project_id, m.folder_id FROM json_each(?1) f LEFT JOIN memos m ON m.uid = f.value",
        )?;
        let rows = st.query_map([serde_json::to_string(uids)?], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
        let mut places = Places::default();
        for row in rows {
            match row? {
                (true, _) => places.is_one_unknown = true,
                (false, at) => places.at.push(at),
            }
        }
        Ok(places)
    }

    /// Of the notes that the files of the link `link` hold.
    fn of_link(t: &Connection, link: i64) -> rusqlite::Result<Places> {
        let mut st = t.prepare_cached(
            "SELECT DISTINCT m.project_id, m.folder_id FROM memo_sync_files f JOIN memos m ON m.id = f.memo_id \
             WHERE f.link_id=?1 AND f.rel_path IS NOT NULL AND m.deleted_at IS NULL",
        )?;
        let at = st.query_map([link], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(Places { at, is_one_unknown: false })
    }

    /// Whether one of the notes is in `root`.
    fn meet(&self, t: &Connection, root: Option<Root>) -> rusqlite::Result<bool> {
        let Some(root) = root else { return Ok(false) };
        for (project, folder) in &self.at {
            if root.holds(t, *project, *folder)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Whether a file of a folder that this device keeps holds the note `id`: where it is says where its file is.
pub(super) fn holds(t: &Connection, id: i64) -> rusqlite::Result<bool> {
    t.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM memo_sync_files f JOIN memo_sync_links l ON l.id = f.link_id \
         WHERE f.memo_id=?1 AND f.rel_path IS NOT NULL AND l.state NOT IN (?2, ?3))",
    )?
    .query_row(params![id, MemoSyncState::PausedElsewhere.as_str(), MemoSyncState::PausedConfidential.as_str()], |r| r.get(0))
}

/// A note held by a file, whose place is to be settled once it is known which device keeps each folder.
#[derive(Debug)]
enum Held {
    /// The group may have it elsewhere: it goes there with the folder of another device, or stays where its file is.
    Known(i64),
    /// The group does not know it, and another device keeps its folder, whose notes are in `root`: it joins them there, in the
    /// folder of its file, `dir`. That device takes the file for that of this very note then, not of a new one.
    New { id: i64, root: Root, dir: String },
}

impl Held {
    fn settle(&self, w: &mut Work<'_>) -> Result<()> {
        let t = w.t;
        match self {
            Held::Known(id) if holds(t, *id)? => w.is_there_now(Kind::Note, *id),
            Held::Known(id) => match objects::by_local(t, Kind::Note, &id.to_string())? {
                Some(known) => w.retry(Kind::Note, &known.uid),
                None => Ok(()),
            },
            Held::New { id, root, dir } => {
                let project = root.project(t)?;
                let flags = project.map(|project| project_flags(t, project)).transpose()?.flatten();
                if flags.is_some_and(|(confidential, archived)| confidential || archived) {
                    return Ok(());
                }
                let names: Vec<String> = dir.split('/').filter_map(imported_folder_name).collect();
                let folder = folder_for_path(t, project, if let Root::Folder(id) = root { Some(*id) } else { None }, &names)?;
                let place = MemoChange { project_id: Some(project), folder_id: Some(folder), keep_date: true, ..Default::default() };
                let (_, done) = update_memo_in(t, *id, &place)?;
                w.out.withdrawn.push(done.withdrawn);
                w.out.notes.insert(*id);
                w.out.folders = true;
                Ok(())
            }
        }
    }
}

/// The whole group was just read for the first time. A folder of this device whose files hold notes that another one keeps is
/// left to it, whichever has it for longer: the group's notes are where that one has them. Which notes are to be settled.
fn meet_the_group(t: &Connection, me: &str) -> Result<Vec<Held>> {
    let (others, mut links) = (others(t, me)?, links(t)?);
    for link in links.iter_mut().filter(|link| link.is_kept() && link.passed) {
        let (places, mut keeper, mut beside) = (link.places(t)?, None, Vec::new());
        for theirs in others.iter().filter(|theirs| !link.is_ours(me, theirs)) {
            if places.meet(t, theirs.root)? {
                keeper = Some(theirs);
                break;
            }
            if link.meets(t, theirs)? {
                beside.push(&theirs.said);
            }
        }
        match keeper {
            Some(theirs) => link.give_way(t, &theirs.said)?,
            None => link.goes_on(t, me, &beside, true)?,
        }
    }
    let mut st = t.prepare_cached(
        "SELECT f.memo_id FROM memo_sync_files f JOIN sync_objects o ON o.kind = 'note' AND o.local_id = CAST(f.memo_id AS TEXT) \
         AND o.here = 1 WHERE f.rel_path IS NOT NULL AND o.pending = 1 ORDER BY f.memo_id",
    )?;
    let mut held = st.query_map([], |r| r.get(0).map(Held::Known))?.collect::<rusqlite::Result<Vec<_>>>()?;
    for link in &links {
        let Some(root) = link.root_of_theirs(t)? else { continue };
        if !link.root.meets(t, root)? {
            held.extend(link.only_here(t)?.into_iter().map(|(id, dir)| Held::New { id, root, dir }));
        }
    }
    Ok(held)
}

/// The name of the device that keeps a folder left to the one that said `claim`: the one of `others` that keeps the same, or
/// some of it, or what it is in. `None`: none does any more.
fn keeper(t: &Connection, claim: &Claim, others: &[Theirs]) -> Result<Option<String>> {
    let (root, mut same) = (Root::named(t, &claim.mirror.of)?, Vec::new());
    for one in others {
        let meets = match (root, one.root) {
            (Some(a), Some(b)) => a.meets(t, b)?,
            _ => false,
        };
        if meets || one.said.mirror.of == claim.mirror.of {
            same.push(one);
        }
    }
    if let Some(one) = who_goes_on(same) {
        return Ok(Some(one.name.clone()));
    }
    // It said so in the folder, and what it tells the group did not come yet.
    let said = "SELECT d.name, json_extract(o.state, '$.f.mirrors.s') FROM sync_devices d \
                LEFT JOIN sync_objects o ON o.kind = 'device' AND o.uid = d.id WHERE d.id = ?1 AND d.removed_at IS NULL";
    let said: Option<(String, Option<String>)> =
        t.prepare_cached(said)?.query_row([&claim.device], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let since = khairan_protocol::parse_rfc3339(&claim.mirror.since).map_or(0, |at| at.timestamp().as_millisecond());
    let is_heard = |stamp: Option<String>| stamp.and_then(|s| Stamp::parse(&s)).is_some_and(|s| s.is_since(since));
    Ok(said.filter(|(_, stamp)| !is_heard(stamp.clone())).map(|(name, _)| name))
}

/// The links whose files hold notes that all went to what another device keeps there are of that from now on.
fn follow_the_notes(t: &Connection) -> Result<()> {
    for link in &mut links(t)?.into_iter().filter(|link| link.passed).collect::<Vec<_>>() {
        // When another link here has it, the user hears of it when taking the folder back.
        link.follows_its_notes(t)?;
    }
    Ok(())
}

/// The group is about to be left, and its names forgotten: a folder that another device kept is of what it kept there.
pub(super) fn leave(t: &Connection) -> Result<()> {
    for link in &mut links(t)?.into_iter().filter(|link| link.left_to.is_some()).collect::<Vec<_>>() {
        link.follows_its_notes(t)?;
        let name = link.root_of_theirs(t)?.map(|root| root.kept_name(t)).transpose()?.flatten();
        let left_to = name.zip(link.left_to.take()).map(|(of, claim)| Claim { mirror: Mirror { of, ..claim.mirror }, ..claim });
        let left_to = left_to.map(|claim| serde_json::to_string(&claim)).transpose()?;
        t.prepare_cached("UPDATE memo_sync_links SET left_to=?2 WHERE id=?1")?.execute(params![link.id, left_to])?;
    }
    Ok(())
}

/// What a look at the folders found.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct KeptFolders {
    /// The other devices are to hear of it.
    pub news: bool,
    /// None is touched yet: the group is being read for the first time.
    pub wait: bool,
    /// The links that gave way, each with the name of the device that keeps the folder: `None` when none does any more.
    pub elsewhere: Vec<(i64, Option<String>)>,
}

/// Says what this device keeps. Whether that is new.
fn tell(t: &Connection, me: &str, links: &[Link]) -> Result<bool> {
    let mut kept: Vec<Mirror> = links.iter().filter(|l| l.is_kept()).map(|l| l.mirror.clone()).take(MAX_MIRRORS).collect();
    let mut left = MAX_COPIES;
    for mirror in &mut kept {
        mirror.wrote.truncate(left);
        left -= mirror.wrote.len();
    }
    let kept = serde_json::to_string(&kept)?;
    Ok(t.prepare_cached("UPDATE sync_devices SET mirrors=?2 WHERE id=?1 AND mirrors<>?2")?.execute([me, &kept])? > 0)
}

impl Db {
    /// Looks at what the devices keep, once in a while, when something came and before a pass: a link that keeps the same
    /// folder as another device gives way when that one has for longer, or was given it, and what this device keeps is
    /// told. Nothing is decided while the group is read for the first time: what is the same thing is not known yet.
    pub(crate) fn sync_settle_folders(&self) -> Result<KeptFolders> {
        let is_any = "SELECT EXISTS (SELECT 1 FROM memo_sync_links) \
                      OR EXISTS (SELECT 1 FROM sync_devices d JOIN sync_state s ON s.device = d.id WHERE d.mirrors <> '[]')";
        if !self.with(|c| c.prepare_cached(is_any)?.query_row([], |r| r.get::<_, bool>(0)))? {
            return Ok(KeptFolders::default());
        }
        let settled = self.with_sync(|t, counters| {
            if counters.mode.is_first_reading() {
                return Ok(KeptFolders { wait: true, ..Default::default() });
            }
            let me = counters.device.to_string();
            let (others, mut links) = (others(t, &me)?, links(t)?);
            let mut elsewhere = Vec::new();
            for link in &mut links {
                // The files of one that never passed say first whether it is the same folder.
                if link.is_kept() && link.passed {
                    let mut to = Vec::new();
                    for theirs in &others {
                        if link.meets(t, theirs)? && link.gives_way(&me, theirs) {
                            to.push(theirs);
                        }
                    }
                    if let Some(theirs) = who_goes_on(to) {
                        link.give_way(t, &theirs.said)?;
                    }
                }
                if let Some(claim) = &link.left_to {
                    elsewhere.push((link.id, keeper(t, claim, &others)?));
                }
            }
            Ok(KeptFolders { news: tell(t, &me, &links)?, wait: false, elsewhere })
        })?;
        Ok(settled.unwrap_or_default())
    }

    /// The first pass of the link `id` read its files, which hold the notes `uids`, and wrote nothing yet. Whether this device
    /// leaves the folder to another one. Of one that keeps the same notes, or some of them, one note is enough, or one that is
    /// not here yet; the folder is another one otherwise, and both go on. Of one that keeps other notes, it takes one of them:
    /// the folder was linked to another project there.
    pub(crate) fn sync_first_look(&self, id: i64, uids: &[String]) -> Result<bool> {
        let left = self.with_sync(|t, counters| {
            let me = counters.device.to_string();
            let (others, mut links) = (others(t, &me)?, links(t)?);
            let Some(link) = links.iter_mut().find(|link| link.id == id).filter(|_| !others.is_empty()) else { return Ok(false) };
            let (places, mut beside) = (Places::of(t, uids)?, Vec::new());
            for theirs in &others {
                let meets = link.meets(t, theirs)?;
                if if meets { !link.gives_way(&me, theirs) } else { link.is_ours(&me, theirs) } {
                    continue;
                }
                let may_be_theirs = places.is_one_unknown && (meets || theirs.root.is_none());
                if may_be_theirs || places.meet(t, theirs.root)? {
                    link.give_way(t, &theirs.said)?;
                    tell(t, &me, &links)?;
                    return Ok(true);
                }
                if meets {
                    beside.push(&theirs.said);
                }
            }
            link.goes_on(t, &me, &beside, true)?;
            Ok(false)
        })?;
        Ok(left.unwrap_or_default())
    }

    /// The folder of the link `id` holds `claims`, that other devices left there. Whether it is left to the one that took it from
    /// this device, as when this one hears so from the group.
    pub(crate) fn sync_heed(&self, id: i64, claims: &[Claim]) -> Result<bool> {
        if claims.is_empty() {
            return Ok(false);
        }
        let left = self.with_sync(|t, counters| {
            let me = counters.device.to_string();
            let mut links = links(t)?;
            let Some(link) = links.iter_mut().find(|link| link.id == id) else { return Ok(false) };
            let (mut last, ahead): (Option<&Claim>, _) = (None, utc_in(MAX_AHEAD));
            for claim in claims.iter().filter(|claim| claim.mirror.since <= ahead) {
                let took_it = as_told(&link.mirror, &link.apart, &me, &claim.mirror, &claim.device) == Some(true);
                let is_last = last.is_none_or(|last| last.mirror.since < claim.mirror.since);
                if took_it && is_last && are_together(t, &me, &claim.device)? {
                    last = Some(claim);
                }
            }
            if let Some(claim) = last {
                link.give_way(t, claim)?;
                tell(t, &me, &links)?;
            }
            Ok(last.is_some())
        })?;
        Ok(left.unwrap_or_default())
    }

    /// What this device leaves in the folder of the link `id`, for those that the user had it take it from. `None`: from none.
    /// Not which copies it wrote there: the group is told that, and that file would be written again with each.
    pub(crate) fn sync_claim(&self, id: i64) -> Result<Option<Claim>> {
        let claim = self.with_sync(|t, counters| {
            let link = links(t)?.into_iter().find(|link| link.id == id && link.is_kept() && !link.mirror.from.is_empty());
            let mirror = link.map(|link| Mirror { wrote: Vec::new(), ..link.mirror });
            Ok(mirror.map(|mirror| Claim { device: counters.device.to_string(), mirror }))
        })?;
        Ok(claim.flatten())
    }

    /// The copies that other devices had written in the folder of the link `id`, which was just taken from them.
    pub(crate) fn sync_copies_there(&self, id: i64) -> Result<Vec<Written>> {
        let there = "SELECT copies_there FROM memo_sync_links WHERE id=?1";
        let there: Option<Option<String>> = self.with(|c| c.prepare_cached(there)?.query_row([id], |r| r.get(0)).optional())?;
        there.flatten().map_or(Ok(Vec::new()), |there| serde_json::from_str(&there).context(UNREADABLE))
    }

    /// The user has this device keep the folder of the link `id`, which it had left to another one: instead of that one from
    /// now on, or beside it when it is another folder (`apart`). Its next pass is like the first one.
    ///
    /// # Errors
    ///
    /// What the other device keeps there is linked to another folder here, or some of it is.
    pub(crate) fn sync_keep_folder(&self, id: i64, apart: bool) -> Result<()> {
        let done = self.with_sync(|t, counters| {
            let me = counters.device.to_string();
            let (others, mut links) = (others(t, &me)?, links(t)?);
            if let Some(link) = links.iter_mut().find(|link| link.id == id) {
                link.is_kept_again(t, &me, &others, apart)?;
                tell(t, &me, &links)?;
            }
            Ok(())
        })?;
        match done {
            Some(()) => Ok(()),
            // Of no group any more: nobody else keeps it.
            None => self.try_tx(|t| match links(t)?.iter_mut().find(|link| link.id == id) {
                Some(link) => link.is_kept_again(t, "", &[], apart),
                None => Ok(()),
            }),
        }
    }

    /// Whether the group is being read for the first time: no linked folder is touched meanwhile.
    pub(crate) fn sync_is_first_reading(&self) -> Result<bool> {
        let mode = self.with(|c| c.prepare_cached("SELECT mode FROM sync_state")?.query_row([], |r| r.get::<_, String>(0)).optional())?;
        Ok(mode.is_some_and(|mode| Mode::parse(&mode).is_first_reading()))
    }

    /// Everything another device had was applied for the first time: settles which of the folders linked here another one
    /// keeps, where the notes they hold go, and what each is of then. Done again from the start when it did not end.
    pub(super) fn sync_meet_folders(&self, lang: &str, done: &mut dyn FnMut(Applied)) -> Result<()> {
        let held = self.with_sync(|t, counters| {
            if counters.mode.is_first_reading() { meet_the_group(t, &counters.device.to_string()) } else { Ok(Vec::new()) }
        })?;
        #[cfg(test)]
        {
            super::testing::may_be_killed(0);
        }
        self.sync_each(&held.unwrap_or_default(), lang, done, |w, held| held.settle(w))?;
        self.with_sync(|t, _| follow_the_notes(t)).map(|_| ())
    }

    /// The name of the device that keeps the folder of the link `id`, which gave way to one. `None`: none does any more.
    pub(crate) fn sync_folder_keeper(&self, id: i64) -> Result<Option<String>> {
        let name = self.with_sync(|t, counters| {
            let claim = "SELECT left_to FROM memo_sync_links WHERE id=?1 AND state=?2";
            let claim: Option<Option<String>> =
                t.prepare_cached(claim)?.query_row(params![id, MemoSyncState::PausedElsewhere.as_str()], |r| r.get(0)).optional()?;
            let Some(claim) = claim.flatten() else { return Ok(None) };
            keeper(t, &serde_json::from_str(&claim).context(UNREADABLE)?, &others(t, &counters.device.to_string())?)
        })?;
        Ok(name.flatten())
    }
}
