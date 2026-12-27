//! How the changes made on this device are seen: TEMP triggers that put the object a write touches in
//! `sync_dirty`, on every connection that writes and only while the sync is on. Without it, there is
//! none, and no write costs anything more.
//!
//! TEMP, created each time a database is opened (as `people::track_people` does): no migration that
//! rebuilds a table can lose one. What is only derived from the rest (a note's first line, excerpt,
//! sort key, search text and revision) does not count.

use crate::device_sync::stamp::Stamp;
use rusqlite::{Connection, OptionalExtension};

/// The present instant, in milliseconds.
const NOW: &str = "CAST(unixepoch('subsec') * 1000 AS INTEGER)";

/// The table that says, while a change received is written, when it was made ([`follow_from`]).
const FOLLOWED: &str = "steno_sync_followed";

/// Marks the object of kind `kind` whose id is the expression `id` as written now.
fn mark(kind: &str, id: &str) -> String {
    if kind == "meeting" {
        return mark_meetings(&format!("SELECT {id} AS id WHERE {id} IS NOT NULL"));
    }
    // Not `ON CONFLICT`: the policy of the statement that fires the trigger would replace it.
    format!(
        "UPDATE sync_dirty SET at = {NOW} WHERE kind = '{kind}' AND id = CAST({id} AS TEXT); \
         INSERT INTO sync_dirty (kind, id, at) SELECT '{kind}', {id}, {NOW} \
         WHERE {id} IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sync_dirty WHERE kind = '{kind}' AND id = CAST({id} AS TEXT)); "
    )
}

/// Marks as written now the meetings whose `id` the query `found` selects. What only follows from something
/// another device did does not make a change of the user's older, nor is it one.
fn mark_meetings(found: &str) -> String {
    let followed = format!("(SELECT at FROM temp.{FOLLOWED})");
    format!(
        "UPDATE sync_dirty SET at = CASE WHEN {followed} IS NULL THEN {NOW} ELSE at END, \
         follows = CASE WHEN {followed} IS NOT NULL THEN follows END WHERE kind = 'meeting' AND id IN ({found}); \
         INSERT INTO sync_dirty (kind, id, at, follows) SELECT 'meeting', x.id, {NOW}, {followed} FROM ({found}) x \
         WHERE NOT EXISTS (SELECT 1 FROM sync_dirty d WHERE d.kind = 'meeting' AND d.id = x.id); "
    )
}

/// Marks the object `NEW.id`, just made, as [`mark`] does.
fn mark_new(kind: &str) -> String {
    format!("{} UPDATE sync_dirty SET made = at WHERE kind = '{kind}' AND id = CAST(NEW.id AS TEXT); ", mark(kind, "NEW.id"))
}

/// The object `OLD.id` is gone: cut from its row at once, whose id may be given again (a meeting's
/// is). Its deletion is told later (`capture::take_deletion`).
fn cut(kind: &str) -> String {
    format!(
        "UPDATE sync_objects SET here = 0, gone = 1 WHERE kind = '{kind}' AND local_id = CAST(OLD.id AS TEXT) AND here = 1; \
         DELETE FROM sync_dirty WHERE kind = '{kind}' AND id = CAST(OLD.id AS TEXT); "
    )
}

