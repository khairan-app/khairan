-- Notes revision (`runtime` key `notes_rev`) recorded when a correlation or an
-- action check ran with `steno` ticked as a connector (#1191). Once a public
-- note turns confidential or is deleted (`notes_rev` moves on), those results
-- are left out of agent prompts, `steno mcp`, exports and `.steno` shares, and
-- marked stale in the app until re-run.
ALTER TABLE reports ADD COLUMN correlation_notes_rev INTEGER;
ALTER TABLE report_versions ADD COLUMN correlation_notes_rev INTEGER;
ALTER TABLE actions ADD COLUMN check_notes_rev INTEGER;

CREATE INDEX reports_correlation_notes ON reports(meeting_id) WHERE correlation_notes_rev IS NOT NULL;
CREATE INDEX actions_check_notes ON actions(meeting_id) WHERE check_notes_rev IS NOT NULL;
