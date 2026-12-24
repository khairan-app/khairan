<p align="center"><img src="app/src-tauri/icons/128x128.png" width="96" alt=""></p>

# Khairan

*English · [Français](README.fr.md)*

<!-- until-2.0.0: the 2.0.0 release PR removes this block (RELEASING.md) -->
> **Khairan 2.0.0 is not published yet.** This page describes it; the latest release is still
> **Sténo 1.2.1**. The [install command](#installation) below installs that one: the app is called
> Sténo (`Steno.app` on a Mac) and its command is `steno`, so run `steno doctor` where this page says
> `khairan doctor`. It has no `.dmg`, and on a Mac it is not notarized: the installer signs it on
> your computer. Read the
> [README of Sténo 1.2.1](https://github.com/khairan-app/khairan/blob/v1.2.1/README.md).
<!-- /until-2.0.0 -->

**Your notes and your meetings in one place, on your own computer.**

Khairan keeps your notes, transcribes your meetings and writes sourced summaries of them;
everything stays on your Mac or Linux computer (Debian, Ubuntu).

Notes come first. The home screen, "Today", starts with a field that adds a line to the note of the
day, then shows your day, your open actions and your recent notes. Notes are written in Markdown and can cite meetings,
extracts, people, projects, actions, decisions and other notes. When you start listening during a
call (Teams, Slack, Zoom, Webex, Discord, FaceTime, Google Meet…) or an in-person meeting, Khairan
transcribes it, and the meeting page reads as one document, with the transcript in a side panel.
Each decision and action of a summary points at the sentences it comes from. Khairan also answers your
spoken questions by searching your code, Jira, Confluence or Datadog. It uses the AI agent you
already have (Claude Code, Codex, Gemini CLI, OpenCode…), with your own subscription, or a local
model that works offline. Audio and transcription never leave your computer, and **Khairan never
publishes anything**: it reads, you publish.

*One-minute tour:*

https://github.com/user-attachments/assets/9541ed06-d9bd-410f-96b4-951504dd28b7

![Today, the home screen](docs/screenshots/en/today-light.png)

![A meeting page and its summary](docs/screenshots/en/meeting-summary-light.png)

## Where does my data go?

| What | Where |
|---|---|
| Audio capture and transcription | On your computer, always. |
| Meetings, summaries, search, backups | On your computer (SQLite). No Khairan server, no account, no telemetry. |
| Summary, spoken questions, links with your code and tools | The AI agent you choose: your agent CLI (Claude Code, Codex, Gemini CLI…), which sends text to its vendor under its terms, or the **local AI**, which sends nothing. Only text, never audio. |
| Confidential meetings and asides | Khairan never sends them to an AI that leaves your computer (agents that can read your disk: see [Privacy](#privacy)). |

Recording a meeting may require the participants' consent, depending on your country: Khairan
offers a message to paste into the call chat. Details in [Privacy](#privacy) and
[`SECURITY.md`](SECURITY.md).

## Features

- **Manual listening**: nothing is recorded without your action. When a call starts in a
  video-conferencing app, Khairan offers to listen; you start from the menu bar, ⌃⌥S (Ctrl+Alt+S
  on Linux) or the window. Stop with one click, the shortcut, or your voice ("*Hey Khairan, stop
  listening*"): listening ends at once. Khairan then offers to add context and documents, and to
  write the summary now or later; its window comes to the front when you stopped from elsewhere
  (menu bar, island, shortcut, voice). It can be turned off, and a confidential meeting does not
  show it. Stopped by mistake? "Resume listening", in that window or on the meeting's page, goes
  on with the same meeting, for 15 minutes after the stop and as long as no other one started.
  When the call a meeting started from ends, Khairan says so once, if the call does not come
  back within 30 seconds: a notification and the Live screen (and the island) say that the call
  has ended and that listening goes on, with a "Stop listening" button. Nothing stops by itself.
  While listening is paused, the message is hidden. Settings → Audio turns this notice off.
- **Live transcription** on your computer, with your voice ("Me", microphone) kept apart from
  the others' (audio of the call app). Pause, mute the mic in Khairan, delete a sentence, filter
  out sentences hallucinated from noise. Your vocabulary fixes the spelling of service, team and
  product names, and spelled-out acronyms are written as such ("p d f" → "PDF", "plan b" → "plan B").
- **Island** (macOS): while listening, a small black island at the top centre of the screen,
  merged with the camera notch (a pill below the menu bar on screens without one), shows that
  Khairan is listening and for how long. On hover: the latest
  sentences (a click opens the live transcript), Stop and Ask Khairan. Hidden while the Khairan window is in front, never any text during
  an aside or a confidential meeting; it can be turned off in Settings → Audio.
- **In-person meetings**: everything goes through the computer's microphone; speakers are told
  apart at the end of the meeting.
- **End-of-meeting re-transcription** with a more accurate model and a fixed language (the
  interface language by default): no more French/English mix from the live pass.
- **Speakers**: identified at the end of the meeting ("Speaker 1, 2…"), and renamable.
- **A meeting page that is one document**: your notes, the summary, the extracts and the requests
  follow one another on a single page (once the meeting has a summary, it comes first, with your
  notes folded right below), and the transcript opens in a side panel (beside the page,
  or over it when narrow) from a note's time or from a summary source, at the right sentence. Past
  two screens, a row of links to its parts stays at the top and shows where you are.
- **Speaking time** (transcript panel): each speaker's share and the total, worked out on your
  computer from the sentences' times. Until the speakers are told apart at the end of the meeting:
  you against the others. Asides, echoes and silences do not count; when two people talk at once,
  that moment is split between them. It follows a renamed speaker, a deleted sentence and the
  re-transcription; no AI call, nothing sent anywhere, shown for confidential meetings too, and not
  in the summary, the exports or `khairan mcp`.
- **Correct a sentence by hand** once the meeting is over (transcript panel, pencil): search, exports,
  `.khairan` files and a new summary read the correction; the transcribed text can be restored, the
  end-of-meeting re-transcription never undoes it, and the word you fixed can be added to the
  vocabulary in one click.
- **Edit the summary by hand** (Summary section, « Modify »): your text is saved as a new version, and the
  agent's versions stay in the history; « Restore this version » makes an earlier one current again, as
  a copy. Exports, the copy for chat and mail, `.khairan` files and `khairan mcp` read the edited text.
  « Regenerate » asks before it replaces your edits. Editing this text does not change the decisions and
  actions tables: they are corrected on their own, see below.
- **Translate the summary** (Summary section, "Translate…"): the summary in French, English,
  Spanish, German, Italian, Portuguese or Dutch, written on request by the agent that writes your
  summaries, without any tool. The original never changes: a switch shows one or the other, the
  translation is read-only and marked when the summary has changed since, and copying, PDF,
  Markdown and Word take what is on screen. A confidential meeting is translated by the local AI
  only (its translations have not been measured yet). The transcript and subtitles are not
  translated.
- **Correct an action or a decision** where it is shown (pencil): an action's text, owner and due date,
  a decision's text, on the Summary tab, in « Decisions & actions », on a project and on a person.
  An action that was never agreed can be removed, and brought back from the message that follows. What
  you correct stays when the summary is written again, and a removed action does not come back. No AI
  is called, so it works on a confidential meeting; exports, `.khairan` files and `khairan mcp` show
  the corrected version.
- **Tick an action off** on the home screen, « Decisions & actions », a project or a person: a message
  says so, and its « Undo » puts the action back where it was.
- **Import a recording**: an audio or video file (WAV, MP3, M4A/AAC, MP4/MOV, OGG/Opus, FLAC…)
  becomes a meeting: "Import" → "An audio or video recording…" in the Meetings window, or drop the file on it, or
  `khairan import <file>`. Title, date, project, confidentiality and context are asked first;
  transcription runs on your computer in the project's language (otherwise the settings'), with
  speakers told apart, and can be cancelled. Not while a meeting is being listened to: import
  once listening has stopped. Starting to listen cancels an import in progress (a live meeting
  cannot be redone, an import can): Khairan says so, and you start it again after the meeting. The file is neither copied nor changed, and no summary is written
  until you ask. On Linux, Opus and a few other codecs need `ffmpeg` (`sudo apt install ffmpeg`;
  the package does not install it). On macOS, FLAC in Ogg and WebM/Matroska are not supported.
- **Import a transcript** made by another tool: WebVTT (`.vtt`), SubRip (`.srt`), text (`.txt`,
  one `Name: sentence` per line, times optional) or Markdown (`.md`, kept as the meeting's notes; a
  « Transcript » section in it is read as the transcript). "Import" → "A transcript…" in the Meetings
  window, or drop the file on it, or `khairan import <file>`. Speakers keep their names, `Me` is you;
  the meeting has no audio. A Markdown file whose front matter gives an `id` is imported only once.
  No summary is written until you ask.
- **Import many transcripts at once, or your Granola history** (experimental): a folder of
  transcript files (sub-folders included), such as the Markdown files Granola export tools write,
  or the CSV file Granola sends from Settings → Profile → "Generate CSV" (title, date, attendees,
  your notes and Granola's summary as the meeting's notes, the transcript when the export has it).
  "Import" → "A folder of transcripts or a Granola export…" in the Meetings window lists what was found and lets you pick, or drop the
  `.csv` on the window, or `khairan import <folder or export.csv>`. Notes already imported are
  recognised by their Granola id and skipped. Khairan does not read Granola's own files (encrypted) and
  does not connect to its service: only what you exported, on your computer.
- **Play a meeting back** (optional, off by default): turn on "Keep the meeting audio" before or
  while listening (or for every new meeting in Settings → Privacy), then click a sentence of the
  transcript to hear it: play/pause, ±5 s, speed. One compact track (your mic and the call mixed,
  about 11 MB per hour), asides cut out, kept on this computer only: never in an export, a
  `.khairan` file, the MCP server or a summary, and never for a confidential meeting. "Delete the
  audio" on the meeting's page; it also goes with the meeting (once that one leaves the trash) and
  with the transcript retention.
  Sentences received in a merged `.khairan` file have no audio. Tell the participants the meeting
  is recorded.
- **Voice commands**: "*Hey Khairan, search Datadog errors on ms-booking since yesterday*",
  recognized even mid-sentence, in French or English, or as an aside (hold ⌃⌥Space; on Linux,
  Ctrl+Alt+Space toggles). Short answer as a notification, full sourced answer in the app.
  With Claude Code, the agent can rely on **your skills** (Jira, Datadog, code…), always
  read-only.
- **Summary**: decisions, actions (who / what / when), open questions, technical points, your
  notes. Asides never appear in it.
- **Notepad during the meeting**: type notes on the Live screen while Khairan listens (or in the
  island on macOS). Each line is placed on the transcript's timeline and saved as you type;
  "Mark this moment" (⌘⇧M on the Live screen, ⌃⌥M anywhere) adds a line without typing; on the
  Live screen the cursor goes to it, so what you type next is its label (unless you are typing in
  another field). The summary follows your headings and lists, gives your notes more weight and quotes the passage
  each one relates to under "My notes". Notes typed during an aside stay out of it. They are
  in the Markdown and PDF exports, `.khairan` files (with the transcript) and search.
- **Local AI for summaries and note rewrites** (optional, supported in 1.0; the measurements are in
  [`docs/local-model.md`](docs/local-model.md)): a model that runs on your computer writes the
  summaries, translates them and rewrites notes on request ("Rewrite" button, confidential notes included), offline
  and without a subscription. A note too long for it is refused with a message, never rewritten in
  part. Settings → AI agent → Local AI lists
  a catalogue of models (fast, balanced, best quality) with their download size, the memory
  they need, their languages and license, and which ones this computer can run with an
  estimated time per meeting. The model recommended for this computer comes first: one
  Khairan has tested, when this computer can run it, since a measured model is better advice than an
  untried one. A model not tested yet is marked as such; download the one you want (nothing is downloaded at install
  time), delete it any time. It only writes and translates summaries and rewrites notes: as the default agent, questions,
  the check against the code and tools, action checks, project status and meeting preparation are greyed out (choose an
  AI agent for "Searches" and "Notes" to keep them). It runs after the meeting, at a lower
  priority than transcription.
- **Context and documents**: free text and attached documents (PDF, Excel, CSV, Word,
  Markdown…; not encrypted PDFs) to steer the summary; an "⚠️ Important changes" section flags
  whatever contradicts the context. The summary is written when you ask for it. Settings →
  Summaries can write it on its own instead, immediately or after a delay that leaves time to
  add them.
- **Meeting preparation**: upcoming meetings (planned in Khairan or read from the calendar:
  macOS Calendar; on Linux, GNOME Calendar / Evolution, Google or Microsoft 365 online
  accounts, or `.ics` files and URLs), invited participants to name the speakers, and
  AI-guided preparation (a few questions, then a written context). Starting to listen at the
  planned time picks up the prepared meeting.
- **Notes before a meeting**: write what you want to say, ask or check on the page of a planned
  meeting ("Prepare" on Today or in Meetings opens straight on them). When listening starts, they
  are the first lines of its notepad, marked "before", and the summary says what came of each one.
  A meeting you never listen to keeps them. "Attach to a planned meeting…", in the menu of a note,
  cites that note at the top. Writing notes never starts listening.
- **Points to raise**: a check box (`- [ ] …`) in those notes is a point to raise, with the lines
  indented under it as its details. Tick it during the meeting, and the live page counts them. The summary says which ones were covered, in a "Points
  to raise" card you can correct, and "Carry over" moves those left to a coming meeting, on your
  click only. The card stays in Khairan: it is not in the summary's text, exports or shared files.
- **Projects**: group meetings by hand (a weekly committee, a client follow-up…) and find their
  meetings, summaries, pending actions and decisions in one place. Each project has a base
  context (text and reference documents) and a summary format used for each of its meetings;
  pick the project when you start listening (Khairan preselects the likely one; menu bar panel and
  ⌘K too) or later, and filter meetings and actions by project.
  Recurring meetings already in your history are suggested as projects, to review before anything
  is attached. A project can set its meetings' language (an English-speaking client, for
  example): transcription, re-transcription and summary. Each summary of a project starts with
  "Since last time": what happened to the actions and questions the previous meetings left open
  (an action restated in the meeting is not duplicated). Regenerating a summary keeps your
  progress on its actions: the ones ticked done (even reworded), the ones you noted while listening,
  and a due date a later meeting moved. A project can also narrow Khairan's
  settings for its meetings: readable folders and connectors, check against the code and tools, a shorter transcript
  retention, or make them all confidential. It can also use another agent, model or reasoning
  level per use (searches, summary, notes). A project can be exported as a TOML template and
  imported on another computer or by a teammate (no repositories, connectors or documents; the
  import never changes which agent is used), and a whole project can be exported as one Markdown document
  (context, status, actions, decisions and every summary). Two projects can be merged into one (a confidential one only into
  another confidential one), and Search can be limited to
  one project (the question to the AI too). While listening in a project's meeting, "*Hey Khairan,
  where are we on the slot lock action?*" answers from the project's open actions (with the
  agent's checks), standing decisions and status.
  The agent can check a project's pending actions, read-only, in its repositories and
  connectors: for each one it suggests a status with its evidence (a merged change, a closed
  ticket…), and you confirm or dismiss it. Khairan never closes an action by itself.
  On request, the agent also writes a project status (where it stands, points of attention,
  next steps), kept up to date after each new summary and forgotten when one of its meetings is
  made confidential, deleted (moved to the trash included) or moved (until the next summary). That meeting's open actions and
  decisions are no longer sent either; what the saved summaries of other meetings already say stays
  in them unless you regenerate them, and a due date it gave to another meeting's action stays too. The agent may also suggest an update of the base
  context, which only applies if you accept it. When a meeting takes a decision that replaces an
  earlier one of the project, the summary says so and the old decision shows as replaced (you
  can say it still stands). A recurring calendar meeting's series can be linked to a project:
  its next occurrences join it on their own. While a project has no meeting, its page offers the
  next steps: start listening, add meetings, write a note, or prepare its base context with
  a few optional questions (goal, people, deadlines, vocabulary, points of attention). Before a meeting, the project page
  and the preparation of a planned meeting show a brief: open actions (overdue first, with the
  agent's checks), what the last meeting decided and the questions it left open. When listening
  starts in a project's meeting, a notification reminds you of its overdue actions. The project
  page also takes questions to the AI about its meetings only ("what did we decide about the
  export?").
- **Output formats**: standard, daily, client meeting, workshop, decision meeting, summary
  email, Slack/Teams message, and your own formats saved on your computer, written by hand or
  derived from a summary you like. A recurring meeting reuses the format chosen last time.
- **Check against the code and tools** ("correlation" in the code; off, on demand or automatic):
  the summary is cross-checked against your repositories and connectors.
- **AI quota used up**: when your plan's limit is reached, the summary (and the check against the code and tools, project
  status, action check) is not lost: it waits, still "in preparation", and is tried again on its
  own at the reset time the agent gives (else after 15 min, 30 min, 1 h, then every 2 h), with a
  clear notification and "Try again now" on the meeting page. A question asked during a meeting
  fails at once with a clear message. The transcript stays on your computer, and nothing is sent to
  another agent behind your back: the meeting page offers "Use Codex for this summary" among your
  other installed agents (this time only), and Settings → AI agent → "Backup agent when the quota
  is used up" (off by default) hands such jobs to the agent you pick. Never for a confidential
  meeting or project, and always under the same read-only policy.
- **AI agent missing**: when the agent chosen for summaries is not installed, the transcript is
  kept and the meeting page offers Settings → AI agent, your other installed agents for this
  summary, or the local AI. Nothing is sent to another agent without your click.
- **Exports**: formatted copy for Teams/Slack/email, Markdown, PDF, a Word file (`.docx`: the
  summary, actions as a table, your notes, no transcript) that a colleague can edit, `.txt`
  transcript, `.srt` / `.vtt` subtitles, and a `.khairan` file for another Khairan user (below).
- **Extracts**: keep just the important moment of a meeting. In the transcript, "Choose a
  passage" puts a checkbox on each sentence (Space ticks one, Shift+Space every sentence since the
  last one ticked, Escape leaves); type an optional title or comment and "Save as an extract". A
  marked moment of the notepad becomes one too (its button in the Notes section: the sentences said
  30 s before and after it, its label as the title). Asides can never be chosen. Extracts are
  listed in the meeting's "Extracts" section and in the project's "Extracts" tab, and Search finds
  them by title.
  Each one can be copied or saved as text with its context line ("Weekly committee, 12 March 2026,
  10:42–10:44"), as Markdown, or as a `.khairan` file (a short meeting holding only its sentences,
  optionally protected by a password; the recipient opens it like any meeting file), renamed or
  deleted. When the meeting's audio is kept on this computer, "Export the audio…" also saves the
  passage as a short audio file (`.m4a` on macOS, `.ogg` on Linux), only when you ask and where
  you choose: asides are never in it, and it is never put in the `.khairan` file. An extract points
  at its sentences rather than copying them: a retranscribed sentence
  or a renamed speaker shows in it. Deleting a meeting hides its extracts with it until it leaves the trash; making it
  confidential deletes them, and a confidential meeting has none. Nothing is sent anywhere: you pass the text or
  the file on yourself.
- **Chapters and suggested extracts**: the summary also splits the meeting into topics, with no
  extra AI call (same agent, same policy). The transcript then shows a short table of contents and
  a heading at each chapter; a click jumps to it, and plays from there when the audio is kept.
  Chapters are in the Markdown and PDF exports of the transcript and in `.khairan` files, follow the
  summary (written again: new chapters; edited by hand: the same ones), and a chapter whose sentence
  is deleted is gone. The summary also suggests extracts for the moments behind its decisions and
  actions: "Keep" saves one as an extract, "Dismiss" drops it, and nothing becomes an extract
  without you. Asides are never in a chapter or a suggestion. A confidential meeting gets chapters
  only from the local AI, and never a suggested extract.
- **Sourced summaries**: each decision and action of a summary points at the sentences it comes
  from, with no extra AI call. In the Summary section, ▶ plays them when the audio is kept and "Show in
  the transcript" opens the transcript at them, highlighted; the Decisions & actions and project
  pages link to them too. A decision gets them only when its line is the summary's own wording;
  editing the summary by hand keeps them, writing it again replaces them.
- **Share a meeting with another Khairan user**: in a meeting's export menu, "Share as a Khairan
  file…" asks whether the transcript goes in, then saves a `.khairan` file (summary with its https
  links to code and tools, decisions, actions with their checks, participants' names and, when
  asked, the transcript without asides). Optionally, "Protect with a password" encrypts the file
  (8 characters at least; it cannot be recovered: give it to the recipient another way than the
  file). The recipient double-clicks it (macOS and Linux, also
  while Khairan is running) or uses Meetings → "Import" → "A Khairan file…" (and types the password of a
  protected file): a window shows what it holds
  (title, date, sender's name as they typed it, counts, transcript or not) and offers a new meeting
  (project, confidential or not) or "Merge with an existing meeting": your meeting at the same time
  is preselected, or you pick one of your recent meetings (search by title). A merge puts both
  transcripts together in time order without the sentences heard on both sides (yours are kept),
  adds the decisions, actions and links you do not have yet, removes nothing, keeps your meeting's
  title, project and confidentiality, then writes a new summary as "Regenerate" does (only with the
  local AI for a confidential meeting). Nothing is written before "Import" or "Merge". A file already
  imported or merged opens its meeting; a newer export of it offers the update (for a merged file:
  only its new content is added). Same from the command line: `khairan
  export <id> --format khairan [--transcript] [--password-file <file>]`, `khairan import <file>.khairan
  [--update] [--merge-into <meeting id>] [--password-file <file>]` (the password on the file's first
  line, never on the command line); a `.steno` file from Sténo 1.x opens and imports the same way, a double-click included. Never a confidential meeting; nothing is sent anywhere, you pass
  the file on yourself.
- **Share a whole project**: on a project's page, "Share the project (Khairan file)…" saves one
  `.khairan` file with the project's template (base context, format, language, settings; no
  repositories, connectors or documents) and its meetings as above, transcripts included when
  asked, optionally protected by a password. Confidential meetings are left out and named before
  the file is written; a confidential project cannot be shared. The recipient opens it like a
  meeting file: a window shows the project, its meetings (those already there marked), the sender,
  and lets them create a new project (its template never widens their own settings) or add the
  meetings to an existing one, confidential or not. A meeting already there is not duplicated; a
  newer export of it is offered as an update; a second file of the same project goes to the
  project it went to the first time. A project file goes into a new or an existing project; its
  meetings are not merged one by one into existing meetings (only a meeting file is). Command line:
  `khairan export-project <id> [--transcript] [--password-file <file>] [--out <dir>]`, and `khairan
  import` for both kinds of file.
- **Put several meetings in a project at once**: check them in the Meetings list, then "Project…",
  or use "Add meetings…" on a project page to search those without a project by title or date. A
  confidential project is confirmed first, with the number of meetings it makes confidential.
  Summaries already written are not redone: the message says so.
- **Select several meetings or projects to share or delete them at once**: a checkbox on each row
  of the Meetings and Projects lists, "Select all" for the rows shown (after search and filters),
  Escape to clear. "Share…" saves one `.khairan` file per meeting (or per project, with its
  meetings), all in one `.zip`: you choose once whether the transcripts go in, and may set one
  password for all the files; confidential, planned or live meetings and confidential projects are
  left out and named before the archive is written. The recipient opens the `.zip` with Meetings →
  "Import" → "A Khairan file…": one window lists every meeting or project it holds (those already there
  marked) and imports the new ones in one click, the meetings into one project of their choice or
  none, each project into a new one or the one it went to before. Merging stays a one-file action.
  Double-clicking a `.zip` opens your system's archive tool; each `.khairan` file it holds also opens
  on its own. "Delete…": one confirmation says how many will be deleted and names, with the
  reason, those left out: a meeting being listened to or still to come; for projects, the same
  choice as for one (keep their meetings, without a project, or delete them too), and a project
  with a meeting being listened to is left out when its meetings would be deleted. Meetings go to
  the trash (below); projects, with their context and documents, are deleted for good. Same
  from the command line (`meetings delete` deletes for good): `khairan export-selection --meetings <id>… | --projects <id>… --out <dir>
  [--transcript] [--password-file <file>]`, `khairan import <file>.zip`, `khairan meetings delete <id>…
  [--yes]`.
- **A deleted meeting stays 30 days in the trash**: from its page, a right-click, a selection,
  "Recent" or with its project, with no question for a single one but an "Undo" in the message
  (a summary being written is dropped, and "Undo" asks for it again). "Trash" at the bottom of
  Meetings lists them with the day they were deleted and the days left: "Restore" (without its
  project if that one was deleted), "Delete permanently" and "Empty trash", which erase the
  transcript, the summary and the kept audio at once, for good. Nothing reads a meeting in the
  trash; the retention chosen in Settings keeps applying to it.
- **Tags**: give a meeting your own tags ("hiring", "to review"…) under its title, or add and
  remove one on every selected meeting with the tag button of the Meetings list's selection bar; tags already used are
  suggested while you type, and case does not make two tags. The Meetings list (Filters) and the
  Search page show only the meetings with a tag. Tags go in the note vault's `tags` header, in a
  meeting's `.khairan` file (importing it adds the sender's tags, which you can remove), and in `khairan
  mcp`'s `search_meetings` (a `tag` filter). Only you type them: the AI never proposes any. A
  confidential meeting keeps its tags on this computer and stays out of `khairan mcp` and the exports
  as before.
- **People**: a participant's name, under a meeting's title or on the Search page, opens their
  page: their meetings across projects (most recent first), the actions they still owe (late ones
  first) and the decisions of those meetings. It is gathered on this computer from the calendar
  guests, the named speakers and the action owners, with no AI call, no photo and no lookup
  elsewhere. The same name written another way ("L. Martin") is merged by hand with "Same person as
  another name…", and separated again in one click.
  Confidential meetings are listed there (the page stays on the computer); `khairan mcp` does not
  give this page.
- **History**: full-text search, decisions and actions, natural-language questions, and a
  read-only MCP server (`khairan mcp`) for your agents, which also exposes projects (status, open
  actions with their checks, standing decisions), your extracts and your notes outside meetings
  (`list_notes`, `get_note`, with their folder), and filters every tool by project and notes by
  folder. Your past questions to the AI and their answers are listed on the Search page while
  its field is empty (latest first, by project), also from "See all" in the menu bar panel.
- **Today**: Khairan opens on "Today" (first in the sidebar, then Notes, Meetings, Projects,
  Decisions & actions, Live and Settings, ⌘1 to ⌘7). It lists the day's meetings, notes and calendar
  events in time order, with a "now" line, a field to write straight away, five open actions
  (overdue first, marked as such) and the recent notes. "New note" (⌘N) sits at the top of the
  sidebar, and "Recent" there mixes the latest notes and meetings. **The note of the day**: beside
  the field, "Today’s note" (the choice at first) or "New note"; the last choice is kept on this
  computer. With "Today’s note", Enter adds a line with its time at the end of today's note and you
  stay on the home screen; the note is created with its first line, titled with the date (you may
  rename it). It is a note like any other (search, tags, project, confidentiality, history, export):
  what you choose there applies to the whole note. In "The day", a card shows its last three lines
  and opens it; a confidential one shows none. With "New note", Enter creates a separate note and
  opens it. **The previous days**: in "Notes", the notes of the day are gathered behind one line,
  "Daily notes", after the pinned notes, with their number and the last one's day; it opens by month,
  five days at first, and stays as you left it. A search still finds them one by one, a filter counts
  the ones it keeps, a pinned one sits with the pinned notes. Above an opened note of the day, arrows
  go to the previous and next days that have one, with "Today" and "Previous days" (the last seven);
  moving around creates nothing. The home screen has "Notes from previous days" once there are some.
  What you type in the field stays there as a draft, on this computer only, even when the
  window closes or Khairan restarts, until Enter sends it;
  Escape clears it, and the toast's "Restore the draft" brings it back. A draft is not a note yet:
  it has no "Confidential" switch. While there is no note and no meeting yet, a card says where to
  start (see an example meeting, write a note, listen to a meeting, import one, show your calendar),
  until you hide it. The example is an invented meeting shown on the meeting page, read only, where
  each decision and action leads to what was said; nothing of it is saved nor sent. The
  open actions and the recent notes only appear once they hold something. Nothing starts by itself:
  the screen never listens or calls the AI, and asks for the calendar permission only if you click
  that card's button. Collapsing the sidebar (⌘\, Ctrl+\ on Linux and Windows, or
  the button) leaves a narrow icon rail (search, new note, the sections, listening) instead of
  hiding it.
- **Notes outside meetings**: the "Notes" section (second in the sidebar, after "Today") keeps what
  is not a meeting: a title, a Markdown text saved as you type (and when you quit or restart Khairan)
  and shown formatted in place (live preview), with a formatting bar (in a narrow panel, its less used
  buttons wait in a "…" menu), ⌘B / ⌘I / ⌘K / ⌘E (Ctrl on Linux and Windows), lists that continue on Enter and nest with Tab (a numbered item under the one
  above it too; Shift-Tab brings it back), ⌘↵ (Ctrl+Enter) to tick or untick the task of the
  current line, and a `/` menu (not in code; its divider leaves a blank line under a line of text,
  which would otherwise become a heading), your own tags (the same list as meetings), an optional project and a "Confidential" switch. A note in a confidential project is
  confidential, and stays so if the project is deleted, moved or made public. Search, ⌘K (by title
  or text), the tag filter and project pages find them, and "Export as Markdown" saves one as a file. A note's "⋯"
  menu copies it formatted for a mail, Teams or Slack ("Copy the text") or as Markdown, and prints it or saves it as PDF;
  copying a selection in the editor gives formatted text there and Markdown in a plain text field (past 100,000
  characters, Markdown only). In a copy or a print of the whole note, a reference leaves as what it names is called now
  (as typed in a public note when it is confidential), an embedded extract with its sentences, an attached file as its
  file name, and images are shown on paper only. Retention never deletes
  notes; "Delete everything" does. Your agent reads the non-confidential ones through `khairan mcp`
  (`list_notes`, `get_note`). Saving a note only redoes what changed, and the `[[` menu never reads
  note texts; the `@` menu reads the people of your meetings once, then again only after something
  changed. The Notes list loads 50 notes at a time and a project's page 100, with "Show older
  notes"; a search shows the 200 best matches. Lists show the start of each note as plain text,
  without its Markdown marks, the most recently changed first, even across a clock change or a time
  zone. A confidential note never shows its text in a list (Notes, a project's notes, Today,
  Recent): only its title, or "Confidential note" when it has none; Search still shows the passage
  that matches what you searched for. A note is saved 400 ms after the last key; past 100,000
  characters the wait grows, up to 1.5 s from 500,000. Typing without a pause still saves it every 5
  seconds. Leaving the note still saves it at once. When a save fails, the note says so ("Not
  saved", with "Try again"), keeps its text and tries again on its own after 5 s, 15 s, then every
  minute; leaving it then asks first. A note's text is limited to 1 MB: past 90% the note shows its
  size, and a note too long is not saved until it is shortened. A note deleted elsewhere while it is
  open says so at once, saves nothing more, and can be created again with the text it showed. A
  change made elsewhere (another window, another `khairan serve` tab) is never written over without
  asking: each note carries a revision, and a save made on an older one is refused. A change from
  elsewhere shows at once in a field you are not editing, and in the field you are in when you
  leave it or come back to the window; if you had already typed there, the note says "Changed
  elsewhere · what you wrote is not saved", stops saving, keeps your text and offers "Keep my
  version" (written over the other one) or "Take the other version" (asks first: your text is then
  lost). Leaving the note then asks first. A change elsewhere of only its tags, project or
  confidentiality never asks. In a very large note, formatting past about 20,000 characters of one paragraph shows as plain text,
  while references still show as chips.
  A Markdown table shows as a table (header, cells, alignment), and as Markdown while the cursor is
  in it; a click in a cell edits that cell.
  A code block that names its language (` ```rust `, ` ```ts `, ` ```python `, ` ```json `,
  ` ```bash `, ` ```sql `… about 40 languages) is coloured, in colours that suit the light and dark
  appearances, and a "Copy" button on its first line copies its code. A language's colouring is
  loaded from the app the first time a note uses it: nothing is downloaded, nothing in the block is
  run, and the note's text and its exports stay as written. A block without a language, in an
  unknown one or longer than 50,000 characters stays in one colour.
  A note can cite other content: type `[[` to cite a note, or `@` to cite a meeting, an extract, a
  person, a project, an action or a decision, and pick it from the menu (filter by kind with Alt-← /
  Alt-→). The menu finds old content as well as recent: it looks at every meeting, extract,
  action and decision, however many you have. The reference shows as a chip with the target's
  current title (a very long one, such as an action's text, cut to 240 characters), and a click
  opens it (⌘-click or Ctrl-click edits it instead). `[[` also creates a note on the fly when none matches,
  and cites it even if you leave the page before it exists. A target that was deleted stays in the
  text, struck through, and a new meeting, planned or imported, never takes its address. "Update
  titles" in the note's menu rewrites the labels to the current titles; nothing else ever rewrites
  them.
  A checkbox whose line starts with an action is that action's to-do: it shows whether the action is
  done, wherever you ticked it, and ticking it in the note does the action. Exports, copies and
  `khairan mcp` write that status; the files of a linked folder keep the text as written. In the `/`
  menu, "Actions of the meeting…" and "My open actions" insert such lists.
  "Cited in" lists the notes that cite what you are looking at, most recently changed first, with
  the line that cites it: at the bottom of a note, under a meeting's summary (notes citing the
  meeting, its actions, decisions or extracts), on a person's page (under every spelling merged into
  them) and in a project's Notes tab; each extract of a meeting shows how many notes cite it. A
  confidential note is listed by its title only. The list stays on this computer: neither `khairan
  mcp` nor the agent sees it.
  Existing notes can be imported from `.md`, `.markdown` or `.txt` files, folders (Obsidian vaults,
  Apple Notes Markdown exports, Bear, Notion or Joplin exports) or `.zip` archives via the Notes
  page `⋯` menu ("Import notes…"): titles, dates, tags, folders, links between imported notes and
  referenced attachments are preserved, previewed before writing anything, and re-importing the
  same files creates no duplicates (a modified file is imported as a new note, and a file whose
  note is in the Trash is imported again). The notes go wherever you choose in the same tree of
  projects and folders as the sidebar: "No project", a project's root or any folder, its
  sub-folders recreated below it (preselected to the folder or project the list shows, or use
  "Import notes here…" in the folder tree's menu). A folder import reads at most 512 MB, as a
  `.zip`. Everything runs locally with no AI calls.
  A project or a note folder can instead be kept in sync with a folder on disk, such as an Obsidian
  vault: "Sync with a folder…" in the folder tree's menu, or "Keep in sync with this folder" when
  importing a folder (a note folder named after it is then created at the destination). Each note
  becomes a Markdown file of that folder (`/home/demo/Vault/Plans/Budget.md` for the note "Budget"
  of the folder "Plans") and each Markdown file of the folder becomes a note; a note saved in
  Khairan rewrites its file a few seconds later, and changes made in the folder (in another editor,
  after a `git pull`) are picked up within seconds while Khairan runs, and at its next start for
  those made while it was closed. Khairan never runs git: when the folder is in a git repository,
  the dialog warns that notes written there may be published by your own tools. Confidential notes
  are never written to the folder (a note made confidential has its file removed, though a git
  history or a backup may keep earlier versions), and a confidential project cannot be synced (one
  made confidential pauses its link). A note changed on both sides keeps both versions (the folder's
  becomes a note "… (conflict <date>)"), a file deleted from the folder sends its note to the 30-day
  Trash, and a note trashed in Khairan removes its file (into the vault's `.trash/` when there is
  one). When many files disappear at once (more than 20 and more than a fifth of them: a drive
  unplugged, a `git checkout`), syncing pauses and trashes nothing until you choose "Resume" (files
  written again from the notes) or "Move to Trash" (their notes). When the folder is missing (a
  drive not mounted), syncing pauses too and resumes by itself once it is back. The tree marks
  synced rows with their state, and Settings → Synced folders lists every link with "Unlink" (notes
  and files both stay). Each file gets a `khairan_id` line in its front matter, its other properties
  kept as written; hidden files, and files of other kinds that Khairan did not write, are never changed. An image or a file of the folder
  that a note embeds (`![[plan.png]]`, `![](Images/plan.png)`) shows in the note and becomes one of
  its attachments, 20 MB at most, updated when the file changes. The other way round, a file you
  attach in Khairan is copied to the folder (next to the vault's other images, else in
  `attachments/`), and the note's file points to it, so Obsidian shows it too; the copy goes when
  you delete the attachment or make the note confidential. In a synced note, an Obsidian link (`[[Budget]]`,
  `[[Plans/Budget|the budget]]`) opens the note of the same folder it names and counts under "Cited
  in"; it stays as typed in the file, and stays plain text when no note, or several, have that name.
  The `[[` menu writes one when you pick a note of the same folder, so Obsidian follows it too.
  Rename or move a note in Khairan, and the links of the folder's other notes take its new name a few
  seconds later; when more than 10 notes would change, Khairan asks first.
  On public notes, the **Assistant** menu asks your remote agent (on the whole note or on a
  selection) to fix, clarify, shorten, expand, structure or translate the text (reviewed as raw
  Markdown tracked changes, accepted or rejected hunk by hunk), suggest verified links to your
  public meetings, notes, projects and people, or extract to-do items as a checklist — nothing is
  written until you validate it, one Undo reverts it, and it stays disabled on confidential notes.
  Inside a note, **⌘F / Ctrl+F** opens Find & Replace (**⌥⌘F / Ctrl+H** with the replace field;
  searching labels without ever rewriting `steno:` reference addresses, skipping a replacement that
  would break a link, one Undo for "Replace all", and opening a note from global Search jumps
  straight to the first match); an **Outline** side list jumps between headings (hidden when
  there are none), and the footer shows the word and character count (for the selection when text
  is selected).
  Notes can be **pinned** at the top of the Notes list and of their project's Notes tab (local
  presentation only, never sent to MCP), **sorted** by last edited, creation date or title (choice
  remembered on this computer), and **duplicated** (keeping text, tags, project,
  confidentiality and attachments). Deleted notes move to a **30-day Trash** at the bottom of Notes
  (with an Undo toast — an empty note is simply deleted, with nothing to undo —, Restore, Delete permanently and Empty trash) before being permanently erased automatically.
  Each note keeps a **history** of its text (`⋯` menu → **History**): Khairan keeps a version every
  10 minutes while you write, at once when you delete a long passage, and always before the AI or a
  restoration replaces the text. Pick a version to see what would change, then **Restore this
  version** (the text only: the title, tags and project stay as they are; the text it replaces joins
  the history). 50 versions a note, for 90 days at most; **Delete the history** erases them.
  A note you write again and again can be kept as a **template** (`⋯` menu → **Save as template…**:
  its text, tags and project). Start a note from one with the arrow next to **New note**, or insert
  one while writing with `/` → **Template…**; `{date}`, `{time}` and `{title}` are filled in. Three
  are provided (one-to-one, weekly review, reading note). A template of a confidential note gives
  confidential notes only; attached files stay with their note. Templates stay on this computer.
  Notes are filed in **folders**: under "Notes" in the sidebar, one tree holds your projects and
  "No project", each with nested folders you create, rename, move (drag and drop, or "Move…") and
  delete (its notes go to the Trash). A note is in one place: move it from the list (drag it onto
  a folder, or right-click → "Move to…") or from its editor. Choosing a folder shows its notes and
  those of its sub-folders, and "New note" there files the new note in that folder (or at that
  project's root). A folder has no confidentiality of its own: a note moved into a
  confidential project becomes confidential and stays so, and the tree is keyboard friendly
  (arrows, Enter, F2 to rename, Delete).
  **Several notes at once**: ⌘-click (Ctrl-click on Linux and Windows) adds or removes a note,
  ⇧-click selects a range, ⌘A / Ctrl+A every note shown in the list, Esc clears; the "Select
  notes" button in the list shows a checkbox on each row. A bar then moves them all to the Trash
  (after a confirmation that says how many) or into a folder or project ("Move…"), in one go.
  **Right-click** a note to open, select, rename, pin, duplicate, move, attach to a planned meeting or
  delete it, without opening it first. On one of several selected notes, it acts on the whole
  selection. On a folder of the tree or the title of a meeting's extract, it opens the same menu as
  its `⋯` button. **Meetings** (rename, change project, tags, confidentiality, delete) and **projects**
  (rename, archive, export, delete) have theirs in their lists, with the same rule for a selection,
  and so do the "Recent" items of the sidebar.
- **Khairan in your agent**: a skill and the MCP server installed in one click in Claude Code,
  Codex… ("*rewrite yesterday's summary as a client email*", "*what are my open actions?*",
  "*where does project Cygne stand?*", "*stick to project Cygne*").
- UI and summaries in **English or French** (follows the system automatically); light, dark or
  automatic appearance, in thirteen themes that colour the whole window, sidebar included
  (Khairan, Ocean, Lagoon, Forest, Olive, Sand, Terracotta, Peony, Dusk, Amethyst,
  Graphite, High contrast, Midnight), each in a light and a dark version checked to keep
  readable contrast (WCAG AA; AAA for High contrast). Thirteen app icons to choose from, or the
  one matching the theme (Settings → Profile): in the Dock on macOS while Khairan is open, on its
  windows on Linux (depending on the desktop; GNOME on Wayland keeps the original icon).

## Requirements

**Everywhere**
- At least one agent CLI installed and signed in: `claude`, `codex`, `gemini`, `opencode`…
  Using Claude or ChatGPT in a browser or their desktop app is not enough: see
  [Never used Claude Code or Codex?](#never-used-claude-code-or-codex).
  Claude Code and Codex are supported: checked end to end on a real install. Gemini CLI, OpenCode
  and Grok Build are marked "Experimental" in Settings, and their read-only behaviour is not
  guaranteed. Antigravity is experimental too and **can write files** on your computer despite
  Khairan's read-only settings: Khairan warns when you choose it
  ([`docs/adapters.md`](docs/adapters.md)).
- About 2 GB of disk space for the audio models.
- Optional local AI for the summaries: 2 to 8 GB more for the model you download, and 8 to
  18 GB of memory depending on the model. An Apple Silicon Mac writes a summary in a few
  minutes; on Linux it runs on the processor (one with AVX2, 2013 or later) and takes longer
  (`khairan doctor` gives an estimate).

**macOS**: macOS 14.2 or later. The prebuilt release is for Apple Silicon; an Intel Mac builds
from source (untested).

**Linux** (Ubuntu 22.04+, Debian 12+): a desktop with PipeWire (and `pipewire-pulse`, present
by default on recent Ubuntu and Debian) or PulseAudio. A recent 4-core processor is enough:
transcription runs on the CPU (about ten times faster than real time). The prebuilt `.deb` is
for amd64 and runs on every version listed (glibc 2.35 or later); arm64 builds from source.

**Prebuilt release only**: `curl` and `ssh-keygen` (OpenSSH, to verify the download), both
present on macOS, Debian and Ubuntu; if `ssh-keygen` is missing: `sudo apt install openssh-client`.
No GitHub account needed.

**Building from source only**:
- macOS: the Xcode developer tools (`xcode-select --install`, Swift 5.10+);
- Linux: the build packages, installed by `make deps` (`build-essential`, `meson`, `clang`,
  `libwebkit2gtk-4.1-dev`, `libpulse-dev`…). Ubuntu 22.04's `meson` is too old (0.63 or later
  is needed): also run `pipx install meson`;
- both: stable Rust 1.94 or newer (`rustup`), Node 26.13.1 or newer (to build the interface)
  and CMake (it builds llama.cpp for the local AI; `brew install cmake` on macOS, in
  `make deps` on Linux).

## Installation

### Never used Claude Code or Codex?

Khairan needs the **command-line** version of your AI agent, installed and signed in on your
computer. If you only know Claude or ChatGPT from the browser or their desktop app, let that app
walk you through it: paste this message into it.

```text
Help me install Khairan on my computer. Read this guide and follow it step by step:
https://raw.githubusercontent.com/khairan-app/khairan/main/docs/install-with-an-ai-assistant.md
```

The guide ([docs/install-with-an-ai-assistant.md](docs/install-with-an-ai-assistant.md)) tells
the assistant how to check your computer, install and sign in to the agent's CLI (Claude Code,
Codex or Gemini CLI), install Khairan and go through its first launch, one step at a time.

