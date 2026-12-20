-- A sentence corrected by hand (issue #1025): `original_text` keeps the transcribed text the user
-- replaced (NULL: never corrected, or restored). `text` stays what everything reads (search,
-- extracts, exports, `.steno` files, the MCP server, a summary written again); the end-of-meeting
-- re-transcription leaves a corrected sentence alone. The sentence's times never change.
ALTER TABLE segments ADD COLUMN original_text TEXT;
