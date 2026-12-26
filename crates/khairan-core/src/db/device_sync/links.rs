//! The texts of notes on their way to another device: the address of a thing of this device becomes
//! the name it has on every device (`steno:note/~<uid>`), and back.
//!
//! A bare number would name another note there, and a meeting's id holds its title. A name whose
//! thing is not here (yet) stays in the text: plain text for the interface, a link again once the
//! thing arrives ([`relink`]).

use super::ids::{self, Part};
use crate::db::Db;
use crate::db::links::{Seeds, reindex_links, spread};
use crate::db::memos::{write_body, write_summary};
use crate::db::privacy::{Withdrawn, memos_withdrawn};
use crate::device_sync::state::Kind;
use crate::inbound::links::{Address, NamedKind, address, named_address, try_rewrite_addresses};
use crate::model::{LinkKind, LinkRef};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

/// What a link of a note names: an object, or a part of one.
enum Target {
    Object(Kind),
    Part(Part),
    /// The same on every device: a person's key.
    Everywhere,
}

fn target_of(kind: LinkKind) -> Target {
    match kind {
        LinkKind::Note => Target::Object(Kind::Note),
        LinkKind::Project => Target::Object(Kind::Project),
        LinkKind::Meeting => Target::Object(Kind::Meeting),
        LinkKind::Extract => Target::Part(Part::Extract),
        LinkKind::Action => Target::Part(Part::Action),
        LinkKind::Decision => Target::Part(Part::Decision),
        LinkKind::Person => Target::Everywhere,
    }
}

/// `body`, its links named as on every device.
pub(super) fn to_portable(t: &Connection, body: &str) -> rusqlite::Result<String> {
    try_rewrite_addresses(body, |a| {
        let uid = match a {
            Address::Named { .. } => return Ok(None),
            Address::File(id) => return Ok(Some(named_address(NamedKind::File, &ids::linked_part_uid(t, Part::File, *id)?))),
            Address::Link(link) => match target_of(link.kind) {
                Target::Everywhere => return Ok(None),
                Target::Object(kind) => ids::linked_uid(t, kind, &link.target)?,
                // `<id>`, or `<meeting>/<id>`.
                Target::Part(part) => match link.target.rsplit('/').next().and_then(|id| id.parse().ok()) {
                    Some(id) => ids::linked_part_uid(t, part, id)?,
                    None => return Ok(None),
                },
            },
        };
        let Address::Link(link) = a else { return Ok(None) };
        Ok(Some(named_address(NamedKind::Link(link.kind), &uid)))
    })
}

/// The address here of the thing of kind `kind` named `uid`, `None` when it is not here.
fn local_address(t: &Connection, memo_id: i64, kind: NamedKind, uid: &str) -> rusqlite::Result<Option<String>> {
    let link = match kind {
        NamedKind::File => {
            let id = ids::part_local(t, Part::File, uid)?;
            let own = |id: &i64| {
                t.prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_files WHERE id=?1 AND memo_id=?2)")?
                    .query_row([*id, memo_id], |r| r.get::<_, bool>(0))
            };
            // A reference to a file only means one of its own note.
            return match id {
                Some(id) if own(&id)? => Ok(Some(format!("steno:file/{id}"))),
                _ => Ok(None),
            };
        }
        NamedKind::Link(link) => link,
    };
    let target = match target_of(link) {
        Target::Everywhere => None,
        // One that is gone keeps the address it had: what is known of it (a reference to something that
        // was confidential) stays.
        Target::Object(kind) => match ids::local_of(t, kind, uid)? {
            Some(id) => Some(id),
            None => ids::gone_id(t, kind, uid)?,
        },
        Target::Part(part) => match ids::part_local(t, part, uid)? {
            Some(id) if matches!(part, Part::Action | Part::Decision) => {
                let table = if part == Part::Action { "actions" } else { "decisions" };
                t.prepare_cached(&format!("SELECT meeting_id || '/' || id FROM {table} WHERE id=?1"))?
                    .query_row([id], |r| r.get(0))
                    .optional()?
            }
            id => id.map(|id| id.to_string()),
        },
    };
    Ok(target.map(|target| address(&LinkRef { kind: link, target })))
}

/// A text received, as it is kept here.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Localized {
    pub text: String,
    /// The objects its links name that are not here: kind and uid. A part (an action, an extract…)
    /// comes with its meeting, which the link does not name: any meeting that arrives may hold it.
    pub waits: Vec<(&'static str, String)>,
}

/// `body` (as [`to_portable`] gives it, or as kept here) with the address of what is here, for the
/// note `memo_id`.
pub(super) fn to_local(t: &Connection, memo_id: i64, body: &str) -> rusqlite::Result<Localized> {
    let mut waits: Vec<(&'static str, String)> = Vec::new();
    let text = try_rewrite_addresses(body, |a| {
        let Address::Named { kind, uid } = a else { return Ok(None) };
        let here = local_address(t, memo_id, *kind, uid)?;
        if here.is_none() && *kind != NamedKind::File {
            let wait = (kind.as_str(), uid.clone());
            if !waits.contains(&wait) {
                waits.push(wait);
            }
        }
        Ok::<_, rusqlite::Error>(here)
    })?;
    Ok(Localized { text, waits })
}

impl Db {
    /// `body`, a text the note `memo_id` had earlier, with the address of what has come from another device since.
    pub(in crate::db) fn text_since(&self, memo_id: i64, body: &str) -> Result<String> {
        Ok(self.with(|c| to_local(c, memo_id, body))?.text)
    }
}

/// Reads the text of the note `memo_id` again: a name whose thing has arrived becomes its address.
/// The value the other devices know does not change. What this made confidential is added to
/// `withdrawn`. Returns what the text still waits for, `None` when nothing was to change.
pub(super) fn relink(t: &Transaction<'_>, memo_id: i64, withdrawn: &mut Vec<Withdrawn>) -> Result<Option<Localized>> {
    let found: Option<(String, String, String)> = t
        .prepare_cached("SELECT m.title, m.created_at, b.body FROM memos m JOIN memo_bodies b ON b.memo_id = m.id WHERE m.id=?1")?
        .query_row([memo_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?;
    let Some((title, created_at, body)) = found else { return Ok(None) };
    let local = to_local(t, memo_id, &body)?;
    if local.text == body {
        return Ok(None);
    }
    write_body(t, memo_id, &local.text)?;
    write_summary(t, memo_id, &title, &local.text, &created_at)?;
    t.prepare_cached("UPDATE memos SET revision=revision+1 WHERE id=?1")?.execute(params![memo_id])?;
    if reindex_links(t, memo_id, &local.text)?.any_confidential {
        let flagged = spread(t, &Seeds::memo(memo_id))?;
        let raised = memos_withdrawn(t, &flagged, &[], &[])?;
        withdrawn.push(Withdrawn::notes(flagged, Vec::new(), raised));
    }
    Ok(Some(local))
}
