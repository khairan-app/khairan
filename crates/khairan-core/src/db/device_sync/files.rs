//! The contents of attachments: those that are missing here, those that may leave, and those that arrive.
//! Files themselves are `crate::memo_files`'s.

use super::apply::{Applied, Content, Work};
use super::notes::{Attachment, FILES};
use super::objects::Known;
use super::{OFF, objects, waits};
use crate::db::Db;
use crate::db::links::MEMO_CONFIDENTIAL;
use crate::device_sync::exchange::LeftOut;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::WantedFile;
use crate::model::AwaitedFile;
use anyhow::{Context, Result};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::BTreeSet;

/// The attachments `known` waits for, by the name they have on every device.
fn held(known: &Known) -> impl Iterator<Item = (&str, &Value)> {
    known.state.f.iter().filter(|(_, f)| f.l.is_some() && !f.x).filter_map(|(path, f)| Some((path.strip_prefix(FILES)?, f.v.as_ref()?)))
}

/// The attachments of the object named `uid` that wait for the content `sha256`: their name and size.
fn waiting(t: &Connection, kind: Kind, uid: &str, sha256: &str) -> Result<Vec<(String, i64)>> {
    let Some(known) = objects::by_uid(t, kind, uid)? else { return Ok(Vec::new()) };
    let files = held(&known).filter_map(|(_, value)| Attachment::of(value));
    Ok(files.filter(|f| f.sha256 == sha256).map(|f| (f.name.to_string(), f.size)).collect())
}

/// Whether all that the object named `uid` waits for is the content of attachments, none of which is here:
/// there is nothing to try again before one comes.
pub(super) fn waits_for_contents_alone(t: &Connection, kind: Kind, uid: &str) -> Result<bool> {
    let Some(known) = objects::by_uid(t, kind, uid)? else { return Ok(false) };
    let missing = |v: &Value| Attachment::of(v).is_some_and(|f| !crate::memo_files::is_stored(f.sha256));
    let mut held = known.state.f.iter().filter(|(_, f)| f.l.is_some());
    Ok(known.state.q.is_empty() && held.all(|(path, f)| path.starts_with(FILES) && f.v.as_ref().is_some_and(missing)))
}

impl Db {
    /// The attachments of the note `memo_id` whose content is not here yet, in the order they were added. None
    /// when the sync is off.
    pub(crate) fn sync_awaited_files(&self, memo_id: i64) -> Result<Vec<AwaitedFile>> {
        let Some(known) = self.with(|c| Ok(objects::by_local(c, Kind::Note, &memo_id.to_string())))?? else { return Ok(Vec::new()) };
        let mut files: Vec<_> = held(&known).filter_map(|(uid, value)| Some((uid, Attachment::of(value)?))).collect();
        files.sort_by(|(_, a), (_, b)| (&a.added, a.name).cmp(&(&b.added, b.name)));
        let awaited = |(uid, f): (&str, Attachment<'_>)| AwaitedFile {
            uid: uid.to_string(),
            name: f.name.to_string(),
            mime: f.mime.to_string(),
            size: f.size,
            inline: crate::memo_files::INLINE_TYPES.contains(&f.mime),
            embeds: f.shown_as.into_iter().map(String::from).collect(),
        };
        Ok(files.into_iter().map(awaited).collect())
    }

    /// The attachments whose content is not here yet, `limit` at most.
    pub(crate) fn sync_wanted_files(&self, limit: usize) -> Result<Vec<WantedFile>> {
        self.with_sync(|t, _| {
            let named: Vec<String> = t
                .prepare_cached("SELECT DISTINCT for_uid FROM sync_waits WHERE for_kind=?1 ORDER BY for_uid")?
                .query_map([waits::CONTENT], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut out = Vec::new();
            for sha256 in named {
                if out.len() == limit {
                    break;
                }
                let mut size = None;
                for wait in waits::of(t, waits::CONTENT, &sha256)? {
                    size = size.or(waiting(t, wait.kind, &wait.uid, &sha256)?.first().map(|(_, size)| *size));
                }
                match size {
                    Some(size) => out.push(WantedFile { sha256, size: u64::try_from(size).unwrap_or(0) }),
                    // Taken away since.
                    None => waits::nothing_for(t, waits::CONTENT, &sha256)?,
                }
            }
            Ok(out)
        })?
        .context(OFF)
    }

    /// The names under which notes that are not confidential hold the content `sha256`: without one, it
    /// does not leave.
    pub(crate) fn sync_public_names(&self, sha256: &str) -> Result<Vec<String>> {
        self.with(|c| {
            c.prepare_cached(&format!(
                "SELECT DISTINCT f.name FROM memo_files f JOIN memos ON memos.id = f.memo_id WHERE f.sha256=?1 AND NOT {MEMO_CONFIDENTIAL}"
            ))?
            .query_map([sha256], |r| r.get(0))?
            .collect()
        })
    }

    /// Adds the attachments that waited for the content `sha256`: `place` stores it, in the
    /// transaction that adds them, and `read` gives what it says under a name. `done` gets what that did,
    /// once it is committed.
    pub(crate) fn sync_add_content(
        &self,
        sha256: &str,
        lang: &str,
        done: &mut dyn FnMut(Applied),
        read: impl Fn(&str) -> (String, bool),
        place: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let names: BTreeSet<String> = self
            .with_sync(|t, _| {
                let mut names = BTreeSet::new();
                for wait in waits::of(t, waits::CONTENT, sha256)? {
                    names.extend(waiting(t, wait.kind, &wait.uid, sha256)?.into_iter().map(|(name, _)| name));
                }
                Ok(names)
            })?
            .context(OFF)?;
        let texts = names.into_iter().map(|name| (name.clone(), read(&name))).collect();
        let ((), left_out) = self.sync_work(lang, done, |w: &mut Work<'_>| {
            place()?;
            w.content = Some(Content { sha256: sha256.to_string(), texts });
            for wait in waits::of(w.t, waits::CONTENT, sha256)? {
                w.write_again(&wait)?;
            }
            // Kept only if an attachment names it now.
            w.out.released.push(sha256.to_string());
            Ok(())
        })?;
        if left_out == 0 { Ok(()) } else { Err(LeftOut(left_out).into()) }
    }
}
