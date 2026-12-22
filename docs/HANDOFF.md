# Handover — Sténo project status and remaining work

> Document for the person (or agent) taking over the project. Read it alongside `PLAN.md`
> (the requirements), `docs/contracts.md` (the interfaces), `docs/adapters.md` (the agent CLIs),
> `docs/spikes.md` (what must be validated on a Mac).

## 1. Summary

All the software described in `PLAN.md` is **written**. Everything that does not depend on macOS
has been **run and tested on Linux**: Rust core, CLI, UI, and the Tauri app launched on a virtual
display, with a simulated audio sidecar and a fake agent CLI.

When this document was first written, three things had **never run**: the Swift audio
sidecar (`audio/KhairanAudio`), the real agent CLIs with a real subscription, and Teams capture.
That was the purpose of phase 0 (`docs/spikes.md`).

Update (November 2026): the Swift sidecar now builds on a Mac and `swift test` passes. CI's
`macos` job runs `swift build` and `swift test` and builds the app when a change touches macOS
code (or when started by hand); real capture is still only tried on a Mac. The other spike results
(real calls, real agent CLIs) are tracked in `docs/spikes.md`.

Status: notes first (#1104): home, navigation, meeting page as a document, sidebar rail,
repositioning of the repository texts: done (the GitHub description and the
website follow); screenshots regenerated.

Product rules added after the initial plan (applied everywhere):
0. **Multi-app**: call detection covers a configurable list of apps (`audio.call_apps`:
   Teams, Slack, Zoom, Webex, Discord, FaceTime; a browser for Google Meet, disabled by
   default). The core sends the list to the sidecar (`watch`), the sidecar emits `call` per app, and
   `start.apps` names the app whose audio is captured. The meeting keeps `call_app`.
1. **Listening never starts automatically.**
   - A detected Teams call produces at most a notification « Appel Teams détecté — démarrer l'écoute ? » ("Teams call detected — start listening?").
   - Listening is started from the macOS status bar icon (native menu), the ⌃⌥S shortcut, or the app.
2. **Listening never stops automatically.**
   - The end of the Teams call does not stop it.
   - It is stopped from the menu, the shortcut, the app, or **by voice**: « Sténo, arrête l'écoute » ("Sténo, stop listening"; intent `stop`).
3. Design: clean, navy-blue sidebar, the user's logo (`assets/logo.jpg`, recreated as SVG in the UI, icons generated in `app/src-tauri/icons/`).

## 2. Repository layout

| Folder | Contents |
|---|---|
| `crates/khairan-core` | Rust lib: SQLite database, settings, job queue, live session, wake word, echo suppression, agent adapters, read-only policy, report, correlation, diagnostics, API dispatcher |
| `crates/khairan-protocol` | Rust lib: wire types of the sidecar protocol, shared by `khairan-core` and `khairan-audio-linux` |
| `crates/khairan-cli` | `khairan` bin: ask, doctor, init, update, export, export-project, export-selection, import, mcp (and `mcp call`), listen (status, start, stop), skill, meetings, settings, jobs, replay, simulate, daemon, serve, policy-hook (`docs/cli.md`) |
| `app/src-tauri` | Tauri 2 app: status bar, windows, global shortcuts, notifications, every API command |
| `app/ui` | Svelte 5 + Vite + TS, fake backend, HTTP backend, Vitest and Playwright tests |
| `audio/KhairanAudio` | Swift sidecar: Teams process tap, microphone with echo cancellation, FluidAudio, diarization, spikes |
| `crates/khairan-audio-linux` | Rust sidecar for Linux, same protocol: PulseAudio / PipeWire capture and devices, `/proc`, X11 window titles, EDS / .ics calendar sources, the protocol controller |
| `crates/khairan-audio-common` | Rust lib: the system-independent code of the audio sidecars (protocol handling, sherpa-onnx models (Parakeet, Canary, Silero, pyannote), live pipeline, filters, WebRTC AEC, WAV, recording import, iCalendar expansion, call and title heuristics), used by `khairan-audio-linux` and `khairan-audio-windows` |
| `crates/khairan-llm` | Rust bin `khairan-llm` (Cargo: `khairan-llm-runner`): local AI helper, llama.cpp via `llama-cpp-2`, summaries only, JSON block constrained by a grammar |
| `agent/` | `INSTRUCTIONS.md`, playbooks (`playbooks/`), `policy.toml`, the `khairan` skill installed in the user's agent (`skills/khairan/`), local model catalogue `local-models.json` |
| `fixtures/` | synthetic 45-min daily, expected results, fake agent CLIs and local AI helper (`fake-bin/`: `agy`, `claude`, `codex`, `grok`, `khairan-llm`) |
| `docs/` | contracts, adapters, CLI, files, local model, decisions, spikes, screenshots, this document |

Sizes are not listed here because they drift with every merge. To measure a folder, count its
tracked source lines, for example:

```bash
git ls-files 'crates/khairan-core/*.rs' | xargs cat | wc -l
git ls-files 'app/ui/src/*.ts' 'app/ui/src/*.svelte' 'app/ui/src/*.css' | xargs cat | wc -l
git ls-files 'audio/KhairanAudio/*.swift' | xargs cat | wc -l
```

## 3. Architecture at a glance

```
Khairan.app (Tauri) ──┬─ UI Svelte (WKWebView) ── invoke / events ──────┐
                       └─ khairan-core (Rust, same process) ◄────────────┘
                          │  JSON lines (stdin/stdout)          │ runs claude/codex… (-p, read-only)
                          ▼                                     ▼
                     khairan-audio (Swift)                  agent CLI + "policy-hook" hook
                     Teams tap + mic → VAD → ASR            (the Sténo binary itself)
CLI `khairan`: same core; `khairan serve` = same API over HTTP + SSE (e2e tests, browser dev)
```

Key points:
- **A single source of truth for the API**: `docs/contracts.md` §5. The Tauri app
  (`app/src-tauri/src/commands/`, one file per domain) and `khairan serve` (`khairan_core::api::dispatch`) expose
  exactly the same commands (110 in November 2026). Three tests check this:
  - `api::tests::contract_table_lists_exactly_the_commands` (the §5 table lists exactly `COMMANDS`);
  - `api::tests::toutes_les_commandes_du_contrat_sont_connues`;
  - `tests::commandes_tauri_conformes_au_contrat`.
- **Agent security** (`crates/khairan-core/src/policy/`, `agents/claude_code.rs`). With Claude Code:
  - `dontAsk` mode and a tool allowlist;
  - explicit denials of write tools;
  - a `PreToolUse` hook → `<Sténo executable> policy-hook <policy.json>`, which denies MCP tools not named as reads (and write patterns and keywords) and servers that are not checked (exact name), shell commands not on the list, shell expansions and redirections, options that run a program, write a file or follow symbolic links, reads outside the checked repositories (symbolic links resolved) and excluded repository files read directly, and enforces the call budget. Any hook error denies, and Claude Code is not started without the hook.

  Agents without an MCP deny list (Codex, Gemini, OpenCode, custom) have their connectors greyed out and disabled.
- **The core is the only writer** to the database: every write goes through `khairan-core`, no other code writes SQL. The `khairan` CLI embeds the same core (opened read-write, migrations included):
  - `ask` creates a request and queues its job, then runs the job itself only if the app is not running (heartbeat `runtime.app_heartbeat`); `jobs --run` runs the queue only then too;
  - `init` (settings, repositories, connectors), `settings import`, `import` (meetings, projects, archives) and `meetings delete` write through the core's methods whether the app runs or not; the app picks up imported settings through `settings_rev`;
  - `serve`, `daemon` and `simulate` run a whole core, like the app;
  - `khairan mcp` opens the database read-only (no migration, no write).
- **Notes synced with a folder on disk** (`crates/khairan-core/src/memo_sync/`, #1245): the
  database stays the store, the folder is a two-way mirror. Tables `memo_sync_links` (one per
  linked project root or note folder) and `memo_sync_files` (per note: its file's path, hashes,
  size and modification time at the last sync, the front-matter lines kept verbatim, the `steno:`
  addresses last written). A pass of a link (`run.rs`): a short read of the link's notes and rows,
  a walk and reads of the folder with no connection held (`disk.rs`), a pure planner (`plan.rs`)
  that turns both into actions (write, move, remove, import, apply a disk edit, conflict copy,
  trash, restore), then each note's change in its own short transaction (new notes by 50), the file
  operations between them. The background loop (`worker.rs`, heartbeat owner only) runs a pass of
  a note 2 s after its save, a full pass of every link 3 s after start-up, and polls the folders
  every 5 s (`poll.rs`) for the changes made there. File format: `format.rs`, contract in
  `docs/contracts.md` « Linked folder files ». Obsidian's `[[Name]]` (`wikilinks.rs`): indexed by name
  with every body (`memo_wikilinks`), resolved when shown against the paths in `memo_sync_files`.
  When a pass renames a note's file, the notes naming it are recorded (`memo_wikilink_renames`), and
  the loop writes the new name in them once the title has settled (`renames.rs`; past 10, it asks).
  Images and files embedded by their path (`![[plan.png]]`, #1277, `embeds.rs`): indexed with every
  body too (`memo_embeds`), read from the folder at the end of a pass when new or changed, and made
  attachments; `MemoFile.embeds` tells the editor which one an embed means, the text never changes.
  Still to do: writing the files attached in Khairan to the folder.
- **Meeting lifecycle**:
  1. `start_meeting` (manual) → `Start` to the sidecar → segments → echo suppression → wake word (`me` channel only) → requests;
  2. `stop_meeting` (manual or « arrête l'écoute », "stop listening") → `diarize` job (if audio) then `report`;
  3. then `correlate` if the mode is `auto` and the meeting is not excluded;
  4. audio is deleted according to the retention policy; when the meeting keeps its audio (D-004), the two recordings are first mixed, asides cut, into one compact file in `audio/` (`meeting_audio.rs`).

## 4. What is done and verified

**Import of a recording (#945)**: an audio or video file becomes a meeting (import window in the
Meetings window, drag and drop, `khairan import <file>`). A dedicated sidecar process per import
(`transcribe_file` / `cancel_file`, `file_progress` / `file_segment` / `file_done`): macOS decodes
with AVFoundation, Linux with symphonia (Opus and ALAC-in-MOV through an installed `ffmpeg`), both
to a temporary 16 kHz WAV read in 30 s excerpts, then final model and diarization; the core
writes the meeting in one transaction. Refused while a meeting is being listened to (app or CLI);
starting to listen cancels the import running (#954: at once in the same process, within 2 s for a
CLI import next to the app, which polls as its own guard does), with a notification and a
dedicated state in the import window.
Temporary folders of imports whose process died are swept at start-up. Tests: `recording_import::tests`, `db::recordings`,
`inbound::recording`, Linux `media::` / `filejob::`, Swift `FileTranscriberTests` /
`ControllerFileTests`, CLI `a_recording_is_imported_as_a_meeting`, Vitest `recording-import`,
Playwright `importer un enregistrement`. **To check on a Mac**: a real import from the app (second
sidecar process while listening is off, Canary on the GPU, a long video), the drag and drop, TCC
untouched (no microphone access is asked). Linux diarization loads the whole decoded WAV into memory
(about 230 MB per hour).

**Import of a transcript (#1049)**: a WebVTT, SubRip, text or Markdown file made by another tool
becomes an ended meeting (import window in the Meetings window, drag and drop, `khairan import
<file>`), without any audio engine: parsed by `inbound::transcript` (bounded, UTF-8 or UTF-16 with
a BOM, speaker names from `<v>` spans or `Name:` prefixes, times from cues or spread by words between
the times a text gives), the others' names kept as speaker names, `Me`/`Moi`/the profile's name as
the user, a Markdown file as notes (its « Transcript » section as the transcript), the origin kept
in `meeting_origins` (migration 031) and shown on the meeting's page; a file whose front matter
gives an `id` is imported once. Tests: `inbound::transcript`, `transcript_import::tests`,
`db::recordings`, CLI `a_transcript_is_imported_as_a_meeting`, Playwright `importer une
transcription`; fixtures `fixtures/transcripts/` (made-up meeting, one file per format).

**Transcript batches and Granola import (#1050, experimental)**: Granola's local storage has been
encrypted since 2026 (its key in the system keychain, readable by Granola's app only) and its
documents live on its servers, so Sténo reads neither: it imports what the user exports. A folder of
transcript files (the Markdown or text files community exporters write, with `granola_id`,
`participants`, a `## Transcript` section) or the CSV file Granola sends from Settings → Profile →
« Generate CSV » (columns found by their header, undocumented) becomes one meeting per file or row
(`transcript_batch`, `inbound::granola`, `inbound::csv`): preview with checkboxes (batch window,
folder icon of the Meetings window, a dropped `.csv`), `khairan import <folder|export.csv>`. Notes and
summary are kept as the meeting's notes, attendees as typed participants, the origin `granola` with
the note's id, so an export imported again skips what is already there. Tests:
`transcript_batch::tests`, `inbound::granola`, `inbound::csv`, CLI
`a_folder_and_a_granola_export_are_imported_in_bulk`, Vitest `transcript-batch`, Playwright
`importer des transcriptions`; fixtures `fixtures/granola/` (made up).

**Linux port (Debian / Ubuntu)**: sidecar `crates/khairan-audio-linux` (see its README for
the tests performed: simulated call on PulseAudio, echo cancellation, microphone unplugged,
sound server restart, full chain with `khairan serve`), core and app adapted
(per-platform `call_apps`, document extraction without `textutil`, diagnostics,
`khairan-app --toggle/--aside/--note/--mark/--dictate/--new-note/--show` actions for shortcuts under Wayland, plus
`--start/--stop` with `--if-running` for `khairan listen`, full status bar
menu), `make deps`, `make install` (into `~/.local`), `make deb`. Still to validate on
a real desktop: real Teams for Linux / Slack / Zoom clients, native PipeWire, GNOME
AppIndicator icon, clicking on notifications.

**Windows port (in progress, issue #946, `docs/spikes.md` S6)**: only type-checked and linted for
`x86_64-pc-windows-msvc` so far, not run on a Windows machine.
- **Audio sidecar** (`crates/khairan-audio-windows`, #961, `docs/contracts.md` §2): written, not
  run yet. WASAPI process loopback of each watched app's root processes (process tree included),
  shared-mode microphone, device lists and change notifications, microphone privacy setting, the
  shared transcription pipeline. Falls back to the whole output when an app's own capture stays
  silent while it plays (`KHAIRAN_TAP_MODE=global` forces it). Echo cancellation: WebRTC AEC3
  through `sonora`, a pure Rust port (the C++ build does not build with MSVC), off with a
  headset as on Linux. Call detection (the microphones' audio sessions → process → parent chain
  → watched app) and call titles (top-level windows, the shared heuristics) since #962, not run
  on a real machine either. `make sidecar` under Git Bash builds it with `+crt-static`;
  `khairan-audio --spike-record 30 <folder>`, `--list-audio-processes`, `--list-calls` and `--list-devices` check
  capture on a real machine (#958).
- **App build** (#968): `make sidecar-placeholder` writes `binaries/khairan-audio-<triple>.exe` and
  `khairan-llm-<triple>.exe` under Git Bash (or create two empty files with those names): tauri-build
  only copies them, Windows will not start them. Run the app with `KHAIRAN_SIDECAR` set to the fake
  sidecar (`khairan replay fixtures/daily-45min.jsonl --speed 20`), as `make dev` does. The fake
  agents of `fixtures/fake-bin` are Python scripts that Windows does not start by themselves:
  the CLI's tests start them through copies of a small launcher named `claude.exe`, `agy.exe`…
  (`crates/khairan-cli/tests/support/`), so the acceptance tests run in CI's `windows` job;
  `make dev` and Playwright do not use it yet.
- **Opening a `.khairan` file from Explorer**: the installer's file association (`fileAssociations`
  in `tauri.conf.json`) runs `khairan-app.exe "%1"`. `opened.rs` reads a drive path (`C:\…`) as a
  path: `Url::parse` takes it for a URL of scheme `c`, which dropped every file opened this way.
  Not tried on a real machine yet.
- **Windows** (`app/src-tauri/tauri.windows.conf.json`, merged over `tauri.conf.json`; Tauri
  replaces the whole `app.windows` list): the main window is opaque with the system title bar (the
  macOS transparency, `sidebar` effect and overlay title bar are gone; the interface paints its own
  background, as on Linux); the quick panel stays undecorated and transparent, without the
  `popover` effect, and without the window shadow (on an undecorated window Windows draws a 1 px
  border around the transparent area). The island is macOS only.
- **Interface** (#998): `platform.ts` detects Windows from the user agent (`Windows NT`, WebView2);
  screens branch on `isLinux` and `isWindows`, so a browser on another system (`other`) keeps the
  macOS texts. On Windows, Settings → "Micro et son" shows the microphone's privacy setting and the
  apps' audio, whose buttons open `ms-settings:privacy-microphone` and `ms-settings:sound`; the
  calendar button is hidden (no calendar source yet); call apps are programs (`zoom.exe`); the
  end-of-meeting retranscription offers the Canary languages, as on Linux. `?platform=windows`
  shows it in the mock (Playwright sets a macOS user agent so the other tests keep the Mac texts).
- **Installer and updates** (#971, not published yet): a per-user NSIS installer
  (`tauri.windows.conf.json`: no administrator prompt, WebView2 download bootstrapper, downgrades
  refused), without an Authenticode signature (`docs/decisions.md`,
  D-005). The programs go to `%LOCALAPPDATA%\Programs\Khairan`, never into the data folder
  `%LOCALAPPDATA%\Khairan`: Tauri's per-user default is the data folder itself, so an installer hook
  (`app/src-tauri/windows/installer-hooks.nsh`) moves them before anything is written. Tauri's
  uninstaller deletes only the files it installed and removes `$INSTDIR` only when empty; its
  "delete app data" box removes `%APPDATA%` and `%LOCALAPPDATA%\app.khairan.app` (the WebView
  data), not the data folder. The in-app update downloads `Khairan-X.Y.Z-windows-x64-setup.exe` with `SHA256SUMS` and
  `SHA256SUMS.sig`, checks the signature in Rust (`updates/sshsig.rs`), then the line and the
  hash (`updates/windows.rs`), keeps the installer in the data folder, and runs it silently
  (`/S`, plus `/R` to start the new version) when the user quits or restarts Sténo; the hash is
  checked again just before. `khairan update --install` points to the app instead. First install:
  `scripts/install.ps1` (Windows PowerShell 5.1), which checks the signature with `ssh-keygen`
  (Windows' OpenSSH Client or Git for Windows; a tool must also refuse altered data, or it is not
  trusted) and refuses without one. The Release workflow's `windows` job is off until the
  repository variable `WINDOWS_RELEASE` is turned on (`RELEASING.md`). Untested on a real machine:
  the silent update replacing a running app and its sidecars.
- **Notifications**: toasts need an AppUserModelID registered by a Start menu shortcut, which the
  NSIS installer creates with the bundle identifier (`app.khairan.app`, #971);
  `tauri-plugin-notification` gives toasts that id when the app does not run from `target\debug`
  or `target\release`. Under `tauri dev` or `cargo run` it gives none, so toasts show under
  Windows PowerShell's name at best: check notifications (and clicking them) from an installed
  build only.
- **Kept audio and extract audio**: kept as the mixed 16 kHz mono WAV (about 115 MB an hour),
  which WebView2 plays and an extract cuts without any tool; AAC through Media Foundation would be
  ten times smaller and is left for later (needs a Windows machine to check). The app plays no
  feedback sound of its own yet. Opus recordings are imported only with `ffmpeg` installed, as on
  Linux.
- **Local AI helper** (`khairan-llm`): builds with MSVC (Visual Studio Build Tools with the C++
  workload, CMake, LLVM for libclang: `LIBCLANG_PATH`), and `make llm` under Git Bash passes the
  same `GGML_AVX2=ON …` variables, which llama-cpp-sys-2 hands to CMake and ggml turns into
  `/arch:AVX2`. Without make: `GGML_AVX=ON GGML_AVX2=ON GGML_FMA=ON GGML_F16C=ON GGML_BMI2=ON
  GGML_SSE42=ON cargo build --release -p khairan-llm --locked`, then copy
  `target\release\khairan-llm-runner.exe` to `app\src-tauri\binaries\khairan-llm-<triple>.exe`.


| Area | Status | Evidence |
|---|---|---|
| SQLite schema, FTS5, migrations, backup, retention | ✅ | tests `db::*`, `maintenance` |
| Kept meeting audio (D-004, opt-in): one compact mixed track per meeting, asides cut, played from a transcript sentence; never for a confidential meeting, never exported | ✅ code, ⏳ real Mac / Linux playback to validate | `meeting_audio::tests`, `live::tests::*keeps_its_audio*`, `serve::tests::the_audio_stream_needs_the_token`, `mcp::tests::kept_audio_is_absent_from_every_tool`, `meeting-audio.test.ts` |
| Typed settings, team TOML import/export | ✅ | tests `settings::*`, `cli::reglages_d_equipe_sans_donnees_perso` |
| Wake word: detection, strict mode, variants, forbidden words, checks (syllables, history, first names), aside, voice stop | ✅ | tests `wake::*`, acceptance §6.5 (≥ 18/20, 0 false triggers) |
| Echo suppression | ✅ | tests `echo::*`, daily replay |
| `claude-code` adapter | ✅ on fake CLI | acceptance §5.6 (sources, session resume, refusal) |
| `codex` adapter (supported in 1.0, D-007; off on Windows) | ✅ arguments checked against `codex` 0.175.0 (#1015), live run validated by the maintainer (2026-12-11) | acceptance §5.6 on fake CLI (`codex_agent_runs_read_only_with_its_model_and_effort`: answer, `exec resume` follow-up, refusal, summary) |
| `gemini`, `opencode`, `custom` adapters | 🟡 written, output parsing tested, never actually run | parser unit tests |
| `antigravity` adapter (experimental; **can write files**, D-008: a warning where it is chosen, in Settings, `khairan doctor` and `khairan init`) | 🟡 options and JSON output checked against `agy` 1.5.29; not read-only | `agents::antigravity::tests`, `only_antigravity_may_write_files`, `an_agent_that_may_write_files_is_reported`, Vitest `disk-read-warning.svelte.test.ts` |
| Read-only policy + hook | ✅ | tests `policy::*`, `cli::crochet_de_politique`, `doctor --live` on fake CLI |
| Report, decisions, action items, suggested speakers, drafts | ✅ on fake CLI | acceptance §7.3 |
| Correlation (off / on demand / auto, exclusions, versions) | ✅ on fake CLI | acceptance §7.3 + `exclusions_et_confidentialite` |
| Agent quota exhausted (issue #506): recognised per CLI with its reset time; background jobs wait (`not_before`) instead of failing, requests fail with a clear message, "Try again now"; another agent only when the user picks it for one summary (`retry_with_agent`) or turns on `agent.quota_backup` | ✅ on made-up CLI output (real wording not yet seen for Antigravity, OpenCode, Grok Build) | `agents::*::tests::*quota*`, `jobs::tests::*quota*`, `jobs::tests::*backup_agent*`, `jobs::tests::user_hands_a_waiting_summary_to_another_agent`, Playwright `quota de l’agent épuisé` |
| Stop, then ask (D-003): a stop ends the meeting at once; the context window comes after it (also after a stop from the menu bar, island, shortcut or voice: `steno://stop-prompt`, `take_stop_prompt`); summaries written on request by default (`report.auto_summary`), former saved delays upgraded once | 🟡 not tried in the built app (bringing the window forward) | `live::stop_tests::*`, `settings::tests::*delay*`, `jobs::tests::*summary*`, Vitest `stop-review.test.ts`, Playwright `window after a stop` |
| Resume a meeting stopped by mistake: `resume_stopped_meeting`, the last stopped meeting for 15 minutes and until another starts; same meeting, recording appended, post-meeting jobs withdrawn and run again at the next stop | 🟡 not tried in the built app (appending real audio) | `live::resume_tests::*`, Vitest `stop-review.test.ts`, Playwright `stopped by mistake` (fake backend), `appel-slack` (real core) |
| Notepad during the meeting (issue #944): notes typed on the Live screen (`LiveNotepad.svelte`) or the island's quick-add line, saved at every change, placed on the transcript timeline (`notes.at_s`, migration 022, `Database::timeline_at`); "mark this moment" (`mark_moment`, shortcut `audio.shortcuts.mark`, `khairan-app --mark`, ⌘⇧M on the Live screen) adds a `kind = 'mark'` line; notes typed during an aside are `private` and never reach the summary, exports, `.khairan` files, search or MCP. Summary prompt: notes weigh more, outline followed, "Mes notes" with the related passage, contradictions flagged; Markdown/PDF export section with passages; `.khairan` `notes` (with transcript only); `notes_fts` search | 🟡 not tried in the built app (island line, global ⌃⌥M) | `core::notepad_tests::*`, `live::tests::crashed_meeting_keeps_its_notes`, `settings::tests::shortcuts_saved_without_mark_get_its_default`, Vitest `live-notepad.test.ts`, `island.test.ts`, Playwright `notepad during the meeting, by keyboard only` (fake backend) |
| Voice dictation (issue #1083): hold-to-dictate global shortcut (`audio.shortcuts.dictate`, default `Ctrl+Alt+D`, double press supported; `khairan-app --dictate` toggle on Wayland), global "New note" shortcut (`audio.shortcuts.new_note`, default `Ctrl+Alt+J`, `khairan-app --new-note`), and "Dicter ici" button in the note editor (`MemoEditor.svelte`). Sidecar protocol `dictate_start` / `dictate_stop` / `dictate_cancel` and `dictation` / `dictation_done` events implemented in macOS Swift, Linux, Windows and replay sidecars: audio stays in RAM only (never written to disk), transcribed locally with the live ASR model, 400 ms minimum hold guard, 10-minute auto-stop cap, refused during in-person meetings, inherits and propagates live-meeting project and confidentiality, never puts confidential text into OS notifications or non-main windows (island/tray). macOS island shows waveform and phase during global dictation without showing text; in-editor dictation inserts at the live cursor without losing edits typed while transcribing | 🟡 not tried with real microphone capture in the built app | `live::dictation_tests::*`, `khairan-protocol` golden tests, Swift `DictationSessionTests`, `khairan-audio-common` dictation tests, Tauri `shortcuts::tests` & `island::tests`, Vitest `dictation.test.ts`, `island.test.ts`, `desktop-shortcuts.test.ts`, Playwright `notes: voice dictation` (real core + replay sidecar) |
| Rewrite a note with AI on request (issue #1084, D-016): « Reformuler » button in the note editor (`MemoEditor.svelte`) queues `JobKind::RewriteMemo` (interactive AI lane, survives restart and `khairan jobs --run`); public notes use the `quick` tier (project overrides apply), confidential notes and `quick = local` use the offline local AI (`khairan-llm` plain-text `rewrite` mode with input-scaled token cap; confidential button disabled with reason when no local model is ready). Remote runs are cancelled and dropped if the note turns confidential mid-run. Proposals wait in `memo_rewrites` (migration `040_memo_rewrites.sql`, `Memo.rewrite`, never exposed by `khairan mcp`) and display side-by-side with « Remplacer » (single undoable CodeMirror edit, confirming if the note changed since `base_revision`) and « Annuler ». API: `rewrite_memo`, `accept_memo_rewrite`, `dismiss_memo_rewrite`, `AgentCapabilities.local_ready` | 🟡 not tried with a real local GGUF model on a Mac yet | `rewrite::tests::*`, `khairan-llm` `job::tests`, `core::note_runs_tests::*`, Vitest `memo-rewrite.test.ts`, Playwright `notes: AI rewrite` (real core + fake CLI) |
| Import external notes (issue #1096): Notes page `⋯` menu → « Importer des notes… » (`MemoImportDialog.svelte`) imports `.md`/`.markdown`/`.txt` files, folders (Obsidian vaults, Apple Notes Markdown exports, Bear / Notion / Joplin exports) and `.zip` archives with no AI calls. Hand-written front matter parser (no YAML crate) reads `title`, `created`/`date`, `updated`/`modified` (normalized to RFC 3339), and `tags`, preserving unknown keys inside a safe backtick code fence longer than any run inside them. Decodes UTF-8 (with/without BOM), UTF-16 LE/BE with BOM, else Windows-1252. Neutralizes any pre-existing `steno:` references before two-pass conversion of intra-import wikilinks/Markdown links (`steno:note/<id>`) and confined attachments (`memo_files`, `steno:file/<id>`, no parent traversal or symlinks). Preserves original `created_at`/`updated_at` and deduplicates re-imports via `memo_origins` (migration `041_memo_origins.sql`), importing modified files as new notes without overwriting. API: `pick_memo_import`, `inspect_memo_import`, `import_memos` | 🟡 not tried with the native macOS folder/file picker in the built app yet | `memo_import::tests::*`, Vitest `memo-import.test.ts`, Playwright `notes: imports an Obsidian-like folder` (real core) |
| Extracts of a meeting (issue #947): "Choose a passage" in the transcript (checkboxes, Shift+Space for a range, never an aside) or a marked moment (Notes section) → "Save as an extract" with an optional title; listed in the meeting page's « Extraits » section and in the project's "Extracts" tab; found by Search (`extracts_fts`, `extract` hits, user's search only); copy or save as text with its context line, Markdown, or a `.khairan` meeting file of its own (password option, never a confidential meeting); rename, delete. Pointers to sentence ids (`extract_segments`, migration 024) plus the time range, remapped by time when a newer `.khairan` import rewrites the transcript; deleted with the meeting or when it becomes confidential. `khairan mcp` `list_extracts` (read-only, project filter). "Export the audio…" when the meeting's audio is kept (D-004): the extract's range cut from the kept file (asides already cut, sentences without audio cut out; `avconvert`/`afconvert` on macOS, `ffmpeg`/GStreamer/`opusdec` then the Opus encoder on Linux), never in the `.khairan` file nor the API | 🟡 not tried in the built app ("Save as…" windows) | `core::extracts_tests::*`, `meeting_audio::extract::tests::*`, `extract-audio.test.ts`, `mcp::tests::extracts_with_project_filter`, `cli::serveur_mcp_lecture_seule`, Playwright `save, rename, find and delete an extract, by keyboard only` (fake backend) |
| Correct a sentence by hand (issue #1025): pencil on a sentence of the transcript panel (not while listening), Enter to save, Escape to cancel; « Corrigée » mark with the transcribed text, « Rétablir le texte transcrit »; then an offer to add the new word to the vocabulary. `edit_segment` (`Core::edit_segment`, migration 025 `segments.original_text`): search (FTS trigger), extracts, exports, `.khairan` files, `khairan mcp` and a new summary read the corrected text; times, speaker and aside mark unchanged; the end-of-meeting re-transcription skips a corrected sentence; a newer `.khairan` file keeps the recipient's correction on a sentence it gives unchanged, and a merge recognises a corrected sentence by both texts | 🟡 not tried in the built app | `core::segment_edits_tests::*`, `live::tests::a_corrected_sentence_is_not_transcribed_again`, `share::merge_tests::a_sentence_corrected_by_the_recipient_is_not_merged_twice`, Vitest `segment-edit.svelte.test.ts`, `segment-edits.test.ts` |
| Speaking time per speaker (issue #1031): in the transcript panel, each speaker's share (whole percentages adding up to 100) and duration, with the total; computed in the interface from the transcript it shows (`lib/speakingTime.ts`, `SpeakingTime.svelte`), never stored nor sent: asides and echoes left out, a speaker's overlapping sentences counted once, a moment when several speakers talk split equally between them; « Moi » against « Eux » until the end-of-meeting diarization (the panel reloads the transcript when the meeting's status changes); follows a renamed speaker, a deleted sentence and the re-transcription; shown for confidential meetings, not in the summary, the exports or `khairan mcp` | 🟡 not tried in the built app | Vitest `speaking-time.svelte.test.ts`, Playwright `maquette/speaking-time.spec.ts` |
| Summary edited by hand (issue #1026): « Modifier » in the Summary section (the current version, not while listening) saves the Markdown text as a new version marked `edited` (`edit_report`, migration 026 `edited` on `report_versions` and `reports`); « Restaurer cette version » copies an earlier version as the newest (`restore_report_version`); « Régénérer » asks first when the current version was edited. Exports, the copy for chat and mail, `.khairan` files, `khairan mcp`, the vault export and the project status read the text. Not yet: decisions and actions do not follow the text, and a `.khairan` file does not carry the mark | 🟡 not tried in the built app | `core::report_edits_tests::*`, Vitest `report-tab.svelte.test.ts` |
| Chapters and suggested extracts (issue #1030): the summary job's block also carries `topics` (clock of a transcript line + title) and `moments` (from/to clocks + title), no extra AI call; anchored by `inbound::anchor` at the lines sent to the agent (asides and echoes never sent nor stored), a reference to no line dropped; `chapters`, `extract_suggestions` and `extract_suggestion_segments` (migration 028) owned by the summary (replaced when written again, kept by a hand edit or a restored version, cascade with their sentence). Transcript panel: table of contents (click jumps, plays when the audio is kept), headings; the meeting page's « Extraits » section: « Extraits suggérés » with Garder / Écarter (`keep_extract_suggestion` makes the extract, `dismiss_extract_suggestion`); Markdown export and the transcript's print/PDF carry the chapters; `.khairan` files carry them (`chapters`, by sentence position), not the suggestions. Confidential meeting: chapters from the local AI only (its schema has `topics`, at most 12, no `moments`), never a suggestion; becoming confidential drops both (chapters kept if already confidential) | 🟡 not tried in the built app; local AI not tried with a real model | `core::chapters_tests::*`, `report::tests::topics_and_moments_point_to_the_lines_sent_or_are_dropped`, `inbound::anchor::tests::*`, `share::tests::chapters_of_a_file_are_checked`, acceptance `daily_complete_compte_rendu_et_correlation`, `local_ai_writes_the_summary_and_nothing_else`, `confidential_daily_gets_local_chapters_and_no_suggestion`, Vitest `transcript-chapters.test.ts` |
| Sourced summaries (issue #1099): each `moments` item of the summary's block may carry `item` (`"d1"`, `"a2"`: 1-based position in the same block's `decisions` / `actions`), no extra AI call; `report.rs` anchors the range with `inbound::anchor::passage` and `save_summary` stores it in `decision_sources` / `action_sources` (migration 033, cascade on both sides) in the summary's transaction; a range outside the meeting, on asides or on deleted sentences is dropped (no source rather than a wrong one), positions are forgotten when the lists change (Markdown fallback, local AI self-check, a continued action keeps its slot but gets none). Written again: replaced (a kept action gets the new range); edited by hand, restored, made confidential: kept; a deleted sentence leaves its sources. An action noted while listening gets the sentences around it. `Decision` and `Action` carry an optional `source`; no new API command. UI: `SourceLinks` (▶ when the audio is kept + « Voir dans la transcription ») in the « Compte rendu » section (actions; a decision only when its text equals a decision row's), links only on Décisions & actions and the project page, highlighted sentences (`li.seg.source`) in the transcript panel. `khairan mcp` `list_actions`, `list_decisions`, `get_meeting` and `get_project` gain an optional `source` (also on a database not migrated yet, without it). The local AI's summaries get no sources by design | 🟡 not tried in the built app; local AI not tried with a real model | `core::sources_tests::*`, `db::tests::item_sources_migration`, `report::tests::{an_item_names_a_decision_or_an_action_by_position, moments_with_an_item_become_its_sources_in_transcript_order, old_moments_without_item_still_parse_and_are_no_source, the_markdown_fallback_forgets_the_items}`, `local_summary::tests::{rebuilt_lists_forget_the_moments_items, a_removed_decision_forgets_the_decision_items_only}`, `report::tests::split_continued_keeps_the_positions_of_new_actions`, `core::sources_tests::an_unmigrated_read_only_database_still_lists`, Vitest `sources.test.ts`, `report-sources.svelte.test.ts`, `transcript-sources-tab.test.ts`, `actions-page.test.ts`, `project-sources.test.ts`, Playwright `sourced-summaries.spec.ts` and the reel scenario |
| Meeting tags (issue #1034): free tags typed by the user (never proposed by the AI) under a meeting's title, and the tag button (« Étiquettes… ») on the selection bar of the Meetings list (add or remove on each); known tags suggested while typing; tag filter in the Meetings list and Search. `set_meeting_tags`, `tag_meetings`, `list_tags`, `tag` on `list_meetings` and `search` (migration 029 `meeting_tags`, case-insensitive, the first spelling kept). Vault `tags` header, `.khairan` `tags` (an import or merge adds the sender's tags), `khairan mcp` `search_meetings` `tag` filter and `tags` (confidential meetings still left out). Renaming or merging tags from Settings: not done | 🟡 not tried in the built app | `core::tags_tests::*`, `inbound::tags::*`, `export::vault_tests::the_meeting_s_tags_go_in_the_header`, `share::tests::tags_round_trip_and_only_ever_add`, `share::merge_tests::a_merged_file_adds_its_tags`, `db::tests::tags_migration_keeps_meetings_without_tags`, `mcp::tests::tag_filter_on_search_meetings`, Vitest `meeting-tags.test.ts` |
| A page per participant (issue #1035): `#/people/<key>`, opened from the people row under a meeting's title (`MeetingDetail.people`, filled by `Core::meeting_detail` only, so never by `khairan mcp`) and from the Search page (`find_people`). A person is a name of a meeting that took place: calendar or typed participant, named speaker, action owner (a speaker label is read as its name, an unnamed one is nobody), compared by `text::normalize`. Their meetings across projects (confidential ones included), open actions (late first), decisions of those meetings; two spellings merged by hand (`merge_people`, `separate_person`, migration 030 `person_merges`). No AI, nothing sent, no lookup elsewhere. Not decided yet: a list of everyone, « ask the AI about this person » | ✅ | `core::people_tests` (gathers across projects, links a meeting's people, merges and separates two spellings), `api::tests`, `mcp::tests::person_pages_are_absent_from_every_tool`, Vitest `person-page.test.ts` |
| Manual listening only; end of Teams call has no effect; voice stop | ✅ | `appel_teams_propose_sans_demarrer_et_arret_a_la_voix`, `daily_complete…` |
| CLI (ask, export, mcp, mcp call, listen, settings, policy-hook, serve, simulate) | ✅ | `crates/khairan-cli/tests/cli.rs` (binary as a subprocess), `listen::tests::*`, `mcp::tests::call_once_*` |
| Read-only MCP server | ✅ | `cli::serveur_mcp_lecture_seule` |
| `.khairan` files, step 1 (issue #539): one meeting exported to a file and imported on another install (already imported recognised, newer export updates it), API, CLI (`khairan export --format khairan`, `khairan import`) | ✅ | `share::tests::*`, `db::tests::shared_meetings_migration`, `cli::steno_file_to_another_install` |
| `.khairan` files, step 2 (issue #539): in the app, "Share as a Sténo file…" (transcript or not, save window), "Open a Sténo file…" (meeting list, ⌘K), confirmation window (project, confidential), imported meeting line, "Update" banner for a newer export; double-click on a file (macOS UTI `app.khairan.file`, Linux MIME type `application/x-khairan`), also while Sténo runs | 🟡 tested without a real double-click in the Finder or a file manager, nor a real `.deb` install | `share::tests::*` (saving, reading from a path, `api_open_from_a_path`), `opened::tests::*` (app), Vitest `steno-files.test.ts`, Playwright `fichiers .khairan` |
| Selection and bulk delete, step 1 (issue #552): checkboxes, "Select all" on the rows shown, Escape, action bar in the Meetings and Projects lists; one confirmation from the core's preview naming what is left out (live or planned meeting, unknown id; project with a live meeting when its meetings would be deleted), detach or delete the projects' meetings (deleting them asks to type how many, in the same window); API (`delete_meetings`, `delete_projects` and their previews), CLI `khairan meetings delete <id>… [--yes]` (the CLI has no projects command) | ✅ | `core::bulk::tests::*`, `api::tests::bulk_deletion_reads_bounded_ids`, `inbound::list::tests::ids_are_bounded_checked_and_kept_once_in_order`, `cli::meetings_delete_asks_for_yes_then_deletes`, Vitest `bulk-delete.test.ts`, Playwright `sélectionner deux réunions et les supprimer` (mock) |
| `.khairan` files, step 3 (issue #539): optional password. Container `STENOENC` v1 (`share/crypt.rs`): XChaCha20-Poly1305 of the whole zip, header (Argon2id costs, salt, nonce) as associated data, Argon2id 64 MiB / 3 iterations / 1 lane, costs bounded before any derivation; typed `PasswordRequired` error (code `password_required`: HTTP 422, Tauri `{message, code}`); share window checkbox with password and confirmation, password window when opening (retry, cancel); CLI `--password-file` | 🟡 not tried in the built app (save window, double-click on a protected file) | `share::tests::*` (protected files, `api_protected_file_with_the_export_costs` with the real costs), `serve::tests::a_protected_file_without_its_password_answers_its_code`, `cli::protected_steno_file_to_another_install`, Vitest `steno-files.test.ts`, `http-backend.test.ts`, Playwright `fichiers .khairan` (fake backend) |
| `.khairan` files, step 4 (issue #539): project files. `kind: "project"` (same container and version), `project.json` (share id and the `export_project` template), up to 2,000 meetings (zip entries raised to 2,100), `project_shares` (migration 018); export leaves out confidential and live meetings, named before writing (`preview_project_file`), refuses a confidential project; import into a new project (template narrowed as `import_project`) or an existing one, meetings already there not duplicated, newer exports updated on request, a later file of the same project recognised; API `preview_project_file`, `export_project_file`, `save_project_file`, `import_project_file` (inspection and opening through `inspect_meeting_file` / `open_meeting_file`, either kind); CLI `khairan export-project`, `khairan import` for both kinds; app: "Share the project (Sténo file)…" on the project page, "Import a project" confirmation window | 🟡 not tried in the built app (save window, double-click on a project file) | `share::project_tests::*`, `db::tests::shared_projects_migration`, `cli::project_steno_file_to_another_install`, Vitest `project-files.test.ts`, Playwright `partager un projet, puis importer un projet reçu` (fake backend) |
| `.khairan` files, step 5 (issue #539): merge a received meeting into an existing one. `merge_meeting_file` (`share/merge.rs` rules, `db/merges.rs`, migration 019 `meeting_merges` and `merged_from` on decisions, actions and references): both transcripts in wall-clock order without the sentences on both sides (the echo filter's rules within 10 s, the recipient's kept), the file's labels never mixed with the recipient's, its sentences placed on the recipient's recording clock; decisions and actions without duplicates (normalized equality, or 60 % of a text's 4-grams in one of the meeting's), links by URL, kept when the summary or correlation is written again; nothing of the meeting removed; target neither live nor planned nor with a summary being written, keeps its id, title, project and confidentiality, a file with an excluded title word only into a confidential meeting; the file's share id recorded (opened again it opens the merged meeting, a newer export merges only what the meeting does not have, also through `import_meeting_file` with `update` and project files); then the summary queued as `regenerate_report` (local AI only for a confidential meeting); `SharePreview.merge_candidates` (overlap in time, best first). CLI `khairan import <file> --merge-into <id>`; app: « Nouvelle réunion » / « Fusionner avec une réunion existante » in the import window (meeting at the same time preselected, recent meetings searchable by title), result message, update banner of a merged file. Project files are not merged meeting by meeting | 🟡 not tried in the built app | `share::merge::tests::*`, `share::merge_tests::*`, `db::tests::meeting_merges_migration`, `cli::steno_file_merged_into_a_meeting_of_another_install`, Vitest `steno-files.test.ts` (merging a received meeting), Playwright `fusionner une réunion reçue avec celle du même moment` (fake backend) |
| Selection, step 2 (issue #552): share the meetings or projects checked as one `.zip` of `.khairan` files (`share/archive.rs`, `core/share_selection.rs`): one file per meeting (or per project, with its meetings) written exactly as alone, stored, names made unique; transcripts chosen once, one optional password protecting each file on its own; confidential, planned or live meetings, confidential projects and unknown ids left out and named before writing (`preview_share_selection`), so are the meetings left out of each project's file; at most 500 files and 32 MB. Reading: 32 MB, 1,100 entries, only `*.khairan` entries read (folders, notes, `__MACOSX` copies ignored), an inner `*.zip` refuses the archive, 64 MB decompressed from the entries and 512 MB from their contents in all, each file checked as one received alone, an unreadable file listed with its reason; the password must open the first protected file. Import one transaction per file: the meetings into one project or none, each project into a new one or the one already imported from it, already there not duplicated, never merged. API `preview_share_selection`, `export_selection_archive`, `save_selection_archive`, `inspect_archive`, `import_archive`; CLI `khairan export-selection`, `khairan import <file>.zip`; app: « Partager… » in the selection bar, the share window listing what is left out, « Ouvrir un fichier Sténo… » taking a `.zip`, « Importer une archive » confirmation window. `.zip` is not registered with the OS | 🟡 not tried in the built app (save window, a `.zip` made by the Finder or a file manager) | `share::archive_tests::*`, `inbound::zip::tests::entries_are_listed_by_index_and_failed_reads_are_counted`, `cli::selection_archive_to_another_install`, Vitest `selection-share.test.ts`, Playwright `partager deux réunions en une archive, puis l’ouvrir` (fake backend) |
| Search performance (500 meetings, 150,000 sentences) | ✅ 16 to 75 ms | `cargo test -p khairan-core --release --test perf -- --ignored --test-threads=1` |
| Tauri app (commands, events, status bar, shortcuts) | 🟡 compiled and launched on Linux; native macOS menu never seen | command conformance test; manual run under Xvfb |
| UI (every screen in the plan) | ✅ | Vitest + Playwright (mock and real), screenshots `docs/screenshots/` |
| Swift sidecar | 🟡 builds on a Mac, unit tests green, also in CI's `macos` job; real capture tried by hand only | `cd audio/KhairanAudio && swift test` |
| Projects, step 1 (issue #116): grouping by hand, Projects tab, base context and format, filters, project at start | ✅ | tests `db::tests::projects_*`, `core::projects::tests`, `prompts::tests::report_with_project_context`, Playwright `projets` (mock and real) |
| Projects: privacy of what is derived from meetings (status, carried actions, runs in flight), atomic transitions and merges, policy reads that fail closed (issue #151) | ✅ | `core::privacy_tests`, `core::run_scope::tests`, `db::tests::no_swallowed_database_read`, `mcp::tests::confidential_replacements_and_counters_left_out` |
| Projects, step 21: calendar series linked to a project (sidecars give `series`; occurrences join the project when planned or linked at the start of listening) | ✅ | `core::projects::tests::calendar_series_join_their_project`, sidecar tests (`calendar::tests::mise_en_forme`, `ical`, Swift `CalendarTests`), Playwright `rattacher la série du calendrier` (mock) |
| Projects, step 20 (wave 4): voice and typed requests while listening in a project's meeting get the project's open actions (with checks), standing decisions and status, answered from them first | ✅ | `core::projects::tests::live_request_knows_the_project` |
| Projects, step 19 (wave 4): `khairan mcp` exposes projects (`list_projects`, `get_project` with status, checked actions and standing decisions) and a `project` filter (id or name) on `search_meetings`, `list_decisions`, `list_actions`; confidential projects read as missing. The Sténo skill can stick to one project | ✅ | `mcp::tests::projects_and_project_filter`, `cli::serveur_mcp_lecture_seule` |
| Projects, step 18: Search page filtered by project (full-text search and question to the AI) | ✅ | `core::projects::tests::questions_about_one_project`, Playwright `recherche limitée à un projet` (mock) |
| Projects, step 17: merge two projects (meetings, actions, decisions, documents, questions and base context follow; the target keeps its settings) | ✅ | `core::projects::tests::merge_two_projects`, Playwright `fusionner un projet dans un autre` (mock), `projets` (real) |
| Projects, step 16 (wave 4): whole project exported as one Markdown document (context, status, actions with checks, decisions, every summary) | ✅ | `core::projects::tests::project_exported_as_markdown`, Playwright `exporter tout un projet en Markdown` (mock), `projets` (real) |
| Note-vault automatic export (issue #942): opt-in `privacy.auto_export_vault`, readable name `<date> <title> [<short id>].md` safe on every system, YAML header, optional `[[wikilinks]]`, actions as tasks, replaced decisions said in the text; removal by short id (header naming another meeting kept); rename of a meeting or project rewrites the file; name collisions; format switch rewrites existing files | 🟡 not tried in a real Obsidian vault | `export::vault::tests::*` |
| Projects, step 15 (wave 4): questions to the AI about one project's meetings (search scoped to the project, its context and status added, its agent) | ✅ | `core::projects::tests::questions_about_one_project`, Playwright `question à l’IA sur les réunions d’un projet` (mock), `projets` (real) |
| Projects, step 14 (wave 4): overdue actions reminded by a notification when listening starts in a project's meeting (or one being listened to is attached to a project) | ✅ | `core::projects::tests::overdue_actions_reminded_when_listening_starts` |
| Projects, step 13 (wave 4): brief before a meeting (open actions with checks, overdue first; last meeting's standing decisions and open questions), on the project page and in a planned meeting's preparation, without AI | ✅ | `core::projects::tests::brief_before_a_meeting`, Playwright `brief avant la prochaine réunion` (mock), `projets` (real) |
| Projects, step 12 (wave 3): guided preparation of the base context (a few questions whose answers are added to it), shown for a project without context and on demand | ✅ | Playwright `préparer le contexte de base` (mock), `projets` (real) |
| Projects, step 11 (wave 3): decisions replaced or contradicted by a later meeting of the project, marked from the summary, undoable | ✅ | `core::projects::tests::replaced_decisions`, `report::tests::replaced_decisions_only_from_the_listed_ones`, `prompts::tests::report_with_carried_items`, Playwright `décision remplacée` (mock) |
| Projects, step 10 (wave 3): project status written by the agent, kept up to date after each new summary, with a base context update the user accepts or dismisses | ✅ | `core::projects::tests::project_status_rules`, `project_status::tests`, Playwright `état du projet` (mock), scenario (real, fake agent) |
| Projects, step 9 (wave 3): open actions checked by the agent, read-only, with evidence the user confirms or dismisses | ✅ | `core::projects::tests::action_check_rules`, `action_check::tests`, `db::tests::action_checks_migration_and_round_trip`, Playwright `vérifier les actions` (mock), scenario (real, fake agent) |
| Projects, step 8: project templates exported and imported as TOML (no repositories, connectors, documents), an import never widening the user's choices | ✅ | `core::projects::tests::project_template_round_trip`, Playwright `modèles de projet`, `projets` (real) |
| Projects, step 7: agent, model and reasoning effort per use for a project's meetings | ✅ | `core::projects::tests::project_agent_per_use`, Playwright `réglages d’un projet`, `projets` (real) |
| Projects, step 6: per-project settings that narrow the global ones (readable repositories, connectors, correlation, confidential, transcript retention) | ✅ | `core::projects::tests::project_narrows_repositories_and_connectors`, `confidential_project`, `correlation_and_retention_of_a_project`, Playwright `réglages d’un projet` |
| Projects, step 5: carry-over of open actions and questions into the next report ("Since last time"), restated actions not duplicated (`continues`) | ✅ | `core::projects::tests::open_items_carried_to_the_next_report`, `prompts::tests::report_with_carried_items`, `report::tests::restated_actions_are_not_created_again` |
| Projects, step 4: likely project preselected before starting and offered while listening; project picker in the menu bar panel; ⌘K "start listening in a project" | ✅ | `core::projects::tests::project_suggested_at_start`, Playwright `projet au démarrage`, `panneau de barre de menu : projet` |
| Projects, step 3: language per project (live transcription, retranscription, summary, consent message) | ✅ | `core::projects::tests::project_language_reaches_the_report`, acceptance `project_language_sent_to_the_sidecar`, Playwright `projets` |
| Notes outside meetings, typed (issue #1081, D-013): `memos` table with `memos_fts` and `memo_tags` (migration 032), title, Markdown body, tags shared with meetings, project, sticky confidential flag (as meetings: stays when the project is deleted, moved or made public), `list_memos`, `get_memo`, `create_memo` (refuses an empty note), `update_memo` (incl. `clearProject`), `delete_memo`, `set_memo_tags`, `export_memo`, event `steno://memos`; found by the user's own search only (`memo` hits, `memo_id`, never by the agent's searches); `khairan mcp` `list_notes` / `get_note` (a confidential note answers « note introuvable »); "Notes" section (second in the sidebar, after the "Today" home screen: sidebar order Today, Notes, Meetings, Projects, Decisions & actions, Live, Settings = ⌘1…⌘7, "New note" row with ⌘N, "Recent" list mixing notes and meetings; "Today" shows the day's meetings, notes and calendar events in time order with a capture field, open actions and recent notes, `routes/Today.svelte`, `lib/today.ts`, `lib/recents.svelte.ts`; search through ⌘K, the sidebar « Rechercher… » field or `/`), live-preview Markdown editor (CodeMirror 6: Markdown rendered in place off the cursor line, formatting bar, ⌘B / ⌘I / ⌘E / ⌘K (Ctrl on Linux and Windows), list continuation on Enter, `/` menu; `app/ui/src/lib/editor/`) with save while typing and on leaving, tags, project, search and project pages. References between notes and other content (#1092): `steno:` links parsed by `inbound/links.rs`, `memo_links` and `search_body` kept on every write (migration 034), confidentiality spreading from the cited content to the note, `find_link_targets` / `resolve_links`, export and MCP reading current titles (`export::render_memo_body`); in the editor, `[[` (notes) and `@` (every kind) menus with kind filters (Alt-←/→) and create-a-note-on-the-fly, chips with the target's current title (struck when deleted, « Plus dans le compte rendu » for an action or decision a newer summary replaced), open on click and edit on ⌘/Ctrl-click, « Mettre à jour les titres », and the reason shown when a cited target makes the note confidential. Performance (#1111): bodies kept out of the `memos` row (`memo_bodies`, migration 035), lists of summaries with keyset paging, saves that only redo what changed; budgets measured in release by `tests/perf.rs` (`#[ignore]`) on 10,000 notes, a 1 MiB note and 2,000 untitled 50 KB notes: a page of 50 / 200 summaries < 10 / 30 ms, a ranked search < 100 ms, a 4 KB save < 20 ms, the 1 MiB note < 300 ms (body) and < 50 ms (title), `[[` < 50 ms, the `@` menu's people < 10 ms once read on 5,000 meetings and 2,000 people (read again only after a write that may change a name, < 200 ms; #1116, #1147), a person chip after a note's autosave < 5 ms, `resolve_links` of 500 < 30 ms, its export < 200 ms, the MCP page at offset 5,000 < 50 ms, the one-time reindex < 5 s; on 50,000 notes and 500,000 references (#1147): a page < 10 ms, a ranked or global search < 250 ms, `[[` < 100 ms, a save adding a reference or making a note confidential < 5 ms (the confidentiality spread follows the citers by index), and the one-time reindex in short transactions that keep another process's write under 1.5 s. Known cost: the global search makes a snippet from each kept note's whole text, about 15 ms per 200 KB note that matches. Interface (#1111): **lists**: every list (Notes, Récents, Today, project page) reads summaries and patches only the changed row from `steno://memos`; a bulk event (`id: null`) reloads back to the first page; the Notes list pages by 50, a project's notes by 100 (« Afficher les notes plus anciennes »), a search shows the 200 best matches; a page emptied by patches while older notes remain reloads; the HTTP backend's resync dispatches a bulk `steno://memos` event. **Editor**: it never reads back its own save and skips the echo of it by the `writeId` it gave `update_memo` (`write_id` in `steno://memos`, #1139), never by `updated_at`; it keeps no full copy of the text per key; its save delay is 400 ms, growing linearly past 100,000 characters to 1.5 s from 500,000 (`memoSaveDelay`), and leaving saves at once. **`[[`/`@` menu**: it narrows the core's last answer locally through `lib/editor/linkMatch.ts`, a port of `link_match.rs`, `text::normalize` and `Hit::cmp` (the two sides must change together); it asks the core for 21 targets and shows 20. **Bounded scans**: 64 units before the cursor for a trigger; ±2,000 around it for chips; a whole line up to 20,000 units, past that backticks are read as plain text; `/` only within the first 64 units of a line. **Rendering limits** (`lib/editor/noteMarkdown.ts`): markup past 20,000 units of a block shows as plain text, and the `[[`/`@` menu can open there inside what would be code or a link; paragraphs over 16 lines are parsed in blocks, so emphasis or a link split across a cut renders differently, and so does a setext underline after more than 16 lines; lines containing `|` are never cut, nor are lines that can start a block (tables included). **Known costs** (per key): a 1 MiB table about 90 ms (100 KB: about 9 ms); a 1 MiB pipe-separated log about 8.5 ms; a note made only of headings, lists or quotes without blank lines about 21 + 50 ms, as before #1111; a 300 KB list right after a cut paragraph with no blank line about 53 ms (stock CodeMirror: 58); notes of identical lines up to 20 ms until the background parse finishes; a fully parsed 1 MiB note holds a syntax tree of about 33 MB, which stock CodeMirror also reaches once scrolled to the end, and opening one adds about 100 ms of idle CPU. **Wrapper checks**: the parser wrapper (`cutAware`) relies on undocumented `@lezer/markdown` behaviour and was checked against `@lezer/markdown` 1.8.3 and `@lezer/common` 1.5.7; the incremental-parse fuzz and the edit timings in `note-editor-preview.test.ts` fail if an upgrade changes it. The WebKit path of the background parse (`setTimeout`, no `requestIdleCallback`) is covered by Vitest only, as Playwright runs Chromium. « Cité dans » (#1094): `list_backlinks` reads `memo_links` by its `(kind, target)` index (a meeting's actions and decisions by a range, its extracts joined from `extracts`, a person's merged spellings compared as names), a page of 20, each snippet cut in SQL around the reference (`instr`/`substr` on the bytes) for the page's notes only, confidential notes by title only, main window only (not `khairan mcp`, not `get_meeting`); `links_changed` in `steno://memos` so an open list reads again only when what a note cites changed, on a deletion or a bulk event (`lib/backlinks.ts`, `Backlinks.svelte`: note page, meeting report, person page, project Notes tab, extract cards); budget in `perf.rs::backlinks_of_a_project_a_meeting_and_a_person` (first page with 20 notes of 1 MiB < 1 s, about 80 ms on a recent Mac). Not yet: dictation (#1083), rewriting with the local AI (#1084), shortcuts, automatic export, `.khairan` files | ✅ | `core::memos_tests::*`, the notes tests of `mcp` and `khairan-cli`, Vitest `memo-*.test.ts`, `notes-*.test.ts` (no revert on reload, save on leaving), `note-editor-*.test.ts`, `format-bar.test.ts` and `note-shortcuts.test.ts`, `core::links_tests::*`, `inbound::links::tests::*`, the `note-reference*` Vitest files, Playwright `maquette/today.spec.ts`, `maquette/notes.spec.ts`, `maquette/notes-editor.spec.ts`, `maquette/notes-references.spec.ts` and `reel/notes.spec.ts`, `perf.rs::ten_thousand_notes_stay_fast`, `perf.rs::fifty_thousand_notes_stay_fast` and `perf.rs::autocomplete_among_2000_untitled_50kb_notes` and `perf.rs::people_menu_among_5000_meetings` (release, `--ignored`); for the interface (#1111): Vitest `memo-patch`, `notes-list`, `today-reload`, `today-rail`, the `project-reload` and `project-paging` additions, `link-match`, the narrowing cases in `note-reference-menu`, `note-editor-preview` (perf guards, incremental-parse fuzz, `parseToEnd` on the `setTimeout` path), `memos-mock` and the `steno://memos` resync case in `http-backend`; Playwright `maquette/notes-perf.spec.ts`; for « Cité dans »: `core::backlinks_tests::*`, Vitest `backlinks` and `backlinks-section`, Playwright `maquette/backlinks.spec.ts`, `perf.rs::backlinks_of_a_project_a_meeting_and_a_person` |
| Note attachments (#1095): files in the data folder's `files/` named by their SHA-256 (same content stored once, removed as soon as no attachment uses it, never in the backups), rows in `memo_files` with their text in their own index `memo_files_fts` (migration 038), searched by the user's search only (`memo_file` hits grouped under Notes); `add_memo_file`, `add_memo_file_path`, `list_memo_files`, `delete_memo_file`, `save_memo_file`, `open_memo_file` (a private copy, documents and media only), `save_memo_archive` (`.zip` with the note and its files), `memo_files_usage` (shown in Settings → Privacy); served by the app's `stenofile:` scheme and `GET /api/files/<id>` (images inline, anything else as a download, `nosniff` and a sandboxing CSP); editor renders standalone inline images as block widgets and other files as chips (owner-checked against `list_memo_files`), handles drag-and-drop (routed away from the recording importer while a note is open), paste (files, auto-named screenshots, bare external URLs → `[domain](url)` without fetching), `/` menu & toolbar picker, bottom strip of files and external links, and `.zip` export; `khairan mcp` `get_note` lists names and sizes only. Budgets (debug, ten times local): adding or reading 20 MB never makes a read wait 2 s, a search over 1,000 attachments < 3 s | 🟡 not tried in the built app yet (save and open windows, `stenofile:`) | `memo_files::tests::*`, `inbound::file_name::tests::*`, `inbound::links::tests::file_addresses_are_read_apart_from_links`, the attachment tests of `mcp` and `serve`, `file_stream::tests::*`, `attachments.test.ts`, `note-attachments.spec.ts` |
| AI work about a note, groundwork (#1146, #1191, used by #1084, #1101, #1098): a run's `RunScope` holds the notes it is about (`notes`) and, with `khairan` ticked as a connector, the notes' revision it started at (`notes_rev`); jobs can belong to a note (`jobs.memo_id`, migration 039: one per type while pending or running, cancelled by note, removed with it); every write that makes notes confidential or deletes one (switch, project set, moved or merged, `links::spread` in any transaction, a confidential meeting or project created, `delete_memo`) cancels their jobs in its transaction (`privacy::memos_withdrawn`) and returns their ids (`Withdrawn::memos`, `deleted_memos`), so `Inner::stop_runs` stops their runs, local AI included; when one of them could have been read by an agent (public before, title or body not blank) it also raises `notes_rev` (`Withdrawn::notes_rev_raised`); answers written with `khairan` ticked carry `requests.notes_rev` and leave `replayable_requests` (follow-ups, summary prompt, `khairan mcp` `get_meeting`) once that revision goes up, and their meetings' agent sessions are forgotten; correlations and action checks written with `khairan` ticked carry `reports.correlation_notes_rev`, `report_versions.correlation_notes_rev` and `actions.check_notes_rev` (migration `042_correlation_notes_rev.sql`, #1191): once `notes_rev` moves on, they leave agent prompts, `khairan mcp` (`get_report`, `get_meeting`, `list_actions`, `get_project`, `search_meetings`), Markdown/vault exports and `.khairan` shares, forget their meetings' agent sessions, and are marked stale in the app (`ReportTab`, `ProjectDetail`) with a button to rerun correlation; the local AI's rule is on the job kind (`JobKind::runs_on_the_local_ai`: `report` and local note `rewrite_memo`); the quota backup never takes a confidential note's job | ✅ | `core::note_runs_tests::*`, `mcp::tests::stale_correlation_and_action_checks_are_hidden_from_mcp`, `core::run_scope::tests::a_note_run_is_touched_by_its_note`, `core::capabilities::tests::confidential_runs_reach_the_local_ai_only`, `model::domain::tests::only_summaries_run_on_the_local_ai`, Vitest `report-tab.svelte.test.ts` |
| Embedded meeting extracts in notes (#1093): `![title](steno:extract/<id>)` inserted via `/` (« Intégrer un extrait ») or `!@` autocomplete; rendered as CodeMirror 6 block cards (`StateField`, `lib/editor/extractEmbeds.ts`) showing title, meeting & date, plain-text sentences (`Speaker : text`, #1120) and ▶/⏸ playback (`t0 → t1` via `stenoaudio:` / `/api/audio/<id>`, living outside widget DOM in `lib/extractAudio.svelte.ts` so scrolling never interrupts playback); `get_extract` API command; deleted extracts show struck-through « Supprimé » and retention-emptied ones show « Ce passage n’est plus dans la transcription. »; Markdown export (`export::render_memo_body`) turns embedded extracts into a quote block followed by the meeting and date (withheld when confidential on a public note; asides and echoes never appear) | ✅ | `export::tests::embedded_extract_exports_as_quote_block_and_respects_privacy_and_retention`, `mcp::tests::get_note_renders_embedded_extracts_as_links`, Vitest `extract-embeds.test.ts`, Playwright `maquette/note-extract-embeds.spec.ts` and `reel/notes.spec.ts` |
| Meeting notepad on the notes editor (#1100): both the live notepad (`LiveNotepad`) and « Mes notes » on the meeting page (`NotesTab`) share the live-preview Markdown editor (`MeetingNotepad`, `lib/editor/meetingNotepad.ts`: formatting bar, `/` menu, `@`/`[[` references, no setext headings so `---` stays a divider, one line = one timestamped row in `notes`, marked moments with clock marker, editable label and « Enregistrer comme extrait », aside lock, Undo restoring a deleted line with its original time/kind/privacy via `restore_note`, silent remote merge on `steno://notes`); references to confidential or deleted items leave the computer only as « (élément confidentiel) » / "(confidential item)" (`export::hide_confidential_references`, `db::public_notes`) and are left out of agent/MCP searches (`db::search`, `MeetingFilter::public_only`) | ✅ | `core::notepad_tests::*`, `mcp::tests::notepad_references_to_confidential_items_are_hidden`, Vitest `live-notepad.test.ts`, `notes-reload.test.ts`, `meeting-notepad-editor.test.ts`, Playwright `maquette/maquette.spec.ts` (`notepad during the meeting`) and `maquette/meeting-document.spec.ts` |
| Remote agent assistant on notes (#1101, D-017): ✨ menu in `FormatBar` on public notes (whole note or current selection) to edit (`fix`, `clarify`, `shorten`, `expand`, `structure`, `translate`), suggest links (`link`, strictly from explicit public titles/names via `Db::safe_assist_link_candidates`, verified verbatim against the sent list and source text) or extract actions (`extract_actions`); runs as a queued `assist_memo` job on the configured remote `quick` agent (never local AI, disabled and refused on confidential notes, cancelled and dropped atomically if a note turns confidential mid-run); waiting proposals live in `memo_assists` (migration `043_memo_assists.sql`, never exposed by `khairan mcp`) and review in `MemoAssistPanel` with raw-Markdown per-hunk Accept/Reject tracked changes, tickable verified links and tickable checklist items, applied as a single undoable CodeMirror edit with `base_revision` check | ✅ | `assist::tests::*`, Vitest `assist-diff.test.ts`, `memo-assist.test.ts`, Playwright `reel/notes.spec.ts` |
| Note editor tools (#1174): in-note **Find & Replace** (`⌘F` / `Ctrl+F`, `NoteFindBar`, viewport-bounded CodeMirror 6 `ViewPlugin` in `lib/editor/noteTools.ts` with zero extra npm dependencies; searches reference labels without ever matching or rewriting `steno:` addresses; « Tout remplacer » in one undo step; opening from global Search via `/notes/<id>?find=...` jumps to the first match), **Outline** side panel (`NoteOutline`, hidden when the note has no ATX headings, skips fenced code blocks), and **word/character count** at the bottom of the note (switching to selection count when text is selected), all debounced for 500,000-character notes | ✅ | Vitest `note-tools.test.ts`, `memo-tools-ui.test.ts`, Playwright `maquette/notes-editor.spec.ts` |
| Pin, sort and duplicate notes (#1171): migration `044_memo_pins_and_sort.sql` (`memos.pinned_at` + dedicated indexes for pinned, created and title sort orders globally and per project); `set_memo_pinned` (local presentation only, never in `khairan mcp` or exports) and `duplicate_memo` (copies body, tags, project and confidentiality, unpinned); `MemoFilter.{sort, pinsFirst}` with keyset cursors (`MemoCursor.key`) and `MemoPage.pinned`; Notes list sort selector persisted in `localStorage`, « Épinglées » section in Notes and Project Notes tab, row context menu and editor `⋯` menu actions | ✅ | `db::memos::tests::sort_orders_and_pins_walk_their_indexes`, `core::memos_tests::pin_sort_and_duplicate_memos`, `perf::ten_thousand_notes_stay_fast`, Playwright `maquette/notes.spec.ts` |
| 30-day trash for deleted notes (#1169, D-018): migration `045_memo_trash.sql` (`memos.deleted_at`, `memos_deleted` index, active-note partial indexes `WHERE deleted_at IS NULL`); `delete_memo` soft-deletes non-empty notes into the 30-day trash (cancelling jobs and raising `notes_rev`, hidden from lists, Today, search, `[[`, tags, backlinks, exports and `khairan mcp`, references resolve as `deleted` until restored); `list_trashed_memos`, `restore_memo`, `permanently_delete_memo`, `empty_memo_trash`; maintenance pass purges expired trashed notes past 30 days silently and replaces backups within the minute; « Tout supprimer » empties the trash too; UI undo toast and « Corbeille » view (`MemoTrash.svelte`) at the bottom of Notes | ✅ | `db::memos::tests::trash_list_and_expiry_walk_memos_deleted`, `core::memos_tests::trash_hides_restores_purges_and_respects_all_readers`, `maintenance::tests::expired_trashed_notes_leave_the_db_and_backups_after_30_days`, `memo_files::tests::deleting_a_note_takes_its_attachments_and_their_files`, `mcp::tests::a_trashed_note_looks_unknown`, `perf::ten_thousand_notes_stay_fast`, Playwright `maquette/notes.spec.ts` |
| Nested note folders (#1221): migration `046_memo_folders.sql` (`memo_folders` with `parent_id`, `project_id`, `position`; `memos.folder_id`; indexes `memo_folders_parent`, `memos_folder`, covering `memos_place`); one tree of projects (and « No project ») holding nested folders, a note in exactly one place; a folder has no confidentiality of its own: a folder's project is its parent's, a note's folder is in its project, a move to a confidential project makes the notes confidential (spread, jobs cancelled, `notes_rev`), leaving one never makes them public; `list_memo_folders` (counts per folder and per root in one covering walk), `create_memo_folder`, `rename_memo_folder`, `move_memo_folder` (sub-folders and notes, trashed ones included, follow), `delete_memo_folder` (notes to the 30-day trash, restored at their project's root), `move_memo`, `create_memo` `folderId`, `MemoFilter.folderId` (sub-folders included); sibling names unique case aside, no `/`, 24 levels at most; a project merge moves its folders, a project deletion leaves them in « No project »; imports keep their folder paths, below a chosen folder when one is given (#1243: `import_memos` `folderId`, the import dialog's destination picker over the same tree, preselected to the place the list shows, « Importer des notes ici… » in the tree's menu; 5,000 notes in 500 sub-folders imported into a folder 20 levels deep in about 0.5 s, as into a root: `perf.rs::five_thousand_notes_imported_into_a_deep_folder`); `khairan mcp` `list_notes` `folder` filter and `folder` field, showing only folders a public note is in (never a confidential project's, never a folder of confidential notes only); budgets on 50,000 notes and 500,000 references (`perf.rs::note_folders_with_fifty_thousand_notes`): the tree < 60 ms (about 1.3 ms), a folder's page < 30 ms (about 1 ms), a note moved < 5 ms, a folder of 5,000 notes reordered or nested < 10 ms, moved to another project < 250 ms (about 25 ms), to a confidential one < 1 s (about 190 ms with about 900 citing notes flagged), deleted < 250 ms (about 30 ms). Known cost: moving a folder into a confidential project flags every note citing its notes through the spread, as making a project confidential does; in a test base where every note cites nine random older ones, the 5,000 oldest (most cited) notes flag most of the others in about 5 s. Interface: the « Dossiers » tree under « Notes » in the sidebar (`lib/components/FolderTree.svelte`, `lib/memoFolders.ts`, `lib/memoFolders.svelte.ts`): roots « Sans projet » then the projects, nested folders with their counts, WAI-ARIA tree keys (arrows, Home/End, Enter, F2, Delete), opened nodes kept in `localStorage`, create / rename / move (`selectDialog`, or drag and drop of a folder or of a list row) / delete with a confirmation, a confirmation before a folder makes its notes confidential; the Notes list filtered by the folder chosen and its sub-folders (chip with ✕, rows patched from `steno://memos` by the tree's sub-folders, « Nouvelle note » into the folder via `/notes/new?folder=<id>`, or into the project shown via `/notes/new?project=<id>`), « Déplacer vers… » in a row's context menu, the folder picker in the editor. Not yet: folders in exports (#1170) | ✅ | Vitest `memo-folders`, `folder-tree`, `notes-folder-filter`, Playwright `maquette/notes-folders.spec.ts`, `core::memo_folders_tests::*`, `db::memo_folders::tests::*`, `memo_import_tests::imported_notes_keep_their_folders`, `memo_import_tests::notes_go_into_the_chosen_folder_and_their_folders_below_it` (and the folder refusal, confidential and depth tests), Vitest `memo-import` (destination), Playwright `notes: imports into a folder` (real core), `mcp::tests::notes_show_their_folder_and_list_notes_filters_by_folder`, `mcp::tests::notes_are_read_from_a_database_without_folders`, Vitest `mock-memo-folders`, `perf.rs::note_folders_with_fifty_thousand_notes` |
| Notes synced with a folder on disk (#1245): core in #1270 (migration `047_memo_sync.sql`: `memos.uid`, `memo_sync_links`, `memo_sync_files`; `memo_sync::{format, plan, disk, run, worker}`: one `.md` file per note with a `khairan_id` front matter, Khairan → disk 2 s after a save, a full pass 3 s after start-up and after many notes change at once, conflict copies « … (conflit <date>) », deletions to the 30-day trash both ways, files removed into the vault's `.trash/`, the mass-deletion pause, confidential notes never written; commands `inspect_memo_sync_folder`, `link_memo_folder`, `unlink_memo_folder`, `list_memo_sync_links`, `resume_memo_sync`, event `steno://memo-sync`). Interface (PR 3): `pick_memo_sync_folder` (system picker, `null` outside the app); `lib/memoSync.ts` (which tree rows a link covers, `linkBlocker` with the core's refusals, `syncStatus`), `lib/memoSync.svelte.ts` (links store fed by `steno://memo-sync`, read again on `steno://memos` `id: null`; unlink, resume); « Synchroniser avec un dossier… » / « Délier le dossier… » in the tree's menu (disabled with the reason for « Sans projet », a confidential or archived project, a place inside or holding a link) and `MemoSyncDialog` (picker or path, names and sizes read, the git warning); a badge on linked rows (state in its title and the row's name, conflict count); `MemoSyncBanner` above the Notes list of a synced place and in Settings (files gone at once: « Reprendre » = `restore`, « Mettre à la corbeille » = `trash`; folder missing: « Réessayer »; confidential project; conflicts); « Garder synchronisé avec ce dossier » in the import dialog for a folder (creates a note folder named after it at the destination, then links it; refused at a synced destination or in a confidential project); Settings → « Dossiers synchronisés » (`routes/settings/NotesSyncSection.svelte`). Live detection (#1273, `memo_sync/poll.rs`): every 5 s the heartbeat owner walks each link for names, sizes and modification times only, reads a file once it settled, counts a file gone after a 4 s grace, and passes those files through the same reconcile (`Scope::Paths`), the mass-deletion guard counting removals spread over several polls. Linking a folder that already holds files (PR 4): the ids written back are flushed by batches of 500 (one `F_FULLFSYNC` per batch on macOS instead of one per file) and the new notes inserted 50 to a transaction: 10,000 files of 4 KB linked in about 5.5 s on an M-series Mac, down from 79 s. File format as a stable contract: `docs/contracts.md` « Linked folder files ». Budgets on 10,000 linked files (`perf.rs::ten_thousand_linked_files_stay_fast`, `polling_ten_thousand_linked_files`): linking < 30 s (about 5.5 s), a full pass with nothing changed < 300 ms (about 40 ms), a poll with nothing changed < 150 ms (about 15 ms), a poll applying one edit < 1.5 s (about 0.1 s), a save's pass < 100 ms (about 45 ms), and the notes budgets of #1111 with the link in place. Obsidian wikilinks (#1276, migration `048_memo_wikilinks.sql`, command `resolve_wikilinks`): chips showing the text as typed (`editor/references.ts`, `chipsIn`), « Cité dans »; 500 names among 10,000 files in about 2 ms, « Cité dans » of a note 5,000 others name in about 6 ms. They follow a note renamed or moved in Khairan (#1279, `memo_sync::renames`, migration `049_wikilink_renames.sql`, command `update_renamed_wikilinks`): 15 s after the last rename, without asking up to 10 notes, else a notification and a banner (Notes list, Settings) with « Mettre à jour » / « Laisser »; the pass of a note 5,000 others name takes about 55 ms, writing the 5,000 about 1 s. Not done: embeds (`![[Name]]`), and the `[[` menu still inserts a `steno:` link (#1279, second part). Attachments, both ways (#1277): files embedded by a synced note become its attachments (`memo_sync::embeds`, migration `050_memo_embeds.sql`), and files attached in Khairan are copied to the folder and cited there by a relative path, the note keeping its `steno:file/<id>` (`memo_sync::attachments`, migration `051_memo_sync_attachments.sql`). Not tried in the built app on a Mac yet (whether macOS asks for access to a linked folder in `~/Documents` at the next start) | 🟡 not tried in the built app on a Mac yet | `memo_sync::*` (core tests, among them `an_id_written_back_and_lost_to_a_power_cut_is_written_again`, `linking_a_folder_writes_every_id_back_over_several_batches`, `wikilinks_tests` and `renames_tests`), Vitest `memo-sync`, `memo-import` (sync checkbox), Playwright `maquette/notes-sync.spec.ts` (link from the tree with the git warning, « Sans projet » and confidential project refused, paused deletions resumed and trashed, unlink from the tree and from Settings, import kept in sync, axe on the banners in light and dark), `maquette/a11y.spec.ts` (`settings-notes-sync`) |
| Several notes at once (#1242): in the Notes list, ⌘/Ctrl-click toggles a note, ⇧-click selects a range from the anchor (the note clicked last, else the one open), ⌘/Ctrl+A every note shown, Esc clears, « Sélectionner des notes » shows the checkboxes; `SelectionBar` with « Mettre à la corbeille » (confirmation with the count) and « Déplacer… » (the destinations of #1221). `createRowSelection` (`selection.svelte.ts`): one subscriber per row, so a change re-renders only the rows whose state changed. Core `delete_memos` and `move_memos`: one transaction and one `steno://memos` per call of up to 1,000 ids (the interface splits a longer selection), each note under the rules of `delete_memo` / `move_memo`. The project page's « Notes » tab has no selection yet | 🟡 not tried in the built app yet | `core::memo_folders_tests::several_notes_*`, `api::tests::several_notes_are_trashed_and_moved_in_one_call`, `perf::ten_thousand_notes_stay_fast`, Vitest `row-selection.svelte.test.ts`, Playwright `maquette/notes-selection.spec.ts` |
| The meeting page as one document (notes first, PR 2): « Mes notes », « Compte rendu », « Extraits » and « Demandes » scroll on one page (no tabs); the transcript opens in a side panel (`routes/meeting/TranscriptPanel.svelte`) beside the document from 760 px of page width, over it below, expandable, closed by ✕, Escape or Back; opened by the « Transcription » toggle, a summary source, or a note's time (`?tab=transcript&at=<RFC 3339 time>`, `lib/segmentAt.ts`); every old `?tab=` link keeps its meaning | ✅ | Vitest `segment-at.test.ts`, `meeting-target.test.ts`, Playwright `maquette` meeting specs |
| Projects, step 2: projects suggested from recurring titles in the history, reviewed then attached in bulk | ✅ | `core::projects::tests::suggestions_from_the_history`, `text::tests::series_name_*`, Playwright `projets suggérés` |

## 5. Tests

Everything below must stay green. The test counts grew a lot after the handover: run
the commands rather than relying on numbers here.

| Command | Contents |
|---|---|
| `cargo test --workspace` | Rust: unit (core, app), functional (CLI as a subprocess), acceptance (full pipeline with the fake agent), command conformance |
| `cargo test -p khairan-core --release --test perf -- --ignored --test-threads=1` | search performance |
| `cd app/ui && npm run test:unit` | Vitest: formatting, markdown sanitizing, router, pure logic |
| `cd app/ui && npm run test:e2e` | Playwright: `maquette` project (UI + fake backend) and `reel` project (UI → `khairan serve` → core → fake `claude` → SQLite) |
| `make test` | all of the above |
| `swift test` (in `audio/KhairanAudio`) | protocol, vocabulary correction, spelled-out letters, segmenter, hallucination filter, calendar, utilities (macOS only; CI's `macos` job, when macOS code changes) |

Test tools:
- `fixtures/daily-45min.jsonl` (regenerable with `fixtures/generate.py`) with `fixtures/expected.json`;
- `fixtures/fake-bin/claude`, which mimics `claude -p --output-format stream-json`, `--version` and `mcp list`, and **actually** calls the hook declared in `--settings`;
- `fixtures/fake-bin/codex`, which mimics `codex exec --json` (prompt on stdin, last message written to `--output-last-message`), `--version` and `mcp list`, resumes a thread with `exec … resume <thread>` (refusing `--sandbox` and `-C` after `resume`, like the real CLI), and refuses to run without `--sandbox read-only`, `--disable apps` and `-c mcp_servers={}`; tests point `CODEX_HOME` at a temporary folder so models come from a made-up `config.toml`;
- `khairan replay <fichier> --speed N`, the sidecar simulator: it announces the Teams call then waits for `start`.

On a Mac, for the e2e tests: `cd app/ui && npx playwright install chromium` once.

## 6. Remaining work (by priority)

### P0 — Phase 0 on a Mac (details in `docs/spikes.md`)

Status on 30 November 2026, from the maintainer's runs on a Mac: S1 passes with Teams and Slack
(Zoom still to do), S3 with Claude Code (Codex validated live later, D-007), S4 passes, S2 is mostly fine
(latency and French/English mixing are not right yet). S5 was measured on 4 December 2026: 35 MB
at idle once windows are created on demand and destroyed when left hidden (174 MB before, 939 MB
after a day of meetings). The list below keeps what each spike covers.

1. ~~**Compile the sidecar**~~: done, `swift build -c release && swift test` pass on a Mac
   (FluidAudio is pinned to 0.18.x in `Package.swift`). Points still marked `À VÉRIFIER`
   (to verify) in `audio/KhairanAudio/README.md` need a real call to confirm.
2. **S4** (work Mac, MDM): if system audio is blocked, stop and report it.
3. **S1**: Teams capture, then **Slack (huddle) and Zoom**, **launched from Khairan.app**, to check that the permission covers the sidecar. Plan B: capture in Rust in the main process (`objc2-core-audio`), with the same protocol.
4. **S2**: French transcription quality and latency (< 1 s per sentence).
5. **S3**: `khairan doctor --live` with the real Claude Code then Codex:
   - are the account's connectors available in `-p`?
   - are the Codex options (`-c mcp_servers={}`, `exec resume`) valid? Answered by the maintainer's live run on 2026-12-11: Codex is supported (D-007, `Codex::support`).
6. ~~**S5**~~: idle RAM < 120 MB, passed (35 MB). Models are loaded on `start` and released on `stop`; `KHAIRAN_PRELOAD_MODELS=1` preloads them. Still to look at: webview growth over a day, memory the sidecar and the core keep after a meeting (`docs/spikes.md`).

### P1 — App checks on macOS
- `make install`, then the first-run wizard end to end.
- **Status bar**: clicking opens the native menu, labels follow the state (« ● Écoute en cours — … » "Listening —", « Appel Teams détecté : … » "Teams call detected:"), the « ● » appears next to the icon (« ‖ » and « ⏸ En pause — … » "Paused —" while paused), the « Réunion confidentielle » ("Confidential meeting") checkbox works.
- Global shortcuts (#1082): ⌃⌥S, ⌃⌥Space held (aside, with press and release events), ⌃⌥N, ⌃⌥M. Set with a key recorder in Settings (`ShortcutRecorder.svelte`, rules in `shortcuts.ts`, a port of `settings/shortcut.rs` kept identical by `fixtures/shortcuts/rules.json`): one or two modifiers and a key (Tauri plugin), or the same modifier twice (`Alt+Alt`, watched by the sidecars through the `hotkeys` command). macOS needs Accessibility for a double press; Linux X11 only; Windows no permission (a lone Alt or Win tap keeps its system effect). 🟡 double presses not tried on a real Mac, Linux X11 desktop or Windows machine.
- macOS notifications. Clicking a notification that carries a route (answer ready, report…) opens Sténo on it (`app/src-tauri/src/notify.rs`: on macOS, one `NSUserNotificationCenter` delegate for every notification, so an ignored notification keeps no thread or timer; D-Bus on Linux).
- Dock: the icon appears when the window is open and disappears when it closes (`ActivationPolicy`).
- Signing: `make install` signs with the local identity "Khairan Local Signing" (scripts/local-signing.sh); the signing requirement (identifier + certificate) is stable, so TCC permissions survive from one build to the next. When signed ad hoc, the app lost them on every build. The key is imported without pre-authorizing `codesign` (macOS asks at each signing: any app signed with it would get Sténo's permissions); the older "Steno Local Signing" identity, which `codesign` could use silently, is deleted at the next install along with its TCC grants (`tccutil reset All app.getsteno.steno`). Not tested on a Mac yet.
- Audio feedback when a command is detected (`afplay`): must never be injected into the Teams audio.

**Local AI for the summaries (#507, supported in 1.0 by D-007)**: `local` adapter and `khairan-llm` helper
(llama.cpp), catalogue of downloadable models (`agent/local-models.json`, checksum verified),
capability gating (`agent_capabilities`: greyed-out buttons with their reason, API refusal
`Unavailable` / HTTP 409, voice commands refused, native menu), doctor estimate. Verified on
Linux x86-64 (CPU) and on an Apple M4 Max (Metal, #1007): `make llm` / `make app` build the
helper with Metal (system frameworks only), the helper of the installed app runs under the
hardened runtime with `Khairan.entitlements` as it is, the 3B model downloads from the catalogue
with its checksum checked, and the 45-min daily is summarized in 0.8 min (about 1,140 tokens/s
read, 69 written, 1.9 GB peak `footprint`, little CPU): `docs/local-model.md`, "Apple Silicon".
The helper no longer writes llama.cpp's Metal start-up log (about 50 lines) to stderr, which the
core keeps in its errors. Not measured yet (they do not change the 1.0 level): app responsiveness
while a summary runs, a base M1 / M2, and the 8B default model.
Confidential meetings and projects (D-001): summary by the local AI only, setting
`privacy.confidential_local_summary` (on by default), local-only runs checked on the resolved
adapter right before they start (`confidential_meeting_summary_is_local_only`,
`core::capabilities::tests::confidential_runs_reach_the_local_ai_only`).

### P2 — Features to refine
- Wake word: tune the verbs and variants on real Parakeet transcripts, and run through the voice test on the Voice screen on a Mac.
- Diarization: matching speaker turns to `them` segments, suggested renaming (« Marie ? ») to validate in the UI.
- Prompts (`crates/khairan-core/src/prompts.rs`, `agent/playbooks/`): to adjust on real answers (`TL;DR` format, final JSON block of the report and of the correlation).
- `gemini`, `opencode`, `grok`, `antigravity` (experimental, D-007 and D-008): check the options on the installed versions, then update `docs/adapters.md`. If a CLI can block MCP tools by pattern, set `tool_deny_list: true` and translate the policy.
- ~~Pause / resume listening~~: done (`pause_meeting` / `resume_meeting`, `LiveState.state = "paused"`).
- ~~Clicking a notification → open the answer; "last 5 answers" in the native menu~~: done (`notify.rs`, `tray.rs`).

### Notes left by the UI work (non-blocking)
- ~~`get_settings` still returns `audio.end_grace_s` (obsolete, ignored)~~: removed (older saved settings still load).
- `steno://navigate` is not emitted by `khairan serve` (only by the Tauri app). The UI subscribes to it without depending on it.
- In simulation, there is only one speaker « Eux » ("Them"): no diarization without audio. The duration is 0 min because of the accelerated replay.
- In HTTP mode, `openMain(route)` changes the route within the page and `openExternal` opens a tab.

### Agents, models, devices: to verify on a Mac
- **Antigravity** (`agy`) and **Grok Build** (`grok`):
  - options written from the official docs, never run (see `docs/adapters.md`);
  - to verify: `agy -p … --output-format json`, the actual shape of `grok`'s JSON output, the `--disallowed-tools` syntax, and `--effort` depending on the model.
- **Claude Code**: verify `--effort` on the installed version.
- **Codex**: verify that `-c model_reasoning_effort=…` is accepted by `codex exec`.
- **Devices**:
  - microphone selected with echo cancellation (`kAudioOutputUnitProperty_CurrentDevice` on `inputNode`);
  - switching microphone while listening;
  - AirPods connected then disconnected (`device_missing` fallback);
  - signal played on the selected output;
  - `khairan-audio --list-devices`.
  - Full list in `audio/KhairanAudio/README.md`, items 16 to 20.

### Design v2: to verify on a Mac
- Native translucency: the sidebar at ~60% opacity over the "sidebar" material, legibility depending on the wallpaper, active or inactive window, and the transparent `#/tray` panel over the "popover" material (`tauri.conf.json`: `transparent`, `windowEffects`, `macOSPrivateApi`).
- Sidebar icon rail (#1110): collapsing the sidebar (⌘\ / Ctrl+\ or the button) leaves a 56 px rail
  (`--rail-w` in `Shell.svelte`: search, live link or call offer, new note, section icons with tooltips,
  live dot and pending-requests badges, update badge and start/stop in the footer); « Récents » and the
  settings sub-sections are hidden; the hover peek is gone. In a window too narrow for the full sidebar
  (zoomed text) the rail shows and its button opens the sidebar over the content (Escape closes). Saved
  choice keeps its key `steno.sidebar.collapsed`. ✅ in tests (Vitest `sidebar.test.ts`, Playwright
  `maquette`); to verify on a Mac:
  - window buttons clearance and window drag area at the top of the rail;
  - ⌘\ on an AZERTY keyboard.
- View Transitions in macOS 14.2+ WebKit.
- App icon (Settings → Profile, `app_icon.rs`): the Dock shows the chosen icon as soon as it is
  saved and after a restart (it is applied at start), including after the Dock icon goes away and
  comes back with the main window (`ActivationPolicy`); "Sténo" (or "Match theme" with the Sténo
  theme) restores the bundle's icon. Only type-checked for `aarch64-apple-darwin` so far.
- Colour themes (Settings → Profile → Theme) with the translucent sidebar (`native-vibrancy`): the
  sidebar keeps the theme's tint over the desktop, in light and dark.
- Playwright test of the ⌘K palette (`maquette.spec.ts`, ↑↓ navigation): an isolated failure was seen once, then it passed more than 30 times. If the failure comes back, look for what closes the palette right after a navigation (focus loss, view transition).

### P3 — Team and polish
- ~~Team configuration: write a starter TOML (service vocabulary, verbs, exclusions).~~ Done: `docs/team-settings.example.toml`, checked by `settings::tests::team_settings_example_imports`; README → "Team settings".
- ~~GDPR consent: information notice for participants.~~ Done (#1009): detailed notice in French and English, copied from Settings → Privacy with the user's retention settings (`app/ui/src/lib/participantNotice.ts`); README → "Telling participants".

## 7. Useful commands

```bash
make test                     # all tests
make serve                    # UI + real core in the browser: the address it prints (http://127.0.0.1:4180/?backend=http&token=…)
make simulate                 # sample daily through the whole pipeline, text output
make dev                      # Tauri app in development (simulated sidecar, fake agent)
make install                  # on a Mac: build, sign, install Khairan.app + CLI + models
khairan doctor [--live]      # diagnostic
KHAIRAN_HOME=/tmp/x khairan … # isolated data folder
RUST_LOG=debug                # verbose logs (app: ~/Library/Application Support/Khairan/logs/)
                              # every variable: docs/environment-variables.md
```

## 8. Known pitfalls

- `tauri-build` requires `app/src-tauri/binaries/khairan-audio-<triplet>`. On Linux,
  `make sidecar-placeholder` creates a placeholder; on a Mac, `make sidecar` copies the Swift binary.
- In debug, the app loads the UI from Vite (`http://localhost:5173`): run `npm run dev` in
  `app/ui`, or use `make dev`.
- UI dates tolerate non-ISO values: due dates come from the AI (« vendredi », "Friday").
- The policy hook is the current executable (`current_exe()`): if the app is moved
  during an agent run, the request fails cleanly (tool denied).
- A child process started by a test must have stdout/stderr set to `null`, otherwise the
  `cargo test` pipe stays open after a failure.
- Rename to Khairan (#1193, #1194): the webview's storage (`localStorage`) belongs to the bundle
  identifier, which went from `app.getsteno.steno` to `app.khairan.app`. A 1.x install updated to
  Khairan starts with an empty one: the unsent home draft (`steno.home-draft`), open tabs, list
  sort orders, collapsed panels, recent palette items and dismissed banners are lost once (the
  settings, the notes and the meetings live in the core's database and are kept). The old storage
  is left where it was (macOS: `~/Library/WebKit/app.getsteno.steno/WebsiteData/Default/<salted
  origin hash>/<hash>/LocalStorage/localstorage.sqlite3`; WebKitGTK and WebView2 keep theirs under
  folders named after the old identifier too) but is not migrated: copying another identity's
  WebKit or WebView2 profile relies on undocumented, engine-version-dependent layouts (salted
  origin hashes, SQLite WAL files, profile locks), must happen before the first webview of the
  process exists, and cannot be tested in CI. Anything that must survive such a change belongs in
  the core's database, not in `localStorage`. The launch-at-login entry registered under the former
  name (`Steno`) is replaced at start (`app/src-tauri/src/autostart.rs`).
- Sténo 1.x's `Steno.app` left next to Khairan.app (macOS: dragged from the .dmg, or still open
  when `install.sh` / `make install` ran): the Today screen offers to move it to the Trash
  (`crates/khairan-core/src/old_app.rs`, `OldAppNotice.svelte`). Only a bundle whose `Info.plist`
  says `app.getsteno.steno`, only on the user's click, never while one of its processes runs
  (`/bin/ps`; it is never quit), through `NSFileManager trashItemAtURL` (`app/src-tauri/src/trash.rs`),
  then its `Steno.plist` login item is removed. A login item the user added by hand in System
  Settings → Login Items is not touched (it needs Apple events, which the app is not entitled to).
