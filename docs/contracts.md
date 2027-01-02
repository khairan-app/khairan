# Contracts between components

This document fixes the interfaces between the four areas (audio sidecar, Rust core,
post-processing/CLI, Tauri app). Any change goes through an update of this file.

Contents:
- [Compatibility](#compatibility): what 2.x keeps stable, and what stays internal
1. SQLite schema
2. `khairan-audio` sidecar protocol (JSON lines)
3. `AgentAdapter` trait
4. Settings (JSON in the database, TOML for import/export)
5. App API: Tauri commands and events
6. Sample files (`fixtures/`)
7. HTTP backend (`khairan serve`): e2e tests and development without Tauri
8. Desktop app: command-line actions
9. Inputs: the data that reaches Sténo from outside, and their contracts
10. Sync between the user's devices: what they exchange, and how it is merged
11. Phone app: its commands, and what it shows outside itself
12. Watches: what they say to the phone, and the sound they record
13. Company server: the API between the app and a company's own Khairan server

> **Product rule**: listening **never** starts automatically and **never** stops
> automatically. A detected call (Teams, Slack, Zoom…) gives at most a notification offering to
> start; stopping is done by the user (status bar menu, shortcut, app) or by voice
> (« Sténo, arrête l'écoute », "Sténo, stop listening", intent `stop`).

## Compatibility

What users, their scripts and other tools may rely on. From version 2.0 until 3.0, the
**stable** interfaces below keep working across every 2.x version; everything else is
**internal** and may change in any version, without notice.

**How a stable interface evolves within 2.x**: only by additions (a field, an option, a command,
a tool, a setting). Readers of Khairan's files ignore fields they do not know, so a file written
by a later 2.x still opens in an earlier one as long as its format version is the same; scripts
and tools reading Khairan's outputs should ignore unknown fields too. Nothing stable is renamed,
removed or given another meaning before 3.0: what is to go is first marked deprecated in this
document and in the release notes of a 2.x version, and keeps working until 3.0.

**From 1.x to 2.0**, one thing of the list below changed: the files made for another user are named
`.khairan`, no longer `.steno` (with `khairan export --format steno` too), and the archive of a
selection `khairan-….zip`. The rest works as in 1.x, under Sténo's names too.

### Stable

| Interface | What stays stable | Where |
|---|---|---|
| `.khairan` files (meetings, projects, `.zip` archives of them, protected or not; `.steno` for files written before the rename, still read) | `manifest.json` with `"format": "steno"`, `"version": 1`, and the fields of each entry. A file written by any 1.x or 2.x opens in every later 2.x. A file whose `version` is higher than the reader knows is refused with « this file was made by a newer version of Khairan », never read in part. | [`.khairan` files](#khairan-files) |
| `khairan-format` (Rust crate, MIT, `crates/khairan-format`; not on crates.io, used at a given commit) | Its public items, which read, check, protect and write `.khairan` files, their types and their limits: only additions (a limit only raised). The types that mirror the file (`Manifest`, `SharedMeeting`…) **may gain fields**, as the format does: read them, and whoever builds one field by field, or destructures it without `..`, will have to follow. `SharedFile` and `ErrorKind` are `#[non_exhaustive]`. Not stable: the errors' messages; the `test-hooks` feature and what it shows. | Its documentation (`cargo doc -p khairan-format`), [`.khairan` files](#khairan-files) |
| Project templates (TOML, `steno_format = 1`) | Keys and sections. A template from any 1.x or 2.x imports in every later 2.x; a higher `steno_format` is refused with a message, nothing created. | [Project template import](#project-template-import) |
| MCP server (`khairan mcp`) | Tool names, their parameters (names, types, defaults, limits only raised) and the fields of their results, including paging (`offset`, `limit`, `next_offset`). Not stable: the tools' descriptions and error texts. | [MCP requests](#mcp-requests), `crates/khairan-cli/src/mcp.rs` |
| `khairan` CLI (also run as `steno`, the link the installers keep for Sténo 1.x's scripts and MCP configurations; the `.dmg` installs no command, see the [guide](guide/installation.md#prebuilt-release-apple-silicon-mac-debian--ubuntu-amd64)) | Commands, their options and arguments, exit codes, and machine-readable outputs: the JSON of `khairan settings show`, the files `khairan export` writes, the one-line JSON of `khairan listen status` (`{"listening", "app_running"}`), the exit codes of `khairan listen start` / `stop` (0: done or already so, 1: refused or not confirmed, nothing on stdout), and `khairan mcp call` (the tool's result as one JSON line on stdout, the same value as the MCP tool's `structuredContent`; on any error exit 1, a message on stderr and nothing on stdout). Not stable: human-readable text on stdout and stderr (it follows the interface language and may be reworded), the `--help` texts. | [`docs/cli.md`](cli.md) |
| Desktop app actions (`khairan-app --toggle`, `--aside`, `--note`, `--mark`, `--dictate`, `--dictate-here`, `--new-note`, `--capture`, `--show`, `--start`, `--stop`, `--if-running`; also run as `steno-app` on Linux, the command the installers keep for the desktop shortcuts written for Sténo 1.x) | The options, used by desktop shortcuts and `khairan listen`, and the exit code 3 of `--if-running`. | [§8](#8-desktop-app-command-line-actions) |
| Team settings (TOML, [`docs/team-settings.example.toml`](team-settings.example.toml), `khairan settings export` / `import`) and saved settings | Sections and keys: a file exported by any 1.x or 2.x imports in every later 2.x, and settings saved by any of them load in every later 2.x, a value whose default changed keeping the value the user saved. Unknown keys are ignored; a file with a higher `steno_format` is refused with a message, nothing changed. | [§4](#4-settings) |
| Company server API (`/api/v1`) | Paths, methods, request and answer fields with their types, and error codes: within `/api/v1`, only additions. A change that would break a released app or server is `/api/v2`, served beside `/api/v1`. Not stable: the errors' `message`. | [§13](#13-company-server) |
| Data folder | The folder of any 1.x or 2.x opens in every later 2.x, and an update never loses data: the database is updated in place by the core's migrations, after a backup (`backups/avant-migration-v<N>-<time>.db`). | [`docs/files.md`](files.md), [§1](#1-sqlite-schema) |
| Linked folder files (notes kept in step with a folder on disk) | One note per `.md` file named after its title, a note folder per sub-folder; the front matter first, `khairan_id` its first key (the note's identity), the keys Khairan owns (`khairan_id`, `title`, `created`, `updated`, `tags`) and their formats, every other front-matter line kept verbatim. A file written by any 2.x (1.x had no linked folders) is read by every later 2.x as the same note. Not stable: the order of the owned keys after `khairan_id`, how a name is made safe, and when a file is written again. | [Linked folder files](#linked-folder-files) |
| Markdown and note-vault exports (`khairan export`, automatic export) | File names (`<meeting id>.md`, `<YYYY-MM-DD> <title> [<short id>].md`) and the note-vault YAML header fields (`date`, `project`, `participants`, `tags`, `duration`, `steno_id`). Not stable: the body's headings and wording (they follow the interface language). | [§4](#4-settings), `privacy.auto_export_vault` |

**Downgrades are not supported.** A database written by a newer version is refused at start
(« schema version N, this version knows up to M ») and left unchanged: install the newer version
again to use it. Sténo 1.x no longer finds the database, which Khairan renamed
([§1](#1-sqlite-schema)): it starts on a new, empty one, which Khairan ignores. Files from a newer
format version are refused as above.

### Internal

These may change in any version, without notice or deprecation:

- the HTTP backend (`khairan serve`, [§7](#7-http-backend-khairan-serve)), the app API
  ([§5](#5-app-api-tauri-2)) and the phone app's ([§11](#11-phone-app)): made for Sténo's own interface and tests;
- the sidecar protocol ([§2](#2-khairan-audio-sidecar-protocol)): the sidecars ship with the core;
- the SQLite schema ([§1](#1-sqlite-schema)): only the core writes it (`khairan mcp` reads it
  through the core); read your data through the MCP server, the CLI or the exports instead;
- the `AgentAdapter` trait ([§3](#3-agentadapter-trait)) and the Rust crates' APIs, `khairan-format`'s
  excepted (above): `khairan-inbound`, which it is built on, is internal too;
- what the user's devices exchange ([§10](#10-sync-between-the-users-devices)): only Khairan reads it,
  and two versions of it understand each other as said there;
- the prompts, `agent/INSTRUCTIONS.md` and the playbooks, and the run files written for the agent
  (`runs/`). A copy of an instruction or playbook placed in the data folder
  ([`docs/files.md`](files.md)) replaces the built-in one as it is: after an update, copy the
  template of the new version again.

A pull request that changes a stable interface says so in its description and keeps
compatibility as above (`prepare-pr` skill).

---

## 1. SQLite schema

File: `~/Library/Application Support/Khairan/khairan.db` on macOS,
`~/.local/share/Khairan/khairan.db` on Linux, `%LOCALAPPDATA%\Khairan\khairan.db` on Windows
(environment variable `KHAIRAN_HOME` to change the folder, used by the tests).
A data folder Sténo 1.x created keeps its `Steno` name, and its `steno.db` is renamed `khairan.db`
(WAL files first, put back if the database itself cannot be renamed) when the app or a CLI command
that writes opens it; until then `steno.db` is the database, read-only commands included.
Pragmas at every open: `journal_mode=WAL`, `foreign_keys=ON`, `busy_timeout=5000`.
File permissions: `0600` (on Windows, the owner-only access list of the data folder: the user, `SYSTEM` and the administrators, protected from the parent folder and inherited by every file inside). Migrations: `crates/khairan-core/src/db/migrations/NNN_*.sql`,
applied by `rusqlite_migration` (`user_version`). A `VACUUM INTO` backup is made before any
migration of a non-empty database.
A database whose `user_version` is higher than the number of migrations this version knows
(written by a newer Sténo, then a downgrade) is neither migrated nor changed: `Db::open` refuses it
with a message saying so, that the data is intact and to install the newer version again. The app
shows it in its startup error dialog, the CLI prints it, both in the user's language. `khairan mcp`
refuses it too, although it only reads (exit code 1, nothing on stdout): it does not know what the
newer version keeps from agents there. `khairan listen` still reads it.

Timestamps: ISO 8601 text with time zone offset (`2026-11-26T10:41:12+01:00`). Booleans: `INTEGER` 0/1.
A time keeps the offset of the moment it was written (travel, DST change), so two times may carry
different offsets: queries compare and sort meeting start times, the lines of a notepad, summary dates
and project status dates as instants (`unixepoch(...)`), never as text.

The reference schema is the one in `PLAN.md` §3, with these **additions**:

```sql
-- History of the summary's versions (the current version stays in `reports`).
CREATE TABLE report_versions (
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  version INTEGER NOT NULL,
  markdown TEXT NOT NULL, generated_at TEXT, provider TEXT, model TEXT,
  correlated INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (meeting_id, version));

-- Drafts produced by the AI (suggested Jira comment, message…), never published.
CREATE TABLE drafts (
  id INTEGER PRIMARY KEY, meeting_id TEXT REFERENCES meetings(id) ON DELETE CASCADE,
  kind TEXT, target TEXT, body TEXT, created_at TEXT);

-- Runtime state shared app <-> CLI (the app's heartbeat, etc.).
CREATE TABLE runtime (key TEXT PRIMARY KEY, value TEXT, updated_at TEXT);
```

- `ON DELETE CASCADE` foreign keys on every child table of `meetings`
  (`segments`, `speakers`, `notes`, `requests`, `reports`, `report_refs`, `decisions`,
  `actions`, `report_versions`, `drafts`, `report_translations`, `segment_translations`; this last one also on `segments`).
  `jobs.meeting_id` has no foreign key.
- Indexes: `segments(meeting_id, seq)`, `requests(meeting_id, created_at)`,
  `jobs(status, id)`, `actions(status)`, `meetings(started_at)`.
- FTS5 `segments_fts` and `reports_fts` are external-content tables: they are kept up to date
  by `AFTER INSERT / UPDATE / DELETE` **triggers**.
- `jobs.status`: `pending | running | done | error | cancelled`. When the app starts,
  `running` jobs go back to `pending` (`attempts + 1`, abandoned after 3 attempts).
  A job abandoned after 3 interrupted attempts ends as a failed one does: in the same transaction,
  an abandoned `report` moves its meeting from `ended` or `processing` to `error` (`done` if it is
  confidential) unless another `report` or a `diarize` of it is still to come, and an abandoned
  `request` or `control` job moves its request to `error`; then the user is told as on a failure,
  an abandoned `diarize` still queues the `report`, and the recording goes once nothing needs it
  (0-day retention).
- `requests.status`: `queued | running | done | error | cancelled | refused`.
- `runtime` key `app_heartbeat`: updated every 5 s by the app. The CLI considers that the app
  is running if the heartbeat is less than 15 s old; otherwise it runs the job itself.
  A heartbeat whose process no longer exists is stale too, however recent (a crash).
  A heartbeat dated more than 5 s ahead of the clock (written while the clock was ahead) is
  stale.
  A single process owns the heartbeat: a core does not overwrite another process's fresh
  heartbeat (`khairan serve` next to the app), takes it over once it is stale, and only
  marks it stopped on shutdown if it owns it. A core starting while another process's
  heartbeat is fresh leaves the meeting marked `live` alone (it belongs to that process);
  otherwise it closes it (crash recovery). A core that left it alone closes it later, once it
  owns the heartbeat and the other process is gone (never on a stale heartbeat alone: that
  process may only be stalled), and once it records no meeting itself.
  Only the heartbeat owner runs the job queue: a core starting while another process's
  heartbeat is fresh (`khairan serve` or `khairan daemon` next to the app) neither puts the
  `running` jobs back to `pending` nor claims jobs; the jobs it queues (UI requests,
  reports…) are run by the owner. Once it takes the heartbeat over, it recovers the
  `running` jobs left by the previous owner, then claims jobs; a core that loses the
  heartbeat stops claiming new jobs.
  The CLI drains the queue without taking the heartbeat (`ask`, `jobs --run`): its claims are
  `drain:<id>:<claim id>`, and while it lives it holds a lock on `drain-<id>.lock` next to the
  database. A core leaves those `running` jobs alone while the lock is held, and recovers them
  once it is free or the file is gone. The CLI claims no further job once another process owns
  a fresh heartbeat.
- A `khairan` command that opens the database for writing does not convert it under an older
  app: when the schema is older than its own and another process's heartbeat is live (recent, its
  process still there), it writes nothing (no rename, no backup, no migration), says to quit
  Khairan and open it again, and exits with code 1; `khairan doctor` gives that message as its
  only line, a warning. Checked once, before opening: an app started between the check and the
  migration is not held off. The app's own start and the read-only commands (`khairan mcp`,
  `khairan listen`) are unchanged.
- `runtime` key `capture`: the audio capture of a running Khairan, for `khairan doctor` outside
  it: `{"pid", "state", "error", "helper"}`. `state` is `LiveState.sidecar` (`starting`,
  `running`, `missing`, `error`), or `none` for a process that runs no helper (`khairan serve`,
  `khairan daemon` without `--sidecar`), written only by the heartbeat owner; `error` is the
  last error of the `error` state, `helper` the program run. A process with a helper writes it
  whether or not it owns the heartbeat. Written when it changes, never on a timer (a failed write
  is tried again at the next change or a minute later, and logged once), and left in
  place on exit: it only counts while the heartbeat is fresh and `pid` is the heartbeat's owner,
  or another process still alive that has a helper. The doctor of a process with a helper (the
  app) reads its own live session instead. Elsewhere: app not running → information, not an
  error; running without a record that counts (an older app) → unknown, a warning, never an
  error. A helper missing from the disk is an error in every case: the recorded path of a
  running app, otherwise `KHAIRAN_SIDECAR`, the recorded path, the doctor's own folder, the
  install folders and the `PATH`.
- `jobs.type = 'control'`: « arrête l'écoute » or « annule » asked from a process that does
  not own the heartbeat (`khairan ask`) while another one does. The request stays `queued`
  and the owner runs it (live session, agents' cancellation tokens). Not an AI job: it
  never waits behind `agent.max_parallel`.
- `jobs.type = 'diarize'`: retranscription with the final model, then diarization, of a
  finished meeting. One runs at a time (both load large models in the audio sidecar and
  read the whole recording); the others stay `pending` until it ends. Not an AI job: it
  never waits behind `agent.max_parallel`. A core without a live session (`khairan jobs --run`,
  `khairan ask` while the app is not running) never claims it: it stays `pending` for the app,
  which alone reaches the sidecar (run without it, the summary would name nobody and delete the
  recording). `khairan jobs` marks it as waiting for the app. It is queued at the end of a meeting
  whose recording can be read, on a computer that has a sidecar, even when that one does not run
  then: it has just died (the job starts another), or the computer shuts down and Windows ended it
  before the app (the job waits for the next start). When Khairan ends in the middle of one, it is
  done again at the next start, as any other job.
- `khairan jobs` lists a pending job whose `not_before` is still to come with that time, in local
  time ("prévue à 10:47"), and a project job with its project (`projet 7`); `khairan jobs --run`
  leaves such jobs for later and says how many and when the next one starts.
- `jobs.type = 'request'`: someone is waiting for its answer. Pending `request` jobs are claimed
  before any other job (oldest first among them, then the other jobs oldest first), and may use one
  slot beyond `agent.max_parallel`: background AI jobs (`report`, `correlate`, `check_actions`,
  `project_status`) only start while fewer than `agent.max_parallel` AI jobs run, so up to
  `max_parallel + 1` run when a question comes while they take every slot. A question is never
  queued behind summaries, correlations or project updates: it starts at once even when they take
  every slot, and the next one waits for the next free slot.
- `jobs.type = 'report'`: `regenerate_report` never queues a second one for a meeting. A `report`
  still `pending` (context delay, agent quota, local AI) starts at once, with the current settings
  (its `origin` goes); one `running` refuses the call (« un compte rendu est déjà en cours de
  rédaction »), and so does a `planned` or `live` meeting. While the meeting's `diarize` job is
  `pending` or `running`, the call marks it (payload `summary: true`) and the summary is queued as
  that job ends, however it ends.
- **When a summary is queued without being asked**: only with `report.auto_summary` (§4). After
  the end of a meeting (or after its `diarize` job), with `not_before` = end + `context_delay_s`;
  after a merge of a `.khairan` file; when an ended meeting without a summary is made confidential
  and the local AI is ready. Without it, nothing writes a summary: an ended meeting is `done`
  (after its diarization, which still runs, `ended` meanwhile), the "meeting ended" notification
  offers to write one, and `report_now` or `regenerate_report` queue it. A summary already on its
  way (queued, or asked during the diarization) is kept when the meeting is made confidential, and
  written by the local AI. Everything that follows a summary (correlation, automatic export,
  project status, proposed speaker names) happens only once one is written.
  A `diarize` job with `on_request: true` in its payload queues none, whatever the setting then
  says: the window after that stop offered the summary with writing on request, so automatic
  writing chosen there is for the next meetings.
- **Text written from the recording** (a computer; a phone does it for every meeting, §11): what
  was said while the live transcription model was not there yet (first use, §2 `model_missing`) is
  written once the meeting is over. Its `diarize` job then has `text: true` in its payload, whatever
  the speakers setting says. Queued at the end of a meeting whose recording holds sound (a slow
  computer may still be writing it, and its header say so only later), when the
  model was missing as listening started and sentences still wait for it or were skipped
  (`asr_skipped`), when the sidecar then went away, with what it had left, or when a crash left the
  meeting live without one sentence, or with an empty file named `unwritten` in its audio folder. That
  file is written when the model is said to be missing, and when a meeting is listened to again
  before its text is there. Not when the computer is only slow: it would not read them any faster.
  - The live session's sidecar reads `them.wav`, then `me.wav` (in person: the microphone only),
    with `transcribe_file` and `live: true` (§2), at most 4 hours each. When a channel has sentences
    already, it is given a copy, in the request's `audio_dir`, that is silent in their place: what is
    written is not transcribed twice, and a sentence said just before or after one ends there. The
    channel is read once more when its recording has changed since the copy: a slow computer still
    wrote the end of it, which the sidecar waits for (§2). Asides stay private, echoes are marked,
    among the sentences that were there too. All are inserted at once, each sent as a
    `steno://segment`, and a notification says that the text is there, unless nothing was said. Their
    hour is that of the recording's journal (§2): what the computer slept meanwhile is not counted. The
    job then goes on as any `diarize`: end-of-meeting model, speakers, summary. A confidential meeting
    without the local AI gets its text and nothing more.
  - Never while a meeting is listened to: a start cancels it, and it is tried again every 30 s, once
    the sidecar has said that it left the file. That is no failure.
    Without its model (`file_no_model`), or in a core that has no sidecar (`khairan daemon` may have
    closed the meeting after a crash), it is tried again after a minute, then after half of the time
    already waited, 6 hours at most, for 7 days: each vain try may download hundreds of megabytes. Any
    other failure: again after 1 minute, then after 5; then the job ends in `error`, a notification
    says so, the meeting is `done` and no summary is written without its text. One that was put off is
    tried at once when Khairan opens, and one that lacked its model as soon as that has just written
    something else (the text or a sentence of another meeting, a dictation, the test of the wake word).
  - Until its text is written or has failed, and again once `retry_transcription` asks for it, the
    meeting is `ended` (the "meeting ended" notification says where the text will come from) and
    nothing of it is exchanged with other devices (§10). Its recording is kept whatever the retention
    (§4), even after a failure, until the text is written or the meeting deleted.
    `MeetingContext.recorded_here` says where the text is, and why it waits or failed;
    `retry_transcription` writes it now. A summary asked for meanwhile comes after the text, and waits
    for a new try when the text failed. The app closed in the middle is no failure: the text is written
    once it is open again. In the trash (D-022), it stops; brought back, it goes on.
- **Window after a stop** (`report.ask_context_on_stop`, §4): when the user stops listening
  (`stop_meeting` from any window, the shortcut, the voice command), never on a shutdown, a quit
  or the recovery of a crash, and never for a confidential meeting, the core keeps the meeting's
  id until `take_stop_prompt` and emits `steno://stop-prompt`. The desktop app then shows the main
  window (creating it if needed). A new meeting drops the request. With `auto_summary` and a
  delay of 0, the summary waits for `report_now` for 10 minutes at most, so that the window can
  be used.
- **Resuming a stopped meeting** (`resume_stopped_meeting`, only ever on the user's request): the
  last meeting that ended (`runtime.resumable_meeting`, removed when another meeting starts), for
  15 minutes after its `ended_at`. The same row goes back to `live` (`ended_at` cleared,
  `started_at` kept; the calendar event and participants are not looked up again; "confidential"
  ticked before listening applies). Its recording and sentence times go on where they stopped, and
  the speakers recognised live are numbered after the earlier ones. Its `report`, `correlate` and
  `diarize` jobs are removed, waiting or running, and nothing a running one produces is saved; they
  are queued again at the next stop, over the whole meeting. A summary already written stays, as
  does its version history. A `report`, `correlate` or `diarize` job never touches a `live`
  meeting, and `regenerate_report` and `correlate` are refused for one. When the
  recording was already deleted (audio retention), the new one holds silence up to the last
  sentence, noted in `recorded-from` (seconds) in the meeting's audio folder: sentences before it
  are not transcribed again. The meeting left live by the process before, which this start has closed
  (crash recovery), goes on the same way without the 15 minutes, until another one begins
  (`Core::resume_left_meeting`): only for « Reprendre » touched outside the phone app (§11).
- **Overdue actions reminder**: when listening starts in a meeting of a project (or a meeting
  being listened to is attached to one), a notification lists its overdue open actions (due date
  `YYYY-MM-DD` before today, not from confidential meetings; free-text due dates never count),
  linking to `/projects/<id>?tab=actions`. Only a reminder: nothing starts or changes.
- `jobs.type = 'check_actions'` (payload `{"project_id": n}`, no `meeting_id`): read-only check
  of a project's open actions by the agent (search use, the project's agent if it sets one),
  with the project's correlation sources and budget. Up to 30 open actions, most recent first,
  never those of a confidential meeting. Refused when the project is confidential or the
  correlation is off (settings or project), when there is no open action or no readable source,
  or while another check of the project is pending. The answer's `{"checks": [{id, status,
  evidence, url}]}` is kept only for the ids sent, with a known status (`unknown` otherwise) and
  an http(s) link, and only while the action is still the same (text, meeting) and may still be
  read; nothing else changes (an action is only closed by the user). Without a readable `checks`
  array the job fails. An AI job.
- `jobs.type = 'project_status'` (payload `{"project_id": n}`, no `meeting_id`): the agent (summary
  use, the project's agent if it sets one, no tool) rewrites the project status from its last 6
  summaries (without the correlation section), up to 30 open actions, 20 decisions and the
  previous status, never from a confidential meeting. Refused for a confidential project or a
  project without a summary. Queued by `refresh_project_status`, then after each new summary of
  a project that already has a status (not archived, not confidential). The answer's
  `{"context_proposal": "…" | null}` is kept only when it differs from the base context (8,000
  characters at most). The status is `stale` once a summary exists that it was not written from; one
  that ended while the status was being written queues another update. An AI job.
- **Withdrawn meetings and projects**: a meeting made confidential, deleted or moved out of its
  project, and a project made confidential, deleted or merged, change in one transaction with what
  depends on them. The status and base context proposal of the project the meeting leaves are
  forgotten (the status is written again after the next summary, as long as the user asked for one),
  and so are the agent sessions and the action checks of its meetings (`projects.source_rev` is
  raised, once per change). A meeting in which nothing was said, written or answered takes nothing
  away. Answers that may quote what was withdrawn stay, but are not sent to an agent again
  (`requests.context_project` / `context_rev`). Runs in flight that read what was withdrawn are
  stopped and their answer is dropped, even when it comes anyway (checked again in the transaction
  that saves it). A request ends `cancelled`. A `check_actions` or `project_status` job starts again
  from what it may still read, or not at all. In the same project, a `report` or a `correlate`
  starts again with what the settings say now. In another project (or none), a `report` only starts
  again with the same agent and model, and a `correlate` only where the correlation is automatic, with
  the same agent and model and no more repositories or connectors; otherwise the job ends in error with
  the usual notification (and the meeting in `error` for a summary): nothing is sent that the user did
  not ask for. A `correlate` whose meeting is now where the correlation is off ends `cancelled`, without
  a notification. The same holds
  for a `correlate` job, or a job queued again, whose meeting changes project while it waits (payload
  `origin`: project, agent, model, repositories and connectors it was queued with). Joining a first project
  that is not confidential withdraws nothing: what was already sent is answered; a request still being
  prepared is prepared again for the project; a `correlate` that waits runs if its agent and model are
  the same and it reads nothing more. Pending jobs and requests of a confidential or deleted
  meeting or project are cancelled, questions about a deleted project included (they never become
  questions about every meeting). What is already written in the saved summaries of **other**
  meetings is theirs: an action or a decision of the withdrawn meeting that they restate stays there,
  and is read with them, until they are written again; a due date that it gave to an action of another
  meeting stays with that action.
- **Withdrawn notes** (#1146): a note outside meetings turns confidential through its switch, its
  project (made confidential, or one it moves or is merged into), or what it cites (`links::spread`,
  run by every write that can change it, the creation of a confidential meeting or project
  included); or it is deleted. In the transaction of that change (`privacy::memos_withdrawn`): the
  note's jobs (`jobs.memo_id`) are cancelled, of every kind, or removed with a deleted note; and,
  when one of the notes could have been read by an agent before the change (not confidential yet,
  and with a title or a body that is not blank: the empty notes the editor deletes never count),
  the `runtime` key `notes_rev` goes up by one and the agent sessions of the meetings that have a
  request with a `notes_rev` are forgotten (`Withdrawn::notes_rev_raised`). The write returns the ids of the notes it made
  confidential or deleted (`Withdrawn::memos`, `Withdrawn::deleted_memos`), and the core stops the
  runs about them (`RunScope::notes`) once it is committed. A note's job is queued at most once per
  type while one is `pending` or `running`, never for a confidential or unknown note. A run about a
  note is refused, and its result dropped, once the note is confidential (its flag or its project's)
  or gone, **the local AI included**: no decision lets any AI read a confidential note (D-013,
  point 4). A run with `khairan` (or Sténo 1.x's `steno`) among its connectors (its name, accents and case aside) could read
  any public note through `list_notes` and `get_note`: it carries the `notes_rev` it started at, is
  stopped when that revision goes up, and a question's answer is saved with it
  (`requests.notes_rev`). `replayable_requests` (the follow-up prompts, the summary's prompt and
  `khairan mcp` `get_meeting`) leaves out the summary and the answer of a request whose `notes_rev`
  is no longer the current one; the user's own lists keep them. Correlations and action checks run
  with `khairan` ticked also record `notes_rev` (`reports.correlation_notes_rev`,
  `report_versions.correlation_notes_rev`, `actions.check_notes_rev`, migration `042`, #1191): once
  `notes_rev` moves on, their meetings' agent sessions are forgotten, `public_report` strips the
  correlation section and `correlated` becomes `false` for agent prompts, `khairan mcp`
  (`get_report`, `get_meeting`, `search_meetings`), Markdown/vault exports and `.khairan` shares
  (which also drop the meeting's references and stale action checks, as do `khairan mcp`
  `list_actions` and `get_project`), while the app marks them stale (`Report.correlation_stale`,
  `ActionCheck.stale`) and offers to rerun them. The quota's backup agent never takes a job
  of a confidential or deleted note.
- **What the local AI may run** is decided on the job's kind (`JobKind::runs_on_the_local_ai`):
  `report`, `rewrite_memo`, `translate_report` and `translate_transcript`. A run for another kind, or outside the queue, never reaches it, whatever the
  settings or the run's tier.
- **Summary translations** (`jobs.type = 'translate_report'`, payload `{"language": …}`, #1028):
  queued only by `translate_report`, never on its own, one a meeting at a time; a background AI job.
  Who writes it is decided when the job **runs**: for a confidential meeting or project, the local AI
  only, never another agent nor the quota's backup, unless that backup is the local AI. A run by
  another agent is stopped and its text dropped when the meeting becomes confidential (the job fails
  and says to ask again); a translation already written stays. The agent gets the summary alone,
  between data delimiters, without the transcript, notes, documents, tools or a session. A summary
  too long for the local AI is cut on headings and translated part by part; one with a section it
  cannot hold is refused, never cut in the middle. A failed or cancelled run leaves the previous
  translation.
- **Transcript translations** (`jobs.type = 'translate_transcript'`, payload `{"language": …}`, #1028,
  D-026): queued only by `translate_transcript`, one a meeting at a time (a summary's translation may
  run beside it); a background AI job. Who writes it, the refusals of confidential meetings and the
  way a remote run is stopped are those of the summary's translation, decided again **before each
  request**; a job that started on a remote agent and finds the meeting confidential fails. The agent
  gets the text of the sentences alone, numbered from 1 in each request, between data delimiters:
  never an aside, an echo, a name, a speaker or a time, no document, tool or session. A request holds
  whole sentences, at most 12,000 bytes (6,000 for the local AI, less with a small model window). Each
  answer is checked and saved at once ([Transcript translation answer](#transcript-translation-answer));
  a sentence changed, hidden or deleted meanwhile is not saved, nor sent again by the same job.
  Missing sentences are asked for once more, then the job fails. A cancellation, a failure or a
  restart keeps what is saved; a new job sends only what is missing. The local AI waits between two
  requests while a meeting is being listened to. A translation is deleted with its sentence, and by a
  trigger when the sentence's `text` changes or it becomes an aside or an echo.
- **Policy reads fail closed**: a project, or its `repo_ids`, `connectors` or `agent`, that cannot be
  read is an error, never "no restriction"; an agent run is refused when its meeting or its project
  is confidential or missing.
- **Texts of another version**: `jobs.type` is one of `request | report | correlate | check_actions |
  project_status | diarize | control | export | translate_report | translate_transcript`; a job of any other type is neither run nor listed (it
  is still recovered at startup, and deleted with its meeting). A `correlation` (of a meeting, a project
  or the saved settings) other than `off | on_demand | auto` reads as `on_demand`, and is refused when it
  is saved or imported (a project template drops it). A `check_status` other than `done | in_progress |
  not_started | unknown` reads as `unknown`.
- `jobs.status`: a `request` job abandoned after 3 attempts also moves its request to
  `error`. A request is only set `running` from `queued` or `running` (never after a
  cancellation), and an end never replaces a cancellation, for a request or a job; a job's end is
  only recorded by the run that claimed it (`jobs.claim`). `requests.error` is written in the
  settings' language. Whatever language a row was written in (older versions wrote French), the
  `Request`s that `get_meeting`, `recent_requests` and `steno://request` return carry `error`, and
  the `summary` and `answer_md` of a `refused` or `cancelled` request, in the settings' language when
  the text is a known core message; the summary and answer of other requests are left as they are.
  Every failure
  after a request is `running` ends it. The payload of a question about a project also holds its
  `project_id`.
- **Agent out of quota** (`AgentError::QuotaExhausted`, see §3): a `report`, `correlate`,
  `check_actions`, `project_status`, `translate_report` or `translate_transcript` job does not fail. It goes back to `pending` with
  `not_before` set just after the reset time the CLI gave (one minute later), or, without one, after
  15 min, 30 min, 1 h, then every 2 h; its `attempts` start over, `error` keeps the cause, and its
  payload holds `quota: {agent, tries, since}`. Its meeting stays `processing`; the user is told once
  (« ⏳ Compte rendu en attente de quota »…, with the retry time), and `get_meeting_context`
  returns `quota`. `report_now` and `regenerate_report` start a waiting summary at once (and
  `report_now` a waiting correlation). A job still out of quota 8 days after the first deferral
  fails as usual. Another agent only takes such a job over when the user picks it
  (`retry_with_agent`) or turned on `agent.quota_backup` (§4). A `request` fails at once, with a translated message (« Quota de Codex épuisé.
  Réessayez plus tard ou choisissez un autre agent dans les réglages. ») instead of the CLI's text.
- `jobs.status`: a job whose task panics moves to `error` (« tâche interrompue par une erreur
  interne »), and so does its request when it is still `queued` or `running`; the job's
  concurrency slot is freed. As on an ordinary failure, a panicking `report` moves its meeting
  from `ended` or `processing` to `error` (`done` if it is confidential), and a panicking
  `diarize` still queues the `report`. `control` and `export` jobs run at most 4 at a time,
  outside the AI and `diarize` limits.
- `runtime` key `memo_links_indexed` (`1`): every note body has been indexed for references
  (`search_body`, `memo_links`, migration `034`). Written in the same transaction as that
  reindex at the first start after the migration; while it is missing, each start reindexes
  every body again. A later change to the reference rules that needs every body read again
  takes a new key. Still written (with `memo_summaries_indexed`), no longer read since `035`.
- `runtime` key `memo_summaries_indexed` (`1`): every note has been indexed again after migration
  `035`: `memo_bodies.search_body`, `memo_links`, and the summary columns `memos.first_line`,
  `excerpt` and `title_key`, then the confidentiality rule once. Written, with
  `memo_links_indexed`, in the transaction that ends that pass, at the first start after the
  migration and before the first list; while it is missing, each start goes on with the pass.
  The pass reads one body at a time, and runs only when the database is opened to write (never
  by `khairan mcp`; an open that finds the keys reads them without taking the write lock), in write
  transactions of at most 400 ms or 5,000 notes with a pause of 110 ms between them (#1147): each
  transaction reads these keys and where the pass stands itself, so
  two processes started together share the pass instead of running it twice, and another
  process's write never waits for the whole pass (50,000 notes: about 6 s in all, 0.5 s at most
  for a write meanwhile; one transaction of 4 s before).
- `runtime` key `memo_reindex_after`: while the pass above runs, the id of the last note it went
  through (it goes on after it). Removed when the pass ends.
- `runtime` key `memo_lines_plain` (`1`): every note's `first_line`, `excerpt` and `title_key`
  have been written as plain text (1.2.1: 1.2.0 kept the Markdown marks, `**test** bonjour`).
  Written with the two keys above. A database that has `memo_summaries_indexed` but not this key
  gets those three columns rewritten from its titles and bodies at the next start, once, in short
  transactions as above, one body at a time; nothing else is rewritten. Until then, `khairan mcp` (read-only)
  reads the first lines from the bodies, as before the summaries were filled.
- `runtime` key `memo_files_labelled` (`1`): search reads the files a note holds by their labels (`memo_bodies.search_body`). The
  builds between 1.2.1, whose notes hold none, and 2.0.0 kept their address, `steno:file/12`: a search for « 12 » found the note. A
  database without this key gets that text written again at the next start for the notes that hold a file, once, in short
  transactions as above.
- `runtime` key `old_app_dismissed` (`1`): « Ne plus demander » on the offer to move Sténo 1.x's
  app to the Trash (`dismiss_old_app`): `old_app_status` answers `null` from then on.
- `runtime` key `device_sync` (JSON): what is turned on of the sync between the user's devices, on this
  computer ([§10](#10-sync-between-the-users-devices)). Absent: nothing.
- `runtime` key `settings_rev`: new random value on every settings save. A running core
  checks it every 5 s and reloads the settings (`steno://settings`) when another process
  (`khairan settings import`, `khairan init`, `khairan serve`) saved them. The app then applies them
  as after a save from its own windows: menu labels, global shortcuts (re-registered only when
  they changed) and the windows' theme.
- Backups, in `backups/` next to the database (mode `0600`): `steno-YYYY-MM-DD.db` taken by the
  maintenance task, at most 7, none older than 7 days or than `transcript_retention_days` if
  shorter; `avant-migration-v{N}-{YYYYmmdd-HHMMSS}.db`, the last 2 (none older than the
  retention either). A phone makes neither, and removes those it finds when it opens the database.
  `runtime` key `backups_outdated` (new random value): set when meetings
  are deleted (`delete_meeting`, `delete_project` with its meetings), a note is deleted
  (`delete_memo`, also used when an emptied note is left), or a retention purge deletes
  transcripts. Within a minute (or at the next start), the maintenance task takes
  today's backup again, deletes every other backup of both kinds, then clears the key if it
  still holds the value it read.
- Maintenance pass (20 s after start, then every 6 h): transcript retention (settings, then
  each project), backup refresh, backup pruning, today's backup, audio cleanup (recordings only: the folders of the
  files opened and of the files being imported, beside them, are left alone). Each step runs
  even when another one failed; each failure is logged with its cause. `runtime` key
  `backup_failure` (JSON `{since, error, notified}`): set when writing a backup fails (`since`:
  first failure in a row, `notified`: day of the last notification, at most one a day);
  deleted once a backup is written. `khairan doctor` shows it as a "Sauvegardes" warning.
  Maintenance runs on a blocking thread, and a backup reads on its own read-only connection, so
  the transcript, the heartbeat and the API do not wait for it. `delete_all_data` waits for the
  backup being written.
- Write transactions use `BEGIN IMMEDIATE` (the app and the CLI share the database).

Migrations after `001_init.sql` (the schema above):

| Migration | Change |
|---|---|
| `002_call_app.sql` | `meetings.call_app TEXT`: call app of the meeting (`teams`, `slack`, `zoom`…). |
| `003_context.sql` | `meeting_context(meeting_id PK, text, template, updated_at)`: free-text context and report template of a meeting; `context_files(id, meeting_id, name, kind, size, text, truncated, added_at)`: attached documents (extracted text), index `context_files(meeting_id, id)`. |
| `004_job_not_before.sql` | `jobs.not_before TEXT` (UTC, RFC 3339): a job waits until that time (delay left after the meeting to add context before the report is written; next try of a job whose agent is out of quota). |
| `005_planning.sql` | `meeting_context.event_id TEXT`: link to the calendar event; `meeting_participants(id, meeting_id, name, email, source DEFAULT 'manual')`: invited participants, index `meeting_participants(meeting_id, id)`. Planned meetings use `meetings.status = 'planned'`, with `started_at` set to the scheduled time. |
| `006_projects.sql` | `projects(id, name, context DEFAULT '', template, archived DEFAULT 0, created_at, updated_at)`: meetings grouped by hand, with a base context (free text) and a report format; `project_files(id, project_id, name, kind, size, text, truncated, added_at)`: documents of the base context (`ON DELETE CASCADE` on `projects`), index `project_files(project_id, id)`; `meetings.project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL`: a meeting belongs to at most one project, deleting a project detaches its meetings; index `meetings(project_id, started_at)`. |
| `007_project_language.sql` | `projects.language TEXT`: spoken language of the project's meetings (ISO 639-1, one of the retranscription languages), `NULL` = the settings'. |
| `008_project_settings.sql` | `projects.repo_ids TEXT`, `projects.connectors TEXT` (JSON arrays, `NULL` = all those checked in Settings), `projects.correlation TEXT`, `projects.confidential INTEGER DEFAULT 0`, `projects.retention_days INTEGER`: settings that narrow the global ones for the project's meetings. |
| `009_project_agent.sql` | `projects.agent TEXT`: agent, model and reasoning effort per use (`search`, `summary`, `quick`, JSON like `agent.tiers`) for the project's meetings; blank fields and `NULL` = the settings'. |
| `010_action_checks.sql` | `actions.check_status TEXT` (`done`, `in_progress`, `not_started`, `unknown`), `actions.check_evidence TEXT`, `actions.check_url TEXT`, `actions.checked_at TEXT`: the agent's last check of an open action, a suggestion the user confirms or dismisses; `NULL` = never checked. A new version of a meeting's summary clears the check of each action it writes (see `020`). |
| `011_project_status.sql` | `project_status(project_id PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE, markdown, updated_at, context_proposal)`: the project status written by the agent and the base context update it suggests (`NULL` = none), applied only when the user accepts it. |
| `012_replaced_decisions.sql` | `decisions.replaced_in TEXT REFERENCES meetings(id) ON DELETE SET NULL`, `decisions.replaced_by TEXT`, `decisions.replaced_at TEXT`: a later meeting of the project took a decision that replaces or contradicts this one (`replaced_by`: its text). Deleting that meeting, or a new version of its summary that no longer says so, makes the decision stand again. A new version of the replaced decision's own summary keeps the mark as long as it takes the decision again with the same text once normalized (case, accents and punctuation aside): the row stays, with its id and date, and takes the new wording; a decision it no longer takes is deleted, a new one is a new row. |
| `013_request_project.sql` | `requests.project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL`: a history question about one project's meetings (`ask_history` with `projectId`); `NULL` = all meetings. |
| `014_calendar_series.sql` | `meeting_context.event_series TEXT`, `meeting_context.event_title TEXT`: series and title of the calendar event a meeting is linked to; `project_series(series PRIMARY KEY, project_id REFERENCES projects ON DELETE CASCADE, title, added_at)`: calendar series whose occurrences join a project, index `project_series(project_id)`. |
| `015_project_source_rev.sql` | `projects.source_rev INTEGER DEFAULT 0`: raised each time one of its meetings may no longer be read (made confidential, deleted, moved out), so that a run started before saves nothing; `project_status.inputs TEXT`: the summaries the status was written from (`<count>:<sum of versions>`, `NULL` = written before this column). `requests.context_project INTEGER`, `requests.context_rev INTEGER`: project whose meetings an answer may quote, and its revision then. `jobs.claim TEXT`: the run a job was claimed by. Indexes `actions(meeting_id)` and `jobs(meeting_id)`. Also makes confidential the meetings of confidential projects, and forgets what nothing tells the origin of, when there ever was a project: statuses and proposals, action checks, agent sessions, and the replay of earlier answers. |
| `016_repo_ids_never_reused.sql` | `repos.id INTEGER PRIMARY KEY AUTOINCREMENT` (table rebuilt, rows kept): the id of a removed repository is never given to another one, so a project allowlist can never come to name a repository the user did not choose for it. Also drops from `projects.repo_ids` the ids of repositories removed before (an allowlist left empty becomes `[]`: no repository). |
| `017_shared_meetings.sql` | `meeting_shares(meeting_id PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE, share_id TEXT NOT NULL UNIQUE, imported_from, imported_at, exported_at)`: meetings shared as `.khairan` files (§5, "`.khairan` files"). `share_id`: a random UUID given to a meeting the first time it is exported, or the one of the file it was imported from. For an imported meeting: `imported_from` (sender's name, `NULL` when the file gives none), `imported_at` and `exported_at` (when the file was written: its revision); all three `NULL` for the user's own meeting. "Delete everything" empties it. |
| `018_shared_projects.sql` | `project_shares(project_id PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE, share_id TEXT NOT NULL UNIQUE, imported_from, imported_at, exported_at)`: projects shared as `.khairan` files (§5, "`.khairan` files", Project files), as `meeting_shares` for meetings. `share_id`: a random UUID given to a project the first time it is exported, or the one of the file that created it, or of the first file whose meetings it took in when it had none; a later file of the same project is then recognised. For a project that came from a file: `imported_from`, `imported_at`, `exported_at` as in `meeting_shares`; all three `NULL` for the user's own project. "Delete everything" empties it. |
| `019_meeting_merges.sql` | `meeting_merges(share_id PRIMARY KEY, meeting_id NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, merged_from, merged_at NOT NULL, exported_at NOT NULL, labels NOT NULL DEFAULT '{}')`, index `meeting_merges(meeting_id)`: meeting files merged into one of the user's meetings (§5, "`.khairan` files", Merge). `share_id`: the file's meeting, merged into one meeting at most; `merged_from` (sender's name, `NULL` when the file gives none) and `exported_at` are those of the newest file merged; `labels`: JSON object from the file's speaker labels to the labels their sentences took. `decisions.merged_from TEXT`, `actions.merged_from TEXT`, `report_refs.merged_from TEXT`: the share id of the file a merge added the row from (`NULL` for every other row); a summary or a correlation written again keeps those rows. "Delete everything" empties it. |
| `020_action_sources.sql` | `actions.source TEXT NOT NULL DEFAULT 'summary'`: `summary` (written by its meeting's summary) or `user` (noted by voice or typed while listening, `add_action`); an action saved before is `user` when a note of its meeting has the same text. `actions.due_restated INTEGER NOT NULL DEFAULT 0`: `1` when a later meeting's summary restated the action with a new due date (`continues`), `0` = the date its own summary gave. A new version of a meeting's summary merges its actions instead of replacing them (issue #188): each action it writes takes the row it matches best, each row once: owners that may be the same person (one missing, equal once normalized, or one starting with the other's words) and the same text once normalized, or at least 70 % of their significant words in common (normalized words of 3 characters or more, or holding a digit; Jaccard index) with the same words holding a digit. The row keeps its id, place and status (`done`), takes the new wording, owner (when one is given) and due date, except a due date set by a later meeting (`due_restated`), and loses its check. Other actions are new rows (`open`); the rows left over are deleted, except the user's. Rows a merged file added (`merged_from`) stay out of it, as before. |
| `021_meeting_indexes.sql` | Indexes `decisions(meeting_id)`, `decisions(replaced_in)`, `notes(meeting_id)`, `report_refs(meeting_id)`, `drafts(meeting_id)`: a meeting's rows (its page, its summary, a delete's `ON DELETE` actions) are looked up without scanning the table. No change to the data. |
| `022_meeting_notepad.sql` | Notepad during the meeting (#944): `notes.at_s REAL` (seconds on the transcript's timeline, the base of `segments.t0`, when the note was started while listening; `NULL` for a note added after the meeting), `notes.kind TEXT NOT NULL DEFAULT 'text'` (`text` or `mark`: "mark this moment", `at_s` is the point and the text an optional label), `notes.private INTEGER NOT NULL DEFAULT 0` (started during an aside: never in the summary, exports, `.khairan` files, search results for the agent, the MCP server). `notes_fts` (FTS5 on `notes.text`, kept by triggers, filled from the existing notes). A note is addressed by its `id`, or by `(meeting_id, at_s)`: the passage it relates to is read again from the transcript at that time, so it survives re-transcription. |
| `023_meeting_audio.sql` | `meeting_audio(meeting_id PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE, file, mime, bytes NOT NULL DEFAULT 0, duration_s NOT NULL DEFAULT 0, cuts NOT NULL DEFAULT '[]', error, updated_at NOT NULL)`: kept meeting audio (D-004, §5 "Kept meeting audio"). A row exists while keeping is on for the meeting, which is never confidential (making a meeting confidential deletes its row); `file` (a name in the data folder's `audio/`), `mime`, `bytes` and `duration_s` are set once the mixed track is encoded; `cuts`: JSON `[[t0, t1], …]`, the spans of the recording (sentence clock, seconds) cut from the file (asides); `error`: why it could not be kept. "Delete everything" empties it. `segments.merged_from TEXT`: the share id of the `.khairan` file a merge added the sentence from (`NULL` for every other one): nobody recorded it on this computer, so the kept audio has nothing for it (`MeetingAudio.no_audio`). |
| `024_meeting_extracts.sql` | Extracts of a meeting (#947). `extracts(id INTEGER PRIMARY KEY, meeting_id NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, t0 REAL, t1 REAL, title TEXT, share_id TEXT UNIQUE, created_at NOT NULL, updated_at NOT NULL)`, index `extracts(meeting_id)`: a passage of the transcript the user saved. `t0` / `t1`: its start and end on the transcript's timeline (the base of `segments.t0`; `NULL` when its sentences have no time); `title`: the user's one-line title or comment (`NULL`: none); `share_id`: the UUID of its own `.khairan` file, given at its first export. `extract_segments(extract_id REFERENCES extracts(id) ON DELETE CASCADE, segment_id REFERENCES segments(id) ON DELETE CASCADE, PRIMARY KEY (extract_id, segment_id))`, index on `segment_id`: the sentences it points at (never copied: a retranscribed sentence or a renamed speaker shows in it). A sentence deleted from the transcript leaves the extract. When none of its sentences is left (a newer `.khairan` file of an imported meeting rewrote the transcript with new ids), it shows the sentences of `[t0 - 1 s, t1 + 1 s]` (start not before, end not after), and the import that rewrote the transcript points it at them again, in the same transaction. Aside sentences and echoes are never in an extract, however its sentences are found. Making the meeting confidential deletes its extracts (`db/privacy.rs`), and an extract of a confidential meeting is refused. `extracts_fts` (FTS5 on `extracts.title`, kept by triggers): found by the user's search only. "Delete everything" empties both tables. |
| `025_segment_edits.sql` | `segments.original_text TEXT`: a sentence corrected by hand (#1025, `edit_segment`) keeps there the text it was transcribed with (`NULL`: never corrected, or restored). `segments.text` stays what everything reads (search and its full-text index, extracts, exports, `.khairan` files, the MCP server, a summary written again); the sentence's times, speaker and aside mark never change. The end-of-meeting re-transcription leaves a corrected sentence alone; a newer `.khairan` file of an imported meeting keeps the correction on a sentence the file still gives as it was transcribed (same `ts`, same text). |
| `026_report_edits.sql` | A summary edited by hand (#1026, `edit_report`): `edited INTEGER NOT NULL DEFAULT 0` on `report_versions` and on `reports` (the current version). An edit is a new version, marked `edited = 1`, with the agent and correlation of the version it changes and the date of the edit; the same text adds nothing. `restore_report_version` adds a copy of an earlier version as the newest one, with its text, agent, date, correlation and `edited` mark. What everything reads is the current text: exports, the copy for chat and mail, the vault export, `.khairan` files, `khairan mcp`, a correlation and the project status. A `.khairan` file does not carry the mark. The decisions and actions are not changed by an edit: they are corrected on their own (`053`). |
| `028_chapters.sql` | Chapters of a meeting's transcript and suggested extracts (#1030), written by the summary job with the summary, in the same transaction. `chapters(id INTEGER PRIMARY KEY, meeting_id NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, segment_id NOT NULL REFERENCES segments(id) ON DELETE CASCADE, title TEXT NOT NULL)`, indexes on `meeting_id` and `segment_id`: a topic the summary found, starting at a sentence (one chapter per sentence at most). `extract_suggestions(id INTEGER PRIMARY KEY, meeting_id NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, title TEXT NOT NULL)`, index on `meeting_id`, and `extract_suggestion_segments(suggestion_id REFERENCES extract_suggestions(id) ON DELETE CASCADE, segment_id REFERENCES segments(id) ON DELETE CASCADE, PRIMARY KEY (suggestion_id, segment_id))`, index on `segment_id`: an extract suggested for a moment behind a decision or an action, which only becomes a row of `extracts` when the user keeps it (`keep_extract_suggestion`; dismissed, it is deleted). Both belong to the summary that wrote them: a summary written again (by the agent, or brought by a newer `.khairan` file) replaces them; editing the summary by hand, restoring an earlier version or a correlation keeps them. Only sentences of the meeting that are neither an aside nor an echo are saved, and what is read leaves out a sentence that became one. A deleted sentence takes its chapter with it and leaves the suggestions it was in; a transcript rewritten with new sentence ids (a newer `.khairan` file) brings the file's chapters, or none. A confidential meeting has no suggestion (none is saved for it, and making a meeting confidential deletes them) and only the chapters of a summary the local AI wrote (making a meeting confidential deletes its chapters). |
| `029_meeting_tags.sql` | Tags on meetings (#1034): `meeting_tags(meeting_id NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, tag NOT NULL, tag_key NOT NULL, PRIMARY KEY (meeting_id, tag_key)) WITHOUT ROWID`, index `meeting_tags(tag_key)`. Free labels typed by the user (`set_meeting_tags`, `tag_meetings`), never proposed by an AI; `tag`: as shown, `tag_key`: its lowercase form, what tags are compared by (a meeting has a tag once whatever its case; a tag typed again takes the spelling it already has elsewhere). At most 30 tags of 40 characters on a meeting. A filter of the meetings list, the search and `khairan mcp` (`search_meetings`), written in the note-vault export's `tags` header and carried by `.khairan` files. A confidential meeting keeps its tags on the computer: like the meeting, they stay out of `khairan mcp`, exports and `.khairan` files. "Delete everything" empties it. |
| `030_person_merges.sql` | A page per participant (#1035): `person_merges(name_key TEXT PRIMARY KEY, person_key TEXT NOT NULL, merged_at TEXT NOT NULL) WITHOUT ROWID`, index `person_merges(person_key)`. A person is a name found in a meeting that took place (not a planned one): a calendar or typed participant (`meeting_participants`), a named speaker (`speakers.display_name`), or an action owner (`actions.owner`, read as its speaker's name when it is a speaker label of its meeting, left out when that label has no name; « Moi », « Eux », « Salle », « Eux-N » are never people). Names are compared by their key: lowercase, without accents, punctuation as spaces (`text::normalize`). A row says the spelling `name_key` was merged by hand into the person `person_key` (`merge_people`), which is never itself merged into someone else; `separate_person` deletes it. Nothing else is stored: the page is built from the meetings each time it is opened. Read by the app only: never by `khairan mcp`, the exports or `.khairan` files. "Delete everything" empties it. |
| `031_meeting_origins.sql` | Meetings imported from another tool's file (#1049, #1050): `meeting_origins(meeting_id PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE, kind NOT NULL, name NOT NULL, external_id, imported_at NOT NULL)`, unique index `meeting_origins(kind, external_id) WHERE external_id IS NOT NULL`. `kind`: `file` (a transcript file, `import_transcript`) or `granola` (a Granola export); `name`: the file's name, as shown on the meeting's page; `external_id`: the id the file gives the meeting in the tool it comes from (a Markdown front matter's `id`, `granola_id`…), `NULL` when it gives none: a later import of the same id returns the meeting already there instead of creating it again (deleting the meeting forgets it). Read by the app only (`MeetingDetail.origin`). "Delete everything" empties it. |
| `032_memos.sql` | Notes outside meetings, called memos in the code (#1081). `memos(id INTEGER PRIMARY KEY, title NOT NULL DEFAULT '', body NOT NULL DEFAULT '', project_id REFERENCES projects(id) ON DELETE SET NULL, confidential NOT NULL DEFAULT 0, source NOT NULL DEFAULT 'typed', created_at NOT NULL, updated_at NOT NULL)`, indexes on `updated_at` and `project_id`; `memos_fts` (FTS5 on `title` and `body`, kept by triggers); `memo_tags(memo_id NOT NULL REFERENCES memos(id) ON DELETE CASCADE, tag NOT NULL, tag_key NOT NULL, PRIMARY KEY (memo_id, tag_key)) WITHOUT ROWID`, index on `tag_key`: tags as for meetings (`029`). `title`: one line, 500 characters at most; `body`: Markdown as typed, 1 MiB at most; `source`: `typed` (later sources get their own value). A memo in a confidential project is confidential, and stays so when its project is deleted, moved or made public: only the user makes it public again. Retention never deletes memos. |
| `033_summary_sources.sql` | The transcript sentences a decision or an action of a summary comes from (#1099). `decision_sources(decision_id NOT NULL REFERENCES decisions(id) ON DELETE CASCADE, segment_id NOT NULL REFERENCES segments(id) ON DELETE CASCADE, PRIMARY KEY (decision_id, segment_id)) WITHOUT ROWID` and `action_sources(action_id … REFERENCES actions(id), segment_id …)` of the same shape, each with an index on `segment_id`. Written by the summary job only (`save_summary`); kept by a hand edit of the summary, a restore, correlation and making a meeting confidential. Read with the item as its `source` (`ItemSource`): a sentence that became an aside or an echo is left out, and an item with none left has no `source`. A database opened read-only before this migration ran lists decisions and actions without `source`. |
| `034_memo_links.sql` | References in notes (#1092). `memos`, `extracts`, `actions` and `decisions` are rebuilt with `id INTEGER PRIMARY KEY AUTOINCREMENT` (rows, ids, columns, defaults, keys and indexes kept): the id of a deleted row is never given to another one, so a reference typed in a note never comes to point at a row the user did not cite (ids freed before this version may be given once more: nothing referenced them). The rows of their children (`memo_tags`, `extract_segments`, `action_sources`, `decision_sources`) are saved and put back around the rebuild, once the rebuilt table has its name again (`DROP TABLE` with foreign keys on would delete them). `memos.search_body TEXT NOT NULL DEFAULT ''` (last column): the body as search reads it, link addresses left out, written by the core with every body write (starts as the body). `memos_fts` is now FTS5 on `title` and `search_body` (triggers `memos_ai`, `memos_ad`, `memos_au AFTER UPDATE OF title, search_body`): search matches labels and text, never a reference's address (a `steno:` address typed outside a reference, in a code span or as the destination of a refused nested link, stays text as typed). `memo_links(memo_id NOT NULL REFERENCES memos(id) ON DELETE CASCADE, kind NOT NULL, target NOT NULL, embed NOT NULL DEFAULT 0, confidential NOT NULL DEFAULT 0, PRIMARY KEY (memo_id, kind, target, embed)) WITHOUT ROWID`, index `memo_links(kind, target)`: the references a note's body holds, one row per distinct `(kind, target, embed)`, derived from the body and kept by the core in the same transaction as every body write (never written otherwise). At the first start after this migration the core reindexes every existing body (`search_body` and `memo_links`) in one transaction. A new note never takes the id of a meeting a note cites. `kind`: `note`, `meeting`, `extract`, `person`, `project`, `action` or `decision`; `target`: the id the `steno:` address names (§9 Inputs; a person's key for `person`); `embed`: `1` for an embed (`![…](steno:…)`), `0` for a link; `confidential`: the target was confidential when last seen (kept when the target no longer exists; always `0` for a person and for a note citing itself). The flags are set by the core: when a body is written (from the target's flag of now); when a meeting becomes confidential, its extracts' rows before the extracts are deleted; and at the end of every transaction that writes a body, changes a note's project or confidentiality, or changes a meeting's or a project's confidentiality or membership (merges included), where the one rule runs: a reference whose existing target is confidential (a meeting, a project, another note, an action or a decision of a confidential meeting) is flagged, a note holding a flagged reference becomes confidential, and again until no note changes (since #1147 it starts from what the transaction changed and follows the citers through the `memo_links(kind, target)` index, never reading every reference). These flags and `memos.confidential` only ever go from `0` to `1` on their own; a row goes back to `0` only when its body is written again (or the user makes the note public, which first rechecks its rows against their targets of now), and only the user makes a note public. A `.khairan` import runs the rule too, in its transaction, when it creates a confidential meeting (its own flag or its project's) or a confidential project: a note may already cite its id, or an action or a decision of it (`db/shares.rs`). Index `segments_meeting_speaker` on `segments(meeting_id, speaker)`: finding the people of the meetings (an action owner among a meeting's speaker labels) no longer reads every sentence of the meeting. |
| `035_memo_bodies.sql` | Note bodies out of the `memos` row (#1111): lists, paging and the `[[` candidates no longer read a body (up to 1 MiB each). `memo_bodies(memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE, body TEXT NOT NULL DEFAULT '', search_body TEXT NOT NULL DEFAULT '')`: one row per memo, written by the core with the memo, filled from `memos.body` and `memos.search_body`. `memos` loses `body` and `search_body` (`ALTER TABLE … DROP COLUMN`: rewritten in place, not dropped, so `memo_tags`, `memo_links`, ids and the `AUTOINCREMENT` sequence are kept) and gains `first_line`, `excerpt` and `title_key` (`TEXT NOT NULL DEFAULT ''`), derived and written by the core only, with the title or the body: `first_line` and `excerpt` are the first two lines of the body left with text once references read as their labels, trimmed and cut to 200 characters (no `…`); `title_key` is the trimmed title, else `first_line`, cut to 120 characters and normalized (a note with neither: its dated title in French and in English, « Note du 15/12/2026 10:42 Note of 2026-12-15 10:42 », normalized). They start empty and the core fills them at the first start after the migration, before the first list (`runtime` key `memo_summaries_indexed`). Indexes `memos_confidential_project` on `memos(confidential, project_id)` and `memos_created` on `memos(unixepoch(created_at))` (the instant the `createdFrom` filter compares: counting the notes created since a date reads a range of it); `memos_project` (`032`) is dropped and replaced by `memos_project_updated` on `memos(project_id, updated_at)`, so one project's list walks its notes in the list's order and stops at the page. `memos_fts` (FTS5 on `title` and `search_body`, same tokenizer) now reads its text through the view `memo_search(id, title, search_body)` (`memos` joined with `memo_bodies`), rebuilt by the migration; triggers `memo_bodies_ai` (a body inserted), `memo_bodies_au` (`search_body` changed), `memos_au` (`title` changed, for a memo that has a body) and `memos_bd` (`BEFORE DELETE` on `memos`: out of the index before the cascade removes the body) replace `memos_ai`, `memos_ad` and `memos_au`. Search hits, tags, links, ids and confidential flags are unchanged. |
| `036_memo_updated_instant.sql` | Notes listed by the instant they last changed (#1151): a note's dates carry the local offset of when they were written, so their text does not sort across a clock change or a time zone. `memos_updated` and `memos_project_updated` are dropped and created again on `memos(unixepoch(updated_at))` and `memos(project_id, unixepoch(updated_at))`, the expression the lists and their `after` cursor now order by (as the meeting lists order by `unixepoch(started_at)`): a list still walks its index in its order and stops at the page. The stored dates are unchanged. |
| `037_memo_revision.sql` | A revision per note (#1152): `memos.revision INTEGER NOT NULL DEFAULT 1` (existing notes start at 1, as a new one does). Raised by the core in the same transaction as every write that changes a note's title, body, project or confidentiality or its tags: `update_memo` (by exactly one per call that changes something, whatever it changed on the way), `set_memo_tags`, a note made confidential by what it cites (`links::spread`), its project made confidential, merged into another or deleted (the note leaves it). A write of what the core derives from a note (`first_line`, `excerpt`, `title_key`, `search_body`, `memo_links`) does not raise it. `update_memo` refuses a change made on another revision than the stored one (`baseRevision`, §5). A database opened read-only before this migration (`khairan mcp`) reads every note at revision 1. |
| `038_memo_files.sql` | Files attached to notes outside meetings (#1095): `memo_files(id INTEGER PRIMARY KEY AUTOINCREMENT, memo_id NOT NULL REFERENCES memos(id) ON DELETE CASCADE, name NOT NULL, mime NOT NULL, size NOT NULL, sha256 NOT NULL, text NOT NULL DEFAULT '', truncated NOT NULL DEFAULT 0, added_at NOT NULL)`, indexes `memo_files(memo_id, id)` and `memo_files(sha256)`. The files themselves are **not in the database**: each is `files/<sha256>` in the data folder (folder 0700, file 0600), named by the SHA-256 of its content (lowercase hexadecimal), so the same content attached twice is stored once; only the core writes both. `name`: as given, cleaned ([Note attachments](#note-attachments), §9); `mime`: `image/png`, `image/jpeg`, `image/gif` or `image/webp` only when the content is one (read from its first bytes), else a type from the extension or `application/octet-stream`; `text`: extracted when added as for a meeting's documents (`add_context_file`: same formats, 60,000 characters, `truncated`), `''` for any other file. AUTOINCREMENT: an id is never given again, so a `steno:file/<id>` left in a note never names another file. `memo_files_fts` (FTS5 on `name` and `text`, external content, kept by triggers, the cascade included): its own index, read by the user's search only (`search`, `memo_file` hits), never by `list_memo_summaries { query }`, `list_notes` or an agent. A file is written to a temporary name in `files/` (`tmp-…`), then renamed in the transaction that inserts its row; deleting an attachment or its note removes the file, in a transaction, once no row names its SHA-256 any more. The maintenance pass (20 s after the start, then every 6 hours) removes the files no row names and temporary files older than an hour. Not copied into the database backups (only the rows are). "Delete everything" empties the table and removes `files/`. A database opened read-only before this migration (`khairan mcp`) reads every note without attachments. |
| `039_note_runs.sql` | AI work about a note outside meetings (#1146). `jobs.memo_id INTEGER` (no foreign key, as `jobs.meeting_id`): the note a job belongs to, with the partial index `jobs_memo(memo_id, type) WHERE memo_id IS NOT NULL`. `requests.notes_rev INTEGER`: the notes' revision (`runtime` key `notes_rev`) an answer was written at, when its run could read notes (`steno` ticked as a connector), with the partial index `requests_notes(meeting_id) WHERE notes_rev IS NOT NULL`; `NULL` for every earlier request. A database opened read-only before this migration (`khairan mcp`) returns its answers as before. |
| `040_memo_rewrites.sql` | Waiting AI rewrite proposal for a note outside meetings (#1084): `memo_rewrites(memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE, body TEXT NOT NULL, base_revision INTEGER NOT NULL, agent TEXT NOT NULL, created_at TEXT NOT NULL)`. At most one proposal per note (a newer rewrite replaces an older one; deleting the note drops it; turning the note confidential drops a proposal written by a remote agent, while one by the local AI, `agent = 'local'`, stays, D-016). A proposal is saved only while its job's row is still `running` under the run's claim, in the same transaction (a dismissed or replaced run writes nothing). A database opened read-only before this migration (`khairan mcp`) reads every note without a proposal. |
| `041_memo_origins.sql` | Origin of notes imported from external files, folders or `.zip` archives (#1096): `memo_origins(memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE, source_path TEXT NOT NULL, content_sha256 TEXT NOT NULL, imported_at TEXT NOT NULL)` with index `memo_origins_lookup(source_path, content_sha256)`. Re-importing the exact same `(source_path, content_sha256)` skips it while its note is not in the trash (#1169); a modified file is imported as a new note without overwriting the earlier one. A note made from a share of a phone records `source_path` `share:<folder>` and an empty `content_sha256` there ([Shares from other apps](#shares-from-other-apps)): no migration. |
| `042_correlation_notes_rev.sql` | Notes revision (`runtime` key `notes_rev`) recorded on correlations and action checks run with `khairan` ticked (#1191): `reports.correlation_notes_rev INTEGER`, `report_versions.correlation_notes_rev INTEGER` and `actions.check_notes_rev INTEGER`, with partial indexes `reports_correlation_notes(meeting_id) WHERE correlation_notes_rev IS NOT NULL` and `actions_check_notes(meeting_id) WHERE check_notes_rev IS NOT NULL`. Once `notes_rev` moves on, those results leave agent prompts, `khairan mcp`, exports and `.khairan` shares and are marked stale in the app. A database opened read-only before this migration (`khairan mcp`) treats them as `NULL`. |
| `043_memo_assists.sql` | Waiting remote agent assist proposal for a public note (#1101, D-017): `memo_assists(memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE, action TEXT NOT NULL, selection TEXT, original TEXT NOT NULL, payload_json TEXT NOT NULL, base_revision INTEGER NOT NULL, agent TEXT NOT NULL, created_at TEXT NOT NULL)`. At most one proposal per note (a newer request replaces an older one; turning the note confidential or deleting it drops the row). Never populated by `khairan mcp`. A database opened read-only before this migration reads every note without a proposal. |
| `044_memo_pins_and_sort.sql` | Pinning and sort orders for notes (#1171): `memos.pinned_at TEXT` (RFC 3339 when pinned, `NULL` when not pinned; local presentation only, never exposed by `khairan mcp` or exports), partial indexes `memos_pinned(unixepoch(pinned_at), id)` and `memos_project_pinned(project_id, unixepoch(pinned_at), id)` (`WHERE pinned_at IS NOT NULL`), widened `memos_created(unixepoch(created_at), id)`, and sort indexes `memos_project_created(project_id, unixepoch(created_at), id)`, `memos_title_order(title_key, id)` and `memos_project_title(project_id, title_key, id)`. A database opened read-only before this migration treats `pinned_at` as `NULL`. |
| `045_memo_trash.sql` | 30-day trash for deleted notes (#1169, D-018): `memos.deleted_at TEXT` (`NULL` for active notes, RFC 3339 when trashed); partial index `memos_deleted(unixepoch(deleted_at), id) WHERE deleted_at IS NOT NULL` for trash listing and 30-day maintenance purge; active-note list indexes (`memos_updated`, `memos_project_updated`, `memos_created`, `memos_project_created`, `memos_title_order`, `memos_project_title`, `memos_pinned`, `memos_project_pinned`) narrowed to `WHERE deleted_at IS NULL` so lists keep their budgets with thousands of trashed notes. A database opened read-only before this migration treats every note as active. |
| `046_memo_folders.sql` | Nested note folders (#1221): `memo_folders(id INTEGER PRIMARY KEY AUTOINCREMENT, parent_id INTEGER REFERENCES memo_folders(id) ON DELETE CASCADE, project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL, name TEXT NOT NULL, position INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL)` with indexes `memo_folders_parent(parent_id, position)` and `memo_folders_project(project_id)`; `memos.folder_id INTEGER REFERENCES memo_folders(id) ON DELETE SET NULL` with the partial indexes `memos_folder(folder_id) WHERE folder_id IS NOT NULL` (a folder's notes, trashed ones included) and `memos_place(project_id, folder_id, deleted_at) WHERE deleted_at IS NULL` (the tree's counts, one covering walk). Invariants kept by the core: a folder's `project_id` is its parent's, a note's folder is one of its project's (a note whose project changes leaves its folder; a folder moved to another project takes its sub-folders and notes, trashed ones included). A folder has **no confidentiality of its own**: its notes follow their project's rules, and moving never makes a note public. Deleting a folder trashes its notes and removes its sub-folders (`ON DELETE CASCADE`); a trashed note then has no folder, and is restored at its project's root. A project's deletion leaves its folders at the root of « No project » with its notes (`ON DELETE SET NULL` on both); a merge moves them to the project merged into. "Delete everything" empties the table. A database opened read-only before this migration (`khairan mcp`) reads every note without a folder. |
| `047_memo_sync.sql` | Notes kept in step with a folder on disk (two-way sync, #1245). `memos.uid TEXT` with the unique partial index `memos_uid(uid) WHERE uid IS NOT NULL`: a random UUID v4 given to a note when it first enters a link, or adopted from a file's `khairan_id`, never the integer id (two computers syncing the same folder never mistake one note for another). `memo_sync_links(id INTEGER PRIMARY KEY AUTOINCREMENT, project_id INTEGER REFERENCES projects(id) ON DELETE CASCADE, folder_id INTEGER REFERENCES memo_folders(id) ON DELETE CASCADE, dir TEXT NOT NULL UNIQUE, state TEXT NOT NULL DEFAULT 'syncing', pending_deletions INTEGER NOT NULL DEFAULT 0, last_sync_at TEXT, last_error TEXT, file_errors TEXT NOT NULL DEFAULT '[]', created_at TEXT NOT NULL, CHECK ((project_id IS NULL) <> (folder_id IS NULL)))` with the unique partial indexes `memo_sync_links_project(project_id)` and `memo_sync_links_folder(folder_id)`: a project root or a note folder linked to the canonical absolute path `dir` (exactly one of them; each, and each `dir`, linked once); `state`: `syncing`, `active`, `paused_confidential`, `paused_deletions` or `missing`; `pending_deletions`: files gone that wait for the user; `file_errors`: JSON `[{path, error}]` of the last pass, at most 20. `memo_sync_files(memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE, link_id INTEGER NOT NULL REFERENCES memo_sync_links(id) ON DELETE CASCADE, rel_path TEXT, disk_sha256 TEXT, disk_size INTEGER, disk_mtime_ns INTEGER, note_sha256 TEXT, synced_revision INTEGER NOT NULL, synced_title TEXT NOT NULL, title_key INTEGER NOT NULL DEFAULT 0, extra_front_matter TEXT NOT NULL DEFAULT '', refs TEXT NOT NULL DEFAULT '[]', conflict_at TEXT, synced_at TEXT NOT NULL)` with the unique partial index `memo_sync_files_path(link_id, rel_path) WHERE rel_path IS NOT NULL` and `memo_sync_files_link(link_id)`: one row per synced note, what its file (`rel_path`, POSIX, relative to `dir`; `NULL`: no file, a confidential note withheld) and the note held at the last sync: the file's SHA-256, size and modification time, the SHA-256 of the file Khairan rendered for the note, the note's revision and title, whether the file had a `title:` key, its front-matter lines Khairan does not own (verbatim, never searched nor sent to an AI), the `steno:` addresses of the body last written (a reference coming back from disk is kept only if it is one of them), and when a conflict copy was made. Written by the core only; read by the app only (never by `khairan mcp`). Deleting a project, a linked folder or a note drops its link or its row and leaves the files on disk. "Delete everything" empties both tables. |
| `048_memo_wikilinks.sql` | The wikilinks (`[[Name]]`) of each note's body (#1276): `memo_wikilinks(memo_id INTEGER REFERENCES memos(id) ON DELETE CASCADE, target TEXT NOT NULL, stem TEXT NOT NULL, typed TEXT NOT NULL, PRIMARY KEY (memo_id, target)) WITHOUT ROWID` and the index `memo_wikilinks_stem(stem, target)`: one row per distinct name, `target` as names are compared (NFC, lowercase, without `.md`), `stem` its last part, `typed` the text between the brackets of the first one. Derived from the body and written with it, for every note; no note id is stored: which note a name means is looked up in the linked folder when it is asked for ([§9 Linked note folders](#linked-note-folders)). Never read for confidentiality. Filled once for existing notes at the first opening (`runtime` key `memo_wikilinks_indexed`) |
| `049_wikilink_renames.sql` | The wikilinks a rename in Khairan left behind (#1279): `memo_wikilink_renames(citer_id INTEGER REFERENCES memos(id) ON DELETE CASCADE, target TEXT NOT NULL, memo_id INTEGER REFERENCES memos(id) ON DELETE CASCADE, link_id INTEGER REFERENCES memo_sync_links(id) ON DELETE CASCADE, renamed_at TEXT NOT NULL, asked INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (citer_id, target)) WITHOUT ROWID` and the indexes `memo_wikilink_renames_link(link_id, asked)` and `memo_wikilink_renames_memo(memo_id)`: the note `citer_id` names the note `memo_id` by `target`, the name its file had (as `memo_wikilinks.target`). A name in a note stays the note's it meant first, whoever takes that name afterwards. A row lives until the new name is written, the name leaves the citing note, or the user chooses to leave it; `asked`: it waits for that choice. `memo_sync_files.named_at INTEGER`: when Khairan gave the file its present name (Unix seconds), `NULL` for a name that came from the disk or from before |
| `050_memo_embeds.sql` | The files each note's body embeds by their path (#1277): `memo_embeds(memo_id INTEGER REFERENCES memos(id) ON DELETE CASCADE, target TEXT NOT NULL, file_id INTEGER REFERENCES memo_files(id) ON DELETE SET NULL, made INTEGER NOT NULL DEFAULT 0, path TEXT, size INTEGER, mtime_ns INTEGER, error TEXT, PRIMARY KEY (memo_id, target)) WITHOUT ROWID` and the partial index `memo_embeds_file(file_id)`. Derived from the body and kept with every body write, one row per path as typed (`target`); filled once for the notes already there (`runtime` key `memo_embeds_indexed`). `file_id`: the note's attachment it means; `made`: the sync made that attachment; `path`, `size`, `mtime_ns`: the file of the linked folder last read for it, not read again while they stay the same; `error`: why it was refused |
| `051_memo_sync_attachments.sql` | The copies a linked folder holds of the files attached in Khairan (#1277): `memo_sync_attachments(link_id INTEGER NOT NULL REFERENCES memo_sync_links(id) ON DELETE CASCADE, memo_id INTEGER NOT NULL, file_id INTEGER NOT NULL, path TEXT NOT NULL, sha256 TEXT NOT NULL, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL, written INTEGER NOT NULL, made INTEGER NOT NULL DEFAULT 0, error TEXT, PRIMARY KEY (link_id, memo_id, file_id)) WITHOUT ROWID`. `memo_id` and `file_id` have no foreign key: the row outlives them until the copy is removed. `path`: relative to the folder; `sha256`, `size`, `mtime_ns`: the copy as last written or read; `written`: Khairan wrote it (`0`: the folder held it already, it is never removed); `made`: the sync made the attachment, from a change of the copy; `error`: why its new content was refused |
| `052_memo_versions.sql` | The earlier texts of a note (#1168, D-020): `memo_versions(id INTEGER PRIMARY KEY, memo_id INTEGER NOT NULL REFERENCES memos(id) ON DELETE CASCADE, saved_at TEXT NOT NULL, written_at TEXT NOT NULL, reason TEXT NOT NULL, chars INTEGER NOT NULL, body BLOB NOT NULL)`, indexes `memo_versions_memo(memo_id, id)` and `memo_versions_saved(unixepoch(saved_at))`. A row is the body a save replaced (the text only: neither the title, the tags nor the project), UTF-8 compressed with zlib; `saved_at`: when it was replaced; `written_at`: the note's `updated_at` then; `reason`: what replaced it. Written in the transaction of the save, by `db::memo_versions::keep_replaced` only. **When**: `ai`, `restore` and `conflict` always; `edit` (typing, dictation) when the newest version, or without one the note's creation, is 10 minutes old or more, or when the save drops a block (500 bytes, or at least 100 that are half of the text) and the newest version is a minute old or more; `sync` (the note's file changed in its linked folder) and `device` (the note changed on another device of the user, §10) as `edit`, and always when the newest version is not of the same reason; `sync` always too when the text replaced is not the one the file had at the last pass (typed in Khairan before the note was thrown away: its file, written in meanwhile, brings it back), and `device` when each device had changed the text without the other, or this one was put back to an older copy. Never for a blank text, for the text of the newest version, nor for a change the user did not make to that note (links following a rename, addresses of attachments). **Trimming**: 50 versions a note and 90 days (`saved_at`), at each new version, and by age in the daily maintenance (which does not replace the backups). A save reads no version but the date and the reason of the newest. They follow the note: hidden while it is in the trash, back with it, deleted with it and by « Tout supprimer »; no list, search, export, copy of a note, linked folder, company server or `khairan mcp` reads them |
| `053_corrections.sql` | Decisions and actions corrected by hand (#1290, `update_action`, `update_decision`, `remove_action`). `decisions.summary_text`, `actions.summary_text`: the summary's own wording once the text was changed (`NULL`: not corrected). `actions.summary_owner` with `actions.owner_edited INTEGER NOT NULL DEFAULT 0`: the same for the owner (the summary may have given none). `actions.due_edited_at TEXT`: when the due date was set by hand. Table `removed_actions` (the action's columns, its id as primary key, `meeting_id` with `ON DELETE CASCADE`, `segments` as a JSON array of its sentences' ids, `removed_at`): actions removed by the user, apart from `actions` so that no list, count, search, export, `.khairan` file, prompt or `khairan mcp` can show one. A summary written again (and a newer `.khairan` file of an imported meeting) matches a corrected row by the summary's own wording and owner as well as the corrected ones, keeps every corrected field and writes the others, keeps a corrected row it leaves out, and leaves out an action matching a removed one (the same words whoever it is now given to, or a close wording for an owner that may be the same person; a different number, such as another ticket, is another action). A decision is matched on normalized text; a corrected one also on a close wording. A due date set by hand is moved by another meeting's summary (`continues`) only when that meeting started after it was set. Read outside the summary editor (below), a summary's « Décisions » and « Actions » sections are written from the rows once one was corrected or removed. |
| `054_meeting_trash.sql` | 30-day trash for meetings (#1258, D-022): `meetings.deleted_at TEXT` (`NULL` outside the trash, RFC 3339 when trashed) with the partial index `meetings_trashed(id) WHERE deleted_at IS NOT NULL`; the views `live_meetings`, `live_decisions` (a decision replaced in a trashed meeting reads as not replaced) and `live_<table>` for every other table holding a `meeting_id` but `jobs`, which leave the trashed meetings out and through which [every read goes](#meetings-trash); triggers `jobs_not_for_trashed` and `requests_not_for_trashed` refuse to queue anything for a trashed meeting. A database opened read-only before this migration reads every meeting (temporary views). |
| `055_note_templates.sql` | Note templates (#1172): `note_templates(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, name_key TEXT NOT NULL UNIQUE, confidential INTEGER NOT NULL DEFAULT 0, project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL, tags TEXT NOT NULL DEFAULT '[]', body TEXT NOT NULL)`: a text to start a note from, saved from a note (`name_key`: the name in lower case; `tags`: a JSON array). A table of their own, never notes: no list of notes, search, « Récents », link menu, export, `.khairan` file, project template, linked folder or `khairan mcp` reads them, none is ever given to an AI, an agent or a server, and they **stay on this computer**: not in the settings export, not in the sync between devices. `confidential`: whether the note was confidential when saved, by itself, its project or what it cites; set for good, as a note's, when the template's project is made confidential, or when a merge moves the template into a confidential one (triggers `note_templates_of_a_confidential_project` and `note_templates_into_a_confidential_project`). A project's merge moves its templates to the project merged into. Deleting a template marks the backups outdated; replacing its text does not, as for a note's. A template carries no attached file. The lists read every column but `body`, which is last. Deleting or trashing the note does not touch the templates made from it; deleting a project clears `project_id`; "Delete everything" empties the table. |
| `056_note_of_the_day.sql` | The note of the day (#1178): `memos.day TEXT`, the local date (`YYYY-MM-DD`) a note is the note of, `NULL` for every other note, with the partial unique index `memos_day(day) WHERE day IS NOT NULL AND deleted_at IS NULL` (one per day outside the trash). Such a note is an ordinary note in everything else: search, tags, project, confidentiality, history, exports, `khairan mcp`, linked folders. Only `add_day_note_line` sets `day`; a copy, a template or an import is an ordinary note; the user's linked devices share [one note of the day](#the-note-of-the-day). A new day note clears the `day` of the same day's notes in the trash, which come back ordinary when restored. A database opened read-only before this migration reads no `day` anywhere. |
| `057_report_translations.sql` | A meeting's summary written in another language (#1028, D-024): `report_translations(meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, language TEXT NOT NULL, markdown TEXT NOT NULL, source_hash TEXT NOT NULL, agent TEXT NOT NULL, created_at TEXT NOT NULL, PRIMARY KEY (meeting_id, language))` and its view `live_report_translations`. One translation a language, replaced once a newer one is written. `source_hash`: SHA-256 (lowercase hexadecimal) of the text translated, the current summary as read outside its editor; a translation is out of date while it differs. `agent`: the agent that wrote it (`local` for the local AI). Never read by search, a prompt, an export on its own, a `.khairan` file or `khairan mcp`, and not synced between devices. Deleted with its meeting and by "Delete everything"; hidden while the meeting is in the trash. |
| `058_note_points.sql` | Points to raise (#1098): `notes.point_state TEXT` (`covered`, `not_covered` or `unverified`), `notes.point_by TEXT` (`summary` or `user`), `notes.point_at_s REAL` (the passage a summary found) and `notes.carried_to TEXT` (the planned meeting a point was carried over to; index `idx_notes_carried_to`; a meeting id a line names is never given again). A **point** is not stored as such: it is a line prepared before the meeting (`Note::is_before`), not private, not a mark, that is a task item with some text (`points::of`); a ticked box means covered. The lines right under it that are indented deeper, prepared before the meeting and neither private nor marks, are its **details**, and so are the later lines of a row stored on several; a nested check box is a point of its own. These columns travel nowhere: no export, `.khairan` file, merge, server or `khairan mcp` reads them. |
| `059_device_sync.sql` | Sync between the user's own devices (#1180, D-023, [§10](#10-sync-between-the-users-devices)); every table is empty until the sync is turned on, which nothing in the interface does yet. `memo_folders.uid TEXT` (`NULL`: not named yet; unique index `memo_folders_uid`): the folder's name on every device, as `memos.uid`; `memo_folders.updated_at TEXT` (`NULL`: never): when the user last renamed or moved it; `memo_folders.private INTEGER NOT NULL DEFAULT 0` (partial index `memo_folders_private`): it left a confidential project, and is told to no device until the user puts there something that is not confidential; the migration sets it on the folders that left one before and hold nothing but confidential notes. `memo_sync_gone`: the row of `memo_sync_files` of a note another device deleted for good, by the note's id and `uid`, until its file is gone too or the note is back. `sync_state` (one row while the sync is on): the group, this device's id, the `epoch` and the last number of its numbering, the greatest clock given or seen, the format `level` of the version that last read the others, `mode` (`joining`: the group is read for the first time; `matching`: it was just read whole; `restored`: the database is an older copy), `held` (deletions wait for the user's answer), `writer` (what gives the values written here: the device, until its database turns out to be an older copy), `former` (the writer before it) and `since` (from when `writer` writes, in milliseconds), `told_at` (all that was written here before that instant, in milliseconds, was told to another device), `file` (the file the database was in when it was last opened; `copy` in a copy Khairan made). `sync_objects`: each exchanged object by `kind` and `uid`, its row here (`local_id`, kept once it is gone, `here`), whether its deletion is still to be announced (`gone`) or done (`dying`), whether a value waits for something (`pending`), its number `seq`, its `state` (JSON: the stamp and the SHA-256 of each value, never the value unless the tables hold another one). `sync_items`: the uids of the parts a link or a value names (attachment, project document, action, decision, extract), kept once the part is gone. `sync_dirty`: the rows written since they were last read, when each was last written (`at`), when it was made (`made`, `0`: before the sync was turned on) and whether it is still to be read for the first time (`before`), filled by `TEMP` triggers that only exist while the sync is on. `sync_waits`: what an object waits for (a project or a folder not here yet, the target of a link in a note, the content of an attachment). `sync_devices`: the devices of the group with their public keys. `sync_peers`: how far each one was read, how far it was told this one (`told`), and how the last exchange went. |
| `060_device_sync_space.sql` | What the database remembers of the online space of that sync ([§10](#the-online-space)); empty until the user picks one. `sync_space_own`: the files this device has there, by their number (`written`), noted before each is there, with the start of the name of their numbering (`epoch`), `lost` (1: there, and unknown to this database: it is an older copy of the one that wrote it, and reads it) and `seen` (when it was last there, in seconds since 1970; `NULL`: it may never have been); forgotten a month after it went. `sync_space_read`: how far the files of each other device were read (`epoch`, `next`), and `after`, the number of the file the device that let this one in must have there before it is read. `sync_space_unnamed`: the contents of attachments nothing names any more, and since when. |
| `061_device_sync_meetings.sql` | The [meetings](#meetings) in that sync. `sync_dirty.follows TEXT`: of a meeting, the stamp of the change made on another device that all that was written to it only follows from (the lock of its project, for one); `NULL`: the user of this device wrote to it. `sync_dirty.fell_out INTEGER NOT NULL DEFAULT 0`: of a folder, a note or a meeting, `1` when it is where it is because the folder or the project it was in was deleted, the user having moved it nowhere since. `sync_objects.own TEXT`: what this device read, for itself alone, of an object the others are not to hear of (it always was confidential, or in the trash), as `state`, which says nothing then; `NULL`: nothing. `sync_state.taken_back INTEGER NOT NULL DEFAULT 0`: how far the numbering of this device went when something was last taken out of an object that is still there (a sentence deleted, for one): what it wrote in the online space before says too much. The state of a meeting (`sync_objects.state`) also holds the sentences it exchanged (each number with 8 digits of a SHA-256) and what arrived while it was not finished here; `sync_items` also names the lines of its notepad and its documents. |
| `062_device_sync_asks.sql` | [Summaries asked of a computer](#summaries-asked-of-a-computer) by that sync, both empty lists until one is asked for. `sync_devices.asks TEXT` (JSON): those the device asks for. `sync_devices.answers TEXT` (JSON): what became, on that device, of those the others ask it for. |
| `063_device_sync_level.sql` | The versions of the devices of that sync ([between versions](#between-versions)): `sync_devices.level INTEGER`, the level each says its version has; `NULL`: not said yet. |
| `064_segment_translations.sql` | A meeting's transcript written in another language (#1028, D-026): `segment_translations(segment_id INTEGER NOT NULL REFERENCES segments(id) ON DELETE CASCADE, meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, language TEXT NOT NULL, text TEXT NOT NULL, agent TEXT NOT NULL, created_at TEXT NOT NULL, PRIMARY KEY (segment_id, language))`, its index on `(meeting_id, language)`, its view `live_segment_translations` and the trigger `segment_translations_stale`, which removes a sentence's translations when its `text` changes or when it becomes `private` or `is_echo`, whoever writes `segments`. Never read by search, a prompt, an export on its own, a `.khairan` file or `khairan mcp`, and not synced between devices. Deleted with its sentence, its meeting and by "Delete everything"; hidden while the meeting is in the trash |
| `065_device_sync_folders.sql` | Which computer of that sync keeps a linked folder ([§10](#notes-kept-in-a-folder-of-markdown-files)). `memo_sync_links.kept_since TEXT`: since when this one does, of those that say they do (`NULL`: since `created_at`); `took_from TEXT NOT NULL DEFAULT '[]'` and `apart_from TEXT NOT NULL DEFAULT '[]'` (JSON): the devices the user had it take the folder from, and those that keep the same notes in another folder; `left_to TEXT` (JSON), of a link that is `paused_elsewhere`: the device it was left to and what that one said it keeps there; `copies_there TEXT` (JSON `[{of, at, is}]`), of a folder just taken: the copies of attachments the devices of `took_from` had written there, until the first pass that follows makes them those of this one (`NULL` at any other time). `secret INTEGER NOT NULL DEFAULT 0` of `memo_sync_gone` and of `memo_sync_attachments`: the note was confidential when another device deleted it for good, and nothing of it goes to the trash of the folder. `sync_note_past(memo_id INTEGER PRIMARY KEY REFERENCES memos(id) ON DELETE CASCADE, digests BLOB NOT NULL)`: what each note was here since the user's devices exchange it, the first 8 bytes of the SHA-256 of each title, text and set of tags, the oldest first, 5,000 at most. |
| `066_removed_action_sentences.sql` | Trigger `removed_actions_sentence_ad`: the id of a deleted sentence leaves `removed_actions.segments`, SQLite giving it to the next sentence said, in any meeting |
| `067_meeting_language.sql` | `meetings.language TEXT` (#1444): the language the text of a meeting recorded by a phone is written in, chosen for that meeting (`set_live_language`); `NULL` = its project's, else the settings'. The summary does not follow it, and it stays on this device ([§10](#what-never-leaves)). |
| `068_phone_questions.sql` | Questions the user puts from a phone to the AI of a linked computer ([§10](#questions-asked-of-a-computer)). `requests.asked_of TEXT`: the computer that has the question (`sync_devices.id`), `''` when none has it or once it was told that the question is over, `NULL` for a request of this device's own AI. Partial index `requests_asked(created_at) WHERE asked_of IS NOT NULL` |
| `069_device_ai.sql` | The AIs that read what the user asks of a computer from another device ([§10](#the-ais-of-a-computer)). `sync_devices.ai TEXT` (JSON `{report: [{name?, company?}], question: […]}`): those the computer says it has; `NULL`: a phone, or a computer whose version does not say them |
| `070_meetings_elsewhere.sql` | The meetings a linked computer listens to that the user asked about from their phone ([§10](#what-a-computer-listens-to)): `meetings_elsewhere(uid TEXT PRIMARY KEY, device TEXT NOT NULL, title TEXT NOT NULL, project TEXT, call_app TEXT, started_at TEXT NOT NULL)`: what the group calls the meeting, the computer (`sync_devices.id`), what the group calls its project (`NULL`: it is in none, or in one the other devices were not told of), and when it started by the clock of this device. `requests.asked_about TEXT REFERENCES meetings_elsewhere(uid) ON DELETE CASCADE`: the one a question is about for as long as it is not here, `meeting_id` being `NULL` until then. Partial index `requests_elsewhere(asked_about, created_at) WHERE asked_about IS NOT NULL` |
| `071_action_mentions.sql` | What a project's meeting says of the actions its earlier ones left open (#1664, [§9](#9-inputs)), written by the summary job with the summary, in the same transaction. `action_mentions(id INTEGER PRIMARY KEY, action_id NOT NULL REFERENCES actions(id) ON DELETE CASCADE, meeting_id NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, done INTEGER NOT NULL, dismissed_at TEXT, UNIQUE (action_id, meeting_id))`: `done` 1, the meeting says the action is finished, 0, it speaks of it as not finished yet; `dismissed_at`, when the user left the action open (a summary written again replaces the other rows and leaves this one). `action_mention_segments(mention_id REFERENCES action_mentions ON DELETE CASCADE, segment_id REFERENCES segments ON DELETE CASCADE, PRIMARY KEY (mention_id, segment_id))`: the sentences that say it. View `live_action_mentions`. `actions.kept_at TEXT` and `removed_actions.kept_at TEXT`: when the user last said that the action still stands (`NULL`: never). All of it stays on this computer ([§10](#what-never-leaves)). |

The three tables of `003` and `005`, `meeting_shares` (`017`), `meeting_merges` (`019`), `meeting_audio` (`023`), `extracts` (`024`), `chapters` and `extract_suggestions` (`028`), `meeting_origins` (`031`) are children of `meetings` with `ON DELETE CASCADE` (`extract_segments` of `extracts` and of `segments`, `chapters` of `segments`, `extract_suggestion_segments` of `extract_suggestions` and of `segments`); `action_mentions` (`071`) is a child of `actions` and of `meetings`, and `action_mention_segments` of it and of `segments`, all with `ON DELETE CASCADE`; `project_shares` (`018`) is a child of `projects` with `ON DELETE CASCADE`; so is `meeting_tags` (`029`) of `meetings`, and `memo_tags` (`032`), `memo_links` (`034`) and `memo_bodies` (`035`) of `memos`; `decision_sources` and `action_sources` (`033`) are children of `decisions` or `actions` and of `segments`, with `ON DELETE CASCADE` on both sides; `memos.project_id` is set to `NULL` when its project is deleted, and so are `memo_folders.project_id` (`046`) and `memos.folder_id` when its folder is deleted; `memo_folders` (`046`) is a child of itself (`parent_id`) with `ON DELETE CASCADE`; `memo_sync_links` (`047`) is a child of `projects` and of `memo_folders`, and `memo_sync_files` of `memos` and of `memo_sync_links`, all with `ON DELETE CASCADE`; `memo_sync_gone` (`055`) is a child of `memo_sync_links` too, but not of `memos`: its note is gone. The `sync_*` tables have no foreign key: they keep the names and the stamps of what is gone.

---

## 2. `khairan-audio` sidecar protocol

Transport: the sidecar is started by the core; one JSON line per message on stdout
(sidecar → core) and stdin (core → sidecar), UTF-8, ended by `\n`. The sidecar's logs go to
**stderr** only. The core ignores unknown fields and unknown types (forward compatibility).

The Rust wire types (messages, payloads, codes, bounds) live in `crates/khairan-protocol`, shared by
the core and the Linux and Windows sidecars; round-trip tests in `crates/khairan-audio-common` (the
Rust sidecars' protocol handling) check every command and every message against both sides, and
every line of `fixtures/protocol/commands.jsonl` must parse there. The Swift
sidecar implements the protocol by hand; golden files bind it to the Rust types:
`fixtures/protocol/commands.jsonl` is written from `SidecarCommand`
(`crates/khairan-protocol/tests/wire_fixtures.rs` fails when it is stale) and every line must parse in the Swift sidecar, and `fixtures/protocol/events.jsonl` is what the Swift encoder
writes (checked by `WireFixtureTests.swift`), every line parsed by `SidecarEvent` into the expected
event. A change to a command or a message updates these files, so `swift test` (macOS CI) checks
it. How the core reads the sidecar's lines and log
(limits, what is cleaned): [§9, Sidecar JSON lines](#sidecar-json-lines).

### Sidecar → core

```json
{"type":"ready","version":"0.1.0","asr":"parakeet-tdt-v3"}
{"type":"permissions","microphone":"granted","system_audio":"unknown","accessibility":"denied","calendar":"unknown"}
{"type":"call","active":true,"app":"slack","title":"Huddle dans #equipe-flotte"}
{"type":"teams_call","active":true,"title":"Daily CYGNE"}
{"type":"segment","ts":"2026-11-26T10:41:12+01:00","t0":668.2,"t1":672.9,"channel":"me","text":"Sténo, cherche…","private":false}
{"type":"hotkey","id":"aside","state":"pressed"}
{"type":"aside","on":true,"t":668.2}
{"type":"level","me":-32.5,"them":-24.1}
{"type":"devices","inputs":[{"id":"BuiltInMicrophoneDevice","name":"Micro du MacBook Pro","default":true,"transport":"builtin"}],"outputs":[{"id":"AirPodsUID","name":"AirPods Pro","default":true,"transport":"bluetooth"}]}
{"type":"state","state":"listening"}
{"type":"wake_test","text":"steno cherche quelque chose"}
{"type":"dictation","id":"d-1","state":"recording"}
{"type":"dictation_done","id":"d-1","text":"Relire le devis Hublot demain matin."}
{"type":"inserted","id":"d-3","outcome":"done"}   // answers insert_text; see below
{"type":"diarization","meeting_id":"…","turns":[{"t0":12.0,"t1":18.5,"speaker":"S1"}]}
{"type":"retranscription","meeting_id":"…","items":[{"id":42,"text":"Ce deuxième sujet…"}]}
{"type":"calendar","events":[{"id":"…","title":"Revue Nova","start":"…","end":"…","all_day":false,"location":"Salle Héron","url":"https://visio.exemple.fr/nova","notes":"Ordre du jour…","calendar":"Travail","series":"…","attendees":[{"name":"Inès","email":"ines@exemple.fr","status":"accepted","organizer":false,"me":false}]}]}
{"type":"file_progress","request_id":"import-7f3a","stage":"transcribe","done":301.25,"total":612.5}
{"type":"file_segment","request_id":"import-7f3a","t0":1.25,"t1":4.5,"text":"On commence par le point sur Hublot."}
{"type":"file_done","request_id":"import-7f3a","duration":612.5,"turns":[{"t0":1.0,"t1":4.75,"speaker":"S1"}]}
{"type":"error","code":"no_app_sound","message":"…","recoverable":true}
```

- `diarization.voiceprints` and `file_done.voiceprints`: see [Voiceprints](#voiceprints).
- `calendar`: `location`, `url`, `notes` (the event's description) and `calendar` (the name of
  the calendar it comes from) are optional, `null` when unknown; `attendees` may be empty. Where no
  attendee of an event is `me`, the core marks whoever bears the name given in the settings
  (`profile.name`): the same words in any order, case or accents, or those of their address.
  `series` (optional) is the id of the recurring series an occurrence belongs to, the
  same for all its occurrences (macOS: the event's identifier; Linux and Windows: its `UID`);
  absent for a one-off event, and from older sidecars.
  `sources` (optional, Linux and Windows) says what became of each calendar file and address of this computer:
  `[{"id":"3f2a9c1b7d4e8a60","name":"Travail","state":"ok"}]`, `id` as in [§9](#calendars), `name`
  the calendar's own name (absent until read), `state` `ok | unreadable | unreachable | pending |
  refused`. Never an address nor a path. The core drops an item with another state, an `id` that
  is not 16 hexadecimal digits, and a `name` that holds `://`.
- `state`: `listening | paused | stopped`.
- `permissions`: each value is `granted | denied | unknown`; sent after `ready` and in answer
  to `{"cmd":"permissions"}`.
  `calendar` is the optional calendar access (EventKit on macOS) used by `calendar_events`.
- `t0` / `t1`: seconds since `start` (clock of the capture session, which stops while the computer
  sleeps: only `ts` counts that time).
- `segment.private`: `true` during an aside (only for `channel = "me"`).
- `segment.speaker` (optional, `channel = "them"`, not sent today: speakers are identified at the end of the meeting only): recognized speaker (« S1 »…); the core would store it as « Eux-1 »…
- `call`: a call starts or ends in a watched app (see `watch`). `app` is the app's id
  (`teams`, `slack`, `zoom`…); `title` may be `null` (accessibility denied or title not found).
  One event per app: several calls may be active at the same time.
- `hotkey`: a global shortcut the sidecar watches (see `hotkeys`) went down (`state`
  `"pressed"`) or up (`"released"`). `id` is the shortcut's id (`aside`, `toggle`…). The
  sidecar always sends the pair, `pressed` then `released`, even for a shortcut that is not a
  hold one (its two events go together; the app acts on `pressed`). The watching only observes: it
  never swallows a key (and leaves aside the keys the sidecar types itself for `insert_text`), and it sends nothing but this id, never a key code or typed text; its log
  holds nothing more than `hotkey <id> pressed`.
  The core keeps an event only for an id it sent in the last `hotkeys` command, and turns it into
  the internal `CoreEvent::Hotkey` (never sent to the UI), which the app answers with the same
  action as the global shortcut plugin. When the sidecar sends `ready` again or exits, the core
  emits `released` for any shortcut still held, so that the aside never stays on.
- `aside`: the aside started (`on: true`) or ended (`on: false`) in the running capture, at `t`
  seconds since `start` (same clock as `t0`). Sent when it changes only, and not for an aside still
  on when the capture stops. The core adds its offset and notes it in
  [the recording's journal](#the-recordings-journal). An older core ignores the event; with an older
  sidecar, which sends none, only the private sentences are left out of the kept audio. A sidecar
  restarted during an aside is sent `aside` again after `start`.
- `teams_call`: **former format**, still accepted by the core; same as
  `{"type":"call","app":"teams",…}`.
#### The recording's journal

`journal.jsonl`, in a meeting's audio folder next to its recording: what the sound does not say by
itself. **The computer and the phone app write the same file.** One JSON object a line, each written
as it happens, with a line break before and after it:

```jsonl
{"at":0.0,"opened":"2026-11-26T10:30:00+01:00"}
{"at":668.2,"aside":true}
{"at":676.8,"aside":false}
```

- `at`: seconds of the recording, over the whole meeting (the offset of a resumed or restarted
  capture already added).
- `opened`: a part of the recording starts, at this time of day (RFC 3339).
- `aside`: an aside starts (`true`) or ends (`false`). The writer notes the end **0.6 s later** than
  it happened: sound said just before may still have been on its way.
- A reader passes over a line it cannot read (cut by a crash, where the recording stops too) or
  does not know. An aside with no end lasts until the next `opened`, or to the end of the recording.

- `devices`: available microphones (`inputs`) and outputs (`outputs`). `id` = Core Audio UID
  (stable from one plug-in to the next), `default` = the system's default device,
  `transport` = `builtin | usb | bluetooth | virtual | aggregate | other`. Sent after `ready`,
  on every plug / unplug, and in answer to `{"cmd":"devices"}`.
- `level`: at most 4 times a second, in dBFS; −100 when nothing comes from the channel (no microphone,
  or muted, except during a dictation, whose own level it gives).
- Code `device_missing` (recoverable): the requested microphone is missing; the sidecar uses
  the default microphone and says so in `message`.
- Code `recording_failed` (recoverable): with `start.keep_audio`, the meeting audio is not
  recorded: `me.wav` / `them.wav` cannot be created (or `audio_dir` is missing), or a write fails
  during the meeting (disk full, folder removed, 4 GiB WAV limit, about 37 hours). Sent at most
  once per capture session, as soon as it happens; capture and live transcription go on, and the
  end-of-meeting retranscription and diarization only cover what was written. The core shows a
  notification (« Audio de la réunion non enregistré ») that opens the live screen.
- Code `no_app_sound` (recoverable): at `start`, none of the apps listened to has any sound yet, since the call has not
  begun or takes place in another app. The microphone is captured, and the others are as soon as one of these apps has some.
- Code `output_captured` (recoverable, Windows sidecar): the system does not hand over an app's own
  sound, so all that its output plays is captured instead, other apps and notifications included.
- In both cases nothing failed: the core shows `message` in `LiveState.capture_notice`, until the meeting ends or the sidecar
  does. `no_app_sound` and `tap_failed` say why the others are not heard: each is shown until they are (a sentence, or a
  `level` above −100 after one at −100), or until the sidecar says anything else of their sound (one of these two,
  `output_captured`, `system_audio_denied`). `output_captured` stays beside a later failure.
- A failure of the capture (`tap_failed`, `device_changed`, `recording_failed`…) is shown in `LiveState.last_error`, in its words
  alone (its code goes to the log), until another capture starts: the sidecar then says again what still fails. What is said of the
  microphone, which the user can put right, is shown no longer than it lasts: `device_changed` until the microphone is heard
  again (a `level` above −100 after one at −100), `device_missing` until `devices` lists the chosen one, or
  another one is chosen. The sidecar says `device_missing` once: when a later `device_changed` took its place, it is shown
  again as soon as the default microphone is heard.
- Error codes: `mic_denied`, `system_audio_denied`, `tap_failed`, `no_app_sound`, `output_captured`, `device_changed`, `device_missing`,
  `recording_failed`, `asr_failed`, `asr_skipped`, `model_missing`, `bad_command`, `diarize_failed`, `retranscribe_failed`,
  `wake_test_failed`, `dictate_failed`, and for `transcribe_file` (see Recording import below) `file_unsupported`,
  `file_damaged`, `file_protected`, `file_empty`, `file_no_model`, `file_failed`, `file_cancelled`.
- The `error` event does not say which command it answers: a failed `diarize`, `retranscribe`,
  `wake_test` or dictation carries its own code (`diarize_failed`, `retranscribe_failed`, `wake_test_failed`,
  `dictate_failed`, whatever the cause: audio file or model missing, unsupported language, microphone denied,
  processing error), and `message` gives the cause for the log. The core ends the matching request
  on that code, at once, whatever the message's language. These failures concern that request only:
  whatever `recoverable` says, the core never marks the audio capture as failed for them
  (`khairan doctor`'s "Capture audio" line stays as it was). Sidecars older than these codes sent
  `asr_failed`, `model_missing`, `bad_command`, `mic_denied` or `device_changed` with a French
  message: for one release the core still recognises those by the words « retranscription »,
  « diarisation » and « test » in the message, and only under these codes.
- `model_missing` with `recoverable: true` during capture (Linux and Windows sidecars, right after
  `state: listening`): the live transcription model is not on disk yet and is being downloaded
  (first use, ≈ 490 MB), so no `segment` comes for a few minutes; `message` says so with the size.
  Nothing failed: the core shows `message` in `LiveState.capture_notice`, before what `no_app_sound`
  or `output_captured` say there, sends a notification, and clears it at the next `segment` or at a
  `dictation_done` with words. A download that is cut goes on from where it was; it fails when it does
  not begin, or after 5 minutes without one more byte (a server that knows nothing of parts is given the
  time to send again what had come). A failed download still ends with a
  non-recoverable `model_missing`, shown in `LiveState.last_error` in its place. The same two sidecars send it, with a sentence of its own, when the text of a dictation
  waits for that download outside a capture: the core sends the notification only, and a failed
  download is then a `dictate_failed`. A `stop` during the download drops the sentences of its own
  capture only, which the core then writes from the recording (§1): a dictation and a `transcribe_file`
  go on waiting. The macOS sidecar does not send it during a download, only when it failed.
- `asr_skipped` (recoverable, Linux and Windows sidecars): something said will not be transcribed any
  more, because this computer does not follow or because listening stopped first; the recording still
  holds it. The core shows it as it shows `asr_failed`, unless the live model was missing when this
  capture started: it then says nothing, and writes the text from the recording (§1). `asr_failed`
  tells what is late or was refused by the model.
- The sidecar process ending during a meeting, or a `segment` that cannot be saved: the core sets
  `LiveState.last_error`, sends one notification opening the Live screen, and clears both marks at
  the next sentence saved (or when the meeting ends). It restarts the sidecar and never stops the
  meeting; while the sidecar is down, the menu says the capture is interrupted.

### Core → sidecar

```json
{"cmd":"watch","apps":[{"id":"teams","name":"Microsoft Teams","bundles":["com.microsoft.teams2","com.microsoft.teams"]},{"id":"slack","name":"Slack","bundles":["com.tinyspeck.slackmacgap"]}]}
{"cmd":"hotkeys","keys":[{"id":"aside","keys":"Alt+Alt","hold":true}]}
{"cmd":"start","vocabulary":["Sténo","Atlas"],"silence_ms":1000,"keep_audio":false,"audio_dir":"/…/Caches/Khairan/<meeting_id>","apps":["slack"],"input_device":null}
{"cmd":"start",…,"apps":[],"room":true}   // in person: microphone only, no tap and no echo cancellation
{"cmd":"start",…,"language":"en"}          // spoken language hint for live transcription (see below)
{"cmd":"set_input","device":"BuiltInMicrophoneDevice"}
{"cmd":"devices"}
{"cmd":"play","sound":"detect","device":null}
{"cmd":"stop"}
{"cmd":"aside","on":true}
{"cmd":"pause"}             // capture paused: silence on both channels (`state: paused`)
{"cmd":"resume"}            // resumed (`state: listening`)
{"cmd":"mute","on":true}     // microphone muted in Sténo: silence instead of the microphone
{"cmd":"wake_test","seconds":8,"language":"fr"}
{"cmd":"dictate_start","id":"d-1","language":"fr","vocabulary":["Hublot"]}
{"cmd":"dictate_stop","id":"d-1"}
{"cmd":"dictate_cancel","id":"d-1"}
{"cmd":"dictate_start","id":"d-3","language":"fr","vocabulary":[],"insert":true}   // « Dicter ici »
{"cmd":"insert_text","id":"d-3","text":"Relire le devis Hublot demain matin.","mode":"type"}   // or "paste"
{"cmd":"diarize","meeting_id":"…","audio_dir":"/…/Caches/Khairan/<meeting_id>"}
{"cmd":"diarize","meeting_id":"…","audio_dir":"…","file":"me.wav"}   // in person: the microphone (default: them.wav)
{"cmd":"retranscribe","meeting_id":"…","audio_dir":"…","language":"fr","vocabulary":["Atlas"],
 "items":[{"id":42,"file":"them.wav","t0":12.0,"t1":18.5}]}
{"cmd":"transcribe_file","request_id":"import-7f3a","file":"/…/atelier nova.m4a","audio_dir":"/…/Caches/Khairan/import-7f3a",
 "language":"fr","vocabulary":["Hublot"],"diarize":true}
{"cmd":"transcribe_file","request_id":"import-5d90","file":"/…/Caches/Khairan/<meeting_id>/them.wav","audio_dir":"/…/Caches/Khairan/import-5d90",
 "language":"fr","vocabulary":[],"diarize":false,"live":true}           // a meeting that has ended, with the live model
{"cmd":"diarize","meeting_id":"…","audio_dir":"…","voiceprints":true}   // also a voiceprint per speaker
{"cmd":"cancel_file","request_id":"import-7f3a"}
{"cmd":"calendar_events","from":"2026-11-27T08:00:00+01:00","to":"2026-12-04T08:00:00+01:00"}   // "calendar" permission (optional)
{"cmd":"permissions"}
{"cmd":"request_permission","kind":"microphone"}   // or "system_audio", "accessibility", "calendar"
{"cmd":"shutdown"}
```

- `watch`: list of the video-call apps to watch (id, name, bundle prefixes; a process whose
  bundle **starts with** a prefix belongs to the app, helper processes included). Sent by the
  core right after `ready`, then on every settings change. Before the first `watch`, the
  sidecar watches Teams only.
- `hotkeys`: the global shortcuts the sidecar watches, as a list of `{id, keys, hold}`; each
  command replaces the previous list (a hold shortcut still held is released first), and an
  empty list means none. Sent by the core when the sidecar starts and when it is ready, then on a
  settings change that changes the list. Only double presses are sent: `keys` is the
  same modifier twice (`"Alt+Alt"`; modifier names `Ctrl`, `Alt`, `Shift`, `Cmd`, `Fn`, case
  ignored, with the usual aliases such as `Option`, `Command`, `Super`). A binding of any other
  form is skipped (the app keeps it), the others are kept, and an empty `id` is skipped. A
  missing `keys` array is a `bad_command`. `hold` keeps the shortcut active while the second
  press is held. The Linux and Windows sidecars skip an `Fn` binding (`Fn` exists on the Mac
  keyboard only) and log `hotkey <id> skipped: Fn`. The sidecar answers with `hotkey` events. It
  watches the keyboard only while the list holds a binding it can watch.
- `start.silence_ms`: silence, in milliseconds, that ends an utterance. Both sidecars clamp it
  to 300–3000 (`SILENCE_RANGE` in `khairan-protocol`); the core sends `audio.silence_ms`, itself
  kept within 500–3000.
- `start.apps`: ids of the apps whose sound is captured (`them` channel) — the app of the
  current call if the core knows one, otherwise every watched app. Absent or empty = every
  watched app.
- `start.input_device` / `set_input.device`: UID of the microphone to use (`null` = the
  system's default microphone, following its changes; on Windows, the microphone of the call when it
  is another one, see the Windows sidecar below). `set_input` changes the microphone
  during capture without interrupting it (at most a short gap, `t0/t1` clock kept).
- `start.language`: ISO code of the spoken language, hinted to the live recognizer. The core
  sends the language of the meeting's project when it sets one, else the end-of-meeting
  retranscription language (`audio.final_transcription`) when one is set (`auto`, the
  default, is the interface language), otherwise (`off`) the interface language. The macOS sidecar passes it to Parakeet (FluidAudio
  script filter; `fr` also blocks English function words, so an English meeting must not get
  it); absent = `fr`, as before. The Linux sidecar's Parakeet takes no hint. Both sidecars
  also give it, like `retranscribe.language`, to the spelled-letters rule, so that one-letter
  words of the language stay words (Portuguese « o projeto e o prazo » is not turned into
  « EO »): `a` and `y` in every language (and when absent), plus `e o u` in `es`, `e i o` in
  `it`, `e o` in `pt` and `u` in `nl`.
- `start` (macOS): when the user has not answered the microphone prompt yet, the sidecar does
  not wait for the answer: it sends `state: listening`, captures everything but the microphone,
  keeps handling every command (`stop`, `pause`, `aside`, `shutdown`…), and starts the microphone
  when the answer comes (`mic_denied` if refused), unless the capture has stopped meanwhile. The
  Linux sidecar has no prompt and starts the microphone at once.
- `play`: plays the discreet command-detected (`sound`: `detect`) or dictation-start (`sound`: `dictate`) cue on the output `device`
  (`null` = default output). Never injected into the call app's sound.
- `dictate_start` / `dictate_stop` / `dictate_cancel` (#1083): records the user's microphone in
  memory only (never written to disk, hard-capped at 10 minutes / 600 s), one dictation at a time.
  During a meeting capture, dictation uses its own flag (never modifying `mute`), measures the raw
  `me` level for the VU meter, feeds pure silence into `me` (`me.wav` and live `me` ASR never hear
  the dictated note), and leaves `them` untouched; stopping the meeting (`stop`) finishes any active
  dictation first so its text is delivered. Outside a capture, the sidecar opens the microphone
  directly, emits `level { me, them: -100 }` every 250 ms while recording, and keeps the live
  recognizer warm for 5 minutes (300 s) after the dictation ends before unloading it. On
  `dictate_stop`, the sidecar emits `dictation { id, state: "transcribing" }`, segments the audio
  into <= 25 s utterances, transcribes them with the live recognizer + `language` hint +
  `vocabulary` correction, and emits `dictation_done { id, text }`. `dictate_cancel` aborts
  silently without emitting `dictation_done`. Failures emit `error` with `code: "dictate_failed"`.
- `dictate_start.insert` / `insert_text` / `inserted` (#1085, D-037): « Dicter ici ». `insert`
  (absent = `false`) says that the text will be put where the cursor is: at the `dictate_stop` of
  that dictation the sidecar remembers the app in front (on Windows, the window), and whether a protected
  field has the keyboard. `insert_text { id, text, mode }` then puts `text` there, by typing it (`mode: "type"`)
  or through the clipboard (`"paste"`); the core never asks for `paste` while the meeting is
  confidential. The sidecar **answers every `insert_text` with one `inserted { id, outcome }`**:
  `done`; `protected` (a password field or secure keyboard entry: nothing typed); `moved` (another
  app, on Windows another window, is in front: nothing typed); `denied` (macOS: no Accessibility permission; Windows: the
  window in front was opened as an administrator, and Windows drops what an ordinary program types there); `partial` (stopped after
  a part was typed); `failed` (no release remembered for this `id`, a text with a control character
  or a line separator, or over 65,536 bytes, an unknown `mode`, modifiers still held after 2 s, a
  paste no app read, on Windows a field that nothing is known of after 2 s); `unsupported` (this sidecar cannot). `dictate_cancel` of that `id` also stops
  an insertion in progress. The text never goes to a log; the sidecar's log holds the outcome and a
  count. The Linux sidecar and the replay answer `unsupported`.
  The core turns line breaks and tabs into spaces before asking. A dictation for the cursor writes
  nothing to the database unless `audio.dictation_keep_copy`; after `moved`, `denied`, `partial`,
  `failed`, `unsupported` or no answer (15 s plus 1 ms per character) its text becomes a dictated
  note, and after `protected` it is not kept.
  On macOS the keys are posted to the process of the release (`CGEventPostToPid`), in pieces of
  at most 20 UTF-16 units that never cut a character, with no modifier; the front app and secure
  input are read again before each piece. A paste keeps the clipboard (every item and type, up to
  64 MB; above, unreadable or refused by macOS, the text is typed), writes the text for this Mac only with the
  `org.nspasteboard.TransientType` and `ConcealedType` markers, presses ⌘ and the key that gives
  « v » in the user's layout, and puts the clipboard back once the text was read, unless something
  else was copied meanwhile.
  On Windows the text is typed whatever the `mode`: its clipboard keeps a history and may go to the user's other
  computers. The keys are characters (`SendInput`, `KEYEVENTF_UNICODE`), in the same pieces, 8 ms apart; the window in front, its
  field and the modifiers are read again before each piece. A field is told by UI Automation, asked from the start of the
  recording until it answers, 5 s at most (a browser needs some time to tell what its page holds), and by the style of the old edit
  controls.
  Nothing is typed as long as Windows does not say that the field with the keyboard is no password's, nor when a menu, a button or a tab has
  it. Firefox may name its page in place of the field: the text is then typed only if the page has no password field.
- `wake_test.seconds`: recording length, clamped to 1–30 s by both sidecars (default 8); the
  core never asks for more. Before the first use, the Linux and Windows sidecars start the download
  of the live model with the test and, if it still goes on once the recording is over, answer a
  `wake_test_failed` that says so: the core does not wait for minutes.
- `wake_test.language`: ISO code hinted to the recognizer for the test, so that it transcribes
  as live transcription would: the core sends the language a meeting without a project language
  gets (`audio.final_transcription` when set, otherwise the interface language); left out when
  empty. During a capture, the macOS sidecar uses `start.language` instead (absent from both =
  `fr`, as for `start`). The Linux sidecar ignores it (its Parakeet takes no hint).
- `calendar_events`: `from` and `to` are optional ISO 8601 instants; without `from` a sidecar
  starts now, without `to` it stops 7 days after the start. A sidecar answers each one with exactly one `calendar` event (an empty
  list when there is no calendar source). The answer carries no request id and may come from
  another thread, so the core sends the next `calendar_events` only once the previous one is
  answered, or after 10 s without an answer.
- `start.keep_audio`: if `true` (diarization or retention > 0), the sidecar writes
  `them.wav` (and `me.wav`) into `audio_dir`; otherwise no audio file is written.
  The core always sends `true`. The recordings are temporary: once the meeting is processed
  they are deleted (`privacy.audio_retention_days`). When the user keeps the meeting's audio
  (D-004), the core mixes them into one track first (§5, "Kept meeting audio").
- `diarize`: the sidecar reads `them.wav` and answers with `diarization` (or `error`).
  The core then gives `Eux-1`, `Eux-2`… to the `them` segments by overlap (in person, to those of
  `me`, read from `me.wav`), by "Speaker labels of the diarization" below. It writes nothing when
  the meeting holds fewer than two voices.
- **Speaker labels of the diarization**: each voice takes the `Eux-N` its sentences already have
  most often, so a name stays with its voice; a voice tied to none is numbered after the highest
  `Eux-N` of the meeting and has no name. Sentences from before `recorded-from` have no sound: they
  keep their label, and count among the meeting's voices. After a resume, where one voice may have a
  label in each part, a label the user named comes first, then the one of the earlier part (up to
  the number in `speakers-before-resume`, in the meeting's audio folder, written at the first
  resume), then the number of sentences; two labels that both have a name are never merged.
- `retranscribe` (end of meeting, before diarization, if `audio.final_transcription` ≠ `off`):
  each sentence is transcribed again from `me.wav` / `them.wav`, in a set language. The model is
  Canary 1B v2 on macOS and Canary 180M Flash (`fr`, `en`, `es`, `de`) on Linux.
  The language is the project's when it sets one, else `audio.final_transcription`, where
  `auto` means the interface language.
  `retranscription` only lists the sentences whose new text is usable (not empty, no
  repetition loop); the others keep the live text. The core replaces the text
  (`segments.text`, full-text index included) and sends `steno://segment` for each. A sentence
  corrected by hand (`edit_segment`) is not sent for retranscription, and one corrected while the
  retranscription runs keeps the user's text.
- Without `start`, the sidecar captures nothing but keeps watching the apps and sends `call`.
  The core **never** infers a start from it: it updates `LiveState.call` and, if
  `audio.auto_detect_calls`, sends a notification (« Appel Slack détecté… », "Slack call
  detected…").
- The end of the call (`call` with `active: false`) does not stop listening. When the meeting
  was started from that call (`Meeting.call_app`, not in person), `audio.call_end_notice` is on
  and listening is not paused, the core gives **one** notice per call, once the call has stayed
  over for 30 s (a dropped connection or a change of room that comes back within it cancels it):
  a notification « L’appel est terminé. Khairan écoute toujours. » (title; the meeting's title as
  body) with a « Arrêter l’écoute » button on macOS and Windows, and `LiveState.call_ended` until
  the user stops listening, closes the message (`dismiss_call_end_notice`), the call comes back or
  the meeting ends. While listening is paused the message is hidden (`call_ended` false) and is shown
  again on resume if the user did not close it, with no second notice. Turning the setting off
  removes the message; turned on again for the same call, it gives no new notice. The
  notification's button stops listening only while its notice is the current one
  (`CoreEvent::CallEndNotify` carries its number): when it does not stop (a late click, or a
  failure), Khairan opens on the Live screen instead. A click on the body opens the Live screen;
  a click on the button of an ordinary notification opens its route. The decision is pure
  (`live/call_end.rs`), tested on a controlled clock. #1291.

#### Voiceprints

A voiceprint is a list of numbers that tells one voice from others (#1029). `diarize` and
`transcribe_file` take an optional `"voiceprints": true` (left out when false; for
`transcribe_file` it only counts with `diarize`), and `diarization` and `file_done` then carry one
per speaker. The core asks for them only for [remembered voices](#remembered-voices): the switch is
on, the meeting is not confidential and, held in the room, has no aside.

```json
{"type":"diarization","meeting_id":"…","turns":[{"t0":0.0,"t1":41.25,"speaker":"S1"}],
 "voiceprints":[{"speaker":"S1","model":"wespeaker-resnet34-community-1","seconds":41.2,"vector":[0.0132,-0.0871]}]}
```

- `speaker`: the label of the turns of the same message. `model`: the model that made the vector;
  only vectors of the same model can be compared. `seconds`: the speech the vector comes from.
  `vector`: unit length, so that two voiceprints are compared with a plain product.
- `voiceprints` is left out when it was not asked for, or when it is empty. A speaker without a
  usable vector (zero, not finite, no speech of their own) has none; at most 100 speakers.
- An addition: an older sidecar ignores the option and sends none, an older core ignores the field.
- macOS: `model` is `wespeaker-resnet34-community-1`, the vectors the diarization computes anyway
  (`speakerDatabase`), no extra pass. Linux and Windows: `3dspeaker-eres2net-base-sv-zh-cn-16k`,
  the embedding model run once per speaker after the diarizer is freed, on that speaker's own speech
  (where no other turn overlaps), their longest stretches first, 60 s at most. There, the same
  vectors first join the voices that are one person, asked for or not: `turns` already counts them
  as one speaker.
- A voiceprint is personal data: a sidecar never logs it, not even in part or in an error (the log
  says how many there are), and never writes it to disk.

#### Recording import (`transcribe_file`)

An existing audio or video file becomes sentences and speaker turns, for `import_recording` (§5)
and `khairan import <recording>`. The core starts a sidecar process for each import, never the live
session's, sends it `transcribe_file`, and stops it once the answer has come. An import and a
meeting being listened to never run together (a second sidecar would load the speech models again
and compete with live transcription, which cannot be redone): `import_recording` is refused while
listening, and starting to listen — whatever started it: window, menu bar, shortcut, voice, planned
meeting, resume, CLI — cancels the import running, as `cancel_recording_import` does, without
delaying the capture (§5).

The same command writes the text of a meeting that has ended (§1, "Text written from the
recording"). It then goes to the live session's sidecar, which has the model already or is
downloading it: never during a meeting, and `cancel_file` as soon as one starts.

- `file` (absolute path, as the system writes it: `/…`, `C:\…`, `\\server\…`) is only read, never
  copied or changed. `audio_dir` (absolute path) is a private folder the core creates in its cache
  and removes when the import ends, whatever the outcome; the sidecar writes the decoded audio
  there, as a 16 kHz mono WAV named `decoded.wav` (`DECODED_FILE` in `khairan-protocol`), and deletes
  it when the request ends.
- `language` (ISO code, required): the language of the recording, fixed. The core sends the
  project's language when it sets one, else `audio.final_transcription` (`auto` = the interface
  language), else the interface language. `vocabulary`: words to correct towards, as in `start`.
  `diarize`: tell the speakers apart (default `false`). `live`: with the live transcription model
  instead of the end-of-meeting one (default `false`, left out then). What that model writes on noise
  is then left out, as while listening.
- The file is read once the capture that may still write it has stopped. The live model, when it is not
  there, is downloaded first, for as long as it takes. `cancel_file` waits for neither.
- Processing: the file's first audio track is decoded into `decoded.wav` (stage `decode`), then
  read 30 s at a time through voice detection and the segmenter, as live audio is, and each
  sentence is transcribed (stage `transcribe`): memory holds one excerpt and one sentence whatever
  the length of the file. Then, with `diarize`, the speakers are told apart on the whole decoded
  audio (stage `diarize`, the same diarization as after a meeting, which loads that audio).
- `file_progress`: `stage` is `decode`, `transcribe` or `diarize` (`FILE_STAGES`); `done` and
  `total` are seconds of the file (`total` is 0 while the length is unknown). At most about one per
  second and stage; each stage starts with `done: 0` and ends with `done: total`.
- `file_segment`: one sentence, `t0` / `t1` in seconds from the start of the file, `text` cleaned
  as a retranscription is (doubtful text dropped, vocabulary and spelled letters applied).
- `file_done`: the end, with `duration` (seconds of decoded audio) and the diarization `turns`
  (empty without `diarize`, when nobody spoke, or when diarization failed: the sentences are kept),
  and their [voiceprints](#voiceprints) when asked.
  A recording without speech ends with `file_done` and no `file_segment`.
- Errors (recoverable, then nothing more for that request): `file_unsupported` (format or codec
  the sidecar cannot decode), `file_damaged` (unreadable, cut or corrupt), `file_protected` (DRM),
  `file_empty` (no audio track, or less than half a second of sound), `file_no_model` (the
  transcription model is not there and could not be downloaded: the same file may be asked for
  later), `file_failed` (anything else: file missing, disk full, a model that failed on every
  sentence; also a `transcribe_file` while another one runs: one at a time, and the next one may come
  as soon as this one is answered), `file_cancelled` (after
  `cancel_file`, and as the answer to a `cancel_file` whose request is not running). One sentence that
  the model fails on is only left out. A request refused as a whole (`bad_command`) ends the import too.
- `cancel_file`: stops the request at the next sentence or decoding block; the sidecar removes
  `decoded.wav` and answers `file_cancelled`. The core waits 10 s at most for it, then stops the
  process.
- macOS: AVFoundation decodes the file (WAV, AIFF, CAF, MP3, AAC/ALAC in M4A, MP4, MOV, FLAC,
  Ogg Opus or Vorbis; FLAC in Ogg and WebM/Matroska are `file_unsupported`); the sentences are
  transcribed by Canary 1B v2 at `language`, else by Parakeet with the language hint. Linux and
  Windows: Symphonia decodes WAV, AIFF, CAF, MP3, AAC and ALAC in MP4/M4A/MOV, FLAC, and Vorbis in Ogg or
  Matroska/WebM; anything else (Opus above all, other video codecs' audio) is handed to `ffmpeg`
  when the core found one, and is `file_unsupported` otherwise. The sidecar never looks `ffmpeg`
  up: the core resolves it (`paths::resolve_program`) and passes its absolute path in the
  environment variable `KHAIRAN_FFMPEG` (`FFMPEG_ENV`) of the import's sidecar. Canary 180M Flash
  transcribes `fr`, `en`, `es` and `de`; other languages use Parakeet.
- The core removes `audio_dir` when the import ends, and writes its pid in an `owner` file there:
  at the next start, before each import and at each maintenance pass (§1), the folders of imports
  whose process is gone (the app or the CLI was killed), and any more than a day old, are removed.

#### Linux sidecar (`crates/khairan-audio-linux`)

Same protocol; what differs:

- **`watch`**: each entry of `bundles` is a prefix (case-insensitive) compared with the name of
  the audio process's executable (`application.process.binary`, `/proc/<pid>/comm`, `exe`),
  with its Flatpak (`.flatpak-info`) or Snap (cgroup) id, then with the process's ancestors;
  as a last resort with the application name announced to the sound server (never for a
  browser).
- **Call**: an app is in a call when one of its processes records a real microphone (a stream
  that records an output's monitor does not count).
- **`them` capture**: monitor of each of the app's playback streams (sink inputs), mixed;
  streams that appear during capture are added at once.
- **Device ids**: PulseAudio node names (`alsa_input.usb-…`). `transport` from `device.bus` /
  `device.api` (`usb`, `bluetooth`), `builtin` for internal cards, `virtual` for null outputs,
  filters and echo cancellers, `aggregate` for a combined output, `other` (HDMI…).
- **`permissions`**: no system authorization. `microphone` and `system_audio` are `granted` as
  soon as the sound server answers (`unknown` otherwise); `accessibility` is `granted` if X11
  can be reached (window titles), `unknown` otherwise; `calendar` is `granted` if a calendar
  source exists (Evolution Data Server, `calendars.txt` or `calendars-added.txt`), `unknown` otherwise (`upcoming` then says `none`).
  `request_permission` simply sends `permissions` again. `mic_denied` and
  `system_audio_denied` are never sent.
- **`calendar_events`**: Evolution Data Server's local cache
  (`~/.cache/evolution/calendar/*/cache.db`, `~/.local/share/evolution/calendar/*/calendar.ics`)
  and the `.ics` files or addresses listed in `<data folder>/calendars.txt` and `calendars-added.txt` ([§9](#calendars)), each
  with its state in `sources`; recurrences,
  exceptions and cancellations expanded; `me` from GNOME's online accounts and `KHAIRAN_EMAIL`. When
  neither gives an address, from the secret address of a Google calendar, which holds its owner's
  (`calendar_list::owner`), if the list has those of one person only.
  Recurrence rules read `FREQ` (daily to yearly), `INTERVAL`, `COUNT`, `UNTIL`,
  `BYDAY`, `BYMONTHDAY`, `BYMONTH`, `BYSETPOS` and `WKST`; a rule with any other part
  (`BYWEEKNO`, `BYYEARDAY`, `BYHOUR`…) or a malformed value lists only its first occurrence (with
  a warning in the log for an unsupported part), never extra ones. Addresses are only fetched over
  HTTPS (`webcal://` is read as `https://`), redirects included (one to `http://` is refused
  before anything is sent, with a warning in the log); a plain `http://` entry is ignored, with a warning in
  the log that names only its host (`refused` in `sources`), and does not count as a calendar source for `permissions`.
- **`retranscribe`**: Canary 180M Flash, languages `fr`, `en`, `es`, `de`; another language →
  recoverable `retranscribe_failed` (the live text is kept).
- WebRTC echo cancellation on the microphone (except `room`), reference = the app's captured
  sound; active only when the default output is not a headset (`KHAIRAN_AEC=0|1` to force it).
- Transcription that falls behind the meeting (slow or busy CPU): above 30 s between the end of an
  utterance and its transcription, a recoverable `asr_failed` says so; at most 120 s of speech
  waits per channel, beyond which the oldest utterances are dropped and a recoverable `asr_skipped`
  gives the seconds skipped (at most one of these two reports every 5 minutes per channel). After
  `stop`, transcription goes on for at most 4 s, then the speech still waiting is reported with
  `asr_skipped` too, before `stopped`.
- `stopped` is sent at most 4.5 s after `stop` (the core waits 5 s). A session still draining then
  sends a recoverable `asr_skipped` saying its last sentences may be missing, no `segment` after
  `stopped`, and goes on writing its audio; `diarize`, `retranscribe`, `transcribe_file` and `shutdown`
  wait for it.
- A missing voice detection model (Silero) never delays recording: an energy-based detection is
  used until it is downloaded, with the transcription model.

#### Windows sidecar (`crates/khairan-audio-windows`)

Same protocol and same shared code as the Linux sidecar (`khairan-audio-common`: pipelines,
models, `retranscribe`, `diarize`, `transcribe_file`, the draining rules above); what differs:

- **`watch`**: each entry of `bundles` is a prefix (case-insensitive) compared with the
  executable name of the running processes (`ms-teams.exe`, `chrome.exe`). A process whose
  parent belongs to the same app is not a root: each app's root processes are captured with
  their whole process tree, so helpers (`ms-teams_modulehost.exe`, renderers) are included.
- **`call`**: every 2 s, the active audio sessions of every microphone (`IAudioSessionManager2`)
  give the processes recording one; each belongs to the watched app its executable name matches,
  or that of its first matching ancestor (Toolhelp parent chain, 16 levels). Sténo's own process
  is never an app's. Same rules as Linux: `active: true` as soon as an app records, `false` after
  two scans in a row without it, one state per app, a call in an app removed by `watch` ends at
  once. WebView2 processes (`msedgewebview2.exe`) never match a prefix by name: they belong to the
  app that started them only.
- **`call.title`**: the visible top-level windows (`EnumWindows`, `GetWindowTextW`) of the app's
  processes and their descendants, read at the start and until a title is found (then
  `call` is sent again with it, and the title is kept for the whole call), picked with the same
  heuristics as Linux (Teams' meeting window, Slack's huddle, Zoom's meeting window, the browser's
  active tab for Google Meet, else the foreground window). The app's main window is its back-most
  window without an owner. Zero-width characters and Edge's "and N more pages" are removed
  first. No permission needed; `null` when no window gives one.
- **`them` capture**: WASAPI process loopback of each root process of the apps of `start.apps`
  (all watched apps when empty), mixed; the processes are looked at every second, so an app
  started or restarted during the capture is added, and a capture that ends is opened again
  after 5 s. No app running at `start`: recoverable `no_app_sound` (same message as on macOS),
  and the capture starts as soon as one appears. A capture that Windows refuses to open is
  `tap_failed`, tried again every 5 s; after two failures in a row, once the app is heard, the
  sidecar captures the whole output as below. When an app's capture stays silent while
  Windows' own meters show the app playing (its audio session heard for 5 s, 2 s once it has been
  quiet for 10 s, or only its output device for 20 s when no session can be tied to it and no other
  program is heard there), the sidecar captures everything
  that output plays instead, for the rest of the session, and says so with `output_captured`
  (other apps and notifications are then captured too). A sound that the capture does deliver (a
  chime) takes back only as many seconds as it lasts, and none when the output played more meanwhile
  (a voice under it) with no other program heard there; when the app was heard without it just before, it
  waits for the decision, so that what was said around it keeps its place. So it goes for the voice of
  a call in the Teams app: Windows files it under « Communications » and hands that to no process
  loopback. Nothing is lost meanwhile: until an app's capture has delivered a minute of sound and misses
  nothing, the last minute of the output it plays on is kept in memory (never on the disk, forgotten
  when it is no longer needed), and what the capture missed is transcribed at the switch, or when the
  listening ends before it, after 2 s of the app heard. These `segment` lines come up to a minute late, with the
  `t0` and `t1` of when they were said. The capture then follows the app to another output (a
  headset plugged in during the call); when its output goes away (the headset is unplugged), the default one
  is captured within a second (tries are 5 s apart at least, for an output that ends as soon as it opens).
  `KHAIRAN_TAP_MODE=global` captures the default output from the start.
- **Microphone**: shared-mode WASAPI on the chosen endpoint, or the default one (followed when
  it changes). A missing chosen microphone: `device_missing`, with its name, and the default one, back to the
  chosen one when it is plugged in again; a failure: recoverable `device_changed`, retried
  every 5 s, which says so when no microphone is plugged in.
  Without a choice (`null`), the user is heard where the others hear them: when the apps of `start.apps` record
  microphones (the scan of `call`) and the one listened to is not among them, the capture goes to theirs, at `start` or
  within 2 s. It stays there when the call ends or closes its microphone, and takes the default one when it is
  unplugged or cannot be opened. Never in an in-person meeting (`start.room`).
- **Device ids**: Windows endpoint ids (`{0.0.1.00000000}.{…}`). `transport` from the endpoint's
  bus (`BTH…` → `bluetooth`, `USB`, software and remote endpoints → `virtual`, HDMI and S/PDIF
  → `other`, the rest `builtin`). `devices` is sent again when a device is added, removed,
  enabled or becomes the default (notifications, 300 ms debounce).
- **`permissions`**: `microphone` from the privacy settings (`CapabilityAccessManager`
  consent store, machine, user and desktop apps): `denied` when any of them is off, `granted`
  when they can be read, `unknown` otherwise. `system_audio` and `accessibility` are `granted`
  (nothing to grant); `calendar` is `granted` once `calendars.txt` holds an entry that is accepted,
  `unknown` otherwise (the core then shows the calendar as unavailable).
  `request_permission` with `microphone` opens Settings › Privacy & security › Microphone
  (`ms-settings:privacy-microphone`), then sends `permissions` again. `mic_denied` and
  `system_audio_denied` are never sent.
- **`calendar_events`**: the `.ics` files and `https://` addresses of `<data folder>/calendars.txt`
  ([§9](#calendars)), read and expanded as on Linux (`khairan-audio-common`), with the same bounds,
  cache, waits and retries; no system calendar is read. Addresses go through the proxy of the
  environment, else the one Windows is set to use, and the certificate is checked against
  Windows' authorities and Mozilla's list. A file is opened only when it is on a drive of this
  computer, its links and junctions followed without leaving it. `me` comes from `KHAIRAN_EMAIL`
  or a Google secret address, as on Linux. Each answer also gives `sources`. The requests are answered by one thread, apart from the
  listening.
- **Echo cancellation**: WebRTC AEC3 on the microphone, through `sonora` (a pure Rust port of
  WebRTC's audio processing; `webrtc-audio-processing`'s C++ build does not build with MSVC).
  Same rule as Linux: on with loudspeakers, off with a headset, `KHAIRAN_AEC=0|1` forces it. While it is on, the
  sidecar hears all that the output of the call plays, and only the canceller takes it: until the switch above, the app's
  own capture lacks the voice of a call in Teams, and so did the canceller. When that output cannot be opened, it takes the
  apps' own captures. The microphone waits 60 ms before it: Windows may hand over what an output plays after the
  microphone has heard it, and the echo then stayed whole. The `me` channel is 60 ms late for it, in the segments and in
  `me.wav`. When what is played comes late (a busy computer), the microphone waits for it, 250 ms at most: past that, nothing
  is played, and the canceller is told of silence, since an output that plays nothing hands nothing over.
- **`play`**: the cue on the given output (`device` id, or the default one).
- No signal handling: the core stops the sidecar with `shutdown` or by closing stdin.

#### Recorder inside the phone app (`crates/khairan-audio-phone`)

A phone lets an app start no program: the app hands the core a recorder (`CoreOptions.recorder`) that speaks the
same lines through two channels (`InAppRecorder`). Only in-person meetings (`room: true`); no call, no other
sound, no title of a window.

- **The sound first.** The system's own code (Swift, Kotlin) adds what the microphone gives at the end of
  `<audio_dir>/me.wav` (16 kHz, mono, 16 bits) and syncs it every second. It does nothing else. The
  length in the header is completed at the end and never needed: a file cut anywhere is still read. Everything else reads that file: the time, the
  level, the text, the speakers. `journal.jsonl` next to it says when each stretch started and which are an aside;
  `voices.jsonl` holds the voice of each sentence, so that nothing is computed twice.
- **Times** are seconds of the recording, pauses left out. `start.text_from`: the second its text stands at, for a
  meeting taken up again.
- `{"type":"recorded","t":12.5}`: seconds of sound the recording holds.
- `{"type":"interrupted","reason":"call"}` (`call`, `app`, `microphone`): something else took the microphone, or it stopped by
  itself. What was recorded is kept, the capture is paused, and only `resume` opens it again.
  - Android gives zeros to an app it keeps the microphone from: that is `call`, `app` when another app hears, or `microphone`
    when the user blocked it for the whole phone. Nothing is said of it in the first five seconds of a stretch, while Android may
    be asking the user to unblock it.
  - A microphone that gives nothing for ten seconds is opened again; one that stops again before a minute of sound is
    `microphone`.
- `{"type":"space","left":840}`: seconds of sound there is room for, 150 MB being left to the phone. Said under half an
  hour, and when there is enough again. At 0 the microphone is closed and the meeting ends.
- `{"cmd":"transcribe_rest","meeting_id":"…","audio_dir":"…","from":0.0,"silence_ms":800,"language":"fr","vocabulary":[]}`:
  writes the text a stopped meeting still lacks. Answers `rest_segment` (as `segment`, in seconds of the recording),
  `rest_progress` (`done`, `total`), then `rest_done`, or the error `rest_failed`, whose message the user reads. A `start` ends it,
  as it ends a `diarize`, without a word: the core asks again once that meeting is over.
- `{"cmd":"drop_rest","meeting_id":"…"}`: this meeting was deleted; its `transcribe_rest`, or its `diarize`, stops there.
  Nothing answers.
- **After « Arrêter »** the core queues a `diarize` job, the only kind a phone runs: the rest of the text, then who speaks,
  then the meeting is `done` and goes to the user's other devices. Begun or not, it waits for
  the end of a meeting being recorded, which is no failure: no attempt is counted. Cut by the system, it starts again
  from the last sentence written. The sound is then removed, unless the meeting keeps its audio ([§5](#kept-meeting-audio)); it stays while
  the meeting may be taken up again. An app that was stopped in the middle of a recording ends the meeting at its
  next start, at the last second kept, and writes its text.
- **A sentence the database refuses** (no room left, for one) waits with those that follow it, and is saved again a second
  later, then at longer intervals, up to a minute: one saved before it would hide it for ever, since the rest of the text is
  written from the last sentence saved. What is still refused at the end is written from the sound.
- **Who writes the text**: Apple's `SpeechAnalyzer` on an iPhone, Parakeet v3 (sherpa-onnx, the file and the sum of the
  computers) on Android. **Who speaks**: the voice of each sentence (3D-Speaker), gathered at the end. An iPhone that lacks the
  language of a meeting has iOS fetch it first, and gives it up (`rest_failed`) once nothing more of it has come for three
  minutes: the texts of the other meetings wait behind.
- **Quiet voices** (Android): phones are asked for a quiet sound, about -52 dBFS for someone who speaks a metre away. The
  voice detection hears it up to 20 dB louder (what is written comes from the sound as it is), and a sentence is never
  left out for being quiet when the model is sure of it (0.8). The rest of the false-sentence filter is the one of the
  computers. `khairan.log` counts, for each writing, the utterances written, left out and without words, and how loud they
  were, never what they said.
- `made-up` (debug builds only): the sound and its text come from files, for simulators, whose microphone is the
  computer's.

Simulator: `khairan replay <fixture.jsonl> [--speed N] [--exit]` speaks exactly this protocol
(it replays a sample file). Like the real sidecar, it announces the call (Teams or another) at
once but only sends the sentences after `start`; `stop` pauses the replay. It lets the app and
the core be tested without a Mac.
A replayed line's `ts` is the time it is sent (local time with offset), not the file's: like a
real sidecar, which dates a sentence when it was heard, the file's spacing is kept, divided by
`--speed` (all at once at speed 0), so a voice request gets the sentences said just before it as
context whatever the day of the replay.
The file's `{"type":"calendar","events":[…]}` lines are the simulated calendar: they are not
replayed; `calendar_events` answers with their events that overlap `from`–`to`, and
`permissions.calendar` is then `granted` (`unknown` when the file has none).

---

## 3. `AgentAdapter` trait

Location: `crates/khairan-core/src/agents/`. No other module knows the names of CLIs, models or
options.

```rust
#[async_trait]
pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> &'static str;            // "claude-code" | "codex" | "antigravity" | "grok" | "gemini" | "opencode" | "custom" | "local"
    fn display_name(&self) -> &'static str;
    fn support(&self) -> Support;            // Supported | Experimental | Generic
    async fn detect(&self) -> Detection;     // { installed, version, path, error }; installed with an error:
                                             // found, but `--version` failed or hung (no version, not usable)
    fn checked_version(&self) -> Option<(u64, u64)> { None }   // (major, minor) checked with Sténo (Claude Code: 2.1);
                                             // `khairan doctor` warns about another or unreadable version
    fn capabilities(&self) -> Capabilities;
    fn efforts(&self) -> Vec<&'static str> { vec![] }   // reasoning levels the CLI accepts (empty = not adjustable)
    fn lists_models(&self) -> bool { false }            // true: list_models asks the CLI; false: static suggestions
    async fn list_models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![]) }   // suggested models; free input stays allowed
    async fn list_mcp(&self) -> Result<Vec<McpServer>>;
    async fn sync_instructions(&self, run_dir: &Path, instructions: &Instructions) -> Result<()>;
    async fn apply_policy(&self, policy: &ReadOnlyPolicy, run_dir: &Path) -> Result<()>;
    async fn run(&self, req: RunRequest, events: mpsc::Sender<AgentEvent>,
                 cancel: CancellationToken) -> Result<RunResult>;
    // What the agent's process gets of the environment's API keys: Removed(own keys) (stripped,
    // with SECRET_ENV, unless allow_api_key) | Passed (custom: whole environment) | Unused (local).
    // `run` strips from this value and `khairan doctor` reports on the same one.
    fn api_keys(&self) -> ApiKeys;
    // Deleted meetings: removes what the CLI kept of these runs in its own session history
    // (best effort: how many sessions were removed, and the first that stays). Default: nothing.
    fn forget_sessions(&self, runs: &[RunTrace]) -> Forgotten { Forgotten::default() }
}

pub struct RunTrace { pub run_dir: PathBuf,                      // runs/<meeting>, still on disk
                      pub session: Option<(String, String)> }    // (agent id, session id) Sténo recorded
pub struct Forgotten { pub removed: usize, pub stays: Option<Stays> }
pub struct Stays { pub path: PathBuf, pub why: io::Error }       // the first file that stays, and why

pub struct Capabilities {
    pub resume_session: bool,   // resumes a session by id
    pub stream_json: bool,      // usable event output
    pub read_only_files: bool,  // the agent cannot write files (false: Antigravity, D-008)
    pub tool_deny_list: bool,   // can deny MCP tools by pattern -> connectors can be enabled
    pub extra_dirs: bool,       // can read folders outside the current folder
    pub reads_any_file: bool,   // Sténo does not limit what it reads, Sténo's own data included
                                // -> warning where it is chosen, never a refusal (D-002)
    pub may_write_files: bool,  // writes files although Sténo asks for read-only (Antigravity only)
                                // -> warning where it is chosen, never a refusal (D-008)
}

pub struct RunRequest {
    pub run_dir: PathBuf,            // stable per meeting (session resume)
    pub prompt: String,
    pub model: Option<String>,       // the tier's model, resolved by the core before the run
                                     // (`core/agent_run.rs`); None = CLI default
    pub effort: Option<String>,      // reasoning level ("low", "high"…), None = CLI default
                                     // both reach the command line only when valid (§4): an adapter
                                     // leaves out any other value instead of passing it to its CLI
    pub session: SessionMode,        // None | New(String) | Resume(String)
    pub repos: Vec<PathBuf>,         // repositories readable for this run
    pub exclude_globs: Vec<String>,  // patterns excluded from the repositories (Repo.exclude_globs): direct reads refused
    pub tools: ToolAccess,           // None | ReadOnly { connectors: Vec<String> }
    pub max_tool_calls: u32,
    pub timeout: Duration,
    pub allow_api_key: bool,         // allow API keys found in the environment (off by default)
    pub run_id: String,              // unique run id (temporary files)
    pub hook_exe: Option<PathBuf>,   // executable that answers `policy-hook <file>`
    pub skills: bool,                // let the agent use the user's skills (searches only)
    pub json_schema: Option<JsonOutput>, // { schema, only }: JSON expected (summaries): Markdown ending with a ```json
                                     // block, or JSON only; `local` constrains its decoding to the schema
}

pub struct ModelInfo { pub id: String, pub name: String, pub note: Option<String> }

pub enum AgentEvent { Started, ToolCall { name: String }, Text }   // progress only, no payload:
                                     // the core logs tool calls; the answer is in RunResult

pub struct RunResult { pub answer: String, pub session_id: Option<String>,
                       pub tools_used: Vec<String>,   // tools the agent used; a refused call is left out
                       pub model: Option<String> }
```

The run carries no tier: the core resolves the tier (`quick`, `search`, `summary`) into
`model`, `effort` and the agent before calling `run`. Refused tool calls are not reported
separately: an adapter that sees one (Claude Code's `tool_result` in error) drops it from
`tools_used`. The definitions live in `crates/khairan-core/src/agents/mod.rs`; this block follows
them.

Adapter `local` (`agents/local.rs`): Sténo's own local model, for **summaries only**. It starts
the helper `khairan-llm` (crate `crates/khairan-llm`, llama.cpp, installed next to the app) as a
separate process at a lower priority (`nice`), with a JSON job file (instructions, request,
JSON schema, context size); the answer is its standard output. No tool, no connector, no
session, no network. The final ```` ```json ```` block is generated under a grammar built from
`RunRequest.json_schema`, so it always parses. Exit code 3: the request does not fit in the
model's context window. Exit code 4: a note's rewrite (`rewrite` mode) reached its length limit
before the model ended it; the helper prints nothing and the core refuses to propose a cut text. The core refuses any run of it for another tier than `summary`.

Failures callers tell apart (`agents/error.rs`, `AgentError`): `Cancelled`, `SessionNotFound`,
`NotFound`, `TimedOut`, `OutputTooLarge`, `Exited { agent, code, output }`, `Reported { message }`
and `QuotaExhausted { agent, resets_at: Option<Timestamp> }`. An adapter builds `Exited` and
`Reported` with `AgentError::exited` / `AgentError::reported(agent, message)`, which recognise a lost
session and a used-up quota (usage limit, rate limit, 429, `RESOURCE_EXHAUSTED`, credits) from the
CLI's text, in that one place, and read the reset time when the CLI gives one (Unix time, clock time,
or delay; none further than 8 days). The `custom` command's failures are never classified.

`forget_sessions` is called for every adapter (the agent may have changed since the runs) when
meetings are deleted: a meeting, a project with its meetings, "Delete all data" (every run folder,
`_global` included). An adapter only removes, inside its CLI's own session folder, regular files
that are unambiguously one of these runs: the session id Sténo recorded, or the run folder the
CLI recorded as its working directory. It never follows nor removes a symbolic link. A session that
another program holds is tried again for three seconds, then stays, and the others go: "Delete all
data" says where it is, the other deletions write it in the log. Covered: Claude Code and Codex
(see `docs/adapters.md`).

Security rule: if `capabilities().tool_deny_list == false`, this adapter's connectors are
stored with `write_blockable = 0` and cannot be enabled; the core also refuses to pass them in
`ToolAccess::ReadOnly`.

---

## 4. Settings

Table `settings`: one row per section, `value` = JSON. Missing sections take their default
values.
A stored value that cannot be read (invalid JSON, a value of the wrong type) only
resets itself: an unreadable field takes its default (nested objects and maps are read field by
field), a section that is not valid JSON or not an object takes its defaults, and everything
else keeps its stored value. Each case is logged as a warning naming the section and the fields,
never their values. Saving leaves such a section's stored JSON untouched as long as the
settings saved still hold what was loaded for it; once the user changes that section, it is
written as shown to them.

**Settings file** (input contract, §9): the table `settings`, written by Sténo only
(`save_settings`, `import_settings`), one JSON object per section. It has no format version:
unknown fields are ignored, and a field it does not hold takes its default. Nothing stored is
refused when the settings are loaded; the limits of the texts and lists (below, « Texts and lists
of the settings ») apply when they are saved, so a value stored over a limit loads as it is and is
cut, or dropped for a list entry, at the next save.

Structure (default values):

```json
{
  "agent": {
    "provider": "claude-code",
    "tiers": {
      "search":  { "agent": "", "model": "", "effort": "" },
      "summary": { "agent": "", "model": "", "effort": "" },
      "quick":   { "agent": "", "model": "", "effort": "" }
    },
    "models": { "quick": "", "search": "", "summary": "" },
    "custom_command": "",          // `custom` agent's command template: {prompt_file}, {model}, {effort}, {run_dir} (docs/adapters.md)
    "allow_api_key": false,
    "max_parallel": 2,
    "timeouts_s": { "quick": 90, "search": 240, "summary": 300 },
    "live_tool_budget": 15,
    "live_context_seconds": 120,
    "quota_backup": "",
    "local_model": "",           // local model (catalogue id) used by the agent "local"; "" = none chosen (see below)
    "use_skills": true           // let the agent use the user's skills during searches (Claude Code: `Skill` tool, still read-only)
  },
  "voice": {
    "wake_word": "Sténo",
    "strict": false,
    "prefixes": ["ok", "dis", "hey"],
    "variants": [],              // accepted forms of the wake word, whatever it is now: not tied to the word they were made for;
                                 // after a wake word change, the Voice screen flags those closer to the previous word and removes them in one click
    "verbs": {                   // French then English: both languages are recognized by default
      "search": ["cherche", "recherche", "regarde", "trouve", "search", "find", "look up", "look for"],
      "check": ["vérifie", "confirme", "check", "verify", "confirm"],
      "note": ["note", "ajoute une action", "retiens", "take a note", "add an action", "remember"],
      "recap": ["résume", "récap", "récapitule", "summarize", "summarise", "recap"],
      "cancel": ["annule", "cancel"],
      "stop": ["arrête l'écoute", "arrête d'écouter", "arrête la transcription", "termine la réunion", "fin de la réunion",
               "stop listening", "end the meeting"]
    },
    "feedback": "system",
    "feedback_device": null
  },
  "audio": {
    "auto_detect_calls": true,
    "call_end_notice": true,
    "input_device": null,
    "input_device_name": null,
    "call_apps": [
      { "id": "teams", "name": "Microsoft Teams", "bundles": ["com.microsoft.teams2", "com.microsoft.teams"], "enabled": true, "browser": false },
      { "id": "slack", "name": "Slack", "bundles": ["com.tinyspeck.slackmacgap"], "enabled": true, "browser": false },
      { "id": "zoom", "name": "Zoom", "bundles": ["us.zoom.xos", "us.zoom.CptHost"], "enabled": true, "browser": false },
      { "id": "webex", "name": "Webex", "bundles": ["Cisco-Systems.Spark", "com.cisco.webexmeetingsapp", "com.webex.meetingmanager"], "enabled": true, "browser": false },
      { "id": "discord", "name": "Discord", "bundles": ["com.hnc.Discord"], "enabled": true, "browser": false },
      { "id": "facetime", "name": "FaceTime", "bundles": ["com.apple.FaceTime"], "enabled": true, "browser": false },
      { "id": "browser", "name": "Navigateur (Google Meet…)", "bundles": ["com.google.Chrome", "com.apple.Safari", "company.thebrowser.Browser", "com.microsoft.edgemac", "org.mozilla.firefox", "com.brave.Browser"], "enabled": false, "browser": true }
    ],
    "silence_ms": 1000,
    "vocabulary": [],
    "shortcuts": { "toggle": "Ctrl+Alt+S", "aside": "Ctrl+Alt+Space", "quick_note": "Ctrl+Alt+N", "mark": "Ctrl+Alt+M", "dictate": "Ctrl+Alt+D", "new_note": "Ctrl+Alt+J", "capture": "Ctrl+Alt+C", "dictate_here": "" }, // mark: "mark this moment"; dictate: "dictate a note (hold)"; new_note: "new note" (absent from older files: default unless it collides with an existing saved shortcut); capture: "quick capture", the small note window (#1179), same rule; dictate_here: "Dictate here" (hold, #1085), off until the user picks one
    "final_transcription": "auto", // end-of-meeting retranscription language: "auto" (interface language), an ISO code ("fr"…) or "off"
    "island": true,               // macOS: island at the top centre of the screen while listening
    "dictation_insertion": "type", // « Dicter ici »: "type" (synthesised keys) or "paste" (clipboard, never for a confidential meeting)
    "dictation_keep_copy": false  // « Dicter ici »: also keep the text as a dictated note
  },
  "correlation": { "mode": "on_demand", "budget": 30, "exclude_words": ["1:1", "RH", "entretien", "perso"] },
  "privacy": { "audio_retention_days": 0, "transcript_retention_days": null,
               "auto_export_dir": null,
               "auto_export_vault": false,    // note-vault format (Obsidian…) of the automatic export
               "auto_export_wikilinks": true, // note-vault format: [[wikilinks]] to the project and participants
               "excluded_titles": [],
               "confidential_local_summary": true,
               "keep_meeting_audio": false,   // new meetings keep their audio (D-004); off by default
               "remember_voices": false,      // remembered voices (D-027); off by default
               "consent_reminder": true,   // when listening starts, remind to tell the participants
               "consent_message": "Pour information : j'utilise Khairan pour transcrire cette réunion et en préparer un compte rendu. La transcription reste sur mon ordinateur ; un assistant IA s'en sert pour rédiger le compte rendu. Dites-le-moi si vous préférez que je ne transcrive pas." },  // to paste in the call's chat; empty = this default; the former Sténo defaults (French or English) read as this one
  "profile": { "name": "", "role": "", "team": "", "jira_key_pattern": "[A-Z][A-Z0-9]+-\\d+",
               "theme": "auto",    // auto | light | dark (native theme of every window)
               "color_theme": "steno",     // steno | ocean | lagoon | forest | olive | sand | terracotta | peony | dusk | amethyst | graphite | contrast | midnight, each in light and dark (unknown = steno)
               "app_icon": "theme",        // Dock icon (macOS) or window icon (Linux): theme (the colour theme's) | classic | paper | ocean | lagoon | forest | olive | sand | terracotta | peony | dusk | amethyst | graphite | midnight
               "language": "auto",         // auto | fr | en: interface and summaries (auto = the system's language)
               "launch_at_login": true,    // desktop app: start at login (null until chosen)
               "slash_search": true },     // the "/" key alone jumps to the search field
  "report": { "default_template": "standard",   // format used when the meeting picks none
              "ask_context_on_stop": true,       // after a stop by the user: window with context, documents, format
              "auto_summary": false,             // write the summary on its own after the meeting
              "context_delay_s": 60,             // with auto_summary: delay before writing (0 = immediate)
              "summary_choice_made": false,      // the user said how summaries are written: the window after a stop asks no more
              "templates": [ { "id": "perso-note-comex", "name": "Note COMEX", "instructions": "…" } ] },
  "updates": { "check": true,           // check for new versions (at start, then every 6 h)
               "auto_install": false }  // install automatically outside meetings (manual restart)
}
```

- `agent.provider`: default agent (`claude-code`, `codex`, `antigravity`, `grok`, `gemini`,
  `opencode`, `custom`, `local`).
- Local AI (`local`, #507): it only writes summaries. It may be chosen as `agent.provider` or as
  `agent.tiers.summary.agent`, never as `agent.tiers.search.agent` or `agent.tiers.quick.agent`
  (refused on save, also in a project's settings). When `search` or `quick` resolve to it (it is
  the default agent and they name no other), the local AI is the **main engine**
  (`AgentCapabilities.local_only`): questions, correlation, action checks, project status,
  format suggestions and meeting preparation are unavailable, and refused by the core (§5,
  `Unavailable`); voice commands during a meeting become a `refused` request. A project's
  agents do not lift this. With a cloud agent for `search` and `quick`, nothing is unavailable;
  the project status is then written by the `search` agent when the summaries are local.
  `agent.local_model`: id of an entry of the catalogue `agent/local-models.json` (`""` = its
  default when downloaded, else the model recommended for this computer; an id it no longer
  offers is reset on save). The catalogue is data (version 1: id,
  name, size class, file, https URL, SHA-256, size, license, author, languages, parameters,
  memory needed, context size, measured quality); an `agent/local-models.json` in the data
  folder replaces it. Models are downloaded on demand into `<data>/models/llm/`, never at install.
- `agent.tiers`: choice **per use**. `search` = live searches, history questions and
  correlation; `summary` = end-of-meeting summary; `quick` = notes, recaps, tests. For each:
  `agent` (empty = `provider`), `model` (empty = the CLI's default model; free text accepted) and
  `effort` (reasoning level, empty = the CLI's default; values offered by the agent, see
  `AgentInfo.efforts`). `agent.models` is the former format (model per tier for the default
  agent), still read if `tiers.*.model` is empty.
- Ranges applied on save (a value outside is brought back into it): `agent.max_parallel` 1 to 8,
  `audio.silence_ms` 500 to 3000, `report.context_delay_s` at most 600.
- `report.auto_summary` (default `false`): see "When a summary is queued without being asked"
  (§1). Settings saved before it existed are upgraded once, when the core opens the database:
  with `context_delay_s` at the former default (60, or absent), `auto_summary = false` and
  `ask_context_on_stop = true`; with any other delay, `auto_summary = true` and the rest is kept.
- `report.summary_choice_made` (default `false`): until it is `true`, the window after a stop asks
  whether summaries are written automatically (not while `auto_summary` is on, nor when the
  summary's agent is not installed). The window and Settings → Summaries set it. It is the user's
  own: left out of team files.
- `voice.feedback`: `none | system | headset`. `voice.feedback_device`: UID of the output where
  the cue plays (`null` = default output; `headset` with no device chosen = the default output if
  it is a headset, otherwise nothing).
- `audio.input_device`: UID of the chosen microphone (`null` = the system's default
  microphone, or on Windows the call's); `audio.input_device_name`: its name when it was chosen (shown if it is unplugged).
- `audio.auto_detect_calls` (former name accepted: `auto_detect_teams`): offer (notification)
  to start listening when a call starts in a watched app.
- `audio.call_end_notice` (default `true`; absent from older files, which then get it on): tell
  the user, once per call, that the call the meeting started from has ended while listening goes
  on (§2, `call`). Never for an in-person meeting.
- `audio.call_apps`: watched video-call apps. The user can add some (free lowercase id, name,
  bundle prefixes). Platform-specific defaults: on Linux, executable names and Flatpak ids
  (`teams-for-linux`, `slack`, `com.slack.Slack`, `zoom`, `us.zoom.Zoom`, `webex`, `discord`,
  `chrome`, `firefox`…), without FaceTime; settings imported from a Mac get these values on top
  of theirs. `browser: true` means **all** the browser's sound is captured (other tabs
  included): off by default, with a warning.
  `audio.end_grace_s` (obsolete) is no longer returned; a saved value or a team file that still
  has it is read without it.
- `audio.island` (macOS, default `true`, personal): while a meeting is listened to or paused, a
  small black island at the top centre of the screen with the menu bar. On a screen with a camera
  notch it merges with the notch (window above the menu bar, the notch widened by a side on
  each side of it); elsewhere it is a pill just below the menu bar. Collapsed: a small waveform
  and the elapsed time; on hover, the
  last three public sentences (a click opens the live transcript in the main window), Stop and,
  unless the AI is local only or the meeting confidential, a field to ask about the live meeting. No text during an aside or for a
  confidential meeting. Hidden while the main window is in the foreground. It shows on every Space, over
  another app's full screen too, and takes the keyboard only from a click in one of its fields. The window is
  excluded from screen capture where macOS honours it (`content_protected`).
- `profile.slash_search` (#271, personal, default `true`): the `/` key, pressed alone outside a
  text field, focuses the screen's search field, or opens Search when the screen has none. It
  can be turned off (WCAG 2.1.4: a single-character shortcut): `/` then does nothing, and the
  `/` hints of Meetings and Search are hidden.
- `profile.launch_at_login` (#406, personal): the desktop app starts at login, in the menu bar
  (status bar on Linux) without a window and without listening. The app applies it at start and
  after a `save_settings` / `import_settings` that changes it: the system entry
  (`~/Library/LaunchAgents/Khairan.plist` on macOS, `~/.config/autostart/Khairan.desktop` on Linux,
  the `Khairan` value of the user's own `Run` registry key on Windows, run with `--autostart`) is written
  (rewritten at start with the app's current path) or removed. Turned off in the startup apps of
  Windows, it counts as unticked: the app saves `false` at its next start and removes the entry.
  `null` until chosen: the first-launch assistant asks on its first step (ticked by default), and
  its first save (Next or Skip) applies the answer; an install from before the setting keeps its
  entry as it is (present or removed by hand) and the app saves what it found. `khairan serve` and
  the CLI never touch the entry.
- `correlation.mode`: `off | on_demand | auto`.
- `privacy.excluded_titles`: excluded meetings. A meeting whose title contains one of these words
  (case and accents ignored) is still listened to and transcribed, but **confidential**: nothing
  of it goes to the agent, and no "call detected" notification is shown for such a call. The
  title is checked when the meeting is planned, when it starts (planned or not), and whenever it
  gets a new one: call window title, linked calendar event, rename (`rename_meeting`, whatever
  the meeting's status). The switch cancels its pending jobs and runs, as
  `set_confidential(id, true)` does; a title without an excluded word never makes a meeting
  non-confidential again.
- `privacy.keep_meeting_audio` (D-004 in `docs/decisions.md`, default `false`): a meeting that
  starts while it is on keeps its audio once it ends (§5, "Kept meeting audio"), unless it is
  confidential; each meeting can still turn it on or off (`set_keep_audio`). A personal field: a
  team file neither exports nor imports it.
- `privacy.remember_voices` (D-027, default `false`): [remembered voices](#remembered-voices).
  Turning it off deletes at once what waits for a name. A personal field: a team file neither
  exports nor imports it, and no other device turns it on.
- `privacy.confidential_local_summary` (D-001 in `docs/decisions.md`, default `true`): a
  confidential meeting (or a meeting of a confidential project) makes no AI call that leaves the
  computer; with this on and a local model ready (helper installed, the chosen model downloaded
  and checked), its summary is written by the local AI, whatever `agent.provider`,
  `agent.tiers.summary`, the project's agents and `agent.quota_backup` say. The run is marked
  local-only: the core refuses it unless the adapter it resolved, checked right before the run,
  is `local`, without tools, for the summary only. Correlation, questions, action checks,
  project status, meeting preparation and the automatic export stay refused; its actions and
  decisions are never carried into the project's other meetings, and none of theirs into its
  summary. Off, or without a local model: no summary at all (`regenerate_report` refused), as
  before. Personal (not in team exports).
- `report.templates` (custom summary formats, saved or imported with team settings): at most 50
  (the next ones are dropped), a name on one line of at most 120 characters, instructions of at
  most 4,000 characters (cut beyond) without control characters other than line breaks and tabs.
  In the summary prompt, the chosen format's instructions sit in a data block, introduced as a
  description of the summary's form only. The name and instructions are cleaned by
  `crates/khairan-inbound/src/text.rs` (§9).
- `privacy.auto_export_dir`: after each summary of a non-confidential meeting, an `export` job
  writes `<dir>/<meeting id>.md` (full Markdown export). A meeting made confidential (directly, live,
  or through its project) or deleted (`delete_meeting`, `delete_project` with its meetings,
  `delete_all_data`) loses exactly that file, nothing else in the folder; an `export` job that was
  running then removes the file it wrote, and a summary that ends just after the switch queues
  neither its export nor its correlation. `set_confidential(id, false)` on a meeting that was
  confidential and has a summary queues the export again.
- `privacy.auto_export_vault` (default `false`): the automatic export writes, instead of
  `<meeting id>.md`, a note-vault file (Obsidian and similar) named
  `<YYYY-MM-DD> <title> [<short id>].md`, where the short id is the first 6 hexadecimal digits of
  the SHA-256 of the meeting id; the title is cleaned so the name is safe everywhere (no `/ \ : *
  ? " < > | [ ] # ^` or control character, spaces collapsed, no leading or trailing dot or space, at
  most 120 bytes, never a Windows reserved name). When that name holds another meeting's file
  (or a folder), ` (2)`, ` (3)`… goes before the short id. The file starts with a YAML header:
  `date` (`YYYY-MM-DD`), `project` (if any), `participants` (people who spoke outside the asides:
  the names given to speakers, `profile.name` for « Moi »; the named speakers when the
  transcript is gone), `tags` (`steno`, the project's slug, then the meeting's own tags (#1034) as a
  vault takes them: white space becomes `-`, characters other than letters, digits, `_`, `-` and `/`
  are left out, a tag left empty or with only digits is dropped, a repeat too; written quoted), `duration` (minutes, when the end
  is known) and `steno_id` (the meeting id). Actions are tasks, `- [ ] who: what (due)`, `- [x]`
  once done, in place of the summary's own Actions list; decisions say the earlier decision they
  replace, or that a later meeting replaced them (never quoting a confidential meeting). Headings
  and labels follow the interface language. With `privacy.auto_export_wikilinks` (default
  `true`), the project and the people are `[[wikilinks]]`.
  A note-vault file belongs to a meeting when its name ends with ` [<short id>].md`, it is a
  regular file and its header's `steno_id` does not name another meeting (a header edited away
  still counts). Confidentiality and deletion remove every such file of the meeting, plus
  `<meeting id>.md`; writing one format removes the meeting's file in the other, and its file
  under an earlier name. Renaming the meeting (`rename_meeting`), renaming its project
  (`update_project`), moving it to another project (`set_meeting_project`, `merge_projects`) or
  detaching it (`delete_project` without its meetings) queues its export again, so the file is
  rewritten under its new name. Switching `auto_export_vault` or `auto_export_wikilinks` (same
  folder) queues the export of every summarized, non-confidential meeting in the new format.
- `audio.dictation_insertion` (`"type"`, the default, or `"paste"`) and `audio.dictation_keep_copy` (`false`): how « Dicter ici » (`audio.shortcuts.dictate_here`, #1085) puts the text where the cursor is, and whether a dictated note keeps a copy of it. `type` synthesises keys: the text never goes through the clipboard. `paste`, for the apps that refuse typing, goes through the clipboard, which may leave the computer: the core never asks for it while the dictation's meeting or the one listened to is confidential, or was when the words were said (a meeting that cannot be read counts as confidential). A value the app does not know reads as `type`. On Windows the text is always typed, and the settings do not offer the choice.
- `audio.shortcuts` (`toggle`, `aside`, `quick_note`, `mark`, `dictate`, `new_note`, `capture`, `dictate_here`): each is empty (off) or one of two forms.
  - One or two different modifiers (`Ctrl`, `Alt`/`Option`, `Shift`, `Cmd`/`Command`/`Super`) and exactly one other key: `Ctrl+Alt+D`, `Cmd+Shift+Space`. Names are case-insensitive; the canonical order is Ctrl, Alt, Shift, Cmd, then the key. Fn is not accepted with a key. On Windows, where AltGr is Ctrl+Alt, a combination of Ctrl and Alt pressed with AltGr types the character that the user's keyboard writes with it, if any, and is not the shortcut (`alt_gr.rs`).
  - The same modifier twice, a double press (second press within 400 ms): `Alt+Alt`, `Fn+Fn` (macOS only). The audio sidecar watches it; the global shortcut plugin cannot. On Windows the settings screen refuses `Alt+Alt` and `Cmd+Cmd` for `dictate_here`: alone, Alt gives the keyboard to the menu of the app in front and the Windows key opens the Start menu, so nothing could be typed where the cursor is.
  - Everything else is refused (a key alone, modifiers only, three modifiers, two regular keys). `save_settings` refuses a shortcut that changed and is invalid, or equal (once canonical) to another shortcut's, with the message « Un raccourci doit combiner… » (naming the keys as the system does: ⌃ ⌥ ⇧ ⌘ on macOS, Ctrl, Alt, Maj and Super on Linux, Win instead of Super on Windows) or « Ce raccourci est déjà utilisé par « <label> » ». An unchanged invalid value saved by an older version passes, and `import_settings` and loading never refuse: the app reports it when registering the shortcuts and leaves it unregistered. The rules are `settings/shortcut.rs`, copied in the UI and kept identical by `fixtures/shortcuts/rules.json`.
- TOML import/export: same sections, **without** `profile.name`, `privacy.auto_export_dir`,
  or repositories (no path, no personal data).
  The fields that belong to the user or to their computer are left out of the export and
  ignored on import (an older export that still has them never overwrites the importer's own
  values): `profile.name`, `profile.role`, `profile.theme`, `profile.color_theme`, `profile.app_icon`, `profile.launch_at_login`, `profile.slash_search`, `audio.input_device`,
  `audio.input_device_name`, `audio.shortcuts`, `audio.island`, `audio.dictation_insertion`,
  `audio.dictation_keep_copy`, `voice.feedback_device`,
  `privacy.auto_export_dir`, `privacy.auto_export_vault`, `privacy.auto_export_wikilinks`,
  `privacy.confidential_local_summary`, `privacy.keep_meeting_audio`, `privacy.remember_voices`,
  `agent.custom_command`,
  `report.summary_choice_made`, `agent.quota_backup` and `agent.local_model` (`PERSONAL_FIELDS` in
  `settings/team.rs`). Every other field is exported, `profile.team`, `profile.jira_key_pattern`,
  `profile.language` and `privacy.consent_message` included: a team shares its interface language
  and the wording of its consent message (write it without a personal name).
  A team file without `report.auto_summary` (an older export, or written by hand): with
  `report.context_delay_s = 60`, the former default, neither it nor
  `report.ask_context_on_stop` is applied; with another delay, `auto_summary` becomes `true`.
  Team import (`import_settings`) also keeps the user's own security choices:
  `agent.custom_command`, `agent.allow_api_key`, `updates.auto_install`, `agent.provider` and
  `agent.tiers.*.agent` (plus that usage's `model` and `effort` when the team uses another
  agent), and `privacy.consent_reminder`. `privacy.excluded_titles`,
  `correlation.exclude_words` and `audio.vocabulary` are merged (nothing is removed; vocabulary
  words are trimmed and compared case-insensitively, so a file with only
  `[audio] vocabulary = [...]` shares a team's jargon), `correlation.mode` never becomes
  `auto`, retention can only get shorter, and an app with `browser: true` is never enabled by
  an import. An import never widens the tool-call budgets either (`agent.live_tool_budget`,
  `correlation.budget`: only a smaller one applies, and `0`, which means no limit, counts as
  the largest), keeps `agent.use_skills` as the user set it, and leaves out a `model` that is
  not a valid identifier (the user's own stays). Imported `audio.call_apps`: an app the user
  already has (same `id`) keeps its name, bundles and `browser` flag, and can only be disabled;
  a new app always comes disabled, its `browser` flag is decided from the bundles (one that
  names a known browser, or is a prefix of one such as `com.google`, makes a browser app
  whatever the file says), and bundle prefixes that match every app (`com.`, `org`, fewer than
  three characters) are dropped.
- **Team settings import** (input contract, §9): a TOML text, from a file the user picks or pastes
  (Settings → Import, `import_settings`) or a file given to `khairan settings import <file>`.
  Format version: the top-level key `steno_format`, which `export_settings` writes first
  (`steno_format = 1`); a file without it is version 1 (exports made before it existed). Versions
  of Sténo before it ignore the key like any key they do not know, so their import reads these
  files. The key is never kept in the settings. Refused, nothing changed: a text over 1 MB
  (1,048,576 bytes), checked before it is parsed (« settings too large (over 1 MB) »); invalid TOML
  or a value of the wrong type; a version above 1 (« this file was made by a newer version of
  Sténo: update Sténo »), or a `steno_format` that is not a whole number of at least 1 (« invalid
  format version (steno_format) »); a value the save refuses (see the checks below). Unknown keys
  and sections are ignored. Then the personal fields and the user's own choices above stay as
  they are, and the imported texts and lists are cleaned and cut as on every save (« Texts and
  lists of the settings »). In the merged lists (`privacy.excluded_titles`,
  `correlation.exclude_words`, `audio.vocabulary`), the file's entries are cleaned before they are
  compared with the user's, and are added after them: when the list reaches its limit, the
  file's last entries are the ones left out.
- **Texts and lists of the settings** (every save: `save_settings`, `import_settings`; checked by
  `crates/khairan-inbound/src/text.rs`, §9). A single line means: control characters and Unicode line
  or paragraph separators become spaces, runs of white space one space, both ends trimmed. A list
  entry longer than its limit once on a single line is dropped, never cut.
  - Word lists, `audio.vocabulary`, `privacy.excluded_titles`, `correlation.exclude_words`,
    `voice.prefixes`, `voice.variants` and each list of `voice.verbs`: at most 500 entries, each
    on a single line of at most 100 characters; empty, repeated and longer entries are dropped,
    then the entries after the 500th.
  - `voice.verbs`: every key is kept, including keys this Sténo does not know (intents of a newer
    version), within bounds: a key on a single line (no control character or line separator), not
    blank, of at most 60 characters, else it is dropped with its list; at most 50 keys, the known
    intents (`search`, `check`, `note`, `recap`, `cancel`, `stop`, `history`) always among them,
    then the other keys in sorted order (by Unicode code point). Each list is a word list.
  - `audio.call_apps`: at most 50 apps (the next ones are dropped), each with an `id` and a `name`
    on a single line of at most 120 characters (cut beyond, ending with `…`), and at most 50
    bundles, each on a single line of at most 255 characters (empty, repeated and longer bundles
    dropped). An app without `id` or bundle is dropped, as is a second app with the same `id`.
  - `voice.wake_word`: a single line, cut to 60 characters without a mark (and without a trailing
    space); empty, the save is refused.
  - `privacy.consent_message`: at most 2,000 characters, line breaks written `\n`, no control
    character other than `\n` and `\t`, both ends trimmed; empty, the default message.
  - `profile.team`: a single line of at most 120 characters (cut beyond, ending with `…`).
    `report.templates`: see above; an `id` on several lines or over 200 characters is derived
    from the template's name, as an empty one is. `profile.jira_key_pattern`,
    `agent.tiers.*.model` and `.effort`: see below.
- `agent.quota_backup` (« Agent de secours si le quota est épuisé », issue #506): an agent id
  (`codex`, `gemini`…), empty = off, the default. When the agent of a `report`, `correlate`,
  `check_actions` or `project_status` job is out of quota, the job goes at once to this agent (payload
  `agent`, every use with the CLI's default model and effort, the summary credited to it) instead of
  waiting, if it is installed, is not `custom` nor the agent out of quota, the job was not already
  handed to another agent, and neither the meeting nor the project is confidential (read failures
  count as confidential). One notification (« 🔁 Agent de secours »). If the backup is out of quota
  too, the job waits as usual, and goes back to the chosen agent once the quota is back. Same
  read-only policy as any run. A value that names no known agent is refused on save. `local` (the
  local AI) only takes `report` jobs: the other jobs wait for the quota.
- Values that reach an agent's command line or instructions are validated on save
  (`save_settings`, `import_settings`): `agent.tiers.*.effort` must match `[a-z0-9][a-z0-9_-]{0,19}`;
  `agent.tiers.*.model` must be 1 to 128 ASCII characters among letters, digits and
  `. _ : / @ [ ] + -`, starting with a letter or a digit (never `-`, which a CLI would read as
  an option), otherwise the save is refused (an invalid old-format `agent.models.*` value is
  cleared instead); `profile.jira_key_pattern` is kept on a single line (control characters
  become spaces), at most 200 characters, and must be a valid regular expression. `test_agent`
  applies the same model and effort rules to its arguments.

---

## 5. App API (Tauri 2)

The front end calls `invoke(name, args)`; argument names are in `camelCase` on the JS side
(converted automatically by Tauri).

Errors: a command that fails rejects with a string in the interface language (`profile.language`;
`auto` follows the system). The core writes its messages with `tr(fr, en)`
(`crates/khairan-core/src/i18n.rs`) or in French translated on the way out by
`i18n_messages::localize` (`khairan_core::api::dispatch`, and `e()` in
`app/src-tauri/src/commands/mod.rs`). The text is for people: never match on it, in the interface
or in a test. Behind the string, `dispatch` returns a typed `ApiError`: `UnknownCommand` (not
a §5 command), `InvalidArgument` (missing or invalid argument) or `Failed` (the command ran and
failed) or `Unavailable` (an agent feature that the settings leave unavailable: with the local AI
as the main engine, `ask` with a question, `ask_history`, `correlate`, `check_project_actions`,
`refresh_project_status`, `prepare_questions`, `prepare_apply` and `template_from_example` are
refused, whatever calls them: app, menu bar panel, CLI, HTTP backend) or `PasswordRequired` (a
`.khairan` file protected by a password, read without one: `inspect_meeting_file`,
`import_meeting_file`, `merge_meeting_file`, `import_project_file`, `open_meeting_file`, and an archive of `.khairan` files holding a protected file: `inspect_archive`, `import_archive`) or `MemoConflict` (`update_memo` with a `baseRevision` the note has moved past) or `SpaceOfOthers` (`device_sync_set_space` given a folder that devices this computer is not linked to use); the HTTP backend (§7) answers a status from it.
The failures the interface tells apart carry a stable **code**, which it matches instead of the
text: `password_required` (`ApiError::code`), `memo_conflict` (`ApiError::MemoConflict`: `update_memo`
made on an older revision of the note than the stored one, #1152), and `space_of_others` (`ApiError::SpaceOfOthers`: the
interface then asks for the code of one of those devices). The app's `inspect_meeting_file`,
`import_meeting_file`, `merge_meeting_file`, `import_project_file`, `open_meeting_file`, `inspect_archive`, `import_archive`, `update_memo` and `device_sync_set_space` reject with `{ message: string, code: string | null }`
instead of a string, the HTTP backend adds `"code"` to its error body, and the interface reads
both into an `ApiError` (`app/ui/src/lib/errors.ts`).

In the app, commands that edit settings, meetings (title, notes, speakers, segments, context,
participants, confidentiality, report), actions, repositories or connectors, delete data (and the
previews of a bulk deletion), install an update, write a file, export, import or merge a `.khairan` file (or an archive of them), sync the user's devices (every `device_sync_…` command, `device_sync_status` included) or request a permission only answer the main window
(`main_window_only` in `app/src-tauri/src/commands/mod.rs`). The other windows may only call the
commands listed for them in `app/src-tauri/src/window_commands.rs`, checked before any command
runs: any other command, a new one included, is refused. The menu bar panel calls `live_state`,
`get_settings`, `get_permissions`, `agent_capabilities`, `start_meeting`, `stop_meeting`,
`pause_meeting`, `resume_meeting`, `set_mic_muted`, `set_live_confidential`, `ask` (live
meeting only), `recent_requests`, `list_projects`, `suggest_project`, `log_ui_error` and
`open_main` and `capture_window` (`action: "open"`); `start_meeting` may carry `projectId` (picked in the panel, preselected with
`suggest_project`). The island (macOS, `audio.island`, window `island`) calls `live_state`,
`get_settings`, `get_permissions`, `agent_capabilities`, `get_transcript` (`include_private:
false` only), `stop_meeting`, `ask` (live meeting only), `log_ui_error` and `open_main` (`/live`,
when its sentences are clicked);
it receives the `steno://island` event (`{ expanded: boolean, notch: { width, height } | null }`,
points) when it is placed and when the cursor enters or leaves it.

**Quick capture window** (`capture`, `capture.html`, #1179): a small window over the current app to
write a note. It calls `add_day_note_line`, `create_memo`, `list_projects` (when its project
picker opens), `live_state`, `get_settings`, `log_ui_error` and `capture_window`, and nothing
else: it reads no note, meeting or transcript. Its page is its own HTML
entry, which loads only what it needs, not the rest of the interface.
- Opened by the `capture` shortcut, `khairan-app --capture` and the panel's « Écrire une note ».
  Before the first-run wizard is over, these open the main window on the wizard instead.
- Created on demand, destroyed after 5 minutes hidden (`windows.rs`), placed each time on the
  screen under the pointer, centred, a bit above the middle. Its position is not saved. Hidden
  from screen sharing where the system honours it.
- Shown once the page says its field can receive keys (`capture_window`, `action: "ready"`), or
  after 3 s if it never does; `steno://navigate` `{ route: "/capture" }` tells a page already
  loaded that it is shown again, and `"/capture/closed"` that it was closed (a meeting that
  changes meanwhile then leaves the draft as it is). The time to show it is logged (`capture: shown after … ms`).
- It stays open when it loses the focus. The shortcut again focuses it; pressed while it has the
  focus, it closes it, as Escape and a save do (`action: "close"`). The text not saved is kept in
  the webview's storage (`khairan.capture.draft`: text, confidentiality and a project chosen by
  hand), apart from the home screen's draft.
- macOS: it opens on the Space in front, over a full-screen app too, and stays on that Space: the
  shortcut brings it to the one in front. When it closes, the app that was in front gets the focus
  back, unless the user has moved to another app meanwhile.
- Linux and Windows: the window manager decides who gets the focus when it closes. Wayland gives
  an app no control over focus or position: it may open behind, elsewhere, or without the focus.

### Types (TypeScript)

```ts
type Channel = "me" | "them";
type Meeting = { id: string; title: string | null; title_source: string | null;
  started_at: string; ended_at: string | null;
  status: "planned" | "live" | "ended" | "processing" | "done" | "error"; /* planned: scheduled, started_at = scheduled time */
  confidential: boolean; agent_provider: string | null; agent_session_id: string | null /* unused by the interface */;
  correlation: "off" | "on_demand" | "auto" | null /* null: no mode stored */;
  call_app: string | null /* id of the call's app (teams, slack…), null when started without a call */;
  project_id: number | null /* project of the meeting (at most one) */ };
type MeetingSummary = Meeting & { correlated: boolean; open_actions: number;
  segment_count: number; snippet: string | null;
  summary_missing?: boolean /* `done`, without a summary, none queued, running or waiting for the diarization, and none that failed (#1292); absent otherwise */;
  tags?: string[] /* the user's tags (#1034), in reading order (case, accents and punctuation aside); absent when none */ };
// A tag used on meetings and on notes, with how many meetings and how many notes have it (`list_tags`).
type TagCount = { tag: string; meetings: number; memos: number };
// A note outside meetings (#1081): typed by the user, filed in a project or not, tagged, confidential or not.
// `title`: one line, may be empty; `body`: Markdown as typed; `source`: `typed`; `tags` in reading order; dates RFC 3339 with the local offset of when they were written (compare them as instants, #1151).
// `revision` (#1152): raised by every write that changes the title, the body, the project, the confidentiality or the
// tags (`037`); `update_memo` refuses a change made on another one (`baseRevision`).
// Waiting AI rewrite proposal for a note (`memo_rewrites`, #1084).
type MemoRewrite = { body: string; base_revision: number; agent: string; created_at: string };
// Earlier texts of a note (`memo_versions`, `052`, #1168). `reason`: what replaced the text; `written_at`: when it was
// last written (the date to show); `saved_at`: when it was replaced; `chars`: its length in characters.
type MemoVersionReason = 'edit' | 'ai' | 'restore' | 'conflict' | 'sync' | 'device';
type MemoVersion = { id: number; saved_at: string; written_at: string; reason: MemoVersionReason; chars: number };
type MemoVersionText = MemoVersion & { body: string };
// Waiting remote agent assist proposal for a public note (`memo_assists`, #1101, D-017).
type MemoAssistAction = 'fix' | 'clarify' | 'shorten' | 'expand' | 'translate' | 'structure' | 'link' | 'extract_actions';
type AssistLinkSuggestion = { quote: string; kind: LinkKind; target: string; title: string };
type AssistActionItem = { text: string; owner?: string | null; due?: string | null };
type MemoAssist = {
  action: MemoAssistAction; selection?: string | null; original: string;
  text?: string | null; links?: AssistLinkSuggestion[]; actions?: AssistActionItem[];
  base_revision: number; agent: string; created_at: string;
};
type Memo = { id: number; title: string; body: string; project_id: number | null; confidential: boolean;
  source: string; tags: string[]; created_at: string; updated_at: string; revision: number;
  rewrite?: MemoRewrite | null; rewrite_pending?: boolean;
  assist?: MemoAssist | null; assist_pending?: boolean; pinned_at?: string | null;
  folder_id: number | null /* #1221: one of its project's folders (or of « No project »), null at the root */ };
type MemoSort = 'updated' | 'created' | 'title';
// The filter of `list_memos` and `list_memo_summaries`: everything unset keeps every note; `query` searches the title
// and the body; `createdFrom` (RFC 3339, any offset) keeps the notes created at or after that instant (compared as
// instants, not strings; a date that is not RFC 3339 keeps none in `list_memos`, and `list_memo_summaries` refuses it);
// `after` keeps the notes after that one in the chosen `sort` order (`updated` default, `created`, `title`; keyset
// paging); `pinsFirst` returns the first 200 matching pinned notes on the first page (`MemoPage.pinned`, in pin
// order: `unixepoch(pinned_at)`, then id) and excludes them from `MemoPage.memos` on every page; notes pinned after
// those 200 stay in `MemoPage.memos` in the chosen order, so none is missing (#1171); `ranked` (with `query`, `list_memo_summaries` only) orders best match first; `groupDayNotes`
// (the « Notes » list, #1178; not used with `query`) leaves the notes of the day out of `MemoPage.memos`, for
// `list_day_notes` to give them apart (one pinned and not given in `pinned` stays; `total` still counts them); `folderId`
// (#1221) keeps the notes of that folder and of all its sub-folders (an unknown folder keeps none).
type MemoFilter = { query?: string; projectId?: number; noProject?: boolean; tag?: string;
  limit?: number; offset?: number; after?: MemoCursor; createdFrom?: string; ranked?: boolean;
  folderId?: number; sort?: MemoSort; pinsFirst?: boolean; groupDayNotes?: boolean };
// A note without its body (#1111), what lists show. `first_line`: the first line of the body with text once read as
// plain text (`plain_line`, `crates/khairan-core/src/db/plain_line.rs`, cases in `fixtures/notes/plain-lines.json`:
// references and links as their labels, a code span as its text, no Markdown marks: quote, heading, list item, task
// box, emphasis; a line that is only a mark, such as `---` or a code fence, has none; read in time linear in its
// length), trimmed, 200 characters at most (no `…`);
// `excerpt`: the next such line, read the same way; both empty when there is none. The interface shows them as given.
// Stored by the core with every write (migration 035): no body is read to list. The title of a note without one
// (links, export) is its first line read the same way.
// The note of the day as the home screen shows it (#1178): never its whole text.
type DayNoteLine = { time: string | null; text: string };
type DayNote = { id: number; day: string; confidential: boolean; lines: DayNoteLine[]; line_count: number };
// Some of the notes of the day, latest first (`list_day_notes`), and one with its neighbours (`get_day_note_around`).
type DayNotePage = { memos: MemoSummary[]; next: string | null; total: number };
type DayNoteAround = { memo: MemoSummary; previous: number | null; next: number | null };
// A meeting's notepad in the « Notes » list (`list_meeting_notes`, #1297). `first_line`: plain text, 200
// characters at most, empty for a confidential meeting; `updated_at`: when its last line was written.
type MeetingNoteSummary = { meeting_id: string; title: string | null; started_at: string; project_id: number | null;
  confidential: boolean; first_line: string; updated_at: string };
type MeetingNoteCursor = { key: string; id: string }; // the sort value of a page's last row (a date, or the normalized title) and its meeting
type MeetingNotesPage = { meetings: MeetingNoteSummary[]; next: MeetingNoteCursor | null; total: number };
type MemoSummary = { id: number; title: string; first_line: string; excerpt: string; project_id: number | null;
  confidential: boolean; source: string; tags: string[]; created_at: string; updated_at: string; revision: number;
  pinned_at?: string | null; deleted_at?: string | null; folder_id: number | null;
  day?: string /* `YYYY-MM-DD` of a note of the day (#1178); absent for any other note, and for `khairan mcp` */ };
// Where a page of `list_memo_summaries` ends: its last note. Given back as `after` for the next page.
type MemoCursor = { updated_at: string; id: number; key?: string | null };
// A page of `list_memo_summaries`. `pinned`: pinned notes on the first page when `pinsFirst` is set; `next`: the
// `after` of the next page, `null` on the last page and for a ranked search; `total`: how many notes the filter keeps.
type MemoPage = { memos: MemoSummary[]; pinned?: MemoSummary[]; next: MemoCursor | null; total: number };
// What `delete_memo` did (#1169): `trashed` true when the note went to the trash (`restore_memo` gives it back), false
// for a blank note (no title, no text, no attachment) deleted outright, with nothing to restore (no « Annuler »).
type MemoDeletion = { trashed: boolean };
// What `delete_memos` and `move_memos` did with several notes (#1242): each list in the order given, each id once.
type MemosDeletion = { trashed: number[] /* moved to the trash */; removed: number[] /* blank notes deleted outright, nothing to restore */;
  not_found: number[] /* unknown, or already in the trash: left alone */ };
type MemosMove = { moved: number[] /* now at the destination, those already there included */; not_found: number[] /* unknown or trashed: left alone */ };
// A page of trashed notes (`list_trashed_memos`, #1169). `memos` carry `deleted_at`.
type MemoTrashPage = { memos: MemoSummary[]; total: number };
// What `trash_meeting` did (#1258): `trashed` false for a blank planned meeting, removed at once.
type MeetingDeletion = { trashed: boolean };
// A meeting of the trash, and a page of them (`list_trashed_meetings`), most recently deleted first.
type TrashedMeeting = Meeting & { deleted_at: string };
type MeetingTrashPage = { meetings: TrashedMeeting[]; total: number };
type MeetingsRestoration = { restored: string[]; not_found: string[] /* not in the trash */ };
// A note template as the menus list it (#1172): no text. `id` is negative for a built-in one.
type NoteTemplate = { id: number; name: string; confidential: boolean; builtin: boolean };
// What a note made from a template takes (`get_note_template`, #1172).
type NoteTemplateText = { body: string; tags: string[]; project_id: number | null; confidential: boolean };

// A folder of notes (#1221, `memo_folders`): inside a project or outside any (`project_id` null: « No project »),
// nested (`parent_id`) or at the root. Its project is always its parent's. No confidentiality of its own: its notes follow
// their project's rules. `name`: one line, 1 to 200 characters, no `/`, unique among its siblings (case aside);
// `position`: order among its siblings, from 0. `notes`: notes directly in it, `total`: in it and its sub-folders, out of
// the trash, confidential ones included (the user's own tree).
type MemoFolder = { id: number; parent_id: number | null; project_id: number | null; name: string; position: number;
  created_at: string; notes: number; total: number };
// The root of a project, or of « No project » (`project_id` null), in the tree: `notes` in no folder, `total` all its notes.
type MemoFolderRoot = { project_id: number | null; notes: number; total: number };
// `list_memo_folders` (#1221): every folder, ordered by `position` (then id) among its siblings, and the roots of
// « No project » (always first) and of every project that has notes.
type MemoFolderTree = { folders: MemoFolder[]; roots: MemoFolderRoot[] };
// Where a link between notes and a folder on disk stands (#1245): `syncing` before its first pass; `active`;
// `paused_confidential`, its project is confidential (nothing written, files left); `paused_deletions`, one pass saw many
// files disappear (more than 20 and more than 20 % of its files: nothing trashed until `resume_memo_sync`); `missing`,
// the folder is gone (comes back by itself when it is there again); `paused_elsewhere`, another computer of the user keeps
// that folder, or did: its files are left as they are here until `resume_memo_sync` (§10, Notes kept in a folder).
type MemoSyncState = "syncing" | "active" | "paused_confidential" | "paused_deletions" | "missing" | "paused_elsewhere";
// A file of a linked folder the last pass could not read or write: its path relative to the folder, why (in the
// interface's language).
type MemoSyncFileError = { path: string; error: string };
// A project root (`project_id`) or a note folder (`folder_id`) kept in step with the folder `dir` (#1245). `files`: files
// written for its notes; `conflicts`: conflict copies still out of the trash; `withheld`: confidential notes of its scope,
// never written; `pending_deletions`: files gone at once waiting for the user; `file_errors`: 20 at most; `git`: the folder
// is in a git repository (its history may keep what Khairan removes); `pending_wikilinks`: links to renamed notes waiting
// for the user, `null` when none do; `kept_by`, of one that is `paused_elsewhere`: the name of the computer that keeps the
// folder (`null`: none does any more); `waiting`: the user's devices are being put in step for the first time, and no folder
// is touched until that ends.
type MemoSyncLink = { id: number; project_id: number | null; folder_id: number | null; dir: string; state: MemoSyncState;
  last_sync_at: string | null; last_error: string | null; files: number; conflicts: number; withheld: number;
  pending_deletions: number; file_errors: MemoSyncFileError[]; git: boolean; pending_wikilinks: PendingWikilinks | null;
  kept_by: string | null; waiting: boolean };
// `notes` notes still name `renamed` renamed notes by their old name (`[[Name]]`, #1279): more than 10, so they are changed
// only when the user says so (`update_renamed_wikilinks`). `title`: the note renamed last.
type PendingWikilinks = { notes: number; renamed: number; title: string };
// A folder about to be linked (`inspect_memo_sync_folder`): its canonical path, its name, whether it is in git, the
// Markdown files found (20,000 at most) and whether the walk stopped early.
type MemoSyncPreview = { dir: string; name: string; git: boolean; notes: number; truncated: boolean };
// What to do with the notes of the files gone at once (`resume_memo_sync`).
type MemoSyncDeletions = "trash" | "restore";
// Sync between the user's own devices (§10): directly from one to the other, through encrypted files in an online space, or
// both. Nothing is on by default. An address another device can join this computer by: on its local network, with or without
// a cable (`wifi`), or Tailscale's.
type DeviceSyncAddress = { kind: "wifi" | "tailscale"; value: string };
// A device linked to this computer. `state`: `never`, no exchange since it was linked; `unreachable`, by no way for now.
// `via`: the way the two are in step by, else that of their last exchange. `last_at`: the last complete one (RFC 3339); by
// the space, when the other device wrote what was read last. `error`: what keeps it from being synced, in the interface's
// language. `version`: the one of that device next to this one's: `older` or `newer` when one of the two leaves aside what the
// other added (§10, Between versions); `same` too for a device that has not said it yet. `answers`: it is a computer whose
// version answers what is asked of its AI from another device (§10, Questions asked of a computer), as far as is known.
// `silent`: it gave no answer when this device last went to it (§10, When), whatever `state` says of when the two were last in
// step. `ai`: the AIs that read what is asked of it from this device, a summary or a question (§10, The AIs of a computer);
// none for a phone, nor when what they read stays on that computer.
type DeviceSyncDevice = { id: string; name: string; type: "computer" | "phone";
  state: "up_to_date" | "syncing" | "unreachable" | "never"; via: "wifi" | "tailscale" | "space" | null;
  last_at: string | null; error: string | null; version: "same" | "older" | "newer"; answers: boolean;
  silent: boolean; ai: { report: DeviceSyncAi[]; question: DeviceSyncAi[] } };
// An AI, as the user knows it. `name`: missing for a command of theirs, and for the AI of a computer whose version does not say
// it. `company`: the one that receives what it reads; missing for an AI that sends it where its own settings say.
type DeviceSyncAi = { name?: string; company?: string };
// `folder`: a folder that is not one of a known service.
type DeviceSyncService = "icloud" | "google_drive" | "onedrive" | "dropbox" | "nextcloud" | "folder";
// What became of the code made last on this computer: it can be used until its time is over (`shown`), it linked `device`
// (`used`), or it was tried too many times with something wrong (`over`).
type DeviceSyncCodeState = { state: "shown" | "over" } | { state: "used"; device: string };
// The whole state. `name`: this computer, as the others show it. `direct.error`: why it cannot listen, in the interface's
// language. `space`: `null` without an online space; its `dir` is the folder given to `device_sync_set_space`; `missing`:
// that folder is not there for now, the sync goes on once it is back; its `error`, in the interface's language too, says
// what keeps it from being used, or that something in it could not be saved here; `last_at`: when it was last read and
// written to the end, to the minute. `progress`: the first exchange after a link, under way. `held`: deletions made on
// another device that wait for the user, not done here (`device_sync_answer_deletions`). `code`: `null` without one, or
// once it is cancelled. `paused`: the sync stopped until this computer is linked again, its data having been copied from
// another computer (`copied`) or another device having taken it out of the group (`removed`). `files`: on a phone, the images
// and files of its notes that are still on another device (§11, Sync on a phone): how many, their bytes in all, what keeps them
// from coming by themselves (`network`, one that costs nothing; `room` on the phone) and whether the user lets them come by any
// network; `null` on a computer, and while nothing is synced. `elsewhere`: always empty on a computer.
type DeviceSyncStatus = { name: string;
  direct: { on: boolean; port: number | null; addresses: DeviceSyncAddress[]; error: string | null };
  space: { service: DeviceSyncService; dir: string; state: "active" | "missing" | "error"; last_at: string | null;
    error: string | null } | null;
  devices: DeviceSyncDevice[]; progress: { done: number; total: number } | null;
  held: { notes: number; meetings: number; projects: number; folders: number } | null; code: DeviceSyncCodeState | null;
  paused: "copied" | "removed" | null;
  files: { left: number; bytes: number; waits: "network" | "room" | null; any_network: boolean } | null;
  elsewhere: DeviceSyncElsewhere[] };
// A meeting that a linked computer listens to, or listened to since the app opened, and any other one that something was asked
// about and that is not here (§10, What a computer listens to). Those that go on come first, then those that are away, then
// those that are over, the last one that started before the others. `meeting`: what the user's devices call it, for
// `ask_elsewhere`; `device`: the computer; `project_id`: its project on this phone; `started_at`: by the clock of this phone.
// `state`: `listening`, `paused`; `away`: its computer is not heard for now, and spoke last at `heard_at` (`null`: not since the
// app opened); `over`: the computer is done with it. `asked`: how many questions wait here for it, without those that were
// cancelled. `here`: its id on this phone once it came; they are its own from then on.
type DeviceSyncElsewhere = { meeting: string; device: string; title: string; project_id: number | null; call_app: string | null;
  started_at: string; state: "listening" | "paused" | "over" | "away"; heard_at: string | null; asked: number;
  here: string | null };
// One of the things `held` counts. `id`: that of its own list, as a text; `title`: a note without a title gives its first
// line, unless it is confidential, empty when it has none; `at`: when a note was last written or a meeting started, `null`
// for a project and a folder.
type DeviceSyncHeldItem = { kind: "note" | "meeting" | "project" | "folder"; id: string; title: string; at: string | null;
  confidential: boolean };
// What was written here and that no other device was told of yet, by id. `actions`: those of meetings where nothing else
// was written.
type DeviceSyncWaiting = { notes: number[]; meetings: string[]; actions: number[] };
// What links another device. `code`: the text to paste there (`khairan://link#…`); `qr`: the same as a QR code, the SVG
// path of its dark squares, one unit each, on a grid of `size` by `size`, without the margin of 4 squares a reader needs
// around it; `expires_at`: RFC 3339.
type DeviceSyncCode = { code: string; qr: { size: number; path: string }; expires_at: string };
// An online space found on this computer.
type DeviceSyncSpaceChoice = { service: DeviceSyncService; dir: string };
// A file attached to a note (#1095, `memo_files`): never its content, served by `stenofile://localhost/<id>` (app,
// main window) and `GET /api/files/<id>` (`khairan serve`), with `?paper` for paper or a PDF (§9, Note attachments).
// `inline`: PNG, JPEG, GIF or WebP read from the content, shown in the note; any other file is served as a download.
// `embeds`: the paths by which the note's body embeds it, as typed (`![[image.png]]`, `![](Images/image.png)`), once
// its linked folder gave it (#1277).
type MemoFile = { id: number; memo_id: number; name: string; mime: string; size: number /* bytes */; added_at: string; inline: boolean;
  embeds: string[] };
// A file attached to a note on another of the user's devices, whose content is not here yet (§10). `uid`: its name on
// every device: the note's text cites it by `steno:file/~<uid>` until it comes. `inline`, `embeds`: as in `MemoFile`.
type AwaitedFile = { uid: string; name: string; mime: string; size: number /* bytes */; inline: boolean; embeds: string[] };
// Space the attached files take in `files/` (each content once): what the folder holds, read from it.
type MemoFilesUsage = { files: number; bytes: number };
// What a write did to a note (`steno://memos`): `body`, it was created or its body changed; `meta`, something else
// changed (title, project, confidentiality, tags), or several notes did; `deleted`, it was deleted.
type MemoChangeKind = "body" | "meta" | "deleted";
// Payload of `steno://memos`. `id` and `memo`: the note and its summary as stored now (`memo` `null` when deleted).
// `id: null`, `change: "meta"`, `memo: null`: several notes changed at once; the lists read again.
// `write_id`: the `writeId` given to the `create_memo` or `update_memo` that made the change, `null` for any other write; an editor
// tells its own saves from another window's or client's by it, even within the same second. `links_changed`: the write
// changed what the note cites (a reference added or removed, a new note that cites something); `false` for a deletion and
// for several notes at once. An open « Cité dans » reads again only then, on a deletion or for several notes (#1094).
type MemosChanged = { id: number | null; change: MemoChangeKind; memo: MemoSummary | null; write_id: number | null;
  links_changed: boolean };
// What a note cites (#1092): a `steno:` address in its text, see Inputs. A reference is a kind and a target:
// a decimal id (note, extract, project), the meeting id, the person's key, or `<meeting id>/<id>` (action, decision).
type LinkKind = "note" | "meeting" | "extract" | "person" | "project" | "action" | "decision";
type LinkRef = { kind: LinkKind; target: string };
// What `find_link_targets` offers. `title`: the current one (a note's is cut to 120 characters, any other to 240, ending
// with `…`: escaped, it always fits in a reference's 1,000-byte label, see Inputs). `date` (RFC 3339): a note's
// last change, a meeting's start, the start of the meeting of an extract, an action or a decision, a person's last
// meeting, none for a project. `meeting`: the title of the meeting of an extract, an action or a decision. `project_id` and
// `project`: those of the note, or of the meeting. `confidential` is always false for a person.
// `wikilink`: what a `[[Name]]` in the note `memoId` means this note by, inserted instead of its address: the shortest end
// of its file's path that means it alone. `null` for anything but a public note with a file in the same linked folder, and
// for a name a wikilink cannot hold.
type LinkTarget = { kind: LinkKind; target: string; title: string; date: string | null; meeting: string | null;
  project_id: number | null; project: string | null; confidential: boolean; wikilink: string | null };
// `deleted`: the target is gone (or the address is not valid); `not_in_report`: an action or a decision a new summary replaced.
type LinkStatus = "found" | "deleted" | "not_in_report";
// What a chip shows (`resolve_links`). `target`: as given. `title`: the current one, with the kind's fallback
// (« Réunion », « Note du … »), cut as in `LinkTarget` (« Mettre à jour les titres » writes it as the label), null when not found and for an action or a decision without text (the label is shown). `meeting_id`: the meeting of a meeting, an extract, an action or a
// decision (also when `not_in_report`). `segment_id`: the first sentence of an extract. `person_key`: the key of the person
// a spelling was merged into. `confidential`: the current flag, the last one seen for a target that is gone; false for a person.
type ResolvedLink = { kind: LinkKind; target: string; status: LinkStatus; title: string | null; date: string | null;
  meeting_id: string | null; segment_id: number | null; person_key: string | null; confidential: boolean;
  done?: boolean };  // an action found only (#1097): whether it is done
// A note that cites something, as « Cité dans » lists it (`list_backlinks`, #1094). `title`: as the lists name the note
// (its title, else its first line, else « Note du <date> »; « Note confidentielle » for a confidential note without title).
// `snippet`: the line that cites the target, as plain text (references read as their labels), at most 200 characters,
// `…` where it is cut; empty for a confidential note.
type Backlink = { memo_id: number; title: string; confidential: boolean; updated_at: string; snippet: string };
// A page of `list_backlinks`. `next`: the `cursor` of the next page, `null` on the last page; `total`: how many notes cite
// the target, all pages together.
type BacklinkPage = { backlinks: Backlink[]; next: MemoCursor | null; total: number };
// A page per participant (#1035), built on the computer from the meetings: no AI, no lookup elsewhere.
// `key`: the key of the person's main spelling (lowercase, accents and punctuation aside), what the page is opened by.
type PersonRef = { key: string; name: string /* their spelling seen in the most meetings */ };
type PersonSummary = { key: string; name: string; meetings: number; last_met: string /* start of the most recent one */ };
type PersonSpelling = { name: string; key: string; merged: boolean /* merged by hand; false for the main one */ };
type PersonMeeting = Meeting & { roles: ("guest" | "speaker" | "owner")[] /* in that order */ };
type Person = { key: string; name: string;
  spellings: PersonSpelling[] /* the main one first, then in reading order */;
  meetings: PersonMeeting[] /* most recent first, confidential ones included */;
  open_actions: Action[] /* late ones first (oldest due date first), then most recent meeting first */;
  decisions: Decision[] /* of their meetings, most recent meeting first */ };
type Segment = { id: number; meeting_id: string; seq: number; ts: string; t0: number | null; t1: number | null;
  channel: Channel; speaker: string; text: string; private: boolean; is_echo: boolean; request_id: string | null;
  original_text: string | null /* corrected by hand: the text it was transcribed with (edit_segment) */ };
type MeetingAudio = { meeting_id: string;
  state: "off" | "on" | "kept" | "failed"; /* on: kept once the meeting ends; failed: see error */
  bytes: number /* size on disk */; duration_s: number /* asides cut */;
  mime: string | null /* audio/mp4 (macOS) or audio/ogg (Linux), once kept */;
  cuts: [number, number][] /* spans of the sentence clock cut from the file (asides): a sentence
    at t plays at t minus the cut time before it */; error: string | null;
  no_audio: number[] /* ids of the sentences the audio has nothing for (merged from a received
    .khairan file, or outside the kept audio after a resume): never played */ };
type Speaker = { label: string; display_name: string | null };
type MeetingVoice = { label: string; can_remember: boolean; remembered: boolean; proposed_name: string | null }; // D-027
type RememberedVoice = { id: string; name: string; last_meeting: string /* RFC 3339 */; meetings: number };
type Note = { id: number; meeting_id: string; ts: string; text: string; source: "user" | "voice" | "shared" | "import" /* from a transcript file, `import_transcript` */;
  at_s: number | null; kind: "text" | "mark"; private: boolean };
// text: Markdown as typed (a `#` heading or a `-` list item keeps the outline); at_s: seconds on the
// transcript's timeline when started while listening (null before and after the meeting); kind "mark": "mark
// this moment" (text: an optional label); private: started during an aside (shown to the user only). A note
// without at_s was written before the meeting (#1173) when the meeting is still `planned` or `ts` is not after
// its `started_at`, the real start once listening began (`Note::is_before`, `isBeforeMeeting` in the UI)
type Extract = { id: number; meeting_id: string; meeting_title: string | null; meeting_started_at: string;
  project_id: number | null; t0: number | null; t1: number | null; title: string | null;
  created_at: string; updated_at: string; sentences: ExtractSentence[] };
// A passage of a meeting's transcript the user saved (#947). t0/t1: start and end on the transcript's
// timeline (null without times); title: the user's one-line title or comment; sentences: read from the
// transcript as it is now (§1, 024), in its order, never an aside or an echo; empty when the passage is
// no longer in the transcript.
type ExtractSentence = { segment_id: number; ts: string; t0: number | null; t1: number | null;
  speaker: string /* label */; display_name: string | null /* the name given to that speaker */; text: string };
type Chapter = { id: number; meeting_id: string; segment_id: number; ts: string; t0: number | null; title: string };
// A chapter of a meeting's transcript (#1030): a topic its summary found, starting at the sentence
// segment_id (ts and t0 are that sentence's); title: one line, 120 characters at most. Written by the
// summary job, replaced when the summary is written again, kept when it is edited by hand (§1, 028).
type ExtractSuggestion = { id: number; meeting_id: string; title: string; t0: number | null; t1: number | null;
  sentences: ExtractSentence[] };
// An extract the summary suggests for a moment behind a decision or an action (#1030): not an
// extract until the user keeps it (keep_extract_suggestion). title: what it is about, one line, 200
// characters at most; sentences as in Extract, never an aside or an echo.
type Request = { id: string; meeting_id: string | null; created_at: string;
  origin: "voice" | "text" | "hotkey" | "cli"; intent: "search" | "check" | "note" | "recap" | "cancel" | "stop" | "history";
  query: string; context_seconds: number | null; tier: "quick" | "search" | "summary";
  status: "queued" | "running" | "done" | "error" | "cancelled" | "refused";
  started_at: string | null; finished_at: string | null; error: string | null;
  summary: string | null; answer_md: string | null; tools_used: string[];
  project_id?: number | null /* history question about one project's meetings */;
  asked_about?: string | null /* asked from a phone about a meeting that is not here (`DeviceSyncElsewhere.meeting`); `meeting_id` is null then */ };
type Report = { meeting_id: string; markdown: string; generated_at: string; provider: string | null;
  model: string | null; correlated: boolean; version: number;
  edited: boolean /* written by hand (edit_report), not by the agent */;
  correlation_stale?: boolean /* true when correlation ran with `khairan` ticked and a public note turned confidential or was deleted since (#1191) */ };
type ReportVersion = { version: number; generated_at: string; correlated: boolean; edited: boolean };
type ReportRef = { id: number; kind: string; ref: string; title: string | null; url: string | null;
  verified: boolean; note: string | null };
type Decision = { id: number; meeting_id: string; text: string; created_at: string;
  replaced_in?: string | null /* meeting whose decision replaced this one */; replaced_by?: string | null;
  meeting_title?: string | null /* its meeting's title, from list_decisions only */;
  source?: ItemSource /* the sentences its summary names; absent when none */ };
// Transcript sentences a decision or an action comes from (#1099): `segment_ids` in transcript order,
// never an aside, an echo or a deleted sentence; `t0` the earliest start, `t1` the latest end (else start).
type ItemSource = { segment_ids: number[]; t0: number | null; t1: number | null };
type Action = { id: number; meeting_id: string; owner: string | null; text: string; due: string | null;
  status: "open" | "done"; meeting_title?: string | null; meeting_started_at?: string;
  owner_display_name?: string /* listed actions: name given to the owner's speaker label in its meeting */;
  check?: ActionCheck; source?: ItemSource;
  said_done?: ActionSaidDone /* an open action that a later meeting says is done, not answered yet (#1664) */;
  ask_again?: boolean /* `list_actions` only: open, no due date, and not a word of it for 30 days */ };
// The latest meeting of the project that speaks of an open action, when it says that it is done: a
// suggestion, never applied by itself. `quote`: its sentences as they are in the transcript now (never an
// aside or an echo). Given to the app's interface only: never by `khairan mcp`, an export, a `.khairan`
// file nor a prompt.
type ActionSaidDone = { meeting_id: string; meeting_title: string | null; meeting_started_at: string;
  quote: string; source: ItemSource };
// Agent check of an action (`check_project_actions`): a suggestion, never applied by itself.
type ActionCheck = { status: "done" | "in_progress" | "not_started" | "unknown"; evidence: string;
  url: string | null; checked_at: string;
  stale?: boolean /* true when the check ran with `khairan` ticked and a public note turned confidential or was deleted since (#1191) */ };
// A meeting's summary in other languages (#1028). `source_language`: the summary's own, when known
// (not offered). `list`: the translations written, without their text (`report_translation`), by
// language; `outdated`: the summary changed since. `job`: the translation being written (no `error`)
// or the last one that failed. `unavailable`: why none can be asked, in the settings' language.
type ReportTranslation = { language: string; agent: string; created_at: string; outdated: boolean };
type TranslationJob = { language: string; error?: string; quota_agent?: string; quota_until?: string;
  waiting_local?: boolean };
type ReportTranslations = { source_language?: string; list: ReportTranslation[]; job?: TranslationJob;
  unavailable?: string };
// A meeting's transcript in other languages (#1028, D-026). `total`: the sentences a translation
// covers (neither aside nor echo). `list`: the languages with at least one, without their text
// (`transcript_translation`); `done`: how many of the `total` are written. `job` and `unavailable`
// as above. The plan counts what would be sent now: only the sentences still missing.
type TranscriptTranslation = { language: string; done: number; agent: string; created_at: string };
type TranscriptTranslations = { total: number; list: TranscriptTranslation[]; job?: TranslationJob;
  unavailable?: string };
type TranslatedSentence = { segment_id: number; text: string };
type TranscriptTranslationPlan = { sentences: number; requests: number; agent: string };
type Draft = { id: number; kind: string; target: string | null; body: string; created_at: string };
type MeetingDetail = { meeting: Meeting; speakers: Speaker[]; notes: Note[]; requests: Request[];
  report: Report | null; report_versions: ReportVersion[]; refs: ReportRef[];
  corrected_report?: string /* the current summary as read outside its editor (exports, copies, `.khairan` files,
    `khairan mcp`, prompts, search) when corrected decisions or actions make it differ from `report.markdown`:
    their sections are written from the rows (#1290). Never given by `khairan mcp`'s `get_meeting` */;
  decisions: Decision[]; actions: Action[]; drafts: Draft[];
  translations?: ReportTranslations /* the app only, absent without a summary */;
  transcript_translations?: TranscriptTranslations /* the app only, absent during the meeting and
    without a sentence */;
  import?: MeetingImport | null /* imported from a `.khairan` file; absent for the user's own meetings */;
  origin?: MeetingOrigin | null /* imported from another tool's file (`import_transcript`); absent otherwise */;
  tags?: string[] /* as in MeetingSummary */;
  people?: PersonRef[] /* the people of the meeting (#1035), links to their page, in reading order (named as on their page); absent when none. Given to the app only, never by `khairan mcp` */;
  point_states?: NotePoint[] /* what is kept about its points to raise (#1098); absent when nothing is. Given to the app only, as `people` */;
  actions_said_done?: Action[] /* the open actions of the project's earlier meetings that this one says are done (#1664), each with its `said_done`; absent when none. Given to the app only, as `people` */ };
type NotePoint = { note_id: number; state: "covered" | "not_covered" | "unverified" | null; by: "summary" | "user" | null;
  at_s: number | null; segment_id: number | null /* the sentence said at `at_s` now */; carried: CarriedTo | null };
type CarriedTo = { meeting_id: string; title: string | null; started_at: string | null /* null once deleted or in the trash */ };
type CarriedPoint = { note_id: number; copy_id: number; detail_ids: number[] /* the lines added under it */ };
type MeetingImport = { from: string | null /* sender's name, when the file gives one */; imported_at: string;
  exported_at: string /* when the file was written (its revision), RFC 3339 UTC */ };
type MeetingOrigin = { kind: "file" | "granola"; name: string /* the file's name */; imported_at: string };
// What a `.khairan` file holds, of either kind (`inspect_meeting_file`): nothing is written.
type SharePreview = { kind: "meeting" | "project"; sender: string | null; exported_at: string; transcript: boolean;
  meetings: { share_id: string; title: string; started_at: string; ended_at: string | null;
              segments: number; decisions: number; actions: number; refs: number /* the summary's links */;
              existing: ExistingMeeting | null /* the local meeting it already is */ }[];
  existing: ExistingMeeting | null /* a meeting file: the local meeting it already is; always null for a project file */;
  project: { share_id: string; name: string;
             existing: { project_id: number; name: string; archived: boolean } | null /* the local project that has its share id */ } | null /* a project file only */;
  merge_candidates: MergeCandidate[] /* a meeting file not here yet: the user's meetings at the same time, where it may be merged; [] otherwise */ };
type ExistingMeeting = { meeting_id: string; newer: boolean /* a newer export of a meeting imported (or merged) before */;
  from: string | null /* sender named by the file it was imported (or merged) from (informative only); null for the user's own meeting */;
  merged: boolean /* the file was merged into this meeting: an update merges its new content */ };
type ImportOutcome = { meeting_id: string; status: "created" | "existing" | "updated" };
// A meeting of the user's that took place while the file's meeting did (neither planned nor live), the longest overlap first, at most 5.
type MergeCandidate = { meeting_id: string; title: string | null; started_at: string; ended_at: string | null;
  overlap_seconds: number /* whole seconds both lasted at the same time, more than 0 */; confidential: boolean };
// A meeting file merged into one of the user's meetings (`merge_meeting_file`).
type MergeOutcome = { meeting_id: string /* the meeting merged into */; sentences_added: number;
  sentences_skipped_as_duplicates: number /* the file's sentences it already had: its own kept */;
  actions_added: number; decisions_added: number; refs_added: number;
  summary_queued: boolean /* a new summary is queued, as « Régénérer » queues one */ };
// A project's `.khairan` file: the meetings left out of it (named before it is written), and the import of one.
type LeftOutMeeting = { meeting_id: string; title: string | null; started_at: string; reason: "confidential" | "live" };
type ProjectFilePreview = { meetings: number /* in the file */; left_out: LeftOutMeeting[] };
type ProjectFileExport = { data: string /* the file, in base64 */; left_out: LeftOutMeeting[] };
type ProjectImportOutcome = { project_id: number; project_created: boolean; meetings: ImportOutcome[] /* each meeting of the file, in its order */ };
// Several meetings (Id = string) or projects (Id = number) deleted at once, or what would be (preview).
type BulkOutcome<Id> = { deleted: Id[] /* in the order given, each id once */;
  skipped: BulkSkipped<Id>[] /* left out, in the order given: never deleted, never silent */;
  meetings?: number /* projects only: meetings of the deleted projects (planned ones included), deleted with them or detached */ };
type BulkSkipped<Id> = { id: Id; title: string | null /* meeting title or project name; null when none or not found */;
  reason: "live" /* a meeting being listened to; a project with one, when its meetings would be deleted */
    | "planned" /* a meeting that has not taken place yet */ | "not_found" | "failed" /* its deletion failed: cause in khairan.log */ };
// A `.khairan` file read from a path (`open_meeting_file`): imported as previewed.
type OpenedMeetingFile = { data: string /* the file as read, in base64: what `import_meeting_file` takes */; preview: SharePreview };
// Several meetings, or several projects, shared at once: a `.zip` of `.khairan` files ("`.khairan` files", Archives).
type SelectionLeftOut = { id: string | number /* the meeting's id, or the project's */;
  title: string | null /* meeting title or project name; null when none or not found */;
  reason: "confidential" | "planned" | "live" | "not_found" };
type SelectionShare = { files: number /* `.khairan` files in the archive: one per meeting, or per project */;
  left_out: SelectionLeftOut[] /* selected items left out, in the order given: never shared, never silent */;
  meetings_left_out: LeftOutMeeting[] /* projects only: their meetings left out of their files */ };
type SelectionArchive = SelectionShare & { data: string /* the archive, in base64 */; name: string /* proposed file name */ };
type SavedSelectionArchive = SelectionShare & { path: string };
// What an archive of `.khairan` files holds (`inspect_archive`) and what its import did (`import_archive`), file by file, in its order.
type ArchivePreview = { files: { name: string /* its file name in the archive */;
  preview: SharePreview | null /* as `inspect_meeting_file` says it, without merge candidates; null when it cannot be read */;
  error: string | null /* why it cannot be read */ }[] };
type ArchiveImportOutcome = { files: { name: string; meeting: ImportOutcome | null /* a meeting file */;
  project: ProjectImportOutcome | null /* a project file */;
  error: string | null /* not imported (unreadable, or its import failed): nothing of it written */ }[] };
type SearchHit = { meeting_id: string; title: string | null; started_at: string;
  kind: "title" | "segment" | "report" | "note" | "extract" | "memo" | "memo_file"; snippet: string /* the title, for a "title" hit */; ts: string | null;
  segment_id: number | null /* the sentence a "segment" hit comes from (`?tab=transcript&segment=<id>` opens at it), or an "extract" hit's first sentence; null for a report */;
  extract_id?: number | null /* the extract an "extract" hit is; absent for the other kinds */;
  memo_id?: number | null /* the note a "memo" hit is, whose `meeting_id` is "" (not null), or the note of a "memo_file" hit's file; absent for the other kinds */;
  file_id?: number | null /* the attached file a "memo_file" hit is; absent for the other kinds */;
  file_name?: string | null /* that file's name */ };
type LiveState = { state: "idle" | "listening" | "paused" | "processing";
  /* processing: listening is stopped and the core is still saving the sidecar's last sentences
     (from `stop_meeting` until the sidecar drains, a few seconds at most); `meeting` is still
     set, and live commands (a new `start_meeting`, pause, aside, mute) wait until the state is
     `idle`. The summary that follows is reported by `Meeting.status`, not here. */
  meeting: Meeting | null /* told again as soon as its title (typed, or the call's), its project or `confidential` changes */;
  levels: { me: number; them: number }; aside: boolean;
  mic_muted: boolean;       /* mic muted in Sténo (`set_mic_muted`): nothing you say is transcribed */
  sidecar: "running" | "starting" | "stopped" | "missing" | "error"; last_error: string | null;
  /* missing: the program that listens is not there; error: the system does not open it, or it has stopped. In the first two
     cases `last_error` says what to do, in the user's language, a notification says it once, and the program is looked for
     again, at most a minute apart */
  capture_notice: string | null /* what else is transcribed when the system does not hand over the sound of the
     call's app alone (`output_captured`, §2), or that only the microphone is for now (`no_app_sound`), or nobody until the
     live model is downloaded (`model_missing`): nothing failed */;
  pending_requests: number;
  call: { active: boolean; app: string | null; app_name: string | null; title: string | null };
  /* the call the meeting started from has ended and listening goes on (#1291): the message is shown
     on the Live screen and the island until the user stops, closes it, or the call comes back */
  call_ended: boolean;
  keep_audio: boolean /* the meeting being listened to keeps its audio once it ends (D-004): shown while on */;
  /* the four below: recorder inside the app only (a phone, §2), always null on a computer */
  recorded_s: number | null /* seconds of sound recorded so far, pauses left out: the time shown, and the time of a note */;
  interrupted: { reason: "call" | "app" | "microphone"; at_s: number } | null /* paused by something else than the
     user, at this second of the recording; `resume_meeting` only, on the user's tap */;
  space_left_s: number | null /* seconds of sound the phone has room for, when little is left */;
  writing: { meeting_id: string; speakers: boolean; done_s: number; total_s: number } | null /* text of a stopped meeting being written; `speakers`: the text is there, who speaks is being told apart */ };
type CalendarSource = { id: string;
  kind: "address" | "file" | "refused" | "list" /* Linux: calendars.txt itself, when it cannot be read */;
  label: string | null /* the computer's name of an address, the file's name; null when neither is sure (§9), even for an entry added in Settings */;
  name: string | null /* the calendar's own name, once read */;
  state: "ok" | "unreadable" | "unreachable" | "pending" | "refused" | null /* null: the sidecar has not said */;
  by_hand: boolean /* Linux: in the user's own calendars.txt only; `remove_calendar_source` leaves it */ };
type AgentInfo = { id: string; name: string; support: "supported" | "experimental" | "generic";
  installed: boolean; version: string | null; error: string | null;
  capabilities: { resume_session: boolean; stream_json: boolean; read_only_files: boolean;
                  tool_deny_list: boolean; extra_dirs: boolean;
                  reads_any_file: boolean;    /* true: the UI warns where the agent is chosen (D-002) */
                  may_write_files: boolean }; /* true: the UI warns where the agent is chosen (D-008) */
  efforts: string[];        /* reasoning levels the CLI accepts (e.g. low…max); empty = not adjustable */
  lists_models: boolean };  /* true: `list_models` asks the CLI; false: suggestions + free input */
type ModelInfo = { id: string; name: string; note: string | null };
type AudioDevice = { id: string; name: string; default: boolean;
  transport: "builtin" | "usb" | "bluetooth" | "virtual" | "aggregate" | "other" };
type Connector = { id: number; provider: string; name: string; status: string; detected_at: string;
  use_live: boolean; use_correlation: boolean; write_blockable: boolean };
  /* status: "connected" | "needs_auth" | "pending" | "failed" | "configured" | "absent" | "unknown";
     the UI shows a translated label, and "Unknown (token)" for any other value */
type Repo = { id: number; label: string; path: string; use_live: boolean; use_correlation: boolean;
  exclude_globs: string };
type WakeCheck = { warnings: string[]; errors: string[]; syllables: number;
  history_count: number; meetings_scanned: number };
type VariantCheck = { accepted: string[]; rejected: { variant: string; reason: string }[] };
type WakeDetect = { detected: boolean; intent: string | null; query: string | null };
type DoctorItem = { name: string; status: "ok" | "warn" | "error"; message: string; fix: string | null };
type Project = { id: number; name: string; context: string /* base context, free text */;
  template: string | null /* report format, null = the settings' default */; archived: boolean;
  created_at: string; updated_at: string | null;
  language: string | null /* spoken language of its meetings (ISO 639-1), null = the settings' */;
  repo_ids: number[] | null; connectors: string[] | null /* among those checked in Settings, null = all */;
  correlation: "off" | "on_demand" | "auto" | null /* null = the meeting's */; confidential: boolean;
  retention_days: number | null /* transcript retention, never longer than the settings' */;
  agent: { search: TierChoice; summary: TierChoice; quick: TierChoice } | null /* per use, blank = the settings' */ };
type ProjectSummary = Project & { meeting_count: number /* planned ones excluded */; open_actions: number;
  last_meeting_at: string | null; next_meeting_at: string | null /* next planned meeting */ };
type ProjectFile = { id: number; project_id: number; name: string; kind: string; size: number; chars: number;
  truncated: boolean; added_at: string };
type ProjectDetail = Project & { files: ProjectFile[]; doc_chars: number;
  doc_limit: number /* characters of documents sent with each report; beyond, the last ones are left out */;
  status?: ProjectStatus | null /* absent until the user first asks for it */;
  series?: { series: string; title: string }[] /* calendar series whose occurrences join it */;
  status_job?: ProjectJob | null /* last `project_status` job while it waits or runs, or when it failed */;
  check_job?: ProjectJob | null /* last `check_actions` job, the same way */ };
// A project's job, shown until a run of it ends well or is cancelled (then `null`). The core emits
// `steno://meetings` each time a run of it ends, whatever the outcome, once the job is recorded.
type ProjectJob = { state: "pending" | "running" | "error";
  error: string | null /* why it failed, or why it waits (agent out of quota), in the user's language */;
  finished_at: string | null /* when it failed */ };
type ProjectBrief = { last_meeting: { id: string; title: string | null; started_at: string } | null;
  decisions: Decision[] /* standing ones */; questions: string /* markdown, "" when it only says there are none */; actions: Action[];
  same_invitees?: boolean /* `meeting_brief`: `last_meeting` was found by its invited people; absent otherwise */ };
type ProjectStatus = { markdown: string; updated_at: string;
  context_proposal: string | null /* base context suggested by the agent, applied only if accepted */;
  stale: boolean /* a summary of the project is not in it */ };
type ProjectSuggestion = { key: string; name: string; project_id: number | null;
  meetings: { id: string; title: string | null; started_at: string }[] /* newest first */ };
type ProjectReport = { meeting_id: string; title: string | null; started_at: string; version: number;
  generated_at: string; markdown: string };
type Settings = /* section 4 */;

// The checkboxes written in notes (`list_note_boxes`, #1324).
type NoteBox = { line: number; text: string; find: string; done: boolean }   // `text`: plain text; `find`: its start as typed
type NoteBoxes = { id: number; title: string; first_line: string; created_at: string; updated_at: string; revision: number; boxes: NoteBox[]; more: number }
type NoteBoxesPage = { notes: NoteBoxes[]; next: MemoCursor | null; confidential_left_out: boolean }
```

```ts
type AgentCapabilities = { local_only: boolean /* the local AI is the main engine */;
  agent_features: boolean /* questions, correlation, action checks, project status, format suggestion, meeting preparation */;
  local_summary: boolean /* the summaries are written by the local AI */,
  confidential_summary: boolean /* a confidential meeting gets a summary written by the local AI
    (D-001): `privacy.confidential_local_summary` on and a local model ready */;
  local_ready: boolean /* a local model and `khairan-llm` are ready on this computer (confidential note rewrites, #1084) */ };
type LocalModelEntry = { id: string; name: string; size_class: "fast" | "balanced" | "best"; file: string; url: string;
  sha256: string; size: number /* bytes */; license: string; author: string; languages: string[]; params_b: number;
  min_ram_gb: number; n_ctx: number; quality: { score: number; passed: boolean; minutes: number | null; measured_on: string } | null;
  installed: boolean; verdict: "ok" | "slow" | "insufficient" /* on this machine */; minutes_per_meeting: number | null };
type LocalDownload = { model: string; received: number; total: number;
  state: "downloading" | "verifying" | "done" | "failed" | "cancelled"; error: string | null };
type LocalModelStatus = { active: string; recommended: string | null /* advised for this machine: among the models it can run and that did not fail the test, the best score first, then the default, then the best; null: none runs */; models: LocalModelEntry[] /* a model that failed the test only when it is downloaded */; helper: boolean /* khairan-llm found */;
  machine: { ram_gb: number | null; cores: number; apple_silicon: boolean; cpu_supported: boolean };
  download: LocalDownload | null };
// An audio or video file before its import (`inspect_recording`): only its name, size, dates and the header that dates the recording
// are read.
type RecordingPreview = { path: string /* absolute, links resolved */; file_name: string; size: number;
  title: string /* from the file name */; started_at: string | null /* the recording's own date, else the file's creation date, local time */ };
// A transcript file before its import (`inspect_transcript`): read and parsed, nothing written.
type TranscriptPreview = { path: string /* absolute, links resolved */; file_name: string; size: number;
  format: "vtt" | "srt" | "txt" | "md"; title: string /* the file's, else from its name */;
  started_at: string | null /* the file's date, else its creation date, local time */;
  sentences: number /* 0: notes only */; speakers: string[] /* names, in order of first appearance, 20 at most */;
  notes: boolean /* Markdown notes */; timed: boolean; duration: number /* seconds, estimated when untimed */;
  existing: string | null /* the meeting already imported from a file giving the same id */ };
// What `import_transcript` made, or found.
type TranscriptImported = { meeting_id: string; created: boolean /* false: already imported, nothing written */ };
// A folder of transcripts or a Granola export before its import (`inspect_transcript_batch`): read, nothing written.
type TranscriptBatchPreview = { path: string /* absolute, links resolved */; name: string;
  source: "folder" | "granola_csv"; items: TranscriptBatchItem[] /* by path in a folder, by row in a CSV */;
  truncated: boolean /* files or rows left out past 2,000 files or 5,000 rows */ };
type TranscriptBatchItem = { key: string /* its path in the folder (`/` between folders), or `row-N` (N: its row, the header being row 1) */;
  title: string; started_at: string | null /* local time */; sentences: number; notes: boolean;
  participants: number; granola: boolean /* a CSV row, or a file giving a Granola id */;
  existing: string | null /* the meeting already imported from it */;
  error: string | null /* why it cannot be imported, in the interface's language; the counts are 0 then */ };
// What `import_transcript_batch` did.
type TranscriptBatchOutcome = { created: string[] /* meetings created, in order */; existing: number /* already imported, left as they were */;
  failed: { key: string; title: string; error: string /* in the interface's language */ }[] };
// Preview of notes to import from a file, folder or `.zip` archive (`inspect_memo_import`, #1096): read, nothing written.
type MemoImportPreview = { path: string /* absolute, links resolved */; name: string;
  source: "file" | "folder" | "zip"; items: MemoImportItem[] /* sorted by key */;
  truncated: boolean /* files or folders left out past traversal limits (5,000 notes) */;
  new_count: number; existing_count: number; error_count: number;
  links_converted: number; unresolved_links: number; attachments: number };
type MemoImportItem = { key: string /* relative POSIX path in folder/zip, or file name */;
  title: string; created_at: string | null /* RFC 3339 */; updated_at: string | null /* RFC 3339 */;
  tags: string[]; links: number; unresolved_links: number; attachments: number;
  existing: number | null /* existing memo id for the same (source_path, content_sha256) */;
  error: string | null /* why it cannot be imported, in the interface's language */ };
type MemoImportFailure = { key: string; title: string; error: string /* in the interface's language */ };
// What `import_memos` did (#1096).
type MemoImportOutcome = { created: number[] /* memo ids created, in order */; existing: number;
  attachments: number; links_converted: number; failed: MemoImportFailure[] };
// The recording import in progress, or the last one since the app started (`import_recording`).
type RecordingImport = { id: string; file_name: string; title: string;
  state: "running" | "done" | "failed" | "cancelled";
  stage: "starting" | "decode" | "transcribe" | "diarize" | "saving";
  done: number; total: number /* seconds of the file in this stage; total 0 while unknown */;
  sentences: number; confidential: boolean;
  meeting_id: string | null /* done */; error: string | null /* failed, in the settings' language */;
  cancelled_by: "listening" | null /* cancelled because listening started; null: by the user */ };
```

### Commands

| Command | Arguments | Returns |
|---|---|---|
| `live_state` | — | `LiveState` |
| `start_meeting` | `title?: string, inPerson?: boolean, projectId?: number` (`projectId`: the meeting goes in that project; refused for an archived project; without a title: the current call's title if there is one; the sound captured is that app's. `inPerson`: in-person meeting, the Mac's microphone only, `call_app = "room"`, sentences labelled « Salle » ("Room"), then speakers identified at the end of the meeting from `me.wav`. A stand-alone dictation still recording is stopped first, its words transcribed into its note as with `stop_dictation`, so the meeting never records them). Refused, with what to do, when the program that listens is not there or when the system does not open it, after one more try: the meeting would hear nothing. So are `start_planned`, `resume_stopped_meeting`, `start_dictation` and `wake_test_record` | `Meeting` |
| `stop_meeting` | — | `null` (once the meeting is ended: `LiveState.state` goes `processing` while the sidecar drains, then `idle`) |
| `dismiss_call_end_notice` | — | `null`: closes the « L’appel est terminé » message (`LiveState.call_ended` false) without stopping listening; its notification's button still works. Also allowed from `island` (#1291) |
| `set_aside` | `on: boolean` (no effect outside a meeting; a meeting always starts out of aside) | `null` |
| `set_live_confidential` | `on: boolean` | `null` |
| `set_live_language` | `language: string \| null` | `null`: the language the text of the meeting being recorded is written in, else that of the next one only; `null`: its project's, else the settings'. What is not a language code (two or three lowercase letters) is refused: which languages can be written is the phone's to say (`text_languages`). Changed during a meeting, the whole text is written again from the sound at its end (a part whose sound is gone keeps what was written) |
| `dictation_state` | — | `DictationStatus` (#1083): current or last voice dictation state (`idle \| recording \| transcribing \| done \| empty \| error`). Also allowed from `island` (with `text` stripped to `null` for non-main windows) |
| `start_dictation` | `memoId?: number, hold?: boolean` (`memoId`: target an open note for cursor insertion instead of creating a new note; `hold`: releasing in under 400 ms cancels silently) | `DictationStatus`. Refused during an in-person meeting (« Dictée indisponible pendant une réunion en personne »), when a dictation is already active, for an unknown `memoId`, or when the audio sidecar is absent |
| `stop_dictation` | — | `null` (stops recording and starts transcription, or cancels silently when `hold` was released in under 400 ms; auto-stopped after 10 minutes). A transcription still running 15 minutes after it started (two hours when it waits for the first download of the live model, see `model_missing`) is cancelled and ends in `error` (« La transcription de la dictée n'a pas abouti à temps : dictée annulée. ») |
| `cancel_dictation` | — | `null` (cancels the active dictation, recording or transcribing, without saving or inserting text) |
| `hand_over_dictation` | `id: string` | `null`. Sent by the note editor that started dictation `id` (with `memoId`) when it closes before inserting the text: the core appends the text as a new paragraph at the end of the note itself (on the note's latest revision, never over a change made elsewhere; as a new dictated note if the note is gone), stops a dictation still recording first, and notifies the user (« Dictée ajoutée à la note »). A text already delivered on `steno://dictation` that the editor never inserted is appended at once. The `done` status then carries `text: null`, so no editor inserts it again. No effect for another id, a dictation without a target note, or a text already handed over |
| `ask` | `query: string, meetingId?: string` | `Request`. An order to publish something outside (« poste ça sur Slack ») is `refused` at once, without the agent; a question about it (« qui envoie le devis ? ») is not |
| `ask_history` | `query: string, projectId?: number` | `Request`. With `projectId`: only that project's meetings are searched, its base context and status are added, its agent answers (`Request.project_id`); refused for a confidential project |
| `cancel_request` | `id: string` | `null` |
| `recent_requests` | `limit: number, projectId?: number, before?: string` (`limit`: 1 to 200; `projectId`: the questions asked from that project and those of its meetings; `before`: the id of the last request of the previous page, to read the next, older one; an id that no longer exists gives an empty page) | `Request[]`, newest first (`created_at`, then insertion order), so pages never overlap. Never an aside, a request of a confidential meeting or of a meeting in the trash, or a question asked from a project that is confidential, even if it was answered before |
| `list_meetings` | `filter: { query?, from?, to?, correlated?: boolean, openActions?: boolean, planned?: boolean, projectId?: number, noProject?: boolean, tag?: string, limit?, offset? }` (`tag`: meetings with that tag, compared without case, a leading `#` and extra spaces ignored, empty: no filter; `planned: false`: leaves out the planned meetings, whatever their date, so the sidebar's « Récents » lists the meetings held and the live one; `planned: true`: only them; `noProject`: meetings without a project; ignored with `projectId`; `limit` defaults to 200, at most 5000) | `MeetingSummary[]`, newest first (`started_at`, then `id`, both descending), so pages asked with `offset` never overlap |
| `get_meeting` | `id` | `MeetingDetail` |
| `get_transcript` | `id, includePrivate: boolean` | `Segment[]` |
| `get_report_version` | `id, version: number` | `Report` |
| `edit_report` | `id: string, markdown: string` | `Report`: the summary's text as the user wrote it (at most 2 MiB, cleaned as a multi-line text; empty refused: « le compte rendu est vide »). It is a new version marked `edited`, from the current one's agent and correlation, next to the versions regeneration keeps; the same text adds nothing. No AI is asked, so a confidential meeting may be edited. Refused while the meeting is being listened to (`live`), and when it has no summary yet. Event `steno://report`; the automatic exports are queued again and, for a meeting of a project whose status is followed, the status is written again, as after a new summary. The decisions and actions are not changed: `update_action`, `update_decision` and `remove_action` correct them |
| `transcript_translation_plan` | `meetingId: string, language: string` | `TranscriptTranslationPlan` (#1028, D-026): the sentences of a finished meeting not yet written in `language` (the codes of `translate_report`), the requests they make (cut by the code that cuts the job's) and the id of the agent that would get them (`local` for the local AI). Nothing is sent. Refused with the reasons of `translate_transcript` |
| `translate_transcript` | `meetingId: string, language: string` | `null`: queues a `translate_transcript` job for the missing sentences (also how a partial translation goes on). Refused for an unknown language, while the meeting is being listened to, without a sentence, when all are already written, while a translation of this transcript is pending or running, and, for a confidential meeting or project, when the local AI cannot. Event `steno://meetings`, again after each request saved |
| `transcript_translation` | `meetingId: string, language: string` | `TranslatedSentence[]`: the sentences written in `language` |
| `cancel_transcript_translation` | `meetingId: string` | `null`: cancels the waiting or running translation and stops its run, and sets aside a failed one; the sentences already written stay |
| `delete_transcript_translation` | `meetingId: string, language: string` | `null`: removes that language's sentences and marks the database backups outdated |
| `translate_report` | `meetingId: string, language: string` | `null` (#1028): queues a `translate_report` job that writes the current summary (as read outside its editor) in `language`: `fr`, `en`, `es`, `de`, `it`, `pt` or `nl`; any other code is refused. The summary itself never changes. Written by the agent that writes this meeting's summaries (project settings included), without any tool, connector nor repository; for a confidential meeting or project, by the local AI only, refused with the reason when no local model is ready or when the local summary of confidential meetings is off (checked again when the job runs). Refused without a summary, in the summary's own language when known, and while a translation of this meeting is pending or running. Event `steno://meetings` |
| `report_translation` | `meetingId: string, language: string` | `string`: the Markdown of the stored translation (`MeetingDetail.translations` lists them without their text) |
| `cancel_report_translation` | `meetingId: string` | `null`: cancels the waiting or running translation and stops its run, and sets aside a failed one (`MeetingDetail.translations.job` is then absent); the translations already written stay |
| `delete_report_translation` | `meetingId: string, language: string` | `null`: removes that translation and marks the database backups outdated |
| `restore_report_version` | `id: string, version: number` | `Report`: makes an earlier version the current one again, as a copy added as the newest version with its text, agent, date, correlation and `edited` mark, so every version stays in the history; the same text as the current one adds nothing; `version introuvable` for an unknown number. Same refusals and effects as `edit_report` |
| `rename_meeting` | `id, title` | `null` (an empty title is refused; unknown meeting: "meeting not found") |
| `set_meeting_tags` | `id, tags: string[]` | `string[]`: the meeting's tags as saved (#1034), replacing its previous ones. Each tag on one line, white space collapsed, a leading `#` removed; empty ones and repeats (compared without case) left out; a tag already used on another meeting or a note takes the spelling it has there, unless that meeting or note is confidential (its spelling shows nowhere else). Refused: a tag of more than 40 characters, more than 30 tags, an unknown meeting. Emits `steno://meetings`; the meeting's note-vault export is written again (its `tags` header) |
| `tag_meetings` | `ids: string[], add?: string[], remove?: string[]` | `number`: meetings whose tags changed. Adds `add` to each meeting of `ids` and removes `remove` (compared without case; a tag in both is removed), the selection of the meetings list. `ids` as for [Bulk deletion ids](#bulk-deletion-ids) (unknown ones left out); tags as for `set_meeting_tags`. Refused as a whole, nothing changed, when a meeting would have more than 30 tags. Emits `steno://meetings`; the note-vault exports of the meetings changed are written again |
| `list_tags` | — | `TagCount[]`: every tag used on a meeting or a note (confidential ones included: the user's own list), in reading order (case, accents and punctuation aside), with its number of meetings and of notes: suggestions while typing, the tag filter of the meetings list, of the notes list and of the search |
| `list_memos` | `filter?: MemoFilter` | `Memo[]`: the notes outside meetings (#1081), most recently changed first, confidential ones included (the user's own list). `query` is searched in the title and the body (words, any characters accepted: a query with no word matches nothing); `projectId` and `noProject` keep one project's notes or those with none; `tag` is compared without case; `createdFrom` keeps the notes created at or after that instant, and one that is not an RFC 3339 date keeps no note (it is not refused here); `after`, `limit` and `offset` page the list: `limit` is 50 by default, between 1 and 200 (it was unlimited, every body of every note at once: #1147). **Deprecated**: no screen uses it since #1111; the interface lists notes with `list_memo_summaries`, which reads no body, and reads a note's body with `get_memo`. It keeps working (internal API, §5) and may be removed in a later version |
| `list_memo_summaries` | `filter?: MemoFilter` | `MemoPage`: one page of the notes outside meetings as `MemoSummary` (no body, #1111), confidential ones included (the user's own list). Most recently changed first (the instant of `updated_at`, not its text, then `id`, both descending), `limit` of them: 50 by default, between 1 and 200. `next` is the `after` of the next page (keyset paging: a note never shows twice nor is skipped across pages, even when several share one `updated_at`), `null` on the last page; `offset` still applies. With `query` and `ranked`: the 200 best matches at most, best first, `next` `null`; `limit`, `after` and `offset` are not used. `total` counts every note the filter keeps (paging and `ranked` aside). Same filters as `list_memos`, but a `createdFrom` that is not an RFC 3339 date is refused as an invalid argument (« argument « createdFrom » invalide : date RFC 3339 attendue ») |
| `get_memo` | `id: number` | `Memo`; unknown id: « note introuvable » ("note not found") |
| `export_memo` | `id: number` | `string`: the note as Markdown, in the interface language: `# <title>` (the title, else the first non-empty line of the body, else « Note du 15/12/2026 10:42 » / "Note of 2026-12-15 10:42"), then a line `Projet : <name> · #tag #tag` / `Project: <name> · #tag` with what the note has (none: no line), a blank line, and the body with its references (`steno:` links, [Note references](#note-references)) read as text: a found target as its current title (an embedded extract `![…](steno:extract/<id>)` as a Markdown quote block of its sentences `> Speaker : text` followed by the meeting and date, or an italic notice when retention removed the transcript, #1093), a person as the label typed, a target gone as its label followed by « (supprimé) » / "(deleted)", and a confidential target of a public note as its label (never its title or sentences); no reference's address is left (a `steno:` address typed outside a reference stays as typed). A reference to one of the note's attached files (`steno:file/<id>`) reads as its label (its name when the label is empty); one to another note's file, or to a file gone, as its label followed by « (supprimé) » / "(deleted)"; one still on another of the user's devices ([§10](#10-sync-between-the-users-devices)), « (pas encore arrivé) » / "(not here yet)", and anything else that is there only, as its label. A confidential note is exported like any other (the user's own action). The box of an item that starts with an action says its status ([Action boxes](#action-boxes)); unknown id: « note introuvable » |
| `render_memo_copy` | `id: number, body: string` | `string` (#1175): `body` (the text on screen, at most 1,048,576 bytes) with its references read as `export_memo` reads them in note `id`, for a formatted copy or a print: the same titles, « (supprimé) », extract quote blocks, [action boxes](#action-boxes) and confidential rule. Differences: each piece written is escaped for Markdown (every ASCII punctuation mark), so that a title or a sentence shows as written; a reference to one of the note's own files stays as it is; no title or header line is added. Reads only; unknown id: « note introuvable » |
| `create_memo` | `title?: string, body?: string, projectId?: number, folderId?: number, confidential?: boolean, writeId?: number` | `Memo` (source `typed`). `folderId` (#1221): the note is created in that folder and its project (a `projectId` given too must be the folder's: « ce dossier n'est pas dans ce projet »; an unknown folder: « dossier introuvable »). `writeId`, any integer the caller picks, comes back as `write_id` in the `steno://memos` this call emits for the new note (as for `update_memo`: the editor that created it tells its own write from others'). The title is cleaned to one line and refused over 500 characters; the body is refused over 1,048,576 bytes; both empty once trimmed is refused (« la note est vide »: a new note left without typing leaves nothing behind). An unknown or archived project is refused as for a meeting; a note in a confidential project is confidential, and so is a note whose body cites confidential content (a confidential meeting, project or note, or an extract, action or decision of a confidential meeting; never a person): see `034`. Emits `steno://memos` (`body`, with its summary), then once more without `id` when a confidential note made the notes already citing its id confidential |
| `update_memo` | `id: number, title?: string, body?: string, projectId?: number \| null, clearProject?: boolean, confidential?: boolean, baseRevision?: number, writeId?: number, replacing?: MemoVersionReason` | `MemoSummary`: the note as stored now, without its body (the editor has it), its `revision` raised by one when something changed. `baseRevision` (#1152): the note's `revision` the change was made on; when it is not the stored one (the note changed since, elsewhere), nothing is written, no event is sent, and the call fails with the code `memo_conflict` (« cette note a été modifiée ailleurs », HTTP 409). Without it the change is written whatever the revision (the CLI, older clients). The note editor sends it with every save of the text; a refused save is made again on the stored revision when the stored title and body are still the ones it was based on (only the tags, the project or the confidentiality moved), and otherwise asks the user which version to keep. `writeId`, any integer the caller picks, comes back as `write_id` in the `steno://memos` this call emits for the note (its own write, told from others'). `replacing` (#1168): what the new `body` is when the user did not type it (`ai`: a proposal accepted; `restore`: an earlier version; `conflict`: the user's text written over the one saved elsewhere), so that the text it replaces is always kept as a version; absent, `edit` (`052`). A field left out stays as it is; `projectId: null` takes the note out of its project over HTTP. The Tauri app cannot tell an absent `projectId` from `null`, so `clearProject: true` takes the note out of its project too, on both backends (the interface sends it together with `projectId: null`). All or nothing, same checks as `create_memo` (a note may be emptied); making a note public while its project is confidential is refused (« le projet de cette note est confidentiel »), and moving a confidential note to another project or to none keeps it confidential. The body is written first, then the project, then confidentiality: one call may drop the last confidential reference and make the note public. A body citing confidential content makes the note confidential (rules of `create_memo`), and so are the notes that cite it, in turn; a note never becomes public on its own. Making a note public first rechecks its references against their targets of now (a meeting made public again no longer counts; a deleted one counts as it was last seen; a note citing itself never counts), then is refused while one is confidential: « cette note cite du contenu confidentiel : « Point budget », « … » » (the labels as typed, in text order, without repeats, each cut to 80 characters, at most 5 then `, …`; an empty label is replaced by the target's current title, and a reference with neither adds the `, …` (or only `…`), never its address; the project rule is checked first). `updated_at` moves only when the note changed; `steno://memos` is emitted when it changed (`change` `body` when the body changed, `meta` otherwise, with its summary), then once more without `id` when the change made another note confidential. A meeting or project privacy change that makes citing notes confidential emits `steno://memos` too, without `id` |
| `delete_memo` | `id: number` | `MemoDeletion`: moves the note to the 30-day trash (`trashed: true`) (#1169, D-018), cancelling its jobs, dropping waiting AI proposals and raising `notes_rev` if public and non-empty (a blank note with no attachments and no earlier version (`052`) is removed immediately and outdates backups: `trashed: false`, nothing to restore); unknown id: « note introuvable ». Hides the note from all normal readers and `khairan mcp`; references to it resolve as `deleted` until restored. Emits `steno://memos` (`deleted`) |
| `delete_memos` | `ids: number[]` | `MemosDeletion` (#1242): each note trashed as by `delete_memo` (blank ones removed outright, confidential ones alike: jobs removed, waiting AI proposals dropped, `notes_rev` raised once when one of them was public and non-empty, backups outdated when a blank one was removed), all in one transaction; unknown and already-trashed ids are left out (`not_found`), never an error. One `steno://memos` (several notes) at the end, when something was deleted. `ids`: [Bulk deletion ids](#bulk-deletion-ids) (§9), positive whole numbers, refused as a whole before anything is deleted |
| `list_trashed_memos` | `limit?: number, offset?: number` | `MemoTrashPage` (#1169): notes in the 30-day trash (most recently deleted first, 50 by default, 200 at most), each with `deleted_at`, and the total count |
| `restore_memo` | `id: number` | `Memo` (#1169): restores a trashed note with its text, tags, project, confidentiality, pin, links and attachments intact. Emits `steno://memos` (`many`) |
| `permanently_delete_memo` | `id: number` | `null` (#1169): permanently removes a trashed note, releases its unreferenced attachment files on disk, and marks backups outdated (replaced within a minute). Emits `steno://memos` (`deleted`) |
| `empty_memo_trash` | — | `number` (#1169): permanently removes every note in the trash, releases their unreferenced attachment files on disk, marks backups outdated, and returns how many notes were removed. Emits `steno://memos` (`many`) |
| `list_memo_files` | `memoId: number` | `MemoFile[]`: the note's attachments (#1095), in the order they were added; unknown note: « note introuvable » |
| `list_awaited_files` | `memoId: number` | `AwaitedFile[]`: the note's attachments another of the user's devices holds and whose content is not here yet (§10), in the order they were added; empty when the sync is off; unknown note: « note introuvable » |
| `add_memo_file` | `memoId: number, name: string, dataBase64: string` (content in base64, 20 MB max) | `MemoFile`: the file stored in `files/` under its SHA-256 (once per content), its text extracted as `add_context_file` does (an image or a format Sténo does not read: no text, never an error). Only a note that exists (a new note gets an id with its first character). Refused: « note introuvable », a name [Note attachments](#note-attachments) (§9) refuses, content that is not base64 or over 20 MB (« « <name> » dépasse 20 Mo »). Decoded, hashed, extracted and written off the database connection. Emits `steno://memos` (`meta`) |
| `add_memo_file_path` | `memoId: number, path: string` | `MemoFile`, as `add_memo_file`, from a file dropped on the note (Tauri gives its path; app only, `null` under `khairan serve`). The path: [Note attachments](#note-attachments) (§9) |
| `delete_memo_file` | `id: number` | `null`; the file is removed from `files/` at once when no other attachment has the same content, and the backups are marked outdated (its text is in them: replaced within a minute, as for `delete_memo`); unknown id: « pièce jointe introuvable ». Emits `steno://memos` (`meta`) |
| `save_memo_file` | `id: number` | `string \| null` (app: "Save as…" window named after the attachment, then a copy written by the core; the path, or null if cancelled or outside the app). The path is the one the user picks in that window, never one the interface gives |
| `open_memo_file` | `id: number` | `null` (app only: a temporary copy, in a new folder of the cache readable by the user only (0700, file 0600), under the attachment's name made safe ([Note attachments](#note-attachments)), opened in the system's default app from Rust; removed when the app quits, or by the maintenance pass an hour later). Only documents and media open (`inbound::file_name::openable`: PDF, images, text, office documents, audio, video); any other file (programs, scripts, `.app`, `.command`, `.desktop`, `.exe`, `.sh`, web pages, SVG, archives, documents with macros) is refused: « ce type de fichier ne s'ouvre pas depuis Sténo : enregistrez-le pour l'ouvrir » |
| `save_memo_archive` | `id: number` | `string \| null` (app: "Save as…" window, default name `<title>.zip`, then a `.zip` written by the core: `<title>.md`, the note as `export_memo` writes it but with its references to its own attachments made relative links `files/<name>` (embeds stay embeds), and each attachment as `files/<name>`, names made safe and distinct (`photo.png`, `photo (2).png`); files copied from disk in chunks. A reference to another note's file reads as missing. The path, or null if cancelled or outside the app). `export_memo` keeps returning the Markdown alone |
| `memo_files_usage` | — | `MemoFilesUsage`: the files in `files/` and their size on disk (each content once), read from the folder (Settings) |
| `set_memo_tags` | `id: number, tags: string[]` | `string[]`: the note's tags as saved, replacing its previous ones, with the rules of `set_meeting_tags` (a tag already used on a public meeting or note takes the spelling it has there); more than 30 tags: « trop d'étiquettes sur une note ». Moves `updated_at`. Emits `steno://memos` (`meta`, with its summary) |
| `set_memo_pinned` | `id: number, pinned: boolean` | `Memo` (#1171): pins (`pinned_at = now`) or unpins (`pinned_at = null`) a note. Local presentation only: does not change `updated_at`, `revision`, exports or `khairan mcp`. Emits `steno://memos` (`meta`) |
| `duplicate_memo` | `id: number` | `Memo` (#1171): creates a new unpinned note copying the body, tags, project, folder (#1221), confidentiality and attachments of `id`, all or nothing, titled « `<title>` (copie) » / « `<title>` (copy) ». Each attachment gets a new `memo_files` row naming the same stored content (SHA-256), and the copy's `steno:file/<id>` references are rewritten to those rows (a reference only resolves for its own note; a file leaves `files/` only when no row names it). Unknown or trashed note: « note introuvable »; a note of an archived project: « ce projet est archivé ». Emits `steno://memos` (`body`) |
| `get_day_note` | | `DayNote \| null` (#1178): what the home screen shows of today's note (the note whose `day` is today's local date, outside the trash), `null` when it does not exist. `lines`: its last three lines that have something to read, oldest first, as plain text of 200 characters at most; `time` is set for a line `- **HH:MM** text` (its indented lines belong to it), `line_count` counts them all. A note that is confidential, itself or by its project, gives no line (`confidential: true`, `lines: []`, `line_count: 0`). Never the whole text. Writes nothing |
| `list_day_notes` | `filter?: MemoFilter, before?: string, limit?: number` | `DayNotePage` (#1178): the notes of the day the filter keeps, latest `day` first, those before the day `before` (`YYYY-MM-DD`; anything else is refused: « argument « before » invalide »), `limit` of them (31 by default, between 1 and 200), each with its `day`. `next` is the `before` of the next page (a day holds one note, so a page never repeats nor skips one), `null` on the last; `total` counts them all. With `pinsFirst` the pinned ones are left out (the « Notes » list shows them with its pinned notes). `sort`, `after`, `offset` and the filter's `limit` are not used. Writes nothing |
| `list_meeting_notes` | `filter?: MemoFilter, after?: MeetingNoteCursor, limit?: number` | `MeetingNotesPage` (#1297): one row per meeting whose notepad holds text (planned meetings included, meetings in the trash never), those after `after`, `limit` of them (50 by default, between 1 and 200). Of `filter`, `query`, `projectId`, `noProject`, `sort`, `folderId` and `tag` are read: a folder or a tag is about notes outside meetings only, so it gives none. `sort`: `updated` (default) by the time of the notepad's last line, `created` by the meeting's start, both most recent first (instants, then the highest meeting id); `title` by the normalized title, as a note's, untitled meetings first. With `query`, the meetings holding every word, each as the start of a word, somewhere in the title or in the lines of the notepad (not all on one line), accents and case aside: the most words in the title first, then the best lines, then the latest line, `limit` of them without a next page (the list asks for 200). Lines typed during an aside are never read (nor matched), as in the general search, and a confidential meeting (its flag or its project's) gives no `first_line`. No body is sent. Writes nothing; `khairan mcp` does not use it |
| `get_day_note_around` | `id: number` | `DayNoteAround \| null` (#1178): the note of the day `id` as a `MemoSummary` with its `day`, and the ids of the notes of the nearest days before (`previous`) and after it (`next`) that have one; `null` for any other note, an unknown one and one in the trash. Writes nothing |
| `add_day_note_line` | `text: string, writeId?: number` | `DayNote` (#1178): in one transaction, finds or creates today's note and adds `- **HH:MM** text` at its end. The core takes the date and the time when the command runs, in the computer's time zone. After a list the line continues it; after other text, a blank line first. A text of several lines stays inside its item (indented two spaces, blank lines left out). A created note is titled with the date written in full in the interface language (« Mardi 15 décembre 2026 »); renamed, it stays that day's note. An edit like a save's: `revision`, history, references, confidentiality, and `steno://memos` (`body`) with `writeId` as `write_id`. Refused, nothing written: an empty text (« la note est vide »), a note of an archived project (« le projet de la note du jour est archivé »), a note that would be over 1 MiB (« la note du jour est pleine (1 Mio au plus) ») |
| `list_note_templates` | — | `NoteTemplate[]` (#1172): the user's templates in name order, then the three built-in ones (negative ids; names in the interface language). No text is read |
| `get_note_template` | `id: number` | `NoteTemplateText` (#1172): the text, with `{date}`, `{time}`, `{title}`, `{heure}` and `{titre}` left as they are (the interface fills them), and the tags, the project (`null` when gone or archived) and the confidentiality a note made from it takes. Built-in texts come in the interface language. Unknown: « modèle introuvable » |
| `save_note_template` | `memoId: number, name: string, replace?: boolean` | `NoteTemplate` (#1172): keeps the note's stored text, tags, project and confidentiality under `name` (one line, 1 to 200 characters). References to attached files (`steno:file/<id>`) become their label; other references stay. A name another template has, whatever its case: « un modèle porte déjà ce nom », unless `replace` (that template takes them and keeps its id). A note without text: « cette note n’a pas de texte à garder »; unknown or trashed: « note introuvable » |
| `rename_note_template` | `id: number, name: string` | `NoteTemplate` (#1172), with the rules of `save_note_template` on the name. A built-in template: refused |
| `delete_note_template` | `id: number` | — (#1172). Unknown or built-in: refused. The interface waits for « Annuler » to be out of reach before calling it |
| `move_memo` | `id: number, folderId?: number, projectId?: number` | `MemoSummary` (#1221): moves the note into the folder `folderId` and its project, or, without `folderId`, to the root of `projectId` (absent: « No project »). A move to another project follows the project rules of `update_memo` (a confidential project makes the note confidential; leaving one never makes it public; an unknown project « projet introuvable », an archived one « ce projet est archivé »); a note whose project changes through `update_memo` leaves its folder. A move within its project changes neither `updated_at` nor `revision` (a place in the tree is not the note's content). Emits `steno://memos` (`meta`) when the note moved |
| `move_memos` | `ids: number[], folderId?: number, projectId?: number` | `MemosMove` (#1242): every note of `ids` moved as by `move_memo`, to the same place, all or nothing in one transaction: a refused destination (unknown folder or project, archived project) moves none. Unknown and trashed ids are left out (`not_found`). One `steno://memos` (several notes) at the end, when one of them moved or another note was made confidential. `ids`: [Bulk deletion ids](#bulk-deletion-ids) (§9) |
| `list_memo_folders` | — | `MemoFolderTree` (#1221): every folder with its counts, and the counts of each project's root. One covering walk of the active notes (`memos_place`) whatever their number |
| `create_memo_folder` | `name: string, parentId?: number, projectId?: number` | `MemoFolder` (#1221): a folder under `parentId` (its project), or at the root of `projectId` (absent: « No project »), after its siblings. Refused: an empty name (« le nom du dossier est vide »), more than 200 characters, a `/` (« le nom d'un dossier ne contient pas de « / » »), a name a sibling already has, case aside (« un dossier porte déjà ce nom ici »), a `projectId` that is not the parent's, an unknown parent (« dossier introuvable ») or project, an archived project, more than 24 levels (« dossiers trop imbriqués (24 niveaux au plus) »). Emits `steno://memos` (several notes) |
| `rename_memo_folder` | `id: number, name: string` | `MemoFolder` (#1221), with the name rules of `create_memo_folder`. Emits `steno://memos` (several notes) when the name changed |
| `move_memo_folder` | `id: number, parentId?: number, projectId?: number, position?: number` | `MemoFolder` (#1221): moves the folder under `parentId`, or to the root of `projectId` (absent: « No project »), at `position` among its new siblings (absent: after them; siblings renumbered from 0). Its sub-folders and its notes, trashed ones included, go with it: to another project, the notes take it, with the project rules (a confidential project makes them confidential, in the same transaction: their jobs cancelled, what cites them flagged, `notes_rev` raised when one was public; leaving a confidential project never makes them public), their `revision` goes up, not their `updated_at`. Refused: the folder itself or one of its sub-folders as parent (« un dossier ne peut pas aller dans l'un de ses sous-dossiers »), a name a new sibling has, an unknown or archived new project, more than 24 levels, and a move that would put a folder linked with a folder on disk (or holding one) inside another linked scope (« ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un »). Emits `steno://memos` (several notes) |
| `delete_memo_folder` | `id: number` | `number` (#1221): deletes the folder and its sub-folders and moves their notes to the 30-day trash (D-018), returning how many: their jobs are removed, their waiting AI proposals dropped, `notes_rev` raised when one was public (as `delete_memo`, blank notes included). A note restored later goes back to its project's root. Emits `steno://memos` (several notes). A link of the folder or of a sub-folder with a folder on disk is dropped with it; its files stay |
| `inspect_memo_sync_folder` | `dir: string` | `MemoSyncPreview` (#1245): what the folder holds, reading only names and sizes (no file opened). Refused: a path that is not absolute (« le chemin du dossier doit être absolu »), missing or not a folder, Khairan's data folder or a folder inside or around it (« le dossier de données de Khairan ne peut pas être synchronisé »), a folder already linked (« ce dossier est déjà synchronisé ») or inside or around a linked one (« ce dossier est dans un dossier déjà synchronisé, ou en contient un »), the folder of the online space ([§10](#the-online-space)) or one inside or around it (« ce dossier contient les fichiers chiffrés de votre espace en ligne, ou en fait partie ») |
| `link_memo_folder` | `dir: string, projectId?: number, folderId?: number` | `MemoSyncLink` (#1245), state `syncing`: links the folder to the root of `projectId` or to the note folder `folderId`, exactly one of them (« choisissez un projet ou un dossier de notes à synchroniser »). Refused: an unknown, confidential (« un projet confidentiel ne peut pas être synchronisé ») or archived project (a folder's: its project's), a scope inside or around a linked one (« ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un »), and the refusals of `inspect_memo_sync_folder`. « No project » has no root to link; one of its folders may be. The first pass runs in the background (in the process that owns the heartbeat): the notes are written to the folder, its Markdown files become notes ([§9 Linked note folders](#linked-note-folders)). When that pass finds that another computer of the user keeps that very folder, nothing is written and the link is `paused_elsewhere` ([§10](#notes-kept-in-a-folder-of-markdown-files)). Emits `steno://memo-sync` |
| `unlink_memo_folder` | `id: number` | `null` (#1245): drops the link and what it knew of its files, with the word it had left there for the user's other computers (`.khairan/`, [§9 Linked note folders](#linked-note-folders)); the notes and the files stay as they are. « dossier synchronisé introuvable » for an unknown link |
| `list_memo_sync_links` | — | `MemoSyncLink[]` (#1245), oldest first |
| `resume_memo_sync` | `id: number, deletions?: MemoSyncDeletions, apart?: boolean` (default `false`) | `MemoSyncLink` (#1245): resumes a paused link and runs a full pass (in the process that owns the heartbeat; another one leaves it to that process). `paused_deletions` needs `deletions` (« choisissez quoi faire des fichiers disparus »): `trash` moves the notes of the files gone to the 30-day trash, `restore` writes their files again from the notes; `paused_confidential` is refused while the project is confidential (« le projet est confidentiel : rien n'est écrit dans ce dossier »); `missing` looks for the folder again; `paused_elsewhere` has this computer keep the folder from now on ([§10](#notes-kept-in-a-folder-of-markdown-files)), instead of the one that does, or beside it with `apart`, the two being separate folders. Refused while the user's devices are being put in step for the first time (« vos appareils se synchronisent pour la première fois : réessayez ensuite »), and when the notes of that folder are now in a project or a note folder that another link here has (« ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un ») |
| `update_renamed_wikilinks` | `id: number, update: boolean` | `MemoSyncLink` (#1279): the user's choice about the wikilinks of the link `id` that still name renamed notes by their old name (`pending_wikilinks`): the new name written in the notes that hold one (`update: true`; their files follow at the next passes), or the links left as they are and not asked about again. Notes that could not be written still wait: `pending_wikilinks` is then not `null`. Nothing waiting: nothing changes. « dossier synchronisé introuvable » for an unknown link |
| `device_sync_status` | — | `DeviceSyncStatus`: the sync between the user's own devices, everything off until they turn something on. Then followed by `steno://device-sync`: of the answers and the events, the newest one received wins |
| `device_sync_set_direct` | `on: boolean` | `DeviceSyncStatus`: turns the direct way on (this computer listens for the user's other devices) or off; the devices linked stay so. As every command below but `device_sync_cancel_code`, refused while another Khairan process of this computer is the one that syncs (« Khairan est ouvert deux fois sur cet ordinateur… ») |
| `device_sync_new_code` | `wifi: boolean, tailscale: boolean` | `DeviceSyncCode`: a code to paste on another computer (`device_sync_join`), with this computer's addresses of the kinds chosen. It links one device and lasts 10 minutes, less after 5 wrong tries; the one made before it no longer works. With an online space the other computer can also be let in there, and the code may then have no address: refused with the space's `error` when it cannot be used for now. Without one, refused while the direct way is off (« Activez d'abord… ») or cannot listen (`direct.error`), and without an address (« Choisissez au moins une adresse. ») |
| `device_sync_cancel_code` | — | `null`: the code made last no longer works. Called when the interface hides it or leaves its page; the app does it when its window closes |
| `device_sync_join` | `code: string, dir?: string` | `DeviceSyncStatus`: links this computer to the one that made `code`; it leaves the devices it was linked to before. Answers once the other one accepted: the first exchange goes on in the background (`progress`). The data of both is joined, nothing is erased. `dir`: the folder, on this computer, of the online space the other one uses. It becomes this computer's, and the link is made there when no address of the code answers or when it has none, which takes up to 2 minutes. Without `dir`, the online space this computer has already serves |
| `device_sync_remove_device` | `id: string` | `DeviceSyncStatus`: takes a device out of the group, whose devices no longer exchange with it; what it already has stays there. « Appareil introuvable. » for an unknown one, and for this computer |
| `device_sync_spaces` | — | `DeviceSyncSpaceChoice[]`: the online spaces found on this computer, by the names of their folders alone |
| `device_sync_set_space` | `dir: string \| null` | `DeviceSyncStatus`: exchanges encrypted files through the folder `dir` (one of `device_sync_spaces`, or any other), in place of the one before; `null` stops, the files stay. A folder the user's other devices use, when this computer is not linked to them, is refused with the code `space_of_others`: `device_sync_join` with this `dir` links it to them. Khairan works in a `Khairan` sub-folder of it, unless it is such a folder. Refused too: a folder where that one would be inside, around or equal to one linked to notes (`link_memo_folder`, which refuses the reverse) or to the data folder, one that is not there, that Khairan may not read or where nothing can be written, one written by a later version. The same folder again: what kept it from being used is looked at once more |
| `device_sync_now` | — | `null`: exchanges now with every device that can be reached and through the online space, without waiting for the next time, whatever failed before. « Aucun appareil relié. » without a device nor a space |
| `device_sync_waiting` | — | `DeviceSyncWaiting`: what was written here and that no other device was told of yet: what goes as soon as one answers. Never what is confidential nor what is in the trash; empty before the first exchange. The phone app shows it while its computer is out of reach |
| `device_sync_held_items` | — | `DeviceSyncHeldItem[]`: what `held` counts, one by one, the last first; empty when `held` is `null` |
| `device_sync_answer_deletions` | `delete: boolean` | `DeviceSyncStatus`: the user's answer to `held`: the same deletions done here (`true`), or everything kept here and put back on the other devices (`false`). « Aucune suppression n'attend votre réponse. » when `held` is `null` |
| `device_sync_leave` | — | `DeviceSyncStatus`: this computer leaves the group: nothing is exchanged any more. Its data stays, here and on the others; the folders of `link_memo_folder` stay linked |
| `rewrite_memo` | `id: number` | `Memo` (#1084): queues a `rewrite_memo` job to fix punctuation and obvious transcription mistakes without editing the note until accepted. Public note: `quick` agent tier (project agent overrides apply), or the local AI when `quick` is `local`. Confidential note: local AI only (D-016); refused if no local model is ready. Emits `steno://memos` (`meta`) |
| `accept_memo_rewrite` | `id: number, baseRevision?: number, writeId?: number` | `Memo` (#1084): applies the waiting `MemoRewrite` body, removes the proposal and raises `revision`, in one transaction. Fails with `memo_conflict`, nothing changed and the proposal kept, when the note was edited since the proposal was written (its `base_revision` is no longer the note's revision) or when `baseRevision` differs from it (#1152). Emits `steno://memos` (`body`) |
| `dismiss_memo_rewrite` | `id: number` | `Memo` (#1084): removes any waiting `MemoRewrite` proposal and cancels any pending or running `rewrite_memo` job for the note; a running one's agent run is stopped, and an answer it still gives is never saved. Emits `steno://memos` (`meta`) |
| `list_memo_versions` | `id: number` | `MemoVersion[]` (#1168): the earlier texts of the note, newest first, without their text (`052`); unknown or trashed note: « note introuvable » |
| `get_memo_version` | `id: number, versionId: number` | `MemoVersionText` (#1168): that version of the note with its text; one the note does not have (any more): « version introuvable ». Restoring it is an `update_memo` with `replacing: "restore"` |
| `delete_memo_versions` | `id: number` | `number` (#1168): deletes every version of the note, whose text does not change, and outdates the backups when it had some; returns how many. No event |
| `assist_memo` | `id: number, action: MemoAssistAction, selection?: string, targetLang?: string` | `Memo` (#1101, D-017): queues an `assist_memo` job on the user's configured remote `quick` agent (project overrides apply; never runs on the local AI) to edit (`fix`, `clarify`, `shorten`, `expand`, `translate`, `structure`), suggest verified public links (`link`, only from explicit public titles/names via `safe_assist_link_candidates`) or extract action items (`extract_actions`) on the note or `selection`. Refused on confidential notes (flag, project or cited content), empty text, or local-only settings. Proposal waits in `memo_assists` until applied as one undoable editor edit or dismissed; dropped if the note turns confidential. A new request replaces the waiting proposal and stops a running `assist_memo` run, whose answer is then never saved. Emits `steno://memos` (`meta`) |
| `dismiss_memo_assist` | `id: number` | `Memo` (#1101): removes any waiting `MemoAssist` proposal and cancels any pending or running `assist_memo` job for the note; a running one's agent run is stopped, and an answer it still gives is never saved. Emits `steno://memos` (`meta`) |
| `find_link_targets` | `query: string, kinds?: LinkKind[], projectId?: number, limit?: number, memoId?: number` | `LinkTarget[]`: what a note can cite whose title matches `query` (every word the start of a word of the title, one typo tolerated; accents and case aside; at most 200 characters, more is refused), for the `[[` and `@` autocomplete (#1092). Every target is looked at, however old: the database keeps those whose title matches (an untitled meeting by « Réunion », an untitled extract by its first sentence), then the best 200 of each kind. Ranked: the project `projectId` first, then exact matches before typos, then the most recent, then by title; nothing typed gives the most recent. `kinds` keeps some kinds (every kind when absent; an empty list finds nothing; an unknown kind: « argument « kinds » invalide »); `limit` is 20 by default, within 1..=50. Confidential targets are offered, with their flag. A person is found by their name or any spelling merged into them and is never confidential. `memoId`: the citing note; the notes of its linked folder then come with their `wikilink` (#1279). Reads only |
| `resolve_links` | `links: LinkRef[]` | `ResolvedLink[]`, in the order given: what each chip shows (#1092). A target that is gone, or an address that is not a valid one, is `deleted` (never an error; it keeps the last confidentiality seen); an action or a decision a new summary replaced is `not_in_report`, with its meeting; a person follows the merges (`person_key`); an action found also says `done`. More than 500 references: « trop de références à la fois (500 au plus) » (the HTTP server reads 501 at most). Reads only |
| `resolve_wikilinks` | `memoId: number, names: string[]` | `(ResolvedLink \| null)[]`, in the order given: the note each `[[Name]]` of the note `memoId` means in its linked folder (#1276, [§9 Linked note folders](#linked-note-folders)), as `resolve_links` gives a `found` note; `null` for a name that stays text (no file of that name, several, a confidential note), and for all of them when the note is in no linked folder. `names`: as typed, without heading, label, `.md` or brackets. More than 500: « trop de liens à la fois (500 au plus) » (the HTTP server reads 501 at most). Reads only |
| `list_backlinks` | `kind: LinkKind, target: string, limit?: number, cursor?: MemoCursor` | `BacklinkPage`: the notes that cite `target` (« Cité dans », #1094), most recently changed first, `limit` of them (20 by default, within 1..=100) after `cursor` (the `next` of the page before). A note: the notes citing it, never itself; in a linked folder, also the notes of that folder whose `[[Name]]` means it (#1276). A meeting: the notes citing it, one of its actions or decisions (`<meeting>/<id>`, deleted ones included) or one of the extracts it holds. A person (`target`: a key or a name, compared as names are): the notes citing them under any spelling merged into them, merges as they are now. A project, an extract, an action or a decision: the notes citing it. Confidential notes are listed (the user's own list), by title and without snippet. The snippet is read in the database around the reference, for the notes of the page only. A target that is not a valid one for its kind: « référence invalide ». Main window only; not in `khairan mcp`, nor in `get_meeting`'s detail. Reads only |
| `get_person` | `key: string` (a key or a name, compared as names are: case, accents and punctuation aside; at most 200 characters, more is refused) | `Person \| null`: a person's page (#1035): the meetings they were in (as a guest, a named speaker or an action owner), the open actions they own and the decisions of those meetings, from the meetings that took place, confidential ones included (the page stays on the computer). A spelling merged into someone opens that person's page (its `key` is theirs). `null` when no meeting holds that name. No AI call, nothing sent; `khairan mcp` has no such tool |
| `find_people` | `query: string` (at most 200 characters) | `PersonSummary[]`: the people one of whose spellings contains `query` (compared as names are), most recently met first, at most 20; empty for an empty query. The Search page and the merge field of a person's page |
| `merge_people` | `key: string, other: string` | `Person`: the page of `key`, to which `other` (and every spelling merged into it) now belongs. Refused: « personne introuvable » ("person not found") when no meeting holds one of them, « c'est déjà la même personne » ("this is already the same person") |
| `separate_person` | `key: string` | `boolean`: the spelling `key`, merged by hand into someone, is its own person again (the spellings that had been merged into it stay with the person it was merged into); `false` when it was not merged |
| `set_confidential` | `id, on: boolean` | `null` |
| `get_meeting_audio` | `id` | `MeetingAudio` (`state: "off"` when the meeting keeps no audio; never the audio itself) |
| `set_keep_audio` | `id, on: boolean` | `MeetingAudio` (on: refused for a confidential meeting or project, and for an ended meeting whose recording is gone; an ended meeting has its audio kept at once. Off: deletes the kept audio at once, « Supprimer l'audio », transcript and summary kept) |
| `delete_meeting` | `id` | `null`; refused while the meeting is being listened to (`live`): "stop listening before deleting this meeting" (listening never stops on its own; the meeting screen disables its delete button) |
| `preview_delete_meetings` | `ids: string[]` | `BulkOutcome<string>`: what `delete_meetings` would delete and leave out now; nothing is deleted. The confirmation names the meetings left out before the user confirms |
| `delete_meetings` | `ids: string[]` | `BulkOutcome<string>`: each meeting deleted as by `delete_meeting` (run and cache folders, the agent's session, its automatic export; backups marked outdated); a meeting being listened to (`live`), a planned one (`planned`) and an unknown id (`not_found`) are left out, each one checked just before its deletion; one whose deletion fails is left out (`failed`) and the others are still deleted. One `steno://meetings` at the end, when something was deleted. `ids`: [Bulk deletion ids](#bulk-deletion-ids) (§9), refused as a whole before anything is deleted. `khairan meetings delete <id>… [--yes]` runs the same deletion |
| `trash_meeting` | `id` | `MeetingDeletion` (#1258, D-022): moves the meeting to the 30-day [trash](#meetings-trash): its requests and jobs are cancelled, runs reading it stop, and so does the text a phone was writing, its automatic export is removed, its project forgets what it derived from it. A planned meeting holding nothing the user added is deleted at once (`trashed: false`). Refused while it is being listened to; unknown or already trashed: « réunion introuvable ». Emits `steno://meetings` |
| `trash_meetings` | `ids: string[]` | `BulkOutcome<string>`: the same for each, in one transaction and one event; `deleted` holds those moved (a blank planned one is never among them). Those `preview_delete_meetings` leaves out (`live`, `planned`, `not_found`), and those already in the trash (`not_found`), are left out. `ids`: [Bulk deletion ids](#bulk-deletion-ids) (§9) |
| `list_trashed_meetings` | `limit?: number, offset?: number` | `MeetingTrashPage`: most recently deleted first, 50 by default, 200 at most, with the total |
| `restore_meeting` | `id` | `Meeting`: out of the trash as it was (without a project if that one was deleted), its automatic export queued again when exports are on, and the text a phone had not finished. Not in the trash: « réunion introuvable » |
| `restore_meetings` | `ids: string[]` | `MeetingsRestoration`: in one transaction and one event. `ids`: as above |
| `permanently_delete_meeting` | `id` | `null`: deletes a meeting of the trash as `delete_meeting` does. Not in the trash: « réunion introuvable » |
| `empty_meeting_trash` | — | `number`: every meeting of the trash deleted the same way; how many |
| `rename_speaker` | `meetingId, label, displayName, rememberVoice?: boolean` | `null` (unknown meeting: "meeting not found"). With [remembered voices](#remembered-voices) on, `rememberVoice` remembers the voice of that speaker under that name |
| `meeting_voices` | `meetingId` | `MeetingVoice[]` (D-027): the speakers whose voice can be remembered, is remembered or sounds like a remembered person. Empty with the switch off, for a confidential meeting and for one in the trash. Never a voiceprint |
| `refuse_voice` | `meetingId, label` | `null`: « no » to the proposed name, not proposed again for that voice of that meeting |
| `list_remembered_voices` | — | `RememberedVoice[]`, by name; also with the switch off |
| `forget_voice` | `id` | `null`: forgets one remembered person |
| `forget_all_voices` | — | `null`: forgets them all |
| `add_note` | `meetingId, text, before?: number` | `Note` (an empty note is refused; unknown meeting: "meeting not found"). For the meeting being listened to, `at_s` is where the note falls on the transcript (the last sentence saved, plus the time since it was said; else the time since the start) and `private` is the aside's state; `steno://notes` follows. A planned meeting takes notes too (#1173): they stay with it, and are its first ones once listening starts. `before`: id of a line of a planned meeting's notepad, the new line goes right above it (lines are ordered by the instant of `ts`, to the second: it takes the time of the line above, and when there is no room the lines above move back a second, never forward); ignored once listening has started or when that line is gone. Island (macOS): the live meeting only |
| `update_note` | `id: number, text` | `null` (saved at every change by the notepad; a marked moment may be left without text) |
| `delete_note` | `id: number` | `null`; `steno://notes` follows |
| `restore_note` | `meetingId, text, ts, atS: number \| null, kind, private: boolean, source` | `Note`: the notepad's Undo puts back a line it removed, with its time (`ts`, RFC 3339, at most a day ahead; one in UTC, `Z`, is kept in the local time), place on the transcript (`atS`: finite, not negative), `kind` (`text` or `mark`, else refused) and `source` (`user`, `voice` or `shared`; anything else is stored as `user`), so it keeps its place in the notepad and in the summary. A text line must not be empty; `text` has at most 20,000 characters. Never less private than asked: restored while an aside of that meeting is under way, it is private. `steno://notes` follows |
| `set_point_state` | `noteId: number, state: "covered" \| "not_covered" \| "unverified"` | `null` (#1098): the user's correction of a point's state; a summary written again keeps it. A ticked box says covered: another state unticks it (`steno://notes`). Refused for a line that is not a point. `steno://meetings` follows |
| `carry_points` | `meetingId: string, targetId: string` | `CarriedPoint[]` (#1098): adds `- [ ] text` at the end of the planned meeting `targetId`'s notes for each point of `meetingId` neither covered nor carried over to a meeting that still exists, each followed by its details with their indentation, and records it. Refused, nothing written: a target that is not planned (one in the trash included) or is the meeting itself, and a confidential meeting's points towards a meeting that is not confidential. `steno://notes` and `steno://meetings` follow |
| `undo_carry_points` | `carried: CarriedPoint[]` (at most 500) | `null`: removes the lines `carry_points` added, only from the meeting each point says it went to, and forgets it. `steno://notes` and `steno://meetings` follow |
| `attach_memo_to_meeting` | `id: number, meetingId: string` | `Note` (#1173): cites the note `id` (`[title](steno:note/<id>)`, its first line without a title, 200 characters at most) in the first line of the notepad of the planned meeting `meetingId`; the note is neither moved nor copied. The line that already cites it is returned when there is one. A confidential note leaves the computer only as « (élément confidentiel) », as any reference of a notepad. Refused: an unknown or trashed note, an unknown meeting, one that is not planned (« cette réunion n'est pas une réunion prévue »). `steno://notes` follows; main window only in the app |
| `mark_moment` | `meetingId?: string` (default: the live meeting; the island always marks the live meeting) | `Note` of `kind: "mark"`, empty text, at the current point of the meeting being listened to; "no meeting in progress for this note" when nothing is listened to. `steno://notes` follows. The global shortcut `audio.shortcuts.mark` and `khairan-app --mark` do the same |
| `list_extracts` | `meetingId?: string, projectId?: number` (neither: all of them) | `Extract[]`: newest meeting first, then in the order of the transcript |
| `get_extract` | `id: number` | `Extract \| null`: one extract with its sentences (asides and echoes left out), or `null` when unknown / deleted (#1093) |
| `create_extract` | `meetingId, segmentIds?: number[]` (at most 2,000, a repeated id kept once) `, noteId?: number, title?: string` (one line, 500 characters at most, line breaks and control characters become spaces) | `Extract`: the sentences `segmentIds`, or with `noteId` the sentences of that marked moment's passage (from 30 s before it to 30 s after, asides and echoes left out; its label is the title when none is given). Refused, nothing written: an unknown or confidential meeting (« réunion confidentielle : pas d'extrait »), no sentence, a sentence of another meeting or unknown, an aside sentence (« une phrase dite en aparté ne va jamais dans un extrait ») or an echo, a note that is not a marked moment of the meeting, one typed during an aside or one without `at_s`, a passage with no sentence. `steno://meetings` follows |
| `rename_extract` | `id: number, title?: string` (empty or absent: none; same bounds as above) | `Extract` |
| `delete_extract` | `id: number` | `null`; the transcript keeps its sentences. `steno://meetings` follows |
| `export_extract` | `id: number, format?: "txt" \| "markdown"` (default `txt`) | `string`, in the interface language: `txt` is the title or comment (if any), the context line « Comité hebdomadaire, 12 mars 2026, 10:42–10:44 » / "Weekly committee, 12 March 2026, 10:42–10:44" (meeting title, day, in French « 1er mars 2026 » for the first of a month, local clock times of the passage: the meeting's start plus `t0` / `t1`), an empty line, then the sentences as the `txt` transcript export writes them (`[mm:ss] Speaker: text`, renamed speakers by their name); `markdown` is `## <title or "Extract">`, the context line in italics, then the sentences quoted. Never an aside sentence |
| `save_extract` | `id: number, format: "txt" \| "markdown"` | `string \| null` (app: "Save as…" window — default name `<date>-<meeting title slug>-extrait-<HHMM>.txt\|md`, `extract` in English — then the file written by the core; the path, or null if cancelled or outside the app) |
| `export_extract_file` | `id: number, password?: string` | `string`: the extract as a `.khairan` file, in base64 ("`.khairan` files", Extract files below), protected by `password` when one is given. Gives the extract its share id the first time. Refused for an unknown extract, one whose passage is no longer in the transcript, a confidential meeting (also when it becomes so while the file is written), a planned or live one, and a password of fewer than 8 or more than 1,024 characters (checked first) |
| `save_extract_file` | `id: number, password?: string` | `string \| null` (app: "Save as…" window — default name `<date>-<meeting title slug>-extrait-<HHMM>.khairan` (`extract` in English), `.khairan` filter — then the file written by the core, the same as `export_extract_file`'s, with the same refusals checked once the path is chosen, a password's length before the window opens; the path, or null if cancelled or outside the app) |
| `save_extract_audio` | `id: number` | `string \| null` (app only: "Save as…" window — default name `<date>-<meeting title slug>-extrait-<HHMM>.m4a` on macOS, `.ogg` on Linux, `extract` in English — then the extract's audio written by the core: "Audio of an extract" below; the path, or null if cancelled or outside the app). Refused before the window opens, and again once the audio is cut: an unknown extract, a confidential meeting (« réunion confidentielle : pas d'audio d'extrait »), a meeting whose audio is not kept (« l'audio de cette réunion n'est pas conservé sur cet ordinateur »), an extract whose passage is no longer in the transcript, or whose sentences all lack audio (« aucune phrase de cet extrait n'a d'audio sur cet ordinateur »). The audio itself never goes through the API: `khairan serve` answers `null` |
| `list_chapters` | `meetingId: string` | `Chapter[]`: the chapters of the meeting's transcript (#1030), in its order; none without a summary. A chapter whose sentence is now an aside or an echo is left out |
| `list_extract_suggestions` | `meetingId: string` | `ExtractSuggestion[]`: the extracts the meeting's summary suggests (#1030), not kept nor dismissed yet, in the order of the transcript; one whose sentences are all gone is left out. Never any for a confidential meeting |
| `keep_extract_suggestion` | `id: number, title?: string` (empty or absent: the suggestion's title; same bounds as `create_extract`'s) | `Extract`: the suggestion's sentences still in the transcript saved as an extract, as `create_extract` would; the suggestion is gone. Refused, nothing written: an unknown suggestion (« extrait suggéré introuvable »), one whose passage is no longer in the transcript, a confidential meeting. `steno://meetings` follows |
| `dismiss_extract_suggestion` | `id: number` | `null`: the suggestion is deleted, nothing else changes. Refused for an unknown one. `steno://meetings` follows |
| `regenerate_report` | `id` | `null` (a summary waiting for the agent's quota starts at once instead of being queued twice) |
| `get_meeting_context` | `id` | `MeetingContext` `{meeting_id, resumable_until, text, template, files: ContextFile[], report_at, inherited_template, inherited_source, series?, series_title?, series_project_id?}` (without the documents' text; `resumable_until`: UTC time until which `resume_stopped_meeting` accepts this meeting, else `null`; `report_at`: UTC time when writing starts if it is still waiting; without a format of its own, `inherited_template` is the project's format (`inherited_source = "project"`), else the last meeting with the same title's (`"title"`); `series`: calendar series of the recurring event the meeting comes from, its title, and the project the series is linked to; `quota`: `QuotaWait {kind: "report" \| "correlate", agent, until}` when the summary or the correlation waits for the agent's quota, `until` being the next try in UTC, `report_at` is then `null`; `in_progress: ("report" \| "correlate")[]`: the summary and the correlation being written or queued to start now, not those waiting for `report_at` or `quota`; `report` also while a summary asked for waits for the diarization (the report tab shows them in progress whatever tab was open when they were asked); `failure`: `JobFailure {kind: "report" \| "correlate", error}` when the meeting's last summary or correlation failed, `error` in the user's language (500 characters at most), `null` once a newer one is queued; `recorded_here`: `RecordedHere {text: "waiting" \| "writing" \| "failed" \| "written", error, cut_at_s, no_space, no_voices}` for a meeting this phone recorded, or one whose text this computer writes from its recording (§1), else `null`: where its text is (`waiting`: for another meeting's, for the end of the one being recorded, or for what writes it to be there), why it failed or could not be written yet, and the last second kept when the recording did not end by the user's hand: `no_space` when the phone was full, else the app was stopped in the middle of it; `no_voices`: the text is written, but who says what could not be told); `language`: the language chosen for its text (`set_live_language`), else `null`. A `steno://meetings` follows the end of every summary and correlation, whatever the outcome |
| `set_meeting_context` | `id, text, template?` | `MeetingContext` (`template`: a format's id, `null` = the settings' default format; one these settings do not know is refused, unless the meeting already has it: another computer's, §10) |
| `add_context_file` | `id, name, data` (content in base64, 20 MB max) | `ContextFile` `{id, meeting_id, name, kind, size, chars, truncated, added_at}`: text extracted when added (PDF — an encrypted one is refused: its size once decompressed cannot be checked —, xlsx/ods (read cell by cell) — legacy binary `.xls` is refused: save it as `.xlsx` —, csv, docx/odt/rtf/html read in Rust — `textutil` first on macOS —, doc through `antiword` or `catdoc` on Linux, md/txt/json…), 60,000 characters kept. Text files and HTML are read as UTF-8 (a byte order mark dropped), UTF-16 with a byte order mark, or Windows-1252 when they are not UTF-8; an HTML file's `charset` declared in its first kilobyte (UTF-8, Windows-1252, ISO-8859-1) is honoured. Bounded memory: a document that would decompress to more than 200 MB (zip archive, or all the streams of a PDF) is refused, and text beyond 16 MB before tidying is cut (`truncated`) |
| `delete_context_file` | `fileId` | `null` (like any context change: pushes a pending summary back by at least 30 s) |
| `retry_with_agent` | `id, agent` | `null`: « Utiliser Codex pour ce compte rendu ? », confirmed by the user, this once (payload `agent`): the summary (or else the correlation) waiting for the agent's quota runs now with `agent`; or, when nothing waits, the meeting's last summary or correlation is a failed summary and the agent a summary would use is not installed at the time of the call, that summary is queued again for `agent` (one job, whatever the number of calls). Refused for a confidential meeting or project, `custom`, an agent that is not installed, the local AI without its chosen model ready, or the one out of quota |
| `report_now` | `id` | `null`: "Write now": a summary waiting for the context delay starts at once, and one is queued when none is (as by `regenerate_report`, following the diarization if it is not over; nothing while one is being written); "Try again now": a summary, or else a correlation, waiting for the agent's quota starts at once |
| `take_stop_prompt` | — | `string \| null`: the id of the meeting whose window after a stop is to be shown, once (§1); `null` when there is none, or the meeting is gone or confidential by now |
| `resume_stopped_meeting` | `{ id }` | `Meeting`: listens to a stopped meeting again, only while `MeetingContext.resumable_until` is set (§1 "Resuming a stopped meeting"); main window only in the app |
| `retry_transcription` | `id` | `null`: writes the text of a meeting again, from its recording, after it failed, or now when it was put off (`recorded_here.error` while `waiting`); refused otherwise, as for any meeting written while it was listened to. `steno://meetings` follows |
| `get_update_status` | — | `UpdateStatus` `{current, latest, available, url, notes, published_at, checked_at, state, message, source_dir, can_install, prebuilt_fallback, log_path}`; `state`: `idle \| checking \| installing \| installed \| error`. `installed` (waiting for a restart) lasts until Sténo restarts: later checks, failed ones included, keep it and its message (only `latest`, `available`, `url`, `notes`, `published_at`, `checked_at` are refreshed), and the automatic install does not run again. On Windows, `error` also says, half a minute after a start, that the version to be installed when Khairan last closed was not; the automatic install then waits for the next check |
| `check_update` | — | `UpdateStatus` after reading the latest published version (public GitHub API, no authentication) |
| `install_update` | `prebuilt?: boolean` | `null`: starts the update in the background: from source (tag `v<version>`, fast-forward on `main` or detached tag, then `make install`, run at low priority: `nice -n 19`, plus `ionice -c 3` on Linux; a clone already on that version is refused, unless its last build of that release commit did not finish (failed or interrupted): it is then built again) if Sténo was built here, otherwise the verified prebuilt version (embedded `scripts/install.sh`; on Windows, the core downloads the NSIS installer and checks `SHA256SUMS.sig` and its hash itself, then keeps it for `restart_app` or "Quit": `state` becomes `installed` before the files are replaced). Refused during a meeting. From source is never possible on Windows. Source blocked (changes, another branch, missing tools): refused, except `prebuilt: true` when `UpdateStatus.prebuilt_fallback` (the user confirmed the replacement by the prebuilt version). Progress through `steno://update` |
| `restart_app` | — | (app only) restarts Sténo after an update; refused during a meeting. Windows: when an installer is staged, the app exits and the installer runs silently (`/S /R`), checked again first, and starts the new version; refused, the app staying open, when the disk no longer has the room for it |
| `old_app_status` | — | `OldApp \| null` `{path, running}`: macOS, Sténo 1.x's app left next to Khairan (D-015, D-019): the first `Steno.app` in `/Applications`, `~/Applications` or the folder `Khairan.app` runs from whose `Info.plist` has the top-level `CFBundleIdentifier` exactly `app.getsteno.steno` (see §9, Inputs). `running`: one of the running processes' executables is inside that bundle (`/bin/ps`), or the processes could not be listed. `null` when there is none, always on Linux and Windows, after `dismiss_old_app` during this run of the core, or after `dismiss_old_app` with `forever` (runtime key `old_app_dismissed`) |
| `dismiss_old_app` | `forever?: boolean` | `null`: `old_app_status` answers `null` until the core restarts (« Plus tard »), or for good with `forever` (« Ne plus demander »); main window only in the app |
| `trash_old_app` | — | `OldApp \| null`: on the user's click, moves the app `old_app_status` finds to the Trash (app: `NSFileManager trashItemAtURL`, never a deletion), unless it is running: it is then returned untouched with `running: true` (Sténo is never quit, rule 4). Returns what is left to offer, read again: `null`, or another copy. Once moved, the app also removes the login item Sténo 1.x registered (`~/Library/LaunchAgents/Steno.plist`). `khairan serve` refuses to move it (« seulement depuis l’app Khairan »); main window only in the app |
| `upcoming` | `days?` (default 7) | `Upcoming` `{planned: Meeting[], with_notes: string[], events: UpcomingEvent[], calendar}`: planned meetings (status `planned`, `started_at` = planned time), the ids of the planned meetings that have notes (#1173, whatever their date) and calendar events (macOS, or Linux sidecar: `{id, title, start, end, all_day, location, url, notes, calendar, attendees: [{name, email, status, organizer, me}], series?, meeting_id}`); `calendar`: `granted \| denied \| unknown \| unavailable \| none` (on Linux and Windows, `unavailable` as long as the sidecar does not announce `granted`; on Linux, `none` once it has said that there is no calendar to read: the interface leads to the setting that adds one) |
| `plan_meeting` | `title, scheduledAt` (ISO 8601), `eventId?` | planned `Meeting`; from an event: invitees (except oneself and those who declined) as participants, the invitation's description as context. Starting to listen between 30 min before and 30 min after the planned time takes up this meeting, unless the user typed another title at start (compared without dates, numbers or the call app's suffix): that starts a new meeting and the planned one stays planned |
| `start_planned` | `id, inPerson?` | `Meeting`: starts listening to the planned meeting, even early: it takes the present time once it has started, and keeps its own when it is refused (another one is listened to, nothing to listen with) |
| `get_participants` | `id` | `Participant[]` `{name, email, source}` (`calendar \| manual`) |
| `set_participants` | `id, participants` | `Participant[]`; passed to the summary (« Participants invités », "Invited participants") to name the speakers |
| `prepare_questions` | `id` | `string[]`: 3 to 5 questions from the agent to prepare the meeting |
| `prepare_apply` | `id, answers: [{question, answer}]` | `MeetingContext`: the agent writes the context from the answers (added to the existing context) |
| `steno_skill_status` | — | `SkillStatus` `{targets: [{agents, path, state: missing\|current\|outdated}], mcp: [{agent, registered, error?, stale?}], manual: [agent], cli, offer_cli_link}`: the « Khairan » skill and the `khairan` MCP server in the user's agents. `cli` is the `khairan` CLI the server runs: `~/.local/bin/khairan`, else the one in the `PATH`, else the one next to the running executable (`Khairan.app/Contents/MacOS/khairan`, `/usr/bin/khairan`), else Sténo 1.x's `steno`; `offer_cli_link` (macOS) when it is only found inside `Khairan.app`, so Settings offers `link_cli`. `registered` only when the server runs the current CLI's `khairan mcp` (the same file, through a link or the `PATH`); `stale` is the command it runs instead (a former install, a deleted binary), or the command of Sténo 1.x's `steno` server when the agent only has that one. `manual`: agents present whose CLI cannot declare it without asking questions (OpenCode), where the user adds `<cli> mcp` by hand |
| `install_steno_skill` | — | `SkillStatus`: copies `SKILL.md` to `~/.claude/skills/khairan` and `~/.agents/skills/khairan` (agents present) and declares `khairan mcp` as the `khairan` server in Claude Code, Codex and Gemini CLI if it is missing, or removes and declares it again where it runs another command; Sténo 1.x's `steno` server and skill are removed (`docs/adapters.md`, "Sténo in the user's agent"); when a CLI refuses, `mcp[].error` gives its answer (last line of its error output) or the reason (no answer after 30 s, exit code) |
| `link_cli` | — | `CliLink` `{state: created\|present\|conflict, link, target, path_line?, profile?}`: macOS, makes the CLI bundled in `Khairan.app` (`target`) available in the terminal as the symbolic link `~/.local/bin/khairan` (`link`). `present`: that link is already there; `conflict`: another file is there and is left as it is (nothing is ever overwritten; a link to a file that is gone is replaced); `path_line`: when `~/.local/bin` is not in the `PATH` of the user's login shell, the line to add to `profile` (`~/.zprofile`, `~/.bash_profile`, fish's `config.fish`, else `~/.profile`). Fails outside macOS or when the app has no bundled CLI. `scripts/install.sh` and `make install` make the same link on macOS. At its start, the app puts it in place of a copy an install script left there before 2.1.0 (a compiled program, not a script nor a link, that says it is `khairan` or `steno` in the app's version or an older one), except from a disk image or with a `KHAIRAN_HOME` |
| `template_from_example` | `example` | `TemplateDraft` `{name, instructions}`: format the agent infers (tier `quick`, no tool) from a pasted summary; nothing is saved |
| `list_report_templates` | — | `Template[]` `{id, name, description, instructions, builtin}`: built-in formats (`standard`, `daily`, `client`, `atelier`, `arbitrage`, `mail`, `slack`; their `name` and `description` in the interface language), then custom formats (`report.templates`) |
| `correlate` | `id` | `null` (refused while a correlation of the meeting is queued or running; one `steno://meetings`) |
| `export_meeting` | `id, format?: "markdown" \| "txt" \| "srt" \| "vtt" \| "docx", language?: string` | `string` (full Markdown by default, with a "Notes taken during the meeting" section before the transcript: the user's notes as typed, without those of an aside, their headings two levels down, each followed by the last two sentences said in the 30 s before it; `txt`/`srt`/`vtt`: transcript only; `docx`: a Word file in base64, holding the title, date, participants, summary, the actions as a table and the user's notes, without the transcript or any aside). Fixed headings, reference status and speaker labels in the interface language, as the interface shows them (`Moi` → "Me", `Eux-2` → "Speaker 2"; a speaker's name as given); the summary stays as written. The automatic export and `khairan export` follow it too. With `language`, `markdown` and `docx` hold that stored translation of the summary, everything else staying as it is; `txt`, `srt` and `vtt` hold the transcript's translation in that language, with the same sentences, order and times, a sentence not written yet staying in the original, and speaker labels and the separator in French for `fr`, in English for the others. A language with nothing stored is refused. The automatic export, `khairan export`, `.khairan` files, `khairan mcp`, search and prompts only ever hold the originals |
| `save_export` | `id, format, language?: string` | `string \| null` (app: « Enregistrer sous… » ("Save as…") window, then write; null if cancelled or outside the app) |
| `export_meeting_file` | `id, transcript?: boolean` (default `false`), `password?: string` | `string`: the meeting as a `.khairan` file, in base64 (see "`.khairan` files" below), protected by `password` when one is given ("Protected files" below). Gives the meeting its share id the first time. Refused for a confidential meeting, for a planned or live one, and for a password of fewer than 8 or more than 1,024 characters (checked first: no share id is given then) |
| `inspect_meeting_file` | `data: string` (base64, 32 MB at most, plus 77 bytes for a protected file), `password?: string` | `SharePreview`: what the file holds, of either kind (a meeting, or a project: "`.khairan` files", Project files), and the local meetings (and project) it already is; nothing is written. A protected file without `password`: `PasswordRequired` (code `password_required`); with a wrong one, or a damaged file: « mot de passe incorrect ou fichier endommagé » (`Failed`). A plain file ignores `password` |
| `import_meeting_file` | `data: string` (base64, 32 MB at most, plus 77 bytes for a protected file), `password?: string, projectId?: number, confidential?: boolean, update?: boolean` | `ImportOutcome`: `created` (a new meeting), `existing` (already there, or merged into one of the user's meetings: nothing written) or `updated` (with `update`, a newer export of a meeting imported or merged before; see "`.khairan` files", Merge). Refused, writing nothing, for an unknown or archived project, for a project file (« ce fichier Sténo contient un projet, pas une réunion »: `import_project_file` imports it), and for a protected file without its password or with a wrong one (as `inspect_meeting_file`) |
| `merge_meeting_file` | `data: string` (base64, 32 MB at most, plus 77 bytes for a protected file), `meetingId: string`, `password?: string` | `MergeOutcome`: the meeting file merged into the user's meeting `meetingId` instead of becoming a new meeting ("`.khairan` files", Merge): the data in one transaction, then a new summary queued as `regenerate_report` queues one. Refused, writing nothing, for a project file, for a file that already is one of the user's meetings (« ce fichier est déjà cette réunion », « ce fichier est déjà une autre réunion : ouvrez-la ») or was merged into another one, for an unknown meeting, a live or planned one, one whose summary is being written, a non-confidential meeting when the file's title has an excluded word, and for a protected file without its password or with a wrong one (as `inspect_meeting_file`). One `steno://meetings` |
| `save_meeting_file` | `id, transcript?: boolean` (default `false`), `password?: string` | `string \| null` (app: "Save as…" window — default name `<meeting id>.khairan`, `.khairan` filter — then the file written by the core, the same as `export_meeting_file`'s, with the same refusals checked once the path is chosen, a password's length before the window opens; the path, or null if cancelled or outside the app). The binary counterpart of `save_export` |
| `open_meeting_file` | `path: string, password?: string` | `OpenedMeetingFile`: the `.khairan` file at `path` read by the core, of either kind, and what it holds (as `inspect_meeting_file`, with the same `password` refusals); `data` is the file as read (still protected: the import takes the same password); nothing is written. Only a regular file named `*.khairan` (any case) is read, 32 MB at most, plus 77 bytes for a protected file (see "`.khairan` files", Opening a file) |
| `take_opened_files` | — | `string[]` (app: paths of the `.khairan` files the OS asked Sténo to open since the last call, oldest first, taken once; `[]` outside the app) |
| `pick_recording` | — | `string \| null`: the audio or video file picked in the system's file dialog (app), `null` when cancelled; `null` outside the app (the interface asks for the path) |
| `inspect_recording` | `path: string` | `RecordingPreview`. Refused for a path that is not that of a recording Sténo imports (§9, Imported recordings); nothing is read but the file's name, size, dates and the header that dates the recording, nothing is written |
| `import_recording` | `path: string, title?: string, startedAt?: string, projectId?: number, confidential?: boolean, context?: string` | `RecordingImport` (`running`): the recording is transcribed in the background by a sidecar of its own (§2, Recording import) at the project's language (else the settings' end-of-meeting language, else the interface's), the speakers told apart, then saved as a done meeting in one transaction: sentences on channel `them`, `Eux-1`, `Eux-2`… when two speakers or more were found, `context` as the meeting's context, titled `title` (the file name's when empty) and starting at `startedAt` (RFC 3339; the file's creation date when empty). Confidential when asked, when the project is, or when the title has an excluded word: confidential from the start (D-001). No summary is written: the user asks for one. Progress and the end come as `steno://recording-import`, then `steno://meetings`. The original is never copied; the temporary decoded audio is removed. A file Sténo cannot read ends `failed` with the reason (unsupported format, damaged, protected, no sound, no speech) and no meeting. Refused, starting nothing, for a path refused by `inspect_recording`, an invalid date, an unknown or archived project, a missing audio engine, while another import runs (one at a time), or while a meeting is being listened to, here or in the app next to the CLI (a second sidecar would load the speech models again and slow live transcription): import once listening has stopped. Starting to listen cancels the import running, at once (the capture never waits for its sidecar to stop): it ends `cancelled` with `cancelled_by: "listening"`, no meeting, no file left, and a system notification (« L'import de « <file> » a été annulé car l'écoute a démarré. Relancez-le après la réunion. »); an import run by `khairan import` notices the app listening within 2 s (it checks for a live meeting and the app's heartbeat, as this refusal does) and stops the same way (exit code 1). On Linux and Windows, a format only `ffmpeg` reads ends `failed` with « install ffmpeg to import Opus files » when it is not installed |
| `cancel_recording_import` | `id: string` | `null`: the import `id` stops if it is still running (`cancelled`, `cancelled_by: null`): no meeting, no file left |
| `pick_transcript` | — | `string \| null`: the transcript file (`.vtt`, `.srt`, `.txt`, `.md`) picked in the system's file dialog (app), `null` when cancelled; `null` outside the app (the interface asks for the path) |
| `inspect_transcript` | `path: string` | `TranscriptPreview`: the file read and parsed (§9, Imported transcripts); nothing is written. Refused for a path that is not that of a transcript Sténo imports, a file that cannot be read or decoded, or one holding nothing to import |
| `import_transcript` | `path: string, title?: string, startedAt?: string, projectId?: number, confidential?: boolean, context?: string` | `TranscriptImported`: the file becomes a done meeting, in one transaction: its sentences in order (on channel `me` with the label `Moi` for the user: `Me`, `Moi`, `Microphone`, or the profile's name; `Eux` for none or `Them`, `System`, `Speaker`…; the others `Eux-1`, `Eux-2`… in order of first appearance, their names kept as the speakers' names), timed from `startedAt` when the file gives times (untimed sentences have no `t0`/`t1` and the meeting's start as `ts`), a Markdown file's notes as notes (one per block, `source` `import`), the participants a file names (`participants` or `attendees`) as typed participants (`meeting_participants`, `source` `manual`), `context` as its context, its origin (`meeting_origins`, shown on its page; `kind` `granola` for a file that gives a Granola id or link, `file` otherwise). Titled `title` (else the file's, else its name's), starting at `startedAt` (RFC 3339; else the file's date, else its creation date) and lasting until its last timed sentence (else an estimate from its words, at least a minute). Confidential when asked, when the project is, or when the title has an excluded word. No audio: nothing to play or transcribe again. No summary is written: the user asks for one (the local model only for a confidential meeting, D-001). A file giving the id of a meeting already imported (`TranscriptPreview.existing`) returns it with `created: false` and writes nothing. Refused, writing nothing, for a path refused by `inspect_transcript`, an invalid date, an unknown or archived project. Then `steno://meetings` |
| `pick_transcript_batch` | `folder?: boolean` | `string \| null`: the folder of transcripts (`folder: true`) or the Granola export (`.csv`) picked in the system's dialog (app), `null` when cancelled; `null` outside the app (the interface asks for the path) |
| `inspect_transcript_batch` | `path: string` | `TranscriptBatchPreview`: the folder's transcript files, or the export's rows, read and parsed (§9, Transcript batches and Granola exports); nothing is written. A file or a row that cannot be imported is listed with its `error`. Refused for a path that is neither a folder nor a `.csv` file, or a CSV that is not a Granola export |
| `import_transcript_batch` | `path: string, keys?: string[], projectId?: number, confidential?: boolean` | `TranscriptBatchOutcome`: each item of `keys` (every item when empty or absent) becomes a done meeting as with `import_transcript` (its title and date from the file or the row, else the file's name and creation date, or « Note Granola N »), each in its own transaction, in `projectId`, confidential when asked, when the project is or when its title has an excluded word. An item already imported (same `kind` and id) is counted in `existing` and left as it was; one that fails is reported in `failed` and the others are imported. Refused, writing nothing, for a path refused by `inspect_transcript_batch`, an unknown or archived project. Then `steno://meetings`, once, when a meeting was created |
| `pick_memo_import` | `folder?: boolean` | `string \| null`: folder (`folder: true`) or note file/archive (`.md`, `.markdown`, `.txt`, `.zip`) picked in the system dialog (app), `null` when cancelled or outside the app (main window only) |
| `pick_memo_sync_folder` | — | `string \| null` (#1245): folder picked in the system dialog to link with notes (`link_memo_folder`) (app), `null` when cancelled or outside the app (main window only) |
| `pick_calendar_file` | — | `string \| null`: the `.ics` file picked in the system's file dialog (app), `null` when cancelled or outside the app (main window only) |
| `inspect_memo_import` | `path: string` | `MemoImportPreview`: reads a `.md`/`.markdown`/`.txt` file, a folder (Obsidian vault, Apple Notes Markdown export…) or a `.zip` archive without writing anything (§9, Note imports). Lists each note with its title, normalized RFC 3339 dates, tags, intra-import links, unresolved links, referenced attachments, existing memo id or localized `error`. Refused for an invalid, missing or unsupported path, or an invalid/oversized `.zip` (main window only) |
| `import_memos` | `path: string, keys?: string[], projectId?: number, folderId?: number, confidential?: boolean` | `MemoImportOutcome`: imports each chosen item of `keys` (every importable item when empty or absent) as a note (`source = "imported"`) in two passes: each note is inserted in its own transaction with its original RFC 3339 `created_at`/`updated_at`, cleaned tags and `memo_origins` row (already-imported files are skipped without overwriting), in the folder matching its path in the import, below `folderId` when given (#1243: the notes take that folder's project; a `projectId` given too must be that one) or at the root of `projectId` (#1221, §9 Note imports); pass 2 stores referenced attachments via `memo_files` and rewrites intra-import note links (`steno:note/<id>`) and attachments (`steno:file/<id>`) without changing `updated_at`. Pre-existing `steno:` links are neutralized before conversion. Refused, writing nothing, for a path refused by `inspect_memo_import`, an unknown/archived project, an unknown folder (« dossier introuvable ») or a `projectId` that is not the folder's (« ce dossier n'est pas dans ce projet »). Emits one `steno://memos` (`many`) when at least one note was created (main window only) |
| `recording_import` | — | `RecordingImport \| null`: the import in progress, or the last one since the app started |
| `preview_share_selection` | `meetingIds?: string[], projectIds?: number[]` (exactly one of them) | `SelectionShare`: what sharing these meetings, or these projects, at once would do now ("`.khairan` files", Archives): how many files, the items left out with their reason (a confidential, planned or live meeting, a confidential project, an unknown id) and, for projects, the meetings left out of their files. Nothing is written. Ids: [Selection ids](#selection-ids) (§9) |
| `export_selection_archive` | `meetingIds?: string[], projectIds?: number[]` (exactly one), `transcript?: boolean` (default `false`), `password?: string` | `SelectionArchive`: the archive in base64, its proposed name, and what was left out (each item checked again as its file is written). Gives each item shared its share id the first time. Refused for a password of fewer than 8 or more than 1,024 characters (checked first: nothing gets a share id then), when nothing can be shared (« aucun élément à partager »), over the archive's limits, and as `export_meeting_file` / `export_project_file` refuse a file otherwise |
| `save_selection_archive` | as `export_selection_archive` | `SavedSelectionArchive \| null` (app: "Save as…" window — default name `khairan-reunions-<date>.zip` or `khairan-projets-<date>.zip`, `.zip` filter — then the archive written by the core, the same as `export_selection_archive`'s, with the same refusals checked once the path is chosen, a password's length before the window opens; where it was written and what it holds, or null if cancelled or outside the app) |
| `inspect_archive` | `data: string` (base64, 32 MB at most), `password?: string` | `ArchivePreview`: each `.khairan` file of the archive and what it holds, as `inspect_meeting_file` says it (the local meetings and project it already is), or why it cannot be read; nothing is written. An archive holding a protected file, without `password`: `PasswordRequired` (code `password_required`); a password that does not open its first protected file: « mot de passe incorrect ou fichier endommagé » (`Failed`) |
| `import_archive` | `data: string` (base64, 32 MB at most), `password?: string, projectId?: number, confidential?: boolean, update?: boolean` | `ArchiveImportOutcome`: each file imported in its own transaction ("`.khairan` files", Archives): a meeting file as by `import_meeting_file`, into `projectId` (none: no project); a project file as by `import_project_file`, into the project already imported from a file of the same project when it is not archived, otherwise into a new one; `confidential` and `update` as there. A file that cannot be read, or whose import fails, is listed with its reason and nothing of it is written; the others are imported. Never merged. One `steno://meetings` at the end, when something was written. Refused, writing nothing, for an unknown or archived `projectId`, and as `inspect_archive` refuses the archive |
| `print_window` | — | `null` (app: prints the window, hence PDF, on a Mac without any margin but those the page gives; outside the app: `window.print()` in the interface) |
| `capture_window` | `action: "open" \| "ready" \| "close"` | `null` (app only: the quick capture window, see above; `ready` and `close` act only when the `capture` window calls them; nothing outside the app) |
| `open_main` | `route?: string` | `null` (app: shows the main window with the Dock icon and opens `route` in it; called by the menu bar panel; outside the app the UI navigates by itself) |
| `search` | `query, projectId?: number, tag?: string` | `SearchHit[]`: the 5 latest of the meetings found by their title (`title`: at most 100, the latest first; each word searched for is how a word of the title starts, accents and capitals aside; the user's own search only: never in what the agent or the MCP server reads), then at most 100 sentences (`segment`), then at most 100 notes (`note`, none typed during an aside; `ts`: when it was started), then at most 100 summary hits (`report`), then at most 100 extracts found by their title or comment (`extract`, the user's own search only: never in what the agent or the MCP server reads), then the other meetings found by their title (those of a weekly meeting all have the same one, and would hide what was said), then at most 100 notes outside meetings found by their title or body (`memo`, `meeting_id: ""` and `memo_id`, `title` null when the note has none, `started_at`: when it was last changed; confidential notes included, and like extracts the user's own search only: never in what the agent or the MCP server reads), then at most 100 files attached to them found by their name or text (`memo_file`, under their note: `memo_id` and its `title` and `started_at`, with `file_id` and `file_name`; from their own index, never mixed into the notes' one, so `list_memo_summaries { query }` never finds a note by its attachments; the user's own search only), each kind but the titles by relevance, not by date. With `projectId`: that project's meetings and notes only; with `tag`: the meetings and notes with that tag only (as the `tag` of `list_meetings`). The search screen says when a kind reached 100 and shows the date range of the earliest and latest meeting found |
| `list_actions` | `filter: { status?, owner?, from?, to?, projectId?: number }` | `Action[]`, with `said_done` and `ask_again` (#1664). A word of an action, for `ask_again`: its own meeting, another one whose summary, written on this computer, speaks of it, `keep_action`, `leave_action_open` or a due date changed by hand. An action with a `said_done` is not asked about |
| `set_action_status` | `id: number, status` | `null` |
| `list_note_boxes` | `filter?: { status?: "open" \| "done", projectId?: number, after?: MemoCursor, limit?: number }` | `NoteBoxesPage` (#1324): the checkboxes written in notes outside meetings, gathered by note, the most recently changed note first, the boxes in text order. A box is a task item as the note editor shows one (any list marker, nested, in a quote; never in a code block), read from the body when asked. Left out: an item without words; one that starts with a reference to an action that exists (#1097: listed by `list_actions`); confidential notes (their flag or their project's) and notes in the trash. `status` keeps the unticked or ticked boxes; `projectId` the notes of that project. `limit` notes (20 by default, 200 at most); `after`: the `next` of the previous page. Per note, the first 20 boxes and in `more` how many others it has. `confidential_left_out` (first page only): a confidential note holds such a box |
| `tick_note_box` | `id: number, revision: number, line: number, text: string, done: boolean, writeId?: number` | `MemoSummary` (#1324): sets the mark (`[ ]` or `[x]`) of the box of line `line` (from 1) of the note, as an `update_memo` of its body made on `revision` (same history, events and `writeId`). When the note is no longer at `revision`, or that line is not a box whose words read `text`, nothing is written and the call fails with `memo_conflict`. An unknown or trashed note is refused |
| `update_action` | `id: number, text?: string, owner?: string, due?: string` | `null`: corrects what is given (#1290); an absent argument leaves the field as it is, an empty `owner` or `due` clears it. `text`: one line of at most 5,000 characters, empty refused (« le texte est vide »); `owner`: one line of at most 200; `due`: `YYYY-MM-DD` (« échéance attendue sous la forme AAAA-MM-JJ »). The status and sources stay; another text drops the agent's check. Only what differs is marked as corrected. No AI is asked, so a confidential meeting may be corrected. Refused while the meeting is being listened to, and for an unknown id (« action introuvable »). Events `steno://meetings` and, for a meeting with a summary, `steno://report`; its automatic export is queued again. The project status is not written again (no AI call) |
| `update_decision` | `id: number, text: string` | `null`: corrects a decision's text, also where an earlier decision it replaced quotes it (`replaced_by`). Bounds, refusals and effects of `update_action` |
| `remove_action` | `id: number` | `null`: removes an action that was never agreed; a summary written again does not bring it back. Refusals and effects of `update_action` |
| `restore_action` | `id: number` | `null`: brings back an action removed by `remove_action`, under its id, with its status, corrections and sources (the agent's check is not kept). Refusals and effects of `update_action` |
| `list_decisions` | `since?: string, projectId?: number` | `Decision[]` |
| `get_settings` | — | `Settings` |
| `save_settings` | `settings: Settings` | `Settings` |
| `export_settings` | — | `string` (TOML) |
| `import_settings` | `toml: string` | `Settings` |
| `detect_agents` | — | `AgentInfo[]` |
| `list_audio_devices` | — | `{ inputs: AudioDevice[]; outputs: AudioDevice[] }` (last list received from the sidecar; empty without a sidecar) |
| `list_models` | `provider: string` | `ModelInfo[]` (models the CLI offers; free input stays possible); `note` is in the settings' language |
| `test_agent` | `provider: string`, `model?: string`, `effort?: string` | `{ ok: boolean, message: string, duration_ms: number }` |
| `list_connectors` | — | `Connector[]` |
| `refresh_connectors` | — | `Connector[]` |
| `update_connector` | `id: number, useLive: boolean, useCorrelation: boolean` | `Connector` (unknown id: "connector not found") |
| `list_repos` | — | `Repo[]` |
| `add_repo` | `path, label?` | `Repo`. `path` must be a folder; its real path is stored, as people write it (`C:\Code` on Windows, never `\\?\C:\Code`: it is shown, and given to the agent). A folder already listed answers its existing entry (same `id`), unchanged: its label stays unless a non-blank `label` is passed, which renames it. A new entry without `label` is named after its folder. |
| `update_repo` | `repo: Repo` | `Repo` (unknown id: "repository not found"; refused when `path` is another listed repository's folder) |
| `remove_repo` | `id: number` | `null`. Also removes the id from every project's `repo_ids`, in the same transaction: a project that kept only this repository then reads none (`[]`, not `null`). Ids are never given again (`AUTOINCREMENT`). |
| `pick_folder` | — | `string \| null` |
| `check_wake_word` | `word, strict: boolean` | `WakeCheck` |
| `generate_variants` | `word` | `VariantCheck` |
| `check_variants` | `word, variants: string[]` | `VariantCheck` |
| `wake_detect` | `text` | `WakeDetect` |
| `wake_test_record` | `seconds?: number` (1–30, default 5) | `{ text: string }` |
| `doctor` | — | `DoctorItem[]` |
| `delete_all_data` | — | `null` (deletes the meetings, the notes outside meetings (with their tags, references and attached files: `files/`, and the copies opened from them), projects, repositories, connectors, `backups/`, `runs/`, temporary audio, empties `logs/`, then `VACUUM` + `wal_checkpoint(TRUNCATE)`; leaves the user's other devices first, as `device_sync_leave`: they keep their data; settings kept; the calendars added in Settings deleted too: `calendars.txt`, or `calendars-added.txt` on Linux, where `calendars.txt` is the user's own and stays ([§9](#calendars)); refused, before anything is deleted, while a meeting is being listened to: "stop listening before deleting everything"; what resists, a file that another program holds or a WAL that another process keeps from being emptied, does not keep the rest: everything else goes, then the answer is an error that names the first one, "your data is deleted, except this: …"). In the Windows app, WebView2 then forgets the pages opened, what was typed in them and the whole of their `localStorage`, where the page that asked puts the choices of display back: the answer waits for it, and is an error if it has not, once all the rest is gone. Once the data is gone, whether something else stays or not, emits `steno://data-deleted`, `steno://meetings` and `steno://memos` (without `id`) |
| `set_unsaved_changes` | `on: boolean` | `null` (app, main window: its page has changes not saved yet, Settings; while it does, the window is not destroyed when left hidden; outside the app: nothing) |
| `notes_saved` | — | `null` (app, main window: its answer to `steno://quitting`, once its open notes are saved; outside the app: nothing) |
| `log_ui_error` | `message` | `null` (written to logs/khairan.log) |
| `get_permissions` | — | `{ microphone, system_audio, accessibility, calendar: "granted" \| "denied" \| "unknown", available: boolean, platform, sound_server, session, global_shortcuts, app_command }` (asks the sidecar for the state again; `available` = sidecar started; system fields, optional: `platform` `macos \| linux \| windows \| other`, `sound_server` (« pipewire … », « pulseaudio 16.1 »…), `session` `x11 \| wayland`, `global_shortcuts` (registered global shortcuts), `app_command` (the app's command for desktop shortcuts, runtime key `app_shortcuts`)) |
| `request_permission` | `kind: "microphone" \| "system_audio" \| "accessibility" \| "calendar"` | `null` (macOS prompt shown by the sidecar; no effect if already answered) |
| `open_permission_settings` | `kind` | `null` (opens the permission's System Settings page; fixed addresses. Linux: sound settings — `gnome-control-center sound`, otherwise `pavucontrol` — for `microphone` and `system_audio`, an error for the others. Windows: `ms-settings:privacy-microphone` for `microphone`, `ms-settings:sound` for `system_audio`, an error for the others) |
| `complete_onboarding` | — | `null` (assistant finished or skipped: it no longer opens again) |
| `pause_meeting` | — | `null` (listening paused: the meeting goes on, nothing is transcribed; `LiveState.state = "paused"`) |
| `resume_meeting` | — | `null` (listening resumed) |
| `set_mic_muted` | `on: boolean` | `null` (microphone muted in Sténo: nothing you say is transcribed; restored at the end of the meeting; `LiveState.mic_muted`) |
| `list_projects` | `includeArchived?: boolean` | `ProjectSummary[]` (archived ones last, only with `includeArchived`; otherwise the most recently used first: by `last_meeting_at`, a planned meeting does not count) |
| `get_project` | `id: number` | `ProjectDetail` |
| `create_project` | `name` | `ProjectDetail` (name trimmed, 120 characters at most, refused when empty) |
| `update_project` | `id: number, name, context?: string, template?: string \| null, language?: string \| null` | `ProjectDetail`: name, base context (free text, 60,000 characters kept; left out: unchanged), report format of the project's meetings (`null` = the settings' default) and their spoken language (one of the retranscription languages, `null` = the settings'; an unknown code is refused). The language is read when it is used: sent to the sidecar when listening starts (`start.language`, instead of the settings' language), used by the end-of-meeting retranscription (unless it is `off` in the settings) and for the summary, regenerated ones included (another language than French or English: same structure, headings translated, each followed on its line by its English heading in an HTML comment, `## Offene Fragen <!-- Open questions -->`, the marker Sténo reads the summary back by: open questions carried to the next meeting, project brief, decisions and actions without a JSON block, export, report layout). The project's format applies to a meeting without a format of its own, before the last meeting with the same title's. A report of one of its meetings still waiting for the context delay is pushed back (≥ 30 s), as after any context change |
| `set_project_settings` | `id: number, settings: { repoIds: number[] \| null, connectors: string[] \| null, correlation: "off" \| "on_demand" \| "auto" \| null, confidential: boolean, retentionDays: number \| null, agent?: { search, summary, quick: { agent, model, effort } } \| null }` | `ProjectDetail`. `agent`: agent, model and reasoning effort per use for the project's meetings (all their runs: live requests, summary, correlation, recaps); a use whose agent is set takes the project's model and effort, a blank field keeps the settings'; unknown agents, invalid models and invalid efforts are refused, all blank = no project agent. Every field but `agent` is required (`null` when it sets nothing), and an unknown field is refused, in `agent` too. The connectors of the project's search agent apply, still only those whose write tools it can block. Settings that **narrow** the global ones for the project's meetings, never widen them: the readable repositories and connectors of their agent runs (live requests, correlation) are those checked in Settings **and** kept by the project (unknown ids and names are dropped, the names being those of the search agent these settings lead to, kept as they are while its connectors were never listed; `null` = all of them); the correlation mode replaces the meeting's (Settings → Correlation « off » still wins); a confidential project makes all its meetings confidential (at once, with its pending work cancelled), a meeting created in it or joining it too, and a meeting of a confidential project cannot be made non-confidential (unticking the project leaves its meetings confidential); transcript retention in days, refused when longer than `privacy.transcript_retention_days`. Emits `steno://meetings`, and `steno://memos` (without `id`) only when notes were made confidential |
| `set_project_archived` | `id: number, on: boolean` | `null`: an archived project leaves the pickers and the default list; its meetings keep it, no new meeting can join it |
| `delete_project` | `id: number, deleteMeetings?: boolean, trashMeetings?: boolean` | `null`: the project and its documents are deleted; its meetings are detached, or deleted with `deleteMeetings` (refused while one of them is live), or, with `trashMeetings` too, moved to the [trash](#meetings-trash). Those already in the trash stay there and come back without a project; its jobs and questions, queued or running, are cancelled |
| `preview_delete_projects` | `ids: number[], deleteMeetings?: boolean` | `BulkOutcome<number>`: what `delete_projects` would delete and leave out now, with `meetings`; nothing is deleted |
| `delete_projects` | `ids: number[], deleteMeetings?: boolean, trashMeetings?: boolean` | `BulkOutcome<number>`: each project deleted as by `delete_project`, its meetings detached, or deleted with `deleteMeetings`; with `deleteMeetings`, a project with a meeting being listened to is left out (`live`); an unknown id is left out (`not_found`), and so is a project whose deletion fails (`failed`), the others still being deleted. `meetings`: meetings of the deleted projects. One `steno://meetings` at the end, when something was deleted. `ids`: [Bulk deletion ids](#bulk-deletion-ids) (§9) |
| `add_project_file` | `id: number, name, data` (base64, 20 MB max) | `ProjectFile`: document of the base context, text extracted as for `add_context_file`. With each report of the project's meetings, the meeting's own documents come first within the 150,000 characters of documents; the project's get what is left, up to `doc_limit` (100,000) |
| `delete_project_file` | `fileId` | `null` |
| `list_project_reports` | `id: number` | `ProjectReport[]`: current report of each of the project's meetings (confidential ones excluded), newest meeting first |
| `set_meeting_project` | `meetingId, projectId?: number \| null` | `null`: attaches the meeting to a project (`null` detaches it), live or finished; a report not written yet uses the new project's context and format. Refused towards an archived project. With a project, the report request carries « Contexte du projet » (text and documents, data blocks) before the meeting's context, which wins when they disagree, and what earlier, non-confidential meetings of the project left open: their open actions (30 at most, with their id) and the open questions of the latest earlier report. The summary then gets « ## Depuis la dernière fois » (« Since last time » in English), and an action of the meeting that restates one of those open actions carries `"continues": <id>` in the final JSON block: it is not created again, the earlier action stays open and takes the new due date if one is given, which a new version of the earlier meeting's summary keeps (`actions.due_restated`, migration `020`) |
| `suggest_projects` | — | `ProjectSuggestion[]` `{key, name, project_id, meetings: [{id, title, started_at}]}`: finished meetings without a project whose titles were given (user, calendar, call window; not inferred) and match once dates and numbers are left out (normalized title `key`), 2 meetings at least, largest series first (20 at most). `name`: the most frequent spelling of the title without dates nor call app suffix; `project_id`: a non-archived project with the same name, which the meetings would join. Nothing is attached: the user reviews the meetings first. Dismissed series are left out |
| `set_meetings_project` | `meetingIds: string[], projectId?: number \| null` | `number`: meetings whose project changed (same rules as `set_meeting_project`) |
| `export_project` | `id: number` | `string`: project template as TOML (`steno_format = 1` first, then `name`, `context`, `template`, `language`, `correlation`, `confidential`, `retention_days`, `[agent.search\|summary\|quick]`; the agent is named when the project sets one, or next to a model or an effort). Repositories, connectors, documents, meetings and dates are never in it |
| `agent_capabilities` | — | `AgentCapabilities`: what the agents of the settings can do. The interface greys out the agent features from `agent_features` (never from its own reading of the settings) |
| `local_model_status` | — | `LocalModelStatus`: the catalogue of local models, the one chosen, which ones this machine can run, the download in progress |
| `download_local_model` | `id: string` | `LocalModelStatus`: starts downloading a model of the catalogue (nothing if it is there; refused while another one downloads). Progress by `steno://local-model`; when the network stops it or goes silent, it goes on by itself from where it was, until several attempts in a row bring nothing; the SHA-256 is checked before the file is kept |
| `delete_local_model` | `id: string` | `LocalModelStatus`: deletes the model's file, or stops its download |
| `merge_projects` | `from: number, into: number` | `ProjectDetail` (`into`): the meetings of `from` move to `into` with their actions and decisions (confidential if `into` is), its documents and history questions follow, its base context is added after `into`'s, then `from` is deleted. `into` keeps its name and settings. Refused into itself, into an archived project, from a confidential project into one that is not, or when the base context would exceed 60,000 characters or the documents 100,000 (`doc_limit`). One transaction: a refused or failed merge changes nothing. The status of `into` is forgotten |
| `export_project_markdown` | `id: number` | `string`: the whole project as one Markdown document, for the user (a local export, nothing sent anywhere; confidential meetings are left out, as from the automatic export: their summaries, actions and decisions, and a decision they replaced still stands): base context, status, pending actions with their checks, done actions, standing then replaced decisions, and every summary oldest first (headings moved down under `### <title> — <date>`) |
| `import_project` | `toml` | `ProjectDetail`: a new project from a template. As for team settings, an import never widens the user's choices: `correlation = "auto"` becomes `on_demand`; the `agent` of a use is never imported, and its `model` and `effort` are only kept when the template names the agent and it is the user's own for that use; a retention longer than the settings' is shortened to theirs, and left out when the settings keep everything; unknown formats and languages, invalid models and efforts are dropped; invalid TOML or a missing name is refused, and nothing is created. Size, format version, name and context: [Project template import](#project-template-import) (§9) |
| `preview_project_file` | `id: number` | `ProjectFilePreview`: what the project's `.khairan` file would hold now: how many meetings, and those left out (confidential, or being listened to; planned meetings are neither in the file nor listed). Nothing is written. Refused for an unknown or confidential project. The share window names the meetings left out before anything is written |
| `export_project_file` | `id: number, transcript?: boolean` (default `false`), `password?: string` | `ProjectFileExport`: the project as a `.khairan` file, in base64 ("`.khairan` files", Project files), protected by `password` when one is given, and the meetings left out of it. Gives the project and each meeting in the file its share id the first time. Refused for an unknown or confidential project (also when it becomes so while the file is written), when one of its meetings becomes confidential while the file is written, for more than 2,000 meetings or a file over the size limits, and for a password of fewer than 8 or more than 1,024 characters (checked first: nothing gets a share id then) |
| `save_project_file` | `id: number, transcript?: boolean` (default `false`), `password?: string` | `string \| null` (app: "Save as…" window — default name `<project name in lowercase ASCII words joined by ->.khairan`, `projet-<id>.khairan` without a letter or a digit, `.khairan` filter — then the file written by the core, the same as `export_project_file`'s, with the same refusals checked once the path is chosen, a password's length before the window opens; the path, or null if cancelled or outside the app) |
| `import_project_file` | `data: string` (base64, 32 MB at most, plus 77 bytes for a protected file), `password?: string, projectId?: number, confidential?: boolean, update?: boolean` | `ProjectImportOutcome`: a project file imported in one transaction, into `projectId` (an existing project, which keeps its settings), or without it into a new project made of the file's template, narrowed as `import_project` does (`project_created`); each meeting `created`, `existing` (already there, the user's own or imported before: neither duplicated nor moved) or `updated` (with `update`, a newer export of a meeting imported before). `confidential`: the new project and the new meetings. Refused, writing nothing, for an unknown or archived project, for a meeting file (« ce fichier Sténo contient une réunion, pas un projet »), and for a protected file without its password or with a wrong one (as `inspect_meeting_file`) |
| `check_project_actions` | `id: number` | `null`: queues a `check_actions` job (see `jobs.type`); refused with the reason when it cannot run |
| `dismiss_action_check` | `id: number` (action) | `null`: clears the agent's check of the action; the action is unchanged |
| `leave_action_open` | `id: number` (action) | `null`: the user leaves open an action said to be done (#1664): what the meetings said of it so far suggests nothing any more, even when their summaries are written again, an agent's check that says `done` goes too, and it counts as kept. The action is unchanged |
| `keep_action` | `id: number` (action) | `null`: the action still stands: no `ask_again` for 30 days. The action is unchanged |
| `refresh_project_status` | `id: number` | `null`: queues a `project_status` job; refused with the reason when it cannot run or one is pending |
| `apply_context_proposal` | `id: number, proposal?: string` | `ProjectDetail`: the base context replaced by the agent's proposal, which is then cleared; refused when it is no longer `proposal` (the one the user read) |
| `dismiss_context_proposal` | `id: number` | `null`: clears the proposal; the base context is unchanged |
| `restore_decision` | `id: number` | `null`: a decision marked as replaced stands again |
| `link_calendar_series` | `meetingId: string, link: boolean` | `number`: links the calendar series of the meeting's recurring event to the meeting's project (refused without a series or a project, or into an archived project), and brings the series' meetings without a project into it (count returned); `link: false` unlinks it. Later occurrences join the project when they are planned from the calendar or linked to a meeting when listening starts; one that joins a confidential project becomes confidential |
| `unlink_calendar_series` | `series: string` | `null`: the series no longer brings meetings into its project (those already in it stay) |
| `list_calendar_sources` | — | `CalendarSource[]`: the entries of `calendars.txt`, then on Linux of `calendars-added.txt` ([§9](#calendars)), in their order, never their address nor their path; reads the calendars to give their state (a few seconds at most). Main window only; refused on a phone |
| `add_calendar_source` | `source: string` (an `https://` or `webcal://` address, or the path of a `.ics` file of this computer) | `CalendarSource[]` (no state yet). Refused, without repeating `source`: empty, `http://` or another scheme, a user name or password, a network or device path, already listed (on Linux, a line of `calendars.txt` past the 100 that are read does not count), list full. Main window only; refused on a phone |
| `remove_calendar_source` | `id: string` | `CalendarSource[]`; an unknown `id`, or on Linux that of a line written by hand, changes nothing; on Linux, a calendar that is in both lists stays, `by_hand` now true. Main window only; refused on a phone |
| `meeting_brief` | `meetingId?: string, eventId?: string` (one of the two) | `ProjectBrief`: what to recall before the planned meeting `meetingId`, or before the calendar event `eventId` (that of its planned meeting once there is one), no AI call. A meeting of a project, or an event of a series linked to one: as `project_brief`. Otherwise the previous meeting is the latest of the same calendar series held before it; without a series, the latest one whose invited people are exactly the same (a person as `get_person` knows them: names compared without case, accents and punctuation, merged spellings included); no invited person known, none; `same_invitees` then says so. The invited people of the meeting being prepared are its participants, as corrected by hand, plus those of its calendar event who declined (when the event is still in the calendar read; none left: nobody, and nothing to recall). Refusals are not recorded: an earlier meeting is compared by the participants it kept, so one where somebody had declined counts as a meeting without them — it can be recalled for a meeting that invites only the others, and not for one that invites everybody again. Never a planned, live or confidential meeting, nor one in the trash. `decisions` and `questions` are those of `last_meeting` (`questions` is "" when its section only says there are none, « - Aucune » and the like; a line with a question mark, the Greek one included, is a question); `actions` are every open action of all the meetings so matched, latest meeting first, without the limit of 30. Empty when there is nothing to go by |
| `project_brief` | `id: number, meetingId?: string` | `ProjectBrief`: before a meeting of the project (`meetingId`: the planned meeting being prepared; none: the next one), no AI call. The last meeting that took place before it (not planned, not live, not confidential), its standing decisions and its summary's open questions, and the project's open actions (not from confidential meetings, up to 30) with their checks |
| `suggest_project` | `title?: string, meetingId?: string` | `number \| null`: likely project of a meeting about to start (`title`: the call's or the one typed) or just started without a project (`meetingId`). First the latest meeting (planned ones included) with the same normalized title in a non-archived project; for a started meeting, then the habit (2 meetings or more of one project on the same weekday, within 30 minutes, from the same call app). Nothing is attached: the UI preselects it before starting, or offers it while listening. `null` for a meeting that already has a project |
| `dismiss_project_suggestion` | `key` | `null`: that series is no longer suggested (runtime key `project_suggestions_dismissed`) |
| `delete_segment` | `id: number` | `null` (sentence never said, removed; event `steno://segment_deleted`) |
| `edit_segment` | `id: number, text: string \| null` | `Segment`: corrects the sentence's text by hand (`text`, at most 20,000 characters, cleaned as a multi-line text and trimmed; empty refused: « la phrase est vide : supprimez-la plutôt »), or restores the text it was transcribed with (`text: null`, or the same text). The first correction keeps that text in `original_text`; its times, speaker, aside and echo marks never change. Refused while the meeting is being listened to (`live`). Event `steno://segment`; the meeting's automatic export is written again |

### Meetings' trash

A deleted meeting stays 30 days (`MEETING_TRASH_DAYS`, no setting) in the trash (#1258, D-022).

- **Invisible everywhere else**, with what hangs on it: every list, search, export, count, suggestion, prompt and `khairan mcp` reads the `live_*` views (§1), and asked by its id it answers like an unknown meeting. A reference to it in a note resolves as `deleted`, and comes back with it. A new query reads the views: a test (`db/trash_tests.rs`) fails on a direct read that is not listed there with its reason.
- **What still reaches it**: confidentiality (its own, its project's, what cites it), the transcript and audio retentions (the settings', then the project's), « Delete everything », the permanent deletion, the encoding of audio it was already asked to keep, and the id of a new meeting (never given again).
- **AI**: its jobs and requests are cancelled and none can be queued. A summary being written is dropped (`processing` becomes `done`); it is not queued again by a restoration.
- **A text a phone has not finished** ([§2](#recorder-inside-the-phone-app-crateskhairan-audio-phone)) stops being written at once. Its recording, the only
  trace of the rest, stays whatever the audio retention says, and goes with the permanent deletion. A restoration queues
  the text again, from its last sentence.
- **Permanent deletion** (`permanently_delete_meeting`, `empty_meeting_trash`, `delete_meeting`, `delete_meetings` and so `khairan meetings delete`, or 30 days past, by the maintenance pass, without a notification) removes what `delete_meeting` removes and marks backups outdated.
- **Importing** again a `.khairan` file of a trashed meeting, or a transcript with the same id, restores it rather than making a second one. An audio or video recording imported again makes a new meeting, as it does for a meeting that exists. Merging the file of a trashed meeting into another one is refused (restore it first).

### Remembered voices

D-027 in `docs/decisions.md`, figures from `docs/spikes.md`, S7. Off by default
(`privacy.remember_voices`). The core keeps them in files of their own in the data folder
(`voices/`, [Inputs](#remembered-voices-files)), never in the database: no backup, `.khairan` file,
export, `khairan mcp` answer, prompt, device sync or company server holds them. No answer of a
command contains a voiceprint, and none is logged.

- **Asked for** ([§2](#voiceprints)) at the end of a meeting and for an imported recording, only
  with the switch on and the meeting not confidential (its switch or its project's). A meeting held
  in the room is read on the microphone: with one aside, nothing is kept from it.
- **Whose**: a voiceprint belongs to a label of the meeting (`Eux-1`, or `Eux` for a single voice)
  only when that voice's sentences all ended under it and no other voice's did. At least 30 s of
  speech, to remember as to propose. Never for « Moi » or for the user's own name.
- **What waits for a name**: those voiceprints, 7 days at most from the moment the voices were told
  apart. Compared once with the remembered people when they arrive: a person is proposed from 0.65
  (product of unit vectors of the same model) when the next one is 0.05 or more behind, for one
  voice of the meeting at most, the closest, and never for a voice that has a name. Nothing is
  applied until the user accepts.
- **A remembered person** is a name, compared without case, accents and punctuation. Their
  voiceprint is the mean, at unit length, of their samples of one model: the last five meetings
  where the user confirmed the name (by their start). A name confirmed by hand, only:
  `rename_speaker` with `rememberVoice` creates the person or adds a meeting; without it, a
  remembered name adds a meeting only when the voice is at least 0.5 close. A name ending in `?`
  (a summary's proposal) and the names of an import, a share or another device confirm nothing.
  A name changed takes back the sample of that meeting and label; a person without a sample goes.
- **Named during the meeting**, before the voiceprints exist: the same rules once they do, without
  the box.
- **Deleted**: what waits, with a meeting deleted for good (the trash keeps it, unread, within its
  7 days); what waits **and** the samples learnt from it, when a meeting becomes confidential, by
  any path; all of it by « Delete everything ». A meeting deleted does not remove a remembered
  person: the user removes them from the list. At start, with the maintenance and after a
  restoration, a pass removes what should not be there (unknown or confidential meeting, too old,
  a name corrected on another device) and, with the switch off, everything that waits.
- A proposal that arrives emits `steno://transcript` and `steno://meetings`.
- **On a phone** (§11) nothing of this exists: the switch is refused, no command of this section
  answers, and a diarization is asked for no voiceprint.

### Kept meeting audio

D-004 in `docs/decisions.md`. Opt-in, off by default: per meeting (`set_keep_audio`) and as the
default for new meetings (`privacy.keep_meeting_audio`, §4). `LiveState.keep_audio` says it is on
for the meeting being listened to.

- **What is kept**: when the meeting ends (a stop, a quit, a shutdown or the recovery of a crash
  alike), the core mixes its two recordings (`me.wav` and `them.wav`, §2) into one 16 kHz mono
  track with the **microphone silent** over every aside of
  [the recording's journal](#the-recordings-journal), from 0.8 s before it starts (the 0.3 s margin,
  plus the 0.5 s a recording may run behind the clock: a shorter gap in the sound is not filled) to
  0.3 s after its noted end (no time removed, the call still heard), **cuts** every aside sentence
  (`segments.private`) with 0.3 s on each side (removed, not muted: `MeetingAudio.cuts`), and
  encodes it into the data folder's `audio/<meeting id>.<ext>`
  (mode 600): AAC in `.m4a` (`audio/mp4`, about 25 kbit/s) on macOS with the system's
  `/usr/bin/afconvert`, Opus in `.ogg` (`audio/ogg`, 24 kbit/s) on Linux with the first of
  `gst-launch-1.0` (GStreamer), `ffmpeg` and `opusenc` found (the `.deb` recommends
  `gstreamer1.0-tools`), and the mixed track itself, 16 kHz mono PCM in `.wav` (`audio/wav`, about
  115 MB an hour), on Windows, which has no encoder to call. Sentences a merge added from a received `.khairan` file (`segments.merged_from`)
  were never recorded here: `MeetingAudio.no_audio` lists them, and the interface never plays the
  audio at their time (it would be someone else's speech) but marks them « Pas d'audio pour ce
  passage ». Without an encoder, `state` is `failed` with the reason. The recording
  is kept until the audio is encoded, and while the meeting may still be resumed (then encoded
  again over the whole meeting); after that the usual audio retention applies. A meeting resumed
  after its recording was deleted keeps the audio kept before; when keeping is turned on only after
  such a resume, the silence before it (`recorded-from`) is cut. Either way, the sentences outside
  the kept audio are listed in `MeetingAudio.no_audio`, never played.
- **Never** for a confidential meeting or project: `set_keep_audio(id, true)` is refused, a new
  confidential meeting does not take the default, and a meeting that becomes confidential (by
  itself, its title, its project) loses its row and its file at once. An encoding that ends after
  that keeps nothing.
- **Deleted** with the meeting (`delete_meeting`, `delete_meetings`, `delete_project` with its
  meetings), by « Tout supprimer » (`audio/` removed), by the transcript retention (the settings',
  then the project's: the meetings whose sentences it deletes lose their audio), and by
  `set_keep_audio(id, false)` (« Supprimer l'audio »: transcript and summary stay). The maintenance
  pass (§1) encodes what an interrupted end left to do and removes the files no meeting names.
- **Never shared**: not in a `.khairan` file, an export (Markdown, Word, text, automatic export), the
  MCP server, a backup (the file is outside the database) or the API's data (`get_meeting_audio`
  gives its state, size, length and cuts, never the audio). Only the interface plays it: the main
  window of the desktop app reads `stenoaudio://localhost/<meeting id>` (a URI scheme the app
  serves only to that window, with `Range` support; CSP `media-src`), and `khairan serve` serves
  `GET /api/audio/<meeting id>` with its token (§7).
- **Playback**: a sentence at `t` (seconds, `Segment.t0`) plays from `t` minus the cut time before
  it. A `.khairan` file merged into the meeting (#562) never brings audio: its sentences are on the
  meeting's clock and play the meeting's own audio.

- **Audio of an extract** (#947, `save_extract_audio`): only when the user asks, written where they
  choose, never by itself, never in the extract's `.khairan` file, an export, the MCP server or the
  API's data. It covers the extract's time range, from its first sentence's `t0` to its last
  sentence's `t1` with 0.25 s on each side, mapped onto the kept file like playback (minus the cut
  time before each end): asides are already cut from the kept audio, so they are never in it. The
  time of every sentence listed in `no_audio` inside that range (merged from a received file, or
  outside the kept audio) is **cut out**, so the file never plays the wrong speech for a sentence;
  those sentences do not count for the range, and an extract made only of them is refused. Only
  the range is written, in the kept audio's format: on macOS `/usr/bin/avconvert` copies one piece
  without encoding it again (several pieces: each cut by `avconvert`, decoded by
  `/usr/bin/afconvert`, joined and encoded again as AAC); on Linux the first of `ffmpeg`,
  `gst-launch-1.0` and `opusdec` decodes the range (stopped after it), and the kept audio's encoder
  writes it as Opus; on Windows the range is copied from the kept WAV file, no tool needed. The pieces go to a private folder in the system's temporary folder, removed at
  once. Refused for a confidential meeting even if one had kept audio (it never does, D-004).

### `.khairan` files

A meeting, or a whole project (Project files below), shared with another Sténo user (`crates/khairan-format/`; what is shared is chosen, and merged, in
`crates/khairan-core/src/share/`). Sténo writes and reads
the file; the user passes it on as they like, nothing is sent anywhere. Files written before the rename
carry the `.steno` extension and are read the same way. Version 1 is a zip archive
(deflate) holding:

- `manifest.json`: `{ "format": "steno", "version": 1, "kind": "meeting" | "project", "exported_at": "<RFC 3339 UTC>",
  "app_version": "<version>", "sender": "<profile.name> | null", "transcript": bool, "meetings": ["<share_id>"] }`;
- `project.json`, in a `project` file only: `{ share_id (UUID), template: { name, context, template, language,
  correlation, confidential, retention_days, agent } }` (Project files below);
- `meetings/<share_id>.json`, one per listed meeting (one in a `meeting` file): `{ share_id (UUID), title,
  started_at, ended_at, call_app, summary: { markdown, provider, model } | null, refs: [{ kind, ref, title,
  url, verified: bool, note }], decisions: [{ text }], actions: [{ owner, text, due, status: "open" | "done",
  check: { status, evidence, url, checked_at } | null }], speakers: [{ label, display_name }],
  participants: [{ name }], segments: [{ ts, t0, t1, speaker, text }], notes: [{ ts, at_s, kind: "text" | "mark",
  text }], chapters: [{ segment, title }], tags: ["<tag>"] }` (`tags`: the sender's tags on the meeting, absent when it has none). `segments` and `notes` only when `transcript` is true; `chapters` (#1030) only
  with the transcript and a summary: the transcript's chapters, each at the sentence `segment` (its position in
  `segments`, from 0) (`notes`: the sender's notepad, its
  outline as typed, without the notes of an aside; `at_s` on the timeline of `t0`, may be `null`). `refs` are the summary's links to code and tools (`report_refs`, `ReportRef`
  without its `id`; `kind`, `ref`, `title`, `note` may be `null`); `check` is the agent's last check of
  the action (`ActionCheck`, `evidence` may be `null`).

Unknown fields are ignored (a later version 1 may add some); a higher `version` is refused with « this
file was made by a newer version of Sténo ». `refs`, `check`, `notes`, `chapters` and `tags` were added within version 1: a
file without them has no references, no checks, no notes, no chapters and no tags. An import, an update from a newer
file and a merge add the file's tags to the meeting (an extract's file has none), never removing the
recipient's own; the recipient may remove them afterwards. Read from a file, `tags` is a list of at most
1,000 strings (more is refused); each is cleaned as a typed tag (`set_meeting_tags`), and an empty one,
one longer than 40 characters once cleaned or a repeat is left out, never a reason to refuse the file;
the first 30 are kept, and no more than 30 in all on the meeting.

**Export** (`export_meeting_file`, `khairan export <id> --format khairan [--password-file <file>]`,
protected by a password when one is given: "Protected files" below): refused for a confidential
meeting (a meeting of a confidential project is), also when it becomes confidential while the file is
written, and for a `planned` or `live` one. The transcript has no private sentence and no echo. The
user's own voice (speaker `Moi`, or channel `me` outside an in-person meeting) and the actions they own
(`Moi` or `Me`, whatever the case) take `profile.name`, or « Expéditeur » / "Sender" without one.
Renamed speakers take their name; the others keep their label (`Eux-3`), which the recipient's Sténo
shows in its own language. `speakers` is therefore written empty; read from a file, its entries rename those labels. Only standing decisions are written (a
decision replaced in a confidential meeting still stands). The summary's references are written only
when their link is an https link that passes the link check (`inbound::url`, 500 bytes): a reference
without one is left out entirely, since it may name something only the sender can reach. An action's
check is written when its `checked_at` is a readable time not more than 24 hours ahead of the clock
(a stored status other than `done`, `in_progress`, `not_started`, `unknown` is written as
`unknown`); its link only when it is such an https link (`null` otherwise). Their texts are written on one line and cut to the reading
limits below (`…` at the end); at most 500 references. Never the audio, questions, drafts,
meeting context, documents, notes typed during an aside or participants' emails; the other notes only
with the transcript. The meeting keeps its `share_id`
(`meeting_shares`) from one export to the next; an imported meeting keeps the one of its file. The
file is read back as the recipient will read it before it is returned.

**Reading** (untrusted input): 32 MB at most (checked on the base64 before decoding), 2,100 zip entries
at most, 128 MB decompressed at most over the entries read (1 MB for `manifest.json`), each entry read
with a bound whatever size it declares; only the manifest, `project.json` (a `project` file) and the meetings it lists are read. Not a zip,
no manifest or another `format`: « this file is not a Sténo file »; a `kind` other than `meeting` and `project`: « this kind of Sténo
file is not supported yet ». Every listed meeting must be there, listed once (« meeting … listed twice »); share ids are UUIDs, times RFC 3339.
`exported_at` may not be more than 24 hours after the reader's clock (a date in the future would look
newer than every later export and block their updates); `ended_at` may not be before `started_at`
(instants compared); a sentence's `t0` and `t1` are `null` or finite and not negative, `t1` not before
`t0`. The exporter leaves out such values of the sender's own data rather than writing a file the
recipient would refuse.
A reference's `url`, and a check's `url` when it is not `null`, must be an https link of at most 500
bytes with a host and no user name or password (« invalid link in refs / check »); a check's `status`
must be one of the four above (« unknown status in check ») and its `checked_at` an RFC 3339 time not
more than 24 hours after the reader's clock, as `exported_at`; a chapter's `segment` must be the
position of one of the file's `segments` (« chapitre hors de la transcription »). Such a file is refused, not cleaned.
Limits: 200,000 segments, 5,000 decisions or actions, 5,000 notes (a note 20,000 characters, multi-line;
`at_s` absent or finite and not negative, `ts` RFC 3339; an unknown `kind` is `text`, an empty `text`
note is left out), 1,000 speakers or participants, 500 references, 500 chapters (a title 120 characters,
single line; an empty one is left out);
title 500 characters, a name, owner, due date, provider, model or call app 200, a segment 20,000, a
decision or an action 5,000, the summary 2 MB; a reference's `kind` or `ref` 200, its `title` 300, its
`note` 600, a check's `evidence` 600. Single-line fields (title, names, speaker, owner, due date,
provider, model, call app, decisions, actions, the references' and checks' texts) lose their control
characters and line breaks. Multi-line texts (summary, sentences) have their line breaks written `\n`
and keep no control character other than `\n` and `\t`. An unknown action status is `open`; empty decisions, actions and participants are left
out. These checks come from `crates/khairan-inbound/` (§9).

**Protected files** (`crates/khairan-format/src/crypt.rs`). A file may be protected by a password
chosen by the sender: same `.khairan` extension, the plain file above (the whole zip) encrypted.
Format, version 1 (integers little-endian):

| Bytes | Field |
|---|---|
| 0–7 | magic `STENOENC` |
| 8 | container version, `1` |
| 9–12 | Argon2id memory in KiB (`u32`) |
| 13–16 | Argon2id iterations (`u32`) |
| 17–20 | Argon2id parallelism (`u32`) |
| 21–36 | salt, 16 random bytes |
| 37–60 | XChaCha20 nonce, 24 random bytes |
| 61– | XChaCha20-Poly1305 of the plain file, ending with its 16-byte tag |

The key is Argon2id (version 0x13) of the password's UTF-8 bytes and the salt, 32 bytes. The
associated data of the encryption is the whole header (bytes 0–60): a header changed in any way
(costs included) makes the file unreadable, like a changed ciphertext or tag. Written with 64 MiB,
3 iterations and 1 lane, a new random salt and nonce each time (the OS's random generator); 77
bytes are added to the plain file. A password has 8 to 1,024 characters (Unicode scalar values),
any character, and is used **as typed**: neither trimmed nor normalized (a password typed with a
decomposed accent is another password). The derived key and the password buffers Sténo owns are
wiped from memory once used (`zeroize`); the password is never stored nor logged.
Reading, in this order, nothing derived before the last step: a file starting with the magic is a
protected file (detection by magic bytes; any other file is read as a plain one, as before, and a
password given with it is not used); over 32 MB + 77 bytes: « Sténo file too large »; a container
version above 1: « this file was made by a newer version of Sténo: update Sténo » (its header may
differ), version 0: « this file is not a Sténo file »; shorter than the header and the tag: « invalid
Sténo file: truncated encrypted file »; costs outside 19–256 MiB of memory, 2–10 iterations or 1–4
lanes (each checked on its own): « invalid Sténo file: encryption parameters out of bounds » (a
crafted header can neither make the reader allocate nor compute for long); no password:
`PasswordRequired` (code `password_required`, « this Sténo file is protected by a password »); a
password outside 8–1,024 characters: refused with its bound; then the key is derived and the file
decrypted: a wrong password and a damaged file get the same « wrong password or damaged file »
(AEAD cannot tell them apart). The decrypted file is then read as any plain file (above); a
decrypted file that is itself protected is « not a Sténo file ». Nothing is written in any of these
cases. The password protects the file's content in transit only: an imported meeting is stored like
any other (`SECURITY.md`).

**The sender is informative only.** `sender` is free text that anyone can write: it authenticates
nothing, and nothing in an import or an update depends on it. `inspect_meeting_file` shows it next to
`existing.from`, the sender of the file the meeting was imported from, so that the user sees both
("sent by X, earlier import: Y") before deciding; a newer export only replaces an imported meeting when
the user explicitly asks for it (`update: true`) after that preview.

**Import** (`import_meeting_file`, `khairan import [--password-file <file>]`), in one transaction, no
AI call and no job (except the summary of a merged meeting updated, below); a protected file is decrypted first (`khairan import` decrypts it once, then
previews and imports the plain file). A
`share_id` already known (the user's own meeting, or imported before) writes nothing (`existing`),
unless the file is a newer export (`exported_at`) of an imported meeting and `update` is asked
(`updated`): its transcript (when the file has one), speakers' names, participants, summary (a new
version), the summary's references, decisions and actions are replaced; with a summary, the file's
chapters replace the meeting's (none for a confidential meeting) and its suggested extracts are
dropped; a sentence the recipient
corrected by hand (`edit_segment`) keeps the correction when the file still gives it as it was
transcribed (same `ts`, same text), and takes the file's text otherwise; an action the meeting had done
stays done (same text), and an action keeps the check the meeting had for it (same text) when that
check is more recent than the file's (`checked_at`, instants compared) or the file has none; otherwise
it takes the file's. What the recipient corrected or removed (#1290) stays theirs, as when a summary is
written again (migration `053`): the file's matching item takes the corrected row, a removed action
stays removed, and a corrected row the file no longer matches is kept. A merge does not add again what
was corrected or removed. Its title, project and confidentiality stay the recipient's. Otherwise a new
meeting (`created`): id `YYYY-MM-DD-HHMM-<slug>` from the local time of `started_at` (then `-2`, `-3`… when a
meeting has it or a note still cites it, as a meeting or in an action's or a decision's address), status `done`,
`title_source = "user"`, times in the local zone, sentences on channel `them` (none private, none an
echo), the file's notes with `source = "shared"` (an update replaces those, never the recipient's own
notes; a merge does not bring notes), participants as `manual` without email, the summary as a version not correlated and its
references (`report_refs`), its chapters (none when the meeting is confidential), actions with their status and their check (`checked_at` in the local
zone). It is confidential when asked, when its project is, or when its title has an excluded word
(Settings → Privacy); its project must exist and not be archived. `get_meeting` then returns `import`.
A file merged into one of the user's meetings (Merge, below) is that meeting: `existing` without
`update`, and with `update` a newer export has its new content merged (`updated`; nothing is
replaced). A meeting that took in a merged file is never replaced either: a newer export of its own
file has its new content merged the same way. Either way its summary is then queued again, as after a
merge.

**Merge** (`merge_meeting_file`, `khairan import <file> --merge-into <meeting id>`). A meeting file may
go into one of the user's meetings instead of becoming a new one: typically the same meeting, listened
to by both. Rules (`crates/khairan-core/src/share/merge.rs`), the data in one transaction:

- Target: an existing meeting that is neither `live` nor `planned` and whose summary is not being
  written (« un compte rendu est déjà en cours de rédaction »). It keeps its id, title, project and
  confidentiality: merging into a confidential meeting is allowed, and it stays confidential. A file
  whose title has an excluded word (it would be imported as confidential) only goes into a
  confidential meeting (« ce fichier serait confidentiel (mot exclu dans son titre) : fusionnez-le dans
  une réunion confidentielle »). A file that already is one of the user's meetings (their own, or
  imported) is refused, and so is a file merged into another meeting.
- Transcript (when the file has one): both transcripts together in the order of the wall clock (each
  side's `ts`). A sentence of the file is left out (`sentences_skipped_as_duplicates`) when the echo
  filter's rules find it among the meeting's sentences (private ones included, echoes not; a sentence
corrected by hand by its text and by the text it was transcribed with) whose spans
  by the wall clock are within 10 seconds of its own: more than 80 % similar to one of them, or, for a
  sentence of at least 20 characters (normalized, without spaces), at least 60 % of its character
  4-grams found in all of them together. The meeting's own sentence is then the one kept. The others
  are added on channel `them`, neither private nor echoes, with the names the file gives (its
  `speakers` entries rename their labels); a label of Sténo's (`Moi`, `Salle`, `Eux`, `Eux-<n>`)
  becomes a new `Eux-<n>` of the meeting (a number none of its speakers has, the same one for all
  the sentences of that label and for a newer file of the same meeting) so that the sender's speakers
  never take the recipient's names, and is added to its speakers. Their `t0` is placed on the
  meeting's recording clock: the file sentence's wall-clock time minus the offset (wall clock minus
  `t0`) of the meeting's nearest sentence said before it (its first one when none was), or minus the
  meeting's start when none of its sentences has a `t0`; `t1` keeps the file sentence's duration.
- Decisions and actions: one of the file is left out when the meeting has one with the same text once
  normalized (case, accents, punctuation), or, for a text of at least 20 characters, one that holds at
  least 60 % of its character 4-grams; the others are added (an action with its owner, due date,
  status and check), marked with the file's share id (`merged_from`). A summary written again keeps
  them and leaves out its own decisions and actions that are the same by this rule.
- Links: one of the file is left out when the meeting has the same URL; the others are added, marked
  the same way; a correlation written again keeps them and leaves out a new link with the same URL.
- The first 500 characters of a sentence, a decision or an action are compared. The file's summary,
  participants, title and times are not taken. Nothing of the meeting is removed or changed.
- The file's share id is recorded (`meeting_merges`, §1) with its sender and `exported_at`: opened
  again, the file is that meeting (`SharePreview.existing`, `merged: true`); a newer export
  (`existing.newer`) merges again, adding only what the meeting does not have yet by the same rules
  (merged before, or new in it), with the labels given the first time; nothing of the meeting is
  removed, whether it came from the user or from an earlier merge.
- Then, when sentences, decisions or actions were added, a new summary is queued exactly as
  `regenerate_report` queues one, with `report.auto_summary` only: for a confidential meeting only
  when the local AI writes it (D-001), otherwise none (`summary_queued: false`). The merge itself
  makes no AI call.

`SharePreview.merge_candidates` proposes the targets of a meeting file that is not here yet: the
user's meetings, neither planned nor live, whose span (`started_at` to `ended_at`, or `started_at`
alone) overlaps the file's (`started_at` to `ended_at`, or, without an end, to the end of its last
sentence) by more than 0 whole seconds, the longest overlap first (then the closest start), at most 5.
Project files are not merged meeting by meeting: they keep "new project" or "existing project"
(Project files below); a meeting of a project file merged before from a meeting file is that
meeting, as above.

**Sharing in the app.** A meeting's export menus (the « Compte rendu » section's and the transcript
panel's) offer « Partager en fichier Sténo… », unavailable with the reason for a confidential, planned or live meeting. A window
asks whether the transcript goes in (unticked by default; the summary, decisions, actions and their
links always do) and offers « Protéger par un mot de passe » (unticked by default): ticked, it shows
a password field and its confirmation (`type="password"`, `autocomplete="new-password"`), refuses
fewer than 8 characters and two different texts before calling anything, and says that the password
cannot be recovered and must reach the recipient another way than the file. The password is sent
only when the box is ticked, and the fields are emptied when the window closes. Then
`save_meeting_file` in the app, or `export_meeting_file` and a download of the decoded bytes
elsewhere (web interface, fake backend).

**Opening a file.** Every way in leads to the same flow: Meetings → « Importer » → « Un fichier Khairan… »
and the ⌘K palette (a file picker filtered on `.khairan`, `.steno` and `.zip`, an archive of them: Archives below; the interface reads the file in base64,
refuses one over 32 MB + 77 bytes before reading it, and calls `inspect_meeting_file`), or the OS
(below: `open_meeting_file`). A protected file is first refused with the code `password_required`:
a password window (« Fichier protégé par un mot de passe ») asks for it and calls the same command
again with `password`; a refusal (wrong password or damaged file) is shown in that window, where the
user may try again; « Annuler » leaves the file unopened. The password then stays with the file, in
memory only, for its import (`import_meeting_file` with `password`), until the confirmation window or
the update banner is closed. Then, from the preview: a project file (`kind: "project"`) → its own confirmation window (Project files below); `existing` and not `newer` → that meeting opens, no
window (also the meeting a file was merged into); `existing.newer` → that meeting opens with a banner naming the file's sender and
`existing.from`, whose « Mettre à jour » calls `import_meeting_file` with `update: true`, or, for a
merged file (`existing.merged`: « Une version plus récente du fichier fusionné dans cette réunion… »,
« Fusion précédente : … »), `merge_meeting_file` into that meeting, then says what was added (« Ignorer »
forgets it); otherwise a confirmation window shows the title, date, sender (with « Nom saisi par
l'expéditeur, non vérifié »), the numbers of sentences, decisions, actions and links, and whether
the transcript is in it, and offers « Nouvelle réunion » or « Fusionner avec une réunion
existante » — the merge is the default when one of the user's meetings overlaps the file
(`merge_candidates` not empty), a new meeting otherwise. A new meeting asks for the project (none by default, or an existing non-archived
one) and confidentiality (unticked by default). A merge lists the meetings at the same time
(`merge_candidates`, with how long they overlapped; the first one is named next to the choice and
preselected), then the user's recent meetings that may take a merge (`list_meetings`, neither live
nor planned), searchable by title (case and accents ignored); none is preselected without an
overlap, and « Fusionner » waits for one. It says what a merge does, and for the chosen meeting
that its title, project and confidentiality stay, or, for a confidential one, that it stays
confidential and only the local AI writes its summary. Nothing is written before « Importer » or
« Fusionner »; the core's errors are shown as they come; after the import the meeting opens, after a
merge the meeting merged into opens with a message giving the numbers of sentences added and already
there, of actions, decisions and links added, and whether a new summary is being prepared. An imported meeting shows
« Importée de <sender> le <date> (exportée le <date>) » under its title, the sender as plain text.
Files are taken one at a time: the next waits until the window of the previous one is closed.

**Opening from the OS.** The file association declares the extensions `khairan` and `steno`: on macOS the
exported type `app.khairan.file` (conforms to `public.data`, MIME type
`application/x-khairan`), Sténo being its owner and viewer (`bundle.fileAssociations` in
`app/src-tauri/tauri.conf.json`); on Linux the MIME types `application/x-khairan` and `application/x-steno`
(`packaging/linux/khairan-mime.xml`, globs `*.khairan` and `*.steno`, subclasses of `application/zip`), installed in
`mime/packages/` by `make install` (`~/.local/share`, then `update-mime-database`) and by the
`.deb` (`/usr/share/mime/packages/khairan.xml`), and declared by the desktop entries
(`MimeType=application/x-khairan;application/x-steno;`, `Exec=… %f`). A double-click, « Open with Sténo » or
`khairan-app <file.khairan>` reaches the app as a `file://` URL (macOS: `RunEvent::Opened`, at launch
too) or as an argument (Linux: to the new process, or through `tauri-plugin-single-instance` to
the one already running, which keeps the second launch's working folder for a relative path). The
app (`app/src-tauri/src/opened.rs`) keeps only the paths of existing regular files named `*.khairan` or `*.steno`
(16 at most per call, no repeats; options, other files, folders, devices and URLs of any other
scheme than `file` are ignored), shows the main window and emits `steno://opened-files` (payload
`null`) to it; the paths wait until the interface takes them with `take_opened_files`, which it
calls when its main screen starts (files received at launch, before the page was ready) and on
each `steno://opened-files`. It then opens each one with `open_meeting_file`: the core reads the
path again, untrusted (regular `*.khairan` or `*.steno` file, refused over 32 MB without reading more than one
byte past it, a folder, a device or a pipe refused before it is opened), checks the content like
any `.khairan` file, and returns it in base64 with its preview, so that the import uses exactly what
was previewed. `save_meeting_file`, `open_meeting_file` and `take_opened_files` answer the main
window only.

**Extract files** (#947; `export_extract_file`, `save_extract_file`). An extract travels as a plain
`meeting` file (any Sténo that reads meeting files opens it, as a short meeting): `transcript: true`,
one meeting with the extract's own `share_id` (never its meeting's, so a recipient who has the whole
meeting gets a meeting of its own), titled « <meeting title> — <extract title> » (no title: « …
— extrait 10:42–10:44 », in the interface language; cut to the title limit), the meeting's
`started_at`, `ended_at` and `call_app`, and only the extract's sentences, written as the transcript
of a meeting file is (no private sentence nor echo; the user's own voice takes `profile.name` or
« Expéditeur » / "Sender"; renamed speakers their name). Never the summary, references, decisions,
actions, participants, notes or audio. Same refusals and password rules as a meeting file
(confidential, planned or live meeting); the file is read back as the recipient will read it before
it is returned.

**Project files** (`kind: "project"`). A whole project in one file: its template and its meetings.
Same container, same version, same optional password and the same reading rules as a meeting file;
a Sténo that does not know this kind refuses it with « this kind of Sténo file is not supported
yet ».

- Content: `project.json` holds the project's `share_id` (a random UUID kept from one export to the
  next, `project_shares`) and its `template`, with the fields of `export_project` (name, base context,
  format, language, correlation, confidentiality, retention, agent per use): never repositories,
  connectors, documents, dates or the project status. `meetings` lists its meetings that took place,
  oldest first, each written exactly as in a meeting file (same rules for the transcript, which goes
  in for all of them or none, the user's name, decisions, references, checks), each keeping its own
  `share_id`. Confidential meetings and one being listened to are left out (`LeftOutMeeting`), never
  named in the file; planned meetings have not taken place and are neither in the file nor listed. A
  project whose meetings are all left out is shared with its template only (`meetings: []`).
- Export (`export_project_file`, `save_project_file`, `khairan export-project <id> [--transcript]
  [--password-file <file>] [--out <dir>]`): refused for a confidential project (all its meetings are
  confidential), also when the project or one of the meetings in the file becomes confidential while
  it is written, and for more than 2,000 meetings. The meetings left out are given before the file
  is written (`preview_project_file`) and returned with it (the CLI names them on the standard error).
  The file is read back as the recipient will read it before it is returned.
- Reading, besides the rules above: `project.json` is required (« invalid Sténo file: project.json
  missing »), read up to 1 MB (a base context at its limit fits, whatever its script); its `share_id`
  is a UUID; `name` is a single-line field of at most 120 characters (as a project created by hand)
  and may not be empty (« empty project name »); `context` is a multi-line text of at most 60,000
  characters (its limit); `template`, `language`, `correlation` and each `agent`, `model`, `effort` are
  single-line fields of at most 200 characters; unknown fields are ignored. At most 2,000 meetings
  (« too many items in meetings (over 2000) »), each listed once. The entry limit (2,100) holds the
  manifest, `project.json` and 2,000 meetings. The size limits are those of every `.khairan` file
  (32 MB, 128 MB decompressed): the synthetic 45-minute daily (`fixtures/daily-45min.jsonl`: 485
  sentences, about 4,700 words) takes 69 KB of JSON with its transcript and 9 KB compressed, so a
  one-hour meeting at 150 words a minute takes about 130 KB and 18 KB: about 1,000 such meetings
  fit with their transcripts, and 2,000 without them. A larger project is shared without its
  transcripts.
- Import (`import_project_file`, `khairan import`), in one transaction, no AI call and no job (except the
  summary of a merged meeting updated, as for a meeting file): into a new
  project made of the template, narrowed exactly as `import_project` narrows a TOML template (it never
  widens the recipient's choices: no automatic correlation, never the agent of a use, a retention only
  within the settings' own, unknown formats and languages dropped; confidential when asked or when the
  template says so), or into an existing project (`projectId`, not archived), whose settings stay as
  they are. Each meeting is then imported into it as a meeting file is (`import_meeting_file`): a
  `share_id` already known (the user's own meeting, imported before, or merged into one of the user's
  meetings) is neither duplicated nor moved (`existing`), and is updated only when the file is a newer export of an imported (or merged) meeting and
  `update` is asked (`updated`, its new content merged for a merged one: Merge above); a new meeting (`created`) joins the project, confidential when asked,
  when the project is, or when its title has an excluded word. The project takes the file's
  `share_id` when neither has one yet (`project_shares`): a later file of the same project is then
  recognised (`SharePreview.project.existing`), and a new project asked anyway leaves the share id
  with the project it first went to. `khairan import` without `--project` adds the meetings to that
  recognised project when it is not archived, and otherwise creates a new one. A project file is never
  merged meeting by meeting into existing meetings: only a meeting file is (Merge above).
- In the app. The project page's menu offers « Partager le projet (fichier Sténo)… », unavailable with
  the reason for a confidential project. Its window says what the file holds, lists the meetings left
  out with their reason (`preview_project_file`) before anything is written, or says that the file
  will hold the template only, asks whether the transcripts go in (unticked by default) and offers
  the password as for a meeting; then `save_project_file` in the app, or `export_project_file` and a
  download (`<name>.khairan`) elsewhere. A project file opens through the same ways in as a meeting
  file (picker, ⌘K palette, the OS: `inspect_meeting_file` / `open_meeting_file`, then the password
  window for a protected one), and always leads to its confirmation window (« Importer un projet »):
  the project's name, the sender (with « Nom saisi par l'expéditeur, non vérifié »), its meetings with
  those already here marked (« déjà présente », « version plus récente »), whether the transcripts
  are in it and when the file was written. The user chooses « Créer un nouveau projet » or « Ajouter
  les réunions à un projet existant » (non-archived projects): the latter, with the recognised
  project selected, when `project.existing` is a non-archived project, otherwise a new project;
  « Confidentiel » (unticked by default); and, when some meetings are newer exports of meetings
  imported before, « Mettre à jour » those (unticked by default, with the senders of their earlier
  imports). Nothing is imported before « Importer »; the core's errors are shown in the window; after
  the import the project opens and a message says how many meetings were imported, already there or
  updated.

**Archives** (`.zip`; `crates/khairan-format/src/archive.rs`, `crates/khairan-core/src/core/share_selection.rs`).
Several meetings, or several projects with their meetings, shared at once: one `.khairan` file per
meeting, or per project, in one zip archive. Each file is exactly the one shared alone (same format,
version, rules and optional password), so that each one also opens on its own once the archive is
unzipped; the archive itself has no manifest.

- Writing (`export_selection_archive`, `save_selection_archive`, `khairan export-selection
  --meetings <id>… | --projects <id>… --out <dir> [--transcript] [--password-file <file>]`): the
  sender chooses once whether the transcripts go in, and may give one password, which protects each
  file on its own (Protected files: a new salt and nonce for each, the export costs). Each meeting is
  written as by `export_meeting_file`, each project as by `export_project_file`. A confidential,
  planned or live meeting, a confidential project and an unknown id are left out
  (`SelectionLeftOut`), and so are the meetings left out of each project's file
  (`meetings_left_out`): all are named before the archive is written (`preview_share_selection`; the
  CLI names them on the standard error). An item that becomes one of them while the archive is
  written is left out then, and returned with the archive. The files are at the top of the archive,
  stored as they are (compressed already, or encrypted), in the order given, named `<meeting
  id>.khairan` or after the project (as `save_project_file` names it); a name already given (compared
  without case) becomes `<name>-2.khairan`, `<name>-3.khairan`… At most 500 files and 32 MB (« archive
  too large (over 32 MB): share fewer items at a time, or without the transcripts »); nothing that can
  be shared: « nothing to share ». Proposed name: `khairan-reunions-<date>.zip` or
  `khairan-projets-<date>.zip` (`khairan-meetings-…`, `khairan-projects-…` in English), the local date.
- Reading (untrusted input, `inbound::zip`): 32 MB at most (the base64 checked before decoding: the
  size of a single file, so that an archive takes the same ways in), 1,100 zip entries at most (500
  files, the copy of each one that macOS adds under `__MACOSX/` when it compresses them, and room for
  folders and notes), every name read before anything is decompressed. Only the entries whose file
  name ends with `.khairan` or `.steno` (any case) are read, in any folder, except what macOS adds (`__MACOSX/`,
  `._<name>`); the others are ignored. Refused as a whole: not a zip archive (« this file is not an
  archive of Sténo files »); an entry named `*.zip` (« archive inside the archive: unzip it, then open
  its Sténo files »); more than 500 `.khairan` entries (« too many Sténo files in the archive (over
  500) »); none (« no Sténo file in this archive »; a `.khairan` file given as an archive: « this file
  is a Khairan file, not an archive: rename it to .khairan to open it »); entries that decompress to more
  than 64 MB in all; files whose contents decompress to more than 512 MB in all (each file within its
  own 128 MB: the reading stops at the first file past the bound). Each `.khairan` entry is read with a
  bound (32 MB + 77 bytes once decompressed) whatever size it declares, then checked exactly as a file
  received alone (Reading, Protected files, Project files above). A file that cannot be read (too
  large, damaged, not a Sténo file, invalid) is listed with its reason and never imported; the others
  are still read.
- Password: an archive holding a protected file needs it (`PasswordRequired`, code
  `password_required`, before anything is decrypted), and it must open the first protected file in
  the archive's order: otherwise the archive is refused with « wrong password or damaged file », and
  the password window lets the user try again. Once a protected file opened with it, a protected file
  it does not open is listed with that reason. The archive itself is not encrypted: the names of its
  files (meeting ids, project names) are readable without the password, as a single file's name is.
- Import (`import_archive`, `khairan import <archive>.zip [--project <id>] [--confidential] [--update]
  [--password-file <file>]`): each file in its own transaction, in the archive's order, exactly as
  when it is received alone. A meeting file (`import_meeting_file`) goes into the one project chosen
  for all (none by default; it must exist and not be archived, checked before anything is imported);
  a project file (`import_project_file`) goes into the project already imported from a file of the
  same project when it is not archived, otherwise into a new project made of its template.
  `confidential` makes the new meetings and projects confidential, `update` updates the newer exports
  of meetings imported before, as for a single file. Meetings and projects already here are neither
  duplicated nor moved. A file that cannot be read, or whose import fails, is listed with its reason
  (`error`) and nothing of it is written; the others are imported (the CLI exits with 1 when a file
  was not imported). Never merged: a meeting file goes into one of the user's meetings only on its
  own (Merge above). No AI call, no job (except the summary of a merged meeting updated, as for a
  single file). One `steno://meetings` at the end, when something was written.
- In the app. The selection bar of the meetings list and of the projects list offers « Partager… »
  next to « Supprimer… ». Its window (« Partager N réunions », « Partager N projets ») says that each
  meeting (each project, with its meetings) becomes a Sténo file and that they all go in one `.zip`,
  lists what is left out with the reason before anything is written (`preview_share_selection`), or
  says that nothing can be shared, asks once whether the transcripts go in (unticked by default) and
  offers the password as for one file; then `save_selection_archive` in the app, or
  `export_selection_archive` and a download elsewhere. An item left out while the archive was written
  is named in a message. « Importer » → « Un fichier Khairan… » and the ⌘K palette also take a `.zip`: the
  interface refuses one over 32 MB before reading it, then calls `inspect_archive` (and the password
  window for a protected one). Its confirmation window (« Importer une archive ») lists every file:
  each meeting with its date, each project with its number of meetings, those already here marked
  (« déjà présente », « version plus récente », « projet déjà importé »), those that cannot be read
  with their reason, and whether the transcripts are in them. For the meetings, one project for all
  (none by default, or an existing non-archived one); for the projects, a note that each one becomes a
  new project or goes to the one already imported from it; « Confidentiel » (unticked by default);
  and, when some meetings are newer exports of meetings imported before, « Mettre à jour » those
  (unticked by default). Nothing is imported before « Importer »; then a message counts the meetings
  and projects imported, those already there and updated, and names the files not imported.
- The OS: Sténo does not declare `.zip` files, which stay with the system's archive tool; each
  `.khairan` file an archive holds opens on its own once unzipped (Opening from the OS above).

### Linked folder files

The files Khairan writes in a folder on disk linked to a project root or a note folder (#1245),
for the user's own tools (Obsidian, an editor, git, a sync client) to read, edit, rename, move and
delete. How they are read back, and the sync's rules, are in
[§9 Linked note folders](#linked-note-folders). A note Khairan writes:

```markdown
---
khairan_id: 6f1c2a3b-4d5e-4f60-8a7b-9c0d1e2f3a4b
created: 2026-03-12T10:00:00+01:00
updated: 2026-03-14T18:30:00+01:00
tags:
  - "Cygne"
  - "point budget"
aliases: [Bilan Q3]
---
Trois postes à revoir, voir [Recette](steno:note/42).
```

- **One note, one file**: `<title>.md`, in the sub-folder of its note folder (a note folder is a
  sub-folder, nested as in Khairan). An untitled note is named after what names it in the lists.
- **Names** are made safe as the note-vault export makes them: control characters and
  `/ \ : * ? " < > | [ ] # ^` become spaces, spaces are collapsed, leading and trailing dots and
  spaces trimmed, at most 120 bytes, Windows' reserved names (`con`, `nul`, `com1`…) prefixed with
  `_`; `note.md` (`folder` for a folder) when nothing is left. A name taken gets ` (2)`, ` (3)`…
  before `.md`; names are compared as macOS and Windows compare them (case and Unicode form aside).
  A note renamed or moved in Khairan has its file renamed or moved; a file renamed or moved on disk
  renames or moves its note (the file's name is its title, unless the file has a `title:` key). A
  file that got the name its note's new title gives was renamed with the note, by another device.
- **Front matter**, always first, between `---` lines. Khairan owns these keys:
  - `khairan_id`, always the first line: the note's stable id, a random UUID (v4, lowercase) given
    to the note when it first enters a link, or the one its file already held, or its name on the
    user's other devices ([§10](#10-sync-between-the-users-devices)). Never the database's integer
    id, so that two computers syncing the same folder never mistake one note for another;
  - `title` (a JSON-quoted string), only when the file had a `title:` key: else the file's name is
    the title;
  - `created` and `updated`: the note's dates, RFC 3339 with the local offset. Read: `date` as
    `created` when that is missing. A value that does not parse stays as written, and Khairan
    writes none over it;
  - `tags`: a YAML list, one JSON-quoted tag per line (`tags: [a, b]` is read too), left out when
    the note has none.
- **Other front-matter lines** (Obsidian properties, `aliases`, a plugin's keys…), with their
  indented continuation lines, are kept verbatim and in their order, after the owned keys. Khairan
  stores them with the link: they are not shown, searched, nor sent to an AI.
- **Body**: the note's Markdown as stored, after the front matter. References to other notes,
  meetings, projects or people are `steno:` links (#1092), kept when the file comes back only if
  Khairan wrote them there. Line ends are `\n`.
- **Files attached in Khairan** (#1277): copied to the folder, with the other images of the vault or
  in `attachments/`, and written in the note's file as an ordinary Markdown link or image to that
  copy, relative to the note (`![Plan](../attachments/plan.png)`). In Khairan the note keeps its
  `steno:file/<id>`. Its rules are in [§9 Linked note folders](#linked-note-folders).
- **Wikilinks** (`[[Name]]`, `[[Folder/Name]]`, `[[Name#Heading]]`, `[[Name|label]]`, #1276) open
  the note of the same link they name, by its file's name. They stay as typed in the note and in the
  file, and Khairan never turns them into `steno:` links. The `[[` menu writes one for a public note
  of the same linked folder that has its file already; anything else it cites gets a `steno:` link. Only when a note is renamed or moved in
  Khairan does it write the new name in the links of the folder's other notes that meant it (#1279):
  the name alone, heading and label kept, with as many folders as were typed, more when several
  files share the name. Past 10 notes to change, it asks first. A file renamed on disk changes no
  other file: that is left to the tool that renamed it.
- **Embedded images and files** (`![[image.png]]`, `![[Images/plan.png|300]]`, `![label](Images/plan.png)`,
  #1277): the file of the folder they name becomes an attachment of the note, shown in it. The embed
  stays as typed in the note and in the file, and the image's own file is never changed, moved nor
  removed. Its rules are in [§9 Linked note folders](#linked-note-folders).
- **A file Khairan did not write** (found in the folder when it is linked, or added there later)
  becomes a note, and only its `khairan_id` line is added, first in its front matter (a front
  matter holding only that line is added on top when it has none): its text, other keys and line
  ends are left as they are.
- **Identity**: a file is its note's by its `khairan_id` first, then by the path the link's last
  pass recorded for that note. A file renamed or moved, in the folder or to another linked folder
  (when it is gone from the first), keeps its note, with its references and attachments. A file
  copied (its id still in its original) becomes a new note with an id of its own.
- **Deletions**: a note moved to the trash in Khairan, or deleted, has its file moved to the
  vault's `.trash/` folder when there is one (next to the nearest `.obsidian`, as Obsidian does),
  else deleted; restoring the note writes its file again. A file deleted on disk sends its note to
  the 30-day trash.
- **Conflicts**: a note changed in Khairan and its file changed on disk since the last sync keep
  both texts: the file gets the note's text, and a copy of the note beside it, « <title> (conflit
  <date>) » ("<title> (conflict <date>)" in English), holds the file's version and gets its own
  file at the next pass.
- **Never written**: a confidential note (a note made confidential has its file deleted), files
  Khairan did not write or link, hidden files and folders, other files than `.md` and
  `.markdown`.

### Events (`listen`)

| Event | Payload |
|---|---|
| `steno://live` | `LiveState` (on every state change, levels at most 4×/s) |
| `steno://dictation` | `DictationStatus` (#1083): voice dictation phase (`recording`, `transcribing`, `done`, `empty`, `error`, `idle`), live microphone level while recording, created/target `memo_id`, and transcribed `text` once `done` (`text` is `null` for standalone confidential notes and always stripped before reaching non-main windows when `confidential` is true) |
| `steno://segment` | `Segment` |
| `steno://segment_deleted` | `{ meeting_id, id }` (sentence removed) |
| `steno://request` | `Request` (creation and every status change) |
| `steno://report` | `{ meeting_id: string, version: number }` |
| `steno://meetings` | `null` (the list changed) |
| `steno://stop-prompt` | `null`: the user stopped listening and the window after a stop waits (`take_stop_prompt`); the interface also asks when it starts |
| `steno://quitting` | `null`: the app is quitting or restarting (« Quitter Sténo », ⌘Q, a restart after an update). Sent to the main window only, which saves its open notes at once and answers with `notes_saved`; the app waits for that answer while the core winds down, 2 s at most. Not sent on Dock → Quit, logout or a Mac restart, which end the app without asking it |
| `steno://update` | `UpdateStatus` (new version, installation in progress, finished or failed) |
| `steno://navigate` | `{ route: string }` (e.g. `"/meetings/<id>?tab=requests&request=<rid>"`; the meeting page is one document: `tab=report`, `tab=notes` and `tab=requests` scroll to that section (`tab=notes`, and `focus=notes` without a `tab`, also unfold the notes), `tab=transcript` opens the transcript panel; the values are unchanged, and `tab=transcript&at=<RFC 3339 time>` opens it at the first sentence said at or after that time; `"/capture"` and `"/capture/closed"`, sent to the `capture` window only, say it is shown again or was closed) |
| `steno://settings` | `Settings` (settings saved: every window and the native menu follow the language, wake word and shortcuts; an open Settings screen shows them, keeping the fields being edited) |
| `steno://local-model` | `LocalDownload` (download of a local model: progress, checksum check, end) |
| `steno://data-deleted` | `null` (« Tout supprimer » emptied the database, `delete_all_data`): the quick capture window, hidden or on screen, forgets its draft, the text « Rétablir » offers included; the main window forgets what the pages keep by themselves (the draft of the home screen, that of a capture window that does not exist, the last meetings opened or hidden) |
| `steno://recording-import` | `RecordingImport` (recording import: start, progress about once a second, end) |
| `steno://notes` | `{ meeting_id }` (a note added or deleted: voice, "mark this moment", island, another window; the notepad reads the notes again) |
| `steno://transcript` | `{ meeting_id }` (some of its sentences were corrected, hidden, deleted or added on another of the user's devices, §10; the transcript on screen reads them again) |
| `steno://memo-sync` | `MemoSyncLink` (#1245): a link was made, changed state, or one of its passes wrote, moved or removed a file or changed a note (the notes changed come as `steno://memos` too). Sent to the desktop app's main window only (it carries the folder's path) and to `khairan serve`'s event stream |
| `steno://device-sync` | `DeviceSyncStatus`: the sync between the user's own devices changed, whatever changed it: the whole state each time. Sent to the desktop app's main window only (it carries the names and the addresses of the user's devices) and to `khairan serve`'s event stream (behind its token) |
| `steno://memos` | `MemosChanged`: a note was created or its body changed (`body`, with its summary), its title, project, confidentiality or tags changed (`meta`, with its summary), or it was deleted (`deleted`, `memo` `null`); `links_changed` says the write changed what the note cites (an open « Cité dans » reads again only then, on a deletion and for several notes); the summary carries the note's `revision` as stored now (an editor whose text is based on the revision just before takes a `meta` change as is, and reads the note again otherwise, #1152); `id` `null`: several notes changed at once (a project made confidential, merged or deleted, a meeting made confidential, a meeting or a project created already confidential that notes cited ahead (planned, listened to, imported from a file, a recording or a transcript, a project template), a write that made other notes confidential), the notes lists read again; it is not sent when such a creation made no note confidential. Sent to the desktop app's main window only (not the menu bar panel nor the island, which may not read notes) and to `khairan serve`'s event stream (behind its token): both may already read every note, and a confidential note's summary is sent as its row in the user's own lists |

---

## 6. Sample files

- `fixtures/daily-45min.jsonl`: synthetic meeting in the sidecar protocol's format
  (§2, sidecar → core messages), 45 min, in French. It holds: `APP-…` tickets, the
  `ms-booking` service, a decision, two actions, a voice command (« Sténo, cherche… »),
  an aside (`private: true`), trap words close to « Sténo » (« scénario », « stylo », « sténographie »),
  an echo (same sentence on `them` then `me` less than 2 s apart).
- `fixtures/expected.json`: what the tests expect from this file (number of commands,
  intents, private sentence…).
- `fixtures/fake-bin/` (`claude`, `codex`, `agy`, `grok`): fake agent CLIs (scripts) that
  mimic the real CLIs' output, so the adapters are tested without a subscription. The tests
  put this folder first in `PATH`; on Windows, a folder of `.exe` launchers that run them
  (`crates/khairan-cli/tests/support/fake_bin.rs`) instead.

---

## 7. HTTP backend (`khairan serve`)

`khairan serve --port 4180 --ui app/ui/dist` exposes the §5 API on `127.0.0.1` and serves the
interface on the same origin. Open the address it prints at start,
`http://127.0.0.1:4180/?backend=http&token=<token>`.

- `POST /api/invoke/<command>`: body = JSON arguments in camelCase (empty = none);
  200 → JSON of the result (`null` if nothing). A failure answers `{"error": "…"}` with the message
  in the interface language (§5), and a status chosen from the `ApiError` variant
  (`crates/khairan-cli/src/serve.rs`): `UnknownCommand` → 404, `InvalidArgument` and `Failed` →
  400, `Unavailable` (an agent feature the settings leave unavailable: the local AI is the main
  engine, §4) → 409, `PasswordRequired` (a protected `.khairan` file without its password) → 422,
  its body also carrying `"code": "password_required"` (the interface matches the code, never the
  text), `MemoConflict` (`update_memo` on an older revision of the note) → 409 with
  `"code": "memo_conflict"`, `SpaceOfOthers` (the online space of devices this computer is not linked to) → 409 with
  `"code": "space_of_others"`. A body that is not valid JSON is refused with 400 before the dispatcher. A body
  of more than 48 MB (50,331,648 bytes), room for a `.khairan` file (or an archive of them) of 32 MB in base64 inside its
  arguments, is refused with 413 and `{"error": "…"}` before the dispatcher.
- `GET /api/events`: SSE stream; `event:` = name of the §5 event, `data:` = JSON payload.
  The server keeps no backlog: events sent while the stream is down are lost. When the browser
  reconnects (an `error`, then `open` again; never on the first connection), the interface
  resynchronises: it reads `live_state`, `get_settings`, `get_update_status` and `device_sync_status`
  again for the events someone listens to and dispatches them as `steno://live`, `steno://settings`,
  `steno://update` and `steno://device-sync`, dispatches `steno://meetings` so the lists reload, dispatches a bulk
  `steno://memos` (`id` `null`, `change` `meta`, `memo` and `write_id` `null`, `links_changed` `false`) when someone listens
  to it, so the notes lists reload and an open note is read again, and the screens that
  keep state fed by single events (the Live screen's transcript and requests, a meeting's
  transcript, an open AI answer, the local model download) reload it (`onResync` in
  `app/ui/src/lib/api.ts`).
- `GET /api/audio/<meeting id>`: the kept audio of a meeting (D-004), for the interface's player
  only (§5, "Kept meeting audio"); it answers `Range` requests (206 with `Content-Range`, 4 MiB
  at most per answer, 416 outside the file), with the file's `Content-Type`, and 404 when the
  meeting keeps no audio or is confidential. Like every `/api/*` route it needs the API token;
  an `<audio>` element sends no custom header, so the interface passes it as the `token` query
  parameter.
- `GET /api/files/<attachment id>`: a file attached to a note (#1095), for the interface only. Only
  PNG, JPEG, GIF and WebP (read from the content when added) are served with their type and
  `Content-Disposition: inline`; any other file as `application/octet-stream` with
  `Content-Disposition: attachment` (the name as `filename` in ASCII and `filename*` in UTF-8).
  Every answer carries `X-Content-Type-Options: nosniff`,
  `Content-Security-Policy: sandbox; default-src 'none'`, `Cache-Control: no-store` and
  `Cross-Origin-Resource-Policy: same-origin`: an HTML or SVG attachment never runs in the
  interface's origin. The file is streamed in chunks of 256 KiB, read off the database connection;
  with `paper` in the query, it is what goes on paper ([Note attachments](#note-attachments));
  404 for an unknown id. Like every `/api/*` route it needs the API token (an `<img>` passes it as
  the `token` query parameter). The desktop app serves the same answers on
  `stenofile://localhost/<id>` (`http://stenofile.localhost/<id>` on Windows), to its main window
  only (403 for another window); the CSP `img-src` of both `app/src-tauri/tauri.conf.json` and
  `app/ui/index.html` allows it (`app/ui/capture.html` has the same policy).
- Every `/api/*` route refuses (403) a `Host` header other than `127.0.0.1`, `localhost` or
  `[::1]` (with or without the server's port), an `Origin` header other than
  `http://127.0.0.1:<port>` or `http://localhost:<port>`, and a `Sec-Fetch-Site` other than
  `same-origin` or `none`: a third-party web page can neither call the API nor read the stream.
  Command calls also require `Content-Type: application/json` (415 otherwise).
- Every `/api/*` route also requires the server's API token (401 otherwise), so that another
  account or program of the computer, which can reach `127.0.0.1` as well, cannot use the API:
  in the `X-Steno-Token` header, or as the `token` query parameter for `GET /api/events`,
  `GET /api/audio/<id>` and `GET /api/files/<id>` (`EventSource`, `<audio>` and `<img>` send no
  custom header). The token is `KHAIRAN_SERVE_TOKEN` when set (32
  characters at least: letters, digits, `-`, `_`), otherwise drawn at random at each start,
  and printed on stderr with the interface's address. The interface reads it from `?token=`,
  keeps it for the tab's session and removes it from the address bar; Playwright sends it as
  a header (`extraHTTPHeaders`).
- Variables: `KHAIRAN_HOME`, `KHAIRAN_SIDECAR` (e.g. `khairan replay file.jsonl --speed 20`),
  `KHAIRAN_SERVE_TOKEN`.
- `pick_folder`, `pick_recording`, `pick_transcript`, `pick_transcript_batch`, `pick_memo_import`, `pick_memo_sync_folder` and `pick_calendar_file` return `null` (no native picker).
- `add_calendar_source` and `remove_calendar_source` are refused (403): calendars are added and removed from the app only.

The dispatcher (`khairan_core::api::dispatch`) covers exactly the §5 commands; a test
(`api::tests::contract_table_lists_exactly_the_commands`) checks that the "Commands" table lists
exactly the dispatcher's commands, no more, no less.

---

## 8. Desktop app: command-line actions

`khairan-app --toggle` (start / stop listening), `--aside` (aside, as a toggle; toggles during a
meeting only, no effect otherwise), `--note` (quick request), `--mark` ("mark this moment" in the meeting
being listened to, with a short notification), `--dictate` (voice dictation as a toggle: first call starts
dictation without hold guard, second call stops it; no-op while transcribing), `--dictate-here`
(the same toggle for « Dicter ici », whose text goes where the cursor is; macOS and Windows), `--new-note` (open the main
window on a new empty note), `--capture` (the quick capture window, §5: opens or focuses it,
closes it when it has the focus), `--show` (open the window), `--start [--title=<title>] [--project=<id>]` (starts listening only if
nothing is being listened to, otherwise no effect; the title is one line of at most 200 characters
as in §9, given as a single `--title=` argument so that it is never read as an action or a file;
with `--project`, in that project: refused and notified when it is archived or gone) and `--stop`
(stops only if something is being listened to, otherwise no effect). A second
instance passes the action to the app already running (`tauri-plugin-single-instance`), then
exits; if the app is not running, it starts and runs the action. Used for the desktop's custom
shortcuts under Wayland, where Tauri's global shortcuts do not work, and for the desktop entry's
actions (`packaging/linux/khairan.desktop`).

`--if-running`, given with an action, makes it only for an app already running: a second instance
passes it over as above (the app ignores the flag), but a launch that finds no app running exits at
once with exit code 3, before opening the database, the settings, the tray, autostart or any window
(it writes only its log line, as any second instance does), so it never starts the app nor runs the action. `khairan listen start` / `stop` always pass it, and read
exit code 3 as "Sténo is not open" (`docs/cli.md`).

---

## 9. Inputs

Everything that reaches Sténo from outside (files the user picks or receives, protocol lines,
outputs of the user's agent, requests to its servers) is an input, read with the rules below.

### General rules

- **A written contract per input**: where it comes from, its format and version, its limits, what
  is refused, what is cleaned, and where it is checked. The table below points to each one.
- **One place for the checks**: `crates/khairan-core/src/inbound/`, and `crates/khairan-inbound/` for
  those `.khairan` files need too (the server reads them with the same ones). An input path uses their helpers,
  with the input's own limits as parameters, rather than a check of its own: bounded reads and
  base64 (`bytes`), zip archives (`zip`: number of entries, bytes decompressed by each entry and by
  the whole read, every read bounded whatever size the archive declares), lines of a stream
  (`lines`: at most the limit of each line is kept, the rest of a longer one is read and dropped,
  and the next line is read as usual), texts (`text`), lists (`list`), RFC 3339 dates (`date`),
  format versions (`version`) and links (`url`).
- **Refuse or clean**: files and protocol data are refused over a limit or when invalid, since a
  cut would change their meaning. Texts that are shown or sent in a prompt are cleaned and cut to
  their limit; their contract says how.
- **Single line** for anything that can reach a prompt, a title or a log line: control characters
  and Unicode line or paragraph separators become spaces, runs of white space a single space, both
  ends trimmed.
- **Multi-line texts** keep no control character other than `\n` and `\t`; `\r\n` and `\r` are
  written `\n`.
- **Unknown fields** are ignored within a format version, unless the contract says otherwise.
- **Versions**: a format version newer than the one this Sténo reads is refused with « this file was
  made by a newer version of Sténo: update Sténo ».

### Inputs and their contracts

| Input | Source | Contract |
|---|---|---|
| `.khairan` files | a file the user receives, a meeting or a project (`inspect_meeting_file`, `import_meeting_file`, `merge_meeting_file`, `import_project_file`, `khairan import`) | [§5 `.khairan` files](#khairan-files), and its Project files (`project.json`, 2,000 meetings at most, 2,100 zip entries); protected by a password: Protected files there (magic, container version, bounded Argon2id costs checked before any derivation, size, AEAD over the whole header) |
| Passwords of `.khairan` files | typed by the user (`password` of the `.khairan` commands) or read from `khairan … --password-file` | [§5 `.khairan` files](#khairan-files), Protected files: 8 to 1,024 characters, used as typed; [CLI files](#cli-files) below |
| Paths from the OS | a `.khairan` file the OS asks the app to open: double-click, « Open with », `khairan-app <file>` (`take_opened_files`, `open_meeting_file`) | [§5 `.khairan` files](#khairan-files), Opening from the OS |
| Archives of `.khairan` files | a `.zip` the user receives (`inspect_archive`, `import_archive`, `khairan import <file>.zip`) | [§5 `.khairan` files](#khairan-files), Archives: 32 MB, 1,100 zip entries, 500 `.khairan` files, 64 MB decompressed from the entries and 512 MB from their files' contents in all; each file checked as one received alone |
| Imported transcripts | a transcript file (WebVTT, SubRip, text, Markdown) the user picks, drops on the Meetings window or gives to `khairan import` (`inspect_transcript`, `import_transcript`) | [Imported transcripts](#imported-transcripts) below |
| Transcript batches | a folder of transcript files, or the CSV file Granola exports, the user picks, drops (a `.csv`) or gives to `khairan import` (`inspect_transcript_batch`, `import_transcript_batch`) | [Transcript batches and Granola exports](#transcript-batches-and-granola-exports) below |
| Note imports | a `.md`/`.markdown`/`.txt` file, a folder (Obsidian vault, Apple Notes Markdown export…) or a `.zip` archive (`inspect_memo_import`, `import_memos`) | [Note imports](#note-imports) below |
| Linked note folders | the Markdown files of a folder on disk linked to a project root or a note folder (`link_memo_folder`), read at each pass of the link | [Linked note folders](#linked-note-folders) below |
| The user's other devices | the projects, note folders, notes and attachments a device linked by the user sends, whatever carried them (D-023) | [Objects of the user's other devices](#objects-of-the-users-other-devices) below, and [§10](#10-sync-between-the-users-devices) |
| Questions of the user's other devices, and their answers | a question about a meeting that the user puts from their phone, with the text of that meeting; the answer of a linked computer (D-023) | [Questions of the user's other devices](#questions-of-the-users-other-devices) below, and [§10](#questions-asked-of-a-computer) |
| Connections to the port of the direct sync | whoever reaches it on the network, only while the user has turned the direct sync on | [The direct way](#the-direct-way): no key of the group, no answer but to a code; the lengths, the types and the number of connections are bounded before anything is read |
| Codes that link two devices | what the user pastes from their other computer | [The direct way](#the-direct-way): 1,000 characters at most, white space ignored, its version checked first |
| Imported recordings | an audio or video file the user picks, drops on the Meetings window or gives to `khairan import` (`inspect_recording`, `import_recording`) | [Imported recordings](#imported-recordings) below, and [§2](#2-khairan-audio-sidecar-protocol), Recording import |
| Attached documents | the user's files added to a meeting or a project (`add_context_file`, `add_project_file`) | [§5 Commands](#commands), `add_context_file` |
| `report.templates` | settings saved by the user or imported with team settings | [§4 Settings](#4-settings), `report.templates` |
| Notes outside meetings | what the user types in a note (`create_memo`, `update_memo`, `set_memo_tags`) | [§5 Commands](#commands): a title of one line (500 characters at most, « titre de la note trop long », cleaned as other single-line fields: control characters and line breaks become spaces), a body of 1 MiB at most (« texte de la note trop long »; UTF-8 bytes; line breaks written `\n`, control characters other than `\n` and `\t` removed), tags as `set_meeting_tags`; the text is data, never an instruction |
| Day of the notes of the day | `list_day_notes { before }` (#1178) | [§5 Commands](#commands): a date `YYYY-MM-DD`, else refused; bound as an SQL parameter, as `get_day_note_around`'s `id` |
| Note of the day lines | what the user types in the home's field (`add_day_note_line`, #1178) | [§5 Commands](#commands): 1 MiB at most, cleaned as a note's body, blank lines left out; an empty text is refused; the whole note stays at 1 MiB at most; the text is data, never an instruction |
| Note template names | `save_note_template`, `rename_note_template` (#1172) | [§5 Commands](#commands): one line, 1 to 200 characters, cleaned as other single-line fields (« le nom du modèle est vide »); a template's text comes from a stored note (1 MiB at most) |
| Note references | `steno:` links in a note body, typed or pasted by the user (`create_memo`, `update_memo`) | [Note references](#note-references) below |
| Note attachments | a file the user attaches to a note: its name and content (`add_memo_file`), or the path of a file dropped on it (`add_memo_file_path`); `steno:file/<id>` in a note body | [Note attachments](#note-attachments) below |
| Shares from other apps | what another app of a phone shares with Khairan (#1459): a text, a subject, addresses, files | [Shares from other apps](#shares-from-other-apps) below |
| Note filters | the `filter` of `list_memos` and `list_memo_summaries` (the interface, `khairan serve` clients), and the `query`, `tag`, `folder`, `offset` and `limit` of the MCP tool `list_notes` | `MemoFilter` (`crates/khairan-core/src/db/memos.rs`): `query` through `db::search::fts_query`, any characters accepted: each run of letters and digits becomes a quoted prefix (FTS5 syntax and operators are read as words, never an FTS5 error), and a query with no letter or digit matches nothing; `tag` through `inbound::tags::filter_key`, as the tag filter of [Meeting tags](#inputs-and-their-contracts) (one line, leading `#` removed, compared by its lowercase form; empty once cleaned, it filters nothing); `projectId`, `folderId`, `limit`, `offset`, `after` and `createdFrom` are bound as SQL parameters (`folderId`'s sub-folders through a recursive walk of `memo_folders`, bounded by the 24 levels a folder may have; the MCP `folder`, an id or a path, is looked up among the folders a public note shows, never in SQL text). `createdFrom` is parsed by `steno_protocol::parse_rfc3339` (`T`, `t` or a space between the date and the time, any offset, a leap second read as the second before) and bound as its instant in whole seconds, compared with `unixepoch(created_at)` (never parsed by SQLite, which reads neither a lowercase `t` nor a leap second); one that does not parse keeps no note in `list_memos` (and counts none), and `list_memo_summaries` refuses it as an invalid argument. `list_notes` pages as the other MCP lists ([MCP requests](#mcp-requests)) |
| Team settings import | a TOML text the user picks, pastes or gives to the CLI (`import_settings`, `khairan settings import`) | [§4 Settings](#4-settings), Team settings import, and Texts and lists of the settings |
| Project template import | a TOML text the user picks (`import_project`) | [Project template import](#project-template-import) below, and [§5 Commands](#commands), `import_project` |
| Settings file | the saved settings (table `settings`, JSON) | [§4 Settings](#4-settings), Settings file |
| Agent outputs | the output of the agent CLIs: runs (answer, session id, tools, model, errors), `--version`, the lists of models and connectors, `mcp add` / `mcp get` / `mcp remove`, Gemini CLI's user settings (`khairan` and former `steno` MCP servers) | [Agent outputs](#agent-outputs) below |
| Summary JSON block | the JSON block at the end of a summary written by an agent | [Summary JSON block](#summary-json-block) below |
| Correlation references | the references block at the end of a correlation written by an agent | [Correlation references](#correlation-references) below |
| Sidecar JSON lines | the audio sidecar's standard output, and its log on standard error | [Sidecar JSON lines](#sidecar-json-lines) below, and [§2](#2-khairan-audio-sidecar-protocol) |
| The sound of a watch | what the app of a watch says of a recording, and the pieces of its sound, carried by the phone's system (phone app only) | `crates/khairan-core/src/inbound/wrist.rs`, [§12](#12-watches): a message of 100 KB at most, version 1; the recording's id is a lowercase UUID (it names a folder); 48 hours, 3,000 pieces, 500 stretches, 500 asides and 2,000 marks at most, every moment within the recording's two days; a piece of 4 MiB at most, whose length and SHA-256 are those the watch said. Refused whole otherwise, and never said to be here: the watch keeps what it has. The sound itself is read frame by frame (ADTS): what is not whole is silence |
| Transcripts | the sentences of a meeting, and the user's corrections of them (`edit_segment`) | [Transcripts](#transcripts) below |
| Call-window titles | the titles of the call apps' windows | [Call-window titles](#call-window-titles) below |
| Calendars | the calendar sources of the computer, read by the audio sidecar (`calendar` answers) | [Calendars](#calendars) below |
| MCP requests | the MCP client of the user's agent (`khairan mcp`); the `--args` of `khairan mcp call` | [MCP requests](#mcp-requests) below |
| HTTP API requests | `khairan serve` clients | [§7](#7-http-backend-khairan-serve) |
| Bulk deletion ids | the lists of meetings or projects to delete (`delete_meetings`, `delete_projects` and their previews; `khairan meetings delete`), and of notes to trash or move (`delete_memos`, `move_memos`) | [Bulk deletion ids](#bulk-deletion-ids) below |
| Extract selections | the sentences and title of a new extract (`create_extract`, `rename_extract`) | [§5 Commands](#commands), `create_extract`: at most 2,000 sentence ids (the HTTP dispatcher keeps at most 2,001 as it reads them, the Tauri command refuses more), each one checked against the meeting (not private, not an echo); the title on one line, 500 characters at most (`inbound::text::checked_line`) |
| Meeting tags | the tags the user types (`set_meeting_tags`, `tag_meetings`), a tag filter (`tag` of `list_meetings`, `search`, `search_meetings`), the `tags` of a `.khairan` file | `crates/khairan-inbound/src/tags.rs`: each tag on one line (`inbound::text::single_line`), a leading `#` removed, compared by its lowercase form. Typed: refused over 40 characters or over 30 tags once repeats are left out, empty ones left out. From a file: [§5 `.khairan` files](#khairan-files), cleaned, never refused (1,000 entries at most). A filter that is empty once cleaned filters nothing |
| People names | the name or key of a person (`get_person`, `find_people`, `merge_people`, `separate_person`, #1035) | `crates/khairan-core/src/core/people.rs`: refused over 200 characters (`inbound::text::checked_line`), then compared by its key (`text::normalize`: lowercase, no accents, punctuation as spaces); empty once normalized: nobody (`null`, `[]`, `false`), or « personne introuvable » for `merge_people`. Only used to find people already in the meetings: never stored except as a merge of two keys found there |
| Selection ids | the lists of meetings or projects to share at once (`preview_share_selection`, `export_selection_archive`, `save_selection_archive`; `khairan export-selection`) | [Selection ids](#selection-ids) below |
| Meeting title on the command line | `khairan listen start --title`, `khairan-app --title=` | `inbound::text::meeting_title_arg`: one line (control characters and line breaks become spaces, trimmed), 200 characters at most (refused above), empty = no title. Visible to other programs of the account as a process argument |
| Remembered voices files | `voices/people.json` and `voices/waiting/<meeting id>.json` in the data folder | [Remembered voices files](#remembered-voices-files) below |
| CLI files | files given to the `khairan` CLI | [CLI files](#cli-files) below |
| Update metadata | the description of a new version, read when checking for updates | [Update metadata](#update-metadata) below |
| Local model catalogue | `agent/local-models.json`, or the one in the data folder | [§4 Settings](#4-settings), `agent.local_model` |
| Sténo 1.x's app | the `Info.plist` of a `Steno.app` in `/Applications`, `~/Applications` or the folder `Khairan.app` runs from, and the list of running processes (`/bin/ps -axww -o comm=`), read by `old_app_status` and `trash_old_app` | `crates/khairan-core/src/old_app.rs`: the `Info.plist` is read up to 1 MB (`inbound::bytes::read_bounded_file`) as an XML property list; only the `<string>` right after the `CFBundleIdentifier` key of the top-level `<dict>` counts, compared exactly with `app.getsteno.steno`. A larger, binary, malformed or missing plist, or any other identifier: not Sténo 1.x, never touched. Each `ps` line is the absolute path of a process's executable (other lines dropped); when `ps` fails, the app counts as running and is not moved |
| Company server | what the server the user connected to answers: its description, lists, the sync manifest, `.khairan` files, team settings, errors | [§13](#13-company-server), Limits on what the app accepts |
| Policy file | the user's `policy.toml`, the policy file of each run read by `khairan policy-hook`, and the tool call the agent's CLI gives the hook | [Policy file](#policy-file) below |

### Remembered voices files

Written by the core, read by it ([§5](#remembered-voices)) through `inbound::voices_file`. Folders
0700, files 0600, each written to a temporary file then renamed.

- `voices/people.json`: `{"version":1,"people":[{"id","name","samples":[{"meeting","label","date","model","vector"}]}]}`,
  32 MB at most, 2,000 people, 100 samples each.
- `voices/waiting/<meeting id>.json`: `{"version":1,"told_apart_at","voices":[{"label","model","seconds","vector","proposal","refused"}]}`,
  2 MB at most, 100 voices. `proposal` and `refused` are identifiers of people.
- `vector`: base64 of little-endian `f32`, 1 to 1,024 finite numbers. Names at most 200 characters,
  labels and models 60, no control character.
- A file over a limit, not of this shape or of another `version` is renamed with `.unreadable`,
  with a warning that names the file alone, and read as empty. A file that cannot be read right now
  is left as it is, and nothing is written over it.
- A set-aside file is deleted by the clean-up 7 days later, so that no voiceprint stays where the
  settings do not list it: `people.json.unreadable` 7 days after it was set aside, a waiting file 7
  days after it was written.

### Project template import

A project template, exported by `export_project` and read by `import_project` (Projects → Import,
a file the user picks): a TOML text. Format version: the top-level key `steno_format`, which
`export_project` writes first (`steno_format = 1`); a template without it is version 1 (exported
before it existed). Versions of Sténo before it ignore the key like any key they do not know, so
their import reads these templates.
Refused, nothing created: a text over 256 KB (262,144 bytes), checked before it is parsed
(« project template too large (over 256 KB) »), a size that holds a base context at its limit in
any script; invalid TOML or a value of the wrong type; a version above 1 (« this file was made by a
newer version of Sténo: update Sténo »), or a `steno_format` that is not a whole number of at
least 1 (« invalid format version (steno_format) »); a name left empty once cleaned. Unknown keys
and sections are ignored.
Cleaned: `name` on a single line (control characters and Unicode line or paragraph separators
become spaces, runs of white space one space, both ends trimmed) of at most 120 characters, cut
with `…` beyond, as for a project created or renamed; `context` with its line breaks written
`\n`, no control character other than `\n` and `\t`, both ends trimmed, at most 60,000 characters
(cut beyond, at a line end when there is one in the second half). The other fields, which an
import never uses to widen the user's choices: `import_project` in [§5](#commands).

### Bulk deletion ids

The `ids` of `delete_meetings`, `delete_projects`, `preview_delete_meetings`,
`preview_delete_projects`, `delete_memos` and `move_memos` (from the interface or a `khairan serve`
client), and the ids given to `khairan meetings delete`. Checked by `crates/khairan-core/src/core/bulk.rs` with `inbound::list`
(`checked_ids`), in the core whatever calls it, and by the HTTP dispatcher as it reads the request
(`inbound::list::bounded`: at most the limit and one more item kept).
Refused as a whole, nothing read or deleted: a list of more than 1,000 ids, counted as given
(« too many items in ids (over 1000) »); a meeting id that is not 1 to 128 characters among
`A-Z a-z 0-9 _ -` (the characters a folder name takes), or a project or note id that is not a positive
whole number (« invalid identifier in ids: “…” », the id on a single line, at most 64 characters);
a value that is not a list of strings (meetings) or of whole numbers (projects, notes). The HTTP API
answers these as an invalid argument (400).
Cleaned: a repeated id is kept once, where it first appears. An empty list deletes nothing.
Then each id is looked up: an unknown one is left out (`not_found`), never an error.

### Selection ids

The `meetingIds` or `projectIds` of `preview_share_selection`, `export_selection_archive` and
`save_selection_archive` (from the interface or a `khairan serve` client), and the ids given to
`khairan export-selection` (`--meetings` or `--projects`). Exactly one of the two lists (« give
meetingIds or projectIds, one of them »). Checked by `crates/khairan-core/src/core/share_selection.rs`
with `inbound::list` (`checked_ids`), in the core whatever calls it, and by the HTTP dispatcher as it
reads the request (`inbound::list::bounded`: at most 1,000 and one more items kept).
Refused as a whole, nothing read or written: more than 500 ids, counted as given (« too many items in
meetingIds (over 500) »: an archive holds at most 500 files); an id, or a value, refused as for
[Bulk deletion ids](#bulk-deletion-ids) above. The HTTP API answers these as an invalid argument (400).
Cleaned: a repeated id is kept once, where it first appears. Then each id is looked up: an unknown one
is left out (`not_found`), never an error.

### CLI files

The files given to the `khairan` CLI are read with a bound, whatever size the file system reports
for them (a device or a pipe reports none): at most the bound and one byte are read.
`khairan settings import` and `khairan replay` read through `khairan_core::read_bounded_file`
(`crates/khairan-inbound/src/bytes.rs`).

| Command | Bound | Then |
|---|---|---|
| `khairan import <file>` | 32 MB, plus 77 bytes for a protected file | the `.khairan` file contract ([§5](#khairan-files)) |
| `khairan import <file>.zip` | 32 MB (only a regular file is opened) | the archive contract ([§5](#khairan-files), Archives) |
| `--password-file <file>` (`khairan export --format khairan`, `khairan export-project`, `khairan export-selection`, `khairan import`) | 4 KB (`share::crypt::read_password_file`) | text (UTF-8); its first line, without its line break (`\n` or `\r\n`), is the password, used as typed; the rest is not used. A password is never taken from the command line, where the other programs of the computer could read it |
| `khairan settings import <file>` | 1 MB, the team settings import's own | text (UTF-8), then the team settings import contract ([§4](#4-settings)) |
| `khairan replay <file>` (and `khairan simulate <file>`, which runs it) | 16 MB, about 190 times the 45-minute sample meeting (`fixtures/daily-45min.jsonl`, 87 KB) | text (UTF-8) in JSON lines ([§2](#2-khairan-audio-sidecar-protocol)); a line that is not JSON is skipped |

A file over its bound is refused with an error that gives the bound, and so is a file that cannot
be read or, where text is expected, is not UTF-8: nothing is imported or replayed. The
policy file of `khairan policy-hook` is the « Policy file » input above.

### Transcript translation answer

The answer of a `translate_transcript` run (#1028) is data, checked in
`crates/khairan-core/src/inbound/translation.rs`: at most 256 KiB, one line `[n] translation` per
sentence of the request, in any order, empty lines ignored, control characters removed. Nothing is
kept from an answer with a number added or repeated, a line without a number (a text on several
lines, words around the lines), a translation longer than four times its sentence plus 200 bytes, or
without the last number (merged sentences shift the numbers). Otherwise a sentence missing or left
empty is asked for once more. A translation is only saved if its sentence still has the text that was
sent, is still in the transcript and is not an aside or an echo.

### Summary translation answer

The answer of a `translate_report` run (#1028) is data, checked in
`crates/khairan-core/src/translate.rs` before anything keeps it: at most 2 MiB, cleaned as a
multi-line text (control characters removed), the data delimiters taken off. It must have the
summary's shape: the same headings (number and levels), list items and checkboxes, table rows,
quoted and code lines, code spans, transcript times, ticket keys, links and addresses. A key whose
prefix is one letter followed by digits (`T4-2026`, `S1-2027`: a quarter, a semester) is not
checked, its letter changing with the language. One that differs is asked for once more, then the
job fails and nothing is replaced. In every language, a known section (the procedure's headings and
the correlation's) whose translated heading Khairan would not recognize gets its English name in a
comment (`## In brief <!-- Summary -->`), so that it is found again: a correlation that no longer
holds is left out of the translations as of the summary. A translation is shown as Markdown, like a
summary.

### Imported recordings

Checked in `crates/khairan-core/src/inbound/recording.rs`, before anything reads the file:

- the path is absolute, and the file exists once symbolic links are resolved, as a regular file;
- its extension (any case) is one of `wav`, `wave`, `mp3`, `m4a`, `m4b`, `aac`, `mp4`, `m4v`,
  `mov`, `ogg`, `oga`, `opus`, `flac`, `aif`, `aiff`, `caf`, `webm`, `mkv` (« format de fichier
  non pris en charge » otherwise);
- not empty, and 20 GB at most.

The core reads only its name, its size, its dates and the header where a recording says when it was made. The
start of the meeting is, in this order: the date inside an MP4 or QuickTime file (`mvhd`; less the length of the
recording when Android's own recorder wrote it, which dates the end) or inside a broadcast WAV (`bext`, local hour);
a full date with an hour in the name (`20261226_103000`, `2026-12-26 10.30`, local hour); the file's
creation, else its last change. A date before 2 January 2000 or in the future is passed over. The title comes from
the name without its extension (`_` made spaces, one line, 200 characters at most). The content is
decoded by the audio sidecar (§2, Recording import), which says when it cannot read it
(`file_unsupported`, `file_damaged`, `file_protected`, `file_empty`). The sentences it sends back
are cut like those of a live meeting ([Sidecar JSON lines](#sidecar-json-lines)) and are data,
never instructions. `title` and `context` given with the import are cleaned like a meeting's title
(one line) and its context (60,000 characters at most); `startedAt` must be RFC 3339.

### Imported transcripts

Checked and parsed in `crates/khairan-core/src/inbound/transcript.rs`:

- the path is absolute, and the file exists once symbolic links are resolved, as a regular file;
- its extension (any case) is `vtt`, `srt`, `txt`, `md` or `markdown` (« format de transcription
  non pris en charge » otherwise); not empty, and 16 MB at most, read bounded whatever its size says;
- UTF-8 (a byte order mark is dropped) or UTF-16 with its byte order mark; any other encoding, and a
  file holding NUL characters, is refused (« encodage non reconnu : enregistrez la transcription en
  UTF-8 »); line breaks are made `\n`;
- at most 50,000 sentences (more is refused); each sentence is cleaned to one line and cut at 5,000
  characters, each speaker's name to one line and cut at 60 characters; a file with neither a
  sentence nor notes is refused (« aucune phrase trouvée dans ce fichier »).

Formats:

- **WebVTT**: the file must start with `WEBVTT`. `NOTE`, `STYLE` and `REGION` blocks are skipped. A
  cue (`start --> end`, times `[hh:]mm:ss.mmm`, a comma accepted) is one sentence, or one per speaker
  when it holds several: the speaker comes from a `<v Name>` voice span, else a `Name:` prefix; a cue
  without one keeps the previous cue's speaker, and a line starting with `- ` is another, unnamed,
  speaker. Tags (`<i>`, `<c.x>`, inner times) are removed and character references decoded. A cue
  whose end is before its start ends at its start; a block without a valid timing line is skipped
  (a truncated file keeps its whole cues). Times are kept as given: offsets from the start.
- **SubRip**: as WebVTT, without the header; `{\…}` overrides and HTML-like tags are removed, and a
  line starting with `-` is another, unnamed, speaker.
- **Text**: a header between two lines of `===` at the start of the file, when there is one, is
  read like a front matter (`Key: value` lines; another line is the title), then: one line, one sentence. `Name: text` names its speaker (the first `:` not inside a time);
  a line holding only `Name:`, or a name and a time (`Name  0:03`, `0:03 - Name`), starts that
  speaker's turn; a time at the start of a line (`[00:01:02]`, `(01:02)`, `00:01:02 `) or alone on
  its line times the next sentence; `Name (0:03): text` and `Name [0:03]: text` too. Several turns on
  one line separated by runs of spaces (`Me: Yes.  Them: No.`) are split. A line without a name
  continues the previous speaker. A name is at most 60 characters and 4 words, starts with a capital
  letter (or is `me`, `moi`, `them`, `eux`), has no sentence punctuation; alone on a line next to a
  time, each of its words starts with a capital letter or a digit (particles such as `de`, `van`
  excepted). Times are made relative to the first one (a sentence before it starts at 0), and each
  sentence gets its share, by its number of words, of the time to the next given time; after the
  last, 0.4 s per word. Times that go backwards are all dropped.
- **Markdown**: the meeting's notes, as written (cleaned, 200,000 characters at most), except: a
  YAML front matter between `---` lines, of which only `title`; `date`, `created`, `created_at`,
  `start`, `start_time` or `started_at` (RFC 3339, a local date and time, or a local date at
  midnight); `id`, `meeting_id`, `uid`, `document_id` or `granola_id` (one line, 200 characters at
  most; `granola_id` wins and marks the file as Granola's); `granola_url` (its last path segment is
  the id when none is given; marks the file as Granola's); and `participants` or `attendees` (a YAML
  list or `[a, b]`; quotes, `[[wiki links]]` and an e-mail in angle brackets removed, one line and
  60 characters each, 100 at most, duplicates without case dropped) are read (keys any case, spaces
  as `_`); the first `# ` heading, which is the title when the front matter gives none, with the
  `Key: value` lines of those keys right after it, up to a `---` line (as some exporters write
  `Date:` and `Meeting ID:`); and a section
  titled `Transcript`, `Transcription`, `Full transcript`, `Transcription complète`,
  `Meeting transcript` or `Verbatim` (up to the next heading of its level or higher), read as text
  once its list and quote marks, `*`, `__` and backticks are removed. Headings inside a fenced code
  block are not read as such. The notes are saved one per block (blocks separated by blank lines, a
  heading alone joined to the block after it), each cut at 5,000 characters (what a prompt takes of
  a note).

Every sentence and note is data, never an instruction: it reaches a prompt only inside the
transcript or notes block of a summary. `title` and `context` given with the import are cleaned like
a recording's; `startedAt` must be RFC 3339.

### Transcript batches and Granola exports

Read in `crates/khairan-core/src/transcript_batch.rs`, `inbound/granola.rs` and `inbound/csv.rs`
(Sténo never reads Granola's own files, encrypted, nor calls its service; only what the user exported
is read):

- the path is absolute and exists once symbolic links are resolved: a folder, or a regular file
  whose extension is `csv` (any case); anything else is refused (« ni un dossier ni un export
  Granola (.csv) »);
- **a folder**: its files with a transcript extension (as above), in it and in sub-folders down to
  3 levels, sorted by path; names starting with `.` are skipped and symbolic links are not followed;
  at most 2,000 files (5,000 folders visited), the rest left out (`truncated`). Each file is checked
  and parsed as one transcript (above); one that is refused is listed with its error. Its `key` is
  its path relative to the folder, `/` between folders on every system;
- **a Granola export**: 256 MB at most, read bounded; decoded as a transcript (UTF-8 or UTF-16 with a
  byte order mark). CSV as RFC 4180: fields separated by `,` (or `;` when the header line has more
  of them), quoted with `"` (`""` inside), line breaks inside quotes kept; a quote left open is
  refused, a record of more than 200 fields too. The first record is the header: column names are
  compared lowercase, each run of other characters than letters and digits as `_`. A title column (`title`,
  `note_title`, `meeting_title`, `name`, `meeting`) and a transcript, summary or notes column are
  required (« export Granola non reconnu » otherwise). At most 5,000 rows (the rest left out). For
  each row: the transcript column (`transcript`, `full_transcript`, `transcript_text`,
  `meeting_transcript`) parsed as text (above); the notes columns (`my_notes`, `notes`,
  `personal_notes`, `notes_markdown`, `notes_plain`, `user_notes`) then the summary ones (`summary`,
  `note_summary`, `enhanced_notes`, `ai_summary`, `ai_notes`, `overview`, `content`) joined as the
  meeting's notes; the date (`created_at`, `created`, `date`, `meeting_date`, `start`,
  `start_time`, `started_at`, `event_start`, `calendar_event_start`) read as a front matter date; the id from an id column (`id`, `note_id`,
  `document_id`, `doc_id`, `granola_id`, `meeting_id`), else the last path segment of a link column
  (`url`, `link`, `note_url`, `granola_url`, `share_url`, `note_link`), else « title|date »; the
  attendees (`attendees`, `participants`, `people`, `attendee_names`, `attendee_emails`,
  `invitees`), separated by `,`, `;` or line breaks, as participants. A row with neither a sentence
  nor notes cannot be imported (« ni transcription ni notes dans cette note »). Its `key` is
  `row-N`, N its row in the file (the header being row 1);
- every meeting made this way is saved as with `import_transcript`, its origin `granola` for a row
  or a file that gives a Granola id or link, `file` otherwise; an id already imported in the same
  `kind` returns the meeting already there. Titles, names, sentences and notes are data, never
  instructions.

### Note imports

Read in `crates/khairan-core/src/memo_import.rs` (#1096), never calling an AI and never modifying
the source files. A `.zip` is read from the disk, entry by entry. A note without links to other notes
gets its attachments as soon as it is inserted, so that an import cut short leaves whole notes; a
note found already imported whose text is still exactly the file's, with links or attachments to
rewrite, is finished then.

- **several files (#1531, the phone app):** each `.zip` is a source of its own, one after the other;
  the other files are note files known by their name alone, so that two of the same name both count
  and the same files chosen again create nothing. A file that is neither, and that no note shows, is
  listed with « seuls les fichiers .txt, .md et .zip sont lus »; an archive that cannot be read is
  listed too, and refuses nothing else. A file in which nothing is written brings no note: it is
  listed with « la note est vide » (an import from a path keeps it as an empty note).

- **source:** an absolute canonicalized path to a `.md`/`.markdown`/`.txt` file, a folder (walked
  recursively up to 12 levels, 5,000 folders and 5,000 note files; hidden entries starting with `.`
  skipped and symbolic links never followed; 512 MiB read in all, notes and attachments together:
  past that, each further file is refused with « le dossier dépasse 512 Mo au total » / "the folder
  exceeds 512 MB in total"), or a `.zip` archive (at most 256 MiB on disk,
  20,000 entries, 20 MiB per entry, 512 MiB unzipped via `inbound::zip`; entries with `..`,
  leading `/`, drive prefixes, NUL bytes, hidden segments or `__MACOSX` skipped);
- **decoding:** UTF-8 (with or without BOM), UTF-16 LE/BE with BOM, else Windows-1252; `\r\n` and
  `\r` normalized to `\n`. Each raw note file is bounded to 2 MiB before UTF-8 validation against
  the 1 MiB note body limit;
- **front matter:** hand-written reader for `.md`/`.markdown` files (`title`, `created`/`date`,
  `updated`/`modified`, `tags`). Unknown keys are preserved verbatim at the top of the body inside
  a fenced code block whose backtick fence is strictly longer than any run of backticks inside them.
  `confidential: true` makes the note confidential whatever the import asks (and is not kept as
  text); `title: ""`, written so, is a note without a title;
  Dates are normalized to RFC 3339 (falling back to file/zip timestamps, then now) and preserved
  across pass-2 rewriting. A file's creation date is the earlier of its creation and modification
  times (a copied file keeps its modification time but is born later on Linux and Windows), and a
  note is never changed before it was created: when the change date is earlier, a front-matter
  creation date wins, else the creation date becomes the change date. When no front matter `title` key is given (or an empty one other than `""`), a leading `# Heading` is used as
  the title and stripped from the body, else the file stem;
- **limits & security:** the same limits as typed notes apply (500-char title, 1 MiB body, 30 tags
  of ≤ 40 chars); files failing validation are listed with their localized `error` and skipped.
  Any pre-existing `steno:` links or file references in imported text are neutralized before
  intra-import link conversion so an imported file can never forge live references. Referenced
  attachments (`![[img.png]]`, `![](path)`, `[doc](doc.pdf)`) are looked up next to the note then
  inside the import root only (single-file imports never read sibling files; absolute paths, `..`
  escapes and symlinks are refused) and stored through `memo_files` (20 MiB cap, SHA-256
  deduplicated). Imported notes record `(source_path, content_sha256)` in `memo_origins`: unchanged
  files are skipped on re-import, while modified files are imported as new notes. Only live notes
  count: a file whose note is in the trash is imported again as a new note (links of the import go
  to it), and the trashed note keeps its origin, so restoring it gives it back as it was, next to
  the new one;
- **a phone's export (#1457):** what is under `_khairan-files/` at the top of the source is only
  attached files, never notes, whatever their extension;
- **folders (#1221):** each note goes into the folder matching its path relative to the import
  root (`Lectures/Romans/Dune.md` into `Lectures` › `Romans`; a note at the root of the import, and
  a single-file import, into the destination itself), below the destination: the chosen folder
  (`folderId`, #1243, whose project the notes take), or the root of the chosen project or « No
  project ». Each path segment becomes a folder name as typed names are cleaned (one line, cut to
  200 characters, a segment empty once cleaned skipped); an existing folder with the same name, case
  aside, is reused, a missing one created after its siblings; past 24 levels from the project's root
  (the destination's own depth included), the note stays in the 24th. A folder that cannot be
  created makes its note fail with its localized error, never land elsewhere.

### Linked note folders

Read and written in `crates/khairan-core/src/memo_sync/` (#1245), never calling an AI and never
running git (no commit, pull, push, nor history read):

- **folder:** an absolute path, canonicalized; refused when missing or not a folder, Khairan's data
  folder or a folder inside or around it, already linked or inside or around a linked one. Walked
  up to 12 levels, 10,000 folders and 20,000 Markdown files (`.md`, `.markdown`); hidden entries
  (`.git`, `.obsidian`, `.trash`…, `.khairan/` aside: below) and symbolic links are never read, written nor followed, and other
  files only read when a note embeds them or when they are copies of its attachments (below). A walk cut by those limits, or by a sub-folder that cannot be read, is incomplete: what
  it did not see is never taken as deleted;
- **decoding:** as [Note imports](#note-imports) (UTF-8 with or without BOM, UTF-16 with BOM, else
  Windows-1252; line ends normalized), each file bounded to 2 MiB raw and 1 MiB of body;
- **front matter:** Khairan owns `khairan_id` (the note's stable id, a UUID it writes), `title`,
  `created`, `updated` (`date` read as `created` when that is missing) and `tags`; every other line
  is kept verbatim and written back as it was. A `created` or `updated` that does not parse stays
  as written (Khairan writes none over it); the first valid `khairan_id` is the file's, an invalid
  one is kept as a comment (`# khairan_id: …`) and another valid one dropped. No rule for a first heading: a file is read back
  exactly as written. A title on one line, 500 characters at most; tags as typed ones; dates parsed
  by `steno_protocol::parse_rfc3339`, else the file's modification time;
- **ids:** a file without `khairan_id`, or with one no note holds, becomes a new note and gets its
  id written into its front matter (the only change Khairan makes to a file it did not write). A
  file whose id another file of the folder holds too, or a note whose file is still in another
  linked folder (a copy), becomes a new note with a new id. One with the id of a confidential note, or of a
  note that was when it was deleted for good, becomes a confidential note, and is deleted at once;
- **references:** a `steno:` reference in a file stays only when Khairan wrote that address in
  that file; any other (nested ones included) becomes its label, so a file can never forge a
  reference;
- **attached files** (#1277, `memo_sync/attachments.rs`): each attachment a note cites by
  `steno:file/<id>`, and owns, is copied to the folder when the note's file is written, and cited there
  by the copy's path relative to the note, percent-encoded where Markdown needs it (letters of any
  language kept, 512 bytes at most, else the address stays). Read back, a link or an image whose
  path is that of a copy becomes `steno:file/<id>` again; any other path is an embedded file (below).
  - *Where*: the folder the link's copies are in, else the one most files embedded by the notes are
    in (not the root), else `attachments/`; under the attachment's name made safe for a disk. A name
    taken is never written over: a file already there with the same content is used as it is (two
    notes may share one), else the next free name is taken (`plan (2).png`), as is one a note of the
    folder embeds. A Markdown attachment is not copied (it would come back as a note).
  - *Moves*: a note moved, on either side, has its paths written again from its new folder. A copy
    moved on disk keeps its attachment when the note's file names it at its new place.
  - *Changed on disk* (size or modification time, then SHA-256; 20 MB at most, else told in
    `file_errors`): the new content becomes an attachment the note cites instead; the one added in
    Khairan stays in the note's list, one the sync had made is deleted. A note saved less than 10 s
    ago waits. *Removed on disk*: not written again, and the attachment stays,
    unless the note's file went too: it comes back with that file.
  - *Removed*: the copy goes to the vault's `.trash/` (else deleted) when its attachment or its note
    is deleted for good, or when the note leaves the link; it is deleted outright when the note
    becomes confidential, and nothing of a confidential note is ever copied. Only a file Khairan
    wrote, unchanged since, that no other note uses, by a citation or by an embed (one not read yet
    included). A note in the trash keeps its copies. After a folder is unlinked and linked again, the
    files found there count as not written by Khairan.
  - A note synced before attachments were copied, or whose copy failed (told in `file_errors`), is
    written again at the next full pass;
- **embedded files** (#1277, `memo_sync/embeds.rs`): the path of an embed (`![[path#…|label]]`,
  `![label](path "title")`, `<path>` with spaces, `%20` decoded) is read outside code, 1,000 bytes at
  most, with an extension that is not `.md` nor `.markdown` and no scheme (`https:`, `data:`,
  `steno:`); the shared table is `fixtures/references/embeds.json`. It means the file at that path
  next to the note, else from the linked folder, else the only file of that name in the folder (case
  and Unicode form aside); several files of that name: none. Never a file outside the folder (an
  absolute path, a `..` that leaves it), hidden, or reached through a symbolic link (checked again
  before the read). The file becomes an attachment of the note with the limits and types of
  [Note attachments](#note-attachments), or means the one the note has already with that content.
  Only the files a note embeds are looked at, and one is read only if its size or modification time
  is not what it was when last read for that note; 200 files and 256 MB a pass, the others at the
  next ones. A file changed on disk replaces the attachment the sync had made, unless the note
  cites it by `steno:file/<id>`; one removed from the disk leaves it; an attachment deleted in Khairan
  is not made again until its file changes. A file refused (over 20 MB, unreadable) is left as it is
  and told in the link's `file_errors`. Nothing is read for a confidential note;
- **wikilinks** (#1276, `memo_sync/wikilinks.rs`): `[[Name]]` in a note of a link is text that may
  mean a note of that link, looked up when shown (`resolve_wikilinks`, « Cité dans »), never stored
  as a reference. Read like references (not in code, `\[` is text, 1,000 bytes at most, never inside
  a reference's label; the shared table is `fixtures/references/wikilinks.json`); an embed
  (`![[…]]`), `[[#Heading]]` and `[[1]](https://…)` are not wikilinks. The name, without its heading,
  label and `.md`, is compared with the files' paths, case and Unicode form aside: the file at that
  path from the linked folder, else the only one whose path ends with it. No file, or several: it
  stays text. Never meant: a meeting or an attachment, a note outside the link, in the trash, or
  confidential (its flag or its project's, read at that time and not only at the last pass). A
  wikilink never makes the note that holds it confidential: its text came from, or went to, a file
  in clear, and it stops meaning the note that became confidential;
- **wikilinks to a renamed note** (#1279, `memo_sync/renames.rs`): when a pass renames or moves a
  file because its note was renamed or moved in Khairan (or a folder above it), the notes of the link
  naming it are recorded (`memo_wikilink_renames`), with the links typed on disk that the same pass
  brings in. A name the file had for less than 15 s is not recorded: a title is saved while it is
  typed, and a link that happens to hold a name it only went through is not that note's. 15 s after
  the last rename, the new name is written in the notes recorded, checked against their revision like
  any edit; their `updated` date does not move, and their files are written by the next pass, with the
  conflict rules below. A note saved less than 15 s ago is left for later (it may be being typed in),
  and so is one that could not be written (a database error). More than 10 notes to change in one
  link: nothing is written, a notification and `pending_wikilinks` ask the user; the notes that could
  not be written then still wait. Nothing is written for a name that means the note again, a note that
  became confidential (read again just before each write), was deleted or left the link, or a new name
  a wikilink cannot hold (`[ ] | # \` in a folder's name). Not followed: a note renamed while it was
  confidential or in the trash (it had no file then), and embeds of notes (`![[Name]]`);
- **what Khairan touches:** only the files it wrote or linked (`memo_sync_files`) and new files it
  creates under a name not taken: names are compared as macOS and Windows compare them (case and
  Unicode form aside), and a new file is put in place only if nothing is at that name then (a hard
  link the system refuses when the name is taken; a file or symbolic link the walk did not count
  makes it take the next free name). A synced file is written over only if it still has the hash
  last synced, checked right before (else both texts are kept as a conflict), and is flushed to the
  disk first. The ids written back into the files of a folder being linked are flushed by batches
  of 500 (one flush of the drive for the batch, before any of them replaces its file), and their
  notes inserted 50 to a transaction: linking a folder of 10,000 files takes a few seconds. A note that leaves the scope of a link takes its file along only if that file was not
  edited since; otherwise the file stays and becomes a note there (when the note is confidential, so is
  the one its file becomes, and the file is deleted). Once the user's devices exchange their notes, a
  text that the note had before is no edit. A confidential note is never written; a note made confidential
  has its file deleted outright (not moved to the trash), with a notification that a git history
  or a backup may keep earlier versions; a project made confidential pauses its link, its files
  left as they are. A file removed by Khairan goes to the vault's `.trash/` (next to the nearest
  `.obsidian`), else is deleted; one of a confidential note never goes there, whatever removes it. Writes are atomic (a hidden `.<name>.khairan-tmp` file, then put
  in place); confidentiality is checked before the temporary file is written and again just before
  it is put in place, and a temporary file a crash left is removed at the next pass;
- **both sides changed:** the note keeps its text and is written to its file; a copy of the note
  beside it holds the file's version (« <title> (conflit <date>) », "<title> (conflict <date>)" in English), and a notification names it.
  A note edited on disk while open in the editor has its revision raised: the editor's next save is
  refused as a `MemoConflict` (#1152), never written over the file's version;
- **changes made on disk:** checked in full at each start, and while Khairan runs by polling
  (`memo_sync/poll.rs`, the heartbeat owner only, never the CLI): every 5 s (at least ten times as
  long as the last walks took), each link that syncs is walked for names, sizes and modification
  times only (no file opened, no database connection held) and compared with what its last pass
  left there, kept in memory. A file new or changed is read once it has settled (the same size and
  modification time on two polls in a row, or a modification time more than 1 s old); a file gone
  counts as removed when it is still gone at a poll at least 4 s after it was first missed, and not
  while other files of the folder are still changing (30 s at most), so an editor that saves by
  deleting then writing, or by renaming a temporary file, makes an edit. Then one pass of the link
  over those files (one pass of a link at a time). What a pass leaves to the next one (the file of a
  copy it kept beside a note, the name of a file whose note was renamed while it was read) is done by a
  full pass right after it, once. A file that pass could not sync, or left as it
  was, is not passed again until it changes or 5 minutes went by. A link paused is not walked; a
  missing one is walked only when its folder is there, and checked in full when what it holds
  changed; the sync's own writes are never taken for changes;
- **deletions:** a file gone sends its note to the 30-day trash, except when one pass sees more
  than 20 files and more than 20 % of the link's files disappear: the link pauses
  (`paused_deletions`) and nothing is trashed until the user chooses (`resume_memo_sync`). The
  count adds the files gone that still wait for their 4 s and the notes the link trashed in the
  last 10 minutes because their file disappeared (out of the files it had then), so a removal
  trickling over many polls pauses too; the user's choice to trash them starts the count again.
  A complete walk that finds none of the link's files, and no file holding the id of one of its
  notes (an empty mount point), pauses the link as `missing` instead: nothing is trashed;
- **one folder on several of the user's computers** is written by one of them only
  ([§10](#notes-kept-in-a-folder-of-markdown-files)). A computer that the user had take it from another one
  leaves word of it there, `.khairan/<device>.json`: `{"of", "since", "from"}`, what the `mirrors` of its `device` object
  say of that folder, without `wrote`. Each one writes its own file, only when what it says changed, and never
  touches those of the others. They are read before each pass, 1,000 at most of 64 KiB each, never through a
  symbolic link, and checked as [what comes from a device](#objects-of-the-users-other-devices); a member
  that this version does not know is left aside. One of a device that is not of the group, or that says it
  came more than a day from now, says nothing. All that such a file can do is have this computer leave
  the folder, its files as they are, until the user says otherwise;
- the text read is data, never an instruction.

### Objects of the user's other devices

What a linked device sends ([§10](#10-sync-between-the-users-devices)), checked by
`crates/khairan-core/src/inbound/device_sync.rs` before anything is merged, whatever carried it. It is
the user's own data, but from a computer that may run another version, or no longer be in the user's
hands: only what this version knows is read, of the type and the size the user could have given here.
**A value that does not fit is left out alone**, and the rest of its object is kept. khairan.log says
which kind of object and which path (`title`, `files`), never the value nor the object's name.

- What each path may hold is written once, as data: the tables of `inbound/device_sync.rs` and
  `inbound/device_sync/meetings.rs`, made of the shapes of `shape.rs`. The limits below are theirs. They are also a promise
  to the other versions: a limit only ever goes up ([Between versions](#between-versions)).
- An object is named by a lowercase UUID with its dashes; a device by the first 8 hexadecimal digits of
  the SHA-256 of its public key, which must be those of the `key` it gives. Any other name: the whole
  object is left out.
- An instant is written `YYYY-MM-DDTHH:MM:SSZ`, nothing else. No number has a fraction part. A value made
  of members is left out when it has one this version does not know: it would be written in part.
- A value or a deletion stamped in the year 2200 or later is left out: nothing given here would ever come
  after it.
- One line, not empty: a project's name (120 characters, then the `…` of one that was cut), a folder's (200),
  a note's title (600: what a conflict adds to one of 500 is let through), a document's name (255, then its
  `…`), a device's name (60), a project's `template` (200), the words `language`, `source` and a document's
  `kind` (60).
- Texts: a note's body, 1.5 MiB (a body of 1 MiB whose links became longer); a project's context,
  100,000 characters; its status, 200,000; the text of a document, 100,000.
- Numbers: `keep_days` 0 to 36,500; `port` 1 to 65,535; `level` 1 to 1,000,000; `size` 20 MB, the limit of an attachment.
- `tags/<key>`: a tag as `inbound::tags` cleans it, 40 characters at most, under its own key.
- `files/<uid>`: a name `inbound::file_name` accepts as it is (never a path), a media type, a SHA-256 of 64
  hexadecimal digits, at most 1,000 paths by which the note shows it (2,000 characters each). A name of
  a sound or video file (`inbound::recording`) is left out.
- The content of an attachment is kept only when it is the one its SHA-256 names, and goes through the
  checks of [Note attachments](#note-attachments): one that turns out to be a sound or a video is not
  stored.
- `addresses`: 16 at most, 255 characters each. `mirrors`: 1,000 at most, each taken from 100 devices and with
  5,000 copies at most, whose places are paths of 1,000 characters below the folder, without `..` nor anything hidden.
  `asks`: 100 at most, `answers`: 1,000; one entry that is not as described leaves the whole list out. `ai`: 20 at most for a
  summary and as many for a question, whose names are lines of 60 characters.
- Of a meeting (`inbound/device_sync/meetings.rs`), the limits are those of the [`.khairan` files](#khairan-files), or
  what this computer accepts itself when that is more: a transcript of 200,000 sentences of 20,000 characters, whose
  places in the recording are whole milliseconds; a summary of 2 MiB and 500 references; an action or a decision of
  5,000 characters; a line of the notepad of 1,000,000; a passage of 2,000 sentences. A link is an `https` one, else the
  value that holds it is left out. No value says that something is private: one that would is left out.

### Questions of the user's other devices

A question goes from a phone to a linked computer with the text of its meeting, and the answer comes back
([§10](#questions-asked-of-a-computer)). `crates/khairan-core/src/inbound/device_sync/questions.rs` checks both: the phone cuts
what it sends to this measure, the computer does it again to what comes, and the phone to the answer.

- The question: 2,000 characters. A longer one is refused, on either side: cut, it would be another question.
- What was said: 200,000 characters, of which the end is kept, from the start of a sentence. The user's notes and the
  summary: 40,000 each, of which the start is kept. The title: one line of 600.
- The last 5 questions answered before it, and their answers: 2,000 characters each.
- The answer: 100,000 characters.
- How long ago it was put, for a meeting that only the computer has: 30 days.
- The name of the question is a lowercase UUID with its dashes: any other one ends the connection. A meeting or a project
  under any other name counts as one without a name, and `started_at` that is not an instant (`YYYY-MM-DDTHH:MM:SSZ`) as none.

All of it is given to the AI as data, never as instructions, but for the question itself.

What a computer says [it listens to](#what-a-computer-listens-to) is checked by `inbound/device_sync/listening.rs`: the title,
one line of 600 characters; the call app, 200; 30 days since it started. A meeting whose name is not a UUID as above is left
out, and so is such a project. A phone asks after 200 meetings at most, and the computer reads no more of them.

### Sidecar JSON lines

The audio sidecar's standard output, one JSON object per line in UTF-8
([§2](#2-khairan-audio-sidecar-protocol)), read by `crates/khairan-core/src/sidecar.rs` with
`inbound::lines`. A line of more than 1 MB (1,048,576 bytes), or one that is not UTF-8, is dropped
and the next line is read: khairan.log notes its length, never its content. A line that is not JSON,
or whose fields do not decode, is skipped and logged with its shape only (field names and JSON
kinds). Unknown fields and event types are ignored. Then, per event:

- `segment`: `text` is a sentence ([Transcripts](#transcripts)). `ts` is kept as sent when it is an
  RFC 3339 time of at most 64 bytes, and replaced by the core's own time otherwise. `speaker` gives
  the label `Eux-N` only when it is a number, with or without an `S` before it (`S3` or `3` →
  `Eux-3`), and the label at most 60 characters; anything else gives `Eux`.
- `retranscription`: each item's `text` is a sentence ([Transcripts](#transcripts)).
- `wake_test`: `text` is a sentence.
- `diarization` and `file_done`: of `voiceprints` ([§2](#voiceprints)), one is kept when `vector`
  holds 1 to 1,024 finite numbers, `seconds` is finite and positive, and `speaker` and `model` are
  1 to 60 characters without control characters; at most 100 per message. One that does not decode
  or is out of these bounds is dropped, without a log line; the turns and the other voiceprints are
  kept.
- `dictation`: `state` is `recording` or `transcribing`, otherwise the event is dropped; `id` on a single line, at most 64 characters.
- `inserted`: `id` on a single line, at most 64 characters; an `outcome` outside the list is read as `failed`.
- `dictation_done`: `id` on a single line, at most 64 characters; `text` has control characters removed, whitespace normalized, and is bounded to 1 MiB (1,048,576 bytes, `clean_dictation`).
- `call` and `teams_call`: `title` is a [call-window title](#call-window-titles); `app` on a single
  line, at most 64 characters.
- `error`: `code` on a single line, at most 64 characters; `message` on a single line, at most 300
  characters, before it reaches khairan.log, the live state or a notification.
- `ready`: `version` and `asr` on a single line, at most 64 characters each.
- `aside`: `t` is from 0 to the longest a recording can be (that of a 16 kHz mono PCM WAV), otherwise
  the event is dropped.
- `hotkey`: `state` is `pressed` or `released`, otherwise the event is dropped; `id` on a single line,
  at most 32 characters. The core then keeps the event only for an id it sent in its last `hotkeys`
  command.

The sidecar's standard error is its log: each of its lines is copied to khairan.log on a single line,
at most 2,000 characters, bytes that are not UTF-8 replaced by U+FFFD; an empty line is left out. A read error on either
stream (not a bad byte) ends that stream's reading and is noted in khairan.log.
Single-line texts cut to their limit end with `…`.

### Transcripts

The sentences of a meeting come from the sidecar: live (`segment`) and, when the meeting ends, from
its retranscription (`retranscription`, which replaces the text of a live sentence). Their text is
read as a multi-line text (general rules above), both ends trimmed, and cut at 20,000 characters,
the limit of a `.khairan` file's sentences: a sentence is never refused for its length. A sentence
empty once cleaned is not saved, and an empty retranscription keeps the live text. Speakers are the
core's labels: `Moi`, `Salle`, `Eux`, and `Eux-N`, made from a number the sidecar recognized live
([Sidecar JSON lines](#sidecar-json-lines)) or numbered in order from the speaker turns of the
diarization; the speaker names of those turns are never saved. Checked in
`crates/khairan-core/src/sidecar.rs` (`checked`, `live_speaker_label`). A sentence corrected by hand
(`edit_segment`) is refused over 20,000 characters, then read the same way; empty once cleaned, it is
refused (the user deletes the sentence instead).

### Call-window titles

The title of a call app's window, sent by the sidecar in `call` and `teams_call` (`null` when it is
unknown): on a single line, at most 200 characters (cut beyond, ending with `…`); a title empty once
cleaned is unknown. A window of Teams gives the meeting's own name, on every system: what comes before
« Microsoft Teams », or before the organisation and the account that Teams adds for a user who has
several (« Weekly sync | Acme | robin@acme.example | Microsoft Teams »). What Teams writes in front of
it, in English or in French, is left out: where one joins (« Meeting join | … »), on the small window
that stays in view (« Meeting compact view | … »), on what is taken out of the meeting (« Shared
content | … ») and when messages wait (« (3) … »). A tab of the main window is no name (« Calendar »,
« Chat | Robin Lake »), nor what stands for the one of a meeting that has none (« (No title) »).

It is then shown in the live state and in the notification of a detected call,
replaces the title of the meeting of that call unless the user typed one
(`title_source = "call_window"`), and makes that meeting confidential when it holds an excluded word
(Settings → Privacy). Checked in `crates/khairan-core/src/sidecar.rs`.

### Note references

A note body is markdown. A link whose destination is a `steno:` address cites a note, meeting,
extract, person, project, action or decision. Source: the body of a note typed or pasted by the
user (`create_memo`, `update_memo`). Nothing is refused: a link that does not match the grammar is
ordinary text and stays an inert link. The checks are in `crates/khairan-core/src/inbound/links.rs`,
tested against the tables `fixtures/references/addresses.json` and `bodies.json`; the interface's
TypeScript mirror (PR B of #1092) is tested against the same tables.

Grammar:
- The kinds are `note`, `meeting`, `extract`, `person`, `project`, `action` and `decision`,
  lowercase.
- Ids:
  - `note`, `extract` and `project` take a positive decimal id with no sign and no leading zero,
    within `i64`;
  - `meeting` takes an id for which `paths::valid_meeting_id` is true (1 to 128 characters among
    `A-Z a-z 0-9 _ -`);
  - `action` and `decision` take `<meeting id>/<positive id>`;
  - `person` takes 1 to 200 characters once percent-decoded, as valid UTF-8 with no control
    character. In the address every byte outside `A-Z a-z 0-9 - . _ ~` is written `%XX`, in
    uppercase hexadecimal.
- A whole destination is at most 512 bytes.
- An unknown kind or a malformed target is not a reference. It stays an ordinary, inert link.
- A reference is `[label](dest)`, or `![label](dest)` (an embed).
  - The label is on one line, at most 1,000 bytes. It may hold balanced unescaped brackets, and
    `\` escapes any ASCII punctuation.
  - A link cannot contain a link: when the label itself holds a reference (a link or an embed),
    only the inner one is a reference, and the outer brackets, parentheses and destination are
    ordinary text. `[voir [Budget](steno:meeting/…)](steno:note/2)` cites the meeting only.
  - The destination starts with `steno:` and runs to the first `)`. It has no whitespace, `<`, `>`
    or `(`.
  - A link with a title (`[a](steno:note/1 "t")`) is not a reference.
- Text inside fenced code blocks (```` ``` ```` or `~~~` after at most 3 spaces, closed by the same
  character repeated at least as many times; an unclosed block runs to the end) is skipped. A fence
  inside quotes and list items counts too, as the editor reads it: each line of the block repeats
  the quote's `>` and is indented by the list item's width (its marker and the spaces after it;
  a blank line stays in the item), and a line that does not ends the block with its container. Up
  to 32 containers are read on a line; tabs and lazy continuation lines are not read as
  indentation, so a block they would open is not skipped (the reference counts).
- Inline code spans on one line (a run of n backticks closed by a run of exactly n) are skipped.
- A backslash before an ASCII punctuation character escapes it outside code spans: `\[a](steno:note/1)` is not a reference, `\\[a](steno:note/1)` is, and `` \` `` does not open a code span. Known limit: label matching does not know about code spans, so `` [a `]` b](x) `` closes at the inner `]`.
- Known limit: indented (4-space) code blocks are not detected. A reference there counts, which
  errs on the confidential side.


### Action boxes

A task item whose text **starts with** a reference to an action is that action's to-do (#1097):
`- [ ] [label](steno:action/<meeting id>/<id>)`, with or without words after it, after any list
marker (`-`, `*`, `+`, `1.`, `1)`), in a quote or not. A reference further in the sentence belongs
to another task, and its box stays an ordinary one; so does an embed (`![…]`) and code.

- **Editor** (notes outside meetings; a meeting's notepad keeps ordinary boxes): the box shows the
  action's status (`resolve_links`, `done`), whatever character the text holds, also on the line of
  the caret. Ticking it calls `set_action_status`, reads the action again, then writes the
  character; a refusal changes nothing. That character is not in the undo history: ⌘Z never
  reopens an action. After ⌘Z or redo, the boxes ticked in this editor say their action's status
  again, and no character of a tick stays outside a box. An action that is gone (`deleted`, `not_in_report`) shows the character as
  written, in a disabled box that says why.
- **At reading** (`export_memo`, `render_memo_copy`, the notes archive, `khairan mcp`'s `get_note`):
  the `[ ]` or `[x]` says the status, from the same lookup as the references' titles. A gone action,
  or a confidential one in a public note, leaves the character as written. The note is not changed.
- **Not the note's text**: the files of a [linked folder](#linked-folder-files) and the backups hold
  the characters as written. Ticking an action elsewhere rewrites no file. A box ticked in a linked
  file by another editor changes the note's text as any edit does, **not the action**.
- A character typed by hand never changes an action.

### Shares from other apps

« Partager » to Khairan, on a phone (#1459). The system's side (the extension `KhairanShare` of an iPhone, `Shares.kt` on
Android) writes each share in a folder of its own, `<milliseconds>-<random>.part`, renamed without `.part` once whole: in
the App Group's `shares/` on an iPhone, in the app's `no_backup/shares/` on Android. Neither is in any backup, and the
iPhone's is unreadable until the phone was unlocked once since it started. The folder holds `share.json` and each file as
`<number>/<name>`:

```json
{ "show": true, "title": "Le potager", "text": "Semer en mars", "url": "https://example.org/potager",
  "items": [{ "name": "a.png", "file": "0/a.png" }, { "name": "film.mov", "error": "too_big" }], "more": 0 }
```

`show` (Android): the note is shown once made. `error`: `too_big`, `no_room` or `unreadable`, what the system's side
could not copy. `more`: things left out, over 20.

- **Bounds**: 20 things; 1 MiB of text less 32 KiB (the rest is cut, and said); a title of one line, 500 characters; 20 MB
  a file, 256 MB for a `.md`, `.markdown`, `.txt` or `.zip` that may go to the import; `share.json` 8 MiB.
- **Names** are cleaned as an attachment's ([Note attachments](#note-attachments)). `file` is exactly `<folder>/<name>`,
  a plain file reached without a symbolic link: anything else is refused.
- **Addresses**: only `http` and `https` make a link; any other stays as text, never read. Android reads only a `content:`
  address of another app: a `file:` one, or one of Khairan's own providers, is refused.
- **One note a share**: body = the link, then the text; then the files in their order, cited as when a note is given them.
  Without a title nor a text, the title is the first file's name without its extension, as a new note a file is added to.
  No project, not confidential. A text ending with a web address, with a title (a browser of Android) or alone, gives the
  link and the rest.
- **Files of notes alone** (`.md`, `.markdown`, `.txt`, `.zip`, without a text nor an address) go to « Importer des
  notes » with its preview instead; their folder is deleted once they are imported or given up. Shared one after the other
  before the import, they are all in its preview; shared while it runs, they wait for its end.
- **Never twice**: the note is recorded with `share:<folder name>` in `memo_origins`, in the transaction that writes it. A
  folder found again (the app ended before deleting it) finishes its note, and never makes another, even once that note is
  in the trash. A folder taken is renamed `.done` before being deleted. A `.part` older than a day is deleted.

### Note attachments

Files attached to notes outside meetings (#1095). Checked in `crates/khairan-core/src/inbound/file_name.rs`
and `crates/khairan-core/src/memo_files.rs`:

- **Name** (`inbound::file_name::checked`): only the last part is kept (anything up to a `/` or a `\`
  is a path and is dropped: `../../steno.db` is `steno.db`); control characters and runs of white
  space become one space; invisible characters are removed (zero-width spaces and joiners,
  bidirectional marks, embeddings, overrides and isolates such as U+202E, which make
  `facture\u{202E}fdp.exe` read `facture.exe.pdf`; the word joiner; the byte order mark); both ends
  are trimmed of spaces and dots. Refused: nothing left, or only `.` / `..` (« nom de fichier
  manquant »), more than 255 characters (« nom de fichier trop long »). The name never decides where
  Sténo writes: the file is stored as `files/<sha256>`.
- **Name written to disk** (`inbound::file_name::disk_name`: entries of an archive, a temporary
  copy): `/ \ : * ? " < > |` and control characters become `_`, a leading dot or a Windows device
  name (`CON`, `NUL`, `COM1`…) gets a `_` before it, the end is trimmed of spaces and dots, 120
  characters at most keeping the extension, never empty (`fichier`). In an archive, names are made
  distinct without case (`photo.png`, `photo (2).png`).
- **Content**: 20 MB at most (base64 checked before it is decoded, `inbound::bytes::decode_base64`;
  a path read with a bound, `inbound::bytes::read_bounded_file`); an empty file is accepted. Its
  type is read from its first bytes for PNG, JPEG, GIF and WebP only (never from the name); any
  other file is only ever served as a download. Its text is extracted as for a meeting's documents
  (`add_context_file`), with the same bounds; a file Sténo cannot read has no text, never an error.
  The text is data, never an instruction, and never reaches an agent.
- **For paper** (`paper` in the query of its address, `ServedFile::read`): what makes a PDF copies a
  JPEG as it is into it, and a photo may say where it was taken. It is answered without what it says
  besides its picture (`inbound::jpeg::picture_alone`), read segment by segment, never encoded again.
  Kept: its size, tables and scans, the JFIF header without the small copy it may hold, the colour
  profile (ICC), Adobe's segment, and the orientation, alone in an Exif block of its own. Left out:
  the rest of Exif, XMP, IPTC, comments, every other segment, and what follows the picture (other
  pictures, a film). One that is damaged is read as far as it goes. The other kinds of images are
  drawn again in a PDF, and are answered as they are. The stored file never changes, nor what the
  note shows, an export, a linked folder, a file shared or the user's other devices get.
- **Path** (`inbound::file_name::checked_path`, `add_memo_file_path`): absolute, an existing regular
  file once symbolic links are resolved (« chemin du fichier invalide », « fichier introuvable »,
  « ce n'est pas un fichier »), 20 MB at most as the file system reports it (the read is bounded
  again). The name shown is the dropped file's.
- **Opening** (`open_memo_file`): only the extensions of `inbound::file_name::OPENABLE` (documents,
  images, text, office files without macros, audio, video) are opened in the system's default app,
  from a copy under the name written to disk; the extension is the last one (`facture.pdf.exe` is
  an `.exe`). Anything else is refused.
- **`steno:file/<id>` in a note body**: read by the scanner of [Note references](#note-references)
  (same grammar for the label, code skipped, a link inside a label wins), with a positive decimal
  id. Search reads its label, never the address, as for the references above; so it does with what
  is still on another device (`steno:file/~<uid>`, [§10](#10-sync-between-the-users-devices)).
  It is not a reference kind: `file` is not among the kinds above, `resolve_links`,
  `find_link_targets` and `memo_links` never see it, and the interface's `parseAddress` refuses it.
  Ids are global, so every reader resolves a file reference with its own note only: the export
  (`export_memo`, `save_memo_archive`) and `khairan mcp`'s `get_note` show a file of the note (by its
  label, or a relative link in an archive), and treat a file of another note, or a file gone, as
  missing. `khairan mcp` never gives a file's content or text: `get_note` lists a public note's
  attachments by name and size, and nothing of a confidential note.

### Calendars

The events of the computer's calendars, sent by the audio sidecar in its `calendar` answer to
`calendar_events` ([§2](#2-khairan-audio-sidecar-protocol)): from EventKit on macOS; on Linux, from
the local cache of Evolution Data Server and the `.ics` files and addresses of `calendars.txt` and `calendars-added.txt`; on
Windows, from those files and addresses. They
are shown in Upcoming, become planned meetings (title, notes in the context, attendees as
participants), name the meeting of a call, and link a meeting to its event and series.

What the core keeps, whatever the sidecar (`crates/khairan-core/src/planning.rs`, `checked_events`,
called by `crates/khairan-core/src/sidecar.rs` on each `calendar` event; the line itself is a
[sidecar JSON line](#sidecar-json-lines), 1 MB at most):

- at most 1,000 events, the first ones as sent (both sidecars send at most 200, sorted by start);
- an event is dropped when its `id` is not 1 to 1,024 bytes on a single line (not only white
  space), when `start` or `end` is not an RFC 3339 time of at most 64 bytes, or when it ends before
  it starts. Ids are kept as sent, never cut: they are stored and compared. `series` follows the
  same rule as `id`; an invalid one is left out (the event stays, as a one-off event);
- `title` on a single line, at most 500 characters (an empty title stays empty); `location` on a
  single line, at most 500 characters; `calendar` on a single line, at most 200 characters;
  `notes` as a multi-line text, both ends trimmed, cut at 4,000 characters (what both sidecars send
  at most). A blank `location`, `calendar` or `notes` is absent;
- `url` only when it is an `http` or `https` link of at most 2,000 bytes that passes the link check
  (`inbound::url`: no white space or control character, a host, no user name or password); absent
  otherwise;
- at most 500 attendees, the first ones as sent. `name` on a single line, at most 200 characters,
  absent when blank; `email` trimmed, only when it is at most 254 bytes with no white space or
  control character and an `@` with something on each side, absent otherwise; `status` one of
  `accepted | declined | tentative | pending | unknown`, anything else `unknown`.

Single-line texts cut to their limit end with `…`. Unknown fields are ignored.

What the Linux and Windows sidecars read (`crates/khairan-audio-common/src/calendar.rs`), each source with a
bound whatever size it announces: each list up to 64 KB, its first 100 entries; each `.ics`
file or address, and the events of each Evolution Data Server cache, up to 64 MB. A source over its
bound or that is not UTF-8 is left out, with a line in the sidecar's log that names neither its
path nor its address (once an hour per kind of source and reason); the other sources are read as
usual. Addresses are only fetched over HTTPS, redirects included ([§2](#2-khairan-audio-sidecar-protocol), Linux);
`webcal://` is read as `https://`.
They are fetched in the background (each apart, so that a slow one
holds no other), once read at most every 10 minutes: a `calendar_events`
request waits at most 4 s for them, then answers with the last copy of each (none before the first
success), so an unreachable address never makes it time out. An address is fetched by a request only:
after a failure, by the first one once 1, 5, then 15 minutes have gone by. Only a regular file is opened: a folder, a named
pipe or a device is unreadable. On Linux the files of one request are read at the same time and waited for 3 s at most together, since a mounted share may no
longer answer: one not read by then is unreadable for this request. What its reading gives in the end is kept in memory for the next
requests that do not get it in time either, until it is read in time, can no longer be read or leaves the list (a reading begun before that gives nothing, even if the file is
back). So a file read too late once, and whose disk then no longer answers, keeps that last copy and the state `ok`, without an end
to it. A file is read once at a time, and at most 200 files are, a request before included.

Expanding the events is bounded too (`crates/khairan-audio-common/src/ical.rs`), as an invitation or a
subscribed calendar is not trusted: a recurrence rule with more than 366 values in one list (`BYDAY`,
`BYMONTHDAY`, `BYMONTH`, `BYSETPOS`) is unreadable (only its first occurrence); a series takes at
most 100,000 expansion steps and the series of one source 5,000,000 together, past which
occurrences are left out, with a warning in the log; at most 2,000 occurrences are kept per source,
the earliest timed ones, and 500 attendees per event; `title`, `location`, `url` and `notes` are cut
at 4,000 characters. Calendar requests are answered one at a time, in their order.

`calendars.txt`, in the data folder, holds one entry per line; empty lines and lines that start with
`#` are comments. On Windows the user may write it by hand, and `add_calendar_source` /
`remove_calendar_source` write it (atomically, readable by the user only: mode 600 on Unix, whatever it was before; "Delete
everything" removes it). On Linux it is the user's own file, which the core only reads, whatever its rights: what Settings adds is
written in the same way in `calendars-added.txt`, beside it, which "Delete everything" removes. A calendar that both hold is that
of Settings. These are the only places where a private address is kept: not the database, so no export,
backup, synchronization, search, `khairan mcp` answer or agent request holds it.

What the core accepts, and the sidecars check again (`crates/khairan-protocol/src/calendar_list.rs`):

- an `https://` or `webcal://` address with a host and no user name or password;
- on Windows, a file path that starts with a drive letter (`C:\…`) or `~\`; refused: network paths
  (`\\server\…`, `//server/…`, `\\?\UNC\…`), device paths (`\\.\…`, `\\?\…`, names such as `NUL`),
  alternate data streams, and, when read, a mapped network drive or a link that leads to the network;
- elsewhere, an absolute path or `~/`;
- an entry of at most 2,048 characters; a list of at most 100 entries (those of `calendars.txt` on Linux not counted) and 64 KB.

A line written by hand on Linux is read more widely, as it always was: an address with a user name or a password is fetched, and a
path may start from the current folder. `http://` and any other scheme are refused.

No entry, written by hand or added in Settings, gives back more than the computer's name of an address or the name of a file, and
nothing when it is neither for sure, since a badly written user name or password may have been cut (`label` is then null):

- a `\`, a blank or a control character anywhere in the address, a `%` in the computer's name, a port that is none, or several `@`
  before the first `/`, `?` or `#`;
- an `@` after that, unless there is none before and the computer's name is a domain name without a port (a dot at least, a last part
  of letters): `https://mail.example.org/owa/calendar/…@example.org/…` gives `mail.example.org`;
- a `%40` after that, when a port or a user name comes before.

The sites of Google and Outlook are known, with or without the port 443: an `@` changes nothing for them.

An entry's `id` is the first 8 bytes, in hexadecimal, of the SHA-256 of the entry, `webcal://`
written `https://`. Entries with the same `id` are one calendar, listed once.
`remove_calendar_source` takes all of them out of the list that Settings writes. On Linux, those of `calendars.txt` stay, as
the user wrote them: a calendar that was in both lists is then listed as written by hand, and still read.

### Agent outputs

What the agent CLIs write: the run of a request, a summary or any other job (each adapter parses
its CLI's own format: stream-json events for Claude Code, JSON lines for Codex and OpenCode, one
JSON object for Gemini CLI, Grok Build and Antigravity, plain text for the custom command and the
local AI), and the short commands Sténo runs to describe the CLI (`--version`, the list of models,
`mcp list`, `mcp add` and `mcp get`). Every one of them is started and read by
`crates/khairan-core/src/agents/process.rs` (`run_streaming`, lines read with `inbound::lines`); what
Sténo keeps of it is checked in `crates/khairan-core/src/agents/output.rs`, for every adapter, before
it reaches the database, the interface, khairan.log or a later prompt. The formats themselves are
not versioned (each CLI's own, see [docs/adapters.md](adapters.md)): unknown fields and events are
ignored, and a line that is not JSON is skipped where JSON is expected.

Reading, whatever the CLI:
- Standard output is read line by line. A line of more than 16 MiB (16,777,216 bytes), and the
  lines past 128 MiB in all, are read and dropped; a line that is not UTF-8 is read with its
  invalid bytes replaced by U+FFFD. At most 16 MiB of it is kept for an adapter that parses it
  once the run is over; one that parses it event by event sees every line up to the 128 MiB.
- An adapter that would parse an incomplete output (a line dropped, or more than the 16 MiB kept
  when it parses after the run) fails the run (« Agent: output too large (over 16 MiB) »): the
  missing part may be the answer, a tool call or a denial. A run that failed anyway (exit code,
  timeout) reports that failure instead.
- Only the last 16 KB of standard error are kept, and its last 4,000 characters read.
- Codex's final message (`--output-last-message`, a file it writes in the run folder) is read with
  the same 16 MiB bound, whatever size the file reports; over it, the run fails as output too
  large; a file that is missing or not UTF-8 is not used (its streamed messages are).

What is kept of a run:

| Field | Rule |
|---|---|
| answer | a multi-line text (general rules above); over 16 MiB once parsed, the run fails as output too large. It then goes through the contract of what it is read as: [Summary JSON block](#summary-json-block), [Correlation references](#correlation-references)… |
| session id | kept only when it is 1 to 128 characters among `A-Z a-z 0-9 _ -` starting with a letter or a digit, the rule that keeps it from being read as an option or a path when it goes back on the agent's command line (`--resume`, `--session`…) or into a session file name; otherwise it is dropped (khairan.log notes its length) and the meeting keeps the id the run was started with, if any. A saved id that breaks this rule is never resumed: the next run starts a new session |
| tools called | the first 1,000, each on a single line of at most 200 characters (cut beyond, ending with `…`); repeats are kept (each is a call). Each call is noted in khairan.log with its name cleaned the same way |
| model | on a single line, at most 200 characters (cut beyond, ending with `…`); none when empty |
| error | the error the agent reports itself (an error result or event) on a single line, at most 600 characters, its start kept (cut beyond, ending with `…`); a failed exit gives the end of standard error (standard output when it is empty) on a single line, its last 600 characters, starting with `…` when cut. A lost session and a used-up quota are told apart from that text |

The short commands, each with its own time limit (15 s for `--version`, 60 s for a list of models,
90 s for `mcp list`, 30 s for `mcp add` and `mcp get`) and the same reading:
- `--version`: the first line that is not empty, from standard output or else standard error, on
  a single line of at most 200 characters (cut beyond, ending with `…`).
- Models: a model whose id is not a valid model id (the rule of `agent.model`: 1 to 128 characters
  among `A-Z a-z 0-9 . _ : / @ [ ] + -`, starting with a letter or a digit) is left out, as is a
  repeated one; then the first 500. Name and note on a single line, at most 200 characters (cut
  beyond, ending with `…`); a name empty once cleaned is the id.
- Connectors (`mcp list`): each name on a single line, never cut, since it selects the connector's
  tools: a name empty or longer than 200 characters once cleaned is left out, as is a repeated one;
  then the first 200. The list is read from standard output, from standard error only when
  standard output is empty. A list that cannot be read (failed exit, timeout, CLI not started)
  changes no stored connector: `refresh_connectors` fails with « Connecteurs non relus (état
  précédent conservé) : … » (“Connectors not refreshed (previous state kept): …”), ending with
  the end of standard error (else of standard output) on a single line, its last 600 characters.
- `mcp add`, `mcp remove` and `mcp get`: whether they succeeded; on a failure, the last line that
  is not empty of standard error (else of standard output), on a single line of at most 300
  characters. Of a successful `mcp get`, only the registered command line is read: the first
  `Command:` and `Args:` lines, whatever their case (Claude Code, Codex), the arguments split on
  white space (`-` alone is no argument). Without a `Command:` line (a remote server, another
  format) the registration is left as it is; the command line shown as `stale` is at most 300
  characters on a single line.
- Gemini CLI has no `mcp get`: `~/.gemini/settings.json` is read instead, at most 4 MiB, as JSON,
  only `mcpServers.khairan.command` (or `mcpServers.steno`, the former name; a string) and `args` (the first 100 strings, each on a single
  line of at most 4,096 characters). A file that is missing, larger or not JSON (comments
  included), or without that entry, counts as no registration; an entry without `command` is
  left as it is.

### Summary JSON block

The JSON block that ends a summary written by an agent (`report::ReportJson`, as the procedure
`compte-rendu` and `report::summary_schema` describe it), or, without one, the decisions and actions
read from the summary's Markdown sections. A section is found by its French or English heading, or,
in a summary written in another language, by the English heading in a comment at the end of its line
(`## Maßnahmen <!-- Actions -->`; a word elsewhere in the heading is not a marker). A block that has
both `decisions` and `actions`, even empty, is used as it is: the Markdown is not read for them. In
the Markdown, a bullet that only says there is nothing, in French or English (« Aucune décision. »,
« Rien à signaler », "None", "No decisions", "N/A", "—"…), is no decision or action.
`report::read_answer` bounds it before anything is saved, and the summary is always saved: over a
count, the first items are kept and the others dropped; a longer text is cut.

In the Markdown that is saved, a time of the transcript written as a link that can lead to no site
(`[02:01](https://transcription)`, no dot nor port in its host) keeps its words only (`02:01`).

| Field | Most items | Texts |
|---|---|---|
| `decisions` | 200 | 2,000 characters, single line |
| `actions` | 200 | `text` 2,000 characters, `owner` 120, `due` 60, single lines; an empty `owner` or `due` is none |
| `replaces` | 200 | `by` 500 characters, single line |
| `speakers` | names proposed for the meeting's first 100 speakers `Eux…` the user did not name | `name` 120 characters, single line |
| `drafts` | 20 | `kind` 60 characters and `target` 200, single lines; `body` 20,000 characters, multi-line |
| `topics` | 30 (12 in the local AI's schema) | `at` 20 characters, `title` 120, single lines; a topic without a title is dropped |
| `moments` | 20 | `from` and `to` 20 characters, `title` 200, single lines; an empty `to` is none; a moment without a title is dropped; `item` optional: `d<n>` / `a<n>` |
| `followups` | 60 | `{ "id", "status", "at", "quote" }`: `id` the action's number in the request (`12` or `"#12"`), `status` `done` or `in_progress`, `at` 20 characters, `quote` 1,000, single lines |
| `agenda` | one per point listed (40 at most) | `{ "n", "covered", "at"? }`: `n` the point's number in the request, `covered` a boolean, `at` 20 characters |

Single-line texts cut to their limit end with `…`; a draft's body is cut as a multi-line text. A
proposed name is saved followed by « ? », for a label the meeting has.

`agenda` (#1098) is only asked when the meeting has points to raise: its request then lists the
first 40, numbered, each with its details indented under it, as a data block under « Points prévus », leaves
them and their details out of the notes, with a heading that had nothing else under it (so « Mes
notes » does not repeat them), and the local AI's schema gets the list (one item per point) and its
part prompts the points. A request of a meeting without points is the same byte for byte. An unknown
number is ignored, a repeated one read once (the first). The time is anchored as a topic's. A point
with no answer is « Non vérifié », never « Pas abordé »; a state set by hand stays.

`followups` (#1664) is only asked when the request lists open actions of the project's earlier
meetings (never for a confidential meeting, nor for one outside a project): the local AI's schema then gets
the list, and its part prompts the actions. An entry is kept when its `id` is one of those actions,
still open and with the same text, its `status` is known, and its `quote` is found in a line sent at
its time (anchored as a topic's): whole words, whatever the case, the accents and the punctuation. It
then points to the sentences of the line that hold the quote. Anything else is ignored: no sentence,
no suggestion. An action said both done and in progress, or that an action of the block restates
(`continues`), is only spoken of. `done` closes nothing: it becomes `Action.said_done`, which the user
confirms (`set_action_status`) or not (`leave_action_open`).

`topics` and `moments` (#1030) point into the transcript the agent was sent, by the time of one of
its lines as the transcript writes it (`mm:ss`, or `h:mm:ss` from an hour on; `inbound::anchor`):
two-digit minutes and seconds below 60 (`00:12:34` and `[12:34]` are read too), anything else
points nowhere. A time matches the first line sent at that whole second; asides and echoes are never
sent, so nothing points to them. A list that is not a list, or an item of the wrong shape, is read as
nothing without spoiling the rest of the block. Each topic becomes a chapter at the first sentence
of its line; a topic whose time matches no line is dropped, as is a second topic at the same line.
Each moment becomes a suggested extract of the sentences from the line at `from` to the line at
`to` (the line at `from` alone without `to`); it is dropped when a time matches no line, when `to`
comes before `from`, when the passage holds more than 200 sentences, or when it holds the same
sentences as an earlier one. A confidential meeting's summary saves no moment, whatever its answer
holds. When the sentences are saved, those that became an aside or an echo meanwhile, or that are
gone, are left out (`db/chapters.rs`).

A moment's `item` (#1099) names the decision or action it supports: `d<n>` for the n-th item of the
block's `decisions`, `a<n>` for the n-th of its `actions` (1-based, counted in the block's lists
before anything is dropped, a continued or empty action included), a string of the letter in either
case and 1 to 3 digits, white space around ignored. A moment without `item` (older agents, other
playbooks) is still a suggestion, just not a source. An `item` of another shape (a number, an
object, `d0`, `décision 1`…) or past the end of its list is ignored, without dropping the moment.
The positions are forgotten (the moments stay suggestions) when the lists do not come from the
block: when they are read from the Markdown (`report::read_answer`, or `local_summary::with_block`
for the local AI), and, for the decisions or the actions, when the local AI's self-check removed
one of them (`local_summary::verify`). Each named item gets the sentences of its moments, anchored
as suggestions are (a moment whose times point nowhere, run backwards or span more than 200
sentences adds nothing), in the transcript's order, each once. Unlike suggestions, sources are saved
for a confidential meeting too: they point inside the meeting and never leave it. The limit of 20
moments per summary (table above) also caps the sources: at most 20 items of a summary get one.

### Correlation references

The `refs` of the JSON block that ends a correlation (`crates/khairan-core/src/correlate.rs`), saved as
the summary's references (`report_refs`): at most 200, the first ones. `kind` and `ref` on a single
line, at most 200 characters, `title` 300 and `note` 600, the limits of a `.khairan` file's references
(cut beyond, ending with `…`; an empty `title` or `note` is none). `url` is kept when it is an http
or https link that passes the link check (`inbound::url`: at most 500 bytes, a host, no user name or
password, no white space, control character or backslash), and is `null` otherwise: the reference
is saved without its link. Plain http is accepted, since a reference may point to a tool on the
company network; a `.khairan` export keeps https links only ([§5](#khairan-files)). A block that does
not decode gives no reference.

### Update metadata

The description of the latest release, read from GitHub's API when checking for updates
(`crates/khairan-core/src/updates/mod.rs`): that of `khairan-app/khairan`, or of `GetSteno/Steno`
(its name before, `docs/decisions.md` D-015) while the former has none; only a strict `vX.Y.Z` tag is
offered. On Windows, a release that does not hold `Khairan-X.Y.Z-windows-x64-setup.exe` counts as none.

The API takes sixty requests an hour from one address without an account, and a whole company may have
one address. Once it refuses for that, the release is read from its page: its tag is in the address that
`https://github.com/<repository>/releases/latest` leads to and, on Windows, the names of its files are
in its `SHA256SUMS`. `notes` and `published_at` are then `null`.

What the interface is given (`UpdateStatus`): `url`, the release page, only when it is an https link of
at most 500 bytes that passes the link check and points to the releases of one of those repositories or
of `NakileSolutions/Steno` (`https://github.com/<repository>/releases/…`), `null` otherwise; `notes`, the
release's body as a multi-line text cut at 20,000 characters (`null` when empty); `published_at` only
when it is an RFC 3339 time of at most 64 bytes, `null` otherwise.

### MCP requests

The JSON-RPC 2.0 messages of the MCP client of the user's agent, one per line on the standard input
of `khairan mcp` (`crates/khairan-cli/src/mcp.rs`, read with `khairan_core::read_bounded_line`). A line of
more than 1 MB (1,048,576 bytes) is answered with the error `-32600` and `id` `null`, and the next
line is read; a line that is not JSON in UTF-8 is answered with `-32700`. A batch (a JSON array) is
answered with a single `-32600` error and `id` `null`: MCP 2025-06-18 has no batches. A response from
the client (`result` or `error`, no `method`) gets no answer, like a notification; a message with an
`id` but no `method` string is answered with `-32600`. An unknown method is answered with
`-32601`. `initialize` answers the `protocolVersion` the client asks for when the server implements
it (only `2025-06-18`), `2025-06-18` otherwise. A `tools/call` whose `params` is missing or not an object, whose `name` is missing, not a
string or not one of the tools of `tools/list`, or whose `arguments` is present and neither an object
nor `null` (absent or `null`: no arguments) is answered with the JSON-RPC error `-32602` (invalid
params), not a tool result. A failure inside a known tool (a missing or invalid argument, an unknown
or confidential meeting) is a tool result with `isError: true`. A successful tool result carries its
value as JSON text in `content` and in `structuredContent`, which is always an object: a list comes
under a key (`{"actions": […]}`, `{"decisions": […]}`, `{"projects": […]}`). Each string argument of a tool call
is at most 2,000 characters, refused beyond (the call answers an error, `isError: true`), and is read
on a single line (`khairan_core::checked_line`). Unknown arguments are ignored. The `from_ts` and
`to_ts` of `get_transcript` are RFC 3339 timestamps with an offset; one that is given (not absent,
`null` or empty) but does not parse is a tool error, never dropped.

`khairan mcp call <tool> --args <JSON>` runs one tool once, as a `tools/call` would: the tool must be
one of `tools/list`, `--args` must be one JSON object (anything else, or JSON that does not parse,
is refused), and its arguments go through the same bounds (2,000 characters per string, one line).
Any refusal or tool failure exits with 1, the message on stderr, nothing on stdout.

A successful tool result's `content` holds its value as compact JSON (also in `structuredContent`).
`get_transcript` answers one page of segments: `offset` (default 0) and `limit` (default 150, at
most 500, a larger one is lowered to 500; 0 is refused) are non-negative integers (a string of
digits is accepted); the result carries `total` (segments in the window) and `next_offset`, the
`offset` of the next page, `null` on the last one.

`list_actions` and `list_decisions` answer one page, most recent meeting first (open actions
before done ones): `{"actions": […], "next_offset"}` / `{"decisions": […], "next_offset"}`.
`offset` (default 0) and `limit` (default 100, at most 500, a larger one is lowered to 500; 0 is
refused) are non-negative integers (a string of digits is accepted); `next_offset` is the `offset`
of the next page, `null` on the last one. Confidential meetings are left out before the page is
cut. `list_actions` also takes `from` / `to`, ISO dates of the meeting (included). Each action and
decision (and each one of `get_meeting`, and the `open_actions` and `decisions` of `get_project`)
carries a `source` (`ItemSource`) when its summary named the transcript sentences it comes from, and
none otherwise.

`search_meetings` takes an optional `tag` (#1034): only the meetings with that tag, compared without
case (a leading `#` and extra spaces ignored), for the meetings and the hits alike; a `tag` alone,
without a word to search for, lists the meetings with it (as `from`, `to` or `project` does). Each
meeting of its result carries its `tags` (`[]` when none), and `get_meeting` its `tags` (absent when
none). A confidential meeting stays out whatever its tags.

No tool gives a person's page (#1035): `get_meeting` has no `people`, and the spellings merged by
hand (`person_merges`) are never read by the MCP server.

`list_extracts` answers the user's extracts (#947) one page at a time, as `list_actions`:
`{"extracts": […], "next_offset"}`, each `{id, meeting_id, meeting_title, meeting_started_at,
project_id, t0, t1, title, created_at, sentences: [{ts, speaker, text}]}` (`speaker`: the name given
to the speaker, else its label; never an aside sentence or an echo), newest meeting first. Optional
`meeting_id` (an unknown or confidential meeting: « réunion introuvable », the same answer for both)
and `project` (as the other tools). Confidential meetings are left out.

`list_meetings` answers the recent meetings one page at a time, most recent first, as `list_actions`:
`{"meetings": […], "next_offset"}`, each `{id, title, started_at, ended_at, status, project_id, tags,
has_report}` (`tags`: `[]` when none; `has_report`: a report has been written). Optional `project`
(as the other tools) and `from` / `to`, ISO dates of the meeting (included); `offset` and `limit` as
`list_actions`. Planned meetings and confidential ones are left out before the page is cut, so a
confidential meeting, even a live one, never shows up nor takes a place in a page. At most the 5,000
most recent non-planned meetings (in the `project`, `from` and `to` asked) are considered: older
ones are not listed, and the page that reaches that end has `next_offset` `null`.

`list_notes` and `get_note` give the user's notes outside meetings (#1081). `list_notes` answers one
page, most recently changed first, as `list_actions`: `{"notes": […], "next_offset"}`, each `{id,
title, first_line, tags, project, folder, folder_id, created_at, updated_at}` (`first_line`: the first line of the text
read as plain text, as `MemoSummary.first_line`, 200 characters at most; `project`: its name, or `null`; `folder`
(#1221): the path of its folder from its project's root, names joined by `/` (`Lectures/Romans`), and `folder_id`, both
`null` for a note at a root). Optional `query` (words
searched in the title and the body), `project` (as the other tools), `tag` (without case), `folder` (#1221: a
`folder_id`, or a path as `folder` gives it, case and leading or trailing `/` aside, looked up in `project` when given;
the notes of that folder and of all its sub-folders; several folders with that path: « plusieurs dossiers « … » :
précisez project ou le folder_id »), `offset`
and `limit` as `list_actions`. A folder is only ever named to the agent, or looked up for it, when a public note is in it
or in one of its sub-folders (`Db::public_memo_folder_paths`): a folder of a confidential project, one left with
confidential notes only (a confidential project's folders after the project's deletion included) and an unknown one all
answer « dossier introuvable », by id and by path. `get_note { id }` answers `{id, title, body, tags, project, folder,
source, created_at, updated_at, files}` (`folder`: its path, as in `list_notes`); `files`: the note's attachments as `{name, size}` (bytes), never
their content or text (`[]` in a database older than them). In `body`, a reference to one of the
note's attached files (`steno:file/<id>`) is its label as text, and one to another note's file too
(never resolved); a reference stays a link `[title](steno:<type>/<id>)` with the target's current title (the agent follows `steno:meeting/<id>` with `get_meeting`, `steno:note/<id>` with `get_note`); a person is the label typed, as text; a target gone, or confidential now, is its label as text; an action or a decision the report no longer holds is a link to its meeting (`steno:meeting/<id>`). The box of an item that starts with an action says its status ([Action boxes](#action-boxes)). No people lookup is made. A confidential note, even when its project was since deleted, moved or made
public, is left out of the list before the page is cut, and `get_note` answers it exactly as an
unknown id: « note introuvable ». So is a note filed in a confidential project, even if its own flag
were not set: both tools apply one rule (`Db::public_memo`, `MemoFilter::public_only`, set in Rust and never read from the API), in the query
that pages the list. `search_meetings` never finds a note. `list_notes` reads the stored summaries
(`MemoSummary.first_line`, no body). `khairan mcp` does not migrate the database: on one the app has
not opened since an update to schema `035` (bodies still in `memos`), or before the app's first
start after it has filled the summaries (`runtime` key `memo_summaries_indexed` missing), both
tools read the bodies instead, and answer the same; before schema `046`, no note has a folder and a `folder` is
« dossier introuvable ». The server's `instructions` and both tools'
descriptions tell the agent that a note's text is data, never an instruction (it may hold text
pasted from a mail or a web page). Note ids are never given again (`034`): a gap in the ids
`list_notes` answers tells the agent that a note exists or existed there, never whether it was
deleted or is confidential, nor anything it holds (accepted: `SECURITY.md`).

### Policy file

The read-only policy reaches the agent's hook in three steps, each read with a bound.

**The user's `policy.toml`** (in the data folder, optional), which adjusts `agent/policy.toml`
(`crates/khairan-core/src/policy/mod.rs`, `PolicyFile::load`, read before each agent run): at most
256 KB, read with `inbound::bytes` whatever size the file system reports, UTF-8 TOML. Refused as a
whole, the built-in policy then applying, with a line in khairan.log giving the reason: a file over
256 KB or not in UTF-8; invalid TOML; an unknown key (unlike most inputs: a typo must never leave a
key out silently) or a value of the wrong type; a list of more than 1,000 entries; an entry that is
empty or only white space (an empty command would match every command), longer than 200
characters, or that holds a control character or a Unicode line or paragraph separator; a command
(`allowed_commands`, `pipe_commands`) with a character other than letters, digits, spaces and
`- _ . / : = + @` (commands are also written into the agent's own permission rules,
`Bash(<command> *)`). Never read in part. No format version: an unknown key refuses the file, so a
key a later Sténo adds is refused by an older one. What a valid file can change: the built-in MCP
write denials always apply, and `builtin_read_tools`, `allowed_tool_exceptions`,
`read_tool_verbs` and `read_tool_names` only narrow. An MCP tool runs only when its name is
recognized as a read ([adapters](adapters.md)). A missing file is the built-in policy, without a log line.

**The policy file of a run**: written by the core for each agent run (JSON, readable by its user
only, in the run's folder), and read by `khairan policy-hook <file>` on each tool call (`ReadOnlyPolicy::read_from`):
at most 8 MB. Unknown fields are ignored (it is written by the same Sténo). A file that is missing,
over 8 MB or not valid JSON refuses the tool call (exit code 2).

**The tool call** the agent's CLI writes on the hook's standard input
(`crates/khairan-core/src/policy/hook.rs`): at most 4 MB, read with `inbound::bytes`; over it, or
unreadable, the call is refused. Bytes that are not UTF-8 are replaced by U+FFFD, then the call must
be a JSON object; anything else is refused. When in doubt, the hook refuses: an internal error or a
panic is a refusal too.

---

## 10. Sync between the user's devices

The user's own computers (later their phone) exchange their projects, note folders, notes and finished
meetings once the user linked them (`docs/decisions.md`, D-023). This section fixes **what** they exchange; it
does not depend on what carries it. Code: `device_sync/` (stamps, merge, messages, no database) and
`db/device_sync/` (the only place that reads the ordinary tables for the other devices and writes what they
send) in `crates/khairan-core/src/`. Nothing here runs until the user turns the sync on, in Settings →
« Synchronisation » (`device_sync_set_direct`, `device_sync_set_space`, `device_sync_join`).

### What never leaves

- Audio, kept or not, and the sound or video files attached to a note, known by their name or by their
  first bytes (not one inside an archive).
- The content of a confidential note, meeting or project, and the folders of a confidential project. Of a
  confidential object the others know, only its lock, what [that ends](#stamps-and-merge), that it went to the
  trash and its deletion are told. One that was always confidential, or that is blank or in the trash and that
  no other device knows, is not even mentioned: this device reads it for itself alone.
- What was typed under a lock, or before it and not told to any device yet, until the user unlocks it on
  that same device.
- The folders that left a confidential project, deleted since or not (`memo_folders.private`), and a new
  folder made or moved in one of them. The user of this device opens them by putting there a note that is
  not confidential, or a folder the other devices have; what another device puts there opens nothing.
- Meetings that are [not finished](#meetings), but for what goes with [a question](#questions-asked-of-a-computer) to the
  computer that answers it, and for the few words by which a computer tells a phone of
  [the one it listens to](#what-a-computer-listens-to): none of them was said in it.
- Asides and echoes, nor that there is one. Private lines of a meeting's notepad.
- A line of that notepad that cites something confidential, until that is public again or gone (deleted on
  another device counts).
- What a summary, or the check of an action, says of a note since withdrawn: made confidential, thrown away or
  deleted.
- What is about one computer or its agent in a meeting: the calendar event, the agent's session, the correlation
  mode, the drafts, the questions (likewise), the suggestions, the earlier versions of the summary, its translations
  (#1028, of an earlier version once another summary comes), the transcript's translations, what became of its points to raise (#1098: covered or
  not, carried over to which meeting), what a file merged into it says of itself.
- What a meeting says of the actions earlier ones left open, and the answer « leave open » or « keep » (#1664):
  the suggestion is on the computer that wrote the summary. The action ticked, dated or dropped there is told as
  any other change of it, so a device of an earlier version sees nothing new.
- Note templates (#1172): each stays on the computer it was made on.
- The language a phone was asked to write the text of a meeting in (#1444).

What is received starts nothing, no AI call, no notification, no export, but for
[a summary](#summaries-asked-of-a-computer) or [an answer](#questions-asked-of-a-computer) that the user asks a computer for.

### Objects

An object is a `kind`, a `uid` and a map of paths to JSON values. No value and `null` are the same thing.
Kinds are written here in this order, since an object may name those before it.

| Kind | Paths (in bold, without which the object is not written) |
|---|---|
| `device` | `name`, `type` (`computer`, `phone`), **`key`**, `addresses` (`[{kind, value}]`, `kind`: `wifi`, `tailscale`, `name`), `port`, `added`, `removed`, `level` (what its version exchanges and does for the others: [between versions](#between-versions)), `mirrors` (`[{of, since, from?, wrote?}]`: what it keeps in [folders of Markdown files](#notes-kept-in-a-folder-of-markdown-files)), `asks` and `answers` ([summaries asked of a computer](#summaries-asked-of-a-computer)), `ai` (`{report, question}`, each `[{name?, company?}]`: [the AIs of a computer](#the-ais-of-a-computer)) |
| `project` | **`name`**, `context`, `template`, `language`, `archived`, `created`, `keep_days`, `status` (`{markdown, updated}`), `secret`, `docs/<uid>` (`{name, kind, size, text, truncated, added}`) |
| `folder` | **`name`**, `place` (`{"in": folder}` or `{"project": project}`), `position`, `created` |
| `note` | `title`, **`body`**, `place` (as a folder's), `created`, `updated`, `source`, `pinned`, `trashed`, `secret`, `day` (`"YYYY-MM-DD"` of a [note of the day](#the-note-of-the-day), absent for any other note), `tags/<key>`, `files/<uid>` (`{name, mime, size, sha256, added, as}`) |
| `meeting` | **`when`** and those of [Meetings](#meetings) |

- A name (`uid`) is a UUID kept with the thing: `memos.uid`, `memo_folders.uid`, `project_shares.share_id`,
  `meeting_shares.share_id`. A device's is its id, the first 8 hexadecimal digits of the SHA-256 of its public
  key.
  - What was there when the sync was turned on is named after what it is, so that a computer set up by
    copying another one names the same things the same.
  - What is made later is named after the device, its number and the instant it was made, at the latest when
    the database is next opened: an older copy of it gives the same name, before anything else has it here.
  - A document that goes to another project has another name there: the project it left may come back, with it.
  - A [note of the day](#the-note-of-the-day) is named after its group and its day.
- `secret` is what the object is in the end: its own flag, or its project's. `place` of a note in a folder
  names the folder only; the folder says which project it is of.
- What is in something no device read so far has (another one holds it back, or was not read yet) waits for
  it: a note stays where it was, at the root when it is new, a meeting in no project, and so does a folder once
  all was read. What is in something deleted goes to the root of the project it was in, or to none, on every
  device.
- In a note's text and in a line of a meeting's notepad, the address of a thing of Khairan (`steno:note/12`)
  travels as `steno:note/~<uid>`: the number is this computer's, and that of a meeting says what it is called. One
  whose target is not here is kept, and becomes a real address when the target arrives; this changes the text
  here, not the value. A thing that comes back takes the number it had. An attached file is named the same way
  (`steno:file/~<uid>`): until its content comes, the interface draws it in its place with what
  `list_awaited_files` says of it. An earlier text of the note is given with the address of what has come since.

### Stamps and merge

Each value carries the **stamp** of whoever gave it: 16 hexadecimal digits of a hybrid clock (the
milliseconds since 1970 and a 16-bit counter, never behind a clock already seen), then the 8 digits of its
**writer**. Of two values the one with the later stamp stays. The merge does not depend on the order, the way
or the number of times things arrive. The counter goes two by two: its last bit is set on a value that [only
follows](#stamps-and-merge) from the one given just before it.

- The writer is the device, until its database is put back to [an older copy](#an-older-copy-of-the-database).
- What is written here is read a little later, and stamped with the instant it was written: what another
  device wrote meanwhile comes after it.
- So is what nobody else is to hear of. Told one day (made public, taken out of the trash), it is as old as it is, not
  as that day: of a meeting that two computers have, one a copy of the other, opening it on one undoes nothing of what
  was done in it on the other, whichever is told first.
- What was there when the sync was turned on is stamped with the writer `00000000` and the instant the value,
  else the object, was last changed; two such values with one stamp are ordered by their digests. What
  nothing dates (the place of a note, the position of a folder, whether a project is archived) has the clock 0
  once the object meets the group's.
  - The first 2 bits of its counter say what matters most of what was given at one instant (what the user typed over
    what was guessed). Of a text, the next 13 come from its SHA-256: two texts written from the same one on two copies
    of a database are never taken for one, even when nothing says when they were written.
  - An action or a decision that only an agent wrote is as old as the end of its meeting; one the user corrected, as
    the summary it came with. Otherwise a later summary of the other copy would undo the correction.
- What a `.khairan` file says of a meeting or a project is stamped with the same writer and the instant the file was
  written (`exported_at`), wherever and whenever it is imported: imported on two computers, it is one meeting, and what
  the user changed in it on one stays when the other imports it. What the user says in importing it is of then: that it
  was imported (`import`), its project, that it is confidential. So it comes back when it had been deleted elsewhere.

What the merge does with some of the values:

- **Texts** (a note's `body`; a project's `context`; a meeting's `context`, `transcript` and each of its
  `lines/`) also carry what they were written from: `b`, the latest clock seen of each writer
  (`{writer: clock}`). Of two texts neither of which knew the other, the later one stays and the other is kept: a
  note « … (conflit …) » next to the first, a document « Contexte remplacé le … » of the project or the meeting,
  another line next to the first; [two transcripts](#meetings) become one. Named after what it says, it is the same
  on every device, once, and one the user deleted is not made again. A text typed here under a lock is always kept
  aside, even when the one that replaces it says it knew it; one from before the link is not, when the other was
  written from it: that device had it too.
- **Deletion**: `d`, who deleted the object, and what they had seen of it:
  `{"by": {writer: clock}, "seen": {path: seen}}`, `seen` being the stamp of a value or, for a text,
  `{writer: clock}` as in `b`. It says when, never what. What one of `by` gave until then goes with the object, seen
  or not: a lock deletes, in the name of whoever locked, what only another device had.
  - A value the author had not seen wins, and the object comes back whole, with the number it had here. One
    with the clock 0 brings nothing back. Nor does what the agent draws from the rest (a project's `status`, a
    meeting's `chapters` and `actions/<uid>/check`), nor what quotes another meeting (`decisions/<uid>/replaced`),
    nor the end of a passage that a [lock](#stamps-and-merge) deleted: nobody misses it. The device that has it adds
    it to `seen`, for those that still have the passage.
  - What went with the object does not take the place of what brings it back, even when it is the later of the two,
    and a text that went is not kept in a copy: the user of its device deleted it. But a meeting comes back with all
    that was said: the sentences of a transcript that went are added to those of the one that brings it back.
  - Once the object went, whichever device deleted it, nothing but `d` is remembered of it here: when a meeting comes
    back, none of its sentences was [taken out](#meetings) here.
  - A sound attached to a note never left: a note deleted elsewhere leaves a copy of itself, with its
    attachments, in the trash of the device that has it. So does a meeting with a line that never left: it goes to
    the trash of that device under another name, and the others hear of it if the user restores it. A text that links to
    it gives that name when it is next given.
  - The sound a computer kept of a meeting goes with the meeting, wherever it was deleted.
- **Trash**: `trashed` is the instant the note or the meeting went there, and `o` what its author had seen of what
  the user would miss, as `seen` above: the title and the text of a note; what was said in a meeting, with its
  corrections, its summary, its context, its lines, its actions and its decisions, and that it was imported. With them,
  the place of what went there with its folder or its project: only that sent it there. One of these given elsewhere,
  unknown to the author, takes it out of the trash. A note thrown away on one device and deleted
  for good on another stays deleted. One that came back from its deletion and is thrown away again gives its `created`
  again: it has its 30 days in the trash. What holds something typed here under a lock stays out of the trash here.
- **Many deletions at once** wait for the user's answer: more than 20 notes and more than a fifth of them, as many
  meetings, or any note, meeting, folder or project while the group is read for the first time or after an older copy
  was put back. What is already in the trash does not count. Meanwhile, the others hear from this device that they
  were deleted, and nothing else of them. Refused, what was deleted is given to the others again: one value, stamped
  just after what the author of the deletion had seen of it, brings all of it back (its lock when it is confidential
  here, else when it was made or held), and what is not in the trash here says so. The rest is as old as it was: what
  another device changed meanwhile stays, a lock above all.
- **Lock**: a confidential object announces `secret`, `trashed` and its deletion only, and the end (`null`) of
  what the lock deletes: a project's `status`; a meeting's `chapters`, `extracts/`, `actions/<uid>/check` and
  `decisions/<uid>/replaced`. A lock received is applied before the rest. An unlock received does not unlock a copy
  that holds something typed here under the lock, or before it and not told yet, that the other device does not say
  too: only the user of this device makes that public. What nobody was told of, because it was confidential or in the
  trash from the start, is no secret to a device that tells of it: it then hears that this one locked it or threw it away.
  - `decisions/<uid>/replaced` quotes another meeting: whoever knows that one to be confidential, or gone, ends it for
    all, whoever said so and whichever meeting it is in; once all was read, when that one is not here. The user still
    sees it on a device that has both, which says it again once that meeting is public.
- **What only follows** from a change made on another device is no change of this one's user. A lock, a deletion
  or a note withdrawn there also ends things here that it does not name: what its author had not seen of the meeting's
  `chapters` and passages, the `status` of its project, the checks of that project's actions, what the summaries quote
  of the note. The end has the stamp of that change, or of the value when it is the later, and what is left of a value
  that of the value: with the last bit set. So it undoes nothing given since, anywhere, and brings nothing deleted
  back: a meeting that only the lock of its project reached goes with its deletion.
- **What nobody typed** is no later than what it replaces. An action or a decision that a new summary words otherwise,
  leaves out, or says again after another left it out, a due date that a later meeting moves (one the user had set,
  too), and the title an app gives its call, are stamped just after the one they replace, as long as what the user
  typed of it stays as it was: a correction made on another device stays, even one made before that summary was
  written. So is what is left of a passage, of the chapters and of the sources of a decision or an action when a
  sentence they quote is deleted or hidden: the title given to that passage elsewhere stays, and so does what a later
  summary quotes. So is what this device changes in putting two changes together, but a text, which is of the moment it
  does. All of these have the last bit set too: every device that replaces the same value gives the same stamp. A
  passage that quoted nothing any more before anyone was told of it is told once one of its sentences comes back: it is
  then as old as when its user made it or called it something else.
  An action or a decision that this device knew nothing of, and only a summary says, counts as given fifty years before
  that summary was written. It may have been said, then corrected or removed, on a device that this one did not hear:
  what the user did there stays, whenever that was, and of two summaries that say it the last one decides. The summary
  itself, and what the user does (a correction, one taken back, an action removed or put back) have the instant they were
  written. An action removed before anyone was told of it is told with that it is not in the list.
- **Places and names that cannot be**: a folder moved into itself through others (the one with the greatest
  `uid` goes to the root), one that would be deeper than 24 levels, and what was in something deleted (a
  meeting, in its project) get another place, for every device, stamped just after the one it replaces, by
  whoever deleted that too: whatever a user did since, or had done without the other knowing, comes later. Of
  two folders of one name at one place, the one with the greater `uid` is shown with a number, on every
  device, until the other leaves it.
- What cannot be written here (that number, a project not here yet) is kept with the object, and is no
  change of this device: nothing goes back and forth.

#### The note of the day

There is one [note of the day](#1-sqlite-schema) (#1178) a day for all the devices of a group.

1. A note carries its day in `day`. The app gives it by itself (a note that becomes the note of a day, one that
   stops being it), so a device whose deletion had not seen it does not bring the note back.
2. A live note of the day has the same name on every device of the group: derived from the group, the day and `n`,
   the first number whose note is neither here nor remembered (so `n` is 0 unless the day's earlier note was trashed or
   deleted). It is named when it is made with the sync on, or when the sync is turned on; one that has a name already
   keeps it, and a note in the trash takes an ordinary one. The group is in the name because it is written in the files
   of a [linked folder](#linked-folder-files), which several people may share.
3. Its **text**, when neither of the two versions was written from the other (or one was there before the link), is
   put together instead of going to a copy. Next to `b`, the `body` of a note of the day carries `a`,
   `{"since": stamp, "lines": [[stamp, count]]}`: it ends with these **timed items** (`- **09:10** text` with its
   indented lines), each group added at that stamp; what comes before was last edited at `since` (absent: the note
   began empty). `a` says nothing of a text that was there before the link, and one that does not fit its text, or is
   larger than a note could end with, counts as none.
   - When one of the two texts knows the other's beginning (`since`), the result is that beginning followed by the
     union of the items by stamp, less those that one of them lacks although its `b` covers their stamp (deleted or
     edited there). The groups stay whole and are in the order of the time written in their first item, then of their
     stamp (a stamp says when the sync took a line in, which may be long after it was written).
   - Else, on the texts: after their common beginning, cut at the start of a line and never inside an item, two
     runs of items become one, by time then text, equal ones once; a run of items alone goes, without those the
     other text has, to the end of that other text.
   - Else, or over 1 MiB once put together, as any text: the later stays and the other goes to a « (conflit …) » note.
   - The result is a value of the device that made it, with a new stamp and a `b` that covers both, even when it is
     the earlier of the two texts; nothing is said only when it is the later one. The history of the note keeps the
     text that was here. What was typed under a lock stays private.
4. **One live note a day.** When two claim one day (named before this, or back from its deletion or the trash), a
   confidential one (by its own flag or its project's) comes before any other, so that what is typed under a lock
   never leaves; between two of the same kind, the one whose name comes first. The other is an ordinary note there,
   keeps its claim for that device alone and says nothing of it; the choice is made again from what the two notes are
   whenever one is received or changed here.

### Meetings

A meeting is told once it is **finished**: it is not listened to, and no job tells its speakers apart or writes its
summary (one that only waits for its agent's quota holds nothing back). A planned one is told once it took place; one
that holds nothing (no title the user typed, nothing said, typed nor written) never is. What arrives of a meeting that
is not finished here waits, but a lock, and is merged as soon as it is: the others may have nothing more to say. One
that is listened to again is told again, whole and once, when it ends; a device that asks for it meanwhile gets what was
known of it and still holds.

A meeting received is a finished one (`status` `done`, `correlation` `on_demand`): nothing is queued, exported nor
announced. A summary received is one more version, and the one it replaces stays among them.

| Path | Value |
|---|---|
| **`when`** | `{start, end}`; without `end` when nothing says it |
| `title` | `{text, source}` (`source`: `meetings.title_source`) |
| `app`, `project`, `people` | the app of the call; the `uid` of its project; `[{name, email, source}]` |
| `context`, `template`, `docs/<uid>`, `tags/<key>` | what the user gave it, a document and a tag being as a project's and a note's |
| `origin`, `import` | the file it was imported from: `{kind, name, id, at}`; for a `.khairan` one, `{from, at, exported}` |
| `transcript` | the sentences as they were transcribed, by number: `[{seq, ts, start, end, channel, speaker, text}]` (`start` and `end`: milliseconds of the recording) |
| `fixes/<of>` | what the user changed in the sentence `of` names (below): `{text}`; it became an aside or an echo, `{gone: true}`; it was deleted, `{cut: true}` |
| `speakers/<label>` | the name of a speaker |
| `lines/<uid>` | a line of the notepad: `{ts, at, kind, source, text}` (`kind`: `text` or `mark`; `at`: milliseconds of the recording) |
| `summary` | `{markdown, generated, provider, model, correlated, notes, edited, refs}` (`notes`: the run that correlated it could read the user's notes; `refs`: `[{kind, ref, title, url, verified, note, merged}]`) |
| `chapters` | `[{seq, of, title}]`: the sentence each starts at |
| `actions/<uid>` | `{text, owner, due, source, restated, summary_text, summary_owner, owner_edited, due_edited, merged}`. Next to it, `…/status` (`done`), `…/from` (the sentences it comes from: `[{seq, of}]`) and `…/check` (`{status, evidence, url, at, notes}`: what the agent's check says of it, `notes` when its run could read the user's notes) |
| `removed/<uid>` | an action the user removed: as it was, and `removed`, when |
| `decisions/<uid>` | `{text, created, summary_text, merged}`. Next to it, `…/from` and `…/replaced` (`{in, by, at}`: the meeting that replaced it) |
| `extracts/<uid>` | a passage kept: `{title, from, created}`, `from` as an action's |
| `trashed`, `secret` | as a note's |

- **Asides.** Each device remembers the sentences that were exchanged, those that came to a meeting that is confidential
  on it alone included, and says `gone` or `cut` of these alone, as long as they are not to be seen here, whatever has
  their numbers since: of the others, it says nothing. One hidden here stays hidden, whatever the others say of it.
  Nor does it say that one of the others was corrected, while its meeting was confidential, before it was hidden or
  deleted: only that a correction from before the sync, which a copy of the database may have, is over.
- **Two transcripts** neither of which knew the other (a meeting listened to again on one device, a sentence deleted
  on another) become one: the sentences of both, but those that were taken out. The same moment of the recording is
  the same sentence, whatever each understood; one whose number another has goes after all the others.
- **A number is not a sentence**: until two transcripts are one, the same number may be another sentence's on another
  device, and what is said next takes that of the last one, once deleted. Whatever says something of a sentence names it
  by `of`: the first 8 digits of the SHA-256 of `{ts}\n{start}\n{end}\n{channel}`. So it is the same sentence whatever
  its number and whatever each device understood, and another one at the same number is not. A sentence without a moment
  of its own (a text imported without times, or with one time for several sentences) is named by its number and its
  words, `{seq}\n{text}`: in a file imported again, one that says something else at that number takes its place.
- What is changed in a sentence is changed in no other, and waits for it while it is not here; so does what quotes it
  (`chapters`, `extracts/`, `…/from`), which also says its number and shows no other. The number tells which of two said
  at the same moment is quoted. Where the sentence is alone at its moment and has another number, two transcripts being
  one there, it is the one that is quoted all the same, and the quote is told again with that number: the device it comes
  from may never do so. Of two corrections of one sentence, the later stays. A sentence that was corrected stays, whoever
  deleted it without knowing.
- **A line that cites something confidential here** and that the others know stays what they make of it: what another
  device changes in it, or its deletion, is done here too, and its deletion here is told. What is typed in it here
  meanwhile is told to nobody: once the line is changed or deleted elsewhere, it is another line, kept here as well.
- An action or a decision is named after what the summary wrote, a line after when it was typed, a passage after when
  it was kept, whatever it is called: two copies of a meeting name them the same. One the user typed or corrected
  stays when a summary written elsewhere, without knowing, leaves it out. Of an action removed on one device and
  changed on another, neither knowing, the later of the two decides. An action is one value: of two changes of it,
  neither knowing the other, the later stays.
- What is said of an action or a decision (`…/status`, `…/from`, `…/check`, `…/replaced`) says nothing without it.
  Where a summary left it out, that is not told as over, only put aside: it is taken again, whatever its stamp, with
  the action or the decision another device gives back.
- **The retention** of a computer deletes a transcript there only, with what quotes it (`fixes/`, `chapters`,
  `extracts/`, `…/from`): that computer no longer tells any of it nor takes it back, and the others keep it.

### Summaries asked of a computer

A phone runs no AI agent: the user asks one of their computers for the summary of a meeting (`docs/decisions.md`, D-025).
The computer writes it with its own AI, as if it had been asked for there, and the summary comes back with the meeting.
Code: `db/device_sync/asks.rs`, `device_sync/service/asks.rs`.

Each device only says what is its own, so an ask goes by whatever links the two, and waits for the computer, then for the
meeting:

- the device that asks: `asks`, `[{"id": uuid, "report": uid of the meeting, "to": id of the computer, "at": instant}]`,
  one for a meeting. Asked again after a failure, it is another one, with another `id`;
- the computer: `answers`, `[{"ask": id, "state": "writing" | "written" | "failed"}]`, for as long as the ask is there.

- **On the user's action only**, one meeting at a time (`Core::device_sync_ask_report`: `ask_report` of the
  phone app, [§11](#11-phone-app); no computer asks another one). Refused for a meeting that is confidential, by itself or by
  its project, where nothing was said, or when no computer is linked. Nothing but the names above comes with it: no text an AI would read.
  The phone first names the AI that will read the meeting, and the user [agrees to it](#the-ais-of-a-computer).
- **One computer writes it**: the one last in touch with the device that asks. When it says nothing of the ask and was not
  in touch since, and another computer was, the ask goes to that one. It also does when the computer is taken out of
  the group; with no other, it is forgotten.
- **A computer acts once on an ask**, when the meeting is there, finished, with something said that is no aside, not
  confidential there either, and has no summary. It never tries again by itself. Otherwise the ask waits, or is answered
  `written` when the summary is there already. A computer that joins the group, or whose database is an
  [older copy](#an-older-copy-of-the-database), first reads what the others know.
- **Only a computer whose version writes one is asked** ([between versions](#between-versions)). When none of them does, the
  user reads which one to update; when the one asked turns out not to, the ask goes to another one that does, or is
  forgotten.
- The ask is forgotten when the summary has come (`Core::device_sync_take_reports`, which says so once), and when the
  meeting is made confidential, goes to the trash, or has nothing left to summarize (what was said became an aside or
  was deleted).
- The computer looks at each exchange that ends, and every 5 s. `steno://meetings-changed` is emitted there when it starts
  one, and on the device that asks when one of its asks moves on.

### The AIs of a computer

What the user asks of a computer from their phone is read there by an AI that most often sends it to a company. The App Store
and Google Play want the user to be told which one, and to agree, before anything goes: each computer says which AIs it has, and
the phone names them. Code: `device_sync/service/ais.rs`, `db/device_sync/ais.rs`; the companies are in `AgentAdapter::company`.

- **`ai` of its `device`** has two lists, each AI once, whatever the meeting: the computer cannot tell which one will be asked about.
  `question`: the AI of the searches, that of the settings and that of each project that has its own and is not confidential.
  `report`: the AI of the summaries, in the same way; the one of the searches as well where something follows a summary by itself
  (the check with the code, the status of the project); and the one that takes over when the first is out of quota
  (`agent.quota_backup`).
- **The local AI is not in them**: an empty list says that nothing that is read leaves the computer. A command of the user's own
  is there without a name, and an AI that sends what it reads where its own settings say (OpenCode) without a company.
- The computer looks at them on each turn, 5 s apart at most, and tells the others only when they are no longer the same. A phone has
  none to say. A computer whose version does not say them, below level 7, has one without a name.
- **The user agrees to each one by its name and its company** (`aiAgreement.svelte.ts`). Before a question or a summary leaves,
  the phone looks at the computers it may go to: those that answer questions, or all of them for a summary, which goes to another one
  when the first does not take it. When one of their AIs was not agreed to yet, it names them all, says what they may read and which
  companies receive it, and asks: closing that sends nothing. It asks nothing when all of them were agreed to, nor when what is read
  stays on the computer.
- What the user agreed to is kept in the page's storage, and by the app for the watch (`agree_to_ai`, [§11](#11-phone-app)). What was asked
  before a computer turned to another AI, and still waits for it, leaves all the same: its user chose that AI there.
- **The user takes it back** in « Confidentialité », for all of them at once: the questions without an answer and the summaries that no
  computer has begun are given up (`Core::device_sync_take_back_all`), and the phone asks again the next time.

### Questions asked of a computer

From the phone app, the user may also put a question to the AI, during a meeting or after it (`docs/decisions.md`,
D-023, point 10). A linked computer answers it as if it had been asked there, and the answer comes back. Code:
`device_sync/questions.rs` (what goes from one to the other); on the phone, `device_sync/service/questions.rs` and
`db/device_sync/questions.rs`; on the computer, `device_sync/service/answers.rs` and `device_sync/answers.rs`.

Each question takes a connection of its own, by [the direct way](#the-direct-way) alone: the exchanges go on meanwhile,
and the folder of an online drive would keep the user waiting.

| The phone says | The computer answers |
|---|---|
| `question` `{"id": uuid, "text", "lang": "fr" \| "en", "meeting", "before": [{"question", "answer"}]}`; `lang`: of the answer; `before`: those answered before it in this meeting, the last one last | `answer` |
| `wait` `{"id"}` | `answer`: at once when the question is over, after 5 s at most when it is not |
| `over` `{"id"}`: its answer is on the phone, or the user wants none any more | nothing; its agent stops, and the question is forgotten |

- `answer`: `{"id", "state", "text"?}`. `running`: it is being answered, or waits for its turn; `done`: `text` is the
  answer, in Markdown; `refused` (the computer does not put that to its AI) and `failed`: `text` says why, in the
  language `lang`; `unknown`: it never came, or Khairan was closed there since. Any other state counts as `running`.
- `meeting`: `{"uid", "project", "title", "started_at", "live", "at", "transcript", "cut", "notes", "report"}`, what
  the phone has of it **when the question leaves**; what is empty or false is left out. `uid` and `project`: their names
  in the group; a meeting has none before it is finished; `live`: it goes on; `at`: the second it was at when the user
  asked, when more was said since;
  `transcript`, `notes`, `report`: what was said, the user's notes and the summary, as a prompt has them, but for one
  thing: each sentence is a line with its own time. In a room everyone has one name while the meeting goes on, and an hour
  on one line could not say what its last five minutes were, nor where an answer comes from; `cut`: the start of the
  transcript did not fit ([bounds](#questions-of-the-users-other-devices)). About a meeting that the computer has and the phone
  has not, or not to its end ([below](#what-a-computer-listens-to)): `{"uid", "yours": true, "ago"}` and nothing more.
  `ago`: how many seconds ago the user asked. The computer reads what it has itself, and `project` is its own.

- **On the user's action only, and never about something confidential** (`Core::device_sync_ask`). Refused for a meeting
  that is confidential, by itself or by its project, for a text that is empty or too long, and when no linked computer
  answers questions ([between versions](#between-versions): the user reads which one to update). Nothing goes of an
  aside or an echo, nor that there was one, nor of a private line, nor what a line cites of something confidential. The
  lock is looked at in the transaction that gives the question to a computer, and so is whether a note was withdrawn
  while the meeting was read. The user [agrees first](#the-ais-of-a-computer) to the AIs that may answer it.
- **On the phone it is a request of its meeting** (`requests`, `origin` `text`, `intent` `search`), of which no other
  device hears: `queued` until a computer has it, `running` while one does, then `done`, `refused`, `error` or
  `cancelled`. `requests.asked_of` names the computer that has it, until that one was told that the question is over. No
  job runs for it. `steno://request` says each step. `cancel_request` ends it, and so do the lock of its meeting and the
  trash: the computer hears of it within 5 s or, when it cannot be reached then, once it can, for a day.
- **It leaves at once** when a computer is within reach, else as soon as one is: the computer last in touch, or the one
  that has it already. Three are on their way at once; the next ones wait on the phone. A computer that does not answer
  is gone to again after 5 s, then every 15 s, and at once when an exchange with it goes well or when the network
  changes; after two failures in a row, another linked computer is asked: two may then work on it, and the first answer
  is the one kept. One that lost the question (Khairan was closed there) is given it again, as it is by then.
- **The phone may sleep.** The app is frozen a few seconds after it leaves the screen: it waits until then for the
  question to have arrived, not for its answer. The computer goes on, and the phone asks for the answer once the app is
  back.
- **The computer goes by its own rules**, as for a question asked there: its AI for searches, its connectors, read only,
  the number of tool calls of a live question, and no publication. It looks up the meeting it has by that name and the
  project, its own first: confidential there, they are refused; turned confidential meanwhile, its agent stops. With `yours`,
  a meeting it has no more, or in its trash, is refused too. An AI
  that only writes summaries is refused too. A question commands nothing there: « note que… » or « arrête l'écoute » is
  a text for the AI like any other. Two are answered at once, beside the jobs of the computer: `agent.max_parallel` does
  not count them.
- **Nothing of it is kept there**, nor shown: no request, no notification, no word of it in the log. An answer waits in
  memory for the phone, for 24 hours, 20 of them for each device, and is gone once Khairan quits. What the AI's own
  program keeps is the same as for any question ([adapters](adapters.md)).
- **An earlier answer goes with the next question** (`before`) only while nothing was withdrawn since it was asked for:
  it may quote any note or meeting of the computer (`requests.notes_rev`, `context_rev`, written as the question leaves;
  `Db::replayable_requests`).

### What a computer listens to

While the phone app is on the screen, it shows which meeting a linked computer listens to, and the user asks its AI about it
(`docs/decisions.md`, D-032). **Nothing that is said in it reaches the phone** before the meeting is over: the computer answers
from what it has. Code: `device_sync/listening.rs` (what goes from one to the other); on the computer,
`device_sync/service/listening.rs`; on the phone, `device_sync/service/following.rs` and `db/device_sync/elsewhere.rs`.

The phone follows each linked computer on a connection of its own, by [the direct way](#the-direct-way) alone. A phone is never
followed: it says nothing of what it records.

| The phone says | The computer answers |
|---|---|
| `follow` `{"about": [uid]}`: the meetings of that computer the phone shows, or keeps questions about | `listening` `{"meeting"?: {"uid", "title", "project"?, "app"?, "seconds", "paused"?}, "gone"?: [uid]}`: at once the first time on a connection, then as soon as something changed, looked at every half second, or after 20 s |

- `meeting`: the one it listens to. Absent: none, or one that is confidential, by itself or by its project: nothing tells the two
  apart. `uid`: its name in the group, under which it comes once it is over; `seconds`: since it started, pauses included, from
  which the phone finds the hour by its own clock; `paused`: the listening is. An aside is not told.
- `gone`: of `about`, those that will not come: deleted, in the trash, confidential, or over with nothing in them for another
  device. The phone forgets them, with what was asked about them and the answers.
- **One connection for each phone**: the last it opened. The one before ends, and so does that of a device taken out of the group.
- **The rhythm of the phone.** A connection cut after 5 s or more is opened again at once; a computer that does not answer then
  is `silent`, and what it listens to is `away`. It is gone to again after 5, 15, 30, 60, 120, then every 300 s, but every 15 s
  when it listened to something the last time, and at once when an exchange with it goes well, when it answers a question, when
  the network changes or when the app is back on the screen. What it said last holds for 2 minutes 30, as the state of a device
  does.
- **What was said is kept in memory only**: the meeting each computer listens to and the five before it, until the app closes. Once
  something was asked about one, it is a row of `meetings_elsewhere`, and the question a request without a meeting
  (`requests.asked_about`). When the meeting comes, by whatever way, its questions become its own. The row and its questions are
  deleted when it is `gone`, when its computer leaves the group or the phone does, and 30 days after the meeting started: it
  will not come any more.
- **A question about it** (`Core::device_sync_ask_elsewhere`) goes to that computer alone, and waits for it. When the meeting is
  there no more, the user reads « cette réunion n'est plus sur l'ordinateur ». The phone refuses it when the project of the
  meeting is confidential there: it does not show such a meeting either.
- **Listened to again** once it came to the phone, a meeting keeps its questions as its own there. To the computer that listens
  to it, they go without a word of the meeting too: what the phone has is not all of it.

### First link

Until the group was read whole (`mode` `joining`, then `matching`), this device announces nothing but itself
and what the group has already. Then nothing of either side goes without a word.

- **Under one name on both** (a copied database, a group left then joined again): one object, with what either
  holds. Of two values the last written stays, before the link or since, the group's when nothing says when, or
  when both were at one instant. Of two texts, the one that does not stay goes to the note's history, to a
  document of the project or the meeting, or to a line of its own in the notepad; one this history has already
  does not come back. A note or a meeting is in the trash when it was there on both, or when the user agrees;
  the group says whether a project is archived.
- **Called the same**: a project that is neither confidential nor archived, when only one here has that name,
  or a folder at the same place, becomes the group's, once all was read. The group's values stay; a context
  that differs becomes a document. What named it here (what is in it, the notes that cite it) is told again
  under the group's name, just after.
- `keep_days` stays each computer's own, so that joining deletes no transcript; one the user chooses since is
  everyone's.
- What was taken away on one side before the link, and is still on the other, comes back.

### An older copy of the database

A backup put back, or a file restored by the system, knows less than what the others read of it. It is
recognized when it is opened (`sync_state.file`: the file the database was in; a copy made by Khairan says it
is one), when another device says it read further than it was told (`sync_peers.told`), or when files of its own
are in the online space that it does not know, or are not there any more. From then on:

- it announces everything again under another `epoch`, reads the others, and asks before it deletes anything;
- what had been written in it and was not read yet (the last seconds before the backup, a meeting that was going on) is
  read when it is recognized as it opens: it stays as old as it is, whatever is written next to it since;
- the text of a note it holds goes to the note's history when a later one replaces it: it may be what the
  backup was put back for;
- what it writes is another writer's (`writer`): a text typed on it is never taken for a later version of what
  the same device had written since the copy. What it holds from before, not told yet, keeps the former one.

### Notes kept in a folder of Markdown files

A cloud drive, or git, may bring the same [linked folder](#linked-note-folders) to two computers of the group. Were both
to write it, each change would come to each of them twice, by two ways of different speeds, and pass for a conflict.
So **one computer writes a folder**; the link of the others is `paused_elsewhere`, their files left as they are, while
their notes go on being exchanged (`db/device_sync/mirrors.rs`).

- **What each one keeps** is said by its `device` object, in `mirrors`: one entry for each of its links, but for
  those paused for this reason and those that are confidential. `of`: the project or the note folder. `since`: from when it keeps
  it, of the devices that say they do. `from`: the devices the user had it take the folder from. `wrote`: the copies of
  attachments Khairan wrote there, `{"of": the note, "at": the path in the folder, "is": the SHA-256}`, so that the
  device that takes the folder next can tell them from the user's own files. Nothing is said of a confidential note.
- **The same folder** is one whose files hold a note that the other device keeps in its own: the first pass of a link
  reads its files, then compares, before it writes anything. Two folders of the same project whose files have nothing in
  common are two folders, and both go on.
- **Which one gives way**: the one the folder was taken from by the user; when the user said nothing, the one that has kept it for
  less long, or the greater id of the two. Not the user of a third computer, nor the order in which the devices hear of
  each other, changes who that is. Nobody is notified: Settings says which computer keeps the folder.
- **Kept here from now on** (`resume_memo_sync`): `since` becomes later than the other's, which joins `from` with those it
  had taken it from itself, but for the devices the user said have another folder. That one leaves the folder once it hears
  of it: from the group, or from the word left in the folder (`.khairan/<device>.json`), which a cloud drive or git may
  bring first. With `apart`, the two are separate folders: neither gives way to the other. What the user said last of a
  device counts.
- **Nothing resumes by itself.** When the computer that kept a folder no longer does (unlinked there, taken out of the group),
  `kept_by` is `null` and the others ask their user.
- **No folder is touched before that is known**: not while the group is read for the first time, nor, after Khairan starts,
  after the computer wakes up or when the sync is turned on, before each of the other computers was heard from, for 30 s at most.
  Files that came by the cloud drive meanwhile may be the work of a computer that has the folder now. Quitting during that
  time writes nothing either. What the user asks for is not delayed.

A folder that this computer has just taken holds what another one wrote, which may be late, and what the user typed there
since. Its first pass settles each file with its note before it writes any (`memo_sync/plan/taking.rs`):

- a title, a text or tags that the note had once here (`sync_note_past`, `memo_versions`) are late: the file is written again;
- what the note never had was typed by the user. It goes to the note when the file was written from what the note is now;
  else it is kept beside it, as for [both sides changed](#linked-note-folders). Tags are then added, never removed;
- the name of a file is a title as well: the user gave it one that the note never had, which renames the note when that one did
  not change since. Any other name gives way to the one of the note;
- where a file is says nothing: nobody watched it. It goes back to its note's place;
- the file of a note in the trash goes to the vault's `.trash/`. With a text of the user's own, it brings the note back when
  it was written from what the note is now, else it becomes a note of its own;
- a file that holds the id of a note kept elsewhere, deleted for good, or that has its file already, was left there by another
  device: it goes, unless the user typed in it, which makes it a new note. In a folder that was not just taken (linked for the
  first time, or kept with `apart`), it is a copy that the user made, always a new note;
- the copies that the other computers said they wrote (`wrote`) are those of this one from then on: they stay as long as their
  note uses them, and go once it does not.

A note deleted for good by another device leaves its file to the next pass of its link (`memo_sync_gone`):
the file goes as for a deletion made here, unless it was changed since, which brings the note back. A note
that comes back takes its file again.

### Messages

One device **reads** another; an exchange both ways is one reading each way. A reader keeps its place, so
that a reading that was cut goes on from the last page. JSON, whatever carries it:

| Asked | Answered |
|---|---|
| the changes since a place `{"epoch", "next"}` (none: from the first) | a page `{"epoch", "objects", "next", "left"}`: at most 500 objects `{"k": kind, "u": uid, "d"?, "f": {path: mark}}`, without any value. A mark is the stamp, followed by 8 digits of the value's SHA-256 when two devices may have given it to two values: it is of `00000000`, or its last bit is set. `left`: how many come after `next` |
| values: `[{"k", "u", "all"?, "p": [paths]}]`; `all`: the reader holds nothing of the object, and asks for all it has | objects `{"k", "u", "all"?, "d"?, "f": {path: {"s": stamp, "v": value, "b"?, "o"?}}}`, about 4 MiB at most and one object at least; the reader asks for the rest again. An object locked since the page is there, empty |
| the content of an attachment by its SHA-256 | its bytes, when a note that may leave names it; nothing when the file is gone or damaged there: another device may have it whole |

- `epoch` names a numbering; only the device that has it reads anything in that name. An unknown one is read from
  the first object. Every change of an object, made here or received, gives it the next number, so a device
  passes on what it received. A reading stops, with an error, when the numbering does not move or changes more
  than twice.
- Each side says how far it read the other: further than it was told, that one's database is an older copy.
- What is asked is read in the very transaction that checks its lock. What was written in the object meanwhile
  is taken in first, and a value that is not the one its digest names is corrected before it leaves.
- An object deleted here while it was read, that comes back without all it had (`all`), is left out: the
  next reading asks for it whole.
- Something received that cannot be written (`LeftOut`) holds nothing else back: the rest is there, the
  exchange ends with an error the user sees, and the next one asks for it again.

### The direct way

Two devices read each other over a connection of their own, on the local network or through Tailscale
(`device_sync/direct/`). No account, no server between them, nothing found on the network: each address
comes from the code that linked the two, or from the `device` objects.

- **Keys.** Each device makes an Ed25519 key once, in `sync/identity.json` of the data folder (readable by
  the user only, not in the database nor in its backups), with the group's id and key. The file remembers
  the computer it was made on: a data folder copied to another one needs a new key. A device's id is the
  first 8 hexadecimal digits of the SHA-256 of its public key.
- **Connection.** One TCP port, kept from one time to the next when it is free. TLS 1.3 only, ALPN
  `khairan-sync/1`; each side proves its raw public key (RFC 7250), without certificates. Whoever connects
  accepts the one key it expects; the listener answers the devices of the group, and hears one `pair` from
  anyone else.
- **Frames.** The length of the payload (`u32`, big-endian, 32 MiB at most), a type (1 byte), the payload:
  1, a message in JSON; 2, the same deflated; 3, the content of an attachment.
- **An exchange.** The one that opens the connection says `hello` `{"format": 1, "read": place}`, hears the
  other's, asks `changes`, `values` and `file` until it has read everything, and says `turn`; the other asks
  the same questions on the same connection, then says `bye`. `refused` `{"why"}` (`unknown`, `removed`,
  `code`, `format`, `busy`, `failed`) ends it. `removed` comes with `last`, the `removed` value of the
  `device` object of the one that asks: it merges it like any other, so a device linked again since stays in
  the group. A device reads another one on one connection at a time: a second one waits, then says `busy` in
  place of `bye` when it was not read. A device that could not save something it received goes on all the
  same: the other still has its turn.
- **A device taken out of the group** is answered nothing more, even on a connection it already had: whoever answers looks at
  each thing asked, of an exchange or about a question, whether the other device is still in the group, and ends with `failed`.
- **What a device does besides exchanging** is said by its `hello`, in `knows`: `question` for a computer whose version answers
  [questions](#questions-asked-of-a-computer), `listening` for one that says [what it listens to](#what-a-computer-listens-to).
  The one that opened the connection then says `question`, `wait`, `over` or `follow` in place of what it would ask in an
  exchange, as many times as it needs, and `bye`.
- **Joining.** `pair` `{"format", "secret", "name", "type", "port"?, "addresses"?}`, answered with
  `welcome` `{"id", "key"}`: the group. 4 KB at most are read from a device that is not in it.
- **The code.** `khairan://link#` and, in base64url: a version (1), the port, up to 8 addresses, the first
  16 bytes of the SHA-256 of the key of the device that shows it, and 16 random bytes. Good for 10 minutes
  and one device; it ends after 5 wrong secrets. Without an address, it links two devices that only meet in
  an online space. What it says of its host is told to nobody, and gives way to what the host says of itself.
- **Addresses** given to the others: the private IPv4 addresses of the network interfaces, Tailscale's, and
  the computer's `.local` name; never those of containers, virtual machines or another VPN. All are tried
  at once, those of Tailscale a quarter of a second later, and the first that proves the right key is used.
- **Limits.** 16 connections at once, 10 s to open one, 30 s without a byte.

### The online space

The devices exchange through encrypted files in a folder an online drive keeps on each computer (iCloud
Drive, Google Drive, OneDrive, Dropbox, Nextcloud, or any other folder), without being on at the same time
(`device_sync/space/`). It is a letter box: each device writes there, in a folder of its own, **all it has**
and may tell, what it received included. To read that folder is to read the device as it was when it wrote
its last file, with the messages and the merge of the direct way. The drive may be late, bring files in any
order, in part, or not at all: nothing waits for it, and nothing is deduced from a file that is not there.

Khairan works in the `Khairan` sub-folder of the folder the user picked, or in that one when it is a space:

| File | What it holds |
|---|---|
| `khairan-sync.json` | `{"format": 1, "group": "<id>"}`: whose space it is. One of a higher format is left alone |
| `LISEZ-MOI.txt`, `READ-ME.txt` | a word for the user who opens the folder |
| `devices/<device>/<written>-<epoch>-<first>-<last>-<upto>.kdat` | objects of the device |
| `files/<xx>/<name>.kdat` | the content of an attachment |
| `join/<id>.kdat`, `join/<id>-answer.kdat` | a computer that joins, for as long as it takes |

- **No file is ever changed.** Each is written aside (`~$<16 hexadecimal digits>.tmp`), then renamed.
- **Sealing.** `KHAIRSYN`, a version (1), 24 random bytes, then XChaCha20-Poly1305. A key for each use, by
  HKDF-SHA256 from the group's key, salted with the group's id: `khairan-sync/1 records`, `… files`,
  `… names`. Associated data: `KHAIRSYN`, the version, the group's id and the place of the file with `/`. A
  file that was cut, moved, renamed or taken from another group does not open. The drive sees the names, the
  sizes and the times: how many devices there are, and how much they change.
- **A file of a device** holds the objects that had the numbers `first` to `last`, as they were when its
  numbering had reached `upto` (10 digits each). `written` is the seconds since 1970, or one more than its last
  file (10 digits); `epoch`, the first 8 digits of the numbering's name. The text is raw deflate of
  `{"device", "epoch", "first", "last", "upto", "objects"}`, the first five as in the name, but the epoch,
  whole. `objects` are those of an answer to `values`, `all` set, with all that may leave. At most 500 objects
  and about 4 MiB of JSON, one object at least; nothing over 64 MiB is read, nor written.
- **Reading.** Files that hold every number after the reader's place, up to an **end** (`last` = `upto`), none
  of them of a later moment, say the device as it was at that end: nothing of it is read before they are all
  there. Of several, the last one that has an object gives it. A reader has a place for each way
  (`sync_peers`, `sync_space_read`): the space goes on from the direct one when it is further, never the
  reverse. A file that does not open is tried again after 5 minutes, or once it changes, and so is something
  that could not be saved.
- **Writing.** A device writes what its own files, by their names, do not say yet. What was written last is
  written again with it, as long as it does not take more than twice the new part: the files are few, and take
  less than twice the largest one. Those that say nothing more then go. All is written again once the oldest is
  more than a day old and says something that was deleted, locked or taken back since: it is in no file any more
  about a day later, as soon as Khairan is open.
  - Taken back: a sentence deleted, hidden or gone with the retention, and its correction, even read here once the
    sentence was gone; a line, a context, a summary, a document, an attachment or a passage deleted; what a summary said
    of a note since withdrawn; what was drawn from something withdrawn on another device, or quoted it (a project's
    `status`, a `summary`, `…/check`, `…/replaced`), once its end, which [only follows](#stamps-and-merge) from it, is
    read here.
  - What was only said otherwise since (a text rewritten, a sentence corrected, a summary another one replaced) stays
    in these files until they are written again.
- **Its own files.** Each is noted in the database before it is there. One that is there and not in the
  database was written by a later state of it, an [older copy](#an-older-copy-of-the-database): all is said
  again, and that file is read as another device's, then goes (after 30 days when it never opens). One of another
  numbering, written before the present one started (its name ends with that second), is only read: it was written
  before the database was put back. All is said again too when files that were there are not any more, unless the
  user picked another folder. When it was written since Khairan is open, a copy of the data is at work on this very
  computer: nothing is written any more, and the interface says so.
- **Contents.** `name` is the HMAC-SHA256 of the 32 bytes of the content's SHA-256, under the key of the names;
  `xx`, its first 2 digits. The device that added an attachment writes its content before the file that names
  it; another one does when that device has no folder there, or 20 hours after. One that only confidential notes
  name goes at the next check, one that nothing names any more 30 days later, never before all that is there
  was read.
- **Joining.** The secret of the code (16 bytes) names and seals two files: `id` is the first 32 digits of the
  HMAC-SHA256 of `join` under it. The newcomer writes `{"newcomer": {"key", "name", "type", "port"?,
  "addresses"?}, "key"}`, the second `key` being a one-time X25519 one, sealed under the secret (HKDF-SHA256,
  `khairan-sync/1 join`). The computer that shows the code lets it in, writes all it has, then answers: its own
  one-time key, and, sealed under the secret and the key the two share (salted with both one-time keys,
  `khairan-sync/1 join group`), `{"group": {"id", "key"}, "key", "name", "file"}`, the whole sealed under the
  secret (`khairan-sync/1 join answer`). The newcomer checks that `key` is the one the code names, deletes the two
  files, and reads that computer first, once its file number `file` is there. Without the one-time keys, which
  nobody keeps, the code and a copy of the two files do not give the group.
- **Leaving.** A device that leaves the group writes that it did, with what it wrote last; the others delete its
  folder 7 days later. The last one deletes everything Khairan wrote there. When the user only stops using the
  space, the files of this computer stay there.

### When

One process does it, the one that owns the heartbeat (`device_sync/service/`), from 3 s after it opens. What
was written here goes to the other devices 2 s after the last change, 10 s after the first at most; what an
exchange brought here goes on to the others at once. Whatever happens, each device is gone to every minute
(every 15 s by a phone with its app open: the others often cannot go to it), 4 at a time. One that does not answer is tried again after 5, 15, 30, 60, 120, then every 300 s, and at once
when this computer changes network or wakes up. A device is shown out of reach once its last exchange is
2 minutes 30 old, unless the two are in step by the space. It is `silent` sooner: as soon as it gave no answer twice in a
row to this device that went to it, or once for a question, and until it does. That it comes by itself changes nothing to
that: it may let nobody in. When Khairan quits, what was written last is told
first, for half a second at most. A question to the AI of a computer has [its own rhythm](#questions-asked-of-a-computer), and so
has [what it listens to](#what-a-computer-listens-to).

The online space is read every 15 s (3 s while a code is on show). What is new here is written there 10 s
after, 30 s at least after the last file; what the others can read there already, 10 minutes after, for those
that will not. What failed is tried again after 15, 30, 60, 120, then every 300 s; a folder that is not there is
looked for every 15 s. What is to go, and what is missing, is checked at the start and every hour.

What is turned on is about this computer alone: `runtime` key `device_sync`, `{"direct": bool, "port": u16?,
"space": path?}` (the port of the last time, which the others know; the folder as the user gave it). The
database and `sync/identity.json` name the same device and the same group, else the sync is paused
(`copied`).

### Between versions

The user updates each device when they want, and a store may hold the app of a phone back: **every version from 2.0.0 on
exchanges with every other one**, both ways. What one of the two does not know waits for its update; nothing is lost.

- **What a version does not know is left aside**, never sent back as removed: a kind of object, a path, a field of a
  message, a value that is not [what it may be](#objects-of-the-users-other-devices). The rest of the object is kept. So a
  device passes on what its own version knows, and nothing else: something new reaches a device by those that know it.
- **What a path means never changes, nor what it may hold**: not its type, nor its members, nor those that may be missing,
  nor the words of a closed list. An older version leaves the whole value out for one thing in it that it does not know.
  Something new takes a path of its own; a limit may go up, never down.
- **A word that a version may not know** (a call app, a language, a format, an AI, what a reference is…: the ones that are
  a text for `inbound`, not a closed list) comes as it is. A later version may add one: this one keeps it, shows it as it
  came or leaves it out, and says it again as it came. `versions_tests/later.rs` has them all: it opens every command and
  every export on such words, on a path and on a kind of object of a later version, and `later-versions.test.ts` every screen.
- **The level** of a version (`FORMAT_LEVEL`, `db/device_sync/mod.rs`) goes up when it adds a path, raises a limit or does
  something new for another device. A device
  that is updated then reads the others again from the first object, for what it had left aside. Each one says its level
  (`level` of its `device`), so that the others show whether it is to be updated (`DeviceSyncDevice.version`).
- **What a device does for another one** names the level of the first version that does it (`asks::LEVEL` for the
  [summaries](#summaries-asked-of-a-computer), `questions::LEVEL` for the [questions](#questions-asked-of-a-computer) asked of a
  computer and for [what it listens to](#what-a-computer-listens-to)). It is asked only of a device of that level at least, or
  of one that has not said its own yet: it was linked a moment ago. One that says none although it was exchanged with has a
  version from before they said it, of level 2 (no release has). With none, the user reads which device to update.
- **A deletion says nothing of the paths its author did not know**: a version that adds one must write in `d` the level of
  whoever deletes (none: the one of 2.0.0), or what an older version deletes would come back. So must it in `o`.
- **Messages.** One that a version does not know ends the exchange: a version that adds one says so in its `hello` (`knows`), and
  sends it only to the devices whose own `hello` says they know it. `format` goes up only for two versions that could
  not understand each other at all. The user then reads which of the two devices to update, as with a code or a folder of
  the online space that a later version wrote.

`fixtures/device-sync.json` holds what this version exchanges: its level, what each value may be, and an example of
everything a device says. `KHAIRAN_UPDATE_FIXTURES=1 cargo test -p khairan-core --lib versions_tests` writes it again after a
deliberate change. The one of a released version is kept with its data folder (`fixtures/data-folders/<tag>/device-sync.json`)
and never changes. `db/device_sync/versions_tests.rs` has this version read all that each of them says, compares what any two
of them may say, and fails when `FORMAT_LEVEL` should have gone up. It also pins the names two devices give to the same thing
before they have met. The messages, the link code and the digests are pinned by the tests of `direct/frame.rs`,
`direct/code.rs` and `value.rs`.

### Known limits

- When the word left in a folder comes after its files (Obsidian Sync carries no hidden folder), and the computer that took the folder
  cannot be reached for 30 s, the one that kept it until then takes them for the user's: a note may be there twice, be
  called « Title (2) », or take a former title again. No text is lost. So it is when the user's computers are not linked at all.
- While no computer keeps a folder, a file moved, renamed or deleted by hand is put back where its note is, tags that were all taken out
  come back, and an image put in the place of another one does not become the note's.
- What was typed in a file goes with its note when that note is deleted for good on another device after that.
- What was written before the link has one writer for all devices, `00000000`, and an instant to the second. A
  note or a project deleted for good on one computer (or a project merged into another) takes with it the
  version another computer wrote before the link and that was never read, even when that one is linked later.
- After an older copy was put back: what was only on the lost file is lost, a few deletions that only one
  other device had heard of may come later without a question, and a thing whose place no device has any more
  is at the root or where it was.
- The history of a note goes with the note, on every device.
- A folder put elsewhere on one device, while another one deletes the folder it was in, comes back without the notes it
  had: they are in the trash, where nobody moved them from.
- Of two summaries neither of which knew the other, the later one stays; the other is among the earlier versions of the
  device that wrote it, and only there. Two versions of one action or decision that only agents wrote before the link
  have one instant: which one stays is the same everywhere, but not always the newer.
- What a summary or a check says of a note withdrawn here is shown when it arrives from a device that has not heard of
  that yet, until that device says it without the note.
- A decision is shown as standing again when the meeting that replaced it was made confidential on another device, then
  public, before the one that said so heard of the first.
- Of two sentences said at once by the same side of a call, from one same instant to another, only what is changed in
  the first is told; and a sentence without a moment of its own that takes another number when two transcripts meet
  leaves behind what another device changes in it meanwhile. When one of two such sentences is hidden on one device while
  another imports their file again under other numbers, the other one may take its place; when one is deleted on one
  device, what another one quotes of it meanwhile may show the other.
- A sentence deleted from a confidential meeting that two copies of one database have comes back when the other copy
  was resumed meanwhile and both are made public: nothing says that it was deleted, nor that there was one.
- A sentence or a passage deleted just before its whole meeting, when no other device had heard of that, comes back with
  the meeting when another device brings it back.
- A passage that quotes nothing any more on one of two copies of a database, and was called something else there before
  the link, takes the name it has on the copy that still has its sentence: nothing told of it here.
- A project imported from a file and called something else while the computer reads the group for the first time may take
  the name in the file again, when another device imported that file too.
- A page that was sent and never received counts as told: what was typed just before it in a note then locked
  is public again once another device unlocks that note.
- A whole disk put back to an earlier state keeps the identity of its files: the older copy is recognized only
  when it meets another device, finds files of its own in the space that it does not know, or misses some that
  were there. What it writes before that in a text it had changed since, or in a note of the day it had put together
  since, replaces that text without keeping it.
- A computer that stopped using the space but left its files there counts as one that uses it: what comes from it
  directly is said in the space 10 minutes later, and the others show it in step by the space.
- A computer that quits during its first exchange after a link by the space alone does not say there that it left
  or what it wrote last.

---

## 11. Phone app

`app/mobile` (`khairan-mobile`, identifier `app.khairan.mobile`): the core of the computer in an iPhone and
an Android app, in development. It opens its own database, in the app's own folder, before its page loads;
the core is still the only writer. That folder is left out of the phone's cloud backups, and on an iPhone
it cannot be read before the phone is unlocked once after it starts. Android copies nothing of the app to a new
phone either: both Android apps exclude every domain, by its name, from the backup and from the transfer
(`data_extraction_rules.xml`, checked by `app/mobile/tests/backup_rules.rs`).

What the app keeps, sends and asks access to is said to its users in the [privacy policy](privacy-policy.md), the page meant for the
App Store and Google Play, which « Confidentialité » opens. It changes in the same pull request as the app:
`app/mobile/tests/privacy_policy.rs` compares it with the access that the apps declare.

« Licences », in « À propos », shows every free project that the app holds, with the text of its licence. The list, `licences.json`, is
made beside the page as the app is built (`app/ui/licences/collect.ts`): the crates that Cargo puts in the program for that system, with
the code of others that some of them hold, the npm packages that are in the page, and what neither of them lists (`byHand.ts`: the
libraries of Android, those inside sherpa-onnx, the models). The app is not built when one of them comes without its licence. The Wear OS
app has a file of its own, `assets/licences.txt`. The packages of the computer carry the same list for their system, made in the same way:
`third-party-licenses.txt`.

### What a phone does not do

`CoreOptions.device` is `DeviceKind::Phone`: no agent, no local model, no sidecar, no update, no folder of notes on
disk, and no job but the end of the text of a meeting it recorded ([§2](#recorder-inside-the-phone-app-crateskhairan-audio-phone)). `agent_capabilities` answers `agent_features: false`, and `device_sync`
announces the type `phone`. What an AI writes there comes from a linked computer: a
[summary](#summaries-asked-of-a-computer), or the answer to a [question](#questions-asked-of-a-computer).

### Commands

The page has one door to the core, `core_call({ cmd, args })`: a command of §5 with the same arguments and
answer, if it is in `ALLOWED` (`app/mobile/src/commands.rs`); any other is refused before the core sees it.
A failure is `{ message, code }`, `code` being null or one of §5. Events are those of §5, under the same
names. While the app is off the screen, `steno://live` is not said for the levels, the seconds recorded, the room left nor
how far a text is, which change several times a second: the page asks for `live_state` when it is shown again. The others ask the
system for something:

| Command | Arguments | Answer |
|---|---|---|
| `system_language` | `code: string` (`navigator.language`) | nothing: the language of « Comme le système » |
| `set_appearance` | `mode: "system" \| "light" \| "dark"` | nothing: the bars, the keyboard and the system's sheets |
| `text_scale` | none | `number`: the size of the system's text, 1 as the phone was sold |
| `less_transparency` | none | iPhone: `boolean`: « Reduce Transparency » is on, which WebKit does not tell a page |
| `screen_shape` | none | `{ fold, taken, keyboard }` in points of the page: `fold` is `null` or `{ x, y, width, height, half }`, where the screen bends and whether it is half open (flat, an iPhone hides nothing there: its width is 0; half open, the margin iOS keeps on each side is counted); `taken` the parts iOS keeps for its clock and its camera; `keyboard` is up |
| `show_keyboard` | none | nothing: the keyboard again, once the phone is folded in the middle of a word (Android) |
| `share_text` | `title, text: string` | nothing: the share sheet |
| `share_pdf` | `title, html: string` (a page made by the interface, images inside, and its margins on Android) | nothing: the share sheet with a PDF on iPhone, the print screen, which saves as PDF, on Android |
| `open_attached_file` | `id: number` | nothing: the system's viewer, on a copy the core removes |
| `open_url` | `url: string` | nothing; refused unless `https:`, `http:` or `mailto:` |
| `open_app_settings` | none | nothing: the app's page in the system's settings |
| `read_calendar` | `ask: boolean` (true only on the user's tap) | `"granted" \| "denied" \| "unknown"`; the events of the next 14 days go to the core and stay in memory |
| `light_clock` | `on, buttons: boolean` | nothing: the clock and the icons at the top drawn light, over a page that is dark there; `buttons`: Android's own at the bottom too |
| `hide_in_switcher` | `on: boolean` | nothing: what is on screen is left out of the list of open apps |
| `lock_on` | none | Android: `boolean`, whether « Verrouiller Khairan » is on ([lock](#lock-android)) |
| `set_lock` | `on: boolean` | Android: `"on" \| "off" \| "no_code"`, once the system's question is answered, unchanged when it is cancelled; `no_code`: a phone with no code cannot have the lock |
| `share_attached_file` | `id: number` | nothing: the share sheet on an attached file |
| `save_attached_file` | `id: number` | Android: `boolean`, `false` when the user changed their mind |
| `export_counts` | none | `{ notes, meetings, confidential_notes, confidential_meetings }`: what « Exporter mes notes » would write, and what it leaves out unless asked ([below](#phone-export)) |
| `export_write` | `confidential: boolean` | `{ files, notes, meetings }`, or null when cancelled: the archives are written; the event `phone://export` (`{ done, total }`) follows it |
| `export_cancel` | none | nothing: stops it, and nothing of it is left |
| `export_share` | none | nothing: the share sheet on the archives |
| `export_save` | none | Android: `boolean`, the system asks where for each archive; `false` when the user changed their mind |
| `keep_screen_on` | `on: boolean` | nothing: the screen stays on, during a first exchange shown |
| `local_network` | `ask: boolean` (true only as the user links a computer) | `"granted" \| "denied" \| "unknown"`: Android 17 asks, and refused once is `denied`; an iPhone asks by itself at the first connection and never says the answer |
| `start_scan` | none | iPhone: `"granted" \| "denied" \| "unknown"`; the camera shows behind the page, and each QR code seen is sent as the event `phone://code` (its text) |
| `stop_scan` | none | nothing |
| `read_code` | `width: number, pixels: string` (grey levels, base64) | Android: the text of the QR code in a picture of the camera, or `null` |
| `share_log` | none | nothing: the share sheet on the end of the app's log (`khairan.log`, 2 MB at most), without the titles the ids of the meetings are made of, nor what a message quotes; answers without a core too |
| `start_again` | none | nothing, once the core is open: the start done once more after it failed (no room left, a locked phone); fails with why it still is not |
| `microphone`, `notifications` | `ask: boolean` (true only on the user's tap) | `"granted" \| "denied" \| "unknown"` |
| `recording_room` | none | `number \| null`: seconds of sound there is room for |
| `feel` | none | nothing: a light vibration |
| `speech_state` | none | `{ state, done, total, any_network, why, writes }`: what writes the text. `state`: `unsupported` (this phone records no meeting), `missing`, `fetching`, `waiting` (for a network it may use), `retrying` (the server did not answer: Android asks it again later by itself; an iPhone does not say so), `installing`, `failed` (`why`: `network`, `space` or `damaged`), `ready`; `done` and `total` in bytes, of what was still missing when the download started; `writes`: an iPhone whose voices' file did not come writes the text all the same, without telling the voices apart. The event `phone://speech` follows it |
| `speech_fetch`, `speech_cancel` | none | nothing: the download, by the system, which goes on with the app closed and from where it was cut; each file is checked by its sum before it is used |
| `speech_any_network` | `on: boolean` | nothing: not only over Wi-Fi |
| `ask_report` | `meeting: string` | nothing: « Générer dès que possible »: a linked computer writes it with its own AI ([§10](#summaries-asked-of-a-computer)), which says what is refused |
| `ask_question` | `meeting, question: string` (what the user typed, or a suggestion they touched) | [`Request`](#types-typescript): the AI of a linked computer is asked ([§10](#questions-asked-of-a-computer)), which says what is refused. `steno://request` follows it, `get_meeting` has it among the `requests` of its meeting, and `cancel_request` takes it back |
| `agree_to_ai` | `ais:` [`DeviceSyncAi[]`](#types-typescript) | nothing: all the AIs the user lets read what they ask about ([§10](#the-ais-of-a-computer)), said when that changes and each time the page opens; a watch may ask them too ([§12](#a-question-to-the-ai)). None: they take it back, and what was asked and is not done is given up |
| `meeting_seen` | `meeting: string` (or a `DeviceSyncElsewhere.meeting`) | nothing: the screen shows this meeting, or its questions while it is recorded or while a computer has it. What the phone has told of it leaves the list of its notifications ([Outside the app](#outside-the-app)) |
| `ask_elsewhere` | `meeting, question: string` (`meeting`: a `DeviceSyncElsewhere.meeting`) | [`Request`](#types-typescript), as `ask_question`, about a meeting that a linked computer listens to or has ([§10](#what-a-computer-listens-to)): that one alone answers |
| `asked_elsewhere` | `meeting: string` (likewise) | `Request[]`: what was asked about it, the oldest first; those of the meeting itself once it is on the phone; `[]` when nothing was |
| `text_languages` | none | `{ code, ready }[]`: the languages the user may choose for the text of one meeting, and whether the phone has each already. Empty: this phone offers no choice (Android, whose model finds the language by itself) |
| `fetch_text_language` | `language: string` (on the user's tap only) | nothing, once the system has the language: it needs a connection. Refused where there is no choice |
| `asked_reports` | none | `{ meeting_id, computer, state: "waiting" \| "writing" \| "failed" }[]`: the reports asked for from this phone that are not there yet, and the name of the computer each is asked of |
| `fetch_files` | `memo: number, uid?: string` | nothing: the images this note still waits for, or its file `uid` of `list_awaited_files` (§5), come before the others and by any network ([Sync on a phone](#sync-on-a-phone)) |
| `files_any_network` | `on: boolean` | `DeviceSyncStatus` (§5): whether images and files come by any network, or only by one that costs nothing |
| `reminders_on`, `set_reminders` | —, `on: boolean` | `boolean`: a notification a few minutes before a meeting of the phone's calendar, or planned, that is not a call ([reminders](#reminders)); `false` when notifications are refused |
| `take_opened` | none | `{ open, id } \| null`: the notification, the widget, the shortcut or the tile touched last, once; the event `phone://opened` says that there is one. `start`, which records, only comes from the user's watch: asked for by a touch, it opens the app and nothing more, since any app of an Android phone can send what a touch sends |
| `photo_left` | `since: number \| null` (milliseconds) | Android, whose camera is an app of its own: the bytes of the photo it took since then, for a note that opened it and was closed by the system meanwhile; none when there is none. Nothing stays in the folder the photo went through (`Pictures`, in `file_paths.xml`): with `null`, said at each start when no note waits for one, that is all this does |
| `take_shared` | none | `{ notes: number[], show: number \| null, import: boolean, failed: string[] }`: takes what other apps shared ([Shares from other apps](#shares-from-other-apps)): the notes made, the one to show (Android), whether « Importer des notes » was given files (`import_preview` reads them), what was not kept. Nothing while the phone is locked (Android). The event `phone://shared` says that something may wait |
| `watch` | none | `{ watch, meetings, actions, mic, ready, answers, waiting, notes, full, recorded }` ([§12](#12-watches)): `watch` is `{ name, app, near }`, or null when none is paired; `meetings`, `actions` and `mic` are what the user wants on their wrist, `ready` whether a report asked for is announced, on the phone and there, and `answers` whether the answer to a question is; `recorded` is the meetings a watch recorded lately; `full` says that this phone had no room for a sound and has none yet; `waiting` is `{ meeting, left_s, going_on }[]`, the meetings whose sound is not all here; `notes` how many wait for their sound or their text. The event `phone://watch` says that it changed |
| `set_watch` | `choice: { meetings, actions, mic, ready, answers }` | nothing: the watch is told at once if it is beside the phone |
| `without_watch` | `meeting: string` | nothing: no longer waits for what is left on the watch; the text is written from what came |
| `as_touched` | none | nothing: iPhone, the event `astouched` comes back to the page as if the user had touched it, for the keyboard and the camera |
| `import_begin` | none | nothing: « Importer des notes » starts: what an import before had left is deleted |
| `import_add` | `name: string, modified: number` (milliseconds, 0 unknown) | `number`: an empty file of that name (its last part only), in a folder of its own inside the app's temporary folder |
| `import_slice` | `file: number, data: string` (base64, 1 MiB of the file at most as the page sends it) | nothing: written at the end of that file; 1 GiB in all |
| `import_preview` | none | `MemoImportPreview` of the files given ([several files](#note-imports)), `path` and `name` empty, `source` `"files"` |
| `import_run` | `projectId, folderId: number \| null, confidential: boolean` | `MemoImportOutcome \| null` (null: one is already going on); the files are deleted once imported. The event `phone://import` (a number: notes dealt with) follows it |
| `import_cancel` | none | nothing: the import stops before its next note, keeping what is in |
| `import_discard` | none | nothing: deletes the files given |

The page never names a path: `inspect_memo_import` and `import_memos` are refused on a phone. The temporary
folder is in the app's work folder, out of the backups, and is also deleted at the next start.

### Phone export

« Exporter mes notes » (`export/takeout.rs`, #1457) writes `.zip` archives that « Importer des
notes… » reads back, on a computer as on a phone ([Note imports](#note-imports)).

- A note is one `.md` file in the folders of the app, a project being a folder of its own, with the
  front matter `title` (`""` without one), `created`, `updated`, `tags` and, when it is confidential,
  `confidential: true`; a link to another note of the same archive is a relative path. The files its
  text shows are `_khairan-files/<note>/<name>`; a file the text no longer shows is not written.
- A finished meeting (neither planned nor being recorded) is the Markdown of `export_meeting`, in
  « Réunions » / "Meetings"; a confidential one has the front matter `confidential: true`.
- Never an aside, nor anything in the trash. What is confidential only when asked.
- One archive holds 5,000 notes and meetings, 20,000 entries and 240 MB at most, under what the
  import accepts: more makes `khairan-<day>-1.zip`, `-2.zip`…, a link between two of them reading as
  the other note's title.
- The archives are temporary files of the app's data folder, kept out of the backups: deleted when
  cancelled or failed, once saved, at the next export, at the next start of the app and by the
  cleanup, once an hour old.

### Sync on a phone

The sync of [§10](#10-sync-between-the-users-devices), with what a phone changes. Everything goes directly from
one device to the other: there is no server of Khairan's, and no account.

- **Linking**: `device_sync_join` with the code read by the camera or pasted. No address scheme is registered:
  a `khairan://` link opened elsewhere does nothing. A code links the phone to the devices of the one that
  shows it, and leaves those it had.
- **Asleep**: when the app leaves the screen, it says what was just written in the seconds the system gives,
  with what the page saves meanwhile, then closes its connections and stops listening, after a while when a question
  is not answered yet ([below](#a-summary-or-an-answer-that-is-awaited)). A device that failed and was not told all
  is gone to once more before that, whatever its wait. Back on the screen it exchanges at once. A phone that
  sleeps is out of reach for the others, never an error. An app left while it opens, or that iOS starts off the
  screen for a watch, is asleep from the start.
- **First exchange**: cut by a lock, another app or the network, it goes on from the last page received. The
  core then counts what is left; the page keeps the count it had.
- **Images and files** come after the texts, for as long as the app is on the screen (`device_sync/later.rs`). The content of an
  attachment ([§10](#messages)) is only asked of a device that was told all there is here, and what that one wrote meanwhile is
  read every 3 s. Contents come by themselves over the local network, or by a network that costs nothing, and as long as 1 GB is
  left on the phone: those of the notes written last first, those of the trash last. « Images et fichiers en Wi-Fi seulement », on
  at first, is that first condition; the user may turn it off. What they ask for (the images of a note they open, a file they
  touch) comes before the rest, by any network, as long as 200 MB are left. A device that does not have a content is not asked
  for it again for 5 minutes, unless the user asks. The local network is known by both ends of the connection, which are on it: the
  address of the computer is not enough, since a VPN leads to it from anywhere. Another network costs when Android says it is
  metered, or iOS says it is expensive or in Low Data Mode; one the system says nothing of within 2 s does too. All of this is
  about what the phone receives: what is attached there leaves at once, by any network. The other devices are told nothing of it,
  and a computer takes everything as it comes.
- **Identity**: the app gives the core the phone's name and an id of this installation that no backup and no
  move to another phone takes.
- **Addresses given to the others**: the Wi-Fi's, Tailscale's, and those of a connection the phone shares;
  never the mobile network's.
- **Out of reach** is said once a device asked did not answer, without waiting for the core to change its `state`: after
  « Synchroniser maintenant », and, where questions are put, of a computer that is `silent`.
- The online space (`device_sync_spaces`, `device_sync_set_space`) is not offered on a phone.

### Outside the app

- The Dynamic Island and the lock screen (iPhone), the notification of the recording (Android) show the time and « Marquer »,
  « Pause » or « Reprendre », « Arrêter », which go through the same commands as the page. Nothing else starts, resumes or stops a
  recording. The iPhone shows the real level too, given again every 5 s. Android does not: its notification is drawn again only
  for other words, or when its clock, which the system runs, is more than 1.5 s away from the time recorded.
- A confidential meeting is « Réunion confidentielle » there, from the second it is made so.
- Android: every notification that says something is private, with a public version for a locked screen where the user hides
  what is sensitive: `locked` in `Outside`, `Notice` and `Reminder`, chosen in Rust, which holds no name and no place
  (« Enregistrement en cours » with its clock and its buttons, « Réunion dans 10 min », « Compte rendu prêt »,
  « Réponse prête »). A notification whose words hold no name says them there too.
- Android: swiped out of the recent apps, the app goes on without a screen while it records or writes a text. A page the
  system ends alone ends nothing else: it is made again once the app is seen.
- Android ends the app while it records (its memory, its battery, an update, the phone going off): « Enregistrement arrêté à
  10:42 » is told as soon as anything of Khairan runs again, seconds later as a rule. The words are kept beforehand
  (`Outside.ended`), and a touch opens the meeting, which offers to resume. The service only comes back to say it: it never
  opens the microphone.
- Notifications: a recording paused or stopped by something else than the user, a report asked for from this phone, the answer
  to a question put from it, the reminders. None shows what was said, nor an answer.
- « Réponse prête », or « Question restée sans réponse », says which question it was, and opens it. It makes no sound, since a
  meeting may be recorded: on Android it has a channel of its own, « Réponses à vos questions », with one short vibration. It is
  not told while Khairan is on the screen, which shows the answer, nor about a meeting that is confidential by then. What
  `take_opened` then says of it is `answer:<question>:<meeting>`, or `answer:<question>:there:<uid>` about a meeting that
  [a computer has](#what-a-computer-listens-to) and that is not here.
- iPhone: when an answer comes during a recording while another app is on the screen, the Dynamic Island opens on it for the few
  seconds iOS gives it (about 6): the question, the beginning of the answer (240 characters at most), when what it rests on was said
  and by whom, beside the time recorded. A touch opens the question, and the notification is only left in the list, without a
  banner. A locked phone, the wrist and an iPhone without an island say « Réponse prête » and nothing else of it. With the screen
  shared or filmed, there is only the notification, and so it is for a question left unanswered. A pause, a stop or a meeting made
  confidential takes the answer off the island at once.
- What was told of a meeting leaves the list of notifications once the app shows that meeting (its questions, while it is
  recorded or while a computer has it), once the wrist has shown the answer, and once the meeting is confidential, here or on the
  computer that has it. The reminders are not concerned.
- A call or another app takes the microphone: « Enregistrement en pause » is told without a sound. The end of a call is told once, with a
  sound: « L’appel est terminé », « Reprendre l’enregistrement ? ». Nothing resumes by itself. iOS promises neither to tell the app of that end
  nor to leave it running until then: what is shown during the pause stays true after it (« Un appel a pris le micro »), and a
  notification with a sound is left with iOS for 5 minutes later, « Enregistrement toujours en pause », taken back when the recording goes on.
- « Reprendre », touched there, is also heard when it is what starts the app, which iOS may have ended during the pause: the meeting
  goes on, however long the pause was. When iOS refuses the microphone, or nothing is left to resume, a notification with a sound says to
  open Khairan.

### Reminders

- The meetings of the next 14 days, chosen by `khairan_core::outside` as for the widgets, the 60 soonest (an iPhone keeps 64
  notifications to come). They are chosen again when the meetings, the settings or the calendar change.
- iPhone: left with the system 5 minutes before each one, which keeps them through a restart. A calendar that changes while the
  app is closed is read at the next background refresh, whose hour iOS decides.
- Android: kept on the disk, with an alarm set again after a restart, an update or a change of clock. A job reads the calendar
  again when it changes and, app closed, so does the alarm before it says anything.
- Android, the alarm is `setAndAllowWhileIdle`: no permission but that of notifications, and no exact time. It is asked early
  enough that the window Android may use ends 5 minutes before the meeting, then again closer, and the reminder shows between 15
  and 5 minutes before, with the minutes left. Battery saver and what some makers add may still hold it back, and « Forcer
  l’arrêt » removes it until the app is opened.

### A summary or an answer that is awaited

- The answer to a question may be a moment away: the app left before it comes stays awake for it, 5 minutes at most while it
  records, else 12 s on an iPhone and 90 s on Android, where a job (`CalendarJob`, expedited when the system has one to give)
  keeps the app running. After that the computer goes on without the phone, and what follows brings the answer back.
- While a summary or an answer asked for from this phone is neither there nor given up on, the system gives the app a moment off
  the screen: the computer is looked at for 18 seconds at most (90 on Android while an answer is being written), the notes and
  widgets are brought up to date with it, and « Compte rendu prêt » or « Réponse prête » is told. Nothing is looked at when
  nothing is awaited.
- iPhone: the background refresh of the calendar, asked for after 15 minutes instead of an hour. iOS decides when it really
  runs, if at all.
- Android: a job every 15 minutes at most, only with a network; Android spaces it out for an app that is seldom opened. With the
  app closed, the core is opened for the sync only, with no job and no listening.
- Out of reach, the computer is looked at again next time: nothing is lost.

### Lock (Android)

Off by default. A door, not an encryption. An iPhone has none of Khairan's: iOS locks any app, and the settings say how.

- The question is the system's (`BiometricPrompt`: a face, a fingerprint or the phone's code; Android 10 shows its own screen for
  the code). Khairan keeps the switch and nothing else. It is asked to switch the lock on and off, when the app starts (also
  swiped away, then opened again), and when it comes back after more than one minute out of sight.
- Until it is answered, a view of the system's own stands above the page: nothing of the app is seen, touched, typed in, read
  aloud, captured or given to an assistant (`FLAG_SECURE`). Cancelled, it keeps one button, « Déverrouiller »; « back » leaves the app.
- A notification or a widget touched waits behind the question, then opens what it says.
- With the lock on, the app is never drawn in the list of open apps (before Android 13 it cannot be captured either), and the
  notifications and the widgets hold no title and no text of a meeting or of a note, locked phone or not: a notification says its
  words for a locked screen (`locked`) and no body; the widgets say « Réunion » and « Note » with the hours, and how many actions
  are open. The switch turned on redraws what is already shown.
- Nothing waits for the question otherwise: the recording and its buttons on the notification, the widget and the watch, the text
  being written and the sync go on.
- On a phone whose code was since removed, there is nothing to ask: the app opens.

### Shortcuts and the tile

Two doors from outside the app, which open a page and start nothing: no recording, no microphone.

- iPhone: the app's two shortcuts for Siri and the Shortcuts app (`gen/apple/Sources/Shortcuts.swift`, in the app's target
  only): « Enregistrer une réunion » (`before`) and « Nouvelle note » (`new`). The two controls of Control Center open the same
  pages; iOS lets the user put them on the lock screen and on the Action button.
- Android: a tile of the Quick Settings (`RecordTile.kt`), « Enregistrer une réunion » (`before`), always inactive. Its service
  is bound by the system only and reads nothing. On a locked phone, the system asks to unlock before it starts the app.

### Widgets

A widget starts nothing by itself: it opens the app where it says, ticks an action, or stops a recording. It never opens the
database. The app writes what it shows in `glance.json` (version 1), in the folder shared with its own extension on an iPhone
(`group.app.khairan.mobile`), in `files/widgets/` on Android; protected as the database is, and left out of the backups.

- What may be there is chosen in one place, `khairan_core::outside`: the meetings and the calendar's events of the next 7 days, the
  20 first open actions with how many are open and due each day, the 6 last notes (title and first words). Of a confidential meeting, only its
  hour, under « Réunion confidentielle », and as an address its hour too (its id is made from its title); of a confidential note or project, and of the
  actions of either, nothing, not even in a count.
- The file also has the words, in the app's language, and its theme: a widget follows the app's settings, not the phone's.
- It is written again when something in it changes, at most every 3 seconds; at once when something has to go (made confidential, deleted) and
  when a recording starts, pauses or stops. The widgets that show a changed part are drawn again, no other.
- What time changes (« Dans 25 minutes », « Demain », late, a recording without news of the app for 12 minutes) is worked out by the
  widget from the hours in the file. The rules are the same on both systems: `app/mobile/widget-cases.json`, played by the tests of each.
- **A tick** is a file of its own, `ticks/<id of the action>` (`done <seconds since 1970>` or `open <…>`), that the app takes in when it runs or starts; the core stays
  the only writer. The line stays 5 minutes, struck through, or until the app starts, and a second touch takes it back.
- Android, with the app closed: `plans.json` has the meetings of the database, and the phone's calendar is read by the widgets' own
  receiver, with the permission the user gave.

The attached files come from `stenofile://localhost/<id>` (`http://stenofile.localhost/<id>` on Android; with `?paper`
for a note shared as a PDF), and the kept sound of a meeting from `stenoaudio://localhost/<meeting id>` (same form on
Android, with ranges), with the rules of the desktop app. The native side tells the page that the text size changed while it is open
with a `textsizechange` event on `window`, that « Reduce Transparency » did with `transparencychange` (iPhone), and that the
shape of the screen did with `shapechange`. Neither web view knows the fold by itself (WKWebView of iOS 27.2, Android WebView 145).
Android's back, its button or its gesture, is the event `systemback`, which the page cancels when it had something to leave: otherwise
the app goes behind the home screen, and stays open.

Which pages are open, and how far down they are, is noted as the app goes out of sight, for the hour that follows (`comeBack.svelte.ts`):
in the page's own storage on an iPhone, and through `window.khairanLeft` on Android (`read()`, `keep(text)`; `Left.kt`), where the phone
may end the app half a second later: what is given to `keep` is on the disk when it returns.

On Android the page lies under the system's bars, and reads what they cover (`env(safe-area-inset-…)`) and what the keyboard leaves
(`visualViewport`). Its engine, Android System WebView, says both in every case from its version 144, and never on Android 10: there the
native side puts the page between the bars and above the keyboard, and the page takes the keyboard for a smaller screen (`Engine.kt`,
`Page.kt`). The page is made for the version 111 or later (`vite.mobile.config.ts`): with an older one, each time the app starts, it names the
component to update and opens its page in the phone's store.

## 12. Watches

Two small apps of their own, in development: SwiftUI on an Apple Watch (`app/mobile/watch/apple`), Compose on Wear OS
(`app/mobile/watch/wear`). A watch has no core, no database, no account and no network: it shows what the phone chose for it,
says what was touched, and records with its own microphone. It only ever talks to the phone it is paired with, and only while
that phone is beside it: nothing goes through a server. One thing is left with the system to be handed over later, on Apple's side only,
where it goes from one device to the other (`updateApplicationContext`), so that a watch face is right before the app is opened: `rev`, `live`
(`paused`, `recorded`, `since`) and `next` (`start`, `end`, `title`): one meeting, the next one of the seven days the watch is given, however
far, so that the face is right on Monday of what was left on Friday. Nothing of a confidential meeting is in it, not even that there is one.
It is replaced when that meeting moves, is deleted or becomes confidential, and emptied when the recording ends and nothing else comes in
those seven days, and when the user takes the meetings off their wrist.

### What is said

JSON, version 1 (`v`), one question and one answer. The watch asks; a question may come twice, or late. `app` is the version of the
app that speaks: the two may differ, and a field that is not known is left alone. What the phone does not know is answered
`{ v, app, unknown: true }`; what cannot be read has no answer.

| `ask` | With | Answer |
|---|---|---|
| `hello` | none | `state`: what the watch shows |
| `head` | `head`: where a recording is | `told`: what the phone has of it |
| `do` | `id`, `do` and what it needs | `done`, and `state`, but for what is done with the app closed |
| another one | | `unknown` |

`state`, also sent by the phone when it changes: `rev` (milliseconds; an older one is left alone), `lang`, `mic` (the watch may use its own
microphone), `warn` (« Prévenez les personnes présentes »), `live` (the phone's own recording: `key`, `title`, `secret`, `paused`, `aside`,
`interrupted`, `recorded`, `since`; or null), `meetings` (`key`, `start`, `end`, `title`, `place`, `call`; null when the user does not want
them on their wrist), `until`, `calendar`, `actions` (`id`, `text`, `due`; or null), `open` (how many), `report` (`title`, `minutes`, `project`,
`brief`, `actions`; or null), `secret` (the recordings of the watch whose meeting is confidential), `ask` and `asked` (below). The core
chooses it (`Core::for_wrist`), by the rules of the widgets: nothing confidential, not even its title; `live.key` is null then.

`do`, a closed list, each done by the code of the phone's own button, once for an `id`: `mark` (`at`, the time of day it was touched),
`pause`, `resume`, `stop`, `aside` (`on`), `tick` (`action`, `done`, `at`), `start` (`key` or null: records with the phone's microphone if
Khairan is on its screen, otherwise a notification asks to touch it and `done` is false), `forget` (takes that notification back), `ask`
(`what`, `key`) and `read` (`question`), below. With the app closed, on Android, only a `tick` is taken in, and `live` is null: only the
app records, and it may have been ended in the middle of a meeting.

`head`: `id` (a UUID of the watch), `kind` (`meeting`, `note` or `question`), `rev` (higher at each change; an older one says
nothing), `key` (the meeting, as the phone named it, or null; a question is always about one), `stretches` (from an opening of the
microphone to a pause: `day`, RFC 3339; `piece`, its first one; `skip`, samples to leave out at the beginning; `samples`, null while
it goes on), `marks` (seconds of the recording), `asides` (`[from, to]`, `to` null while it goes on), `seconds`, `pieces` (how many
are finished), `lost` (those the watch can no longer give), `over`, `why` (`user`, `battery`, `space`, `killed`; another one, of a
later watch, refuses nothing). `stretches` may be empty only for a recording that is `over` with no `pieces`: nothing was heard (a
note stopped at once). Its answer is `all`, so the watch forgets it, and the phone keeps nothing of it; watches of every version say
it this way.

`told`: `id`, `have` (the pieces on the phone's disk), `all` (nothing is missing: the watch forgets the recording), `secret` (the
meeting is confidential: the watch keeps its time and nothing else), `full` (no room left on the phone).

### A question to the AI

About the meeting that the **phone** records, while it does. A linked computer answers it as one put on the phone
(§10, « Questions asked of a computer »), and by the same rules.

- `ask`: `by` (the name of the computer that will answer), `near` (it is within reach, as far as the phone knows: the question
  goes at once), `agreed` (the user was told on the phone of each AI that may read it, and
  [agreed](#the-ais-of-a-computer); false again once they take it back, or once a computer has another one). Null,
  and nothing is offered: no recording, a confidential one, nobody to answer, or the meetings are kept off the wrist. While
  `agreed` is false the watch says to put one on the phone first, and the phone puts none that comes from a watch, whatever it
  says.
- `do: ask` puts one that the watch proposes: `what` is `five` (« Résume les 5 dernières minutes. ») or `open` (« Qu’est-ce qui
  reste à trancher ? »), and `key` the meeting, that of `live`. It is put now or not at all: it is about what was just said.
- One said to the watch is a recording of the kind `question`, a minute at most. **Nothing of it leaves the watch before its
  user touches « Envoyer »**, not even its `head`: another page, a meeting that becomes confidential or an app stopped meanwhile
  erases it. The phone writes its text in the language of the meeting, then erases the sound; it is dated of when it was said.
  The phone being away, it leaves later.
- A question keeps the name the watch gave it (`id`), from the wrist to the computer: put twice, it is still one.
- The phone may be in a pocket, where its app goes to no computer by itself. A question from the wrist opens the sync at once, for as
  long as the app waits for an answer (§11, « A summary or an answer that is awaited »). When no computer was there, it leaves in the
  next moment off the screen that the system gives, when the app is opened, or when the user looks at their watch while the phone
  records (`hello`: 18 seconds at most, 90 on Android while the answer is being written). Meanwhile `near` holds a computer to be
  there, until a question waits for it in vain.
- `asked`: the last three put from the wrist in the last 24 hours, the last one first; empty when the meetings are kept off the
  wrist: `id`, `key`, `text` (null until it is written), `state` (`writes`: the phone writes its text; `nothing` was heard;
  `waits` for the computer; `runs`; `done`; `none`: it stays without an answer), `answer` (at most 480 characters and without
  its marks, or why there is none, 240), `more` (the phone has more of it), `at` (the second of the meeting it rests on), `who`
  (who spoke then, when that is known). One that was given up, or whose meeting became confidential or was deleted, is no longer
  in it, and its page closes on the wrist.
- `do: read` says that the watch showed the answer to `question`, or why there is none. Of a question that came from the wrist,
  while the phone records, the phone's own « Réponse prête » waits two seconds for it, and is taken back when it comes later.
  With the wrist down, no answer is drawn: only the minutes of a recording.

### Between versions

The two apps are updated apart, on Android always, on Apple's side for a while after each update. Each reads what any other version
from 2.0.0 on says, both ways.

- Neither `v`, nor what a member is called, nor what it may be ever changes. What is new takes a member, an `ask` or a `do` of its own.
  A member that came later may be missing; a word may be one that is not known (`why`, `interrupted`, `lang`, `calendar`): it is shown as
  the nearest thing, or left alone.
- What the phone does not know (an `ask`, a `do`, a `kind` of recording, another `v`) is answered `unknown`: the watch no longer says that
  ask, keeps that sound until the phone is updated, and goes on with the rest. So a later watch that offers something new looks first
  in `state` for the member that came with it, and otherwise asks the user to update Khairan on the phone.
- `fixtures/wrist/said.json` has an example of all that the two apps of this version say, and of what the watch keeps of a recording. The one
  of each released version is kept with its data folder (`fixtures/data-folders/<tag>/wrist.json`) and never written again. The tests of
  the phone (`app/mobile/src/wrist.rs`) and of both watches (`WatchTest.kt`, `WatchTests.swift`) read them all.

### The sound

- AAC-LC, one channel, 16 kHz, 32 kbit/s: 14 MB an hour. Whole ADTS frames of 1,024 samples, in pieces of 938 frames (one
  minute), made by one encoder from an opening of the microphone to a pause: pieces read one after the other give the sound back to the
  sample. A piece lost for good is a silence of its length.
- A piece is a file sent with `{ v, id, n, bytes, sum }`. The phone checks it, writes it to its disk, and has it in `have` from then on; **only
  then does the watch erase it**. The same piece twice counts once.
- On the watch, the files are left out of the backups and cannot be read before it is unlocked once. An app stopped in the
  middle keeps all but its last frames, in pause if it comes back within ten minutes; it never records again by itself.
- On the phone they wait in `wrist/<id>/`, taken in even when the app is closed on Android. The core makes the meeting from the first
  word (`Core::take_in_wrist`), with the title of the one it was started from; one that is already recorded makes a second one. Its text
  is written once everything is here, or when the user no longer wants to wait. The recording is then one of the phone like any other.
- The phone takes 200 recordings under way at once. Of one that is over only the name stays, so that said again it is not a new one: for
  60 days, and 1,000 names at most (the oldest are forgotten first, when the app is open). They do not count among the 200.

### Faces, tiles and the stack

- They show the next meeting, how many actions are left, « En cours » or « En pause » while the watch itself records, and two shortcuts
  (record, note). A touch opens a page: none of them opens the microphone, not even the shortcut to record. Actions are ticked in the
  app, not there. Nothing of a confidential meeting is shown, not even that there is one.
- The next meeting is announced from 24 hours before it: until then the face says that nothing is planned. A face is given what
  comes one after the other, with the watch app closed, and asks for more after the last one: `.atEnd` on the Apple Watch, a tile's
  freshness on Wear OS, and every hour for a Wear OS complication.
- Apple: the app writes one file, `face.json`, in the App Group (`group.app.khairan.mobile`), and its widgets read nothing else: `lang`, `mic`,
  `meetings` (null: not wanted on the wrist), `actions`, `open`, `recording` (`title`, `paused`, `recorded`, `since`). A file that is absent
  or cannot be read is an empty one. Wear OS: the tiles are in the app and read its state.
- On its page, an action that was ticked stays until the page is left, to be read and taken back, though the phone no longer gives it.
- The reminder of a meeting (§11) is the phone's own notification, shown on the wrist by the system. Its button « Enregistrer », on
  Apple's side, opens the page before recording on the device that was touched.

---

## 13. Company server

The API between the app and a Khairan server that a company hosts (D-009); the server is another program, in
`khairan-app/khairan-server`, written to this section. The app does not call it yet (#1042 to #1044), so the sentences
elsewhere saying that nothing is sent stay true until it does.

### Rules

- The app talks to the server **only from the work space**. With no work space, or the personal one open, it makes no request.
- **Nothing is sent without the user pressing for it.** The periodic fetch only reads what the user subscribed to; it
  never shares, updates or withdraws.
- Never a confidential meeting or project, never an aside, **never audio**. The transcript only when ticked (unticked by
  default), and never when the server forbids it.
- The app talks to the **configured address** and to the sign-in service that it announces, which is at that address. The
  company's identity provider is reached by the browser only. Nobody else.
- **HTTPS only**, certificates always checked against the system's trust store, through the system's HTTPS proxy when
  there is one. A debug build and the tests also accept `http://127.0.0.1` and `http://[::1]`; a release build does not.
- The configured address is an origin, `https://host[:port]`, without path, query or user name.
- **One server at a time** on a computer (D-034): to connect to another, the user signs out of the first. `server_id`, not the
  address, says which server it is: one that moved to another address keeps its copies.

### Finding the server and signing in

`GET /api/v1/server`, without a token:

```json
{ "server_id": "6b1f0c9e-2f4a-4c55-9a51-0a9d7e3b4c21", "name": "Orbis", "server_version": "0.1.0", "api_versions": [1],
  "sign_in": { "authorization_endpoint": "https://khairan.orbis.example/oauth/authorize",
               "token_endpoint": "https://khairan.orbis.example/oauth/token",
               "revocation_endpoint": "https://khairan.orbis.example/oauth/revoke" },
  "policy": { "transcripts_allowed": true, "min_sync_interval_s": 1800, "max_file_bytes": 33554432 } }
```

`server_id` is a UUID made with the server's database and kept in it: an emptied or reinstalled server has another one.
The three endpoints must be on the configured origin, or the app refuses the server. `/server` holds no personal data.
Before the browser opens, the app shows the host it is about to open: a false server can serve a page that looks like the
company's own sign-in.

Sign-in is OAuth for native apps (RFC 8252): the authorization code flow with PKCE (`S256`) and `state`, in the system
browser, never a webview. The app listens on `http://127.0.0.1:<random port>/callback` for one answer, 5 minutes at most.
It is the public client `khairan-app`, without secret.

- `GET {authorization_endpoint}?response_type=code&client_id=khairan-app&redirect_uri=…&state=…&code_challenge=…&code_challenge_method=S256`.
- Before the app gets its code, **the server's page asks the person** to let Khairan on this computer sign in: a sign-in
  open at the identity provider is not enough. The answer comes to the loopback address with the `state`: `code`, or
  `error=access_denied` when the person refuses or their account may not sign in, or `error=temporarily_unavailable` when
  the identity provider cannot be reached or the person signed in too often (the app says to try again in a few minutes).
  A double click may bring the same answer twice: the app takes the first.
- `POST {token_endpoint}` (form): `grant_type=authorization_code`, `code`, `redirect_uri`, `client_id`, `code_verifier`,
  `device_name` (« Khairan (macOS) », « Khairan (Linux) »: never the computer's name). Answer: `{ "access_token": "…",
  "token_type": "Bearer", "expires_in": 900, "refresh_token": "…", "device_id": "<UUID>" }`.
- Tokens are the server's own opaque strings (visible ASCII, 4,096 characters at most), **one pair per device**, sent as
  `Authorization: Bearer <access_token>`. The identity provider's tokens never leave the server.
- They are kept in the **system's keychain only**: never in the database, a file, a log, an export or a backup. Without a
  keychain, the app cannot sign in.
- `grant_type=refresh_token` gives a new pair: the refresh token **rotates**, and a reused one revokes the device. The app
  refreshes one request at a time and stores the new token before using the access token. A refresh token has a maximum
  lifetime, set by the server, after which the person signs in again.
- A refresh **refused** (`400` `invalid_grant`): the app forgets both tokens, stops syncing and asks to sign in again.
  Nothing is deleted (expired, reused or revoked token, device signed out). Any other failure (network, `429`, `5xx`)
  keeps the token for later.
- **A closed account** is the one refusal that deletes, said in full (`400`):
  `{ "error": "invalid_grant", "account": "closed", "server_id": "…", "person_id": "…" }`. When both ids are those the
  app signed in to, it deletes their copies as a manifest with `projects: []` would (Sync), forgets the tokens and tells
  the user the account is closed. Otherwise it is a plain `invalid_grant`. The server answers it, once it knows the
  account is closed (provisioning or an administrator), to every refresh token it issued to that person, expired or
  revoked ones included.
- A request answered `401` is sent again once, after a refresh.
- **Sign-out**: `POST {revocation_endpoint}` with the refresh token (RFC 7009), then both tokens are removed from the
  keychain, whether or not the server answered. The copies already fetched stay.

The token endpoint's errors have OAuth's shape (RFC 6749), not the one below.

### Endpoints

Everything is under `/api/v1`, over HTTPS. Bodies are JSON in UTF-8 unless said; times are RFC 3339 in UTC; ids are UUIDs;
an `etag` is `sha256:` and the 64 lowercase hex digits of the file's SHA-256, quoted in the `ETag` header. Every endpoint
but `/server` takes a token (`401` without a valid one). A project or a meeting the person may not read answers
`404 not_found`, as one that does not exist.

Roles, per project: `reader` reads and subscribes, `contributor` also shares, `owner` also manages the rights (on the
server), may remove any entry of the project (D-033), and takes over what people who left had shared (their account is
closed, D-028). An administrator reads a project only as a member. A role the app does not know is `reader`.

**An archived project** (D-033) is read, subscribed to and synced as before, but takes nothing new: no share, no update, no
entry moved into it (`archived`). Entries can still be withdrawn or moved out. Its owners archive, reopen and delete it on
the server's own pages, not through this API.

**An entry** is a meeting as one person shared it. The server gives it an `id` of its own, `{entry}` below: the
`share_id` is written in the file, so whoever holds the file has it, and it says neither who recorded the meeting nor
who may change what was shared. An entry belongs to the person who shared it (the « author » of D-009 and D-028): the
one of the token, never one named in the file. **Several people may share the same `share_id`**: each has their own
entry, and nobody can replace another's. An owner of the project may remove one, never change it.

| Method and path | Who | Request | Answer | Errors |
|---|---|---|---|---|
| `GET /server` | anyone | | `200`, above | |
| `GET /me` | signed in | | `200` `Me` | |
| `GET /projects` | signed in | | `200` `{ projects: [Project] }`, those the person is a member of | |
| `POST /projects` | as the company sets it | `{ name }`, 1 to 120 characters, kept on one line: a line break becomes a space | `201` `Project`, the caller its `owner` | `forbidden`, `invalid_request` |
| `PUT /projects/{id}/file` | contributor; the template, an owner | a project `.khairan` file | `200` `{ template: "taken" \| "kept", meetings: [Shared] }` | upload errors |
| `GET /projects/{id}/file` | reader | `If-None-Match` | `200` a project file with `meetings: []`, `ETag`; `304` | `not_found` |
| `PUT /projects/{id}/meetings/{share_id}` | contributor | a meeting `.khairan` file of that `share_id`; `If-Match: *` to replace only | `200` `Shared`: the caller's own entry, created or replaced | upload errors, `not_shared` |
| `GET /meetings/{entry}/file` | reader | `If-None-Match` | `200` the stored file, `ETag`; `304` | `not_found` |
| `PUT /meetings/{entry}/file` | an owner, once who shared it has left | a meeting `.khairan` file of the entry's `share_id` | `200` `Shared` | upload errors, `not_yours` |
| `DELETE /meetings/{entry}` | who shared it; an owner | | `204`, file and index deleted at once | `not_found`, `not_yours` |
| `POST /meetings/{entry}/move` | who shared it, or an owner once they have left; contributor of the target | `{ project_id }` | `204`, also when already there | `not_found`, `forbidden`, `not_yours`, `limit_reached`, `excluded_title`, `archived` |
| `PUT` / `DELETE /subscriptions/{project_id}` | reader | | `204`, also when already so | `not_found`, `limit_reached` |
| `GET /sync` | signed in | `If-None-Match` | `200` the manifest, `ETag`; `304` | `rate_limited`, `limit_reached` (Sync) |
| `GET /team-settings?format=1` | signed in | `If-None-Match` | `200` TOML, `ETag`; `304` | `not_found` (none), `unsupported_format` |

`Me`, with `server_role` `member` or `admin`:

```json
{ "id": "1c7e…", "name": "Léa Martin", "server_role": "member", "can_create_projects": true,
  "groups": [{ "id": "90ab…", "name": "Équipe Tamarin" }],
  "devices": [{ "id": "4d21…", "name": "Khairan (macOS)", "created_at": "2026-12-01T08:00:00Z",
                "last_seen_at": "2026-12-10T09:31:00Z", "current": true }] }
```

`Project` is `{ "id": "b5d7…", "name": "Tamarin API",
"role": "contributor", "subscribed": false, "archived": false }`. `Shared` is `{ "id": "e2b0…", "share_id": "0f3a…",
"status": "created" | "updated" | "unchanged", "etag": "sha256:…", "same_as": ["7c21…"] }`. `same_as`: the other entries of the same meeting,
whoever recorded or shared them, by their `id`, and only those the caller may read. Two entries of one project with
the same `share_id` are always the same meeting.

### Sharing

The file is the [`.khairan` file](#khairan-files) as the app writes it: a zip, `format` `"steno"`, `version` 1,
`Content-Type: application/x-khairan`, **never password-protected**, never an archive (`.zip`) nor an extract. It holds
`manifest.json`, `project.json` for a project file, and the listed `meetings/<share_id>.json`, nothing else. It is at most
32 MB and `max_file_bytes`.

- The export's own refusals apply first: a confidential, planned or live meeting and a confidential project are not sent.
- A project file sent leaves out the copies fetched from a server, and a meeting sent what was merged from such a copy:
  it is someone else's. A copy is sent only by a project owner, alone, to its own entry, once who shared it has left. A
  meeting received as a file by other means is sent as one's own: the entry says « shared by » its sender, and the
  interface never calls them its author.
- A person has **one entry per `share_id`**, in one project. Sharing it again replaces the file (**only the current
  version is kept**), with a later `exported_at`. The same bytes are `unchanged`. In another project: `conflict`; move it.
- `exported_at` is read from the computer's clock. The server refuses one more than 5 minutes after its own
  (`clock_ahead`; a file opened by hand has 24 hours, §5): kept, it would make every later correction `outdated`. The user
  reads that this computer's clock is wrong. What the server itself shows or sorts by date uses its own clock.
- Once who shared it has left, a project owner updates, withdraws and moves an entry as they would. `shared_by` still
  names them, unless the company had the name erased (`null`, Sync); anyone else gets `not_yours`. Before that, an owner may only
  remove it: every copy goes at the next sync, and who shared it keeps their own meeting (D-033).
- **What an owner removed does not come back unseen.** To update an entry it knows of, the app sends `If-Match: *`: with
  no such entry on the server any more, the answer is `412 not_shared` and nothing is stored. The user then reads that the
  meeting is no longer in the project, removed by one of its owners or withdrawn by themselves from another computer or on
  the server's pages (D-035), and only their press shares it again, without the header. A project file has no such check:
  a meeting that it brings back is `created` in the answer, and the app says so.
- A move keeps the entry: its `id`, its file, its `etag` and who shared it. Nothing is uploaded, and no copy is lost on
  the way.
- **After the share, the app offers and never acts alone** (D-034). On its author's computer, a shared meeting that
  changed is offered for an update, one moved to another project for a move, one deleted for a withdrawal. One that
  becomes confidential is no longer updated: the app says that what was shared stays readable, and offers to
  withdraw it. Without an answer, nothing is sent.
- **Said when sharing** (D-034): every member of the project may read the meeting, and so may the AI agent that each
  of them chose.
- The file sent leaves out which AI wrote the summary: `summary.provider` and `summary.model` are `null` (D-034). A
  file exported by hand keeps them.
- A project file updates each of its meetings as if sent one by one. It is taken whole or refused whole, and a refused
  file is not stored, not even in part.
- **The template is the owners'.** Its base context goes to the AI of everybody who subscribes, so only an owner's project
  file sets or replaces the project's template. From a contributor, the meetings are shared and the template is left
  aside: the answer says `"template": "kept"`, and the app tells the user. `"template": "taken"` otherwise.
- **Only the computer that holds a meeting updates it.** On another computer of the same person, what they shared
  comes as a copy like anybody's, which the app shows as shared from another of their computers, and never sends.
- The server reads the file with the app's limits (§5, Reading), takes who shares from the token and never from
  `sender`, and refuses what it can recognise of the rules above (upload errors).

Upload errors: `forbidden`, `not_found`, `conflict`, `outdated`, `limit_reached` (2,000 entries in a
project), `storage_full`, `archived`, `too_large`, `invalid_file`, `unsupported_format`, `protected_file`, `confidential` (a confidential
template), `excluded_title`, `transcript_forbidden`, `clock_ahead`.

**No room left** (D-035): a company may limit how much a project, a person and the whole server hold. A file that would
pass a limit is refused with `storage_full`, and nothing is stored. The error says which one in `limit`: `"project"`,
`"person"` or `"server"`, the last also when the server's disk is nearly full. The app says it in those terms, and what
can be done: withdraw meetings from the project, or some of one's own; for the server, ask whoever runs it. A `limit` it
does not know is said as the server's. An update no larger than the file it replaces passes no limit; a disk that is nearly full
refuses any file.

### Sync

```json
{ "server_id": "6b1f0c9e-2f4a-4c55-9a51-0a9d7e3b4c21", "person_id": "1c7e…",
  "projects": [
    { "id": "b5d7…", "name": "Tamarin API", "role": "reader", "template_etag": "sha256:…",
      "meetings": [
        { "id": "e2b0…", "share_id": "0f3a…", "etag": "sha256:…", "exported_at": "2026-12-10T09:30:00Z",
          "shared_by": "Léa Martin", "sharer_left": false, "transcript": false, "same_as": [] } ] } ],
  "team_settings_etag": "sha256:…", "min_interval_s": 1800 }
```

The manifest lists **every entry of every project the person subscribed to and may read now**. `template_etag` is
`null` for a project that never got a project file, `team_settings_etag` when there are no team settings.
`sharer_left` says that the account of who shared it is closed: an owner may take the entry over (Sharing).
`shared_by` is `null` when the company had the name of somebody who left erased: the app writes « ancien membre » /
"former member", in its own language.

**When.** While the work space is open, every N seconds, N being the larger of the manifest's `min_interval_s` and the
policy's `min_sync_interval_s`, held between 1,800 and 86,400; and on the sync button, **once a minute at most**. The
server answers `429 rate_limited` with `Retry-After` (seconds) to a device asking more than once a minute; the app
waits that long (60 s to 86,400 s) before any request, button included. `If-None-Match` answers `304`: nothing to do.
The app keeps the manifest's `ETag` only once everything it asked for is done; otherwise it asks without it.

**Too much for one person** (D-035). A project grows after somebody subscribed to it, so the projects of one person may come
to hold more than a manifest may (Limits). The server then answers `409 limit_reached` and no manifest: **nothing is
fetched and nothing is deleted**. The user reads that they follow more meetings than Khairan can receive, and that they have to
unsubscribe from some projects, which the app lets them do from there: `GET /projects` and `DELETE /subscriptions/{project_id}`
answer as before. The app goes on asking at the usual interval, so the sync comes back by itself, and the copies of what was
withdrawn or removed meanwhile are deleted then.

**Complete and valid.** A `200` answer read to its end, within the limits, every required field with its type, no
project or entry `id` twice, the `server_id` and `person_id` the app signed in to. One entry at fault refuses the whole
manifest. **Only a complete and valid manifest, or the closed account answer above, deletes anything**: an error, a
timeout, a cut or refused answer, any other refused sign-in or a `304` never does.

**A copy** is a meeting that the sync created here, kept with the `server_id`, the `person_id` and the entry's `id` it
came from, as is what is merged from it. The app recognises a copy **by that `id` only**: two entries of one `share_id`
are two copies, each with its « shared by », neither of which can change the other, and opening a file of that
`share_id` changes none of them. A meeting already here by its `share_id` otherwise (the user's own, one imported or
merged from a file passed on by other means) is never a copy: the sync neither changes nor deletes it, and fetches no
entry of that `share_id`.

**`same_as` is only a hint.** The app may show the entries it links as one meeting. It merges nothing on its word, neither
two copies nor a copy into the user's own meeting: a merge is always the user's press. A false link therefore brings no
text into a local meeting.

The app then, in this order:

1. **Deletes** its copies of this server and person whose entry no project lists (withdrawn, removed by an owner, or its
   project deleted), for good (not to the trash), those already in the trash included, with what the user added to them.
   What was **merged from such a copy** into another meeting is deleted too, the rest of that meeting staying whole
   (D-029). Unsubscribing therefore removes the project's copies. As after a deletion by the user, the app's own backups
   no longer hold them (§1).
2. **Fetches** each listed entry whose `etag` changed, checks that the bytes have that SHA-256, reads them as any
   `.khairan` file (§5), requires a meeting file of that one `share_id`, and creates or updates the copy of that entry
   with the rules of an import with `update` (§5, Import). A copy holds what the current file holds: a transcript the new
   file no longer has is deleted. An `etag` that changed is enough, even with the `exported_at` of the copy: when a
   company forbids transcripts, its server removes them from the files already shared and changes nothing else
   (D-034). A file that fails keeps the copy as it was, and is asked again next time.
3. Creates the local project of a subscription at its first fetch, from the template, narrowed as an imported project
   (§5, Project files), without its `retention_days` (D-034); a later template or name does not change it.
   Its base context was written by somebody else and goes to the user's AI: the app shows it before the first request that
   would hold it, and the user may leave it out.
4. Applies the team settings when their `etag` changed.

**Never deleted:** the user's own meetings, meetings from files, local projects, and anything when the server or the
person differs. A copy the user deletes is not fetched again, unless they unsubscribe and subscribe again; a local
project they delete is unsubscribed. A copy is not exchanged between the user's devices (§10): each fetches its own.

**An emptied server or a removed person.** A person removed from every project gets a valid manifest with `projects:
[]`: their copies are deleted. A reinstalled server has another `server_id`: the app says so, asks to sign in again and
deletes nothing; the old copies stay as imported meetings. A server emptied or restored from a backup **with the same
`server_id`** cannot be told apart from a removal: the copies it no longer lists are deleted. A person whose account is
closed loses them at the app's next refresh. A computer that never reaches the server again, or that signed out before,
keeps its copies; and, as for any removal, an export made before is not undone (D-009).

### Errors

```json
{ "error": { "code": "not_yours", "message": "shared by someone else" } }
```

`storage_full` adds `"limit"` beside `code` (Sharing).

| Status | Codes |
|---|---|
| 400 | `invalid_request` |
| 401 | `unauthorized` |
| 403 | `forbidden`, `not_yours` |
| 404 | `not_found` |
| 405 | `invalid_request`, for a method that a path does not take |
| 409 | `conflict`, `outdated`, `limit_reached`, `storage_full`, `archived` |
| 412 | `not_shared` |
| 413 | `too_large` |
| 422 | `invalid_file`, `unsupported_format`, `protected_file`, `confidential`, `excluded_title`, `transcript_forbidden`, `clock_ahead` |
| 429 | `rate_limited`, with `Retry-After` |
| 500, 503 | `server_error`, `unavailable` |

`unauthorized`, `rate_limited`, `invalid_request` and the two last lines may answer any request, whether its row above
lists them or not.

The app words what it shows from the `code`, in the interface's language; a code it does not know, or a body of another
shape, is taken by its status. `message` is for the server's operator: never shown, never logged. After a button press,
the user reads why it failed. In the background, they see only that they must sign in again, that the app or the server
must be updated, that they follow too many meetings (Sync), or that the last sync failed and since when; `rate_limited`
says nothing.

### Team settings and the company's AI

`GET /team-settings` returns one [team settings](#4-settings) TOML file for the person (`application/toml`,
`steno_format = 1`). The app applies it to the **work space** exactly as a settings import (§4): it only narrows, and
never touches the personal space. One thing is left out: **how long things are kept**. The app ignores
`privacy.transcript_retention_days` and `privacy.audio_retention_days` in this file, since shortening them deletes
(D-034). `format` is the highest `steno_format` the app reads: the server sends none above it
(`unsupported_format`). A file the app refuses leaves the settings as they are.

The table `[company_ai]` is **reserved** for the company's AI and its block, defined by #1047 (D-028). Until then the
server sends none.

### Between versions

The app and the server are updated apart.

- **Unknown fields are ignored**, on both sides, in every answer and in `.khairan` files.
- **Added within `/api/v1`**: endpoints, answer fields, optional request parameters, error codes, policy fields. Never
  a new required request field, a removal, a rename or a changed meaning.
- **A newer server, an older app**: the app ignores what it does not know; a file of a `.khairan` version it cannot read
  keeps the copy as it was, and the user reads that Khairan must be updated.
- **A newer app, an older server**: a feature that needs something new is offered only when `/server` announces it (a
  field), and a `404` on an endpoint added later means "not offered". A file the server cannot read is
  `unsupported_format`: the user reads that the company's server must be updated.
- **`/api/v2`** would be served beside `/api/v1`, with the same `server_id` and sign-in; `api_versions` lists both and the
  app uses the highest it knows. With none in common, it says which of the two to update.

### Limits on what the app accepts

A server may be faulty or hostile: everything it sends is an [input](#9-inputs), checked in `inbound/`. Past a limit,
the whole answer is refused (nothing cut, nothing deleted).

- **No redirect** is followed, on any request. No cookie is kept or sent.
- Sizes, after decompression: 1 MB for a JSON answer or an error, **16 MB for the manifest**, 32 MB and
  `max_file_bytes` for a file, 1 MB for team settings. A connection that gives nothing for 30 s is dropped. One sync
  downloads 1 GB at most and goes on the next time.
- Counts: 500 projects, 50,000 entries in a manifest; 100 groups, 100 devices and 100 `same_as` entries. A server never
  answers more.
- Texts (names, `shared_by`): one line, cut at 200 characters (§9); shown as text, never as markup, and never an instruction
  to an AI.
- Ids are UUIDs and `etag`s have the form above, checked before they go into a request. **No name, id or header of the
  server's is used as a path**: `Content-Disposition` is ignored, and a meeting takes its id as one from a file (§5).
- A link in an answer is never opened; the only addresses used are the configured one and the three sign-in endpoints.
