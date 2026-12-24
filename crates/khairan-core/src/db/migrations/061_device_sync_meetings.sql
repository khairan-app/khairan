-- The meetings in the sync between the user's own devices (docs/contracts.md §10).

-- Of a meeting: when another device did what this only follows from (the lock of its project, for one), as the
-- stamps are written. NULL: the user of this device wrote to it.
ALTER TABLE sync_dirty ADD COLUMN follows TEXT;

-- How far the numbering of this device went when something was last taken out of an object (a sentence that was
-- deleted, for one): what it had written in the online space before says too much.
ALTER TABLE sync_state ADD COLUMN taken_back INTEGER NOT NULL DEFAULT 0;