### Prebuilt release (Apple Silicon Mac, Debian / Ubuntu amd64)

No Rust, Node or Xcode needed:

- **macOS or Linux (Debian / Ubuntu amd64) — install script, recommended** (also installs the
  `khairan` CLI and pre-downloads the speech models): the script verifies the package's SHA-256
  against the release's signed `SHA256SUMS` (`ssh-keygen`), preserves Apple's Developer ID
  signature on macOS (so permissions are kept across updates), and installs the `.deb` with `apt`
  on Linux.

```bash
curl -fsSL https://khairan.app/install -o install.sh && sh install.sh
```

If `khairan.app` is refused (some company web filters block it), get the same script from GitHub:

```bash
curl -fsSL https://github.com/khairan-app/khairan/releases/latest/download/install.sh -o install.sh && sh install.sh
```

`https://khairan.app/install` redirects to that file, the `install.sh` attached to the latest release.
It is [`scripts/install.sh`](scripts/install.sh) as in the release's signed tag, listed in its
signed `SHA256SUMS`: read it before running it if you like. A given version:
`sh install.sh 2.0.0`.

What it installs: on macOS, `/Applications/Khairan.app` (`APP_DIR=…` to change it) and the CLI
`~/.local/bin/khairan` (`BIN_DIR=…`), then the speech models; on Linux, the Khairan `.deb` package
(app, CLI, desktop entry), then the speech models (about 700 MB, once). Then launch Khairan and
run `khairan doctor`. With the `.deb` alone (`apt install`), the models are downloaded at the first
meeting, which says so and transcribes once they are ready; `khairan-audio --prefetch-models`
downloads them beforehand.

