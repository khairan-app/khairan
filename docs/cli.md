# `khairan` command line

The `khairan` CLI is installed with the app (`~/.local/bin/khairan` on macOS, a link to the one inside
the app, and for a build from source on Linux, in the `PATH` with the `.deb`), with a `steno` link to
it (`~/.local/bin/steno`, `/usr/bin/steno`) for scripts and MCP configurations written for Sténo 1.x.
On Windows, it is next to the app, `%LOCALAPPDATA%\Programs\Khairan\khairan.exe`, which is not in the `PATH`.
It works on the same database as the app, whether the app is running or not. `khairan --help` and `khairan <command> --help` give the same list, with
each option's help.

Definitions: `crates/khairan-cli/src/main.rs` (`enum Cmd`). Keep this page in step with it.

Results, the `khairan init` wizard and error messages follow the interface language (Settings →
General, `profile.language`; the system language when it is "automatic" or before the first
launch). The `--help` texts are in English only, like this page. `khairan mcp` answers the agent in
French whatever the language (tool descriptions and its errors).

## Questions and diagnostics

| Command | What it does |
|---|---|
| `khairan ask "<question>"` | Answers a question about past meetings. Prints the full-text matches found in the history (on stderr), then the agent's answer (on stdout). |
| `khairan ask "<question>" --no-ai` | The full-text matches only, no AI call. |
| `khairan ask "<question>" --croisee [--meeting <id>]` | Cross search instead (code, Jira, Confluence, Datadog… through the agent's tools), optionally attached to a meeting. Not with `--no-ai`. |
| `khairan ask … --timeout <seconds>` | How long to wait for the answer (300 by default). When the app is running, it answers the request and a timeout leaves it running there; otherwise the CLI runs it and cancels it on timeout. |
| `khairan doctor [--live]` | Checks the installation: permissions, call apps, audio sidecar, agent, connectors, read-only policy, backups… and says how to fix each problem. `--live` really asks the agent to post outside, to check that it refuses (uses one agent call). |
| `khairan init` | First-launch setup in the terminal, like the app's assistant. |
| `khairan update [--install [--prebuilt]]` | Says whether a newer version is published. `--install` installs it (build from source: moves the sources to it and runs `make install`; prebuilt release: downloads and verifies it). `--prebuilt` replaces a build from source with the verified prebuilt release. Log: `logs/update.log` in the data folder. |

Exit status: `khairan ask` exits with 0 only when it printed an answer, 1 when there is none (agent
failure, request cancelled, timed out), 3 when the request is refused by design (confidential
meeting or project, local AI only, publishing outside); `khairan doctor` exits with 1 when a check
fails. A usage error exits with 2.

While an older Khairan is running on data this version would convert, a command that writes
changes nothing, asks to quit Khairan and open it again, and exits with 1 (`khairan doctor` says
it as a warning).

## Meetings

| Command | What it does |
|---|---|
| `khairan meetings [--query <words>] [--limit <n>]` | Lists meetings, latest first (30 by default, 5,000 at most): start time, status, 🔒 for a confidential one, title, id. |
| `khairan meetings delete <id>… [--yes]` | Deletes meetings for good (1,000 ids at most, a meeting in the trash included) with their transcript, summary, requests and notes. Prints what will be deleted and what is left out (a meeting being listened to or planned, an unknown id), then asks; `--yes` skips the question and is required without a terminal. |
| `khairan export <id> [--format md\|txt\|srt\|vtt\|docx] [--out <dir>]` | Exports a meeting: the full summary in Markdown (`md`, the default, or `markdown`), or the transcript alone (`txt`, `srt` and `vtt` subtitles), or the summary as a Word document (`docx`: no transcript). On stdout, or as `<dir>/<id>.<ext>`; `docx` is binary and is refused when stdout is a terminal (give `--out` or redirect). |
| `khairan export --all --out <dir> [--format …]` | Exports every meeting into `<dir>`. |
| `khairan export <id> --format khairan [--transcript] [--password-file <file>] [--out <dir>]` | Saves `<id>.khairan` (current folder by default) for another Sténo user. `--transcript` includes the transcript (never asides); `--password-file` encrypts the file with the password on the file's first line (8 to 1,024 characters), never typed on the command line. Never a confidential meeting. |
| `khairan export-project <project id> [--transcript] [--password-file <file>] [--out <dir>]` | Saves a whole project as one `.khairan` file: its template (no repositories, connectors or documents) and its meetings, confidential ones left out and named on stderr. |
| `khairan export-selection --meetings <id>… \| --projects <id>… --out <dir> [--transcript] [--password-file <file>]` | Saves several meetings, or several projects, as one `.zip` of `.khairan` files (500 ids at most). What cannot be shared (confidential, planned or live meetings, confidential projects) is left out and named on stderr. |
| `khairan import <file>.khairan [--project <id or name>] [--confidential] [--update] [--password-file <file>]` | Imports a meeting or project file. A meeting already there is left alone unless the file is a newer export of it and `--update` is given. A project file creates a new project, or adds its meetings to the one already imported from the same project, or to `--project`. |
| `khairan import <file>.khairan --merge-into <meeting id> [--password-file <file>]` | Merges a meeting file into one of your meetings: adds the sentences, decisions, actions and links it does not have yet, then queues a new summary. |
| `khairan import <file>.zip [--project <id or name>] [--confidential] [--update] [--password-file <file>]` | Imports each file of a `.zip` made by `export-selection` the same way (never merged). |
| `khairan import <recording> [--title <title>] [--date <RFC 3339>] [--project <id or name>] [--confidential] [--context <text>]` | Imports an audio or video recording (WAV, MP3, M4A/AAC, MP4/MOV, OGG/Opus, FLAC…) as a new meeting: transcribed on this computer by the audio sidecar, in excerpts, with speakers told apart, in the project's language (otherwise the settings'). Title from the file name and date from the file's creation date unless given. The original is never copied; the decoded audio is deleted at the end. Progress on stderr; Ctrl+C cancels and leaves nothing (exit code 130). An unsupported, damaged, protected (DRM) or silent file creates no meeting (exit code 1). No summary is written automatically. Refused while a meeting is being listened to (in the app too); when the app starts listening during the import, the import stops within 2 s, leaves nothing and exits with code 1: run it again after the meeting. On Linux, Opus and some codecs need `ffmpeg` installed (the `.deb` does not install it); on macOS, FLAC in Ogg and WebM/Matroska are not supported. |
| `khairan import <transcript> [--title <title>] [--date <RFC 3339>] [--project <id or name>] [--confidential] [--context <text>]` | Imports a transcript made by another tool as a new meeting, at once and without the audio engine: WebVTT (`.vtt`), SubRip (`.srt`), text (`.txt`: `Name: sentence` lines, optional times) or Markdown (`.md`: the meeting's notes, a « Transcript » section read as its transcript, a front matter's `title`, `date` and `id` read). Speakers keep their names (`Me` is you); title and date from the file (else its name and creation date) unless given. UTF-8 or UTF-16 with a byte order mark, 16 MB and 50,000 sentences at most (`docs/contracts.md` §9, Imported transcripts). A file giving the `id` of a meeting already imported prints « Meeting already there » and writes nothing. No summary is written automatically. |
| `khairan import <folder or export.csv> [--project <id or name>] [--confidential]` | Imports many transcripts at once (experimental): each transcript file of a folder (sub-folders down to 3 levels, hidden files skipped, 2,000 files at most), or each row of the CSV file Granola exports (Settings → Profile → « Generate CSV »: title, date, attendees, notes and summary as the meeting's notes, transcript when present; 256 MB and 5,000 rows at most), becomes a meeting as with `khairan import <transcript>`. Prints one line per meeting imported and per item that could not be (with why), then the counts; exit code 1 when nothing was imported and something failed. An item already imported (same Granola or file id) is left as it is. `--title`, `--date`, `--context`, `--update`, `--merge-into` and `--password-file` are refused (`docs/contracts.md` §9, Transcript batches and Granola exports). |

## Settings and background work

| Command | What it does |
|---|---|
| `khairan settings export [<file>]` | Writes the settings as TOML (team configuration), to the file or stdout. |
| `khairan settings import <file>` | Applies a settings TOML file. |
| `khairan settings show` | Prints the current settings (JSON). |
| `khairan jobs [--run]` | Lists the pending jobs (summaries, diarization…). `--run` runs them when the app is not running; jobs that need the audio sidecar (diarization) are left for the app. |

## Your agent

| Command | What it does |
|---|---|
| `khairan skill install` | Copies the Khairan skill to `~/.claude/skills` and `~/.agents/skills` and registers the `khairan` MCP server in Claude Code, Codex and Gemini CLI (repairs a registration that runs another `khairan`, and removes Sténo 1.x's `steno` server and skill). |
| `khairan skill status` | Shows where the skill and the MCP server are installed, and what is out of date. |
| `khairan mcp` | Read-only MCP server on stdin / stdout, for your agents (meetings, summaries, decisions, actions, projects). Confidential meetings and asides are never served. |
| `khairan mcp call <tool> [--args <JSON object>]` | Runs one tool of the MCP server once and prints its JSON result (one line). Same read-only rules. On error: exit 1, message on stderr, nothing on stdout. |

## Listening

Asks the running app to start or stop listening, for scripts and other programs. The command never launches the app: it hands the action over to the running one (and fails with "Sténo is not open" when none runs). The database is only read, never written.

| Command | What it does |
|---|---|
| `khairan listen status` | Prints one JSON line, `{"listening":false,"app_running":true}`: whether a meeting is being listened to and whether a Sténo core runs. `app_running` is true while any Sténo core holds a fresh heartbeat (`docs/contracts.md` §1): the desktop app, but also `khairan serve` or `khairan daemon`; `listening` is true only when that core is listening to a meeting. It says nothing else, so a confidential meeting is not revealed. |
| `khairan listen start [--title <title>] [--project <id or name>]` | Starts listening and waits for the app to confirm (every 200 ms, 15 s at most). `--title`: one line, 200 characters at most (it may start with `-`). `--project`: the id (first) or the name (case-insensitive) of a project that is not archived; a name that several projects share is refused (give the id); the list is `khairan mcp call list_projects`. |
| `khairan listen stop` | Stops listening and waits for the app to confirm (same wait). |

`start` and `stop` run the desktop app with `--start` / `--stop` and `--if-running` (`docs/contracts.md` §8): the running app takes the action, and when only `khairan serve` or `khairan daemon` runs, the launched app exits at once (code 3) instead of becoming the app, and the command says "Sténo is not open". They print nothing on stdout. Exit 0 when the app confirms, and when listening was already in the wanted state (a message on stderr says so). Exit 1 with a message on stderr when the app is not open or cannot be found, when the title or the project is refused (the app is not called), or when the app does not confirm within 15 s (microphone refused, see its notification). The title is passed to the app as a process argument (`--title=<title>`): other programs on the computer can see it while the command runs.

## Development

| Command | What it does |
|---|---|
| `khairan serve [--port <n>] [--ui <dir>]` | Serves the app's API over HTTP on `127.0.0.1` (port 4180 by default), and the built interface from `--ui` (`app/ui/dist`): used by `make serve` and the end-to-end tests ([contracts §7](contracts.md)). Audio sidecar: `KHAIRAN_SIDECAR`, none otherwise. |
| `khairan daemon [--sidecar <arg>…]` | Runs the core without an interface (live session and job queue), logging events on stdout; one `--sidecar` per word of the sidecar command. |
| `khairan replay <file.jsonl> [--speed <n>] [--exit]` | Simulated audio sidecar: replays a sample file in the sidecar protocol ([contracts §2](contracts.md)). `--exit` quits at the end of the file. |

Hidden commands: `khairan simulate` (replays a sample meeting through the whole pipeline; refuses to
run without `KHAIRAN_HOME`, see `make simulate`) and `khairan policy-hook` (the read-only check Claude
Code calls before each tool, [`docs/adapters.md`](adapters.md)).
