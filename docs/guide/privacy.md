*[← README](../../README.md) · [Français](privacy.fr.md)*

# Privacy

- **Audio never leaves your computer.** Transcription runs locally. Temporary audio files are
  deleted once the meeting is processed: after the summary, written or failed, or as soon as a
  confidential meeting without a local summary ends (configurable retention, 0 days by default).
  The recording of a meeting whose text is still to be written (a first meeting stopped before the
  transcription model was there) stays until the text is there or the meeting is deleted, even once
  Khairan no longer tries by itself: it is all there is of what was said.
  The only other audio kept longer is the one you asked to keep to play a meeting back (off by default,
  per meeting): one compact file per meeting in the `audio/` folder next to the database (mode
  600), where your microphone is silent for the whole time of an aside and the sentences said aside
  are cut out, never for a confidential meeting (marking a meeting confidential
  deletes it), deleted with the meeting (when it is permanently deleted; up to 30 days in the
  trash before that), by the transcript retention or with "Delete the audio".
  It is in no export, `.khairan` file, MCP tool or prompt ([`docs/decisions.md`](../decisions.md), D-004).
- **Remembered voices** (Settings → Privacy, off by default): Khairan can remember how a person
  sounds, to propose their name in a later meeting. Only the voices you choose, with the box
  « Remember their voice on this computer » when you name someone. The people concerned must agree:
  in Europe a voice used to recognise someone is biometric data. A voice is kept as a short series of
  numbers, not as sound, in the `voices/` folder of this computer. It is in no backup, export,
  `.khairan` file, `khairan mcp` answer or prompt, it never goes to your other devices or to a
  company server, and it never goes to an AI. What waits for you to name a voice is erased after
  7 days. Remove a person in the list under the switch. A meeting made confidential takes back what was
  learnt from it. Never for a confidential meeting. More in [Meetings](meetings.md).
- **Notes outside meetings** (the "Notes" section) are stored on your computer like meetings.
  A confidential note never leaves it: no AI call, and `khairan mcp` answers "note not found"
  as for an unknown one. Only the non-confidential ones are readable by your agent, through
  `khairan mcp`, read-only. A note that cites confidential content (a meeting, an extract, a
  project, another note…) becomes confidential, and says which reference is the reason; only you
  make it public again, once no confidential reference is left. Exports and `khairan mcp` show a
  cited person as typed in the note, never looked up. With `khairan` ticked as a connector of
  Khairan's searches, your agent may read any public note while it answers: once a public note with
  text turns confidential or is deleted, a search still running is stopped, and the answers that may quote a
  note are no longer sent to an agent again nor returned by `khairan mcp` (you still see them).
- **The photos of a note** are kept as the camera made them. A photo may hold where and when it was
  taken. That goes with it to your other devices, into an export, into a Markdown folder, and when you
  share the photo itself. A note printed or saved as a PDF does not hold it.
- **« Dictate here »** (macOS and Windows, off until you pick its shortcut) types what you dictate into
  the app you chose; what that app then does with it is up to it. Nothing is typed into a password field;
  a terminal or a remote desktop, though, may not say that it asks for a password. Pasting instead, if you
  choose it on a Mac, goes through the clipboard, marked for this Mac only and not to be kept by clipboard
  managers (which may not all respect that), and never during a confidential meeting. More in
  [Notes](notes.md#dictating-where-the-cursor-is).
- **Everything is stored locally**: database `~/Library/Application Support/Khairan/khairan.db` on
  macOS, `~/.local/share/Khairan/khairan.db` on Linux, `%LOCALAPPDATA%\Khairan\khairan.db` on Windows
  (readable by your account only; on Windows, by the administrators of the computer too, as the rest of your files).
  No Khairan server, no telemetry, no account. On Windows, the part of Edge that draws the pages (WebView2) asks Microsoft for its
  own settings and updates, with nothing of what Khairan holds ([`SECURITY.md`](../../SECURITY.md)). Every file and folder Khairan keeps, and the ones you can add to customise it:
  [`docs/files.md`](../files.md).
- **Your other devices** get your notes, projects and finished meetings only if you turn that on in
  Settings → Sync: directly from one device to the other, or through your own online storage, encrypted
  either way. While your computer listens to a meeting, a linked phone also shows its title, never what is
  said there. Audio, asides and anything confidential never leave: [Sync your devices](sync.md).
- **Locking the phone app** (in development). On Android: Settings → Privacy → "Lock Khairan", off by
  default. Your face, your fingerprint or the phone's code is asked when the app opens, then when you
  come back after more than a minute. Notifications and widgets then show no title and no text. A
  recording in progress goes on, and its buttons work without unlocking. It is a door, not an
  encryption. On an iPhone, iOS does the locking: touch and hold the Khairan icon, then tap "Require
  Face ID" (or "Require Touch ID", or "Require Passcode"). What that app keeps, sends and asks access to
  is in its [privacy policy](../privacy-policy.md).
- **Delete everything** (Settings → Privacy) erases meetings, notes outside meetings, projects, saved repositories and
  connectors, remembered voices, the trash, backups and logs, and rewrites the database so no deleted text is left in it.
  On Windows and Linux the calendars you added in Settings go too, private addresses included, and on Windows what the part of
  Edge that draws the pages remembers of them. On Linux, the `calendars.txt` you wrote by hand and GNOME's calendars stay as they are.
  Other settings are kept; Claude Code and Codex sessions are cleaned, not the history of other agent
  CLIs (exact scope in [`SECURITY.md`](../../SECURITY.md)). If a program holds one of its files at that moment, the rest is erased and
  Khairan says what stays.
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
  summaries): see [`SECURITY.md`](../../SECURITY.md). Khairan shows a warning when you choose one of these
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
  table in [`SECURITY.md`](../../SECURITY.md#the-agent-only-reads)).
- **Tell participants** the meeting is being transcribed: Khairan offers a message ready to paste
  into the call chat (in the interface language until you edit it). Depending on your country and context, their consent may be required
  (GDPR in Europe). The reminder shows on the Live screen and in the menu bar panel; hiding it in
  one hides it in the other for that meeting. A longer notice for invitations: [Telling participants](#telling-participants).

Details and vulnerability reporting: [`SECURITY.md`](../../SECURITY.md).

## Telling participants

Depending on your country and workplace, the people you transcribe may have to be told first
(GDPR in Europe). Two texts help, both in French and English:

- the **short message** for the call chat (Settings → Privacy → "Notify participants",
  editable), which the reminder copies at the start of each listening;
- the **detailed notice** below, for a meeting invitation: Settings → Privacy → "Copy the notice
  in French" / "Copy the notice in English" copies it with your own retention settings (the
  texts below use the defaults: temporary audio deleted after processing, transcripts kept until
  you delete them). With « Remember people's voices » on, the copied notice has one more sentence:
the voice may be remembered on your computer, with their agreement, and is deleted on request.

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
