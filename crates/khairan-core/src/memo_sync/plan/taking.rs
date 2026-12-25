//! The first look at a folder that this device keeps from now on, when the user's devices exchange their notes: another one
//! may have written its files, as the notes were a while ago, and so may this one have, long before. Which file is whose is
//! settled here, and what each says once it is read; the plan of an ordinary pass then takes each file to its note's place
//! and writes those that are missing.
//!
//! A file goes only when a device wrote it: this one, as its row says, or the one that the folder was just taken from. In any
//! other folder (linked for the first time, or kept beside the one of another device), it is the user's: a copy they made,
//! which is a note of its own.

use super::{Action, DiskStat, DiskView, Plan, ReadFile, Snapshot, dir_of, folder_dirs, plan_origins};
use crate::db::memo_sync::{ScopeNote, Stray, SyncRow};
use crate::device_sync::stamp::Stamp;
use crate::model::{MemoSyncFileError, MemoSyncState};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What to do of the files `read`: every one that is not as a row of the link has it.
pub(crate) fn plan_taking(s: &Snapshot, d: &DiskView, read: &[ReadFile]) -> Plan {
    let mut p = Plan::default();
    if d.root_missing {
        p.pause = Some(MemoSyncState::Missing);
        return p;
    }
    let dirs = folder_dirs(s, d);
    p.dirs = dirs.iter().map(|(f, dir)| (dir.clone(), *f)).collect();
    let notes: HashMap<i64, &ScopeNote> = s.notes.iter().map(|n| (n.id, n)).collect();
    let by_uid: HashMap<&str, &ScopeNote> = s.notes.iter().filter_map(|n| Some((n.uid.as_deref()?, n))).collect();
    let rows: HashMap<i64, &SyncRow> = s.rows.iter().map(|r| (r.memo_id, r)).collect();
    let row_at: HashMap<&str, i64> = s.rows.iter().filter_map(|r| Some((r.rel_path.as_deref()?, r.memo_id))).collect();
    let on_disk: HashMap<&str, &DiskStat> = d.stats.iter().map(|st| (st.rel_path.as_str(), st)).collect();
    let reads: BTreeMap<&str, &ReadFile> =
        read.iter().filter(|r| on_disk.contains_key(r.rel_path.as_str())).map(|r| (r.rel_path.as_str(), r)).collect();

    // Nothing at all is there: an empty mount point (a drive not mounted). None of our files alone says nothing, as the device
    // that kept the folder may have had no note to write in it.
    if d.bare && s.rows.iter().any(|r| r.rel_path.is_some() && notes.get(&r.memo_id).is_some_and(|n| !n.deleted && !n.secret)) {
        p.pause = Some(MemoSyncState::Missing);
        return p;
    }

    // The files of each note of the link, in path order: those that hold its id, and the one of its row as it was.
    let mut claims: BTreeMap<i64, Vec<&str>> = BTreeMap::new();
    let (mut strays, mut unnamed, mut held) = (Vec::new(), Vec::new(), HashSet::new());
    let mut imports: Vec<(&str, Option<String>)> = Vec::new();
    for st in &d.stats {
        let path = st.rel_path.as_str();
        let Some(r) = reads.get(path) else {
            if let Some(m) = row_at.get(path) {
                claims.entry(*m).or_default().push(path);
            }
            continue;
        };
        match &r.note {
            Err(e) => {
                p.errors.push(MemoSyncFileError { path: path.to_string(), error: e.clone() });
                held.extend(row_at.get(path).copied());
            }
            Ok(n) => match n.uid.as_deref() {
                Some(uid) => match (by_uid.get(uid), s.strays.get(uid)) {
                    (Some(n), _) => claims.entry(n.id).or_default().push(path),
                    (None, Some(stray)) => strays.push((path, uid, *stray)),
                    (None, None) => imports.push((path, Some(uid.to_string()))),
                },
                None => unnamed.push(path),
            },
        }
    }
    // One that holds no id any more is still the file of the note whose row says so, unless that one has another.
    let mut origins = Vec::new();
    for path in unnamed {
        match row_at.get(path) {
            Some(m) if notes.contains_key(m) && !claims.contains_key(m) => claims.entry(*m).or_default().push(path),
            _ => {
                match s.origins.get(path).map(|(m, _, _)| *m).filter(|m| !rows.contains_key(m) && notes.get(m).is_some_and(|n| !n.deleted))
                {
                    Some(m) => origins.push((path, m)),
                    None => imports.push((path, None)),
                }
            }
        }
    }

    // A row lets its file go first: another note may have that name now.
    let lost = |r: &&SyncRow| r.rel_path.is_some() && !claims.contains_key(&r.memo_id) && !held.contains(&r.memo_id);
    let lost: Vec<i64> = if d.complete { s.rows.iter().filter(lost).map(|r| r.memo_id).collect() } else { Vec::new() };
    p.actions.extend(lost.into_iter().map(|memo| match notes.get(&memo) {
        Some(n) if !n.gone => Action::Lose { memo },
        _ => Action::Forget { memo },
    }));
    // Of a note deleted for good: the user wrote in its file since, or it was theirs.
    let is_theirs = |path: &str, is_ours: bool, stray: Option<&Stray>| {
        let is_since = |at: &Stamp| on_disk.get(path).is_some_and(|st| !at.is_since(st.mtime_ns / 1_000_000));
        !is_ours || matches!(stray, Some(Stray::Gone { at, .. }) if is_since(at))
    };
    let mut met = Vec::new();
    for (memo, mut paths) in claims {
        let Some(n) = notes.get(&memo) else { continue };
        paths.sort_unstable();
        let at_home = |path: &&&str| dirs.get(&n.folder_id).is_some_and(|dir| dir == dir_of(path));
        let row = rows.get(&memo).and_then(|r| r.rel_path.as_deref());
        let Some(own) = row.filter(|path| paths.contains(path)).or_else(|| paths.iter().find(at_home).or(paths.first()).copied()) else {
            continue;
        };
        // As its row has it, or nobody can tell: the ordinary plan sees to it.
        let is_seen = reads.contains_key(own) && !held.contains(&memo);
        if n.gone {
            let stray = n.uid.as_deref().and_then(|uid| s.strays.get(uid));
            for path in paths.into_iter().filter(|path| *path != own || is_seen) {
                if is_theirs(path, s.link.taken || row == Some(path), stray) {
                    imports.push((path, n.uid.clone()));
                } else {
                    p.actions.push(Action::PutAway { rel_path: path.to_string(), to_trash: !n.secret });
                }
            }
            p.actions.extend(is_seen.then_some(Action::Forget { memo }));
            continue;
        }
        let others = paths.iter().filter(|path| **path != own);
        p.actions.extend(others.map(|path| Action::Leave { memo, rel_path: path.to_string(), is_ours: s.link.taken }));
        if !is_seen {
            continue;
        }
        if n.secret {
            p.actions.push(Action::Leave { memo, rel_path: own.to_string(), is_ours: s.link.taken || row == Some(own) });
            // Wherever its row says that its file was: were it to wait for it still, the folder would pass for one that lost it.
            p.actions.extend(row.map(|_| Action::Lose { memo }));
        } else {
            met.push(Action::Meet { memo, rel_path: own.to_string() });
        }
    }
    for (path, uid, stray) in strays {
        let rel_path = path.to_string();
        match (stray, s.elsewhere.get(uid)) {
            // The user took its file here from another folder that this device keeps.
            (_, Some(e)) if !e.present && !e.deleted => {
                met.push(Action::ApplyDisk { memo: e.memo, rel_path, base_revision: e.revision });
                met.push(Action::MoveNote { memo: e.memo, dir: dir_of(path).to_string() });
            }
            (Stray::Here(memo), _) => {
                p.actions.push(Action::Leave { memo, rel_path, is_ours: s.link.taken || row_at.get(path) == Some(&memo) });
            }
            (gone, _) if is_theirs(path, s.link.taken, Some(&gone)) => imports.push((path, Some(uid.to_string()))),
            (Stray::Gone { was_secret, .. }, _) => p.actions.push(Action::PutAway { rel_path, to_trash: !was_secret }),
        }
    }
    p.actions.extend(met);
    plan_origins(s, &reads, &notes, origins, &mut p);
    imports.sort();
    p.actions.extend(imports.into_iter().map(|(path, uid)| Action::Import { rel_path: path.to_string(), uid }));
    p
}
