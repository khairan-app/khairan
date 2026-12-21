-- Notes kept in step with a folder of Markdown files on disk (two-way sync, an Obsidian vault).
-- The database stays the store; a link maps a project root or a note folder to a folder on disk,
-- and each note of its scope to one `.md` file with what both sides held at the last sync.

-- A random UUID v4 given to a note when it first enters a link, or adopted from a file's
-- `khairan_id`: never the integer id, so two computers syncing the same folder never mistake one
-- note for another.
ALTER TABLE memos ADD COLUMN uid TEXT;
CREATE UNIQUE INDEX memos_uid ON memos(uid) WHERE uid IS NOT NULL;

CREATE TABLE memo_sync_links (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  project_id INTEGER REFERENCES projects(id) ON DELETE CASCADE,
  folder_id INTEGER REFERENCES memo_folders(id) ON DELETE CASCADE,
  -- Canonical absolute path of the folder on disk.
  dir TEXT NOT NULL UNIQUE,
  -- syncing | active | paused_confidential | paused_deletions | missing
  state TEXT NOT NULL DEFAULT 'syncing',
  pending_deletions INTEGER NOT NULL DEFAULT 0,
  last_sync_at TEXT,
  last_error TEXT,
  -- JSON [{path, error}] of the last pass, at most 20.
  file_errors TEXT NOT NULL DEFAULT '[]',
  created_at TEXT NOT NULL,
  CHECK ((project_id IS NULL) <> (folder_id IS NULL))
);
CREATE UNIQUE INDEX memo_sync_links_project ON memo_sync_links(project_id) WHERE project_id IS NOT NULL;
CREATE UNIQUE INDEX memo_sync_links_folder ON memo_sync_links(folder_id) WHERE folder_id IS NOT NULL;

CREATE TABLE memo_sync_files (
  memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE,
  link_id INTEGER NOT NULL REFERENCES memo_sync_links(id) ON DELETE CASCADE,
  -- POSIX, relative to the link's dir; NULL: no file (a confidential note withheld, a trashed one).
  rel_path TEXT,
  disk_sha256 TEXT,
  disk_size INTEGER,
  disk_mtime_ns INTEGER,
  -- SHA-256 of the file Khairan rendered for the note at the last sync.
  note_sha256 TEXT,
  synced_revision INTEGER NOT NULL,
  synced_title TEXT NOT NULL,
  -- The file had a `title:` key: keep writing it.
  title_key INTEGER NOT NULL DEFAULT 0,
  -- Front-matter keys Khairan does not own, verbatim lines.
  extra_front_matter TEXT NOT NULL DEFAULT '',
  -- JSON list of the `steno:` addresses of the body last written.
  refs TEXT NOT NULL DEFAULT '[]',
  -- Set on a conflict copy.
  conflict_at TEXT,
  synced_at TEXT NOT NULL
);
CREATE UNIQUE INDEX memo_sync_files_path ON memo_sync_files(link_id, rel_path) WHERE rel_path IS NOT NULL;
CREATE INDEX memo_sync_files_link ON memo_sync_files(link_id);
