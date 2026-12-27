-- The AIs that read what the user asks of a computer from another of their devices (docs/contracts.md §10, The AIs of a
-- computer): a phone names them before the first one reads a meeting.

-- Of a computer, as it says itself: JSON {report: [{name?, company?}], question: […]}. NULL: a phone, or a computer whose
-- version does not say it.
ALTER TABLE sync_devices ADD COLUMN ai TEXT;
