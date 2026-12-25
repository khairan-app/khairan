-- The meetings' trash (#1258, D-022): a trashed meeting stays 30 days before the maintenance pass
-- removes it permanently.
--
-- Every read of a meeting, or of what hangs on one, goes through the `live_*` views below, which
-- leave the trashed ones out: nothing has to remember a filter. The tables themselves are read only
-- by what must reach the trash (retention, privacy, permanent deletion), listed with its reason in
-- `db/trash_tests.rs`, which fails on any other direct read.

ALTER TABLE meetings ADD COLUMN deleted_at TEXT;

-- Only the trashed ones: what the views look up, so their cost is that of the trash, not of the
-- meetings.
CREATE INDEX meetings_trashed ON meetings(id) WHERE deleted_at IS NOT NULL;

CREATE VIEW live_meetings AS SELECT rowid AS rowid, * FROM meetings WHERE deleted_at IS NULL;
CREATE VIEW live_segments AS SELECT rowid AS rowid, * FROM segments WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_speakers AS SELECT rowid AS rowid, * FROM speakers WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_notes AS SELECT rowid AS rowid, * FROM notes WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_reports AS SELECT rowid AS rowid, * FROM reports WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_report_versions AS SELECT rowid AS rowid, * FROM report_versions WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_report_refs AS SELECT rowid AS rowid, * FROM report_refs WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_meeting_context AS SELECT rowid AS rowid, * FROM meeting_context WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_context_files AS SELECT rowid AS rowid, * FROM context_files WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_meeting_participants AS SELECT rowid AS rowid, * FROM meeting_participants WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_meeting_shares AS SELECT rowid AS rowid, * FROM meeting_shares WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_meeting_merges AS SELECT rowid AS rowid, * FROM meeting_merges WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_meeting_audio AS SELECT rowid AS rowid, * FROM meeting_audio WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_extracts AS SELECT rowid AS rowid, * FROM extracts WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_chapters AS SELECT rowid AS rowid, * FROM chapters WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_extract_suggestions AS SELECT rowid AS rowid, * FROM extract_suggestions WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_meeting_tags AS SELECT * FROM meeting_tags WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_meeting_origins AS SELECT rowid AS rowid, * FROM meeting_origins WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_actions AS SELECT rowid AS rowid, * FROM actions WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_removed_actions AS SELECT rowid AS rowid, * FROM removed_actions WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
CREATE VIEW live_drafts AS SELECT rowid AS rowid, * FROM drafts WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
-- A question about past meetings has no meeting.
CREATE VIEW live_requests AS SELECT rowid AS rowid, * FROM requests WHERE meeting_id IS NULL OR meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
-- A decision replaced in a trashed meeting reads as not replaced until that one comes back.
CREATE VIEW live_decisions AS
  SELECT id AS rowid, id, meeting_id, text, created_at,
         CASE WHEN replaced_in IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL) THEN NULL ELSE replaced_in END AS replaced_in,
         CASE WHEN replaced_in IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL) THEN NULL ELSE replaced_by END AS replaced_by,
         CASE WHEN replaced_in IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL) THEN NULL ELSE replaced_at END AS replaced_at,
         merged_from, summary_text
  FROM decisions WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);

-- Nothing about a trashed meeting is sent: no job and no request of it can be queued.
CREATE TRIGGER jobs_not_for_trashed BEFORE INSERT ON jobs
WHEN EXISTS (SELECT 1 FROM meetings WHERE id = NEW.meeting_id AND deleted_at IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'réunion introuvable'); END;
CREATE TRIGGER requests_not_for_trashed BEFORE INSERT ON requests
WHEN EXISTS (SELECT 1 FROM meetings WHERE id = NEW.meeting_id AND deleted_at IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'réunion introuvable'); END;
