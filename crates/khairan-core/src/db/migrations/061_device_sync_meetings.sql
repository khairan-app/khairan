-- The meetings in the sync between the user's own devices (docs/contracts.md §10).

-- Of a meeting: when another device did what this only follows from (the lock of its project, for one), as the
-- stamps are written. NULL: the user of this device wrote to it.
ALTER TABLE sync_dirty ADD COLUMN follows TEXT;
