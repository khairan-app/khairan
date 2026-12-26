-- The language the text of a meeting recorded by a phone is written in, chosen for that meeting (#1444). NULL: its
-- project's, else the one of the settings. It stays on this device (docs/contracts.md §10), and the summary does not
-- follow it (D-024).
ALTER TABLE meetings ADD COLUMN language TEXT;
