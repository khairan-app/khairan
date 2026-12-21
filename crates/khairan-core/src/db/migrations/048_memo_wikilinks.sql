-- The wikilinks (`[[Name]]`, as Obsidian writes them) of each note's body (#1276), derived from it
-- like `memo_links` and never holding a note's id: which note a name means depends on the linked
-- folder and is looked up when it is asked for, so renaming, moving or withholding a note leaves
-- nothing stale here. Filled once for the notes already there (`Db::index_wikilinks_once`).
CREATE TABLE memo_wikilinks (
  memo_id INTEGER NOT NULL REFERENCES memos(id) ON DELETE CASCADE,
  -- The name, as names are compared (NFC, lowercase): `folder/name` or `name`.
  target TEXT NOT NULL,
  -- Its last part: the file's name.
  stem TEXT NOT NULL,
  -- The text between the brackets of the first one, as typed.
  typed TEXT NOT NULL,
  PRIMARY KEY (memo_id, target)
) WITHOUT ROWID;
CREATE INDEX memo_wikilinks_stem ON memo_wikilinks(stem, target);
