//! Data retention and full deletion.

use super::Db;
use anyhow::{Result, bail};

impl Db {
    // ---------------------------------------------------------------- maintenance

    /// Supprime les transcriptions des réunions plus anciennes que la date donnée.
    pub(crate) fn purge_transcripts_before(&self, before: &str) -> Result<usize> {
        let old = "unixepoch(started_at) < unixepoch(?1)";
        self.try_tx(|t| {
            super::device_sync::about_to_purge(t, old, [before])?;
            Ok(t.execute(&format!("DELETE FROM segments WHERE meeting_id IN (SELECT id FROM meetings WHERE {old})"), [before])?)
        })
    }

    /// Deletes every meeting and project, refused while a meeting is being listened to (listening
    /// never stops on its own). Returns the ids of the deleted meetings.
    pub(crate) fn delete_all(&self) -> Result<Vec<String>> {
        self.try_tx(|t| {
            let live: bool = t.query_row("SELECT EXISTS (SELECT 1 FROM meetings WHERE status='live')", [], |r| r.get(0))?;
            if live {
                bail!("arrêtez l'écoute avant de tout supprimer");
            }
            let ids = {
                let mut st = t.prepare("SELECT id FROM meetings")?;
                let rows = st.query_map([], |r| r.get(0))?;
                rows.collect::<rusqlite::Result<Vec<String>>>()?
            };
            super::device_sync::forget(t)?;
            for table in [
                "extract_segments",
                "extracts",
                "segments",
                "speakers",
                "notes",
                "requests",
                "report_refs",
                "report_versions",
                "report_translations",
                "reports",
                "decisions",
                "actions",
                "removed_actions",
                "drafts",
                "jobs",
                "meeting_shares",
                "meeting_origins",
                "meeting_merges",
                "meeting_audio",
                "meeting_tags",
                "memo_links",
                "memo_wikilinks",
                "memo_wikilink_renames",
                "memo_embeds",
                "memo_tags",
                "memo_files",
                "memo_origins",
                "memo_rewrites",
                "memo_assists",
                "memo_versions",
                "memo_sync_attachments",
                "memo_sync_files",
                "memo_sync_gone",
                "memo_sync_links",
                "memos",
                "memo_folders",
                "person_merges",
                "project_shares",
                "repos",
                "connectors",
                "meetings",
                "project_files",
                "note_templates",
                "projects",
            ] {
                t.execute(&format!("DELETE FROM {table}"), [])?;
            }
            t.execute("INSERT INTO segments_fts(segments_fts) VALUES ('rebuild')", [])?;
            t.execute("INSERT INTO reports_fts(reports_fts) VALUES ('rebuild')", [])?;
            t.execute("INSERT INTO notes_fts(notes_fts) VALUES ('rebuild')", [])?;
            t.execute("INSERT INTO extracts_fts(extracts_fts) VALUES ('rebuild')", [])?;
            t.execute("INSERT INTO memos_fts(memos_fts) VALUES ('rebuild')", [])?;
            t.execute("INSERT INTO memo_files_fts(memo_files_fts) VALUES ('rebuild')", [])?;
            Ok(ids)
        })
    }

    /// Rewrites the database without its free pages, then empties the write-ahead log: the text
    /// of deleted rows is left neither in `khairan.db` nor in `khairan.db-wal`.
    pub(crate) fn vacuum(&self) -> Result<()> {
        let busy: i64 = self.with(|c| {
            c.execute_batch("VACUUM")?;
            c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
        })?;
        if busy != 0 {
            bail!("la base est ouverte par un autre programme : fermez-le puis relancez « Tout supprimer »");
        }
        Ok(())
    }
}
