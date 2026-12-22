-- The wikilinks a rename in Khairan left behind (#1279): the note `citer_id` names the note `memo_id`
-- by `target`, the name its file had. A row waits until the title has settled, then the link is
-- written with the new name; past a few notes at once, `asked` says it waits for the user's choice.
-- One row per name in a note: the note it meant first keeps it, whoever takes the name afterwards.
CREATE TABLE memo_wikilink_renames (
  citer_id INTEGER NOT NULL REFERENCES memos(id) ON DELETE CASCADE,
  -- As `memo_wikilinks.target`.
  target TEXT NOT NULL,
  memo_id INTEGER NOT NULL REFERENCES memos(id) ON DELETE CASCADE,
  link_id INTEGER NOT NULL REFERENCES memo_sync_links(id) ON DELETE CASCADE,
  -- The renamed note's last rename (ISO 8601).
  renamed_at TEXT NOT NULL,
  asked INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (citer_id, target)
) WITHOUT ROWID;
CREATE INDEX memo_wikilink_renames_link ON memo_wikilink_renames(link_id, asked);
CREATE INDEX memo_wikilink_renames_memo ON memo_wikilink_renames(memo_id);

-- When Khairan gave the file its present name (Unix seconds); NULL: it had it already, or its name
-- came from the disk. A name a title only passes through while it is typed is nobody's link.
ALTER TABLE memo_sync_files ADD COLUMN named_at INTEGER;
