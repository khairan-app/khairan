-- Soft-delete trash for notes outside meetings (#1169, D-018): deleted notes stay here for
-- 30 days before the maintenance pass removes them permanently.
-- Active-note indexes become partial (`WHERE deleted_at IS NULL`) so list queries keep their
-- performance budgets even with thousands of trashed notes (#1111).

ALTER TABLE memos ADD COLUMN deleted_at TEXT;

CREATE INDEX IF NOT EXISTS memos_deleted
  ON memos(unixepoch(deleted_at), id)
  WHERE deleted_at IS NOT NULL;

DROP INDEX IF EXISTS memos_updated;
CREATE INDEX IF NOT EXISTS memos_updated
  ON memos(unixepoch(updated_at), id)
  WHERE deleted_at IS NULL;

DROP INDEX IF EXISTS memos_project_updated;
CREATE INDEX IF NOT EXISTS memos_project_updated
  ON memos(project_id, unixepoch(updated_at), id)
  WHERE deleted_at IS NULL;

DROP INDEX IF EXISTS memos_created;
CREATE INDEX IF NOT EXISTS memos_created
  ON memos(unixepoch(created_at), id, deleted_at)
  WHERE deleted_at IS NULL;

DROP INDEX IF EXISTS memos_project_created;
CREATE INDEX IF NOT EXISTS memos_project_created
  ON memos(project_id, unixepoch(created_at), id)
  WHERE deleted_at IS NULL;

DROP INDEX IF EXISTS memos_title_order;
CREATE INDEX IF NOT EXISTS memos_title_order
  ON memos(title_key, id)
  WHERE deleted_at IS NULL;

DROP INDEX IF EXISTS memos_project_title;
CREATE INDEX IF NOT EXISTS memos_project_title
  ON memos(project_id, title_key, id)
  WHERE deleted_at IS NULL;

DROP INDEX IF EXISTS memos_pinned;
CREATE INDEX IF NOT EXISTS memos_pinned
  ON memos(unixepoch(pinned_at), id)
  WHERE pinned_at IS NOT NULL AND deleted_at IS NULL;

DROP INDEX IF EXISTS memos_project_pinned;
CREATE INDEX IF NOT EXISTS memos_project_pinned
  ON memos(project_id, unixepoch(pinned_at), id)
  WHERE pinned_at IS NOT NULL AND deleted_at IS NULL;
