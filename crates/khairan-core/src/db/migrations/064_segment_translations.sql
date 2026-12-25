-- Translations of a meeting's transcript (#1028, D-026): one row per sentence and language, beside
-- the sentence, which they never change. Gone with their sentence (retention, deletion, meeting);
-- hidden while the meeting is in the trash. They stay on this computer: the device sync does not
-- carry them.
CREATE TABLE segment_translations (
  segment_id INTEGER NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  language TEXT NOT NULL,
  text TEXT NOT NULL,
  agent TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (segment_id, language)
);
CREATE INDEX segment_translations_meeting ON segment_translations(meeting_id, language);
CREATE VIEW live_segment_translations AS SELECT rowid AS rowid, * FROM segment_translations WHERE meeting_id NOT IN (SELECT id FROM meetings WHERE deleted_at IS NOT NULL);
-- A sentence corrected, restored, set aside or found to be an echo, by whoever writes it (the device
-- sync too), loses its translations: one that is kept is always of the text beside it.
CREATE TRIGGER segment_translations_stale AFTER UPDATE OF text, private, is_echo ON segments
WHEN NEW.text IS NOT OLD.text OR NEW.private > OLD.private OR NEW.is_echo > OLD.is_echo
BEGIN DELETE FROM segment_translations WHERE segment_id = OLD.id; END;