/// The triggers: a name, what fires it, and what it does.
fn triggers() -> Vec<(String, String, String)> {
    let mut all = Vec::new();
    let mut add = |name: &str, when: &str, does: String| all.push((name.to_string(), when.to_string(), does));

    // The objects themselves, and the columns that are values of theirs.
    let objects = [
        ("project", "projects", "name, context, template, language, archived, created_at, confidential, retention_days"),
        ("folder", "memo_folders", "parent_id, project_id, name, position, created_at, private"),
        ("note", "memos", "title, project_id, folder_id, confidential, source, created_at, updated_at, pinned_at, deleted_at, day"),
        ("meeting", "meetings", "title, title_source, started_at, ended_at, status, confidential, call_app, project_id, deleted_at"),
        ("device", "sync_devices", "key, name, type, addresses, port, added_at, removed_at, mirrors, asks, answers, level, ai"),
    ];
    for (kind, table, columns) in objects {
        add(&format!("{kind}_i"), &format!("AFTER INSERT ON {table}"), mark_new(kind));
        add(&format!("{kind}_u"), &format!("AFTER UPDATE OF {columns} ON {table}"), mark(kind, "NEW.id"));
        add(&format!("{kind}_d"), &format!("AFTER DELETE ON {table}"), cut(kind));
    }
    // What was in a folder or a project is put out of it when that is deleted: where it is then is no choice of the
    // user's, until they move it.
    let of_a_project = "OLD.project_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM projects WHERE id = OLD.project_id)";
    let falls_out = |kind: &str, fell_out: &str| {
        let fell_out = format!("UPDATE sync_dirty SET fell_out = {fell_out} WHERE kind = '{kind}' AND id = CAST(NEW.id AS TEXT); ");
        mark(kind, "NEW.id") + &fell_out
    };
    for (kind, table, folder) in [("folder", "memo_folders", "parent_id"), ("note", "memos", "folder_id")] {
        let of_a_folder = format!("NOT EXISTS (SELECT 1 FROM memo_folders WHERE id = OLD.{folder})");
        add(
            &format!("{kind}_place"),
            &format!(
                "AFTER UPDATE OF {folder}, project_id ON {table} \
                 WHEN OLD.{folder} IS NOT NEW.{folder} OR OLD.project_id IS NOT NEW.project_id"
            ),
            falls_out(kind, &format!("CASE WHEN OLD.{folder} IS NULL THEN {of_a_project} ELSE {of_a_folder} END")),
        );
    }
    add(
        "meeting_place",
        "AFTER UPDATE OF project_id ON meetings WHEN OLD.project_id IS NOT NEW.project_id",
        falls_out("meeting", of_a_project),
    );
    // A project made confidential, or public again, says something of its folders.
    add(
        "project_folders",
        "AFTER UPDATE OF confidential ON projects WHEN OLD.confidential IS NOT NEW.confidential",
        format!(
            "INSERT INTO sync_dirty (kind, id, at) SELECT 'folder', f.id, {NOW} FROM memo_folders f \
             WHERE f.project_id = NEW.id AND NOT EXISTS (SELECT 1 FROM sync_dirty d WHERE d.kind = 'folder' AND d.id = CAST(f.id AS TEXT)); "
        ),
    );

    // The rows that belong to them, and the columns that count.
    let parts = [
        ("project_doc", "project_files", "name, kind, size, text, truncated, added_at", "project", "project_id"),
        ("project_status", "project_status", "markdown, updated_at", "project", "project_id"),
        ("note_body", "memo_bodies", "body", "note", "memo_id"),
        ("note_tag", "memo_tags", "tag, tag_key", "note", "memo_id"),
        ("note_file", "memo_files", "name, mime, size, sha256, added_at", "note", "memo_id"),
        ("note_embed", "memo_embeds", "file_id", "note", "memo_id"),
        (
            "meeting_sentence",
            "segments",
            "seq, ts, t0, t1, channel, speaker, text, private, is_echo, original_text",
            "meeting",
            "meeting_id",
        ),
        ("meeting_speaker", "speakers", "label, display_name", "meeting", "meeting_id"),
        ("meeting_line", "notes", "ts, text, source, at_s, kind, private", "meeting", "meeting_id"),
        (
            "meeting_summary",
            "reports",
            "markdown, generated_at, provider, model, correlated, edited, correlation_notes_rev",
            "meeting",
            "meeting_id",
        ),
        ("meeting_ref", "report_refs", "kind, ref, title, url, verified, note, merged_from", "meeting", "meeting_id"),
        ("meeting_context", "meeting_context", "text, template", "meeting", "meeting_id"),
        ("meeting_doc", "context_files", "name, kind, size, text, truncated, added_at", "meeting", "meeting_id"),
        ("meeting_person", "meeting_participants", "name, email, source", "meeting", "meeting_id"),
        ("meeting_tag", "meeting_tags", "tag, tag_key", "meeting", "meeting_id"),
        ("meeting_origin", "meeting_origins", "kind, name, external_id, imported_at", "meeting", "meeting_id"),
        (
            "meeting_action",
            "actions",
            "owner, text, due, status, source, due_restated, summary_text, summary_owner, owner_edited, due_edited_at, merged_from, \
             check_status, check_evidence, check_url, checked_at, check_notes_rev",
            "meeting",
            "meeting_id",
        ),
        (
            "meeting_removed",
            "removed_actions",
            "owner, text, due, status, source, due_restated, summary_text, summary_owner, owner_edited, due_edited_at, merged_from, \
             segments, removed_at",
            "meeting",
            "meeting_id",
        ),
        (
            "meeting_decision",
            "decisions",
            "text, created_at, replaced_in, replaced_by, replaced_at, merged_from, summary_text",
            "meeting",
            "meeting_id",
        ),
        ("meeting_chapter", "chapters", "segment_id, title", "meeting", "meeting_id"),
        ("meeting_extract", "extracts", "title, created_at, updated_at", "meeting", "meeting_id"),
    ];
    for (name, table, columns, kind, owner) in parts {
        add(&format!("{name}_i"), &format!("AFTER INSERT ON {table}"), mark(kind, &format!("NEW.{owner}")));
        add(&format!("{name}_u"), &format!("AFTER UPDATE OF {columns} ON {table}"), mark(kind, &format!("NEW.{owner}")));
        add(&format!("{name}_d"), &format!("AFTER DELETE ON {table}"), mark(kind, &format!("OLD.{owner}")));
    }

    // The sentences an action, a decision or a passage comes from.
    for (table, item, items) in [
        ("action_sources", "action_id", "actions"),
        ("decision_sources", "decision_id", "decisions"),
        ("extract_segments", "extract_id", "extracts"),
    ] {
        let meeting = |row: &str| format!("(SELECT meeting_id FROM {items} WHERE id = {row}.{item})");
        add(&format!("{table}_i"), &format!("AFTER INSERT ON {table}"), mark("meeting", &meeting("NEW")));
        add(&format!("{table}_d"), &format!("AFTER DELETE ON {table}"), mark("meeting", &meeting("OLD")));
    }
    // The file a meeting was imported from. That it is given its name says nothing.
    add("meeting_import", "AFTER UPDATE OF imported_from, imported_at, exported_at ON meeting_shares", mark("meeting", "NEW.meeting_id"));
    // A meeting made confidential, or public again, says something of the decisions it replaced.
    add(
        "meeting_replaced",
        "AFTER UPDATE OF confidential ON meetings WHEN OLD.confidential IS NOT NEW.confidential",
        mark_meetings("SELECT DISTINCT meeting_id AS id FROM decisions WHERE replaced_in = NEW.id"),
    );
    // A line that cites something confidential stays here until that is public again, or gone.
    let citing = |what: &str| mark_meetings(&format!("SELECT DISTINCT meeting_id AS id FROM notes WHERE text LIKE '%steno:{what}%'"));
    let (note, meeting) = (citing("note/' || OLD.id || '"), citing("%/' || OLD.id || '"));
    let of_a_secret_project = "EXISTS (SELECT 1 FROM projects WHERE id = OLD.project_id AND confidential <> 0)";
    for (name, when, does) in [
        ("cited_note", "AFTER UPDATE OF confidential ON memos WHEN OLD.confidential <> 0 AND NEW.confidential = 0".to_string(), &note),
        (
            "cited_note_moved",
            format!("AFTER UPDATE OF project_id ON memos WHEN OLD.project_id IS NOT NEW.project_id AND {of_a_secret_project}"),
            &note,
        ),
        ("cited_note_gone", format!("AFTER DELETE ON memos WHEN OLD.confidential <> 0 OR {of_a_secret_project}"), &note),
        ("cited_meeting", "AFTER UPDATE OF confidential ON meetings WHEN OLD.confidential <> 0 AND NEW.confidential = 0".into(), &meeting),
        ("cited_meeting_gone", "AFTER DELETE ON meetings WHEN OLD.confidential <> 0".into(), &meeting),
        // With all that is in it.
        (
            "cited_project",
            "AFTER UPDATE OF confidential ON projects WHEN OLD.confidential <> 0 AND NEW.confidential = 0".into(),
            &citing(""),
        ),
        ("cited_project_gone", "AFTER DELETE ON projects WHEN OLD.confidential <> 0".into(), &citing("")),
    ] {
        add(name, &when, does.clone());
    }
    // A note withdrawn takes back what the summaries and the checks written before said of the notes.
    for (name, when, rev) in [
        ("notes_rev_i", "AFTER INSERT ON runtime WHEN NEW.key = 'notes_rev'", "0"),
        ("notes_rev_u", "AFTER UPDATE OF value ON runtime WHEN NEW.key = 'notes_rev'", "CAST(OLD.value AS INTEGER)"),
    ] {
        let written = format!(
            "SELECT meeting_id AS id FROM reports WHERE correlation_notes_rev = {rev} \
             UNION SELECT meeting_id FROM actions WHERE check_notes_rev = {rev}"
        );
        add(name, when, mark_meetings(&written));
    }
    // The id of a line is given again: its name is not.
    add("line_name", "AFTER DELETE ON notes", "DELETE FROM sync_items WHERE kind = 'line' AND local_id = OLD.id; ".into());
    all
}

