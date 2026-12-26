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
use std::collections::{BTreeSet, HashSet};

/// The attachments `known` waits for, each with the name it has on every device, in the order they were added.
fn held(known: &Known) -> Vec<(&str, Attachment<'_>)> {
    let waits = known.state.f.iter().filter(|(_, f)| f.l.is_some() && !f.x);
    let mut files: Vec<_> =
        waits.filter_map(|(path, f)| Some((path.strip_prefix(FILES)?, f.v.as_ref().and_then(Attachment::of)?))).collect();
    files.sort_by(|(_, a), (_, b)| (&a.added, a.name).cmp(&(&b.added, b.name)));
    files
}

/// Whether the text of a note shows it as an image.
fn is_inline(f: &Attachment<'_>) -> bool {
    crate::memo_files::INLINE_TYPES.contains(&f.mime)
}

fn wanted(f: &Attachment<'_>) -> WantedFile {
    WantedFile { sha256: f.sha256.to_string(), size: u64::try_from(f.size).unwrap_or(0) }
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
        let Some(known) = self.awaiting(memo_id)? else { return Ok(Vec::new()) };
        let awaited = |(uid, f): (&str, Attachment<'_>)| AwaitedFile {
            uid: uid.to_string(),
            name: f.name.to_string(),
            mime: f.mime.to_string(),
            size: f.size,
            inline: is_inline(&f),
            embeds: f.shown_as.into_iter().map(String::from).collect(),
        };
        Ok(held(&known).into_iter().map(awaited).collect())
    }

    /// Those of them named `uid`, or the images its text shows.
    pub(crate) fn sync_awaited_contents(&self, memo_id: i64, uid: Option<&str>) -> Result<Vec<WantedFile>> {
        let Some(known) = self.awaiting(memo_id)? else { return Ok(Vec::new()) };
        let is_asked = |name: &str, f: &Attachment<'_>| uid.map_or_else(|| is_inline(f), |uid| name == uid);
        Ok(held(&known).iter().filter(|(name, f)| is_asked(name, f)).map(|(_, f)| wanted(f)).collect())
    }

    fn awaiting(&self, memo_id: i64) -> Result<Option<Known>> {
        self.with(|c| Ok(objects::by_local(c, Kind::Note, &memo_id.to_string())))?
    }

    /// The attachments whose content is not here yet, `limit` at most: those of the notes written last first, in the order
    /// they were added, and those of the trash last.
    pub(crate) fn sync_wanted_files(&self, limit: usize) -> Result<Vec<WantedFile>> {
        self.with_sync(|t, _| {
            let (mut out, mut named) = (Vec::new(), HashSet::new());
            for (kind, uid) in waits::for_contents(t)? {
                if out.len() >= limit {
                    break;
                }
                let mut left = waits::by(t, waits::CONTENT, kind, &uid)?;
                if let Some(known) = objects::by_uid(t, kind, &uid)? {
                    for (_, f) in held(&known) {
                        if left.remove(f.sha256).is_some() && named.insert(f.sha256.to_string()) {
                            out.push(wanted(&f));
                        }
                    }
                }
                // Taken away since.
                for wait in left.values() {
                    waits::over(t, wait)?;
                }
            }
            out.truncate(limit);
            Ok(out)
        })?
        .context(OFF)
    }

    /// How many [`Db::sync_wanted_files`] there are, but for those taken away since.
    pub(crate) fn sync_wanted_count(&self) -> Result<u64> {
        let count: i64 = self.with(|c| {
            c.prepare_cached("SELECT count(DISTINCT for_uid) FROM sync_waits WHERE for_kind=?1")?.query_row([waits::CONTENT], |r| r.get(0))
        })?;
        Ok(u64::try_from(count)?)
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
                    let Some(known) = objects::by_uid(t, wait.kind, &wait.uid)? else { continue };
                    names.extend(held(&known).iter().filter(|(_, f)| f.sha256 == sha256).map(|(_, f)| f.name.to_string()));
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
