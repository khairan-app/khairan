//! What the user asks of a computer from another of their devices: the summary of a meeting, that it writes with its own
//! AI, as if they had asked for it there.
//!
//! Each device only says what is its own: the one that asks its `asks`, the computer its `answers`, told with the rest of
//! what a device says of itself (`devices.rs`), by whatever links the two. So an ask waits for the computer, and there for
//! the meeting. It goes to one computer, that acts on it once: an answer is said for as long as the ask is.

use super::group::LEVEL_OF;
use super::objects::Mode;
use super::{OFF, ids};
use crate::db::Db;
use crate::db::jobs::queue_asked_summary;
use crate::db::rows::utc_now;
use crate::device_sync::state::Kind;
use crate::inbound::device_sync::MAX_ASKS;
use crate::model::{AskedReport, AskedReportState, JobKind};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The level of the first version that writes a summary asked for from another device ([`super::FORMAT_LEVEL`]).
pub(super) const LEVEL: i64 = 2;

/// A summary asked of a computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Ask {
    /// Its name: one asked for again is another ask.
    id: String,
    /// The meeting, as the group names it.
    report: String,
    /// The computer that is to write it.
    to: String,
    /// When the user asked.
    at: String,
}

/// What became of an ask on the computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Answer {
    ask: String,
    state: Became,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Became {
    /// It is being written, or waits for its turn.
    Writing,
    Written,
    Failed,
}

/// What a look at the asks changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Settled {
    /// The other devices are to hear of it.
    pub news: bool,
    /// The meetings whose summary is to be written here now.
    pub queued: Vec<String>,
    /// What this device asks for, as it stands.
    pub asked: Vec<AskedReport>,
}

/// What an ask depends on, of a meeting that is not in the trash.
pub(super) struct Facts {
    pub confidential: bool,
    /// It is listened to or not held yet, or its speakers are being told apart.
    unfinished: bool,
    /// Something was said that an AI may read.
    said: bool,
    summarized: bool,
    /// Its summary is being written, or is about to be.
    being_written: bool,
}

impl Facts {
    /// There is nothing to summarize, and nothing is about to come.
    fn is_silent(&self) -> bool {
        !self.said && !self.unfinished
    }
}

pub(super) fn facts(t: &Connection, id: &str) -> rusqlite::Result<Option<Facts>> {
    let job = |kind| format!("EXISTS (SELECT 1 FROM jobs WHERE meeting_id = m.id AND type = {kind} AND status IN ('pending', 'running'))");
    t.prepare_cached(&format!(
        "SELECT m.confidential <> 0 OR coalesce(p.confidential <> 0, 0), m.status IN ('live', 'planned') OR {}, \
         EXISTS (SELECT 1 FROM live_segments WHERE meeting_id = m.id AND private = 0 AND is_echo = 0), \
         EXISTS (SELECT 1 FROM live_reports WHERE meeting_id = m.id), {} \
         FROM live_meetings m LEFT JOIN projects p ON p.id = m.project_id WHERE m.id = ?1",
        job("?2"),
        job("?3")
    ))?
    .query_row(params![id, JobKind::Diarize, JobKind::Report], |r| {
        Ok(Facts { confidential: r.get(0)?, unfinished: r.get(1)?, said: r.get(2)?, summarized: r.get(3)?, being_written: r.get(4)? })
    })
    .optional()
}

/// The meeting the group names `uid`, and what an ask depends on. `None`: it is not here, or is in the trash.
fn named(t: &Connection, uid: &str) -> rusqlite::Result<Option<(String, Facts)>> {
    let Some(id) = ids::local_of(t, Kind::Meeting, uid)? else { return Ok(None) };
    Ok(facts(t, &id)?.map(|facts| (id, facts)))
}

/// The list the device `id` says in `column`: none once it was taken out of the group.
fn list<T: DeserializeOwned>(t: &Connection, id: &str, column: &str) -> Result<Vec<T>> {
    let list = format!("SELECT {column} FROM sync_devices WHERE id=?1 AND removed_at IS NULL");
    let json: Option<String> = t.prepare_cached(&list)?.query_row([id], |r| r.get(0)).optional()?;
    json.map_or(Ok(Vec::new()), |json| serde_json::from_str(&json).context("état de la synchronisation illisible"))
}

fn say<T: Serialize>(t: &Connection, id: &str, column: &str, list: &[T]) -> Result<()> {
    t.prepare_cached(&format!("UPDATE sync_devices SET {column}=?2 WHERE id=?1"))?.execute([id, &serde_json::to_string(list)?])?;
    Ok(())
}

/// A computer linked to this device.
pub(super) struct Computer {
    pub id: String,
    pub name: String,
    /// Its version does what is asked of it, as far as is known: one linked a moment ago has not said it yet.
    pub does: bool,
}

