-- Sync between the user's own devices (docs/decisions.md, D-023; docs/contracts.md §10). Every table
-- is empty until the user turns it on.

-- The name of a folder on every device, a UUID, as `memos.uid`.
ALTER TABLE memo_folders ADD COLUMN uid TEXT;
CREATE UNIQUE INDEX memo_folders_uid ON memo_folders(uid) WHERE uid IS NOT NULL;

-- When the user last renamed or moved it (RFC 3339), NULL when never.
ALTER TABLE memo_folders ADD COLUMN updated_at TEXT;

-- 1: it left a confidential project (deleted, or the folder was moved). Its name is not told until the user
-- puts in it something that is not confidential.
ALTER TABLE memo_folders ADD COLUMN private INTEGER NOT NULL DEFAULT 0;
CREATE INDEX memo_folders_private ON memo_folders(id) WHERE private <> 0;
-- Those a project left before: what they hold is still confidential.
UPDATE memo_folders SET private = 1 WHERE project_id IS NULL AND id IN (
  WITH RECURSIVE tree(top, id) AS (
    SELECT id, id FROM memo_folders UNION ALL SELECT tree.top, f.id FROM memo_folders f JOIN tree ON f.parent_id = tree.id
  )
  SELECT tree.top FROM tree JOIN memos m ON m.folder_id = tree.id
  GROUP BY tree.top HAVING max(m.confidential <> 0) = 1 AND max(m.confidential = 0 AND m.deleted_at IS NULL) = 0
);

-- What `memo_sync_files` held of a note another device deleted for good: at the next pass of the link, its
-- file goes too, unless it was changed since. The note takes it back when it comes back.
CREATE TABLE memo_sync_gone (
  memo_id INTEGER PRIMARY KEY,
  uid TEXT NOT NULL UNIQUE,
  link_id INTEGER NOT NULL REFERENCES memo_sync_links(id) ON DELETE CASCADE,
  rel_path TEXT NOT NULL,
  disk_sha256 TEXT,
  disk_size INTEGER,
  disk_mtime_ns INTEGER,
  note_sha256 TEXT,
  synced_revision INTEGER NOT NULL,
  synced_title TEXT NOT NULL,
  title_key INTEGER NOT NULL,
  extra_front_matter TEXT NOT NULL,
  refs TEXT NOT NULL,
  conflict_at TEXT,
  named_at INTEGER,
  synced_at TEXT NOT NULL
);

-- One row while the sync is on.
CREATE TABLE sync_state (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  group_id TEXT NOT NULL,
  -- This device: 8 hexadecimal digits.
  device TEXT NOT NULL,
  -- Names the numbering of `sync_objects.seq`: another one makes the other devices read all again.
  epoch TEXT NOT NULL,
  seq INTEGER NOT NULL DEFAULT 0,
  -- The greatest clock given or seen.
  clock INTEGER NOT NULL DEFAULT 0,
  -- The format of the version that last read the other devices: a later one reads them again.
  level INTEGER NOT NULL,
  -- '' | joining (the group is read for the first time) | matching (it has just been) | restored (an older
  -- copy of the database).
  mode TEXT NOT NULL DEFAULT '',
  -- Deletions wait for the user's answer.
  held INTEGER NOT NULL DEFAULT 0,
  -- What gives the values written here: `device`, until the database turns out to be an older copy of itself
  -- (`db::device_sync::copies`).
  writer TEXT NOT NULL,
  -- The writer before it: what was written here before `since` (milliseconds) is its own.
  former TEXT,
  since INTEGER NOT NULL DEFAULT 0,
  -- All that was written here before that instant (milliseconds) was told to another device.
  told_at INTEGER NOT NULL DEFAULT 0,
  -- The file the database was in when it was last opened: in another one, it is a copy.
  file TEXT NOT NULL DEFAULT ''
);

