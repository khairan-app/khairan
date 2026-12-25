//! What a project derived from its meetings (its status, and what the agent's checks say of their actions),
//! when another device takes one of them away from the AI: confidential, thrown away, moved or deleted.
//!
//! It goes here as it went there (`privacy::conclude`). But this device may hear of the change days later:
//! what the others derived since is without that meeting, and stays; and what goes is said to have gone when
//! the meeting did, so that whatever was derived since, anywhere, stays too. So it is of what the summaries
//! and the checks say of a note ([`keep_what_came_since`]).

use super::apply::Work;
use super::ids::{self, Part};
use super::objects::{self, Counters};
use crate::db::privacy::{Withdrawn, conclude};
use crate::device_sync::stamp::{DeviceId, Stamp};
use crate::device_sync::state::{ACTIONS, CHECK, Kind, STATUS, SUMMARY};
use crate::device_sync::value::Digest;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

/// Ends a change of the meeting `id`, given `at` on another device (`None`: it only follows from what is
/// here), that withdrew `withdrawn`.
pub(super) fn withdraw(w: &mut Work<'_>, id: &str, mut withdrawn: Withdrawn, at: Option<Stamp>) -> Result<()> {
    if withdrawn == Withdrawn::default() {
        return Ok(());
    }
    let mut kept = Kept::default();
    for project in &withdrawn.members {
        leave(w, *project, id, at, &mut kept)?;
    }
    conclude(w.t, &mut withdrawn)?;
    kept.put_back(w.t)?;
    w.out.notes.extend(&withdrawn.memos);
    w.out.projects |= !withdrawn.members.is_empty();
    w.out.withdrawn.push(withdrawn);
    Ok(())
}

/// What was derived without the meeting: it is written again once the rest is gone.
#[derive(Default)]
struct Kept {
    /// The projects, and their status.
    statuses: Vec<(i64, String)>,
    checks: Vec<Check>,
}

/// What a check says of an action.
struct Check {
    action: i64,
    status: Option<String>,
    evidence: Option<String>,
    url: Option<String>,
    at: Option<String>,
    notes_rev: Option<i64>,
}

impl Kept {
    fn put_back(self, t: &Connection) -> rusqlite::Result<()> {
        for (project, markdown) in self.statuses {
            t.prepare_cached("UPDATE project_status SET markdown=?2 WHERE project_id=?1")?.execute(params![project, markdown])?;
        }
        for c in self.checks {
            t.prepare_cached(
                "UPDATE actions SET check_status=?2, check_evidence=?3, check_url=?4, checked_at=?5, check_notes_rev=?6 WHERE id=?1",
            )?
            .execute(params![c.action, c.status, c.evidence, c.url, c.at, c.notes_rev])?;
        }
        Ok(())
    }
}

/// Whether a value was derived by another device since `at`, thus not from the meeting: that device knew, or
/// takes it back itself when it hears of the change.
fn is_since(s: Stamp, counters: &Counters, at: Option<Stamp>) -> bool {
    !counters.is_ours(s) && s.device != DeviceId::BEFORE && at.is_some_and(|at| s > at)
}

/// The stamp of the end of a value given at `s`, that a change made elsewhere `at` ends: it only follows from it, the same on
/// every device that hears of it and known to whoever made it. What was given since, not knowing, is over as soon as it was.
fn end_of(s: Stamp, counters: &mut Counters, at: Option<Stamp>) -> Stamp {
    match at.filter(|at| *at > s) {
        Some(at) => at.follow(),
        None => counters.stamp_instead_of(s),
    }
}

/// The stamp of a value that only follows from what another device did `at`, and takes the place of the one given at `was`:
/// it is as old as that is. Later, it would undo what was given there since, or bring back a meeting deleted since.
pub(super) fn following(at: Stamp, was: Option<Stamp>, counters: &mut Counters) -> Stamp {
    was.map_or(at.follow(), |s| end_of(s, counters, Some(at)))
}