/// The computers linked to the device `me`, the one last in touch first. `level`: that of the first version that does what is
/// asked. `since`: those in touch since then.
pub(super) fn computers(t: &Connection, me: &str, level: i64, since: Option<&str>) -> rusqlite::Result<Vec<Computer>> {
    t.prepare_cached(&format!(
        "SELECT d.id, d.name, coalesce({LEVEL_OF} >= ?3, 1) FROM sync_devices d LEFT JOIN sync_peers p ON p.device = d.id \
         WHERE d.id <> ?1 AND d.type = 'computer' AND d.removed_at IS NULL AND (?2 IS NULL OR unixepoch(p.last_at) > unixepoch(?2)) \
         AND EXISTS (SELECT 1 FROM sync_devices WHERE id = ?1 AND removed_at IS NULL) \
         ORDER BY unixepoch(p.last_at) DESC NULLS LAST, d.id"
    ))?
    .query_map(params![me, since, level], |r| Ok(Computer { id: r.get(0)?, name: r.get(1)?, does: r.get(2)? }))?
    .collect()
}

/// The computer to ask, of [`computers`].
fn computer(t: &Connection, me: &str, since: Option<&str>) -> rusqlite::Result<Option<String>> {
    Ok(computers(t, me, LEVEL, since)?.into_iter().find(|c| c.does).map(|c| c.id))
}

/// What became of `ask` on its computer. `None`: it said nothing of it yet.
fn became(t: &Connection, ask: &Ask) -> Result<Option<Became>> {
    Ok(list::<Answer>(t, &ask.to, "answers")?.into_iter().find(|a| a.ask == ask.id).map(|a| a.state))
}

/// What the device `me` asks for, as it stands, the last one asked for last.
fn asked(t: &Connection, me: &str) -> Result<Vec<AskedReport>> {
    let mut asked = Vec::new();
    for ask in list::<Ask>(t, me, "asks")? {
        let Some(meeting_id) = ids::local_of(t, Kind::Meeting, &ask.report)? else { continue };
        let state = match became(t, &ask)? {
            None => AskedReportState::Waiting,
            Some(Became::Writing | Became::Written) => AskedReportState::Writing,
            Some(Became::Failed) => AskedReportState::Failed,
        };
        let computer = t.prepare_cached("SELECT name FROM sync_devices WHERE id=?1")?.query_row([&ask.to], |r| r.get(0)).optional()?;
        asked.push(AskedReport { meeting_id, computer: computer.unwrap_or_default(), state });
    }
    Ok(asked)
}

impl Db {
    /// Asks a computer for the summary of the meeting `id`, on the user's action. Nothing is asked when it is there.
    pub(crate) fn sync_ask_report(&self, id: &str) -> Result<()> {
        self.with_sync(|t, counters| {
            let me = counters.device.to_string();
            let m = facts(t, id)?.context("réunion introuvable")?;
            if m.confidential {
                bail!("réunion confidentielle : aucun appel IA");
            }
            if m.summarized {
                return Ok(());
            }
            if m.is_silent() {
                bail!("rien n'a été dit dans cette réunion");
            }
            let Some(to) = computer(t, &me, None)? else {
                match computers(t, &me, LEVEL, None)?.first() {
                    None => bail!("aucun ordinateur n'est relié à cet appareil"),
                    Some(Computer { name, .. }) => bail!(
                        "mettez à jour Khairan sur « {name} » : sa version n'écrit pas encore les comptes rendus demandés d'un autre appareil"
                    ),
                }
            };
            let report = ids::uid_of(t, Kind::Meeting, id)?.context("réunion introuvable")?;
            let mut asks: Vec<Ask> = list(t, &me, "asks")?;
            asks.retain(|a| a.report != report);
            asks.push(Ask { id: uuid::Uuid::new_v4().to_string(), report, to, at: utc_now() });
            // The oldest go: nobody has as many meetings waiting.
            asks.drain(..asks.len().saturating_sub(MAX_ASKS));
            say(t, &me, "asks", &asks)
        })?
        .context(OFF)
    }

    /// The summaries asked for here that have not come yet, the last one asked for last.
    pub(crate) fn sync_asked_reports(&self) -> Result<Vec<AskedReport>> {
        Ok(self.with_sync(|t, counters| asked(t, &counters.device.to_string()))?.unwrap_or_default())
    }

    /// Asks for no summary any more. Whether one was asked for.
    pub(crate) fn sync_forget_asks(&self) -> Result<bool> {
        let forgot = self.with_sync(|t, counters| {
            let me = counters.device.to_string();
            let asks = !list::<Ask>(t, &me, "asks")?.is_empty();
            if asks {
                say::<Ask>(t, &me, "asks", &[])?;
            }
            Ok(asks)
        })?;
        Ok(forgot.unwrap_or_default())
    }

