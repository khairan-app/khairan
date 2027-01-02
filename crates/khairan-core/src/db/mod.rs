//! Accès SQLite : ouverture, pragmas, migrations, et requêtes (one file per domain).

mod backlinks;
mod chapters;
pub(crate) mod corrections;
mod day_notes;
pub(crate) mod device_sync;
mod domain;
mod drain;
pub(crate) mod embeds;
mod extracts;
mod instant_tests;
mod item_sources;
mod jobs;
mod links;
mod maintenance;
mod meeting_audio;
mod meeting_notes;
mod meetings;
pub(crate) mod memo_files;
pub(crate) mod memo_folders;
mod memo_lines;
pub(crate) mod memo_sync;
pub(crate) mod memo_sync_attachments;
pub(crate) mod memo_versions;
mod mentions;
pub(crate) mod note_boxes;
mod plain_line;
pub(crate) use plain_line::plain_line;
pub(crate) mod memos;
mod merges;
pub(crate) mod note_templates;
mod outside;
mod people;
mod points;
mod privacy;
mod projects;
mod recordings;
mod report_translations;
mod reports;
mod requests;
mod rows;
mod runtime;
mod search;
mod segments;
mod shares;
mod sources;
mod tags;
mod takeout;
#[cfg(test)]
mod tests;
mod transcript_translations;
#[cfg(test)]
mod trash_tests;
pub(crate) mod wikilink_renames;
mod wikilinks;
mod wrist;

pub(crate) use backlinks::{AROUND_BYTES, BacklinkRow, BacklinkScope, WIKILINK};
pub(crate) use chapters::{NewChapter, NewSuggestion};
pub(crate) use drain::Drainer;
pub use extracts::{ExtractFilter, MAX_EXTRACT_SENTENCES, MAX_EXTRACT_TITLE};
pub(crate) use jobs::{AbandonedJob, RecoveredJobs, TEXT_TRIES};
pub(crate) use links::Candidate;
pub(crate) use meetings::AgentSession;
pub(crate) use mentions::NewMention;
pub(crate) use merges::MergedMeeting;
pub(crate) use people::{NameSeen, Role};
pub(crate) use privacy::{FromTrash, TrashedRun, Withdrawn};
pub(crate) use projects::{CarriedAction, ExportedReport, NewProject, ProjectReading, TitledMeeting};
pub(crate) use recordings::{ImportedRecording, Origin};
pub(crate) use reports::{CarriedDecision, ContinuedAction, NewSummary};
pub use rows::utc_in;
pub(crate) use rows::utc_rfc3339;
pub(crate) use runtime::process_gone;
pub use search::has_search_terms;
pub(crate) use segments::NewNote;
pub use segments::NewSegment;
pub(crate) use shares::{ImportedMeeting, ImportedProject, ProjectInto};