/// Whether the sync is on.
pub(super) fn is_on(c: &Connection) -> rusqlite::Result<bool> {
    c.query_row("SELECT EXISTS (SELECT 1 FROM sync_state)", [], |r| r.get(0))
}

/// How many statements a connection keeps ready while the sync is on: writing what another device
/// sends takes some thirty of them for each object, and rusqlite keeps 16 unless told.
const STATEMENTS: usize = 128;

/// Creates the triggers on the connection `c`.
pub(super) fn start(c: &Connection) -> rusqlite::Result<()> {
    c.set_prepared_statement_cache_capacity(STATEMENTS);
    let mut sql = format!("CREATE TEMP TABLE IF NOT EXISTS {FOLLOWED} (at TEXT NOT NULL);\n");
    sql.extend(
        triggers()
            .iter()
            .map(|(name, when, does)| format!("CREATE TEMP TRIGGER IF NOT EXISTS steno_sync_{name} {when} BEGIN {does}END;\n")),
    );
    c.execute_batch(&sql)
}

/// Drops them.
pub(super) fn stop(c: &Connection) -> rusqlite::Result<()> {
    let mut sql: String = triggers().iter().map(|(name, ..)| format!("DROP TRIGGER IF EXISTS temp.steno_sync_{name};\n")).collect();
    sql.push_str(&format!("DROP TABLE IF EXISTS temp.{FOLLOWED};\n"));
    c.execute_batch(&sql)
}

