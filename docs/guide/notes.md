*[← README](../../README.md) · [Français](notes.fr.md)*

# Notes and Today

Notes come first. The home screen, "Today", starts with a field that adds a line to the note of the
day, then shows your day, your open actions and your recent notes. Notes are written in Markdown and
can cite meetings, extracts, people, projects, actions, decisions and other notes.

## Today

**Today**: Khairan opens on "Today" (first in the sidebar, then Notes, Meetings, Projects, Decisions
& actions, Live and Settings, ⌘1 to ⌘7). It lists the day's meetings, notes and calendar events in
time order, with a "now" line, a field to write straight away, five open actions (overdue first,
marked as such) and the recent notes. "New note" (⌘N) sits at the top of the sidebar, and "Recent"
there mixes the latest notes and meetings.

### The note of the day

**The note of the day**: beside the field, "Today’s note" (the choice at first) or "New note"; the
last choice is kept on this computer. With "Today’s note", Enter adds a line with its time at the
end of today's note and you stay on the home screen; the note is created with its first line, titled
with the date (you may rename it). Your [linked devices](sync.md) share this one note a day.

It is a note like any other (search, tags, project, confidentiality, history, export): what you
choose there applies to the whole note. In "The day", a card shows its last three lines and opens
it; a confidential one shows none. With "New note", Enter creates a separate note and opens it.

### The previous days

**The previous days**: in "Notes", the notes of the day are gathered behind one line, "Daily notes",
after the pinned notes, with their number and the last one's day; it opens by month, five days at
first, and stays as you left it. A search still finds them one by one, a filter counts the ones it
keeps, a pinned one sits with the pinned notes. Above an opened note of the day, arrows go to the
previous and next days that have one, with "Today" and "Previous days" (the last seven); moving
around creates nothing. The home screen has "Notes from previous days" once there are some.

**On a phone**, "Today" has a "Today’s note" card under "Write a note…": its last three lines, which open
it, and "Add a line", which takes one or several lines of text in a sheet. What you typed there is still
there if you close the sheet without adding it. In "Notes", "Daily notes" opens a page of the days, by
month; there are no arrows from one day to the next.

### Quick capture

**Quick capture** (⌃⌥C, Ctrl+Alt+C on Linux and Windows; « Write a note » in the menu bar panel): a
small window over the app you are in, with the same choice between "Today’s note" and "New note"
(its project and "Confidential"). ⌘↩ (Ctrl+Enter) saves and closes it, Enter is a new line; on
macOS the app you were in gets the focus back. Escape closes it and keeps the text, which is there
again next time. It stays open while you copy from another app; on macOS, if you go to another Space
or to a full-screen app, press ⌃⌥C again to bring it there. During a confidential meeting it starts
on a new confidential note. It never listens and never calls an AI.

### Dictating where the cursor is

On a Mac and on Windows, « Dictate here » writes what you say into the app in front: a mail, a chat, a
document. It is off until you pick its shortcut in Settings → Audio & transcription: for instance ⌥
twice on a Mac, Ctrl twice on Windows, keeping the key down. Hold it, speak, release: the text is
transcribed on your computer and typed where the cursor is. It is not the « Dictate here » button of a
note, which writes into that note.

- The text is typed, on one line: never a return nor a tab, so that nothing is sent or run.
- Nothing is typed into a password field, and that text is not kept. Some apps are protected all
  the time, for instance a terminal with « Secure Keyboard Entry » turned on: there too, nothing is
  typed and the text is not kept. Any other terminal, or a remote desktop, does not say when it asks
  for a password: the text is typed there.
- If the app in front (on Windows, the window) changed after you released the keys, or the text could
  not be inserted, it is kept as a dictated note and a notification says why.
- It is not kept in your notes otherwise, unless you turn on « Also keep a copy in the notes ».

On a Mac, Khairan must be allowed under Accessibility; the settings offer to open that screen. If an
app refuses typed keys, choose « Paste the text »: your clipboard is put back afterwards. During a
confidential meeting the text is typed all the same. macOS may ask you to let Khairan read the
clipboard, which it needs to put it back; if you refuse, the text is typed.

On Windows there is no permission to give, and the text is always typed. It goes to a dictated note
when the window in front was opened as an administrator, where Windows lets no other app write, or when
the app does not say what the field is, since it may be a password's. Neither Alt twice nor the Windows
key twice can be the shortcut: alone, Alt gives the keyboard to the menu of the app and the Windows key
opens the Start menu. With Shift, hold the left key: Windows offers its filter keys when the right one
stays down for eight seconds.

### Drafts, first start and sidebar