use crate::core::DeviceKind;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension};
use rusqlite_migration::{M, Migrations};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) const MIGRATIONS: &[&str] = &[
    include_str!("migrations/001_init.sql"),
    include_str!("migrations/002_call_app.sql"),
    include_str!("migrations/003_context.sql"),
    include_str!("migrations/004_job_not_before.sql"),
    include_str!("migrations/005_planning.sql"),
    include_str!("migrations/006_projects.sql"),
    include_str!("migrations/007_project_language.sql"),
    include_str!("migrations/008_project_settings.sql"),
    include_str!("migrations/009_project_agent.sql"),
    include_str!("migrations/010_action_checks.sql"),
    include_str!("migrations/011_project_status.sql"),
    include_str!("migrations/012_replaced_decisions.sql"),
    include_str!("migrations/013_request_project.sql"),
    include_str!("migrations/014_calendar_series.sql"),
    include_str!("migrations/015_project_source_rev.sql"),
    include_str!("migrations/016_repo_ids_never_reused.sql"),
    include_str!("migrations/017_shared_meetings.sql"),
    include_str!("migrations/018_shared_projects.sql"),
    include_str!("migrations/019_meeting_merges.sql"),
    include_str!("migrations/020_action_sources.sql"),
    include_str!("migrations/021_meeting_indexes.sql"),
    include_str!("migrations/022_meeting_notepad.sql"),
    include_str!("migrations/023_meeting_audio.sql"),
    include_str!("migrations/024_meeting_extracts.sql"),
    include_str!("migrations/025_segment_edits.sql"),
    include_str!("migrations/026_report_edits.sql"),
    include_str!("migrations/028_chapters.sql"),
    include_str!("migrations/029_meeting_tags.sql"),
    include_str!("migrations/030_person_merges.sql"),
    include_str!("migrations/031_meeting_origins.sql"),
    include_str!("migrations/032_memos.sql"),
    include_str!("migrations/033_summary_sources.sql"),
    include_str!("migrations/034_memo_links.sql"),
    include_str!("migrations/035_memo_bodies.sql"),
    include_str!("migrations/036_memo_updated_instant.sql"),
    include_str!("migrations/037_memo_revision.sql"),
    include_str!("migrations/038_memo_files.sql"),
    include_str!("migrations/039_note_runs.sql"),
    include_str!("migrations/040_memo_rewrites.sql"),
    include_str!("migrations/041_memo_origins.sql"),
    include_str!("migrations/042_correlation_notes_rev.sql"),
    include_str!("migrations/043_memo_assists.sql"),
    include_str!("migrations/044_memo_pins_and_sort.sql"),
    include_str!("migrations/045_memo_trash.sql"),
    include_str!("migrations/046_memo_folders.sql"),
    include_str!("migrations/047_memo_sync.sql"),
    include_str!("migrations/048_memo_wikilinks.sql"),
    include_str!("migrations/049_wikilink_renames.sql"),
    include_str!("migrations/050_memo_embeds.sql"),
    include_str!("migrations/051_memo_sync_attachments.sql"),
    include_str!("migrations/052_memo_versions.sql"),
    include_str!("migrations/053_corrections.sql"),
    include_str!("migrations/054_meeting_trash.sql"),
    include_str!("migrations/055_note_templates.sql"),
    include_str!("migrations/056_note_of_the_day.sql"),
    include_str!("migrations/057_report_translations.sql"),
    include_str!("migrations/058_note_points.sql"),
    include_str!("migrations/059_device_sync.sql"),
    include_str!("migrations/060_device_sync_space.sql"),
    include_str!("migrations/061_device_sync_meetings.sql"),
    include_str!("migrations/062_device_sync_asks.sql"),
    include_str!("migrations/063_device_sync_level.sql"),
    include_str!("migrations/064_segment_translations.sql"),
    include_str!("migrations/065_device_sync_folders.sql"),
    include_str!("migrations/066_removed_action_sentences.sql"),
    include_str!("migrations/067_meeting_language.sql"),
    include_str!("migrations/068_phone_questions.sql"),
    include_str!("migrations/069_device_ai.sql"),
    include_str!("migrations/070_meetings_elsewhere.sql"),
    include_str!("migrations/071_action_mentions.sql"),
];

fn migrations() -> Migrations<'static> {
    Migrations::new(MIGRATIONS.iter().map(|sql| M::up(sql)).collect())
}

/// What a notification speaks of ([`Db::while_there`]).
#[derive(Debug, Clone, Copy)]
pub(crate) enum About<'a> {
    Meeting(&'a str),
    Project(i64),
    Request(&'a str),
}

/// Connexion partagée. Les requêtes sont courtes : un verrou suffit.
#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
    path: Option<PathBuf>,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Db").field("path", &self.path).finish()
    }
}

/// The SQL functions the core's queries call, on every connection it opens (written, read-only,
/// in memory):
/// - `steno_link_score(query, key)`: [`crate::core::LinkQuery::score`] of the normalized `key` for
///   the typed `query` (`0` an exact match, `1` one typo, `NULL` no match or a `NULL` key; a `NULL`
///   query is an empty one). The parsed query is kept for the whole statement (SQLite's auxiliary
///   data on a constant argument), so a scan does not parse it again for each row.
/// - `steno_link_match(query, text)`: the same for a `text` not yet normalized (a meeting's title,
///   an action's text…), normalized here; a `NULL` text is an empty one. A query with no word
///   matches every row (`0`) without normalizing anything.
fn register_functions(conn: &Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_INNOCUOUS;
    conn.create_scalar_function("steno_link_score", 2, flags, |ctx| {
        let query = ctx.get_or_create_aux(0, |q| q.as_str_or_null().map(|q| crate::core::LinkQuery::new(q.unwrap_or_default())))?;
        let Some(key) = ctx.get_raw(1).as_str_or_null()? else { return Ok(None) };
        Ok(query.score(key).map(i64::from))
    })?;
    conn.create_scalar_function("steno_link_match", 2, flags, |ctx| {
        let query = ctx.get_or_create_aux(0, |q| q.as_str_or_null().map(|q| crate::core::LinkQuery::new(q.unwrap_or_default())))?;
        if query.is_empty() {
            return Ok(Some(0));
        }
        let text = ctx.get_raw(1).as_str_or_null()?.unwrap_or_default();
        Ok(query.score(&crate::text::normalize(text)).map(i64::from))
    })?;
    Ok(())
}

