//! The names the exchanged things have on every device (UUIDs), and what they are here.
//!
//! An object's is kept with it (`memos.uid`, `memo_folders.uid`, the share ids), and a part's in
//! `sync_items`. What was there when the sync was turned on is named after what it is, so that two
//! copies of one database, or two imports of the same files, name the same things the same.

use crate::device_sync::state::Kind;
use crate::device_sync::value::hex_prefix;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

/// Objects named in one transaction.
pub(super) const NAMED_AT_ONCE: usize = 1_000;

/// A name made of `parts`: the same on every device that has the same ones.
pub(super) fn derived(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        // With its length (as wide on every device): the end of a part is never the start of the next.
        hash.update(u64::try_from(part.len()).unwrap_or(u64::MAX).to_le_bytes());
        hash.update(part.as_bytes());
    }
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&hash.finalize()[..16]);
    uuid::Builder::from_custom_bytes(bytes).into_uuid().to_string()
}

/// Where the objects of a kind are, and where their name is kept.
struct Home {
    rows: &'static str,
    /// The table that holds the name, its column naming the object, and the name's.
    names: &'static str,
    object: &'static str,
    name: &'static str,
}

fn home(kind: Kind) -> Option<Home> {
    let home = |rows, names, object, name| Some(Home { rows, names, object, name });
    match kind {
        Kind::Device => home("sync_devices", "sync_devices", "id", "id"),
        Kind::Project => home("projects", "project_shares", "project_id", "share_id"),
        Kind::Folder => home("memo_folders", "memo_folders", "id", "uid"),
        Kind::Note => home("memos", "memos", "id", "uid"),
        Kind::Meeting => home("meetings", "meeting_shares", "meeting_id", "share_id"),
        Kind::Unknown => None,
    }
}

