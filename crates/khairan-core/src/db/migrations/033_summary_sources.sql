-- WARNING for later migrations: `decision_sources` and `action_sources` reference `decisions` and
-- `actions` with ON DELETE CASCADE, and foreign keys are ON while migrations run. A migration that
-- rebuilds `decisions` or `actions` (DROP TABLE + rename) would silently delete every source row:
-- it must save these rows first (a temp table) and restore them afterwards, with a test that the
-- sources survive the rebuild.
--
-- The transcript sentences a decision or an action of a summary comes from (issue #1099).
-- Written by the summary job only (`save_summary`), in the summary's transaction: a summary written
-- again replaces them, and an action kept through that gets the new summary's sentences.
-- Kept by a hand edit of the summary (it does not touch decision and action rows), by a restore of
-- an earlier version, by correlation and by making a meeting confidential.
-- Removed by the cascade, on either side: with the decision or action, with the sentence
-- (deleted by hand, or with its meeting). A sentence later marked as an echo or an aside stays in the
-- table and is left out when read.
CREATE TABLE decision_sources (
  decision_id INTEGER NOT NULL REFERENCES decisions(id) ON DELETE CASCADE,
  segment_id INTEGER NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
  PRIMARY KEY (decision_id, segment_id)
) WITHOUT ROWID;
CREATE INDEX decision_sources_segment ON decision_sources(segment_id);

CREATE TABLE action_sources (
  action_id INTEGER NOT NULL REFERENCES actions(id) ON DELETE CASCADE,
  segment_id INTEGER NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
  PRIMARY KEY (action_id, segment_id)
) WITHOUT ROWID;
CREATE INDEX action_sources_segment ON action_sources(segment_id);