On macOS, once Khairan.app is installed, the script removes Sténo 1.x's `Steno.app` from the same
folder, only when its bundle identifier is Sténo's (`app.getsteno.steno`) and Sténo is not
running: a running Sténo is never quit (it may be recording a meeting), the script says so;
quit Sténo, then delete `Steno.app` or run the script again. Your data is kept: Khairan reads it. `~/.local/bin/steno`
becomes a link to `khairan`, so agents that still run `steno mcp` keep working until you install
the skill again (Settings → AI agent). `make install` does the same.

Whenever `Steno.app` is still there (in `/Applications`, `~/Applications` or next to
Khairan.app), Khairan's **Today** screen offers to move it to the Trash: **Move Sténo to the
Trash** (on your click only, recoverable from the Trash, its login item removed too), **Later**
(asks again at the next launch) or **Don't ask again**. While Sténo is open it is never moved
nor quit: quit it first, then click **Check again**.

<!-- until-2.0.0: the 2.0.0 release PR removes this block (RELEASING.md) -->
> **The `.dmg` comes with 2.0.0.** Sténo 1.2.1, the latest release for now, has none: use the
> install script above.
<!-- /until-2.0.0 -->

**macOS, manual install — `.dmg`**: download **`Khairan-X.Y.Z-macos-arm64.dmg`** from the
[latest release](https://github.com/khairan-app/khairan/releases/latest) (signed with Apple
Developer ID and notarized by Apple), open it and drag **Khairan.app** into **Applications**.
The `khairan` CLI is inside the app (`Khairan.app/Contents/MacOS/khairan`), which uses it for the
agent skill; to type `khairan` in the Terminal, click **Make available** in Settings → AI agent
(it creates the link `~/.local/bin/khairan`, and tells you the line to add to your shell profile
if `~/.local/bin` is not in your `PATH`). The speech models download at the first meeting, and
the `.dmg` leaves a former `Steno.app` in place: Khairan offers to move it to the Trash (see above).

