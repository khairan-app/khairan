-- Translations of a meeting's summary (#1028, D-024): one per language, beside the summary, which
-- they never change. `source_hash`: the SHA-256 of the summary as it was translated, so that one
-- of an earlier text is told apart. Gone with its meeting; hidden while it is in the trash.
CREATE TABLE report_translations (
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  language TEXT NOT NULL,
  markdown TEXT NOT NULL,
  source_hash TEXT NOT NULL,
  agent TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (meeting_id, language)
);
CREATE VIEW live_report_translations AS SELECT rowid AS rowid, * FROM report_translations WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
