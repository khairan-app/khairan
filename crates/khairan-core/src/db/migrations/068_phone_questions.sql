-- A question the user puts from one of their devices to the AI of a linked computer (docs/contracts.md §10, Questions asked
-- of a computer).

-- The computer that has the question, as `sync_devices.id`: '' when none has it, or once it was told that its answer is here or
-- not wanted any more. NULL: a request of this device, for its own AI.
ALTER TABLE requests ADD COLUMN asked_of TEXT;
CREATE INDEX requests_asked ON requests(created_at) WHERE asked_of IS NOT NULL;
