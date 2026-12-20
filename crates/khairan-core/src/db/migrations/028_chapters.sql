-- Chapters of a meeting's transcript (issue #1030): the topics its summary found, each starting at
-- a sentence. They belong to the summary that produced them: a summary written again replaces them;
-- a summary edited by hand, or an earlier version restored, keeps them. A chapter goes with its
-- sentence when that sentence is deleted (a `.steno` file that rewrites the transcript brings its
-- own chapters). Making the meeting confidential deletes them (D-001: a confidential meeting only
-- gets the local AI's, written afterwards).
CREATE TABLE chapters (
  id INTEGER PRIMARY KEY,
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  segment_id INTEGER NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
  title TEXT NOT NULL
);
CREATE INDEX idx_chapters_meeting ON chapters(meeting_id);
CREATE INDEX idx_chapters_segment ON chapters(segment_id);

-- Extracts the summary suggests for the moments behind a decision or an action (issue #1030).
-- Nothing is an extract until the user keeps one: it then becomes a row of `extracts` and leaves
-- this table; dismissed, it is deleted. A summary written again replaces them; a confidential
-- meeting never has any (making a meeting confidential deletes them).
CREATE TABLE extract_suggestions (
  id INTEGER PRIMARY KEY,
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  title TEXT NOT NULL
);
CREATE INDEX idx_extract_suggestions_meeting ON extract_suggestions(meeting_id);

CREATE TABLE extract_suggestion_segments (
  suggestion_id INTEGER NOT NULL REFERENCES extract_suggestions(id) ON DELETE CASCADE,
  segment_id INTEGER NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
  PRIMARY KEY (suggestion_id, segment_id)
);
CREATE INDEX idx_extract_suggestion_segments_segment ON extract_suggestion_segments(segment_id);
