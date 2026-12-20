-- A revision per note (#1152): a counter the core raises with every write that changes the note's
-- title, body, project, confidentiality or tags. `update_memo` takes the revision a change was made
-- on (`baseRevision`) and refuses it when the note moved on meanwhile, instead of writing over a
-- change made elsewhere. Existing notes start at 1, as new ones do.
ALTER TABLE memos ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;
