-- The versions of Khairan of the user's own devices (docs/contracts.md §10, Between versions).

-- What the version of each device exchanges and does for the others, as it says itself: a later version has a higher
-- level. NULL: it has not said it yet.
ALTER TABLE sync_devices ADD COLUMN level INTEGER;
