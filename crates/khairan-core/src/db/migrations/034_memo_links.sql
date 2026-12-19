-- References in notes (issue #1092): a note cites a note, a meeting, an extract, a person, a
-- project, an action or a decision as a markdown link with a `steno:` address.
--
-- Ids of memos, extracts, actions and decisions are never given again. With a plain
-- `INTEGER PRIMARY KEY`, SQLite gives the next row the id of the newest one deleted, and a note
-- still citing it would point at a row the user never chose. `AUTOINCREMENT` needs the four tables
-- to be rebuilt, each with its columns, defaults, keys and indexes as before. Ids freed before this
-- version may be given once more: nothing could reference them yet.
--
-- Migrations run with foreign keys on, and `DROP TABLE` then deletes the rows of every table
-- referencing the dropped one (`ON DELETE CASCADE`). The rows of each such child (`memo_tags`,
-- `extract_segments`, `action_sources`, `decision_sources`) are saved first, removed, and put back
-- once the rebuilt parent has its old name (the child's key names the parent, which does not exist
-- in between). A new child of one of the four tables, added by a migration before this one, must be
-- kept the same way (test `every_child_of_a_rebuilt_table_is_kept_by_memo_links`).
--
-- `memos.search_body`: the body as search reads it, the addresses of its links left out (the core
-- writes it with the body). `memos_fts` now indexes it instead of `body`. It starts as the body:
-- no released body holds a link yet, and the core reindexes the bodies at the first start after
-- this migration.

-- memos ------------------------------------------------------------------------------------------
CREATE TEMP TABLE keep_memo_tags AS SELECT * FROM memo_tags;
DELETE FROM memo_tags;
DROP TRIGGER memos_ai;
DROP TRIGGER memos_ad;
DROP TRIGGER memos_au;
DROP TABLE memos_fts;
CREATE TABLE memos_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
  confidential INTEGER NOT NULL DEFAULT 0,
  source TEXT NOT NULL DEFAULT 'typed',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  search_body TEXT NOT NULL DEFAULT ''
);
INSERT INTO memos_new (id, title, body, project_id, confidential, source, created_at, updated_at, search_body)
  SELECT id, title, body, project_id, confidential, source, created_at, updated_at, body FROM memos;
DROP TABLE memos;
ALTER TABLE memos_new RENAME TO memos;
CREATE INDEX memos_updated ON memos(updated_at);
CREATE INDEX memos_project ON memos(project_id);
CREATE VIRTUAL TABLE memos_fts USING fts5(
  title, search_body, content='memos', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER memos_ai AFTER INSERT ON memos BEGIN
  INSERT INTO memos_fts(rowid, title, search_body) VALUES (new.id, new.title, new.search_body);
END;
CREATE TRIGGER memos_ad AFTER DELETE ON memos BEGIN
  INSERT INTO memos_fts(memos_fts, rowid, title, search_body) VALUES ('delete', old.id, old.title, old.search_body);
END;
CREATE TRIGGER memos_au AFTER UPDATE OF title, search_body ON memos BEGIN
  INSERT INTO memos_fts(memos_fts, rowid, title, search_body) VALUES ('delete', old.id, old.title, old.search_body);
  INSERT INTO memos_fts(rowid, title, search_body) VALUES (new.id, new.title, new.search_body);
END;
INSERT INTO memos_fts(memos_fts) VALUES ('rebuild');
INSERT INTO memo_tags SELECT * FROM keep_memo_tags;
DROP TABLE keep_memo_tags;

-- extracts ---------------------------------------------------------------------------------------
CREATE TEMP TABLE keep_extract_segments AS SELECT * FROM extract_segments;
DELETE FROM extract_segments;
DROP TRIGGER extracts_ai;
DROP TRIGGER extracts_ad;
DROP TRIGGER extracts_au;
CREATE TABLE extracts_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  t0 REAL,
  t1 REAL,
  title TEXT,
  share_id TEXT UNIQUE,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
INSERT INTO extracts_new (id, meeting_id, t0, t1, title, share_id, created_at, updated_at)
  SELECT id, meeting_id, t0, t1, title, share_id, created_at, updated_at FROM extracts;
DROP TABLE extracts;
ALTER TABLE extracts_new RENAME TO extracts;
CREATE INDEX idx_extracts_meeting ON extracts(meeting_id);
CREATE TRIGGER extracts_ai AFTER INSERT ON extracts BEGIN
  INSERT INTO extracts_fts(rowid, title) VALUES (new.id, coalesce(new.title, ''));
END;
CREATE TRIGGER extracts_ad AFTER DELETE ON extracts BEGIN
  INSERT INTO extracts_fts(extracts_fts, rowid, title) VALUES ('delete', old.id, coalesce(old.title, ''));
END;
CREATE TRIGGER extracts_au AFTER UPDATE OF title ON extracts BEGIN
  INSERT INTO extracts_fts(extracts_fts, rowid, title) VALUES ('delete', old.id, coalesce(old.title, ''));
  INSERT INTO extracts_fts(rowid, title) VALUES (new.id, coalesce(new.title, ''));
END;
INSERT INTO extracts_fts(extracts_fts) VALUES ('rebuild');
INSERT INTO extract_segments SELECT * FROM keep_extract_segments;
DROP TABLE keep_extract_segments;

-- actions --------------------------------------------------------------------------------------
CREATE TEMP TABLE keep_action_sources AS SELECT * FROM action_sources;
DELETE FROM action_sources;
CREATE TABLE actions_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  owner TEXT, text TEXT, due TEXT,
  status TEXT DEFAULT 'open', check_status TEXT, check_evidence TEXT, check_url TEXT, checked_at TEXT, merged_from TEXT,
  source TEXT NOT NULL DEFAULT 'summary', due_restated INTEGER NOT NULL DEFAULT 0
);
INSERT INTO actions_new (id, meeting_id, owner, text, due, status, check_status, check_evidence, check_url, checked_at,
                         merged_from, source, due_restated)
  SELECT id, meeting_id, owner, text, due, status, check_status, check_evidence, check_url, checked_at,
         merged_from, source, due_restated FROM actions;