To build from source instead (contributors, Intel Macs, other Linux systems), follow the
sections below.

### Step by step, for scripts and AI agents

Exact commands, with a check after each step. Every failure message says what is missing and
how to install it.

1. **Prerequisites** (prebuilt release):
   ```bash
   uname -sm                  # expected: "Darwin arm64" or "Linux x86_64"
   sw_vers -productVersion    # macOS only: 14.2 or later
   command -v curl ssh-keygen # both must be found
   ```
   Missing `ssh-keygen` (Debian / Ubuntu): `sudo apt install openssh-client`.
2. **Install** (non-interactive except for `sudo` on Linux):
   ```bash
   curl -fsSL https://khairan.app/install -o install.sh && sh install.sh
   ```
   Success ends with `✅ Khairan X.Y.Z is installed`. A failed signature check installs nothing.
   On macOS, an ending with `⚠️  Khairan X.Y.Z is installed, but its audio component (khairan-audio) could not start` means recording will not work: run `~/.local/bin/khairan doctor`.
3. **Check**:
   ```bash
   ~/.local/bin/khairan --version   # macOS (Linux: khairan --version)
   ~/.local/bin/khairan doctor      # what is still missing (agent, permissions, models…)
   ```
   If `khairan` is not found on macOS, add `~/.local/bin` to `PATH`.
