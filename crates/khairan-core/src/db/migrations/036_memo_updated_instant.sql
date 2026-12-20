-- Notes are listed by the instant they last changed, not by the text of `updated_at` (#1151).
-- Their dates carry the local offset at the time they were written (`now_iso`), so their strings do
-- not sort across a clock change or a time zone: `02:10:00+01:00` is twenty minutes after
-- `02:50:00+02:00` and sorts before it. The lists order by `unixepoch(updated_at)`, as the meeting
-- lists order by `unixepoch(started_at)`, and these indexes are on that expression so a list still
-- walks its index in its order and stops at the page. The stored dates are unchanged.
DROP INDEX memos_updated;
DROP INDEX memos_project_updated;
CREATE INDEX memos_updated ON memos(unixepoch(updated_at));
CREATE INDEX memos_project_updated ON memos(project_id, unixepoch(updated_at));
