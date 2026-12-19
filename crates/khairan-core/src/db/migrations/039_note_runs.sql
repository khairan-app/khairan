-- AI work about a note outside meetings (issue #1146). `jobs.memo_id`: the note a job belongs to
-- (NULL = none): a second job of the same type for the same note is not queued while one is
-- pending or running, the note's deletion removes its jobs, and its turning confidential cancels
-- them. No foreign key, as for `jobs.meeting_id`: the core removes them in the transaction that
-- deletes the note.
ALTER TABLE jobs ADD COLUMN memo_id INTEGER;
CREATE INDEX jobs_memo ON jobs(memo_id, type) WHERE memo_id IS NOT NULL;
-- The revision of the notes an answer may quote (`runtime` key `notes_rev`, raised each time a note
-- turns confidential or is deleted), when its run could read notes (Sténo's own MCP server ticked as
-- a connector); NULL = it could read none. Once the revision has changed, the answer is not sent to
-- an agent again, and `steno mcp` returns it without its text.
ALTER TABLE requests ADD COLUMN notes_rev INTEGER;
CREATE INDEX requests_notes ON requests(meeting_id) WHERE notes_rev IS NOT NULL;