4. **First launch**: open Khairan (macOS: `open /Applications/Khairan.app`). The setup assistant
   asks for the macOS permissions (microphone, system audio): only the user can grant them,
   in the dialogs macOS shows.

If the machine has no prebuilt package (Intel Mac, arm64 Linux, another distribution), build
from source instead: `git clone https://github.com/khairan-app/khairan.git khairan && cd khairan`,
then `make deps` (Linux only) and `make install`. `make install` checks its prerequisites first
and says how to install any that are missing.

| Message | Fix |
|---|---|
| `curl: (22) … 403` for `khairan.app` | a web filter refuses the site: `curl -fsSL https://github.com/khairan-app/khairan/releases/latest/download/install.sh -o install.sh && sh install.sh` |
| `ssh-keygen is needed` | `sudo apt install openssh-client`, then run again |
| `predates signed releases` | a version released before signed checksums: install a recent one, or `brew install gh` / `sudo apt install gh` |
| `verification failed` | nothing was installed; try again later, report it if it persists |
| `prebuilt packages are for Apple Silicon Macs only` / `for amd64 only` | build from source |
| `The Xcode developer tools are missing` | `xcode-select --install`, then run again |
| `Node.js … is too old` / `Node.js 26 is missing` | `brew install node@26` / `nvm install 26` |
| `Rust is missing` | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh`, new terminal |
| `Missing: … Install the build packages: make deps` | `make deps` |

### macOS

```bash
git clone https://github.com/khairan-app/khairan.git khairan && cd khairan
make install     # builds the audio sidecar, the UI and the app, signs locally,
                 # installs /Applications/Khairan.app and the CLI ~/.local/bin/khairan,
                 # downloads the audio models
