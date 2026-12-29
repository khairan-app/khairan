-- The meetings a linked computer listens to that the user asked about from their phone (docs/contracts.md §10, What a computer
-- listens to). None is here: once over, it comes under the same name, and what was asked about it is its own from then on.
CREATE TABLE meetings_elsewhere (
  -- What the group calls it.
  uid TEXT PRIMARY KEY,
  -- The computer, as sync_devices.id.
  device TEXT NOT NULL,
  title TEXT NOT NULL,
  -- What the group calls its project. NULL: it is in none, or in one the other devices were not told of.
  project TEXT,
  call_app TEXT,
  -- By the clock of this device.
  started_at TEXT NOT NULL
);

-- The meeting of a computer that a question is about, for as long as it is not here. NULL: one of this device, or none.
ALTER TABLE requests ADD COLUMN asked_about TEXT REFERENCES meetings_elsewhere(uid) ON DELETE CASCADE;
CREATE INDEX requests_elsewhere ON requests(asked_about, created_at) WHERE asked_about IS NOT NULL;
