# Security

Khairan listens to your microphone and to the audio of your calls: security and privacy are at
the heart of the project. Please report any vulnerability responsibly.

## Reporting a vulnerability

- **Do not disclose** the vulnerability in a public issue.
- Use GitHub's private reporting (the repository's **Security → Report a vulnerability** tab)
  or write to **contact@khairan.app** with the subject "Khairan security".
- Describe the vulnerability, the version (`khairan --version` or Settings), the steps to
  reproduce it, and its impact.

We acknowledge reports within 7 days and aim for a fix within 30 days depending on severity.
You will be credited in the release notes if you wish.

## Supported versions

Only the **latest published release** (`vX.Y.Z`, listed on the repository's Releases page)
receives security fixes. A fix is made on `main` and ships in a new release: a published
release is never changed (`RELEASING.md`), and there is no maintenance branch for older
versions (`release/1.2` only carries the 1.2.x bridge that takes Sténo 1.x to Khairan 2.0,
`docs/decisions.md`, D-019), so an older version gets a fix only by updating. The app only ever offers the latest
release (Settings → Updates, `khairan update`). If you build from source, use the latest release
tag or the latest `main`.

## Security model

### What stays on your computer

On Windows, the folders named below are in `%LOCALAPPDATA%\Khairan` (the caches in its `cache`
folder). Where this page gives modes 700 and 600, that folder has an access list that names only you,
the system and the administrators.

- **Audio**: captured and transcribed locally (Neural Engine / GPU on a Mac, CPU on Linux and Windows).
  Never sent over the network. Temporary files (`~/Library/Caches/Khairan/<meeting>` on macOS,
  `~/.cache/Khairan/<meeting>` on Linux) are deleted once the meeting is processed (after the
  summary, written or failed, or as soon as a confidential meeting without a local summary
  ends), unless you chose a
  retention period (0 days by default). The recording of a meeting whose text is still to be
  written (a first meeting stopped before the transcription model was there) stays until the
  text is there or the meeting is deleted.
- **Kept meeting audio** (D-004, off by default, per meeting): when you ask Khairan to keep a
  meeting's audio to play it back, the two recordings are mixed into one compact file
  (`audio/<meeting id>.m4a` on macOS, `.ogg` on Linux, `.wav` on Windows, next to the database, mode 600). Your
  microphone is silent in it for the whole time an aside is on, and the private sentences are cut
  out; what the others said in the call meanwhile stays. Never for a confidential meeting or project (marking it confidential
  deletes the file), never in an export, a `.khairan` file, the MCP server, a prompt or the API
  data; only the meeting page's player reads it (the app's `stenoaudio:` scheme, main window
  only; `GET /api/audio/<id>` with the token for `khairan serve`). Deleted with the meeting when
  it is permanently deleted (a meeting in the trash, up to 30 days, keeps its file), by
  the transcript retention, with "Delete the audio" and by "Delete everything".