open /Applications/Khairan.app
```

The app is built on your Mac, without an Apple developer account: macOS does not block it
since it was not downloaded. It is signed with a local certificate created once in your
keychain ("Khairan Local Signing"), so that macOS permissions (microphone, system audio…) are
kept from one update to the next. At each install, macOS asks to let `codesign` use that key:
choose "Allow", not "Always Allow" (see `SECURITY.md`). To install it elsewhere:
`make install APP_DIR=~/Applications`.

On first launch, the assistant walks you through: macOS permissions (microphone, system audio,
optional accessibility) or, on Linux, a sound and shortcut check; choosing and testing the
agent (that step also asks your name, optional); readable repositories; connectors; wake word and voice test. Command-line equivalent:
`khairan init`. Diagnostics at any time: `khairan doctor`. Without any agent installed, the
agent step offers to install one, to write the summaries with the local AI (a model downloaded
only if you ask), or to continue without AI.

### Linux (Debian, Ubuntu)

```bash
git clone https://github.com/khairan-app/khairan.git khairan && cd khairan
make deps        # build packages (once, asks for sudo)
make install     # builds the audio sidecar, the UI and the app, installs into ~/.local
                 # (app, "Khairan" desktop entry, CLI ~/.local/bin/khairan),
                 # downloads the audio models (≈ 700 MB)
