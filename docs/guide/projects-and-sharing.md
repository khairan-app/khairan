*[← README](../../README.md) · [Français](projects-and-sharing.fr.md)*

# Projects and sharing

## Projects

**Projects**: group meetings by hand (a weekly committee, a client follow-up…) and find their
meetings, summaries, pending actions and decisions in one place. Each project has a base context
(text and reference documents) and a summary format used for each of its meetings; pick the project
when you start listening (Khairan preselects the likely one; menu bar panel and ⌘K too) or later,
and filter meetings and actions by project.

Recurring meetings already in your history are suggested as projects, to review before anything is
attached.

A project opens on an **Overview**: its status, the open actions (late ones first), the next meeting
and the latest decisions, with the question to the AI. Four other tabs hold the rest: **Meetings**
(each one with a summary unfolds it in place, and one switch unfolds them all), **Notes and
extracts**, **Actions and decisions**, and **Context and settings**.

### Summaries, language and settings

A project can set its meetings' language (an English-speaking client, for example): transcription,
re-transcription and summary. Each summary of a project starts with "Since last time": what happened
to the actions and questions the previous meetings left open (an action restated in the meeting is
not duplicated). Regenerating a summary keeps your progress on its actions: the ones ticked done
(even reworded), the ones you noted while listening, and a due date a later meeting moved.

A project can also narrow Khairan's settings for its meetings: readable folders and connectors,
check against the code and tools, a shorter transcript retention, or make them all confidential. It
can also use another agent, model or reasoning level per use (searches, summary, notes). A
confidential project shows a lock in its header and in the list of projects.

### Export, merge and search

A project can be exported as a TOML template and imported on another computer or by a teammate (no
repositories, connectors or documents; the import never changes which agent is used), and a whole
project can be exported as one Markdown document (context, status, actions, decisions and every
summary). Two projects can be merged into one (a confidential one only into another confidential
one), and Search can be limited to one project (the question to the AI too).

### What the agent does for a project

While listening in a project's meeting, "*Hey Khairan, where are we on the slot lock action?*"
answers from the project's open actions (with the agent's checks), standing decisions and status.

The agent can check a project's pending actions, read-only, in its repositories and connectors: for
each one it suggests a status with its evidence (a merged change, a closed ticket…), and you confirm
or dismiss it. Khairan never closes an action by itself.

### Actions said to be done, and forgotten ones

When someone says in a project's meeting that an action left open by an earlier one is done, Khairan
suggests ticking it, with the sentence and the meeting: "Said to be done on 12 March: “…”". **Tick**
it or **Leave open**: an action left open is not suggested again for what that meeting said, even
if its summary is written again. The suggestion shows on the meeting, in « Decisions & actions », on
the project and in the brief before the next meeting; when the agent's check also found something,
both show together. An aside is never quoted, a confidential meeting suggests nothing, and a meeting
moved to the trash takes its suggestions with it.

An open action with no due date that no summary has mentioned for a month is listed apart, under
**Still relevant?**: **Keep** it (you are not asked again for a month), **Set a date**, or **Drop** it.
There is no notification. Both stay on the computer that wrote the summaries: your other devices only
get the action once ticked, dated or dropped.

On request, the agent also writes a project status (where it stands, points of attention, next
steps), kept up to date after each new summary and forgotten when one of its meetings is made
confidential, deleted (moved to the trash included) or moved (until the next summary). That
meeting's open actions and decisions are no longer sent either; what the saved summaries of other
meetings already say stays in them unless you regenerate them, and a due date it gave to another
meeting's action stays too. The agent may also suggest an update of the base context, which only
applies if you accept it. When a meeting takes a decision that replaces an earlier one of the
project, the summary says so and the old decision shows as replaced (you can say it still stands).

### Calendar, first steps and briefs

A recurring calendar meeting's series can be linked to a project: its next occurrences join it on
their own.

While a project has no meeting, its page offers the next steps: start listening, add meetings, write
a note, or prepare its base context with a few optional questions (goal, people, deadlines,
vocabulary, points of attention).

