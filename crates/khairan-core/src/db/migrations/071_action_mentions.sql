-- What the summary of a project's meeting says of the actions its earlier meetings left open (#1664).
-- Written by the summary job with the summary, in the same transaction; read by the interface only. It
-- stays on the computer that wrote the summary: never in an export, a `.khairan` file, `khairan mcp`, a
-- prompt, nor on the user's other devices.
--
-- `done`: 1, someone says the action is finished, and Khairan suggests ticking it; 0, the meeting speaks
-- of it as not finished yet. `dismissed_at`: when the user left the action open (`NULL`: no answer); a
-- summary written again replaces the rows with no answer and leaves the others as they are.
CREATE TABLE action_mentions (
  id INTEGER PRIMARY KEY,
  -- The action, of an earlier meeting.
  action_id INTEGER NOT NULL REFERENCES actions(id) ON DELETE CASCADE,
  -- The meeting that speaks of it.
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  done INTEGER NOT NULL,
  dismissed_at TEXT,
  UNIQUE (action_id, meeting_id)
);
CREATE INDEX action_mentions_meeting ON action_mentions(meeting_id);

-- The sentences that say it: read as they are now, so that an aside or a deleted one is never quoted.
CREATE TABLE action_mention_segments (
  mention_id INTEGER NOT NULL REFERENCES action_mentions(id) ON DELETE CASCADE,
  segment_id INTEGER NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
  PRIMARY KEY (mention_id, segment_id)
) WITHOUT ROWID;
CREATE INDEX action_mention_segments_segment ON action_mention_segments(segment_id);

CREATE VIEW live_action_mentions AS SELECT rowid AS rowid, * FROM action_mentions WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);

-- When the user last said that an action is still to be done (`NULL`: never), which puts off « Toujours
-- d'actualité ? ». On this computer only.
ALTER TABLE actions ADD COLUMN kept_at TEXT;
ALTER TABLE removed_actions ADD COLUMN kept_at TEXT;
-- The views were written with `*`, which SQLite reads again at each use: they have the new column.