```

Launch "Khairan" from your applications. Nothing is installed outside your home folder
(`~/.local/lib/khairan`, `~/.local/share/applications`, `~/.local/bin`); data goes to
`~/.local/share/Khairan` and models to `~/.local/share/Khairan/models`. There is no system
permission to grant: the microphone and the audio of video-conferencing apps go through your
session's sound server.

Debian package instead: `make deb` produces `target/release/bundle/deb/Khairan_<version>_*.deb`
(`sudo apt install ./target/release/bundle/deb/*.deb`); the models are then downloaded on
first launch. Use one or the other: `make install` stops when the `khairan` package (or Sténo 1.x's `steno` package) is installed
(two "Khairan" entries in the menu, and `~/.local/bin/khairan` would hide the packaged CLI). Remove
the package first (`sudo apt remove khairan`; your data in `~/.local/share/Khairan` is kept), or run
`make install FORCE=1`. Installing the package with `scripts/install.sh` removes a previous
build from source.

Linux specifics:
- **Video-conferencing apps**: the unofficial Teams client (Teams for Linux), Slack, Zoom,
  Webex, Discord (.deb, Snap or Flatpak packages); Teams and Meet in a browser through the
  "Browser" entry. Khairan captures the audio of the call app only, not other apps.
- **Global shortcuts**: they work under X11, including double presses such as `Alt+Alt`. Under Wayland (Ubuntu's default session), create
  them in Settings › Keyboard › Custom Shortcuts with the commands Khairan shows
  (`khairan-app --toggle`, `--aside`, `--note`, `--mark`, `--dictate`, `--new-note`, `--start [--title=…] [--project=<id>]`, `--stop`). The tray icon menu and the desktop entry also
  offer these actions.
- **Status bar**: under GNOME, Khairan's icon needs the "AppIndicator" extension (installed by
  default on Ubuntu). The icon, white on a dark outline, reads on dark and light panels (KDE
  Plasma, Xfce, MATE…); a red dot on it shows that Khairan is listening.
- **Call title**: read from X11 windows (Electron apps often go through XWayland); otherwise
  the meeting takes the calendar title or a dated title.
- **Calendar**: GNOME Calendar / Evolution (online accounts included) is read automatically.
  Other calendars: one `.ics` URL or file per line in `~/.local/share/Khairan/calendars.txt`
  (for example a Google calendar's "secret address in iCal format", or a published Outlook
  calendar). Addresses must start with `https://` (or `webcal://`): a plain `http://` address
  would send the secret link unencrypted, so it is ignored, with a warning in the log; an
  `https://` address that redirects to `http://` is refused the same way. Khairan
  reads the first 100 entries, and leaves out a calendar over 64 MB. Addresses are fetched
  in the background: one that does not answer keeps its last copy and never delays the others.
- **Languages**: the end-of-meeting re-transcription (Canary 180M Flash on Linux) works in
  French, English, Spanish and German. In another language, chosen in Settings or by a project,
  the meeting keeps its live transcript; the summary still follows the project's language.
- **Speakers**: echo cancellation (WebRTC) removes the participants' voices from your mic when
  sound plays through speakers; it turns itself off with a headset.
- **Old Word `.doc` files** (context documents) need `antiword` or `catdoc`. The `.deb`
  recommends `catdoc`, which `apt` installs by default; otherwise run `sudo apt install catdoc`.
  `.docx`, `.odt`, PDF and spreadsheets work out of the box.

### After installation

**Updates**: Khairan checks GitHub for a new published version and shows it in the sidebar.
"Install" (Settings → Updates) then works in one of two ways, and you only need to restart:
- if you built Khairan from source, it moves your sources to the published version and runs
  `make install` again, at low priority (`nice`, and the idle disk class on Linux) so that a
  meeting starting during the build is not slowed down;
- if you installed the prebuilt release, it downloads the new one, verifies its signature
  and installs it. On a Mac the app keeps its Apple Developer ID signature and notarization, so
  its permissions too; on Linux, `pkexec` asks for your password.

Installation can be automatic (outside meetings). By hand: `git pull && make install`,
`sh install.sh`, or `khairan update --install`.

**Switching from a build from source to the prebuilt release**: when your sources cannot be
updated (local changes, another branch, a missing build tool), Settings → Updates offers to
install the prebuilt version instead, after you confirm (`khairan update --install --prebuilt`
from the command line). You can also run the install command above at any time. Later updates
then use the prebuilt release. Your meetings and settings are kept; on a Mac the signature changes
from your local certificate to Apple's Developer ID, so macOS may ask for the permissions again. On Linux, the install script removes the old
build from `~/.local` (`lib/khairan`, `bin/khairan`, `bin/steno`, `bin/khairan-app`, the desktop entry), so the
menu does not show Khairan twice.

**Starting at login**: the first-launch assistant asks whether Khairan opens at login (ticked by
default); change it at any time in Settings → Profile → At login. Khairan then starts in the menu
bar (status bar on Linux), without a window, and does not listen until you start listening. The
system entry is `~/Library/LaunchAgents/Khairan.plist` on macOS and
`~/.config/autostart/Khairan.desktop` on Linux; the `Steno` entry of a 1.x version is replaced by
it at the first start.

**Uninstalling**: first untick Settings → Profile → At login, which removes that entry (removing
the app leaves it behind). If you added Khairan to your agent (`khairan skill install`, or Settings),
run `khairan skill uninstall`: it removes the skill from `~/.claude/skills/khairan` and
`~/.agents/skills/khairan`, and the `khairan` MCP server from Claude Code, Codex and Gemini CLI,
which would otherwise keep starting a server that is gone (OpenCode: remove it from its
configuration by hand); the `steno` skill and server of a Sténo 1.x install go too. Then quit Khairan and remove it: on macOS, `/Applications/Khairan.app` and
`~/.local/bin/khairan` and `~/.local/bin/steno`; on Linux, `sudo apt remove khairan` for the
prebuilt package, or for a build from source `~/.local/lib/khairan`, `~/.local/bin/khairan`,
`~/.local/bin/steno`, `~/.local/bin/khairan-app`, `~/.local/share/applications/khairan.desktop`,
`~/.local/share/mime/packages/khairan.xml` and the `khairan.png` icons in `~/.local/share/icons/hicolor/*/apps/`. From a clone of the sources,
`make uninstall` does both steps (the skill, then those files). If the app is already gone,
delete the login entry by hand: `rm ~/Library/LaunchAgents/Khairan.plist` (macOS) or
`rm ~/.config/autostart/Khairan.desktop` (Linux), `Steno.*` for a 1.x version. Your meetings, settings and speech models stay in
`~/Library/Application Support/Khairan/` and `~/.local/share/Khairan/` (macOS) or
`~/.local/share/Khairan/` (Linux), or the `Steno/` folders a 1.x install created: delete them too to erase everything, with the cache
(`~/Library/Caches/Khairan` on macOS, `~/.cache/Khairan` on Linux). On macOS, the "Khairan Local
Signing" identity stays in the login keychain (Keychain Access: delete it), and the permissions
you granted stay listed until `tccutil reset All app.khairan.app`.

**If Khairan cannot start** (its database cannot be opened: disk full, or a database written by a
newer version after going back to an older one), it says why in a message, then quits. In the
latter case your data is intact: install the newer version again rather than deleting `khairan.db`. The
details are in `khairan.log`, in `~/Library/Application Support/Khairan/logs/` on macOS and
`~/.local/share/Khairan/logs/` on Linux.

**Logs**: `khairan.log` (the app) and `update.log` (updates) are in that `logs/` folder. They stay
bounded: when a file is over 10 MB, it is renamed to `khairan.log.1` (or `update.log.1`), replacing
the previous one, at the next start of Khairan (at the next update for `update.log`). A refused
action is logged without what its message quotes (a title, a label: `«…»`): a refusal that names
confidential content does not write it there. More detail
in the log (`RUST_LOG=debug`) and every other environment variable Khairan reads:
[`docs/environment-variables.md`](docs/environment-variables.md).

## Usage

| Where | What |
|---|---|
| Menu bar (status bar on Linux) | Start / stop listening, in-person meeting, pause, mute mic, latest answers, open Khairan |
| Window | Today, Notes, Meetings (summary, transcript, requests, notes, context), Projects, Decisions & actions, Live, Settings (Search: ⌘K) · zoom ⌘+ / ⌘− / ⌘0 (Linux: Ctrl) |
| Voice | "*Hey Khairan, search / check / take a note / summarize / cancel…*", "*Hey Khairan, stop listening*" (French or English; wake word and verbs are configurable) |
| Shortcuts | ⌃⌥S start/stop · ⌃⌥Space aside (hold) · ⌃⌥N quick request · ⌃⌥M mark this moment in the notes · ⌃⌥D dictate a note (hold) · ⌃⌥J new note (Linux: Ctrl+Alt+…, or `khairan-app --toggle / --start / --stop / --aside / --note / --mark / --dictate / --new-note` bound in the desktop settings). Each one is set in Settings › Audio & transcription with a key recorder (Edit, then press the keys): one or two modifiers (⌃ ⌥ ⇧ ⌘) and one other key, or the same modifier pressed twice (`Alt+Alt`, `Shift+Shift`, `Fn+Fn` on macOS), nothing else; two shortcuts cannot share a value. A double press is watched by the audio helper, which only sees that a key is down (never which letters you type), and only while a double press is set: on macOS it needs the Accessibility permission, on Linux it works on X11 sessions only (not Wayland, even with XWayland), and on Windows it needs no permission but a lone Alt tap still opens the focused app's menu bar and a lone Windows tap opens Start. A shortcut that cannot be registered (taken by another app, no longer valid) is reported once by a notification and no longer shown in the menu. You can also dictate straight into an open note with the "Dictate here" button; closing the note before the text arrives still adds it at the end of the note, a transcription can be cancelled while it runs, and starting a meeting during a dictation ends the dictation first (its words become a note, never part of the meeting) |
| CLI | `khairan ask "what did we decide about the export?"` · `khairan export <id> [--format txt|srt|vtt|docx]` · `khairan export <id> --format khairan [--transcript] [--password-file <file>] [--out <dir>]` · `khairan export-project <id> [--transcript] [--password-file <file>] [--out <dir>]` · `khairan import <file>.khairan [--project <id>] [--confidential] [--update] [--password-file <file>]` · `khairan import <file>.khairan --merge-into <meeting id>` · `khairan export-selection --meetings <id>… | --projects <id>… --out <dir> [--transcript] [--password-file <file>]` · `khairan import <file>.zip [--project <id>] [--confidential] [--update] [--password-file <file>]` · `khairan import <recording or transcript> [--title <title>] [--date <date>] [--project <id or name>] [--confidential] [--context <text>]` · `khairan import <folder or Granola export.csv> [--project <id or name>] [--confidential]` · `khairan meetings delete <id>… [--yes]` · `khairan doctor` · `khairan mcp` · `khairan mcp call <tool>` · `khairan listen status | start [--title <title>] [--project <id or name>] | stop` · `khairan skill install` · every command: [`docs/cli.md`](docs/cli.md) |

**Help**: Settings → Help (also in ⌘K) links to this documentation, lists the keyboard shortcuts,
checks the installation (what `khairan doctor` checks) and opens the bug form in your browser with
only the version and the platform filled in.

`khairan ask` exits with 0 only when it printed an answer: 1 when there is none (agent failure,
request cancelled, timed out), 3 when the request is refused by design (confidential meeting or
project, local AI only, publishing outside), so `khairan ask "…" > answer.md && …` stops there.

Give your agent read-only access to your notes and meetings: `khairan skill install` (or Settings →
Agent → "Khairan in your agent"). The skill is copied to `~/.claude/skills` and
`~/.agents/skills`, and the `khairan` MCP server is registered in Claude Code, Codex and Gemini CLI;
running it again repairs a registration that still points to a former `steno` (after moving from
`make install` to the `.deb`, for instance). For OpenCode, add a local MCP server that runs
`khairan mcp` to its configuration by hand ([docs/adapters.md](docs/adapters.md)).
`khairan skill uninstall` removes the skill and the server again.

### Team settings

A team can share a starter configuration: transcription vocabulary, voice verbs, words that
keep a meeting out of the check against the code, excluded meeting titles, shorter retention. Start from
[`docs/team-settings.example.toml`](docs/team-settings.example.toml) (made-up values), or
export your own: Settings → Import / export → "Generate TOML", or
`khairan settings export team-settings.toml`. Each member imports it from the same screen (choose
the file or paste it) or with `khairan settings import team-settings.toml`; `khairan settings show`
prints the result.

The file holds no path and no personal data. An import never changes your name, role, appearance, theme, app icon,
devices, shortcuts, export folder, custom agent command or chosen agents, nor your API key,
automatic update and consent reminder choices. Vocabulary, code check exclusions and excluded
titles are added to yours, never removed; retention can only get shorter and tool-call budgets
only smaller; the automatic check against the code is never turned on; a call app the file adds comes disabled.
The interface language and the consent message are shared when the file has them. Full rules:
[`docs/contracts.md`](docs/contracts.md) §4.

## Privacy

- **Audio never leaves your computer.** Transcription runs locally. Temporary audio files are
  deleted once the meeting is processed: after the summary, written or failed, or as soon as a
  confidential meeting without a local summary ends (configurable retention, 0 days by default).
  The only audio kept longer is the one you asked to keep to play a meeting back (off by default,
  per meeting): one compact file per meeting in the `audio/` folder next to the database (mode
  600), without the asides, never for a confidential meeting (marking a meeting confidential
  deletes it), deleted with the meeting (when it is permanently deleted; up to 30 days in the
  trash before that), by the transcript retention or with "Delete the audio".
  It is in no export, `.khairan` file, MCP tool or prompt ([`docs/decisions.md`](docs/decisions.md), D-004).
- **Notes outside meetings** (the "Notes" section) are stored on your computer like meetings.
  A confidential note never leaves it: no AI call, and `khairan mcp` answers "note not found"
  as for an unknown one. Only the non-confidential ones are readable by your agent, through
  `khairan mcp`, read-only. A note that cites confidential content (a meeting, an extract, a
  project, another note…) becomes confidential, and says which reference is the reason; only you
  make it public again, once no confidential reference is left. Exports and `khairan mcp` show a
  cited person as typed in the note, never looked up. With `khairan` ticked as a connector of
  Sténo's searches, your agent may read any public note while it answers: once a public note with
  text turns confidential or is deleted, a search still running is stopped, and the answers that may quote a
  note are no longer sent to an agent again nor returned by `khairan mcp` (you still see them).
- **Everything is stored locally**: database `~/Library/Application Support/Khairan/khairan.db` on
  macOS, `~/.local/share/Khairan/khairan.db` on Linux (mode 600). No Khairan server, no telemetry,
  no account. Every file and folder Khairan keeps, and the ones you can add to customise it:
  [`docs/files.md`](docs/files.md).
- **Delete everything** (Settings → Privacy) erases meetings, notes outside meetings, projects, saved repositories and
  connectors, the trash, backups and logs, and rewrites the database so no deleted text is left in it.
  Settings are kept; Claude Code and Codex sessions are cleaned, not the history of other agent
  CLIs (exact scope in [`SECURITY.md`](SECURITY.md)).
- **Backups** (full copies of the database, mode 600) sit in the `backups/` folder next to it:
  one per day of use, kept 7 days at most (less with a shorter transcript retention), and the
  last two taken before a database update. When you permanently delete a meeting or a note
  (from its trash, by emptying it, or after its 30 days there), or when the retention deletes
  transcripts, Khairan replaces them all within a minute (at the next start if Khairan was closed
  first) with a fresh copy that no longer holds them. While a deleted meeting or note waits in
  its 30-day trash, it remains in the database and backups (a meeting's kept audio on disk too) so
  it can be restored, and is hidden from lists, search, exports and MCP. To erase at once, use
  "Delete permanently" or "Empty trash". Likewise, a passage erased from a note stays in its history for 90 days at
  most, unless you delete that history.
  A backup that fails (full disk…) never stops the retention or the deletion of old audio, but
  until one is written again the older backups keep what you deleted; you get a notification
  (once a day) and `khairan doctor` shows the cause.
- **Permanently deleting a meeting** also removes the sessions Claude Code and Codex kept of it in their own
  history (`~/.claude/projects/`, `~/.codex/sessions/`); the other agents' history is not cleaned
  (see `SECURITY.md`).
- **Only text is sent, and only to the AI agent you chose**: when you ask, at the end of the
  meeting for the summary, and for the check against the code and tools if you enable it. It is processed under that
  agent vendor's terms. With the **local AI**, the summary is written on your computer: nothing
  is sent at all. Its model is downloaded from Hugging Face only when you ask for it (checksum
  verified); it has no tool, no network access and runs in a separate process.
- **Confidential meeting** (or project): no AI call that leaves the computer, and it is left out
  of questions about past meetings and of `khairan mcp`. With a local model downloaded, its summary
  is written on your computer by the local AI only (Settings → Privacy, « Local summary for
  confidential meetings », on by default; turn it off to keep no summary at all); never
  check against the code, questions or automatic export. Meetings whose title contains "1:1", "RH", "entretien" or
  "perso" are never checked against the code (configurable). This covers what Khairan sends, not what an agent
  can read by itself: during a run for **another** meeting, Codex, OpenCode, Grok Build,
  Antigravity or a custom command can read Khairan's database on your disk, and text planted in
  that meeting could lead it to. If that matters, use Claude Code (and the local AI for
  summaries): see [`SECURITY.md`](SECURITY.md). Khairan shows a warning when you choose one of these
  agents, or Gemini CLI, whose reads it does not limit either; it never blocks the choice. Antigravity
  can also write files on your computer, whatever Khairan's read-only settings: Khairan warns when you
  choose it.
- **Excluded meetings** (Settings → Privacy): a meeting whose title contains one of these words
  is still transcribed, but made confidential, never sent to an AI that leaves the computer. The title is checked when
  the meeting starts and whenever it changes (call window, calendar event, rename); such a call
  also gets no "call detected" notification.
- **Automatic export** (Settings → Privacy, off by default): one Markdown file per summarized
  meeting, `<folder>/<meeting id>.md`. A meeting made confidential (directly or through its
  project) or deleted loses that file; other files in the folder are never touched.
  **Note vault format** (Obsidian and similar, off by default, in the same place): readable names
  that keep a short id, `2026-12-04 Weekly committee [a1b2c3].md`; a YAML header (`date`,
  `project`, `participants`, `tags` with the meeting's own tags, `duration` in minutes, `steno_id`); optional `[[wikilinks]]`
  to the project and the participants; actions as tasks (`- [ ] who: what (due)`, `- [x]` once
  done); a decision that replaces an earlier one says so. Renaming a meeting or its project
  rewrites the file under its new name; a confidential or deleted meeting loses its file, found by
  the short id in its name (never a file whose header names another meeting). Switching the
  format rewrites the files already written. Headings follow the interface language.
- **Asides** (held shortcut) are excluded from the summary, the export, search, `khairan mcp` and
  notifications.
- **The agent only reads** and does not receive the environment's API keys that would switch it
  from your subscription to API billing, unless explicitly enabled. Limiting its reads to the
  ticked repositories and the tool-call budget are enforced with Claude Code only (per-agent
  table in [`SECURITY.md`](SECURITY.md#the-agent-only-reads)).
- **Tell participants** the meeting is being transcribed: Khairan offers a message ready to paste
  into the call chat (in the interface language until you edit it). Depending on your country and context, their consent may be required
  (GDPR in Europe). The reminder shows on the Live screen and in the menu bar panel; hiding it in
  one hides it in the other for that meeting. A longer notice for invitations: [Telling participants](#telling-participants).

Details and vulnerability reporting: [`SECURITY.md`](SECURITY.md).

### Telling participants

Depending on your country and workplace, the people you transcribe may have to be told first
(GDPR in Europe). Two texts help, both in French and English:

- the **short message** for the call chat (Settings → Privacy → "Notify participants",
  editable), which the reminder copies at the start of each listening;
- the **detailed notice** below, for a meeting invitation: Settings → Privacy → "Copy the notice
  in French" / "Copy the notice in English" copies it with your own retention settings (the
  texts below use the defaults: temporary audio deleted after processing, transcripts kept until
  you delete them).

Adapt them to your situation (for example a contact address, or what happens with a confidential
meeting). They inform participants; they are not legal advice and do not replace your
organisation's rules.

```text
Notice: this meeting is transcribed