DROP TABLE actions;
ALTER TABLE actions_new RENAME TO actions;
CREATE INDEX actions_status ON actions(status);
CREATE INDEX actions_meeting ON actions(meeting_id);
INSERT INTO action_sources SELECT * FROM keep_action_sources;
DROP TABLE keep_action_sources;

-- decisions ------------------------------------------------------------------------------------
CREATE TEMP TABLE keep_decision_sources AS SELECT * FROM decision_sources;
DELETE FROM decision_sources;
CREATE TABLE decisions_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  text TEXT, created_at TEXT, replaced_in TEXT REFERENCES meetings(id) ON DELETE SET NULL, replaced_by TEXT,
  replaced_at TEXT, merged_from TEXT
);
INSERT INTO decisions_new (id, meeting_id, text, created_at, replaced_in, replaced_by, replaced_at, merged_from)
  SELECT id, meeting_id, text, created_at, replaced_in, replaced_by, replaced_at, merged_from FROM decisions;
DROP TABLE decisions;
ALTER TABLE decisions_new RENAME TO decisions;
CREATE INDEX decisions_meeting ON decisions(meeting_id);
CREATE INDEX decisions_replaced_in ON decisions(replaced_in);
INSERT INTO decision_sources SELECT * FROM keep_decision_sources;
DROP TABLE keep_decision_sources;

-- memo_links -------------------------------------------------------------------------------------
-- The references a note's body holds, kept by the core with every body write (derived from the
-- body; never written by anything else). One row per distinct (kind, target, embed). `kind`:
-- `note`, `meeting`, `extract`, `person`, `project`, `action` or `decision`; `target`: the id the
-- address names (a person's key for `person`). `embed`: 1 for an embed (`![…](steno:…)`), 0 for a
-- link. `confidential`: the target was confidential when last seen (kept when the target is gone).
CREATE TABLE memo_links (
  memo_id INTEGER NOT NULL REFERENCES memos(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,
  target TEXT NOT NULL,
  embed INTEGER NOT NULL DEFAULT 0,
  confidential INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (memo_id, kind, target, embed)
) WITHOUT ROWID;
CREATE INDEX memo_links_target ON memo_links(kind, target);

-- segments by speaker ------------------------------------------------------------------------------
-- The people of the meetings (`db::people`, read by the reference autocomplete) look for an action
-- owner among a meeting's speaker labels: without it, every action scans its meeting's sentences.
CREATE INDEX IF NOT EXISTS segments_meeting_speaker ON segments(meeting_id, speaker);
