#![cfg(test)]
//! The meetings' trash fails closed (#1258, D-022): nothing has to remember a filter. A meeting and
//! what hangs on it are read through the `live_*` views, which leave the trashed ones out; these
//! tests fail when a new query reads a table directly, or a new table has no view.

use super::{Db, MEETING_TABLES};
use std::path::{Path, PathBuf};

/// The direct reads there may be, one line each: the file, the function, and why the meetings in
/// the trash must be seen there. Add to it only for what has to reach the trash; anything that
/// shows, searches, exports or sends reads the view.
const EXCEPTIONS: &[(&str, &str, &str)] = &[
    ("db/device_sync/apply.rs", "naming", "the user's devices exchange the trash: its meetings name their project too"),
    ("db/device_sync/deletions.rs", "forget_meeting", "permanent deletion, from the trash too"),
    ("db/device_sync/deletions.rs", "inside", "{table} is memo_folders or memos"),
    ("db/device_sync/derived.rs", "check_of", "a project forgets what it derived, in the trash too"),
    ("db/device_sync/derived.rs", "keep_what_came_since", "the same"),
    ("db/device_sync/derived.rs", "leave", "the same"),
    ("db/device_sync/ids.rs", "exists", "a meeting of the trash keeps its name on the user's devices"),
    ("db/device_sync/ids.rs", "kept_name", "the same"),
    ("db/device_sync/ids.rs", "linked_part_uid", "the same, for its actions, decisions and extracts"),
    ("db/device_sync/ids.rs", "local_of", "the same"),
    ("db/device_sync/ids.rs", "name_after_what_they_are", "the same: every meeting gets a name"),
    ("db/device_sync/ids.rs", "part_it_had", "the same, for its actions, decisions and extracts"),
    ("db/device_sync/ids.rs", "part_local", "the same, for its actions, decisions and extracts"),
    ("db/device_sync/links.rs", "local_address", "a link to an action of the trash keeps its address, as in a note typed here"),
    ("db/device_sync/meetings.rs", "is_busy_sql", "the user's devices exchange the trash: a meeting in it is one like another there"),
    ("db/device_sync/meetings.rs", "is_planned", "the same"),
    ("db/device_sync/meetings.rs", "read", "the same"),
    ("db/device_sync/meetings.rs", "read_names", "the same"),
    ("db/device_sync/meetings.rs", "read_origins", "the same"),
    ("db/device_sync/meetings.rs", "read_people", "the same"),
    ("db/device_sync/meetings.rs", "was", "the same"),
    ("db/device_sync/meetings.rs", "write_context", "the same"),
    ("db/device_sync/meetings.rs", "write_origins", "the same; a recording of the trash is not another meeting's"),
    ("db/device_sync/notepad.rs", "holds_a_line_back", "the same"),
    ("db/device_sync/notepad.rs", "lines_of", "the same"),
    ("db/device_sync/notepad.rs", "relink", "the same"),
    ("db/device_sync/notepad.rs", "row_of", "the same"),
    ("db/device_sync/notes.rs", "write_tags", "{table} is memo_tags, or meeting_tags as the user's devices exchange the trash"),
    ("db/device_sync/outcomes.rs", "action_here", "the same"),
    ("db/device_sync/outcomes.rs", "named", "the same"),
    ("db/device_sync/outcomes.rs", "read", "the same"),
    ("db/device_sync/outcomes.rs", "read_actions", "the same"),
    ("db/device_sync/outcomes.rs", "read_decisions", "the same"),
    ("db/device_sync/outcomes.rs", "read_extracts", "the same"),
    ("db/device_sync/outcomes.rs", "read_refs", "the same"),
    ("db/device_sync/outcomes.rs", "read_summary", "the same"),
    ("db/device_sync/outcomes.rs", "said_between", "the same"),
    ("db/device_sync/outcomes.rs", "write_decision", "the same"),
    ("db/device_sync/outcomes.rs", "write_extract", "the same"),
    ("db/device_sync/outcomes.rs", "write_extracts", "the same"),
    ("db/device_sync/projects.rs", "read_docs", "the same, for the documents of a meeting"),
    ("db/device_sync/projects.rs", "write_doc", "the same"),
    ("db/device_sync/questions.rs", "sync_question_is_open", "a question of a meeting in the trash is not open: `IS_OPEN` reads its view"),
    ("db/device_sync/questions.rs", "sync_questions", "the same, and the computer that has it is told"),
    ("db/device_sync/reading.rs", "sync_read_so_far", "{table} is sync_peers or sync_space_read"),
    ("db/device_sync/sentences.rs", "about_to_purge", "the retentions apply in the trash"),
    ("db/device_sync/sentences.rs", "read", "the user's devices exchange the trash"),
    ("db/device_sync/sentences.rs", "rows", "the same"),
    ("db/device_sync/snapshot.rs", "is_live", "whether it is in the trash is what it says"),
    ("db/device_sync/snapshot.rs", "is_locked", "confidentiality: the trash never makes a meeting public"),
    ("db/device_sync/tracking.rs", "catch_up", "the user's devices exchange the trash"),
    ("db/device_sync/tracking.rs", "mark_all", "the same"),
    ("db/device_sync/tracking.rs", "mark_meetings", "the same: what a write touches is marked, in the trash too"),
    ("db/device_sync/tracking.rs", "triggers", "the same: what a write touches is marked, in the trash too"),
    ("db/item_sources.rs", "item_sources", "{name} is action_sources or decision_sources, joined to live_segments"),
    ("db/links.rs", "flag_meeting_citers", "a note citing a confidential meeting of the trash stays confidential"),
    ("db/links.rs", "mark_extracts_of", "a meeting of the trash made confidential loses its extracts as any other"),
    ("db/links.rs", "secret_target", "confidentiality: the trash never makes a citation public"),
    ("db/links.rs", "spread", "confidentiality spreads from the meetings of the trash too"),
    ("db/links.rs", "target_confidential", "confidentiality: a citation of a meeting of the trash keeps its flag"),
    ("db/maintenance.rs", "delete_all", "« Tout supprimer » empties the trash"),
    ("db/maintenance.rs", "purge_transcripts_before", "the transcript retention applies in the trash"),
    ("db/meeting_audio.rs", "any_meeting_audio", "the recording of a meeting of the trash is still encoded, then released"),
    ("db/meeting_audio.rs", "forget_meeting_audio_before", "the audio retention applies in the trash"),
    ("db/meeting_audio.rs", "meeting_audio_files", "a kept file of the trash is not an orphan to delete"),
    ("db/meeting_audio.rs", "meeting_audio_to_encode", "the recording of a meeting of the trash is still encoded"),
    ("db/meeting_audio.rs", "set_meeting_audio_file", "records that encoding"),
    ("db/mentions.rs", "forget_mentions", "a meeting of the trash made confidential forgets what was said of its actions"),
    ("db/meetings.rs", "agent_sessions", "« Tout supprimer » forgets the sessions of the trash too"),
    ("db/meetings.rs", "any_meeting", "permanent deletion and audio encoding"),
    ("db/meetings.rs", "confidential_meeting_ids", "ids to hide: more of them never shows anything"),
    ("db/meetings.rs", "insert_meeting", "the meeting it just inserted"),
    ("db/meetings.rs", "list_trashed_meetings", "the trash itself"),
    ("db/meetings.rs", "new_meeting_id", "the id of a meeting of the trash is taken"),
    ("db/memos.rs", "select_memos", "{from} is a table of notes, not of meetings"),
    ("db/memos.rs", "summaries_query", "{from} is a table of notes, not of meetings"),
    ("db/people.rs", "BUMP", "triggers that only mark the cache of people stale"),
    ("db/privacy.rs", "active_requests", "requests to cancel"),
    ("db/privacy.rs", "blank_planned", "a meeting just found outside the trash"),
    ("db/privacy.rs", "contributed", "whether a project must forget, the meeting going to the trash or away"),
    ("db/privacy.rs", "delete_meeting", "permanent deletion, from the trash too"),
    ("db/privacy.rs", "delete_trashed_meetings", "the trash itself"),
    ("db/privacy.rs", "forget_members_runs", "a project forgets what it derived, in the trash too"),
    ("db/privacy.rs", "member_ids", "a project made confidential or merged takes its meetings of the trash"),
    ("db/privacy.rs", "membership", "the same; commands and runs use live_membership"),
    ("db/privacy.rs", "memos_withdrawn", "agent sessions that read a withdrawn note are forgotten, in the trash too"),
    ("db/privacy.rs", "remove_project", "refuses a live meeting"),
    ("db/projects.rs", "purge_project_transcripts_before", "the project's retention applies in the trash"),
    ("db/recordings.rs", "origin_meeting", "the same file imported again brings the meeting back, never a copy"),
    ("db/segments.rs", "insert", "sentence numbers stay unique"),
    ("db/segments.rs", "segments_from", "{table} is live_segments, or segments for any_segments (audio cuts)"),
    ("db/shares.rs", "share_row", "the same file imported again brings the meeting back, never a copy"),
    ("db/tags.rs", "add_tags_to", "counts on an owner its caller checked"),
    ("db/wrist.rs", "sound_of_a_watch_is_here", "a mark is written once, in the trash too"),
];

