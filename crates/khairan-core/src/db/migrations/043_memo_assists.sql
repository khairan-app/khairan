-- Waiting agent assistance proposal for a public note outside meetings (#1101, D-017).
-- At most one proposal per note: a new request replaces an earlier one, and deleting the
-- note cascades. Never exposed by `steno mcp`.
CREATE TABLE memo_assists (
  memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE,
  action TEXT NOT NULL,
  selection TEXT,
  original TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  base_revision INTEGER NOT NULL,
  agent TEXT NOT NULL,
  created_at TEXT NOT NULL
);
