//! What each note was here while the user's devices exchange it: its titles, its texts and its tags, a few bytes of a digest
//! for each. A computer that keeps a linked folder again tells by them a file that is late from one the user wrote in
//! (`memo_sync`).

use super::notes::TAGS;
use super::objects;
use super::snapshot::Snapshot;
use crate::db::Db;
use crate::db::memo_sync::Stray;
use crate::device_sync::state::{BODY, Kind};
use crate::inbound::links::without_addresses;
use crate::memo_import::without_fenced_front_matter;
use crate::memo_sync::format::{named_after, without_number};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

/// Bytes kept of a digest.
const SIZE: usize = 8;

/// The most that is remembered of a note: the last of it.
const MOST: usize = 5_000;

/// Something that a note says, or a file about it.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Said<'a> {
    /// Its title, or the name of its file.
    Title(&'a str),
    /// Its text. What its links point at is left out: each computer writes it its own way.
    Text(&'a str),
    Tags(&'a [String]),
}

impl Said<'_> {
    fn digest(self) -> [u8; SIZE] {
        let (kind, said) = match self {
            Said::Title(title) => ("title", named_after(title)),
            Said::Text(text) => ("text", without_addresses(text)),
            Said::Tags(tags) => {
                let mut keys: Vec<String> = tags.iter().map(|tag| crate::inbound::tags::key(tag)).collect();
                keys.sort();
                keys.dedup();
                ("tags", keys.join("\n"))
            }
        };
        let digest = Sha256::new().chain_update(kind).chain_update([0]).chain_update(said).finalize();
        std::array::from_fn(|i| digest[i])
    }
}

/// What a note was.
#[derive(Debug, Clone, Default)]
pub(crate) struct Past(HashSet<[u8; SIZE]>);

impl Past {
    /// Whether the note was once as `said`.
    pub(crate) fn has(&self, said: Said<'_>) -> bool {
        self.0.contains(&said.digest())
    }

    /// Whether the note once had the title `name`, or one that gives its file this name, whatever was taken beside it.
    pub(crate) fn has_name(&self, name: &str) -> bool {
        self.has(Said::Title(name)) || without_number(name).is_some_and(|alone| self.has(Said::Title(alone)))
    }
}

/// The digests one after the other, the oldest first.
fn digests(t: &Connection, id: i64) -> rusqlite::Result<Vec<u8>> {
    let kept = t.prepare_cached("SELECT digests FROM sync_note_past WHERE memo_id=?1")?.query_row([id], |r| r.get(0)).optional()?;
    Ok(kept.unwrap_or_default())
}

/// The note `id` is `now` as the tables hold it. Nothing is kept of it while it is confidential.
pub(super) fn keep(t: &Connection, id: &str, now: &Snapshot) -> rusqlite::Result<()> {
    let Some(id) = id.parse::<i64>().ok().filter(|_| !now.locked) else { return Ok(()) };
    let text = |path: &str| now.values.get(path).and_then(Value::as_str).unwrap_or_default();
    let (title, body) = (text("title"), text(BODY));
    let tags: Vec<String> = now.values.keys().filter_map(|path| path.strip_prefix(TAGS)).map(String::from).collect();
    let mut said = vec![Said::Text(body), Said::Tags(&tags)];
    if !title.trim().is_empty() {
        said.push(Said::Title(title));
    }
    // Its file has at its head what an import had put at the top of the text.
    let as_its_file = without_fenced_front_matter(body);
    if as_its_file.len() < body.len() {
        said.push(Said::Text(as_its_file));
    }
    let mut kept = digests(t, id)?;
    let had = kept.len();
    for digest in said.into_iter().map(Said::digest) {
        if !kept.as_chunks::<SIZE>().0.contains(&digest) {
            kept.extend(digest);
        }
    }
    if kept.len() == had {
        return Ok(());
    }
    let last = &kept[kept.len().saturating_sub(MOST * SIZE)..];
    t.prepare_cached("INSERT INTO sync_note_past (memo_id, digests) VALUES (?1, ?2) ON CONFLICT(memo_id) DO UPDATE SET digests=?2")?
        .execute(params![id, last])?;
    Ok(())
}

impl Db {
    /// The notes `uids`, wherever they are; those that nobody ever heard of are left out.
    pub(crate) fn sync_strays(&self, uids: &[String]) -> Result<HashMap<String, Stray>> {
        let found = self.with_sync(|t, _| {
            let mut found = HashMap::new();
            for uid in uids {
                let here = t.prepare_cached("SELECT id FROM memos WHERE uid=?1")?.query_row([uid], |r| r.get(0)).optional()?;
                let stray = match here {
                    Some(id) => Some(Stray::Here(id)),
                    None => objects::by_uid(t, Kind::Note, uid)?.and_then(|known| {
                        let was_secret = known.state.was_secret();
                        Some(Stray::Gone { at: known.state.d?.by.latest()?, was_secret })
                    }),
                };
                found.extend(stray.map(|stray| (uid.clone(), stray)));
            }
            Ok(found)
        })?;
        Ok(found.unwrap_or_default())
    }

    /// What the note `memo` was here since the user's devices exchange it. Nothing when they do not.
    pub(crate) fn sync_past_of(&self, memo: i64) -> Result<Past> {
        let kept = self.with(|c| digests(c, memo))?;
        Ok(Past(kept.as_chunks::<SIZE>().0.iter().copied().collect()))
    }
}