What you type in the field stays there as a draft, on this computer only, even when the window
closes or Khairan restarts, until Enter sends it; Escape clears it, and the toast's "Restore the
draft" brings it back. A draft is not a note yet: it has no "Confidential" switch.

While there is no note and no meeting yet, a card says where to start (see an example meeting, write
a note, listen to a meeting, import one, show your calendar), until you hide it. The example is an
invented meeting shown on the meeting page, read only, where each decision and action leads to what
was said; nothing of it is saved nor sent. The open actions and the recent notes only appear once
they hold something.

Nothing starts by itself: the screen never listens or calls the AI, and asks for the calendar
permission only if you click that card's button.

Collapsing the sidebar (`⌘\`, `Ctrl+\` on Linux and Windows, or the button) leaves a narrow icon rail
(search, new note, the sections, listening) instead of hiding it.

## Notes outside meetings

**Notes outside meetings**: the "Notes" section (second in the sidebar, after "Today") keeps what is
not a meeting: a title, a Markdown text saved as you type (and when you quit or restart Khairan) and
shown formatted in place (live preview), with a formatting bar (in a narrow panel, its less used
buttons wait in a "…" menu), ⌘B / ⌘I / ⌘K / ⌘E (Ctrl on Linux and Windows), lists that continue on
Enter (a second Enter leaves them) and nest with Tab (a numbered item under the one above it too;
Shift-Tab brings it back), ⌘↵ (Ctrl+Enter) to tick or untick the task of the current line, and a `/`
menu (not in code; its divider leaves a blank line under a line of text, which would otherwise
become a heading), your own tags (the same list as meetings), an optional project and a
"Confidential" switch. A note in a confidential project is confidential, and stays so if the project
is deleted, moved or made public.

Search, ⌘K (by title or text), the tag filter and project pages find them, and "Export as Markdown"
saves one as a file. A note's "⋯" menu copies it formatted for a mail, Teams or Slack ("Copy the
text") or as Markdown, and prints it or saves it as PDF; copying a selection in the editor gives
formatted text there and Markdown in a plain text field (past 100,000 characters, Markdown only). In
a copy or a print of the whole note, a reference leaves as what it names is called now (as typed in
a public note when it is confidential), an embedded extract with its sentences, an attached file as
its file name, and images are shown on paper only. A photo goes there without what the camera wrote in
its file, such as the place where it was taken.

Retention never deletes notes; "Delete everything" does. Your agent reads the non-confidential ones
through `khairan mcp` (`list_notes`, `get_note`).

### Notes taken in meetings

**Notes taken in meetings**: what you typed in "My notes" during or before a meeting also shows in
"Notes", one row per meeting, at its place in the order you chose: the meeting's title, when you
last wrote in them, the first line of your notes, the meeting's date ("Meeting of …") and its
project. The row is read-only: a click
opens the meeting on "My notes", and it cannot be selected, moved, pinned or deleted from this list.

"All notes" (the choice at every visit) can be narrowed to "Outside meetings" or "Taken in
meetings". A project keeps that project's meetings; a folder or a tag is about notes outside
meetings only. A search also finds the notes taken in meetings, under "Taken in meetings", after
the others: every word you type must be in the meeting's title or somewhere in your notes, and up
to 200 meetings are listed. When you come back to "Notes" after opening a meeting from a row, the
list is as you left it (search, filters, order, position), once. "Last edited" follows the last line written, "Date created" the meeting's date,
"Title" its title.

A confidential meeting shows its title and a lock only, and what was typed during an aside is
neither shown nor searched there. "Recent notes" on the home screen and the "Notes" tab of a project
list only the notes written outside meetings.

### Lists, saving and conflicts

Saving a note only redoes what changed, and the `[[` menu never reads note texts; the `@` menu reads
the people of your meetings once, then again only after something changed. The Notes list loads 50
notes at a time and a project's page 100, with "Show older notes"; a search shows the 200 best
matches. Lists show the start of each note as plain text, without its Markdown marks, the most
recently changed first, even across a clock change or a time zone.

A confidential note never shows its text in a list (Notes, a project's notes, Today, Recent): only
its title, or "Confidential note" when it has none; Search still shows the passage that matches what
you searched for.

A note is saved 400 ms after the last key; past 100,000 characters the wait grows, up to 1.5 s from
500,000. Typing without a pause still saves it every 5 seconds. Leaving the note still saves it at
once. When a save fails, the note says so ("Not saved", with "Try again"), keeps its text and tries
again on its own after 5 s, 15 s, then every minute; leaving it then asks first. A note's text is
limited to 1 MB: past 90% the note shows its size, and a note too long is not saved until it is
shortened. A note deleted elsewhere while it is open says so at once, saves nothing more, and can be
created again with the text it showed.

A change made elsewhere (another window, another `khairan serve` tab) is never written over without
asking: each note carries a revision, and a save made on an older one is refused. A change from
elsewhere shows at once in a field you are not editing, and in the field you are in when you leave
it or come back to the window; if you had already typed there, the note says "Changed elsewhere ·
what you wrote is not saved", stops saving, keeps your text and offers "Keep my version" (written
over the other one) or "Take the other version" (asks first: your text is then lost). Leaving the
note then asks first. A change elsewhere of only its tags, project or confidentiality never asks. Nor
does a line only added to the note elsewhere, such as a line of the note of the day while that note is
open: it shows under what you are typing, and both are saved.

In a very large note, formatting past about 20,000 characters of one paragraph shows as plain text,
while references still show as chips.

### Tables and code blocks

A Markdown table shows as a table (header, cells, alignment), and as Markdown while the cursor is in
it; a click in a cell edits that cell.

A code block that names its language (` ```rust `, ` ```ts `, ` ```python `, ` ```json `,
` ```bash `, ` ```sql `… about 40 languages) is coloured, in colours that suit the light and dark
appearances, and a "Copy" button on its first line copies its code. A language's colouring is loaded
from the app the first time a note uses it: nothing is downloaded, nothing in the block is run, and
the note's text and its exports stay as written. A block without a language, in an unknown one or
longer than 50,000 characters stays in one colour.

### Citing other content

A note can cite other content: type `[[` to cite a note, or `@` to cite a meeting, an extract, a
person, a project, an action or a decision, and pick it from the menu (filter by kind with Alt-← /
Alt-→). The menu finds old content as well as recent: it looks at every meeting, extract, action and
decision, however many you have. The reference shows as a chip with the target's current title (a
very long one, such as an action's text, cut to 240 characters), and a click opens it (⌘-click or
Ctrl-click edits it instead). `[[` also creates a note on the fly when none matches, and cites it
even if you leave the page before it exists. A target that was deleted stays in the text, struck
through, and a new meeting, planned or imported, never takes its address. "Update titles" in the
note's menu rewrites the labels to the current titles; nothing else ever rewrites them.

A checkbox whose line starts with an action is that action's to-do: it shows whether the action is
done, wherever you ticked it, and ticking it in the note does the action. Exports, copies and
`khairan mcp` write that status; the files of a linked folder keep the text as written. In the `/`
menu, "Actions of the meeting…" and "My open actions" insert such lists.

The other checkboxes of your notes are listed in « Decisions & actions », under the actions, in
"To tick in your notes": by note, the most recently changed first. Ticking one there ticks it in
the note, with « Undo »; clicking its words opens the note at that line. The status and project
filters apply; choosing a person or a date hides the group, since a box has neither. Boxes without
words, boxes in code blocks and boxes that start with an action (already listed above) are left
out, as are the boxes written in a meeting's notes. The boxes of confidential notes are not shown
there, and a line says so. The home screen does not list them.

"Cited in" lists the notes that cite what you are looking at, most recently changed first, with the
line that cites it: at the bottom of a note, under a meeting's summary (notes citing the meeting,
its actions, decisions or extracts), on a person's page (under every spelling merged into them) and
in a project's "Notes and extracts" tab; each extract of a meeting shows how many notes cite it. A confidential
note is listed by its title only. The list stays on this computer: neither `khairan mcp` nor the
agent sees it.

### Importing notes

Existing notes can be imported from `.md`, `.markdown` or `.txt` files, folders (Obsidian vaults,
Apple Notes Markdown exports, Bear, Notion or Joplin exports) or `.zip` archives with the "Import
notes…" button at the top of the notes list: titles, dates, tags, folders, links between imported notes and
referenced attachments are preserved, previewed before writing anything, and re-importing the same
files creates no duplicates (a modified file is imported as a new note, and a file whose note is in
the Trash is imported again). The notes go wherever you choose in the same tree of projects and
folders as the sidebar: "No project", a project's root or any folder, its sub-folders recreated
below it (preselected to the folder or project the list shows, or use "Import notes here…" in the
folder tree's menu). A folder import reads at most 512 MB, as a `.zip`. Everything runs locally with
no AI calls.

#### On a phone

In the phone app, **Settings → Import notes** (or "Import notes…" on an empty list) brings in text
and Markdown files, one or several, and `.zip` archives of them. The app shows how many notes are
new, how many are already there and which files it cannot read, then asks where they go and whether
they are confidential. Nothing leaves the phone.

- **Apple Notes** (iOS 26 or later): open a note, tap the Share button, then "Export as Markdown"
  ([Apple's instructions](https://support.apple.com/guide/iphone/export-or-print-notes-iphdf551cfa2/ios)).
  If you get a folder, compress it in Files and choose the `.zip`.
- **Samsung Notes**: open a note, tap More options, then "Save as file", and choose a text file
  ([Samsung's instructions](https://www.samsung.com/us/support/answer/ANS10001384/)). The pictures
  and the handwriting do not come with it.

The dates of the files are kept. If Khairan is closed during an import, the notes already in stay:
choose the same files again to get the rest, without duplicates. Word files are not read yet.

### Sharing from another app to a phone

In another app (a page, a photo, a message, a file), tap **Share** and choose **Khairan**: it becomes one note, whatever
you share, up to 20 things. A page of a browser keeps its title, its link and the text you selected; images and files are
in the note (20 MB a file at most). Nothing else happens: no AI call, no recording, nothing sent. What cannot be kept is
said.

- **Android**: Khairan opens and shows the note. With « Lock Khairan » on, the note is made once you have unlocked.
- **iPhone**: a small sheet shows what will be kept, with a field for a title. The note is in Khairan the next time you
  open it.

Text files (`.md`, `.txt`) and `.zip` archives shared on their own open **Import notes**, the files already given: this is
how a note leaves Apple Notes or Samsung Notes.

### Exporting from a phone

The phone app (in development) can put your notes in a file: **Settings → Export my notes**. Without
a computer linked, **your notes are only on your phone**: Android copies nothing of Khairan to its
cloud nor to a new phone, and an iPhone leaves them out of its backups. This export is then the only
way to get them out. Make one from time to time, and before changing phones.

The `.zip` file holds your notes, with their images and attached files, in their folders (a project
becomes a folder), and your finished meetings (summary and transcript). Asides and what is in the
Trash are never in it. Confidential notes and meetings are left out, and the screen says how many,
unless you tick "Include what is confidential"; whoever gets the file can then read them. Save it in
Files or send it: the copy Khairan made is deleted afterwards.

"Import notes", on a computer or [on a phone](#on-a-phone), reads it back: notes, folders, tags, dates, images and files, and what
was confidential stays so (update Khairan on the computer first: an older version imports it as
ordinary notes, so tick the confidential box of the import there). Meetings come back as notes, in a
folder "Meetings", without their recording or their actions. A very large history makes several
files: import them one by one on a computer, choose them all at once on a phone (1 GB at most).

### Syncing with a folder

A project or a note folder can instead be kept in sync with a folder on disk, such as an Obsidian
vault: "Sync with a folder…" in the folder tree's menu, or "Keep in sync with this folder" when
importing a folder (a note folder named after it is then created at the destination). Each note
becomes a Markdown file of that folder (`/home/demo/Vault/Plans/Budget.md` for the note "Budget" of
the folder "Plans") and each Markdown file of the folder becomes a note; a note saved in Khairan
rewrites its file a few seconds later, and changes made in the folder (in another editor, after a
`git pull`) are picked up within seconds while Khairan runs, and at its next start for those made
while it was closed. Khairan never runs git: when the folder is in a git repository, the dialog
warns that notes written there may be published by your own tools.

Confidential notes are never written to the folder (a note made confidential has its file removed,
though a git history or a backup may keep earlier versions), and a confidential project cannot be
synced (one made confidential pauses its link). A note changed on both sides keeps both versions
(the folder's becomes a note "… (conflict <date>)"), a file deleted from the folder sends its note
to the 30-day Trash, and a note trashed in Khairan removes its file (into the vault's `.trash/` when
there is one). When many files disappear at once (more than 20 and more than a fifth of them: a
drive unplugged, a `git checkout`), syncing pauses and trashes nothing until you choose "Resume"
(files written again from the notes) or "Move to Trash" (their notes). When the folder is missing (a
drive not mounted), syncing pauses too and resumes by itself once it is back. The tree marks synced
rows with their state, and Settings → Sync lists every link with "Unlink" (notes and files
both stay). Each file gets a `khairan_id` line in its front matter, its other properties kept as
written; hidden files, and files of other kinds that Khairan did not write, are never changed. When
another of your linked computers already keeps that folder up to date, this one leaves it to that one:
see [The same Markdown folder on two computers](sync.md#the-same-markdown-folder-on-two-computers).

An image or a file of the folder that a note embeds (`![[plan.png]]`, `![](../../Images/plan.png)`) shows
in the note and becomes one of its attachments, 20 MB at most, updated when the file changes. The
other way round, a file you attach in Khairan is copied to the folder (next to the vault's other
images, else in `attachments/`), and the note's file points to it, so Obsidian shows it too; the
copy goes when you delete the attachment or make the note confidential.

In a synced note, an Obsidian link (`[[Budget]]`, `[[Plans/Budget|the budget]]`) opens the note of
the same folder it names and counts under "Cited in"; it stays as typed in the file, and stays plain
text when no note, or several, have that name. The `[[` menu writes one when you pick a note of the
same folder, so Obsidian follows it too. Rename or move a note in Khairan, and the links of the
folder's other notes take its new name a few seconds later; when more than 10 notes would change,
Khairan asks first.

### AI menu, find and outline

The **AI** button of a note opens one menu. **Rewrite**, always on the whole note, fixes punctuation,
capital letters and typing or dictation mistakes. The other actions work on the selection, or on the
whole note: fix the spelling, clarify, shorten, expand, structure or translate the text (reviewed as
raw Markdown tracked changes, accepted or rejected hunk by hunk), suggest verified links to your
public meetings, notes, projects and people, or extract to-do items as a checklist. Nothing is written
until you validate it, and one Undo reverts it.

The menu says which AI will read the note, and whether the text leaves your computer. A confidential
note is only ever read by the local AI, for **Rewrite**. An action that is not available stays in the
menu, greyed, with the reason.

Inside a note, **⌘F / Ctrl+F** opens Find & Replace (**⌥⌘F / Ctrl+H** with the replace field;
searching labels without ever rewriting `steno:` reference addresses, skipping a replacement that
would break a link, one Undo for "Replace all", and opening a note from global Search jumps straight
to the first match); an **Outline** side list jumps between headings (hidden when there are none),
and the footer shows the word and character count (for the selection when text is selected).

### Pinning, sorting and the Trash

Notes can be **pinned** at the top of the Notes list and of their project's "Notes and extracts" tab (local
presentation only, never sent to MCP), **sorted** by last edited, creation date or title (choice
remembered on this computer), and **duplicated** (keeping text, tags, project, confidentiality and
attachments). Deleted notes move to a **30-day Trash** at the bottom of Notes (with an Undo toast —
an empty note is simply deleted, with nothing to undo —, Restore, Delete permanently and Empty
trash) before being permanently erased automatically.

### History and templates

Each note keeps a **history** of its text (`⋯` menu → **History**): Khairan keeps a version every 10
minutes while you write, at once when you delete a long passage, and always before the AI or a
restoration replaces the text. Pick a version to see what would change, then **Restore this
version** (the text only: the title, tags and project stay as they are; the text it replaces joins
the history). 50 versions a note, for 90 days at most; **Delete the history** erases them.

A note you write again and again can be kept as a **template** (`⋯` menu → **Save as template…**:
its text, tags and project). Start a note from one with the arrow next to **New note**, or insert
one while writing with `/` → **Template…**; `{date}`, `{time}` and `{title}` are filled in. Three
are provided (one-to-one, weekly review, reading note). A template of a confidential note gives
confidential notes only; attached files stay with their note. Templates stay on this computer.

### Folders and several notes at once

Notes are filed in **folders**: under "Notes" in the sidebar, one tree holds your projects and "No
project", each with nested folders you create, rename, move (drag and drop, or "Move…") and delete
(its notes go to the Trash). A note is in one place: move it from the list (drag it onto a folder,
or right-click → "Move to…") or from its editor. Choosing a folder shows its notes and those of its
sub-folders, and "New note" there files the new note in that folder (or at that project's root). A
folder has no confidentiality of its own: a note moved into a confidential project becomes
confidential and stays so, and the tree is keyboard friendly (arrows, Enter, F2 to rename, Delete).

**Several notes at once**: ⌘-click (Ctrl-click on Linux and Windows) adds or removes a note, ⇧-click
selects a range, ⌘A / Ctrl+A every note shown in the list, Esc clears; the "Select notes" button in
the list shows a checkbox on each row. A bar then moves them all to the Trash (after a confirmation
that says how many) or into a folder or project ("Move…"), in one go.

**Right-click** a note to open, select, rename, pin, duplicate, move, attach to a planned meeting or
delete it, without opening it first. On one of several selected notes, it acts on the whole
selection. On a folder of the tree or the title of a meeting's extract, it opens the same menu as
its `⋯` button. **Meetings** (rename, change project, tags, confidentiality, delete) and
**projects** (rename, archive, export, delete) have theirs in their lists, with the same rule for a
selection, and so do the "Recent" items of the sidebar.