I use Khairan, a meeting assistant, to transcribe this meeting and prepare its minutes.

- Transcription runs on my computer: the audio never leaves it.
- Only text is sent, and only to the AI assistant I chose, to write the minutes.
- The temporary audio recording is deleted as soon as the meeting is processed. I keep a meeting’s audio only if I choose to be able to play it back; it then stays on my computer.
- The transcript and the minutes stay on my computer until I delete them.
- You can ask me not to transcribe you, or to delete this meeting’s transcript, minutes and audio: just tell me or write to me.
```

```text
Information : transcription de cette réunion

J’utilise Khairan, un assistant de réunion, pour transcrire cette réunion et en préparer le compte rendu.

- La transcription se fait sur mon ordinateur : l’audio ne le quitte jamais.
- Seul le texte est envoyé, et uniquement à l’assistant IA que j’ai choisi, pour rédiger le compte rendu.
- L’enregistrement audio temporaire est supprimé dès que la réunion est traitée. Je ne garde l’audio d’une réunion que si je choisis de pouvoir la réécouter ; il reste alors sur mon ordinateur.
- La transcription et le compte rendu restent sur mon ordinateur jusqu’à ce que je les supprime.
- Vous pouvez me demander de ne pas vous transcrire, ou de supprimer la transcription, le compte rendu et l’audio de cette réunion : il suffit de me le dire ou de m’écrire.
```

## Architecture

```
audio/KhairanAudio/   Swift sidecar: Core Audio capture (process tap of the call app,
                     HAL microphone), Silero VAD, Parakeet v3 and Canary ASR (FluidAudio),
                     diarization → JSON lines
crates/khairan-audio-linux/
                     Rust sidecar for Linux, same protocol: PulseAudio / PipeWire capture
                     (call app streams, microphone), WebRTC echo cancellation, Silero VAD,
                     Parakeet v3 and Canary ASR (sherpa-onnx), diarization, EDS calendar
crates/khairan-audio-windows/
                     Rust sidecar for Windows (preview, not run on a real machine yet):
                     WASAPI capture (call app process trees, microphone), same pipeline
crates/khairan-audio-common/
                     Rust: the system-independent part of these sidecars (protocol, models,
                     pipeline, filters, echo cancellation, WAV, recording import)
crates/khairan-core/  Rust: SQLite (WAL + FTS5), job queue, wake word, echo filter,
                     agent adapters, read-only policy, summary, context
crates/khairan-protocol/
                     Rust: wire types of the sidecar protocol, shared by the core and the
                     Linux sidecar
crates/khairan-llm/   local AI helper (`khairan-llm`, llama.cpp): writes summaries offline,
                     the JSON block constrained to its schema
crates/khairan-cli/   `khairan` CLI: ask, doctor, init, export, mcp, serve, replay, simulate
app/src-tauri/       Tauri 2 app (menu bar, notifications, global shortcuts)
app/ui/              Svelte 5 + Vite UI
agent/               the agent's instructions, playbooks and skill, read-only policy
fixtures/            45-minute synthetic meeting, fake agent CLIs and sidecar protocol golden files for tests
docs/                component contracts, agent adapters, spikes, handoff
```

## Development

```bash
make test        # Rust (unit, acceptance, perf), Swift (macOS), Vitest, Playwright
make serve       # UI + real core in the browser: the address it prints (http://127.0.0.1:4180/?backend=http&token=…)
make simulate    # replays the sample meeting through the whole pipeline (fake agent, .dev-home folder)
make dev         # app with hot reload, simulated sidecar, fake agent
cd app/ui && npm run dev   # the UI alone, with sample data
```

Component interfaces are described in [`docs/contracts.md`](docs/contracts.md), agent CLIs in
[`docs/adapters.md`](docs/adapters.md), the original plan in [`PLAN.md`](PLAN.md), the project
status in [`docs/HANDOFF.md`](docs/HANDOFF.md).

What Khairan 1.x keeps stable for your scripts and tools (`.khairan` files, the MCP server's tools,
the `khairan` CLI, team settings, exports) and what stays internal (the HTTP backend, the sidecar
protocol, the database schema): [`docs/contracts.md`, Compatibility](docs/contracts.md#compatibility).

## FAQ

**Is the app signed and notarized by Apple?** The published app is, from 2.0.0: it is signed with
an Apple Developer ID and notarized, and the install script keeps that signature. The script also
checks the package before installing it (its SHA-256 must be in the release's `SHA256SUMS`, signed
with the release key once the maintainer checked the package's GitHub artifact attestation).

An app you build from source (`make install`) is not notarized: it is signed on your Mac with a
certificate created once in your keychain ("Khairan Local Signing"), so macOS keeps the microphone
and system audio permissions from one build to the next (if that certificate cannot be used, it is
signed ad hoc and macOS asks for the permissions again after each install). See
[Installation](#installation) and [`SECURITY.md`](SECURITY.md#signing).

**Does it join the call as a bot?** No. It listens to your computer: your microphone and the
call app's audio. Nobody in the call sees it, which is why Khairan offers a message to tell the
participants. It captures audio only, never the screen or video.

**Which speech models does it use?** Parakeet v3 and Canary, run on your computer (FluidAudio,
with Silero voice detection, on macOS; sherpa-onnx on Linux). They are downloaded once, at
installation.

**What does it cost?** Khairan is free (MIT). Summaries and questions use the subscription of the
agent CLI you already have, or the local AI, which costs nothing. Khairan does not pass the
environment's API keys to the agent, so it never switches it to API billing unless you allow it.

**Windows?** Not supported yet: the port is in progress. A Windows audio sidecar exists
(`crates/khairan-audio-windows`: WASAPI capture of the call app and the microphone, the same speech
models, call detection and call titles, echo cancellation) but has not been run on a real
machine yet. What the port takes, with measurements of the speech models on Windows, is in
[`docs/spikes.md`, S6](docs/spikes.md#s6--windows-issue-946).

## Contributing

Contributions are welcome: open an issue to discuss before a large change, and run
`make test` before opening a pull request. The `main` branch only accepts pull requests with
green CI and **signed** commits (GPG or SSH). Code, commits, pull requests and technical docs
are in **English** (some older docs and comments are still being migrated from French).

How to contribute: [`CONTRIBUTING.md`](CONTRIBUTING.md). Project rules, including for coding
agents (Claude Code, Codex…): [`AGENTS.md`](AGENTS.md).
Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md).
Releasing a version: [`RELEASING.md`](RELEASING.md).

## Contributors

<a href="https://github.com/khairan-app/khairan/graphs/contributors">
  <img src="https://raw.githubusercontent.com/khairan-app/khairan/assets/contributors.svg" alt="Khairan contributors" />
</a>

## License

[MIT](LICENSE) © 2026 The Khairan contributors. Audio models and third-party libraries have their own
licenses: see [`NOTICE.md`](NOTICE.md).

---

<sub>Website: <a href="https://khairan.app">khairan.app</a></sub>