Before a meeting, the preparation of a planned meeting shows a brief: open actions (overdue first,
with the agent's checks), what the last meeting decided and the questions it left open. The project's
overview shows the same things, with the next planned meeting. When listening starts in a project's meeting, a notification reminds you of its overdue
actions. The project page also takes questions to the AI about its meetings only ("what did we
decide about the export?").

## Exports

- **Exports**: formatted copy for Teams/Slack/email, Markdown, PDF, a Word file (`.docx`: the
  summary, actions as a table, your notes, no transcript) that a colleague can edit, `.txt`
  transcript, `.srt` / `.vtt` subtitles, and a `.khairan` file for another Khairan user (below). On Mac
  and Windows, the PDF is proposed under the title of the meeting or of the note.
- **From the phone** (app in development): the share button of a meeting gives its summary to another
  app, as text or as a PDF, without the transcript.

## Share a meeting

**Share a meeting with another Khairan user**: in a meeting's export menu, "Share as a Khairan
file…" asks whether the transcript goes in, then saves a `.khairan` file (summary with its https
links to code and tools, decisions, actions with their checks, participants' names and, when asked,
the transcript without asides). Optionally, "Protect with a password" encrypts the file (8
characters at least; it cannot be recovered: give it to the recipient another way than the file).

The recipient double-clicks it (also while Khairan is running) or uses Meetings →
"Import" → "A Khairan file (.khairan, .zip)…" (and types the password of a protected file): a window
shows what it holds (title, date, sender's name as they typed it, counts, transcript or not) and
offers a new meeting (project, confidential or not) or "Merge with an existing meeting": your
meeting at the same time is preselected, or you pick one of your recent meetings (search by title).

A merge puts both transcripts together in time order without the sentences heard on both sides
(yours are kept), adds the decisions, actions and links you do not have yet, removes nothing, keeps
your meeting's title, project and confidentiality, then writes a new summary as "Regenerate" does
(only with the local AI for a confidential meeting).

Nothing is written before "Import" or "Merge". A file already imported or merged opens its meeting;
a newer export of it offers the update (for a merged file: only its new content is added).

Same from the command line:
`khairan export <id> --format khairan [--transcript] [--password-file <file>]`,
`khairan import <file>.khairan [--update] [--merge-into <meeting id>] [--password-file <file>]` (the
password on the file's first line, never on the command line); a `.steno` file from Sténo 1.x opens
and imports the same way, a double-click included. Never a confidential meeting; nothing is sent
anywhere, you pass the file on yourself.

## Share a whole project

**Share a whole project**: on a project's page, "Share the project (Khairan file)…" saves one
`.khairan` file with the project's template (base context, format, language, settings; no
repositories, connectors or documents) and its meetings as above, transcripts included when asked,
optionally protected by a password. Confidential meetings are left out and named before the file is
written; a confidential project cannot be shared.

The recipient opens it like a meeting file: a window shows the project, its meetings (those already
there marked), the sender, and lets them create a new project (its template never widens their own
settings) or add the meetings to an existing one, confidential or not. A meeting already there is
not duplicated; a newer export of it is offered as an update; a second file of the same project goes
to the project it went to the first time. A project file goes into a new or an existing project; its
meetings are not merged one by one into existing meetings (only a meeting file is).

Command line: `khairan export-project <id> [--transcript] [--password-file <file>] [--out <dir>]`,
and `khairan import` for both kinds of file.

## Several meetings or projects at once

- **Put several meetings in a project at once**: check them in the Meetings list, then "Project…",
  or use "Add meetings…" on a project page to search those without a project by title or date. A
  confidential project is confirmed first, with the number of meetings it makes confidential.
  Summaries already written are not redone: the message says so.

**Select several meetings or projects to share or delete them at once**: a checkbox on each row of
the Meetings and Projects lists, "Select all" for the rows shown (after search and filters), Escape
to clear. "Share…" saves one `.khairan` file per meeting (or per project, with its meetings), all in
one `.zip`: you choose once whether the transcripts go in, and may set one password for all the
files; confidential, planned or live meetings and confidential projects are left out and named
before the archive is written.

The recipient opens the `.zip` with Meetings → "Import" → "A Khairan file (.khairan, .zip)…": one
window lists every meeting or project it holds (those already there marked) and imports the new ones
in one click, the meetings into one project of their choice or none, each project into a new one or
the one it went to before. Merging stays a one-file action. Double-clicking a `.zip` opens your
system's archive tool; each `.khairan` file it holds also opens on its own.

"Delete…": one confirmation says how many will be deleted and names, with the reason, those left
out: a meeting being listened to or still to come; for projects, the same choice as for one (keep
their meetings, without a project, or delete them too), and a project with a meeting being listened
to is left out when its meetings would be deleted. Meetings go to the trash (below); projects, with
their context and documents, are deleted for good.

Same from the command line (`meetings delete` deletes for good):
`khairan export-selection --meetings <id>… | --projects <id>… --out <dir> [--transcript] [--password-file <file>]`,
`khairan import <file>.zip`, `khairan meetings delete <id>… [--yes]`.

## Trash, tags and people

- **A deleted meeting stays 30 days in the trash**: from its page, a right-click, a selection,
  "Recent" or with its project, with no question for a single one but an "Undo" in the message (a
  summary being written is dropped, and "Undo" asks for it again). "Trash" at the bottom of Meetings
  lists them with the day they were deleted and the days left: "Restore" (without its project if
  that one was deleted), "Delete permanently" and "Empty trash", which erase the transcript, the
  summary and the kept audio at once, for good. Nothing reads a meeting in the trash; the retention
  chosen in Settings keeps applying to it.
- **Tags**: give a meeting your own tags ("hiring", "to review"…) under its title, or add and remove
  one on every selected meeting with the tag button of the Meetings list's selection bar; tags
  already used are suggested while you type, and case does not make two tags. The Meetings list
  (Filters) and the Search page show only the meetings with a tag. Tags go in the note vault's
  `tags` header, in a meeting's `.khairan` file (importing it adds the sender's tags, which you can
  remove), and in `khairan mcp`'s `search_meetings` (a `tag` filter). Only you type them: the AI
  never proposes any. A confidential meeting keeps its tags on this computer and stays out of
  `khairan mcp` and the exports as before.
- **People**: a participant's name, under a meeting's title or on the Search page, opens their page:
  their meetings across projects (most recent first), the actions they still owe (late ones first)
  and the decisions of those meetings. It is gathered on this computer from the calendar guests, the
  named speakers and the action owners, with no AI call, no photo and no lookup elsewhere. The same
  name written another way ("L. Martin") is merged by hand with "Same person as another name…", and
  separated again in one click. Confidential meetings are listed there (the page stays on the
  computer); `khairan mcp` does not give this page.
