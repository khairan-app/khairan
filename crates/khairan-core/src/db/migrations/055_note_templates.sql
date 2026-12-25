-- Note templates (#1172): a text to start a note from. A table of their own, never notes with a
-- flag: a template appears in no list of notes, search, link menu, export, `.khairan` file,
-- `khairan mcp` or linked folder, and stays on this computer.
--
-- `body` is last: the lists read the columns before it, never a text's overflow pages.

CREATE TABLE note_templates (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  -- `name` in lower case: two templates never share a name, whatever its case.
  name_key TEXT NOT NULL UNIQUE,
  -- Whether the note it was made from was confidential then, by itself, its project or what it cites;
  -- set for good when its project is confidential (the triggers below), as a note's.
  confidential INTEGER NOT NULL DEFAULT 0,
  project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
  -- JSON array of the note's tags.
  tags TEXT NOT NULL DEFAULT '[]',
  body TEXT NOT NULL
);

-- As the notes of a project (`db/privacy.rs`): its templates are flagged in the transaction that
-- makes it confidential, or that moves them into a confidential one (a merge), and stay so when it
-- is made public again or deleted.
CREATE TRIGGER note_templates_of_a_confidential_project AFTER UPDATE OF confidential ON projects
WHEN NEW.confidential <> 0
BEGIN UPDATE note_templates SET confidential=1 WHERE project_id = NEW.id; END;
CREATE TRIGGER note_templates_into_a_confidential_project AFTER UPDATE OF project_id ON note_templates
WHEN EXISTS (SELECT 1 FROM projects WHERE id = NEW.project_id AND confidential <> 0)
BEGIN UPDATE note_templates SET confidential=1 WHERE id = NEW.id; END;
