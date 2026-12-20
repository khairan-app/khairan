-- Meetings imported from another tool's file (issues #1049 and #1050): a transcript (WebVTT,
-- SubRip, text, Markdown) or an export of another meeting assistant. `kind`: `file` for a
-- transcript file, `granola` for a Granola export. `name`: the file's name, as shown. `external_id`:
-- the id the file gives the meeting in the tool it comes from (a front matter `id`, `granola_id`…),
-- NULL when it gives none; a later import of the same id is recognised instead of creating the
-- meeting again. `imported_at`: when it was imported. Deleting the meeting deletes its row.
CREATE TABLE meeting_origins (
  meeting_id TEXT PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  external_id TEXT,
  imported_at TEXT NOT NULL
);
CREATE UNIQUE INDEX meeting_origins_external ON meeting_origins(kind, external_id) WHERE external_id IS NOT NULL;
