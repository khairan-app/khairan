-- A summary edited by hand (issue #1026): `edited = 1` on the version the user wrote, and on the
-- current one (`reports`). An edit is a new version next to the ones regeneration keeps. Its text is
-- what everything reads afterwards (exports, the copy for chat and mail, the vault export, `.steno`
-- files, the MCP server, a correlation, the project status). The decisions and actions the summary
-- was written with are not changed by the edit.
ALTER TABLE report_versions ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
ALTER TABLE reports ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
