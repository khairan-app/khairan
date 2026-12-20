-- Notes outside meetings, called memos in the code (issue #1081): a typed note with a title, a
-- body, an optional project, a confidential flag and tags.
-- `source`: `typed` (written by the user); later sources (dictation…) get their own value.
-- `project_id`: the project the memo is filed in; NULL when it has none (or when the project was
-- deleted). `confidential`: never reaches the agent, the MCP server or a file Sténo writes alone.
-- `created_at`, `updated_at`: RFC 3339, UTC.
CREATE TABLE memos (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
  confidential INTEGER NOT NULL DEFAULT 0,
  source TEXT NOT NULL DEFAULT 'typed',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX memos_updated ON memos(updated_at);
CREATE INDEX memos_project ON memos(project_id);

CREATE VIRTUAL TABLE memos_fts USING fts5(
  title, body, content='memos', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER memos_ai AFTER INSERT ON memos BEGIN
  INSERT INTO memos_fts(rowid, title, body) VALUES (new.id, new.title, new.body);
END;
CREATE TRIGGER memos_ad AFTER DELETE ON memos BEGIN
  INSERT INTO memos_fts(memos_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
END;
CREATE TRIGGER memos_au AFTER UPDATE OF title, body ON memos BEGIN
  INSERT INTO memos_fts(memos_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
  INSERT INTO memos_fts(rowid, title, body) VALUES (new.id, new.title, new.body);
END;

-- Tags, spelled as the user typed them (`tag`) and compared without case (`tag_key`), as for meetings.
CREATE TABLE memo_tags (
  memo_id INTEGER NOT NULL REFERENCES memos(id) ON DELETE CASCADE,
  tag TEXT NOT NULL,
  tag_key TEXT NOT NULL,
  PRIMARY KEY (memo_id, tag_key)
) WITHOUT ROWID;
CREATE INDEX memo_tags_key ON memo_tags(tag_key);
