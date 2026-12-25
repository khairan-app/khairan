-- Corrections made by hand to a decision or an action (issue #1290).
--
-- `summary_text`: the wording the summary gave, kept once the user changed the text (NULL: not
-- corrected). `summary_owner` with `owner_edited`: the same for an action's owner (the summary may
-- have given none). `due_edited_at`: when the user set the due date by hand (NULL: never).
-- A summary written again matches a corrected row by its own wording too, keeps what was corrected
-- and keeps the row when it leaves it out (`db::reports`).
ALTER TABLE decisions ADD COLUMN summary_text TEXT;
ALTER TABLE actions ADD COLUMN summary_text TEXT;
ALTER TABLE actions ADD COLUMN summary_owner TEXT;
ALTER TABLE actions ADD COLUMN owner_edited INTEGER NOT NULL DEFAULT 0;
ALTER TABLE actions ADD COLUMN due_edited_at TEXT;

-- Actions the user removed: a summary written again does not bring them back, and « Annuler »
-- restores the row under its id (`id` is the action's, never given again). Apart from `actions` so
-- that no list, count, search, export or prompt can show one; read only by `db::reports` and
-- `db::corrections`. Gone with its meeting. `segments`: the ids of its transcript sentences (JSON).
CREATE TABLE removed_actions (
  id INTEGER PRIMARY KEY,
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  owner TEXT,
  text TEXT,
  due TEXT,
  status TEXT,
  merged_from TEXT,
  source TEXT NOT NULL,
  due_restated INTEGER NOT NULL,
  summary_text TEXT,
  summary_owner TEXT,
  owner_edited INTEGER NOT NULL,
  due_edited_at TEXT,
  segments TEXT NOT NULL,
  removed_at TEXT NOT NULL
);
CREATE INDEX removed_actions_meeting ON removed_actions(meeting_id);
