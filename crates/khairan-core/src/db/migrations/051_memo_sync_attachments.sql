-- The files attached in Khairan that a linked folder holds a copy of (#1277): a note's
-- `steno:file/<id>` is written in its file as the relative path of that copy, and read back from it.
CREATE TABLE memo_sync_attachments (
  link_id INTEGER NOT NULL REFERENCES memo_sync_links(id) ON DELETE CASCADE,
  -- No foreign keys: the row outlives the attachment until its copy is removed.
  memo_id INTEGER NOT NULL,
  file_id INTEGER NOT NULL,
  -- POSIX, relative to the linked folder.
  path TEXT NOT NULL,
  -- The copy as last written or read.
  sha256 TEXT NOT NULL,
  size INTEGER NOT NULL,
  mtime_ns INTEGER NOT NULL,
  -- Khairan wrote it. 0: the folder held it already, with the same content; it is never removed.
  written INTEGER NOT NULL,
  -- The sync made the attachment, from a change of the copy: replaced in turn, it is deleted.
  made INTEGER NOT NULL DEFAULT 0,
  -- Why its new content was not taken (French).
  error TEXT,
  PRIMARY KEY (link_id, memo_id, file_id)
) WITHOUT ROWID;