- **Remembered voices** (D-027, off by default): when you ask for it, Khairan keeps a voiceprint (a
  list of numbers that tells one voice from another, not sound; biometric data under the GDPR) of
  the people you chose, in `voices/` in the data folder (folders mode 700, files mode 600, not
  encrypted beyond your disk's own encryption). A voice not yet named waits 7 days at most. Never
  asked for a confidential meeting, never in the database, a backup, an export, a `.khairan` file, the
  MCP server, a prompt, the sync or a log. A file that cannot be read is set aside. An agent that can
  read your disk can read these files, as it can the database (see "What this does not cover"
  below). "Delete everything" removes the folder.
- **Data**: local SQLite database (`~/Library/Application Support/Khairan/khairan.db` on macOS,
  `~/.local/share/Khairan/khairan.db` on Linux, mode 600). No Khairan server, no telemetry. Your notes
  and meetings reach your other devices only if you turn that on
  ([Sync between your own devices](#sync-between-your-own-devices)).
- **Backups**: full copies of the database (transcripts, summaries, notes, requests, settings),
  mode 600, in `backups/` next to it (`~/Library/Application Support/Khairan/backups` on macOS,
  `~/.local/share/Khairan/backups` on Linux):
  - `steno-YYYY-MM-DD.db`, taken once per day Khairan runs: at most 7, none older than 7 days, or
    than the transcript retention ("Delete transcripts after N days") when it is shorter;
  - `avant-migration-v{N}-{timestamp}.db`, taken right before a database update: the last 2,
    none older than the transcript retention.

  Backups never outlive permanently deleted data for long: after you permanently delete a meeting
  or a note (from its trash, by emptying it, or once its 30 days there expire; also
  `khairan meetings delete`, or a blank note or planned meeting, deleted at once), or once the
  retention deleted transcripts, Khairan takes today's backup again and deletes every other one,
  pre-migration copies included. While Khairan runs (the app or `khairan serve`) it looks for such a
  deletion every minute, so permanently deleted data stays in the backups for about a minute; if
  Khairan was closed first, until about 20 seconds after its next start. While a deleted meeting
  (D-022) or note (D-018) is in its 30-day trash, it stays in the database and backups so it can be
  restored, and is hidden from lists, search, exports and MCP; no AI call is made about it. "Delete
  permanently" and "Empty trash" erase at once. The trash does not extend the retention chosen in
  Settings. A passage erased from a note stays in that note's
  history (D-020: 50 versions, 90 days at most, never read by an agent, the search, an export or
  MCP), so in the database and the backups; deleting the history (note menu → History) removes it
  from both, as deleting the note for good does. If today's copy cannot be written (full disk,
  `backups/` not writable), the older backups are kept, with what was deleted, and Khairan tries
  again every minute until one is written.

  A failed backup (full disk, `backups/` not writable) does not stop the rest of the
  maintenance: transcripts past their retention and old audio are still deleted. The failure
  is logged, notified once a day and shown by `khairan doctor` until a backup is written again.
- **Documents attached** to a meeting's context: their text is extracted locally and kept in
  the database; the original file is not kept. Reading one takes bounded memory: a document
  that would decompress to more than 200 MB, or an encrypted PDF (whose content cannot be
  checked first), is refused.
- **Files attached to notes** (outside meetings, #1095): each file is stored in `files/` next to
  the database (`~/Library/Application Support/Khairan/files` on macOS,
  `~/.local/share/Khairan/files` on Linux; folder mode 700, files mode 600), named by the SHA-256 of
  its content, so the same file attached twice is stored once; only Khairan's core writes there. The
  database keeps its name, type, size and the text extracted from it (as for a meeting's
  documents, to find it with the search). 20 MB at most per file.
  - **Deletion**: deleting an attachment directly removes the file at once when no other
    attachment has the same content. Deleting a note moves it to the 30-day trash (D-018), keeping
    its attachments' files on disk until the note is permanently deleted, the trash is emptied, or
    the 30-day delay expires (so restoring the note restores its attachments too). A crash in
    between is cleaned up by the maintenance pass (20 seconds after the start, then every 6 hours),
    which also removes temporary files left by an interrupted write. "Delete everything" removes
    `files/` and empties the trash.
  - **Backups**: the files are **not** copied into the database backups; only their rows (name,
    type, size, extracted text) are, and they leave the backups within a minute of permanent
    deletion, as a permanently deleted note does. A database restored from a backup finds the files
    still present, unless they were deleted since.
  - **Shown in the app**: only PNG, JPEG, GIF and WebP images (recognised from their content, not
    their name) are shown in a note; every other file (HTML, SVG, PDF…) is only served as a
    download, with `nosniff` and a sandboxing content security policy, so a web page or an SVG
    attached to a note never runs as a page with the app's commands. The app serves them to its
    main window only (`stenofile:` scheme); `khairan serve` behind its token (`GET /api/files/<id>`).
  - **On paper or in a PDF**: a photo (JPEG) goes there without what it says besides its picture,
    such as the place where it was taken, the day and the device. Elsewhere it stays as you added
    it: in the note, an export, a linked folder, your other devices, and when you share the photo
    itself.
  - **Opened in another app**: Khairan writes a temporary copy in a private folder of its cache
    (`~/Library/Caches/Khairan/opened` on macOS, `~/.cache/Khairan/opened` on Linux; mode 700, file
    mode 600, a confidential note's files included) under a cleaned name, and opens it with the
    system's default app. Only documents and media are opened; programs, scripts, `.app`,
    `.command`, `.desktop`, `.exe`, `.sh`, web pages, SVG, archives and documents with macros are
    refused (save them instead). The copies are removed when Khairan quits (or by the maintenance
    pass an hour later after a crash) and by "Delete everything". The app you open the copy with may keep its own
    history or recent-files list.
  - **Never sent to an agent**: Khairan puts no attached file, nor its text, in a prompt. `khairan
    mcp` lists a public note's attachments by name and size only, never their content or text,
    and nothing of a confidential note; a note's reference to another note's file reads as
    missing everywhere (the export, `khairan mcp`).
- **What draws the pages** (Windows): WebView2, a part of Edge, remembers them as a browser does, in
  `%LOCALAPPDATA%\app.khairan.app`. Khairan tells it not to keep what you type. The rest cannot be turned off, so
  Khairan takes it away each time WebView2 starts again, and with "Delete everything": the addresses of the pages
  shown, which hold the titles of the meetings and the words you searched, the list of the files saved as a PDF, and the
  report of a page that crashed, which may hold pieces of what it showed. What could not go, as a report still being written,
  goes at the next start, and "Delete everything" says that it stays. Khairan 2.1.0 and 2.1.1 left all of this there,
  what you typed included: the first start of a later version takes it away. What the pages keep by themselves (the theme, a
  text being typed, the last meetings opened) is in the same folder, in a file where WebView2 adds each change at the end, so that a
  text already sent or cleared can stay in it for a while: "Delete everything" erases this file too, and only the choices of display
  are written again.
- **"Delete everything"** (Settings → Privacy) deletes every meeting (transcript, speakers,
  notes, requests, summaries and their versions, decisions, actions, context, attached
  documents, participants), every note outside meetings (with its tags, references and attached files, `files/`), every
  project, the meetings' and notes' trash, the saved repositories and detected connectors,
  the pending jobs, the dismissed project suggestions, the automatic exports
  (`<folder>/<meeting id>.md` in the automatic export folder), the backups (`backups/`: daily and
  pre-migration copies), the agents' working folders (`runs/`), the temporary audio and the kept meeting audio (`audio/`), the remembered voices (`voices/`), and
  empties the log files (`logs/`). On macOS and Windows it takes back the notifications that the system still lists, which say the
  titles of the meetings. On Windows and Linux it also deletes the calendars added in Settings, with their private addresses
  (`calendars.txt` on Windows, `calendars-added.txt` on Linux), and on Windows what WebView2 remembers of the pages (above). On Linux, `calendars.txt`, which you write by hand, and GNOME's calendars are left as they are. This computer first leaves the devices it syncs with, which keep their data. The database is then rewritten (`VACUUM`) and its
  write-ahead log emptied, so the deleted text is left neither in `khairan.db` nor in
  `khairan.db-wal`. It keeps the settings (including your profile, the consent message, the
  excluded titles and summary templates), the downloaded audio models, the files you exported
  by hand (and any other file in the export folder), and what agent CLIs other than Claude Code
  and Codex keep in their own session history (see the next point). Files are removed, not overwritten: only disk encryption (FileVault, LUKS)
  protects the blocks they used on the disk. What a program holds at that moment (on Windows, a file it keeps open, or the folder it
  works in) is tried again for three seconds, then stays: all the rest goes, and Khairan says what stays. The window also forgets what
  it keeps by itself: the texts being typed, and the last meetings opened or hidden.
- **Your agent CLI's own session history**: the CLI you chose may keep what Khairan sent it and
  its answers (Claude Code under `~/.claude/projects/`, for runs that resume the meeting's
  session; Codex under `~/.codex/sessions/`, for every run, summaries included). Permanently deleting a
  meeting (alone, with its project, or with "Delete all data") also removes these session files
  for Claude Code and Codex: only files inside the CLI's own session folder that are one of the
  meeting's runs (the session id Khairan recorded, or the meeting's run folder recorded as their
  working directory), never a symbolic link. It is best effort: other files of the CLI (indexes,
  debug logs), the other agents' history, a meeting made confidential or whose transcript the
  retention deleted are not cleaned, nor the runs that could read a note later made confidential
  or deleted (Sténo only stops resuming those sessions, next point); the CLI's own retention
  applies (see `docs/adapters.md`).
- **Summaries, translations and note rewrites by the local AI** (optional, Settings → AI agent → Local AI): the model
  runs in a separate helper process (`khairan-llm`, llama.cpp) started by the core at a lower
  priority. It gets the same text a cloud agent would get for the summary, translation or note rewrite, has no tool, no
  connector, no shell and no network access, and its answer goes back to the core only. Nothing
  leaves the computer. It writes summaries, translates them and transcripts, and rewrites notes on request only (D-007, D-016, D-024, D-026): the core refuses to run it for anything else
  (questions, correlation, action checks, project status), whatever asks (app, menu bar panel,
  CLI, HTTP backend). The rule is on the kind of job a run is for (`report`, `translate_report`, `translate_transcript` and `rewrite_memo` only), not on the
  settings: any other use stays refused.
  - The helper holds no network code (CI checks its symbols and libraries), receives the request
    on its standard input (no file keeps it), runs at a lower priority and is the first process
    the kernel stops when memory runs out (Linux). Text written in a transcript, a title or a
    document can never become a control token of the model's chat template (`[INST]`,
    `[SYSTEM_PROMPT]`…): only the template's own text is read as such.
  - A release build only runs the helper installed with Khairan (next to the app, or in its install
    folder), never one found through an environment variable or the `PATH`.
  - A model file is used only with the size, SHA-256 and modification time recorded when it was
    downloaded and checked; Settings and `khairan doctor` warn when the catalogue is replaced by
    `agent/local-models.json` in the data folder.
  - **Only the summaries are local when the summary is the only use set to the local AI**: with a
    cloud agent for searches, automatic correlation and the project status still send those
    summaries to that agent, as with any other summary.

### What leaves your computer, and to whom

- Only **text** (transcript excerpts, notes, context, text of attached documents) is sent, and
  only to the **AI agent CLI you chose**, which forwards it to its vendor under its own terms (your own
  other devices, if you link some, are [another matter](#sync-between-your-own-devices)).
  This happens: when you ask (spoken or typed command, writing a summary), after a meeting if you
  turned automatic summaries on, and for correlation if it is enabled.
- **Confidential meeting** (or project): no AI call that leaves the computer, neither search nor
  summary; its excerpts are never used as context for questions about past meetings, and the
  local MCP server (`khairan mcp`, opened read-only) neither lists nor returns it. With a local
  model downloaded and « Compte rendu local pour les réunions confidentielles » on (Settings →
  Privacy, on by default), its summary is written by the local model, never by the agent you
  picked nor by the quota backup agent (D-001 in `docs/decisions.md`). The core checks this
  right before the run, on the adapter it resolved: a confidential summary that would reach any
  other adapter is refused. Correlation, questions, action checks, project status and the
  automatic export stay off, and its actions and decisions are never carried into the project's
  other meetings. The project's Markdown export (Projects → Export) leaves confidential meetings
  out, and a notification never shows a confidential meeting's title.
- **Translation of a summary** (#1028): on request only, the meeting's summary is sent, alone and as
  data, to the agent that writes its summaries, with no tool, connector or repository. The answer is
  kept only if it has the summary's headings, lists, links and addresses; the summary never changes.
  For a confidential meeting or project, the local AI only, decided when the job runs: a meeting made
  confidential while another agent translates has that run cancelled and its text dropped (D-024). A
  translation already written stays, like the summary it comes from.
- **Translation of a transcript** (#1028, D-026): on request only, in several requests, after the app
  has said how many sentences and requests and which agent gets them. Only the text of the sentences
  is sent, as data: never an aside, an echo, a name, a speaker or a time, with no tool, connector or
  repository. The same agent rules as the summary's translation, decided again when each request
  leaves; a meeting made confidential during a request has that run cancelled and its text dropped,
  and what was already written stays. The transcript never changes.
- **Confidential note** (outside meetings): a note is confidential through its own switch,
  through its project (a note filed in a confidential project is, and stays so if the project is
  deleted, moved or made public), or through what it cites: a note citing a confidential meeting,
  project or note, or an extract, action or decision of a confidential meeting, becomes
  confidential, and so do the notes citing it, in turn. This is checked whenever a note is saved
  and whenever a meeting's or a project's confidentiality changes (a `.khairan` import included). A
  note never becomes public on its own: only you make it public, which is refused while its
  project is confidential or one of its references still is. A confidential note makes no AI call
  that leaves the computer: on request only ("Rewrite"), the offline local AI may rewrite it
  (D-016); if no local model is ready, the action is disabled and refused. Your agent reads public notes only through `khairan mcp`
  (when you use it, or when `khairan` is ticked as a connector of Khairan's runs), so a public note it
  reads reaches its model like any text it reads; `khairan mcp` neither lists nor returns a
  confidential one: `list_notes` leaves it out before the page is
  cut, and `get_note` answers « note introuvable » exactly as for an unknown id. "Export as
  Markdown" writes a confidential note too, since you asked for it. An agent that can read your
  disk is not stopped by this (next point).
  What `khairan mcp` does let through (accepted): a note's id is never given to another note, so a
  gap in the ids `list_notes` answers (1, 2, 4) tells your agent that a note 3 exists or existed.
  That id says nothing of the note: not its title, text, tags or project, nor whether it was
  deleted or is confidential (both answer the same); ids follow creation order, so at most it
  was created between its neighbours. `khairan mcp` runs on this computer and only reads.
  **When a note turns confidential or is deleted** (its switch, its project made confidential,
  a move or a merge into a confidential project, a reference that became confidential, a `.khairan`
  import), in the same transaction: the remote AI jobs that belong to it are cancelled (all jobs
  removed with a deleted note), and the remote runs about it are stopped and their result dropped,
  even if it comes anyway (an offline local-AI rewrite stays on the computer, D-016, and still
  stops if the note is deleted). A run with
  `khairan` (or Sténo 1.x's `steno`) among its connectors could read any public note, and which ones it read is not known: it
  is stopped when any note it could have read (public and not empty) turns confidential or is
  deleted; an empty note, or one that was confidential already, changes nothing. A question's
  answer written by such a run is then no longer sent to an agent again (follow-up questions, summaries) nor returned by
  `khairan mcp` (`get_meeting`); you still see it in the app. The agent sessions of the meetings
  where such an answer was given are no longer resumed. Not covered yet: what a correlation or an
  action check wrote with `khairan` ticked (the correlation section of a summary, an action's
  evidence) stays as written (#1191). What the agent already read went to its vendor: Sténo
  cannot take it back. The quota backup agent is never handed a job of a confidential note.
- **What this does not cover: an agent that can read your disk.** The rule above is about the
  runs Khairan makes **for** a confidential meeting. A run for another, ordinary meeting is given
  nothing of it, but some agents can read any file your account can, including Khairan's database,
  its backups and the files you exported by hand, which hold meetings in clear text. Text planted
  in what the agent reads (a transcript, a document: prompt injection) could lead it to open
  them, and what an agent reads goes to its vendor. Khairan does not prevent this: it warns you
  when you choose one of these agents (Settings → AI agent, a project's settings, the first-run
  setup, `khairan init`), without blocking or asking for confirmation (D-002 in
  `docs/decisions.md`):
  - Codex: every run, summaries and notes included (its read-only sandbox allows any read);
  - Grok Build and Antigravity: every run (Khairan does not limit what their file tools read);
  - OpenCode: searches and correlation (Khairan turns its tools off for summaries and notes);
  - Gemini CLI: whatever its own workspace rules allow, which Khairan does not check;
  - a custom command: not controlled.

  To keep confidential meetings out of an agent's reach, choose Claude Code, whose reads Khairan
  checks, for every use that goes to a cloud agent (the local AI can write the summaries), and
  do not tick a repository that holds Khairan's data or your exports.
- **Asides**: the private transcript and the requests made in an aside appear neither in the
  summary, nor in the export, nor in `khairan mcp`, nor in the menu bar's recent requests; they
  do not resume the meeting's agent session, are never replayed to a public request, a note
  dictated in an aside stays private, and an aside's notifications show no text.
- **« Dicter ici »** (off until you pick its shortcut, macOS and Windows): what you dictate is typed into
  the app (on Windows, the window) that was in front when you released the shortcut, and into no other; never
  into a password field (a terminal or a remote desktop does not say when it asks for one), never with a line break or a tab. On a Mac you may have it pasted through the
  clipboard instead, marked for this Mac only and put back afterwards; never during a confidential meeting. Its text
  goes to no agent, no log and no other window of Khairan ([`docs/decisions.md`](docs/decisions.md),
  D-037).
- **Switching to confidential mid-meeting**: the meeting's pending jobs (summary, correlation,
  export, requests) are cancelled, running agent runs are stopped, and automatic export never
  writes a confidential meeting.
- **Shared meetings (`.khairan` files)**: Khairan only writes the file (`khairan export <id> --format
  khairan`) and reads one you give it (`khairan import`); nothing is sent anywhere, you pass the file
  on yourself. A confidential meeting is never exported; the file holds no audio, notes, requests,
  context, documents, asides, echoes or participants' emails, and the transcript only when asked.
  The summary's links to code and tools and the actions' checks are in it with https links only: a
  link to code or a tool without one is left out.
  A whole project may be shared the same way (`khairan export-project`, "Share the project" in the
  app): its template (never repositories, connectors or documents) and its non-confidential
  meetings, written as above; its confidential meetings are left out and named to you before the
  file is written, and a confidential project is never exported. On import, a project's template
  never widens your own settings (no automatic correlation, never the template's agent, a retention
  only within yours), exactly as a TOML project template.
  A received file is untrusted input: its size (32 MB), number of entries (2,100) and of meetings
  (one, or 2,000 for a project) and what it decompresses (128 MB, each entry read with a bound) are
  limited, every field is checked
  (identifiers, dates, counts, lengths, links: https only) and names lose their line breaks and
  control characters before they can reach an agent prompt (longer texts keep only line breaks and
  tabs); nothing in
  it is run, and the import makes no AI call and queues no job. Imported meetings keep the
  confidential flag you choose (or their project's). A meeting file you merge into one of your
  meetings instead (`khairan import --merge-into`, "Merge with an existing meeting" in the app) only
  adds to it (nothing of your meeting is removed, its confidentiality stays yours, and a file whose
  title has one of your excluded words only goes into a confidential meeting); the merge itself makes
  no AI call and then queues a new summary of that meeting exactly as "Regenerate" does: for a
  confidential meeting, only the local AI writes it. The sender's name in a file is free text and
  proves nothing and nothing depends on it: a newer file replaces a meeting imported before, or adds
  its new content to the meeting it was merged into, only when you explicitly ask for it (`khairan
  import --update`, "Update" in the app).
  A file opened from the OS (double-click, "Open with") is checked like any `.khairan` file: only a
  regular `*.khairan` file is read, with the same bound, and nothing is imported without a click in
  the window that shows what it holds.
  **Several at once (`.zip`)**: sharing the meetings or projects checked in a list (`khairan
  export-selection`, "Share…" in the selection bar) writes one `.khairan` file per meeting or project,
  each exactly as when it is shared alone (same exclusions; the optional password protects each
  file on its own), in one zip archive; what cannot be shared is left out and named before the
  archive is written. A received archive is untrusted input too: its size (32 MB), its number of
  entries (1,100) and of files (500), and what its entries and their files decompress (64 MB and
  512 MB in all) are limited; only its `*.khairan` entries are read (an archive inside it refuses
  it), each one is checked like a file received alone, nothing is imported without a click, and it
  is never merged into your meetings. With a password, the names of the files in the archive
  (`<meeting id>.khairan`, a project's name) stay readable without it, as a single file's name does.
  **Optional password**: the sender may protect the file with a password (8 to 1,024 characters,
  used as typed; `--password-file` in the CLI, never on the command line). The whole file is then
  encrypted with XChaCha20-Poly1305 under a key derived with Argon2id (64 MiB, 3 iterations, a
  random salt and nonce each time), its header authenticated with it (`docs/contracts.md` §5,
  Protected files). What it protects: the file's content in transit, wherever the file goes before
  the recipient opens it (email, chat, a shared folder, a lost USB stick). What it does not protect:
  the recipient's copy once imported, which is stored like any other meeting in their database; the
  sender's own meeting; the file's name (`<meeting id>.khairan`, which holds the date and the title's
  first words; a project's name for a project file) and its approximate size; and the password
  itself if it travels with the file. There
  is no recovery: a forgotten password leaves the file unreadable, and the sender must share it again.
  A wrong password and a damaged file get the same answer. The costs written in a received file's
  header are checked before anything is derived (at most 256 MiB, 10 iterations, 4 lanes), so a
  crafted file can neither make Khairan allocate nor compute for long. The password is never stored or
  logged; the derived key and the password buffers Khairan holds are wiped from memory once used (the
  interface keeps the password only until the file is imported or its window closed).
- **Automatic export**: a meeting made confidential (directly or through its project) or deleted,
  including by "Delete all data", loses its exported file `<folder>/<meeting id>.md`; an export
  that was being written when it switched removes the file it just wrote. Nothing else in the
  folder is removed. Making it non-confidential again exports it again.
- The **audio models** are downloaded on first use, or ahead of time by `make install` and by
  the macOS installer (`khairan-audio --prefetch-models`). No data is sent during this download.
  - macOS: from Hugging Face (`huggingface.co`, the `FluidInference/…` repositories listed in
    `NOTICE.md`), through the FluidAudio library. Integrity is left to FluidAudio: Khairan pins no
    checksum. With the version Khairan builds with (0.18.5), the speaker identification model is
    fetched at a fixed repository commit and the others from the `main` branch, over HTTPS; a
    new download is checked for its size, not against a checksum;
  - Linux and Windows: from a release of this repository that holds nothing else
    (`https://github.com/khairan-app/khairan/releases/download/models-1/…`, exact copies of files of
    the sherpa-onnx project; GitHub does not let them change), over HTTPS. The certificate of the site
    is checked against the authorities that your system trusts and Mozilla's list, built in: a new
    Windows does not know yet all those it trusts. The SHA-256 of each of the five downloads is
    pinned in Khairan (`crates/khairan-audio-common/src/models.rs`): one that does not match is
    refused and nothing of it is kept. Once installed, the files are not checked again.
- **Calendar subscriptions** (Linux and Windows): the `.ics` addresses added in Settings or written by hand, in the
  data folder (`%LOCALAPPDATA%\Khairan\calendars.txt` on Windows; on Linux, in `~/.local/share/Khairan`, `calendars-added.txt`
  for those of Settings and `calendars.txt` for yours, which Khairan never writes), are fetched
  over HTTPS only, redirects included (a plain `http://` entry is ignored), only when the calendars are
  asked for: once read, not again for 10 minutes; after a failure, the next time they are asked for once
  1, 5, then 15 minutes have gone by. Nothing else is sent with
  the request. They go through the proxy of the environment
  variables and, on Windows when there is none, the one Windows is set to use (a PAC script is told
  the computer's name of the address only). An address with a user name or password is not accepted
  from Settings, nor fetched on Windows; one that you wrote by hand on Linux is fetched as before, and shown without them.
  A private calendar address is a secret: it is kept in that file only, readable by you alone (on Linux, `calendars.txt` keeps
  the rights that you gave it: `chmod 600` makes it yours alone),
  never in the database, so no export, backup, synchronization, phone, search, `khairan mcp` or
  agent request holds it; once saved, the app gives back the computer's name only, and neither the
  log nor an error repeats it. The file is not encrypted: a program running under your account
  can read it, and so can a copy of the whole data folder. Calendars are added and removed one by
  one from the app on this computer only; `khairan serve` refuses both, but whoever holds its token
  can still ask it to delete everything, the calendars added in Settings included. On Linux, a calendar is read only from a
  file: a named pipe, a device or a folder is not opened, and a `.ics` file on a disk that no longer answers
  holds neither the other calendars nor the listening. The two lists themselves are in the data folder: on a disk that no longer
  answers, reading them waits, as for all that Khairan keeps there. On Windows a calendar file is opened only from a drive of this
  computer: opening a network path (`\\server\…`) would hand your Windows identity to that server.
  The links on the way are checked just before the file is opened, not by the opening itself: an
  account that can replace a folder or the file of that path (a shared folder), and may create
  symbolic links (an administrator, or any account in Developer Mode), could put one that leads to
  the network between the two. Keep a calendar file in a folder that only you can change.
- **Local AI models** are downloaded from Hugging Face only when you ask for one in Settings
  (never at install time), with `curl` (your system's certificate settings apply);
  their SHA-256 is checked against the catalogue (`agent/local-models.json`) before the file is
  kept, and a file that does not match is deleted. `curl` runs with https only (redirects
  included), without the user's `.curlrc`, and stops beyond the catalogue's size; the download is
  refused when the disk lacks room. No data is sent during this download.
- **Updates**: at startup and then every 6 hours, Khairan reads the latest published version
  from GitHub's public API (`api.github.com`) or, when it refuses because too many requests come from
  the same network, from the page of the release (`github.com`), with no authentication and no personal data:
  the releases of `khairan-app/khairan`, or of `GetSteno/Steno`, its name before, while the former has none
  (D-015).
  This can be turned off in Settings → Updates. Only the latest release is offered, and it is
  installed when you click "Install" (or `khairan update --install`), or by itself if you turn
  on automatic install (off by default); never during a meeting. A failed install leaves the
  running version in place. It is installed in one of two ways:
  - **Prebuilt release** (installed with `scripts/install.sh` or the `.deb`): the app runs the
    copy of `scripts/install.sh` embedded in the version already installed. It downloads the
    package, `SHA256SUMS` and `SHA256SUMS.sig` from the release on `github.com`
    (`khairan-app/khairan/releases/download/vX.Y.Z/`, or `NakileSolutions/Steno`, where versions up
    to 1.0.1 were published: `docs/decisions.md`, D-010), and installs the package only if its
    SHA-256 is listed in `SHA256SUMS` and that file is signed by the release key the script
    carries (`ssh-keygen -Y verify`, namespace `steno-release`; the same key as
    `crates/khairan-core/release-signers`, kept identical by a test). Nothing is installed if a
    check fails. On Linux, `apt-get` installs the `.deb` as root (from the app, `pkexec` asks for
    your password; from a terminal, `sudo`). On macOS the app is replaced in the folder it runs
    from: a release signed with Apple Developer ID (from 2.0.0) keeps its signature, an older one
    is signed on your Mac with the local identity (see [Signing](#signing)); then the speech models
    are downloaded if they are missing. On Windows the app does these checks itself, without the
    script (`crates/khairan-core/src/updates/windows.rs`), and runs the installer once you restart or
    quit Khairan, after checking its SHA-256 again. Versions published before 0.7.1 have no signed
    `SHA256SUMS`: the script installs one only when you ask for it by hand (`sh install.sh
    0.6.0`; the app never offers an older version), after checking its GitHub artifact
    attestation with the GitHub CLI (`gh attestation verify`: built by `release.yml` from the
    version's tag).
  - **Built from source** (`make install`): installing fetches the version's tag into your
    clone (`git fetch`) and rebuilds locally, only if the clone tracks the official repository,
    the version is exactly `X.Y.Z`, the tag carries this name in its header and is SSH-signed by
    the release key known to the app (`crates/khairan-core/release-signers`; the signature is
    checked by the app itself, in Rust, without GPG, `ssh-keygen` or your git configuration:
    Ed25519 keys only, namespace `git` exactly, canonical signature encoding), its code is at this version, and it is on `main` and newer than the sources;
    exactly that commit, unmodified, is built. The build downloads its dependencies from their
    registries (crates.io, npm, GitHub). When the sources cannot be updated, the app offers the
    prebuilt release instead, only after you confirm.

  The release key never goes to GitHub: the maintainer signs on their own computer with
  `scripts/sign-release.sh`, after checking the signed tag and each package's GitHub
  attestation (`RELEASING.md`). An imported team setting cannot enable automatic
  install, API keys or automatic correlation, change the agent or remove an excluded meeting.

**Hosts Khairan contacts**, for a proxy or firewall allowlist (the agent CLI you chose reaches
its own vendor, under its own configuration, and is not listed here):

| Host | When |
|---|---|
| `api.github.com` | Update check (at startup, then every 6 hours, unless turned off) |
| `github.com` | Update check, when `api.github.com` refuses for its limit; `install.sh` and `install.ps1` run without a version, to find the latest release; installing or updating the prebuilt release (package, `SHA256SUMS`, `SHA256SUMS.sig`); Linux and Windows audio models, and those of the phone app (the `models-1` release); `git fetch` of an update built from source |
| `release-assets.githubusercontent.com` | Where `github.com` redirects release downloads (observed in December 2026; GitHub may change it) |
| `huggingface.co` and its download CDN (`*.hf.co`, observed in December 2026) | macOS audio models; local AI models, only when you download one in Settings |
| The `https` addresses of your calendars (and where they redirect) | Linux and Windows, only for the calendars you added in Settings or listed by hand |
| `go.microsoft.com` (and where it redirects) | Windows, the installer, only on a computer without WebView2, the part of Edge that draws Khairan's pages |
| `config.edge.skype.com`, `edge.microsoft.com` | Windows, WebView2 by itself: its settings when it starts, then the updates of its parts (observed in January 2027) |
| `tuf-repo-cdn.sigstore.dev`, `tuf-repo.github.com` | Only `sh install.sh <version>` for a version before 0.7.1: the trust roots the GitHub CLI fetches for `gh attestation verify` |

The update check, the updates, the local AI models, the audio models on Linux and Windows, and the calendar addresses
go through the proxy that the environment gives (`HTTPS_PROXY`, `ALL_PROXY`). On Windows, when it gives none, they go through
the one that Windows is set to use, written in its settings or told by a script (PAC); directly when none of these
takes a connection, and so do the audio models when the address of the proxy is an IPv6 one. Khairan does not sign in
to it with your Windows session: any network could then pretend to have a proxy, and ask who you are.

What WebView2 says to Microsoft there is its version, those of Windows and of its own parts, the kind of computer and of processor,
the day it was installed and a number drawn at random that it keeps; nothing of Khairan's. It also follows Windows' setting for diagnostic data, and an
app cannot turn that off ([what Microsoft says of it](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy)).
Khairan turns off what an app can: the check of the addresses by SmartScreen, and the reports of a page that crashed.

### Sync between your own devices

Off until you turn it on in Settings → Sync (D-023). Your devices then exchange your notes, projects and
finished meetings with one another, and with nobody else: there is no Khairan server and no account, and
Khairan never looks for devices on the network. The exact rules are in
[`docs/contracts.md`](docs/contracts.md), §10; what it does for you is in
[Sync your devices](docs/guide/sync.md).

- **What never leaves**: audio, kept or not, and the sound and video files attached to a note; the
  content of a confidential note, meeting or project; asides, and that there is one; the private lines of
  a meeting's notepad; a meeting that is not finished, but for the two cases below. Of something confidential that another device
  already had, only its lock, that it went to the trash and its deletion are told. What is sent is read in
  the same transaction that checks its lock, so nothing leaves between the two.
- **Linking a device** takes a code that one of yours shows: good for 10 minutes and for one device, and
  over after 5 wrong ones. Whoever has it while it is good can join and read what the devices exchange:
  send it to yourself only. The devices of the group are all listed in Settings → Sync, on each of them.
- **Keys**: each device makes its own key (Ed25519), kept with the one the group shares in
  `sync/identity.json` of the data folder, readable by you only; neither is in the database nor in its
  backups. A data folder copied to another computer does not sync until that computer is linked with a key
  of its own.
- **Directly between devices**: one TCP port, open while this way is on. TLS 1.3 only, where each side
  proves its key; a device outside the group can only present a code (4 KB at most are read from it) and is
  refused without it. Tailscale, when you use it, only carries these connections.
- **Through your online storage**: files sealed on your computer (XChaCha20-Poly1305) before they are
  written in the folder. The service sees their names, sizes and times, so how many devices there are and
  how much they change, never what they hold. A file that was cut, moved, renamed or that comes from
  another group does not open. What was deleted, made confidential or taken back since is in no file any
  more about a day later, once Khairan is open on the device that wrote it; the service may keep older
  versions of its own, still encrypted.
- **Removing a device** stops every exchange with it, and it keeps what it already has. The key of the
  online storage does not change: a lost computer that still reaches that storage can still read it, so
  take away its access in the settings of the service too.
- **What arrives is data**: it is checked and bounded before anything is written
  (`crates/khairan-core/src/inbound/device_sync.rs`), and starts no AI call, no notification and no export.
  Many deletions at once wait for your answer.
- **A linked device can have the AI of your computer work**, for two things that the phone app, not released yet, asks for when
  you do ([the phone app](#the-phone-app)). A meeting's **summary** (D-025): the computer runs its AI once on what it has of that
  meeting, and no text comes with the request. The answer to a **question** (D-023, point 10): the question comes with the text of its
  meeting, even one that goes on, your notes in it and its summary, never with an aside, a private line or anything confidential.
  The AI then works as if you had asked on the computer: the one you chose, with your connectors, read only, with the same limit of
  tool calls, and never on what is confidential on the computer. So whoever holds a linked phone, unlocked, can read what that
  AI can read. Taking the phone out in Settings → Sync ends that at once, and stops the answers under way. Khairan keeps
  neither the question nor the answer on the computer: only the AI's own program may, as for your other questions.
- **What your computer listens to is shown on your phone** while the phone app is open: the title of the meeting, its project,
  the app of the call, since when, and whether it is paused. Not a word of what is said, nor who is there, and nothing at all of a
  confidential meeting, nor that there is one. A question put about it from the phone is answered from what the computer has. It
  goes directly from one to the other, never by the online storage, and is written on the phone only once you asked something.
- **A folder or a git repository** (the third way) encrypts nothing: notes are Markdown files there.
  Confidential ones are never written in it, but the history of the repository, or a backup of the folder,
  may keep an earlier version of a note made confidential since.

### The phone app

Not released yet. It is the same core, with its own database in the phone (`docs/contracts.md`, §11), and no Khairan server
or account either. What is said above holds there. Its [privacy policy](docs/privacy-policy.md) says, for its users, what it
keeps, what leaves it, and what it asks access to. Besides:

- **Before a computer is linked**, its page says what the devices will share, and what never leaves: sound and anything
  confidential.
- **No AI agent runs on the phone.** A summary, or the answer to a question, is asked of a linked computer, whose own AI reads
  the text of the meeting and the notes taken in it and, for a question, whatever else it may read there, such as your past
  meetings. Before the first one, the phone names that AI and the company that receives what it reads, as the computer says them, and
  asks for your agreement; it asks again when another AI may read. A local AI sends nothing, and nothing is asked for it. You take it
  back in Settings → Privacy: the questions without an answer are given up,
  and so are the summaries that no computer has started. Neither the question nor its answer goes to your other devices, and the notification
  that an answer has come says which question it is about, never the answer. On an iPhone that records, the Dynamic Island
  shows the beginning of the answer for a few seconds while you use another app: never on a locked phone, nor while its screen is
  shared or recorded. One setting turns off both.
- **The sound of a meeting never leaves the phone**, which writes the text itself: with the engine of iOS on an iPhone, with a
  model inside the app on Android. Recorded by your watch, it goes from the watch to the phone beside it, by no server, and
  is erased from the watch once the phone has it.
- **A question put from your watch**, about the meeting the phone records, follows the same rules, and none leaves before you
  agreed on the phone. One that you say to the watch stays there until you touch “Send”, and is erased if you go back; the phone
  writes its text and erases its sound, and only that text goes to the computer. The watch shows your last questions and the
  beginning of their answers, nothing about a confidential meeting, and no answer while your wrist is down.
- **What it downloads**: that model on Android and the file that tells the voices apart, from the `models-1` release, checked
  as on Linux; on an iPhone, iOS gets the model of your language from Apple. The phone app does not look for updates.
- **No measure of how it is used**: on Android, Khairan turns off the usage statistics that the system's WebView would send to
  Google for the users who share their diagnostics. Neither the phone app nor the watch app asks Google Play services for a font,
  which a library of Android does each time an app starts unless it is told not to. The WebView asks them for its own ones when it
  starts, whatever the app and its pages (Chromium, `FontUniqueNameLookupAndroid::Init`), and an app cannot turn that off.
- **Backups**: its data is left out of the backups of iCloud and Google, and Android copies none of it to a new phone. A linked
  computer is the other copy.

### The agent only reads

Khairan asks every agent CLI to stay read-only, but each one enforces only what its own options
allow. Only Claude Code goes through Khairan's own check (the `policy-hook` below); for the other
agents, the limits on what they read and the tool-call budget are only stated in the prompt.

| Agent | Writing files | Shell | Reads limited to the ticked repositories | Repository exclusions | Tool-call budget | Connectors (MCP) |
|---|---|---|---|---|---|---|
| Claude Code | Denied (write tools refused, hook) | Allowlisted read commands; options, expansions and paths checked by the hook | Yes, checked by the hook (symbolic links resolved) | Yes, on direct reads (see below) | Yes, counted by the hook | Ticked connectors only; only tools named as reads or as queries (a query's text is not checked), checked by the hook |
| Codex | Denied (`--sandbox read-only`) | Any command, inside the read-only sandbox (no file written, no network) | No: the sandbox can read the whole disk | No | No, prompt only | None (`-c mcp_servers={}`) |
| Gemini CLI (experimental) | Denied by the CLI (tools that need an approval are refused in non-interactive mode) | None (refused by the same rule) | Not by Khairan: the repositories are passed with `--include-directories`, and any further limit is Gemini CLI's own | No | No, prompt only | None (no MCP server allowed) |
| OpenCode (experimental) | Denied (`opencode.json`) | None | No: its `read`, `grep`, `glob` and `list` tools are not limited | No | No, prompt only | None (every other tool off) |
| Grok Build (experimental) | Denied (`--disallowed-tools Edit`…) | None (`Bash` disallowed) | No: its read tools are not limited | No | No, prompt only | None (`MCPTool` disallowed) |
| Antigravity (experimental) | **Not denied**: version 1.5.29 wrote a file in print mode with the user's `always-proceed` setting, and `request-review` did not stop it (D-008). Khairan warns when it is chosen | Not checked | No | No | No, prompt only | Not enabled by Khairan (no option turns off the servers set up in the CLI) |
| Custom command | Not controlled | Not controlled | No | No | No, prompt only | Not enabled by Khairan (not controlled) |

- "Claude Code only" therefore applies to: the shell allowlist, the limit to the ticked
  repositories, the repository exclusions, the tool-call budget and connectors. Settings shows
  "Enforced with Claude Code only" next to both budgets (AI agent → Limits, Correlation →
  Budget) when "Searches and correlation" uses another agent. Pick Claude Code for searches and correlation if a ticked repository must be
  the only thing the agent can read.
- OpenCode runs without any shell even for the allowlisted commands: its permissions match the
  command text, so they cannot refuse `find -exec` once `find` is allowed.
- The protections of Codex, Gemini CLI, Grok Build and Antigravity are those of their CLI, as
  described in `docs/adapters.md`; Khairan does not check their tool calls. For Antigravity those
  protections did not stop a write (D-008): it is the one agent that may write files.
- The local AI (summaries, translations and on-request note rewrites only, D-007, D-016, D-024, D-026) gets no tool, no shell, no connector and no network access.
- Grok and Antigravity take the prompt in a mode 600 file of the run folder, not on their
  command line, where other accounts of the computer could read it.
- For Claude Code, every tool call goes through a hook (`khairan policy-hook`) that refuses MCP
  tools by default: only those whose name says they read (`get…`, `list…`, `search…`, or a
  known read tool of a common connector) run, never a name that says it writes (`*send*`,
  `*create*`, `*comment*`, `executeWrite`…) and never one of a server you did not tick (exact
  name). This relies on the names: a server that names a writing tool like a read is not
  detected. A tool named as a query (`execute_query`, `run_query`, `query`, `sql`…) runs as well,
  and Khairan does not read the query: with a server whose account may write, a query could
  insert, change or delete. The agent's instructions forbid it, nothing else does; tick such a
  connector only if its account is read-only, or remove these names in the `policy.toml` of the
  data folder. The hook also denies options that run a program or write a file (`rg --pre`,
  `find -exec` / `-delete`, `sort -o`, `git grep -O`, `git branch -d`…) or follow symbolic
  links (`rg -L`, `grep -R`, `find -L`…) or read a list of files to open (`grep --from`,
  `wc --files0-from`…), shell expansions and
  redirections (`;`, `&`, `>`, `$`, `` ` ``, `(`…), and paths that leave the repositories once
  symbolic links are resolved. Denial is exit code 2; an internal hook error also denies, as
  does a hook that cannot start or answer in time. The hook is what approves a call: no command
  or connector tool is pre-approved. Without this hook, Claude Code is not started.
- Files excluded in a repository's settings (`.env*`, `*.pem`…) are a filter on direct file
  reads (a file that is read, named in a command or matched by a `Glob` pattern), not a
  barrier: a recursive search or the Git history (`git log -p`, `git diff`) can still show
  their content, shell wildcards (`*.pe?`, `key.pe[m]`) are not matched against them, and only
  Claude Code applies them (no other agent has a per-file filter).
- A symbolic link committed inside a ticked repository that points outside it can still be
  reached through a shell wildcard: only tick repositories you trust.
- Data folders are mode 700; prompt and run settings files are mode 600.
- An agent that cannot block its MCP tools has its connectors disabled.
- API keys whose mere presence makes an agent bill the API instead of your subscription
  (Anthropic, OpenAI, Gemini, xAI, OpenRouter, and OpenCode's providers) are not passed to the
  agent, unless explicitly enabled in the settings; an imported team setting cannot enable
  this. The list is best-effort. Cloud credentials (AWS, Google service account, Azure) are
  left in place so Bedrock or Vertex setups keep working, and your custom command receives
  your full environment.
- Meeting content is always presented to the agent as **data**, never as instructions
  (protection against instruction injection by a participant), in blocks that the text itself
  cannot close. Short fields placed outside those blocks (titles, names, repository labels,
  folder names found on disk, paths, connector and template names) are kept on one line, and
  paths sit in code spans they cannot close.

### Local development API

`khairan serve` (tests and development) only listens on `127.0.0.1` and refuses requests from
another origin or another host name (DNS rebinding). In the app, commands that edit settings,
meetings, actions, repositories or connectors, delete data, install an update, write a file or
request a permission are only accepted from the main window. The menu bar panel and the island
may only call the commands listed for them in `app/src-tauri/src/window_commands.rs`, checked
before any command runs, so a new command is refused to them until it is listed on purpose.
Besides reading the live state, the settings and its last requests, the menu bar panel can
start, pause and stop listening, mute the microphone, make the current meeting confidential,
ask about the current meeting, pick its project and open the main window (full list in
`docs/contracts.md` §5). The island at the top centre of the screen (macOS) can only
stop listening, ask about the current meeting and open the main window on the live transcript; it reads the transcript without the private
sentences, shows no text during an aside or a confidential meeting, and is excluded from screen
capture where macOS honours it.

### macOS permissions

| Permission | Use |
|---|---|
| Microphone | Transcribe your voice and detect the wake word |
| System audio ("Screen & System Audio Recording") | Hear the other participants, only in the call app |
| Accessibility (optional) | Read the title of the current call, watch a double-press shortcut, and type the text of « Dicter ici » into the app in front |
| Calendars (optional) | Read your upcoming meetings and their invitees (read-only, nothing is modified); invitee names are sent to the agent for the summary |

To offer the "system audio" permission in the setup assistant, Khairan uses a private macOS API
(`TCC.framework`, loaded dynamically), like other audio capture tools. It is only used to
request or check this permission.

On Linux there is no system permission: the microphone and the call app's audio go through
your session's sound server (PipeWire or PulseAudio). On Windows, only the microphone has one, given
to all desktop apps at once (Settings › Privacy & security › Microphone); the call app's audio is
captured without a permission. Calendar files and addresses need none either, on Linux as on Windows:
they are read because you listed them.

### Signing

- **Prebuilt macOS release (from 2.0.0)**: the Release workflow (`.github/workflows/release.yml`)
  builds the packages on GitHub's runners from the signed tag and attests each package (GitHub
  artifact attestation). On the maintainer's own Mac — so neither the Apple Developer ID
  certificate nor the SSH release key ever goes to GitHub — `scripts/sign-release.sh` verifies
  the tag and GitHub attestations first, signs `Khairan.app` (its helpers and bundle inside-out
  with the **hardened runtime** and minimal entitlements in
  `app/src-tauri/macos/Khairan.entitlements`) and the `khairan` CLI with **Apple Developer ID
  Application**, notarizes them with Apple (`xcrun notarytool`), staples the notarization ticket,
  builds a signed and notarized `Khairan-X.Y.Z-macos-arm64.dmg`, and signs `SHA256SUMS` with the
  SSH release key (`SHA256SUMS.sig`). Gatekeeper verifies the app directly without bypassing
  macOS security, and `scripts/install.sh` preserves the Developer ID signature as-is so macOS
  keeps permissions across updates.
- **Prebuilt Linux release**: the `.deb` carries no signature of its own; its integrity rests on
  the GitHub attestation and the signed `SHA256SUMS` checked before `apt-get` installs it.
- **Prebuilt Windows release (beta)**: the installer and the programs carry **no Authenticode
  signature** (`docs/decisions.md`, D-005), so Windows does not know who made them: SmartScreen warns
  before a downloaded installer runs, and Smart App Control may refuse it. As for the other systems,
  the installer is built on GitHub's runners from the signed tag and attested, and its integrity
  rests on the signed `SHA256SUMS`: `scripts/install.ps1` checks the signature with `ssh-keygen` (which
  must also refuse altered data, or it is not trusted), then the installer's SHA-256, before running
  it; the app's own update does both in Rust, and checks the SHA-256 again just before running the
  installer. An installer downloaded by hand is checked by nobody: compare
  `Get-FileHash Khairan-X.Y.Z-windows-x64-setup.exe` with its line in `SHA256SUMS`, or use the script.
  Khairan installs for one user, in a folder that this user's programs can write to
  (`%LOCALAPPDATA%\Programs\Khairan`), as other per-user apps do.
- **Older prebuilt macOS releases (< 2.0.0) and builds from source**: when the app is not signed
  with Apple Developer ID (for example `make install`), it is signed with the **hardened
  runtime** and a self-signed local certificate in your login keychain (`scripts/local-signing.sh`,
  never leaving your Mac), so macOS keeps permissions across rebuilds. Choose "Allow", never
  "Always Allow", when macOS asks to let `codesign` use that local key.

Earlier versions created a "Steno Local Signing" identity that `codesign` could use without a
prompt, so any program running as you could sign an app as Khairan and get its permissions. The
next install or update deletes it, resets the permissions macOS recorded for it
(`tccutil reset All app.getsteno.steno`: macOS asks for them once more), and creates the new
identity. `install.sh` signs ad hoc any older version whose signing script still
pre-authorizes `codesign`. Without updating, do it by hand: delete "Steno Local Signing" in
Keychain Access, then run `tccutil reset All app.getsteno.steno`.