/// The tables a meeting hangs on, each read through its `live_` view (migration 054).
const MEETING_TABLES: &[&str] = &[
    "meetings",
    "segments",
    "speakers",
    "notes",
    "requests",
    "reports",
    "report_versions",
    "report_translations",
    "segment_translations",
    "report_refs",
    "meeting_context",
    "context_files",
    "meeting_participants",
    "meeting_shares",
    "meeting_merges",
    "meeting_audio",
    "extracts",
    "chapters",
    "extract_suggestions",
    "action_mentions",
    "meeting_tags",
    "meeting_origins",
    "actions",
    "decisions",
    "removed_actions",
    "drafts",
];

/// A database an older version wrote and the app has not migrated yet (`khairan mcp` opens it as
/// it is) has no `live_` views, and no trash: temporary views of the whole tables stand in.
fn stand_in_for_live_views(conn: &Connection) -> Result<()> {
    let exists = |name: &str| -> rusqlite::Result<bool> {
        conn.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name=?1)", [name], |r| r.get(0))
    };
    if exists("live_meetings")? {
        return Ok(());
    }
    for table in MEETING_TABLES {
        if exists(table)? {
            // A `WITHOUT ROWID` table has none to pass on.
            let rowid = if *table == "meeting_tags" { "" } else { "rowid AS rowid, " };
            conn.execute_batch(&format!("CREATE TEMP VIEW live_{table} AS SELECT {rowid}* FROM main.{table}"))?;
        }
    }
    Ok(())
}

fn configure(conn: &Connection) -> Result<()> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "busy_timeout", 5000)?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(())
}

/// Whether `e` says that the disk is full.
pub fn no_room(e: &anyhow::Error) -> bool {
    use std::io::{Error, ErrorKind};
    e.chain().any(|cause| {
        let sqlite = cause.downcast_ref::<rusqlite::Error>().and_then(rusqlite::Error::sqlite_error_code);
        let file = cause.downcast_ref::<Error>().map(Error::kind);
        sqlite == Some(rusqlite::ErrorCode::DiskFull) || matches!(file, Some(ErrorKind::StorageFull | ErrorKind::QuotaExceeded))
    })
}

/// The schema of the database at `path` and the latest one this version knows. Fails when a newer
/// version wrote it.
fn known_schema(conn: &Connection, path: &Path) -> Result<(i64, i64)> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let known = i64::try_from(MIGRATIONS.len())?;
    if current > known {
        anyhow::bail!(
            "la base de données {} a été écrite par une version plus récente de Khairan (schéma {current}, cette version connaît jusqu'au {known}) : vos données sont intactes ; réinstallez la version plus récente pour les retrouver",
            path.display(),
        );
    }
    Ok((current, known))
}

/// A database at `path` as the version of the app that knew `version` migrations left it.
#[cfg(test)]
pub(crate) fn write_older_database(path: &Path, version: usize) {
    let mut conn = Connection::open(path).unwrap();
    register_functions(&conn).unwrap();
    migrations().to_version(&mut conn, version).unwrap();
}

impl Db {
    /// Ouvre (ou crée) la base au chemin donné et applique les migrations.
    pub fn open(path: &Path) -> Result<Db> {
        Db::open_on(path, DeviceKind::Computer)
    }

