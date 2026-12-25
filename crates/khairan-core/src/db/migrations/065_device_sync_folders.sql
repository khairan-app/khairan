-- Which of the user's computers keeps a linked folder of Markdown files (docs/contracts.md §10): of two that keep the same
-- one, only one writes it. The link of the other has the state `paused_elsewhere`.

-- Since when this computer keeps it, of those that say they do. NULL: since the folder was linked.
ALTER TABLE memo_sync_links ADD COLUMN kept_since TEXT;

-- JSON: the devices the user took it from.
ALTER TABLE memo_sync_links ADD COLUMN took_from TEXT NOT NULL DEFAULT '[]';

-- JSON: the devices that keep the same notes in another folder: neither gives way.
ALTER TABLE memo_sync_links ADD COLUMN apart_from TEXT NOT NULL DEFAULT '[]';

-- JSON, of a link that gave way: the device it was left to, and what that one said it keeps there (the uid of the project or of
-- the folder of notes, since when, the devices it took it from).
ALTER TABLE memo_sync_links ADD COLUMN left_to TEXT;

-- Of a folder just taken from the devices of `took_from`, until the first pass that follows ends: its files are those they wrote.
-- JSON [{of, at, is}]: among them, the copies of attachments (`memo_sync_attachments`, `written`), the uid of the note, the path
-- and the SHA-256 of each. That pass makes them those of this device: they go when they have no reason to be there any more.
ALTER TABLE memo_sync_links ADD COLUMN copies_there TEXT;

-- 1: the note was confidential when another device deleted it for good: nothing of it goes to the trash of the folder.
ALTER TABLE memo_sync_gone ADD COLUMN secret INTEGER NOT NULL DEFAULT 0;
ALTER TABLE memo_sync_attachments ADD COLUMN secret INTEGER NOT NULL DEFAULT 0;

-- What each note was here since the user's devices exchange it: a file that says it is late, nobody wrote in it.
CREATE TABLE sync_note_past (
  memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE,
  -- One after the other, the oldest first: the first 8 bytes of the SHA-256 of each title, text and set of tags it had.
  digests BLOB NOT NULL
);
