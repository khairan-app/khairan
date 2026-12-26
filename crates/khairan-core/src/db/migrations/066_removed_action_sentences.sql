-- A removed action keeps the ids of the sentences it came from (`removed_actions.segments`, JSON). SQLite gives the id of a
-- deleted sentence to the next one said, in any meeting: put back, the action quoted that one. The id goes with its sentence.
CREATE TRIGGER removed_actions_sentence_ad AFTER DELETE ON segments
WHEN EXISTS (SELECT 1 FROM removed_actions WHERE meeting_id = OLD.meeting_id)
BEGIN
  UPDATE removed_actions
  SET segments = (SELECT json_group_array(value) FROM json_each(removed_actions.segments) WHERE value <> OLD.id)
  WHERE meeting_id = OLD.meeting_id AND EXISTS (SELECT 1 FROM json_each(removed_actions.segments) WHERE value = OLD.id);
END;