    /// The meetings whose summary was asked for here and has come: it is asked for no more.
    pub(crate) fn sync_take_reports(&self) -> Result<Vec<String>> {
        let come = self.with_sync(|t, counters| {
            let me = counters.device.to_string();
            let (mut come, mut left) = (Vec::new(), Vec::new());
            for ask in list::<Ask>(t, &me, "asks")? {
                match named(t, &ask.report)? {
                    Some((id, m)) if m.summarized && !m.confidential => come.push(id),
                    _ => left.push(ask),
                }
            }
            if !come.is_empty() {
                say(t, &me, "asks", &left)?;
            }
            Ok(come)
        })?;
        Ok(come.unwrap_or_default())
    }

    /// Looks at what is asked here and at what is asked of this computer, once in a while and when something came: a
    /// summary asked for is queued, and what became of it is told. A device that is not up to date waits: what is asked
    /// may be done already.
    pub(crate) fn sync_settle_asks(&self) -> Result<Settled> {
        let is_asked = "SELECT EXISTS (SELECT 1 FROM sync_devices WHERE asks <> '[]' OR answers <> '[]')";
        if !self.with(|c| c.prepare_cached(is_asked)?.query_row([], |r| r.get::<_, bool>(0)))? {
            return Ok(Settled::default());
        }
        let settled = self.with_sync(|t, counters| {
            if counters.mode != Mode::Steady {
                return Ok(Settled::default());
            }
            let me = counters.device.to_string();
            let is_kept = keep_asks(t, &me)?;
            let (is_said, queued) = answer(t, &me)?;
            Ok(Settled { news: is_kept || is_said, queued, asked: asked(t, &me)? })
        })?;
        Ok(settled.unwrap_or_default())
    }
}

/// Whether the computer `ask` is made to is in the group, with a version that acts on it, and whether it was in touch since.
fn is_there(t: &Connection, ask: &Ask) -> rusqlite::Result<(bool, bool)> {
    let there = format!(
        "SELECT 1, coalesce(unixepoch(p.last_at) > unixepoch(?2), 0) FROM sync_devices d \
         LEFT JOIN sync_peers p ON p.device = d.id WHERE d.id = ?1 AND d.removed_at IS NULL AND coalesce({LEVEL_OF} >= ?3, 1)"
    );
    let row = t.prepare_cached(&there)?.query_row(params![ask.to, ask.at, LEVEL], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    Ok(row.unwrap_or_default())
}

/// Of what the device `me` asks, forgets what no AI reads any more, or can. Asks another computer when the one asked does not
/// come and that one does, or when it left the group or turns out to have a version that writes none: with no other, nobody
/// is asked. Whether something changed.
fn keep_asks(t: &Connection, me: &str) -> Result<bool> {
    let before: Vec<Ask> = list(t, me, "asks")?;
    let mut asks = Vec::with_capacity(before.len());
    for mut ask in before.iter().cloned() {
        if named(t, &ask.report)?.is_none_or(|(_, m)| m.confidential || (m.is_silent() && !m.summarized)) {
            continue;
        }
        let (is_in, came) = is_there(t, &ask)?;
        if !came && became(t, &ask)?.is_none() {
            match computer(t, me, is_in.then_some(ask.at.as_str()))? {
                Some(other) => ask.to = other,
                // It may still come.
                None if is_in => {}
                None => continue,
            }
        }
        asks.push(ask);
    }
    if asks == before {
        return Ok(false);
    }
    say(t, me, "asks", &asks)?;
    Ok(true)
}

/// Queues what the other devices ask of the computer `me` for the first time, once the meeting is there, and says what
/// became of the rest. Whether that is new, and the meetings queued.
fn answer(t: &rusqlite::Transaction<'_>, me: &str) -> Result<(bool, Vec<String>)> {
    let before: Vec<Answer> = list(t, me, "answers")?;
    let others: Vec<String> = t
        .prepare_cached("SELECT id FROM sync_devices WHERE id <> ?1 AND removed_at IS NULL AND asks <> '[]' ORDER BY id")?
        .query_map([me], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let (mut answers, mut queued) = (Vec::new(), Vec::new());
    for other in others {
        for ask in list::<Ask>(t, &other, "asks")?.into_iter().filter(|ask| ask.to == me) {
            let was = before.iter().find(|a| a.ask == ask.id).map(|a| a.state);
            let state = match named(t, &ask.report)? {
                Some((_, m)) if m.summarized => Some(Became::Written),
                Some((_, m)) if m.being_written => Some(Became::Writing),
                // It was queued, and nothing came of it. Only the user asks again.
                _ if was.is_some() => Some(Became::Failed),
                Some((id, m)) if m.said && !m.confidential && !m.unfinished => {
                    queue_asked_summary(t, &id)?;
                    queued.push(id);
                    Some(Became::Writing)
                }
                _ => None,
            };
            answers.extend(state.map(|state| Answer { ask: ask.id, state }));
        }
    }
    let is_new = answers != before;
    if is_new {
        say(t, me, "answers", &answers)?;
    }
    Ok((is_new, queued))
}
