-- Notes: pinning and sort orders (#1171).
-- `pinned_at`: RFC 3339 when pinned (NULL when unpinned); local presentation only, never exposed
-- by `steno mcp` or exports.
ALTER TABLE memos ADD COLUMN pinned_at TEXT;

-- Pinned notes in the order they were pinned (oldest pin first), globally and per project.
CREATE INDEX memos_pinned ON memos(unixepoch(pinned_at), id) WHERE pinned_at IS NOT NULL;
CREATE INDEX memos_project_pinned ON memos(project_id, unixepoch(pinned_at), id) WHERE pinned_at IS NOT NULL;

-- Sort orders (`created`, `title`), globally and per project (#1111): each order walks its index
-- without sorting. `memos_created` is widened from `(unixepoch(created_at))` to
-- `(unixepoch(created_at), id)` so it serves both `createdFrom` counts and `created` paging.
DROP INDEX memos_created;
CREATE INDEX memos_created ON memos(unixepoch(created_at), id);
CREATE INDEX memos_project_created ON memos(project_id, unixepoch(created_at), id);
CREATE INDEX memos_title_order ON memos(title_key, id);
CREATE INDEX memos_project_title ON memos(project_id, title_key, id);
