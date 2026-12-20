-- Tags on meetings (issue #1034): free labels the user types on a meeting (« recrutement »,
-- « à relire »), across projects, to find meetings again. `tag` is the spelling shown, `tag_key` the
-- one compared (lowercase): a meeting has a tag once whatever its case, and a tag typed again in
-- another case takes the spelling already used. A confidential meeting keeps its tags on the
-- computer: like the meeting, they stay out of `steno mcp`, exports and `.steno` files. Deleting the
-- meeting deletes its tags.
CREATE TABLE meeting_tags (
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  tag TEXT NOT NULL,
  tag_key TEXT NOT NULL,
  PRIMARY KEY (meeting_id, tag_key)
) WITHOUT ROWID;
CREATE INDEX idx_meeting_tags_key ON meeting_tags(tag_key);
