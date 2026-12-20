-- Origin of notes imported from external files, folders or archives (#1096):
-- remembers the relative path and content SHA-256 so a second import of the
-- same files creates no duplicates, while a file changed since is imported as
-- a new note without overwriting the existing one.
CREATE TABLE memo_origins (
  memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE,
  source_path TEXT NOT NULL,
  content_sha256 TEXT NOT NULL,
  imported_at TEXT NOT NULL
);

CREATE INDEX memo_origins_lookup ON memo_origins(source_path, content_sha256);
