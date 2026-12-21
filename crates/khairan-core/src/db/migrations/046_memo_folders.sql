-- Nested folders for notes outside meetings (#1221): inside a project or outside any project.
-- A folder carries no confidentiality of its own: its notes follow their project's rules.
-- Invariants kept by the core: a folder's `project_id` is its parent's, and a note's folder
-- belongs to the note's project.

CREATE TABLE memo_folders (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  parent_id INTEGER REFERENCES memo_folders(id) ON DELETE CASCADE,
  project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  position INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL
);

-- Children of a folder in their order (and the `ON DELETE CASCADE` of `parent_id`).
CREATE INDEX memo_folders_parent ON memo_folders(parent_id, position);
-- A project's folders (moves, merges, and the `ON DELETE SET NULL` of `project_id`).
CREATE INDEX memo_folders_project ON memo_folders(project_id);

-- `NULL`: at the root of the note's project, or of « No project ».
ALTER TABLE memos ADD COLUMN folder_id INTEGER REFERENCES memo_folders(id) ON DELETE SET NULL;

-- The notes of a folder, trashed ones included (moves, deletions, `ON DELETE SET NULL`).
CREATE INDEX memos_folder ON memos(folder_id) WHERE folder_id IS NOT NULL;
-- Note counts per place (project root, folder): one covering walk of the active notes
-- (`deleted_at` in the index makes it covering for its own `WHERE`).
CREATE INDEX memos_place ON memos(project_id, folder_id, deleted_at) WHERE deleted_at IS NULL;
