-- The note of the day (#1178): an ordinary note with one more field, the local day it belongs to
-- (`YYYY-MM-DD`), `NULL` for every other note. A day has one note outside the trash at most.
ALTER TABLE memos ADD COLUMN day TEXT;
CREATE UNIQUE INDEX memos_day ON memos (day) WHERE day IS NOT NULL AND deleted_at IS NULL;