-- What this device knows of each exchanged object.
CREATE TABLE sync_objects (
  id INTEGER PRIMARY KEY,
  -- device | project | folder | note | meeting
  kind TEXT NOT NULL,
  uid TEXT NOT NULL,
  -- Its id in its own table, kept once it is gone: a link to it still names the same thing.
  local_id TEXT,
  -- Its row is there.
  here INTEGER NOT NULL DEFAULT 0,
  -- Its row was deleted on this device, and that is not in `state` yet.
  gone INTEGER NOT NULL DEFAULT 0,
  -- Deleted on another device: its row goes at the end of the exchange.
  dying INTEGER NOT NULL DEFAULT 0,
  -- A value is not what the row holds: tried again when what it waits for arrives.
  pending INTEGER NOT NULL DEFAULT 0,
  -- Given anew at each change the other devices should hear of.
  seq INTEGER NOT NULL,
  -- JSON (`device_sync::state::ObjectState`).
  state TEXT NOT NULL DEFAULT '{}',
  UNIQUE (kind, uid)
);
CREATE UNIQUE INDEX sync_objects_here ON sync_objects(kind, local_id) WHERE here = 1;
CREATE INDEX sync_objects_local ON sync_objects(kind, local_id) WHERE local_id IS NOT NULL;
CREATE INDEX sync_objects_seq ON sync_objects(seq);
CREATE INDEX sync_objects_gone ON sync_objects(id) WHERE gone = 1;
CREATE INDEX sync_objects_dying ON sync_objects(kind) WHERE dying = 1;

-- The names of the parts a link or a value points to, kept once the part is gone.
CREATE TABLE sync_items (
  -- action | decision | extract | line | file | project_doc | meeting_doc
  kind TEXT NOT NULL,
  local_id INTEGER NOT NULL,
  -- The uid of the object it is a part of ('': unknown, the part was gone already).
  owner TEXT NOT NULL,
  uid TEXT NOT NULL,
  PRIMARY KEY (kind, local_id)
) WITHOUT ROWID;
CREATE INDEX sync_items_uid ON sync_items(kind, uid);

-- Objects written since they were last read, by TEMP triggers (`db::device_sync::tracking`).
CREATE TABLE sync_dirty (
  kind TEXT NOT NULL,
  id TEXT NOT NULL,
  -- 1: it was there when the sync was turned on, and has not been read since.
  before INTEGER NOT NULL DEFAULT 0,
  -- When it was last written, in milliseconds. 0: nobody knows.
  at INTEGER NOT NULL DEFAULT 0,
  -- When it was made, in milliseconds: its name comes from it. 0: before the sync was turned on.
  made INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (kind, id)
) WITHOUT ROWID;

-- What an object waits for: a project or a folder not here yet, the target of a link in its text,
-- the content of an attachment (`for_kind = 'content'`, its SHA-256).
CREATE TABLE sync_waits (
  for_kind TEXT NOT NULL,
  for_uid TEXT NOT NULL,
  kind TEXT NOT NULL,
  uid TEXT NOT NULL,
  PRIMARY KEY (for_kind, for_uid, kind, uid)
) WITHOUT ROWID;
CREATE INDEX sync_waits_of ON sync_waits(kind, uid);

-- The devices of the group, this one included.
CREATE TABLE sync_devices (
  id TEXT PRIMARY KEY,
  -- Its public key, in hexadecimal.
  key TEXT NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  -- computer | phone
  type TEXT NOT NULL DEFAULT 'computer',
  -- JSON [{kind, value}]
  addresses TEXT NOT NULL DEFAULT '[]',
  port INTEGER,
  added_at TEXT NOT NULL,
  removed_at TEXT,
  -- JSON: the uids of the projects and the folders it keeps in a folder of Markdown files.
  mirrors TEXT NOT NULL DEFAULT '[]'
) WITHOUT ROWID;

-- How far each other device was read, and this one by it, and how the last exchange with it went.
CREATE TABLE sync_peers (
  device TEXT PRIMARY KEY,
  epoch TEXT NOT NULL DEFAULT '',
  next INTEGER NOT NULL DEFAULT 0,
  -- How far the numbering of this device, under its present epoch, was told to it.
  told INTEGER NOT NULL DEFAULT 0,
  -- wifi | tailscale | space
  via TEXT,
  last_at TEXT,
  error TEXT
) WITHOUT ROWID;