/// From now on, what is written to the meetings only follows from what another device did `at`: a meeting that it
/// changes without naming it (the lock of its project, or of a note it quotes) changed then ([`Since::With`]). `None`:
/// it no longer does. What it was until now.
///
/// [`Since::With`]: super::capture::Since::With
pub(super) fn follow_from(t: &Connection, at: Option<Stamp>) -> rusqlite::Result<Option<Stamp>> {
    let was: Option<String> = t.prepare_cached(&format!("SELECT at FROM temp.{FOLLOWED}"))?.query_row([], |r| r.get(0)).optional()?;
    t.prepare_cached(&format!("DELETE FROM temp.{FOLLOWED}"))?.execute([])?;
    if let Some(at) = at {
        t.prepare_cached(&format!("INSERT INTO temp.{FOLLOWED} (at) VALUES (?1)"))?.execute([at.to_string()])?;
    }
    Ok(was.as_deref().and_then(Stamp::parse))
}

/// The exchanged objects, and the tables they are in.
const OBJECTS: [(&str, &str); 4] = [("project", "projects"), ("folder", "memo_folders"), ("note", "memos"), ("meeting", "meetings")];

/// Marks everything there is: each object not read yet keeps, with `before`, the instant it was last
/// changed.
pub(super) fn mark_all(c: &Connection, before: bool) -> rusqlite::Result<()> {
    for (kind, table) in OBJECTS {
        c.execute(
            &format!("INSERT INTO sync_dirty (kind, id, before) SELECT '{kind}', id, ?1 FROM {table} WHERE true ON CONFLICT DO NOTHING"),
            [before],
        )?;
    }
    Ok(())
}

/// What another process wrote while the sync was being turned on: marks the rows no sync object
/// means, and cuts the objects whose row is gone.
pub(super) fn catch_up(c: &Connection) -> rusqlite::Result<()> {
    for (kind, table) in OBJECTS {
        c.execute(
            &format!(
                "INSERT INTO sync_dirty (kind, id) SELECT '{kind}', id FROM {table} \
                 WHERE CAST(id AS TEXT) NOT IN (SELECT local_id FROM sync_objects WHERE kind = '{kind}' AND here = 1) \
                 ON CONFLICT DO NOTHING"
            ),
            [],
        )?;
        c.execute(
            &format!(
                "UPDATE sync_objects SET here = 0, gone = 1 WHERE kind = '{kind}' AND here = 1 \
                 AND local_id NOT IN (SELECT CAST(id AS TEXT) FROM {table})"
            ),
            [],
        )?;
    }
    Ok(())
}