/// Code whose queries are checked: everything that links the core.
const SOURCES: [&str; 3] = ["crates/khairan-core/src", "crates/khairan-cli/src", "app/src-tauri/src"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        // By its own name: the folder of the clone may be called so too.
        if entry.file_name().to_string_lossy().contains("test") {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The name of the function or constant `line` starts, if it does.
fn item(line: &str) -> Option<&str> {
    let mut words = line.split_whitespace().skip_while(|w| w.starts_with("pub") || *w == "async");
    let keyword = words.next()?;
    if keyword != "fn" && keyword != "const" {
        return None;
    }
    words.next()?.split(|c: char| !c.is_alphanumeric() && c != '_').next()
}

/// Whether a query reads a meeting table itself: `FROM segments`, `JOIN meetings`, or a table
/// chosen at run time without the view's prefix (`FROM {table}`). Deleting from it is not reading.
fn reads_directly(line: &str) -> bool {
    let words: Vec<&str> = line.split(|c: char| c.is_whitespace() || "(),\"\\".contains(c)).filter(|w| !w.is_empty()).collect();
    words.windows(2).enumerate().any(|(i, w)| {
        let table = w[1].trim_end_matches(';');
        (w[0] == "JOIN" || (w[0] == "FROM" && (i == 0 || words[i - 1] != "DELETE")))
            && (MEETING_TABLES.contains(&table) || table.starts_with('{'))
    })
}

#[test]
fn a_meeting_table_is_read_directly_only_where_listed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = std::collections::BTreeSet::new();
    for source in SOURCES {
        let mut files = vec![];
        rust_files(&root.join(source), &mut files);
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            // What only the tests use.
            if text.lines().any(|line| line == "#![cfg(test)]") {
                continue;
            }
            let code = text.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
            let file = path.strip_prefix(root.join(source)).unwrap().to_string_lossy().replace('\\', "/");
            let mut current = "";
            for line in code.lines() {
                current = item(line).unwrap_or(current);
                if !line.trim_start().starts_with("//") && reads_directly(line) {
                    found.insert((file.clone(), current.to_string()));
                }
            }
        }
    }
    let listed: std::collections::BTreeSet<_> = EXCEPTIONS.iter().map(|(f, n, _)| ((*f).to_string(), (*n).to_string())).collect();
    let unlisted: Vec<_> = found.difference(&listed).collect();
    assert!(unlisted.is_empty(), "read the `live_` view, or list why the trash must be seen: {unlisted:#?}");
    let stale: Vec<_> = listed.difference(&found).collect();
    assert!(stale.is_empty(), "no direct read there any more: {stale:#?}");
}

#[test]
fn every_table_of_a_meeting_has_its_view() {
    // `jobs`: cancelled on the way to the trash, and none can be queued there (migration 054).
    let without = ["jobs"];
    let db = Db::open_in_memory().unwrap();
    let tables: Vec<String> = db
        .with(|c| {
            c.prepare(
                "SELECT t.name FROM sqlite_schema t JOIN pragma_table_info(t.name) c \
                 WHERE t.type='table' AND c.name='meeting_id' ORDER BY t.name",
            )?
            .query_map([], |r| r.get(0))?
            .collect()
        })
        .unwrap();
    for table in tables.iter().filter(|t| !without.contains(&t.as_str())) {
        assert!(MEETING_TABLES.contains(&table.as_str()), "{table} hangs on a meeting: give it a `live_` view");
    }
    for table in MEETING_TABLES {
        let columns = |name: &str| -> Vec<String> {
            db.with(|c| {
                c.prepare("SELECT name FROM pragma_table_info(?1) WHERE name <> 'rowid' ORDER BY name")?
                    .query_map([name], |r| r.get(0))?
                    .collect()
            })
            .unwrap()
        };
        assert_eq!(columns(&format!("live_{table}")), columns(table), "live_{table} shows every column of {table}");
    }
}