/// Whether the object `id` is there.
pub(super) fn exists(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<bool> {
    let Some(h) = home(kind) else { return Ok(false) };
    t.prepare_cached(&format!("SELECT EXISTS (SELECT 1 FROM {} WHERE id=?1)", h.rows))?.query_row([id], |r| r.get(0))
}

/// The name kept with the object `id`.
pub(super) fn kept_name(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<Option<String>> {
    let Some(h) = home(kind) else { return Ok(None) };
    let name = t
        .prepare_cached(&format!("SELECT {} FROM {} WHERE {}=?1", h.name, h.names, h.object))?
        .query_row([id], |r| r.get::<_, Option<String>>(0))
        .optional()?;
    Ok(name.flatten())
}

/// Keeps `uid` as the name of the object `id`, unless it has one.
pub(super) fn keep_name(t: &Connection, kind: Kind, id: &str, uid: &str) -> rusqlite::Result<()> {
    match kind {
        Kind::Folder | Kind::Note => {
            let table = if kind == Kind::Note { "memos" } else { "memo_folders" };
            t.prepare_cached(&format!("UPDATE {table} SET uid=?2 WHERE id=?1 AND uid IS NULL"))?.execute([id, uid])?;
        }
        Kind::Project | Kind::Meeting => {
            let (table, object) = if kind == Kind::Project { ("project_shares", "project_id") } else { ("meeting_shares", "meeting_id") };
            t.prepare_cached(&format!("INSERT INTO {table} ({object}, share_id) VALUES (?1, ?2) ON CONFLICT DO NOTHING"))?
                .execute([id, uid])?;
        }
        Kind::Device | Kind::Unknown => {}
    }
    Ok(())
}

/// The object `id` was joined to the one the group names `uid`, and goes by that name. A project keeps the
/// one it was exported with.
pub(super) fn take_name(t: &Connection, kind: Kind, id: &str, uid: &str) -> rusqlite::Result<()> {
    if kind == Kind::Folder {
        t.prepare_cached("UPDATE memo_folders SET uid=?2 WHERE id=?1")?.execute([id, uid])?;
    }
    Ok(())
}

/// The name of the object `id`, given now when it has none. `None`: it is not there.
pub(super) fn uid_of(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<Option<String>> {
    // The group's name for it comes first: a project joined to one of the group keeps the share id it
    // was exported with.
    let known = t
        .prepare_cached("SELECT uid FROM sync_objects WHERE kind=?1 AND local_id=?2 AND here=1")?
        .query_row([kind.as_str(), id], |r| r.get(0))
        .optional()?;
    if known.is_some() || !exists(t, kind, id)? {
        return Ok(known);
    }
    if let Some(uid) = kept_name(t, kind, id)? {
        return Ok(Some(uid));
    }
    if let Some(day) = day_of(t, kind, id)? {
        let group: Option<String> = t.prepare_cached("SELECT group_id FROM sync_state")?.query_row([], |r| r.get(0)).optional()?;
        if let Some(group) = group {
            let uid = day_name(t, &group, &day)?;
            keep_name(t, kind, id, &uid)?;
            return Ok(Some(uid));
        }
    }
    let made: Option<(String, i64)> = t
        .prepare_cached("SELECT s.device, d.made FROM sync_dirty d JOIN sync_state s WHERE d.kind=?1 AND d.id=?2 AND d.made > 0")?
        .query_row([kind.as_str(), id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    // The same in a copy of the database taken before it had one: put back, it holds the same thing.
    let same = made.map(|(device, made)| derived(&["made", &device, kind.as_str(), id, &made.to_string()]));
    let uid = match same {
        Some(uid) if local_of(t, kind, &uid)?.is_none() => uid,
        // The thing came back under another number before this one was named: they are two from now on.
        _ => uuid::Uuid::new_v4().to_string(),
    };
    keep_name(t, kind, id, &uid)?;
    Ok(Some(uid))
}

/// The day the note `id` is the note of, out of the trash.
fn day_of(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<Option<String>> {
    if kind != Kind::Note {
        return Ok(None);
    }
    let day = t.prepare_cached("SELECT day FROM memos WHERE id=?1 AND deleted_at IS NULL")?.query_row([id], |r| r.get(0)).optional()?;
    Ok(day.flatten())
}

/// The name of the note of `day` on every device of `group`: the first that is neither here nor remembered, so that one
/// begun after the earlier one was thrown away or deleted is another. With the group, as the name is written in the files of
/// a linked folder, which several people may share.
fn day_name(t: &Connection, group: &str, day: &str) -> rusqlite::Result<String> {
    let mut remembered = t.prepare_cached("SELECT EXISTS (SELECT 1 FROM sync_objects WHERE kind=?1 AND uid=?2)")?;
    let mut rank = 0_u32;
    loop {
        let uid = derived(&["day", group, day, &rank.to_string()]);
        if local_of(t, Kind::Note, &uid)?.is_none() && !remembered.query_row([Kind::Note.as_str(), &uid], |r| r.get::<_, bool>(0))? {
            return Ok(uid);
        }
        rank += 1;
    }
}

/// The object named `uid`, when it is there.
pub(super) fn local_of(t: &Connection, kind: Kind, uid: &str) -> rusqlite::Result<Option<String>> {
    let known: Option<String> = t
        .prepare_cached("SELECT local_id FROM sync_objects WHERE kind=?1 AND uid=?2 AND here=1")?
        .query_row([kind.as_str(), uid], |r| r.get(0))
        .optional()?;
    match (known, home(kind)) {
        (None, Some(h)) => t
            .prepare_cached(&format!("SELECT CAST({} AS TEXT) FROM {} WHERE {}=?1", h.object, h.names, h.name))?
            .query_row([uid], |r| r.get(0))
            .optional(),
        (known, _) => Ok(known),
    }
}

/// The name of the object `id` that a text names, there or not: remembered from now on, so that the
/// text keeps the same value once the object is gone, exchanged or not.
pub(super) fn linked_uid(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<String> {
    let Some(uid) = uid_of(t, kind, id)? else { return uid_of_gone(t, kind, id) };
    t.prepare_cached("INSERT INTO sync_objects (kind, uid, local_id, here, seq) VALUES (?1, ?2, ?3, 1, 0) ON CONFLICT DO NOTHING")?
        .execute([kind.as_str(), &uid, id])?;
    Ok(uid)
}

/// The name of an object that is not there (any more), as a link to it gives it: the one it had, else
/// one remembered from now on.
fn uid_of_gone(t: &Connection, kind: Kind, id: &str) -> rusqlite::Result<String> {
    let known = t
        .prepare_cached("SELECT uid FROM sync_objects WHERE kind=?1 AND local_id=?2 ORDER BY id DESC LIMIT 1")?
        .query_row([kind.as_str(), id], |r| r.get(0))
        .optional()?;
    if let Some(uid) = known {
        return Ok(uid);
    }
    let uid = derived(&["gone", kind.as_str(), id]);
    t.prepare_cached("INSERT INTO sync_objects (kind, uid, local_id, seq) VALUES (?1, ?2, ?3, 0) ON CONFLICT DO NOTHING")?.execute([
        kind.as_str(),
        &uid,
        id,
    ])?;
    Ok(uid)
}

/// The id the object named `uid` had here, when it is gone and that id still means it.
pub(super) fn gone_id(t: &Connection, kind: Kind, uid: &str) -> rusqlite::Result<Option<String>> {
    let id: Option<String> = t
        .prepare_cached("SELECT local_id FROM sync_objects WHERE kind=?1 AND uid=?2")?
        .query_row([kind.as_str(), uid], |r| r.get(0))
        .optional()?
        .flatten();
    let Some(id) = id else { return Ok(None) };
    // Given again since: it would name another object.
    Ok(if exists(t, kind, &id)? || uid_of_gone(t, kind, &id)? != uid { None } else { Some(id) })
}

/// The number the object named `uid` had here, when it is gone: it takes it again when it comes back, and
/// the links to it lead to it again. `None`: the next one.
pub(super) fn number_it_had(t: &Connection, kind: Kind, uid: &str) -> rusqlite::Result<Option<i64>> {
    Ok(gone_id(t, kind, uid)?.and_then(|id| id.parse().ok()))
}

/// Names the objects that have no name yet after what they are, [`NAMED_AT_ONCE`] at most. Whether
/// some are left.
pub(super) fn name_after_what_they_are(t: &Connection, group: &str) -> rusqlite::Result<bool> {
    let mut left = NAMED_AT_ONCE;
    // By id: of two that are the same, the older one gets the first name.
    let queries = [
        (
            Kind::Project,
            "SELECT id, created_at, NULL, NULL FROM projects WHERE id NOT IN (SELECT project_id FROM project_shares) ORDER BY id",
        ),
        (Kind::Folder, "SELECT id, created_at, NULL, NULL FROM memo_folders WHERE uid IS NULL ORDER BY id"),
        (
            Kind::Note,
            "SELECT m.id, m.created_at, o.source_path, o.content_sha256 FROM memos m LEFT JOIN memo_origins o ON o.memo_id = m.id \
             WHERE m.uid IS NULL ORDER BY m.id",
        ),
        (
            Kind::Meeting,
            "SELECT id, started_at, ended_at, NULL FROM meetings WHERE id NOT IN (SELECT meeting_id FROM meeting_shares) ORDER BY id",
        ),
    ];
    for (kind, sql) in queries {
        type Row = (String, String, Option<String>, Option<String>);
        let rows: Vec<Row> = t
            .prepare_cached(&format!("SELECT CAST(id AS TEXT), * FROM ({sql} LIMIT ?1)"))?
            .query_map([i64::try_from(left).unwrap_or(i64::MAX)], |r| Ok((r.get(0)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?;
        left -= rows.len();
        for (id, since, second, third) in rows {
            if let Some(day) = day_of(t, kind, &id)? {
                keep_name(t, kind, &id, &day_name(t, group, &day)?)?;
                continue;
            }
            let mut parts = vec![kind.as_str()];
            match (kind, &second, &third) {
                // Imported from a file: the same file imported elsewhere is the same note.
                (Kind::Note, Some(path), Some(sha256)) => parts.extend(["file", path, sha256]),
                _ => parts.extend([id.as_str(), &since, second.as_deref().unwrap_or_default()]),
            }
            let mut rank = 0_u32;
            let uid = loop {
                let n = rank.to_string();
                let uid = derived(&[&parts[..], &[n.as_str()]].concat());
                if local_of(t, kind, &uid)?.is_none() {
                    break uid;
                }
                rank += 1;
            };
            keep_name(t, kind, &id, &uid)?;
        }
    }
    Ok(left == 0)
}

/// A part of an object that a link or a value names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Action,
    Decision,
    Extract,
    /// An attachment of a note.
    File,
    ProjectDoc,
    /// A line of a meeting's notepad.
    Line,
    MeetingDoc,
}

impl Part {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Part::Action => "action",
            Part::Decision => "decision",
            Part::Extract => "extract",
            Part::File => "file",
            Part::ProjectDoc => "project_doc",
            Part::Line => "line",
            Part::MeetingDoc => "meeting_doc",
        }
    }

    /// Where its rows are.
    fn tables(self) -> &'static [&'static str] {
        match self {
            // An action the user removed keeps its id there.
            Part::Action => &["actions", "removed_actions"],
            Part::Decision => &["decisions"],
            Part::Extract => &["extracts"],
            Part::File => &["memo_files"],
            Part::ProjectDoc => &["project_files"],
            Part::Line => &["notes"],
            Part::MeetingDoc => &["context_files"],
        }
    }
}

/// The name of the part `id`, and the object it was named in.
pub(super) fn known_part(t: &Connection, part: Part, id: i64) -> rusqlite::Result<Option<(String, String)>> {
    t.prepare_cached("SELECT uid, owner FROM sync_items WHERE kind=?1 AND local_id=?2")?
        .query_row(params![part.as_str(), id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

/// Remembers that the part `id` of the object `owner` is named `uid`.
pub(super) fn name_part(t: &Connection, part: Part, id: i64, owner: &str, uid: &str) -> rusqlite::Result<()> {
    t.prepare_cached("INSERT OR REPLACE INTO sync_items (kind, local_id, owner, uid) VALUES (?1, ?2, ?3, ?4)")?.execute(params![
        part.as_str(),
        id,
        owner,
        uid
    ])?;
    Ok(())
}

/// The name of the part `id` of the object `owner`, made now of what it holds (`seed`) when it has
/// none: the same file added to one note on two computers, or two copies of one database, give the
/// same. Of two parts there that hold the same, the second gets another.
///
/// One that went to another object (a document, with its project merged into another) is another part
/// there: the object it left may come back, with it.
pub(super) fn part_uid(t: &Connection, part: Part, id: i64, owner: &str, seed: &[&str]) -> rusqlite::Result<String> {
    if let Some((uid, named_in)) = known_part(t, part, id)?
        && (named_in == owner || named_in.is_empty())
    {
        return Ok(uid);
    }
    let mut rank = 0_u32;
    loop {
        let uid = nth_part_uid(part, owner, rank, seed);
        if part_local(t, part, &uid)?.is_none() {
            name_part(t, part, id, owner, &uid)?;
            return Ok(uid);
        }
        rank += 1;
    }
}

/// The name [`part_uid`] gives to the part number `rank` of those of `owner` that hold `seed`.
pub(super) fn nth_part_uid(part: Part, owner: &str, rank: u32, seed: &[&str]) -> String {
    derived(&[&[part.as_str(), owner, rank.to_string().as_str()], seed].concat())
}

/// The part named `uid`, when it is there (the latest one: a part taken away and added again is
/// another row).
pub(super) fn part_local(t: &Connection, part: Part, uid: &str) -> rusqlite::Result<Option<i64>> {
    let there: Vec<String> = part.tables().iter().map(|table| format!("EXISTS (SELECT 1 FROM {table} WHERE id = i.local_id)")).collect();
    t.prepare_cached(&format!("SELECT max(i.local_id) FROM sync_items i WHERE i.kind=?1 AND i.uid=?2 AND ({})", there.join(" OR ")))?
        .query_row([part.as_str(), uid], |r| r.get(0))
}

/// The number the part named `uid` had here, when it is gone and that number still means it: as
/// [`number_it_had`], it takes it again.
pub(super) fn part_it_had(t: &Connection, part: Part, uid: &str) -> rusqlite::Result<Option<i64>> {
    let there: Vec<String> = part.tables().iter().map(|table| format!("EXISTS (SELECT 1 FROM {table} WHERE id = i.local_id)")).collect();
    t.prepare_cached(&format!("SELECT max(i.local_id) FROM sync_items i WHERE i.kind=?1 AND i.uid=?2 AND NOT ({})", there.join(" OR ")))?
        .query_row([part.as_str(), uid], |r| r.get(0))
}

/// The name of the part `id` that a link names, whether it is there or not (then remembered from now
/// on, as [`uid_of_gone`] does).
pub(super) fn linked_part_uid(t: &Connection, part: Part, id: i64) -> rusqlite::Result<String> {
    if let Some((uid, _)) = known_part(t, part, id)? {
        return Ok(uid);
    }
    let (kind, columns) = match part {
        Part::Action => (Kind::Meeting, "meeting_id, coalesce(summary_owner, owner, ''), coalesce(summary_text, text, '')"),
        Part::Decision => (Kind::Meeting, "meeting_id, '', coalesce(summary_text, text, '')"),
        Part::Extract => (Kind::Meeting, "meeting_id, created_at, ''"),
        Part::File => (Kind::Note, "CAST(memo_id AS TEXT), name, sha256"),
        Part::ProjectDoc => (Kind::Project, "CAST(project_id AS TEXT), name, text"),
        // No link names one.
        Part::Line | Part::MeetingDoc => return Ok(derived(&["gone", part.as_str(), &id.to_string()])),
    };
    for table in part.tables() {
        let found: Option<(String, String, String)> = t
            .prepare_cached(&format!("SELECT {columns} FROM {table} WHERE id=?1"))?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        if let Some((owner, a, b)) = found
            && let Some(owner) = uid_of(t, kind, &owner)?
        {
            let b = if part == Part::ProjectDoc { hex_prefix(b.as_bytes(), 32) } else { b };
            return part_uid(t, part, id, &owner, &[&a, &b]);
        }
    }
    let uid = derived(&["gone", part.as_str(), &id.to_string()]);
    name_part(t, part, id, "", &uid)?;
    Ok(uid)
}
