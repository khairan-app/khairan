-- Note bodies out of the `memos` row (issue #1111): listing, paging and linking notes no longer
-- read their bodies, which can each hold up to 1 MiB.
--
-- `memo_bodies`: one row per memo, written by the core with the memo (`body` as typed,
-- `search_body` as search reads it, link addresses left out), removed with it by the cascade.
--
-- `memos` loses `body` and `search_body` with `ALTER TABLE … DROP COLUMN`: the table is rewritten in
-- place, not dropped, so `memo_tags`, `memo_links` (foreign keys to `memos`) and the AUTOINCREMENT
-- sequence of 034 are kept as they are. It gains three columns derived from the title and the body,
-- written by the core only: `first_line` and `excerpt` (the first two lines with text, references
-- read as their labels, 200 characters at most) and `title_key` (the normalized title a note is
-- found by). They start empty: the core fills them at the first start after this migration.
--
-- `memos_project_updated` replaces `memos_project`: a project's list walks its notes in the list's
-- order (`updated_at`, newest first) and stops at the page, instead of sorting every note of the
-- project (a 10,000-note project: 4 ms a page without it, 0.15 ms with it).
--
-- `memos_created` is on `unixepoch(created_at)`, the expression the `createdFrom` filter compares
-- (dates carry local offsets, so their strings do not sort): counting the notes created since a
-- date reads a range of it instead of every note (10,000 notes: 0.4 ms without it, 0.005 to
-- 0.09 ms with it).
--
-- `memos_fts` now reads its text through the view `memo_search(id, title, search_body)`. Its
-- triggers sit on both tables: a body write updates the index with the title of `memos`, a title
-- change with the `search_body` of `memo_bodies`, and a memo is taken out of the index before the
-- cascade removes its body.

DROP TRIGGER memos_ai;
DROP TRIGGER memos_ad;
DROP TRIGGER memos_au;
DROP TABLE memos_fts;

CREATE TABLE memo_bodies (
  memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE,
  body TEXT NOT NULL DEFAULT '',
  search_body TEXT NOT NULL DEFAULT ''
);
INSERT INTO memo_bodies (memo_id, body, search_body) SELECT id, body, search_body FROM memos;

ALTER TABLE memos DROP COLUMN body;
ALTER TABLE memos DROP COLUMN search_body;
ALTER TABLE memos ADD COLUMN first_line TEXT NOT NULL DEFAULT '';
ALTER TABLE memos ADD COLUMN excerpt TEXT NOT NULL DEFAULT '';
ALTER TABLE memos ADD COLUMN title_key TEXT NOT NULL DEFAULT '';
CREATE INDEX memos_confidential_project ON memos(confidential, project_id);
CREATE INDEX memos_created ON memos(unixepoch(created_at));
DROP INDEX memos_project;
CREATE INDEX memos_project_updated ON memos(project_id, updated_at);

CREATE VIEW memo_search(id, title, search_body) AS
  SELECT m.id, m.title, b.search_body FROM memos m JOIN memo_bodies b ON b.memo_id = m.id;
CREATE VIRTUAL TABLE memos_fts USING fts5(
  title, search_body, content='memo_search', content_rowid='id', tokenize='unicode61 remove_diacritics 2');

CREATE TRIGGER memo_bodies_ai AFTER INSERT ON memo_bodies BEGIN
  INSERT INTO memos_fts(rowid, title, search_body)
    VALUES (new.memo_id, coalesce((SELECT title FROM memos WHERE id = new.memo_id), ''), new.search_body);
END;
CREATE TRIGGER memo_bodies_au AFTER UPDATE OF search_body ON memo_bodies WHEN old.search_body <> new.search_body BEGIN
  INSERT INTO memos_fts(memos_fts, rowid, title, search_body)
    VALUES ('delete', old.memo_id, coalesce((SELECT title FROM memos WHERE id = old.memo_id), ''), old.search_body);
  INSERT INTO memos_fts(rowid, title, search_body)
    VALUES (new.memo_id, coalesce((SELECT title FROM memos WHERE id = new.memo_id), ''), new.search_body);
END;
-- Only a memo that has a body is in the index.
CREATE TRIGGER memos_au AFTER UPDATE OF title ON memos
  WHEN old.title <> new.title AND EXISTS (SELECT 1 FROM memo_bodies WHERE memo_id = new.id) BEGIN
  INSERT INTO memos_fts(memos_fts, rowid, title, search_body)
    VALUES ('delete', old.id, old.title, (SELECT search_body FROM memo_bodies WHERE memo_id = old.id));
  INSERT INTO memos_fts(rowid, title, search_body)
    VALUES (new.id, new.title, (SELECT search_body FROM memo_bodies WHERE memo_id = new.id));
END;
CREATE TRIGGER memos_bd BEFORE DELETE ON memos BEGIN
  INSERT INTO memos_fts(memos_fts, rowid, title, search_body)
    SELECT 'delete', old.id, old.title, b.search_body FROM memo_bodies b WHERE b.memo_id = old.id;
END;
INSERT INTO memos_fts(memos_fts) VALUES ('rebuild');
