-- The online space of the sync between the user's own devices (docs/contracts.md §10): what the database remembers
-- of the files there. Empty until the user turns it on.

-- The files this device has there, by their number, noted before each is there. One that is there and not here comes
-- from a later state of this database, which is an older copy of it; so may those that were there and are not any more.
CREATE TABLE sync_space_own (
  written INTEGER PRIMARY KEY,
  -- The start of the name of its numbering, a number.
  epoch INTEGER NOT NULL,
  -- This database neither wrote it nor read it yet.
  lost INTEGER NOT NULL DEFAULT 0,
  -- When it was last there (seconds since 1970): forgotten a month later. NULL: it may never have been.
  seen INTEGER
);

-- How far the files of each of the other devices were read.
CREATE TABLE sync_space_read (
  device TEXT PRIMARY KEY,
  epoch TEXT NOT NULL DEFAULT '',
  next INTEGER NOT NULL DEFAULT 0,
  -- None is read before the one with this number is there: a computer that joins the group reads it whole.
  after INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;

-- The contents of attachments that are there and that nothing names any more, and since when (seconds since 1970).
CREATE TABLE sync_space_unnamed (
  place TEXT PRIMARY KEY,
  since INTEGER NOT NULL
) WITHOUT ROWID;
