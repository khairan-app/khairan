-- Points to raise at a planned meeting (#1098): what became of a check box prepared in its notes.
-- Columns of the line itself, so that they follow it (trash, deletion, "delete everything") and
-- travel nowhere: exports, shared files and `khairan mcp` never read them.
ALTER TABLE notes ADD COLUMN point_state TEXT;   -- covered | not_covered | unverified
ALTER TABLE notes ADD COLUMN point_by TEXT;      -- summary | user
ALTER TABLE notes ADD COLUMN point_at_s REAL;    -- the passage, on the transcript's timeline
ALTER TABLE notes ADD COLUMN carried_to TEXT;    -- id of the planned meeting it was carried over to
CREATE INDEX idx_notes_carried_to ON notes(carried_to) WHERE carried_to IS NOT NULL;
