-- The meetings in the sync between the user's own devices (docs/contracts.md §10).

-- Of a meeting: when another device did what this only follows from (the lock of its project, for one), as the
-- stamps are written. NULL: the user of this device wrote to it.
ALTER TABLE sync_dirty ADD COLUMN follows TEXT;

-- Of a folder, a note or a meeting: 1 when it is where it is because the folder or the project it was in was deleted,
-- and not moved since by the user.
ALTER TABLE sync_dirty ADD COLUMN fell_out INTEGER NOT NULL DEFAULT 0;

-- Of an object the other devices are not to hear of (it always was confidential, or in the trash): what this device
-- read of it, for itself alone, as `state`. Told one day, each of its values is as old as it is. NULL: nothing.
ALTER TABLE sync_objects ADD COLUMN own TEXT;

-- How far the numbering of this device went when something was last taken out of an object (a sentence that was
-- deleted, for one): what it had written in the online space before says too much.
ALTER TABLE sync_state ADD COLUMN taken_back INTEGER NOT NULL DEFAULT 0;