    /// The same on a device of this kind: a phone copies nothing before a migration (they all run in one
    /// transaction), and removes the copies an earlier version made.
    pub fn open_on(path: &Path, device: DeviceKind) -> Result<Db> {
        if let Some(dir) = path.parent() {
            crate::paths::create_private_dir(dir).with_context(|| format!("impossible de créer {}", dir.display()))?;
        }
        let existed = path.exists();
        let mut conn = Connection::open(path).with_context(|| format!("impossible d'ouvrir la base {}", path.display()))?;
        configure(&conn)?;
        register_functions(&conn)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        let migs = migrations();
        if existed {
            let (current, known) = known_schema(&conn, path)?;
            if current > 0 && current < known && device.keeps_copies() {
                // Sauvegarde juste avant une migration.
                let backup = crate::paths::backups_dir().join(format!(
                    "avant-migration-v{}-{}.db",
                    current,
                    jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S")
                ));
                let _ = crate::paths::create_private_dir(&crate::paths::backups_dir());
                conn.execute("VACUUM INTO ?1", [backup.to_string_lossy().to_string()]).context("sauvegarde avant migration")?;
                device_sync::mark_copy(&backup).context("sauvegarde avant migration")?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&backup, std::fs::Permissions::from_mode(0o600));
                }
            }
        }
        migs.to_latest(&mut conn).context("migration de la base")?;
        people::track_people(&conn)?;
        device_sync::follow(&conn, path)?;
        let db = Db { conn: Arc::new(Mutex::new(conn)), path: Some(path.to_path_buf()) };
        db.reindex_memos_once().context("indexation des références des notes")?;
        db.index_wikilinks_once().context("indexation des liens [[…]] des notes")?;
        db.index_embeds_once().context("indexation des images des notes")?;
        db.label_files_once().context("indexation des fichiers des notes")?;
        let copies = crate::paths::backups_dir();
        if !device.keeps_copies()
            && let Err(e) = std::fs::remove_dir_all(&copies)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("copies of the database not removed: {e}");
        }
        Ok(db)
    }

    /// [`Db::open_read_only`] for what gives the content to someone else (MCP server): refused, as
    /// [`Db::open`] does, when a newer version wrote it. This one does not know what it keeps to
    /// itself there.
    pub fn open_read_only_known(path: &Path) -> Result<Db> {
        let db = Db::open_read_only(path)?;
        known_schema(&db.conn.lock().unwrap_or_else(|e| e.into_inner()), path)?;
        Ok(db)
    }

    /// Opens an existing database read-only, with no migration and no write, whatever version wrote
    /// it (the language of a message, whether the app runs).
    pub fn open_read_only(path: &Path) -> Result<Db> {
        use rusqlite::OpenFlags;
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
            .with_context(|| format!("impossible d'ouvrir la base {} en lecture", path.display()))?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        stand_in_for_live_views(&conn)?;
        conn.pragma_update(None, "query_only", "ON")?;
        register_functions(&conn)?;
        Ok(Db { conn: Arc::new(Mutex::new(conn)), path: Some(path.to_path_buf()) })
    }

    /// Ouvre la base par défaut (`paths::db_path()`).
    pub fn open_default() -> Result<Db> {
        Db::open(&crate::paths::db_path())
    }

    /// Base en mémoire (tests).
    pub fn open_in_memory() -> Result<Db> {
        let mut conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        register_functions(&conn)?;
        migrations().to_latest(&mut conn)?;
        people::track_people(&conn)?;
        Ok(Db { conn: Arc::new(Mutex::new(conn)), path: None })
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Exécute une fonction avec la connexion.
    pub(crate) fn with<R>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<R>) -> Result<R> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        Ok(f(&conn)?)
    }

    /// Calls `f`, told whether `about` is confidential, unless it is gone (deleted, or in the trash). Nothing is written meanwhile:
    /// `f` does not come back to the database.
    pub(crate) fn while_there(&self, about: About<'_>, f: impl FnOnce(bool)) -> Result<()> {
        self.with(|c| {
            let confidential: Option<bool> = match about {
                About::Meeting(id) => c.query_row("SELECT confidential FROM live_meetings WHERE id=?1", [id], |r| r.get(0)),
                About::Project(id) => c.query_row("SELECT confidential FROM projects WHERE id=?1", [id], |r| r.get(0)),
                // No question about what is confidential goes to an agent.
                About::Request(id) => c.query_row("SELECT 0 FROM live_requests WHERE id=?1", [id], |r| r.get(0)),
            }
            .optional()?;
            if let Some(confidential) = confidential {
                f(confidential);
            }
            Ok(())
        })
    }

    /// Exécute une fonction dans une transaction.
    ///
    /// `BEGIN IMMEDIATE`: the app and the CLI share the database, and a deferred transaction
    /// that reads then writes fails with `SQLITE_BUSY_SNAPSHOT` without honouring
    /// `busy_timeout` when the other process wrote in between.
    pub(crate) fn tx<R>(&self, f: impl FnOnce(&rusqlite::Transaction<'_>) -> rusqlite::Result<R>) -> Result<R> {
        self.try_tx(|t| Ok(f(t)?))
    }

    /// [`Db::tx`] for a change that may be refused: any error rolls everything back.
    pub(crate) fn try_tx<R>(&self, f: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<R>) -> Result<R> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let r = f(&tx)?;
        tx.commit()?;
        Ok(r)
    }

    /// A consistent copy of the database (`VACUUM INTO`), made on a connection of its own: it
    /// takes as long as the database is big, and the shared one must keep saving the transcript
    /// and the heartbeat meanwhile (WAL: this reader does not block them).
    pub(crate) fn backup_to(&self, dest: &Path) -> Result<()> {
        if dest.exists() {
            std::fs::remove_file(dest)?;
        }
        let copy = |c: &Connection| c.execute("VACUUM INTO ?1", [dest.to_string_lossy().to_string()]);
        match &self.path {
            Some(path) => {
                let own = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                own.pragma_update(None, "busy_timeout", 5000)?;
                copy(&own)?;
            }
            // In memory (tests): only the shared connection holds the data.
            None => {
                self.with(copy)?;
            }
        }
        device_sync::mark_copy(dest)
    }
}