/// Says of what `project` derived what will be true of it, but for what is `kept`. What was written here
/// since it was last read is left to the next reading.
fn leave(w: &mut Work<'_>, project: i64, meeting: &str, at: Option<Stamp>, kept: &mut Kept) -> Result<()> {
    let t = w.t;
    let read = "here = 1 AND NOT EXISTS (SELECT 1 FROM sync_dirty d WHERE d.kind = sync_objects.kind AND d.id = local_id)";
    let concerned = [
        (format!("kind = 'project' AND local_id = CAST(?1 AS TEXT) AND ?2 <> '' AND {read}"), STATUS, STATUS),
        (
            format!(
                "kind = 'meeting' AND local_id <> ?2 AND local_id IN (SELECT a.meeting_id FROM actions a JOIN meetings m \
                 ON m.id = a.meeting_id WHERE m.project_id = ?1 AND a.check_status IS NOT NULL) AND {read}"
            ),
            ACTIONS,
            CHECK,
        ),
    ];
    for (filter, group, part) in concerned {
        for mut known in objects::select(t, &filter, params![project, meeting])? {
            let derived =
                known.state.f.iter().filter(|(path, f)| path.starts_with(group) && path.ends_with(part) && !f.h.is_none() && !f.x);
            let derived: Vec<(String, Stamp)> = derived.map(|(path, f)| (path.clone(), f.s)).collect();
            let mut news = false;
            for (path, s) in derived {
                if !is_since(s, w.counters, at) {
                    known.state.set_here(known.kind, [(path, Digest::none())], end_of(s, w.counters, at), false);
                    news = true;
                } else if known.kind == Kind::Project {
                    kept.statuses.extend(status_of(t, project)?.map(|markdown| (project, markdown)));
                } else {
                    kept.checks.extend(check_of(t, path.trim_start_matches(group).trim_end_matches(part))?);
                }
            }
            if news {
                known.save(t, w.counters, true)?;
            }
        }
    }
    Ok(())
}

/// A note was withdrawn here as it was elsewhere `at`: the revision of the notes went from `was` to `now`,
/// and what quoted them then is no longer told. But what another device wrote since quotes them without it.
pub(super) fn keep_what_came_since(w: &Work<'_>, at: Stamp, was: i64, now: i64) -> Result<()> {
    let t = w.t;
    let quoting = "kind = 'meeting' AND here = 1 AND local_id IN (SELECT meeting_id FROM reports WHERE correlation_notes_rev = ?1 \
                   UNION SELECT meeting_id FROM actions WHERE check_notes_rev = ?1)";
    for known in objects::select(t, quoting, [was])? {
        let Some(id) = known.here_as() else { continue };
        for (path, _) in known.state.f.iter().filter(|(_, f)| is_since(f.s, w.counters, Some(at))) {
            if path == SUMMARY {
                t.prepare_cached("UPDATE reports SET correlation_notes_rev=?3 WHERE meeting_id=?1 AND correlation_notes_rev=?2")?
                    .execute(params![id, was, now])?;
            } else if let Some(uid) = path.strip_prefix(ACTIONS).and_then(|path| path.strip_suffix(CHECK))
                && let Some(action) = ids::part_local(t, Part::Action, uid)?
            {
                t.prepare_cached("UPDATE actions SET check_notes_rev=?3 WHERE id=?1 AND check_notes_rev=?2")?
                    .execute([action, was, now])?;
            }
        }
    }
    Ok(())
}

fn status_of(t: &Connection, project: i64) -> rusqlite::Result<Option<String>> {
    t.prepare_cached("SELECT markdown FROM project_status WHERE project_id=?1")?.query_row([project], |r| r.get(0)).optional()
}

/// What the last check says of the action named `uid`.
fn check_of(t: &Connection, uid: &str) -> rusqlite::Result<Option<Check>> {
    let Some(action) = ids::part_local(t, Part::Action, uid)? else { return Ok(None) };
    t.prepare_cached("SELECT check_status, check_evidence, check_url, checked_at, check_notes_rev FROM actions WHERE id=?1")?
        .query_row([action], |r| {
            Ok(Check { action, status: r.get(0)?, evidence: r.get(1)?, url: r.get(2)?, at: r.get(3)?, notes_rev: r.get(4)? })
        })
        .optional()
}
