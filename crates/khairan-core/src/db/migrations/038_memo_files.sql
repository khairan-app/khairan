-- Files attached to notes outside meetings (#1095). The decision on the issue: the files live in
-- the data folder's `files/`, named by the SHA-256 of their content (the same content is stored
-- once), and the database keeps one row per attachment. Only the core writes both.
--
-- `memo_files`: `memo_id` (deleted with its note: the core removes the files no row names any
-- more), `name` (the file's name as the user gave it, checked by `inbound::file_name`), `mime`
-- (the media type Sténo found: an image type only when the content is one), `size` (bytes),
-- `sha256` (lowercase hexadecimal: the file's name in `files/`), `text` (the text extracted as for
-- a meeting's documents, '' when there is none), `truncated`, `added_at` (RFC 3339).
-- AUTOINCREMENT: an id is never given again, so a `steno:file/<id>` left in a note never names
-- another file.
CREATE TABLE memo_files (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  memo_id INTEGER NOT NULL REFERENCES memos(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  mime TEXT NOT NULL,
  size INTEGER NOT NULL,
  sha256 TEXT NOT NULL,
  text TEXT NOT NULL DEFAULT '',
  truncated INTEGER NOT NULL DEFAULT 0,
  added_at TEXT NOT NULL
);
CREATE INDEX memo_files_memo ON memo_files(memo_id, id);
CREATE INDEX memo_files_sha ON memo_files(sha256);

-- The attachments' names and text, in an index of their own: never mixed with the notes' index
-- (`memos_fts`), so `list_memo_summaries { query }` and `steno mcp`'s `list_notes { query }` never
-- test it. Read by the user's own search only (`Db::search`). Kept by triggers; a note's deletion
-- reaches them through the cascade.
CREATE VIRTUAL TABLE memo_files_fts USING fts5(
  name, text, content='memo_files', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER memo_files_ai AFTER INSERT ON memo_files BEGIN
  INSERT INTO memo_files_fts(rowid, name, text) VALUES (new.id, new.name, new.text);
END;
CREATE TRIGGER memo_files_ad AFTER DELETE ON memo_files BEGIN
  INSERT INTO memo_files_fts(memo_files_fts, rowid, name, text) VALUES ('delete', old.id, old.name, old.text);
END;
