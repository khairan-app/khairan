-- Pending AI rewrite proposal for a note outside meetings (issue #1084).
-- At most one proposal per note: a newer rewrite replaces the older one; deleting the note drops it.
CREATE TABLE memo_rewrites (
    memo_id       INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE,
    body          TEXT    NOT NULL,
    base_revision INTEGER NOT NULL,
    agent         TEXT    NOT NULL,
    created_at    TEXT    NOT NULL
);
