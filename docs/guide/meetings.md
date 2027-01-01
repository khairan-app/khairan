*[← README](../../README.md) · [Français](meetings.fr.md)*

# Meetings

When you start listening during a call (Teams, Slack, Zoom, Webex, Discord, FaceTime, Google Meet…)
or an in-person meeting, Khairan transcribes it, and the meeting page reads as one document, with
the transcript in a side panel.

## Listening and transcription

- **Manual listening**: nothing is recorded without your action. When a call starts in a
  video-conferencing app, Khairan offers to listen; you start from the menu bar, ⌃⌥S (Ctrl+Alt+S on
  Linux and Windows) or the window. Stop with one click, the shortcut, or your voice ("*Hey Khairan, stop
  listening*"): listening ends at once. Stopped by mistake? "Resume listening", in the window that
  opens then or on the meeting's page, goes on with the same meeting, for 15 minutes after the stop
  and as long as no other one started. When the call a meeting started from ends, Khairan says so
  once, if the call does not come back within 30 seconds: a notification and the Live screen (and
  the island) say that the call has ended and that listening goes on, with a "Stop listening"
  button. Nothing stops by itself. While listening is paused, the message is hidden. Settings →
  Audio & transcription turns this notice off.
- **After a stop**: a window offers to write the summary now or later; it comes to the front when
  you stopped from elsewhere (menu bar, island, shortcut, voice). Context, documents and format are
  optional, folded behind one line. A confidential meeting does not show the window.
  - It also asks how the next meetings go: "Always write the summary" (written after the delay set
    in Settings → Summaries, without this window) or "Ask me every time". It asks until you answer,
    or until you choose in Settings → Summaries, and not when no agent can write.
  - "Don't ask again" turns the window off; no summary is then written on its own unless you choose
    so.
  - The last seven days' meetings left without a summary are listed on the home screen, three at
    most; "Hide" removes the ones shown.
- **Live transcription** on your computer, with your voice ("Me", microphone) kept apart from the
  others' (audio of the call app). Khairan listens to the microphone you chose in Settings → Audio &
  transcription, or else to the computer's default one; on Windows, without a choice, it moves to
  the one your call app uses. On a Mac, on Linux and up to version 2.1.1 on Windows, if that app
  uses another one than the default, choose the same in Khairan. If you start listening before the
  call, Khairan says that only your microphone is transcribed for now, and transcribes the others as
  soon as they are heard; up to version 2.1.1, it says so in red, after "tap_failed", although
  nothing is wrong. Pause, mute the mic in Khairan, delete a sentence, filter out sentences
  hallucinated from noise. Your vocabulary fixes the spelling of service, team and product names,
  and spelled-out acronyms are written as such ("p d f" → "PDF", "plan b" → "plan B").
- **First meeting** (on Linux and Windows, after version 2.1.1): when the transcription model is not on
  the computer yet, it is downloaded as soon as you start listening; when the connection is cut, the
  download goes on from where it was. You can stop before it is there: the meeting is recorded from
  its start, and Khairan then writes its text from the recording, then the summary you asked for. The
  meeting's page says where it stands and a notification tells you. If you quit Khairan meanwhile, it
  goes on when you open it again. If the model cannot be downloaded, the page says why and Khairan
  tries again by itself for a week, or at once with "Try again now". The recording is kept until its
  text is written or the meeting deleted.
- **Island** (macOS): while listening, a small black island at the top centre of the screen, merged
  with the camera notch (a pill below the menu bar on screens without one), shows that Khairan is
  listening and for how long. On hover: the latest sentences (a click opens the live transcript),
  Stop and Ask Khairan. It stays in sight over a full-screen app. Hidden while the Khairan window is
  in front, never any text during an aside or a confidential meeting; it can be turned off in
  Settings → Audio & transcription.
- **In-person meetings**: everything goes through the computer's microphone; speakers are told apart
  at the end of the meeting.
- **End-of-meeting re-transcription** with a more accurate model and a fixed language (the interface
  language by default): no more French/English mix from the live pass.
- **Speakers**: identified at the end of the meeting ("Speaker 1, 2…"), and renamable. If you resume
  a meeting, your names stay with their voices; a voice Khairan cannot tie to an earlier one gets a
  new number, for you to name.
- **If you quit Khairan or the computer shuts down**, during a meeting or right after it, the meeting
  keeps its text. Once Khairan is open again, its recording is transcribed again and its speakers are
  identified, as at the end of any meeting (but for a confidential one without a local summary, whose
  recording is not read again). Up to version 2.1.1, the recording could be deleted before that.
- **Remembered voices** (off by default): turn on « Remember people's
  voices » in Settings → Privacy. When you name a speaker after a meeting, tick « Remember their voice
  on this computer » (never ticked for you). In a later meeting, a voice that sounds like it shows the
  name with a question mark beside its speaker: press yes to name them, or no and it is not proposed
  again for that meeting. Nothing is named without your answer. It takes at least 30 seconds of speech,
  works best on a call or in a quiet room, and can be wrong or find nothing. In a meeting in the room,
  one aside is enough for no voice to be kept from it. The people concerned must agree. See
  [Privacy](privacy.md).

## Before and during a meeting

- **Meeting preparation**: upcoming meetings (planned in Khairan or read from the calendar: macOS
  Calendar; on Linux, GNOME Calendar / Evolution, Google or Microsoft 365 online accounts, and the `.ics`
  files and URLs you add in Settings; on Windows, those `.ics` files and URLs), invited participants to name the speakers, and AI-guided preparation (a few
  questions, then a written context). Starting to listen at the planned time picks up the prepared
  meeting.
- **Reaching the recording without looking for the phone app** (in development). On an iPhone, say "Record
  a meeting with Khairan" to Siri, or find "Record a meeting" and "New note" under Khairan in the
  Shortcuts app; the "Record a meeting" control can also go in Control Center, on the lock screen or
  on the Action button. On Android, add the "Record a meeting" tile to the Quick Settings: swipe down
  twice, tap the pencil, drag the tile up. Each only opens a page: nothing is recorded until you tap
  "Start recording".
- **Notes before a meeting**: write what you want to say, ask or check on the page of a planned
  meeting ("Prepare" on Today or in Meetings opens straight on them). When listening starts, they
  are the first lines of its notepad, marked "before", and the summary says what came of each one. A
  meeting you never listen to keeps them. "Attach to a planned meeting…", in the menu of a note,
  cites that note at the top. Writing notes never starts listening.
- **Points to raise**: a check box (`- [ ] …`) in those notes is a point to raise, with the lines
  indented under it as its details. Tick it during the meeting, and the live page counts them. The
  summary says which ones were covered, in a "Points to raise" card you can correct, and "Carry
  over" moves those left to a coming meeting, on your click only. The card stays in Khairan: it is
  not in the summary's text, exports or shared files.
- **Notepad during the meeting**: type notes on the Live screen while Khairan listens (or in the
  island on macOS). Each line is placed on the transcript's timeline and saved as you type; "Mark
  this moment" (⌘⇧M on the Live screen, ⌃⌥M anywhere) adds a line without typing; on the Live screen
  the cursor goes to it, so what you type next is its label (unless you are typing in another
  field). The summary follows your headings and lists, gives your notes more weight and quotes the
  passage each one relates to under "My notes". Notes typed during an aside stay out of it. They are
  in the Markdown and PDF exports, `.khairan` files (with the transcript) and search.

**Recall before a meeting.** The page of a planned meeting shows a brief: the open actions
(overdue first), what was decided last time and the questions left open, with a link to the meeting
they come from. In a project, it is the project's. Without a project, it comes from the previous
meeting of the same calendar series; without a series, from the last meeting with exactly the same
invited people, counting those of your calendar event who declined: they count while Khairan still
sees the event in your calendar, and if everybody had already declined when the meeting was
prepared, nothing is recalled. The brief then says "Last
meeting with the same guests", keeps every action still open from the earlier meetings so matched,
and names the meeting of each action that comes from another one than the last. Khairan does not
keep who declined a past meeting: it compares the people it kept, so such a meeting counts as one
without them.
« Today » says it in one line on your next meeting ("3 open actions, 2 decisions last time"), which
opens the brief; on a calendar event not yet prepared, that also prepares it, as "Prepare" does.
Nothing is shown when there is nothing to recall, a confidential meeting or one in the trash is never
recalled, and it is all computed on your computer, without AI.

## The meeting page

- **A meeting page that is one document**: your notes, the summary, the extracts and the requests
  follow one another on a single page (once the meeting has a summary, it comes first, with your
  notes folded right below), and the transcript opens in a side panel (beside the page, or over it
  when narrow) from a note's time or from a summary source, at the right sentence. Past two screens,
  a row of links to its parts stays at the top and shows where you are.
- **Speaking time** (transcript panel): each speaker's share and the total, worked out on your
  computer from the sentences' times. Until the speakers are told apart at the end of the meeting:
  you against the others. Asides, echoes and silences do not count; when two people talk at once,
  that moment is split between them. It follows a renamed speaker, a deleted sentence and the
  re-transcription; no AI call, nothing sent anywhere, shown for confidential meetings too, and not
  in the summary, the exports or `khairan mcp`.
- **Correct a sentence by hand** once the meeting is over (transcript panel, pencil): search,
  exports, `.khairan` files and a new summary read the correction; the transcribed text can be
  restored, the end-of-meeting re-transcription never undoes it, and the word you fixed can be added
  to the vocabulary in one click.
- **Play a meeting back** (optional, off by default): turn on "Keep the meeting audio" before or
  while listening (or for every new meeting in Settings → Privacy), then click a sentence of the
  transcript to hear it: play/pause, ±5 s, speed. One compact track (your mic and the call mixed,
  about 11 MB per hour), kept on this computer only: never in an export, a
  `.khairan` file, the MCP server or a summary, and never for a confidential meeting. For the whole
  time of an aside your microphone is silent in it (what the others said stays), and the sentences
  you said aside are cut out. "Delete the
  audio" on the meeting's page; it also goes with the meeting (once that one leaves the trash) and
  with the transcript retention. Sentences received in a merged `.khairan` file have no audio. Tell
  the participants the meeting is recorded.

## Extracts and chapters

**Extracts**: keep just the important moment of a meeting. In the transcript, "Choose a passage"
puts a checkbox on each sentence (Space ticks one, Shift+Space every sentence since the last one
ticked, Escape leaves); type an optional title or comment and "Save as an extract".

A marked moment of the notepad becomes one too (its button in the Notes section: the sentences said
30 s before and after it, its label as the title). Asides can never be chosen.

Extracts are listed in the meeting's "Extracts" section and in the project's "Notes and extracts" tab, and
Search finds them by title.

Each one can be copied or saved as text with its context line ("Weekly committee, 12 March 2026,
10:42–10:44"), as Markdown, or as a `.khairan` file (a short meeting holding only its sentences,
optionally protected by a password; the recipient opens it like any meeting file), renamed or
deleted.

When the meeting's audio is kept on this computer, "Export the audio…" also saves the passage as a
short audio file (`.m4a` on macOS, `.ogg` on Linux, `.wav` on Windows), only when you ask and where you choose: asides
are never in it, and it is never put in the `.khairan` file.

An extract points at its sentences rather than copying them: a retranscribed sentence or a renamed
speaker shows in it. Deleting a meeting hides its extracts with it until it leaves the trash; making
it confidential deletes them, and a confidential meeting has none. Nothing is sent anywhere: you
pass the text or the file on yourself.

- **Chapters and suggested extracts**: the summary also splits the meeting into topics, with no
  extra AI call (same agent, same policy). The transcript then shows a short table of contents and a
  heading at each chapter; a click jumps to it, and plays from there when the audio is kept.
  Chapters are in the Markdown and PDF exports of the transcript and in `.khairan` files, follow the
  summary (written again: new chapters; edited by hand: the same ones), and a chapter whose sentence
  is deleted is gone. The summary also suggests extracts for the moments behind its decisions and
  actions: "Keep" saves one as an extract, "Dismiss" drops it, and nothing becomes an extract
  without you. Asides are never in a chapter or a suggestion. A confidential meeting gets chapters
  only from the local AI, and never a suggested extract.

## Import

- **Import a recording**: an audio or video file (WAV, MP3, M4A/AAC, MP4/MOV, OGG/Opus, FLAC…)
  becomes a meeting: "Import" → "An audio or video recording…" in the Meetings window, or drop the
  file on it, or `khairan import <file>`. Title, date, project, confidentiality and context are
  asked first; transcription runs on your computer in the project's language (otherwise the
  settings'), with speakers told apart, and can be cancelled. Not while a meeting is being listened
  to: import once listening has stopped. Starting to listen cancels an import in progress (a live
  meeting cannot be redone, an import can): Khairan says so, and you start it again after the
  meeting. The file is neither copied nor changed, and no summary is written until you ask. On
  Linux and Windows, Opus and a few other codecs need `ffmpeg` (`sudo apt install ffmpeg`, or
  `winget install ffmpeg`; Khairan does not install it). On macOS, FLAC in Ogg and WebM/Matroska are not supported.
- **A meeting away from your computer**: record it with your phone's voice recorder or a dictation machine, once
  the participants know. Then send the file to your computer (AirDrop, a cable, Quick Share…) and import it as
  above. Khairan proposes the date and time of the recording, not those of the copy, when the file or its name
  gives them: check them before importing. Then delete the recording from the phone if you no longer need it.
  The [phone app](phone.md) (in development) records the meeting and writes its text itself.
- **Import a transcript** made by another tool: WebVTT (`.vtt`), SubRip (`.srt`), text (`.txt`, one
  `Name: sentence` per line, times optional) or Markdown (`.md`, kept as the meeting's notes; a «
  Transcript » section in it is read as the transcript). "Import" → "A transcript (VTT, SRT, text,
  Markdown)…" in the Meetings window, or drop the file on it, or `khairan import <file>`. Speakers
  keep their names, `Me` is you; the meeting has no audio. A Markdown file whose front matter gives
  an `id` is imported only once. No summary is written until you ask.
- **Import many transcripts at once, or your Granola history** (experimental): a folder of
  transcript files (sub-folders included), such as the Markdown files Granola export tools write, or
  the CSV file Granola sends from Settings → Profile → "Generate CSV" (title, date, attendees, your
  notes and Granola's summary as the meeting's notes, the transcript when the export has it).
  "Import" → "A folder of transcripts or a Granola export…" in the Meetings window lists what was
  found and lets you pick, or drop the `.csv` on the window, or
  `khairan import <folder or export.csv>`. Notes already imported are recognised by their Granola id
  and skipped. Khairan does not read Granola's own files (encrypted) and does not connect to its
  service: only what you exported, on your computer.
