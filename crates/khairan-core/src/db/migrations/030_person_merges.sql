-- People (issue #1035): a page per participant, built from what the meetings already hold
-- (calendar guests, named speakers, action owners). A name is compared by its key (lowercase,
-- accents and punctuation aside). The same person under two spellings is merged by hand: the key
-- `name_key` then belongs to the person whose key is `person_key`, which is never itself merged
-- into someone else. Nothing here leaves the computer: neither `steno mcp`, the exports nor
-- `.steno` files read it.
CREATE TABLE person_merges (
  name_key TEXT PRIMARY KEY,
  person_key TEXT NOT NULL,
  merged_at TEXT NOT NULL
) WITHOUT ROWID;
CREATE INDEX idx_person_merges_person ON person_merges(person_key);
