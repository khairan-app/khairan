-- Earlier texts of a note (#1168): what a save replaced, trimmed by number and by age.
CREATE TABLE memo_versions (
  id INTEGER PRIMARY KEY,
  memo_id INTEGER NOT NULL REFERENCES memos(id) ON DELETE CASCADE,
  -- When the text was replaced (RFC 3339): what the spacing and the age limit count from.
  saved_at TEXT NOT NULL,
  -- When the text was last written: the note's `updated_at` then.
  written_at TEXT NOT NULL,
  -- What replaced it: `edit`, `ai`, `restore`, `conflict` or `sync`.
  reason TEXT NOT NULL,
  chars INTEGER NOT NULL,
  -- The text, UTF-8, compressed (zlib). Last: the columns above are read without it.
  body BLOB NOT NULL
);
CREATE INDEX memo_versions_memo ON memo_versions(memo_id, id);
CREATE INDEX memo_versions_saved ON memo_versions(unixepoch(saved_at));
