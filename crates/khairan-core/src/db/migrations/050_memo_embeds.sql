-- The files each note's body embeds by their path (`![[image.png]]`, `![](attachments/image.png)`,
-- #1277), derived from it like `memo_wikilinks`, and what a linked folder gave for them. The body
-- stays as typed: a row says which attachment of the note an embed means. Filled once for the notes
-- already there (`Db::index_embeds_once`).
CREATE TABLE memo_embeds (
  memo_id INTEGER NOT NULL REFERENCES memos(id) ON DELETE CASCADE,
  -- The path, as `inbound::links::embeds` reads it: exactly the one typed (`%20` decoded).
  target TEXT NOT NULL,
  -- The note's attachment it means; NULL: none yet, refused, or deleted in Khairan.
  file_id INTEGER REFERENCES memo_files(id) ON DELETE SET NULL,
  -- The sync made that attachment (it was not one the note already had): it goes when the file on
  -- disk gets another content.
  made INTEGER NOT NULL DEFAULT 0,
  -- The file last read for it (POSIX, relative to the linked folder), its size and modification
  -- time then: it is not read again while they stay the same. NULL: none found yet.
  path TEXT,
  size INTEGER,
  mtime_ns INTEGER,
  -- Why that file was not taken (French).
  error TEXT,
  PRIMARY KEY (memo_id, target)
) WITHOUT ROWID;
CREATE INDEX memo_embeds_file ON memo_embeds(file_id) WHERE file_id IS NOT NULL;
