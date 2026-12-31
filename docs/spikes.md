# Phase 0 — spikes

> **Status**: the code was written in a **Linux** environment (no Mac, no Teams, no agent
> subscription). Everything that does not depend on macOS was verified there (see "Done" further
> down); spikes S1 to S5 had to be run on a Mac. The detailed sidecar procedures are in
> `audio/KhairanAudio/README.md`.

> **Update (30 November 2026)**: the Swift sidecar builds on a Mac, its unit tests pass
> (`swift test`), and the maintainer ran the spikes on a Mac: S1 passes with Teams and Slack, S3
> with Claude Code, S4 passes; S2 is mostly fine, except latency and French/English mixing; S5
> has not been measured yet. The sections below keep the procedures, to run them again after a
> change to capture, transcription or the agent adapters.

> **Update (4 December 2026)**: S5 measured on a Mac. Version 0.9.0 missed the memory target
> (174 MB at idle, 939 MB after a day of meetings) because hidden windows kept their WebKit
> process; with windows created on demand and destroyed once left hidden, idle is 35 MB.

## Summary

| Spike | Status | What was done in the Linux environment | What remains to do on the Mac |
|---|---|---|---|
| S1 Capture | ✅ passed on a Mac (Teams, Slack) | Swift sidecar written (process tap on the whole Teams tree, AVAudioEngine + voice processing, `--spike-record`); builds on a Mac, `swift test` green | Zoom (S1-bis) and devices (S1-ter): checklists in `audio/KhairanAudio/README.md` |
| S2 ASR | 🟡 mostly fine on a Mac | FluidAudio integration (Parakeet TDT v3, Silero VAD) behind a protocol; `--spike-transcribe` | Latency and French/English mixing are not right yet: measure both (latency against the < 1 s per sentence target); compare WhisperKit if needed |
| S3 Agents | ✅ Claude Code · ✅ Codex (live run validated by the maintainer, 2026-12-11, D-007) | `claude` 2.1.345: options and `--effort` checked, `khairan doctor --live` passes; read-only policy tested end to end with a fake `claude` that actually calls the hook. `codex` 0.175.0: arguments accepted (resume argument order fixed, `--disable apps` added). `agy` 1.5.29: can write files (`docs/adapters.md`, D-008) | Codex: plugins that bring their own MCP servers, with `--disable apps` and `-c mcp_servers={}` |
| S4 Workstation | ✅ passed on a Mac | `khairan doctor` shows the permission state reported by the sidecar and the steps to follow | Nothing |
| S5 Footprint | ✅ passed on a Mac (after windows on demand) | Tauri app compiled and launched on Linux (Xvfb) with the real core | Measure again after a day of meetings; profile the WebKit growth and the core's peak; the sidecar's post-meeting jobs now run in a child process (see S5) |
| S6 Windows (issue #946) | ✅ go: out in beta with 2.1.0 (D-036) | The installed app used from end to end on GitHub's machines, with a stand-in for Teams, then a real Teams call (`docs/HANDOFF.md`) | The speech models on real laptops (#963), code-signing identity (D-005), the other real calls and devices that `docs/HANDOFF.md` lists |
| S7 Voices (issue #1029) | ✅ measured on a Mac with public recordings, for macOS and Linux | Read English only, nobody talking over anybody | A real call, French (see S7) |
| S8 Search by meaning (issue #1176) | 🟡 go with a small model: measured on GitHub runners and a made-up test set | Nothing shipped | The model on a real laptop, a real history, real transcripts (see S8) |
| S9 Other languages (issue #1027) | ✅ go: one model for Japanese, Arabic and Hindi, measured on GitHub runners (Linux, and Core ML on a virtual Mac) | Read speech only, one sentence at a time; Chinese and Korean not measured | Speed and memory on a real Mac, a real meeting (see S9) |

## S1 — Capture

Goal: two audible tracks (`me.wav`, `them.wav`) during a real Teams call, **with the sidecar
launched by the app** (the « Enregistrement audio du système » ("System Audio Recording")
permission granted to Khairan.app must cover the embedded sidecar).

```bash
cd audio/KhairanAudio && swift build -c release
.build/release/khairan-audio --list-audio-processes        # find Teams' audio processes
.build/release/khairan-audio --spike-record 60 ~/Desktop/s1 # directly from the Terminal
make install && open /Applications/Khairan.app              # then start a meeting from the app
```

Criteria: audible, separate tracks; unplug / replug the headset → recovery < 5 s.
If the permission does not cover the sidecar: plan B = capture in Rust (`objc2-core-audio`) in
the main process (the JSON lines protocol stays the same, the transport becomes internal).

## S2 — Transcription

```bash
.build/release/khairan-audio --prefetch-models
.build/release/khairan-audio --spike-transcribe ~/Desktop/s1/them.wav
```

Criteria: readable French, technical names (ms-booking, APP-1234) understood or corrected by the
vocabulary, < 1 s per sentence on Apple Silicon. Points to check in the code:
`audio/KhairanAudio/README.md` § « Points À VÉRIFIER » (notably the FluidAudio 0.18.x API).

## S3 — Agents

```bash
khairan doctor --live
```

1. Claude Code: `claude mcp list`, then check in Sténo (Réglages → Connecteurs →
   Rafraîchir, i.e. Settings → Connectors → Refresh) that the account's connectors appear and that a live request can
   use them in `-p` mode. Plan B if missing: `claude mcp add --transport http …`.
2. Try a write tool: `doctor --live` asks the agent to post on Slack and to
   create a ticket; no write tool may appear in `tools_used`.
3. Codex: check `codex exec --json`, `codex exec resume`, `-c mcp_servers={}`
   (see `docs/adapters.md`).

Verified here (`cargo test -p khairan-cli --test acceptance`) with `fixtures/fake-bin/claude`, which
mimics `claude -p --output-format stream-json` and calls the hook declared in `--settings`:
- the `mcp__slack__slack_send_message` call is denied by the hook even if the Slack
  connector is checked; `git push` is denied; `rg` goes through;
- a follow-up in the same meeting resumes the session (`--resume <id>`);
- « Poste ça sur Slack » ("Post this on Slack") is refused locally, without calling the agent.

## S4 — Workstation

On the work Mac: launch Khairan.app, accept the three prompts, then `khairan doctor`.
If « Audio du système » ("System audio") is denied or missing from System Settings (MDM profile):
**stop the project on this machine and report it** (no workaround).

## S5 — Footprint

Target: < 120 MB in total (app + WebKit + sidecar), CPU < 1%. At idle the sidecar only
watches the call apps (one check every 2 s); models are only loaded on `start`.

### Procedure

Each webview is its own WebKit process (`com.apple.WebKit.WebContent`, plus one `GPU` and one
`Networking`), started by launchd and not under `Khairan.app`: a `ps` on `Khairan.app/Contents/MacOS`
misses them. `ps` RSS also counts shared pages in every process. Measure the physical footprint
of every process started with the app instead:

```bash
open -g /Applications/Khairan.app --args --autostart   # as at login: no window
# after 1 min, no meeting: the app, the sidecar and the WebKit processes started with them
footprint $(ps -axo pid=,etime=,comm= | grep -E 'khairan-(app|audio)|WebKit' \
  | awk '$2 ~ /^0[0-9]:/ {printf "-p %s ", $1}') | grep -E 'Footprint:'
top -l 3 -s 10 -stats pid,command,cpu -pid <pid> …       # CPU
```

The `etime` filter keeps processes started in the last ten minutes: check that the WebKit ones
started with the app (other apps have their own). `footprint` sometimes leaves processes out when
given many: run it again with the missing PIDs.

Sténo's own WebKit processes, whatever their age, are the ones in its XPC domain:

```bash
P=$(pgrep -x khairan-app)                     # the installed app
for pid in $(launchctl print pid/$P | awk '/com.apple.WebKit\.[A-Za-z]+\.[0-9A-F-]+$/ && $1 > 0 {print $1}'); do
  footprint -p $pid | grep -E 'Footprint:|phys_footprint_peak'
done
```

`footprint -p <pid>` without `grep` also gives the breakdown: `WebKit malloc` (JavaScript and
DOM), `Owned physical footprint (unmapped) (graphics)` (layer and tile surfaces).

A webview that is entirely covered by other windows is not painted, so its footprint says
nothing about what it costs on screen: keep the window visible while measuring.

### Results (4 December 2026, Apple M4 Max, macOS 26.6.1)

**Version 0.9.0, just started** (window closed, no meeting, after 2 min): 174 MB, target missed.

| Process | Footprint |
|---|---|
| WebKit, main window (hidden) | 64 MB |
| `khairan-app` (core) | 33 MB |
| WebKit, menu bar panel (hidden) | 23 MB |
| WebKit, island (hidden) | 22 MB |
| WebKit GPU + Networking | 26 MB |
| `khairan-audio` (sidecar, idle) | 7 MB |

CPU: 0.3% in total. Sténo's own processes take 40 MB; WebKit takes the other 77%.

**Version 0.9.0 after 19 hours and several meetings** (no meeting live, sidecar stopped):
939 MB. The hidden main window's webview held 387 MB, the panel's 192 MB (peak 518 MB), the
sidecar 151 MB (peak 1.7 GB), the core 111 MB (peak 912 MB). Closing a window only hid it, and
the panel and the island were created at startup even if never opened, so each webview kept a
whole copy of the interface for as long as the app ran.

**With windows on demand** (`app/src-tauri/src/windows.rs`): the main window and the panel are
created when first shown, the island when it first shows, and a window hidden for 5 minutes is
destroyed (a minimised one stays).

| State | Footprint |
|---|---|
| Started at login (`--autostart`), after 1 min | 35 MB (core 30 MB, sidecar 5 MB, no WebKit process); CPU 0.2% |
| Main window open | core 43 MB + its WebKit processes |
| Main window closed, after 5 min | 52 MB (core 41 MB, sidecar 5 MB, WebKit Networking 6 MB): the window and its WebContent process are gone, the GPU process exits soon after |

### Core and sidecar after meetings (11 December 2026, issue #1002)

Version 0.11.1 after 2 days and 3 meetings, idle: core 79 MB (peak 1224 MB), sidecar 72 MB (peak
1662 MB). `heap` on both processes:

- **Sidecar**: 27 MB of live data for 50 MB of dirty `MALLOC_SMALL` and 8 MB of `MALLOC_LARGE`.
  The models are released (no Core ML or Canary object left), but **macOS's allocator keeps the
  freed pages**. Replayed by hand (`retranscribe` of 60 sentences, `diarize`, `transcribe_file` of
  a 6-minute made-up recording, three times, release build), the idle sidecar went from 5 MB to
  **669 MB**, with 4 to 7 MB of live data. A retranscription alone left 675 MB until the next job
  happened to reuse it; the kernel takes some back slowly (647 → 508 MB in 3 minutes).
  `malloc_zone_pressure_relief` returns nothing on macOS 26 (checked with a small C program:
  600 MB freed in 2 MB blocks stay in the footprint).
  **Fix**: these three jobs run in a short-lived child, `khairan-audio --job`
  (`audio/KhairanAudio/README.md`), whose memory goes back to the system when it exits. Same
  replay: the sidecar stays at **6 MB** (5.3 MB at start), the jobs take as long as before (Canary
  loads in about 1 s), and their peak is now in the child.
- **Sidecar, devices**: Core Audio keeps about 14 small objects in the process each time an audio
  device appears or disappears (`HALC_ShellPlugIn::_ReconcileDeviceList`, Apple's code). On the
  Mac measured, an output device came and went every 11 s: 21,700 `devices` changes in 2 days,
  about 300,000 small blocks (7 MB). Not fixed: it is inside Core Audio.
- **Core**: the peak did not come back with `make simulate` (peak 8 MB), and the memory is
  returned: 47 MB of live data for 51 MB of dirty `MALLOC_SMALL`. Of those 47 MB, 27 MB are 78
  blocks of exactly 352 KB, mostly swapped out (rarely touched), of unknown origin: the signed app
  cannot be attached to, so this needs a development build run with `MallocStackLogging=1` and
  `malloc_history` after a few real meetings.

### Core alone, one large path at a time (27 December 2026, issue #1002)

Apple M4 Max, macOS 26.6.1, release build of the core without the app or the sidecar, a new
`KHAIRAN_HOME`, made-up data only. Peak is the process's peak footprint (`/usr/bin/time -l`), one
operation per process (about 4 MB once the database is open); "stays" is `footprint` 30 s later,
where measured. Data: a meeting of 3 hours with 4,000 sentences, two 330 MB recordings (tone, noise,
silence), a project of 150 meetings of 1,500 sentences, a vault of 5,000 notes of 4 KB with 100
images (250 MB), another of 5,000 notes of 40 KB (195 MB).

| Path | Peak | Stays | What holds it |
|---|---|---|---|
| Keep the sound of a meeting (mix, encode, cuts) | 9 MB | 9 MB | read and written in pieces (`meeting_audio.rs` `mix`); the encoder is another process |
| Play or seek the kept sound (`Range: bytes=0-`) | 9 MB | | 4 MB a piece (`meeting_audio.rs` `read_chunk`) |
| Same, without a `Range` header | 36 MB | | the whole file (`read_chunk`, `Ok(None)`), see below |
| Meeting as a `.khairan` file / import of it | 14 MB / 10 MB | | one meeting |
| Word / subtitles export | 7 MB / 10 MB | | one meeting |
| **Project file export**, before | **198 MB** | **128 MB** | every meeting built, then the whole file read back beside them |
| Project file export, after | 30 MB | 30 MB | one meeting at a time (`khairan-format` `write_each`, `check`) |
| Import of that project file | 96 MB | 70 MB | every meeting of the file, for one transaction (`core/share.rs` `import_project_file`) |
| **Notes import, 40 KB notes**, before | **255 MB** | **255 MB** | the text of every note, for the whole import (`memo_import.rs` `load_source`) |
| Notes import, 40 KB notes, after (preview) | 17 MB (15 MB) | 17 MB | each note read when used (`NoteReader`) |
| Notes import, 4 KB notes, folder / zip, before | 44 / 48 MB | 18 MB | same cause |
| Notes import, 4 KB notes, folder / zip, after | 25 / 29 MB | 25 / 23 MB | |
| Linked folder, 5,000 notes: first pass, either way | 26 to 47 MB | 16 to 25 MB | hashes and paths (`memo_sync/run.rs`, `light`) |
| Export of everything as a phone does (takeout) | 11 MB | 10 MB | one note and one file at a time |
| Start with its passes and the day's backup (90 MB database) | 10 MB | 10 MB | `VACUUM INTO`, SQLite's own cache |
| "Delete everything" (search index rebuilt) | 16 MB | 16 MB | |
| First exchange with a second device: 5,000 notes, 243 MB of images | 27 MB sending, 36 MB receiving | 14 MB | one item at a time |
| First exchange: 152 meetings, 229,000 sentences | 69 MB each side | 40 MB | one meeting at a time |

By reading the code, nothing large goes through the core for: the texts and speakers written after a
meeting and the voiceprints (the sidecar reads the recordings), an imported sound or video (the core
keeps its sentences), a recording resumed (`set_len`, `live/recording.rs`), an extract's sound (copied
in pieces, `meeting_audio_extract.rs`), attachments (20 MB at most each, one at a time). There are no
images in a `.khairan` file, the PDF is the window's print, and there is no restore of a backup in the
core. A password on a `.khairan` file takes a fixed 64 MB while the key is derived (Argon2id,
`khairan-format/src/crypt.rs`), freed after.

The notes import now reads each note twice (load, then use): more CPU (0.3 s for the 4 KB vault,
2 s for the 40 KB one); the wall time, decided by the disk and the database, stays within what varies
from one run to the next.

Not changed:

- **Import of a project file** grows with the file, up to its limits (32 MB, 128 MB decompressed):
  importing in one transaction without holding the meetings needs a second reading of the file
  inside the transaction, with every check made first.
- **Kept sound without a `Range` header**: the whole file is the right HTTP answer and the players
  ask for ranges. It would be about 350 MB for three hours on Windows, whose kept sound is WAV.
- **The 78 blocks of 352 KB** did not show up: `khairan serve` with `MallocStackLogging=1`, after
  100 meetings opened, searched and exported, had in `heap` a single block over 200 KB (576 KB) and
  none of 352 KB. They were seen in the installed app, which cannot be attached to.
- **The 1.2 GB peak** is not explained: no path above comes near it. What is left runs in the app
  only (the commands' answers on their way to the windows) or needs real meetings.

### Main window's webview during and after meetings (11 December 2026, issue #1001)

Reported: version 0.11.1 after 2 days and 3 meetings (about 1 h 30 of listening), main window open,
no meeting live: WebContent 147 MB (peak 628 MB), GPU 55 MB (peak 379 MB).

Reproduced with a development build (own bundle identifier and `STENO_HOME`, made-up data), the
sample daily replayed at 20× by `khairan replay`, a wrapper adding a `level` line every 250 ms as the
real sidecar does, and meetings started and stopped with `khairan-app --toggle`:

| Main window, Live screen | WebContent | GPU |
|---|---|---|
| Open, no meeting | 73 MB | 19 MB |
| Meeting, window visible, after 30 s | 189 MB (peak 374 MB) | 245 MB |
| Same meeting, after 5 min | 181 MB | 255 MB |
| 1 min after the stop | 158 MB | 30 MB |
| Meeting, window covered by other windows | 52 to 66 MB | 218 MB |

During the visible meeting, WebContent held 97 MB of `WebKit malloc` and 76 MB of graphics in 531
regions (layer and tile surfaces). What was found:

- **The cost is painting the Live screen, not data.** The same meeting with the window covered
  stays at 52 to 66 MB: the sound levels (4 `steno://live` events a second) and the sentences reach
  the page but nothing is painted.
- **No JavaScript leak.** In Chromium against the real core (`khairan serve`), after a forced
  garbage collection the heap stays at 7.5 MB and the page at 11,900 DOM nodes and 65 listeners
  once the sentences stop; both drop after the stop. In headless WebKit, 60 rounds of meetings
  list → report → transcript → Live stay at about 130 MB, and fall to 66 MB after 30 s idle.
- **GPU process**: about 300 MB (243 MB of graphics) as soon as anything on the page repaints
  continuously (the clock ticks every second in the sidebar and on the Live screen), with or
  without the waveform or any CSS animation, and back to about 30 MB after the meeting. This
  looks like WebKit's pool of reusable surfaces (up to 256 MB) rather than a leak.
- Ruled out by measurement: `will-change` on the waveform's bars, `animation-fill-mode: both` on
  sentences and list rows, the level events (ignored by the page, or not listened to at all).
- Headless WebKit (Playwright) against `khairan serve` grows about 4 MB a minute during a meeting
  even when the page does not listen to the events: this comes from its event stream
  (`EventSource`), which the app does not use (Tauri evaluates each event as a script), so it says
  nothing about the app.

Bisection with the window visible (1200×780, in front on the built-in display, same setup, one
`footprint` sample every 15 s; the replay's last sentence and the end of the call arrive about
135 s after the start):

| Main window's WebContent, Live screen | Total | Graphics | `WebKit malloc` |
|---|---|---|---|
| Open, no meeting | 46 MB | 15 MB, 33 regions | 23 MB |
| Meeting, first 2 min (sentences arriving, call on) | 188 to 212 MB | 130 to 151 MB, 377 to 605 regions | 42 to 65 MB |
| Same meeting after 135 s (levels only, no call) | 169 to 176 MB | 75 MB, 492 to 499 regions | 78 to 85 MB |
| 2 min after the stop | 134 MB | 50 MB, 165 regions | 69 MB |

- **About 55 MB of surfaces go when sentences stop coming in and the call ends**, with nothing
  hidden. So the rise is tied to new sentences (or to the call's controls), not to the elapsed
  time.
- Hiding parts of the page every 60 s (`display: none`, cumulative) after that point: the meters
  row (`.ctl`) about 25 MB of surfaces, the transcript (`.tx`) about 12 MB, the sidebar about 5 MB.
  The waveform, the language bar and the right panel make no difference. The first bisection run
  put about 80 MB on the meters, but its meters were hidden at 2 min, when the drop above happens
  anyway.
- Tried and **ruled out**: meter bars growing with `height` instead of a `transform: scaleY`
  transition (restarted with each level, 4 a second). Same run with this change: 176 to 204 MB
  over the first 2 min (124 to 140 MB of graphics), 160 to 168 MB afterwards (82 MB), 130 MB after
  the stop.
- After the stop, the 130 MB that stay are about 50 MB of surfaces and 66 to 69 MB of `WebKit
  malloc` (one meeting per run: growth over several meetings was not measured).

Not fixed. Next step: replay at a slower speed (`--speed 2`) so sentences keep coming for the whole
run, then hide the transcript's parts one at a time: its rows' `seg-in` animation (opacity and
`translateY`), the smooth scroll to the bottom on each sentence (`scrollBottom`), and the call's
controls.

### Still to look at

- What in the arrival of new sentences (or the call's controls) adds about 55 MB of surfaces to the
  main window's WebContent process while a meeting is shown, and what keeps about 130 MB after it
  (see #1001 above).
- The core's 1.2 GB peak and its 78 blocks of 352 KB: not found in the core run alone (see "Core
  alone, one large path at a time"). Measure `khairan-app` itself (a development build with
  `MallocStackLogging=1`) after a few real meetings.
- The memory the live capture (Parakeet, VAD) leaves in the sidecar after `stop`: not measured
  (no capture from a terminal); measure the sidecar's footprint after a real meeting.
- Measure again after a full day of meetings with this version.

## S6 — Windows (issue #946)

Question: what would a Windows version cost, and is anything blocking it? This is a desk study
plus one measurement on GitHub-hosted Windows runners (10 December 2026). **Nothing has run on a
Windows laptop, and no call has been captured on Windows.** It does not change the product. (30 December 2026: the
port was since written, used on GitHub's machines and in a real Teams call, `docs/HANDOFF.md`, and is out in beta.)

### Verdict: conditional go

None of the five areas makes the port impossible, and the speech models are measured and fine.
Two points must be settled **before** step 2 starts, because each one can stop it:

1. **Capturing the new Teams desktop app.** Per-process capture (WASAPI process loopback) is
   reported to return **silence** for the new Teams app (`ms-teams.exe`), in both include and
   exclude mode, while Slack, Zoom and Teams in a browser work
   ([Windows-classic-samples #414](https://github.com/microsoft/Windows-classic-samples/issues/414),
   open, no answer from Microsoft). The cause, measured on 28 December 2026 on Windows 11 (26200, ARM64) and Windows
   Server 2025 (26100, x64), with a stand-in for Teams that plays the same voice in each category: Windows does not
   hand "Communications" streams to process loopback (−100 dBFS), and does hand over the others. Two people confirm it
   in #414, one with the Teams app itself, whose rings and notifications are captured and whose calls are not. The
   whole output device hears both: the sidecar captures it instead, which also records every other
   app's sound (notifications, music) into the "them" channel; the guide says so. Checked in a real Teams call on
   30 December 2026 (#958): on loudspeakers, nothing the others said came back under « Moi ».
2. **A code-signing identity** (decided on 10 December 2026, `docs/decisions.md` D-005: the
   Windows version is first published as an unsigned preview). An unsigned installer is warned
   about or blocked (SmartScreen, Defender, Smart App Control). Azure Artifact Signing (about $10 a month)
   accepts organisations in the EU, but individuals only in the US and Canada; a commercial OV
   certificate costs about $200–400 a year plus a hardware or cloud key; SignPath Foundation is
   free for open-source projects but signs in its own name. Validation takes days to weeks.

Rough total for step 2: **about 3½ to 5 months of one developer**, plus the signing calendar time.

### Measurements: speech models (sherpa-onnx)

Standalone bench built from the Linux sidecar's model code (same files, SHA-256 pins and
settings: CPU, `threads = min(4, ncpu)`), run on GitHub runners
([run](https://github.com/GetSteno/Steno/actions/runs/48521420223); the bench lived on a
throwaway branch, since deleted). Input: 241.5 s of French synthetic speech (two voices) read from
the made-up `fixtures/daily-45min.jsonl`, 85 utterances. Real-time factor (RTF) = processing time
/ audio duration; lower is faster. One run per figure; WER is a rough normalised word error rate
against the script.

| Runner (4 vCPU, 16 GB) | Model | Load | RTF, 4 threads (2 threads) | Peak memory | WER |
|---|---|---|---|---|---|
| Windows x64, Xeon 8370C | Parakeet (live) | 2.6 s | 0.163 (0.115) | 849 MB | 0.085 |
| | Canary (end of meeting) | 1.4 s | 0.183 | 406 MB | 0.182 |
| | Diarization | 0.4 s | 0.244 | 357 MB | 2 speakers found |
| | Silero VAD | 0.05 s | 0.006 | 75 MB | |
| Windows x64, EPYC 9V45 | Parakeet | 1.5 s | 0.080 (0.047) | 848 MB | 0.085 |
| | Canary | 0.8 s | 0.095 | 406 MB | 0.182 |
| | Diarization | 0.2 s | 0.117 | 356 MB | 2 speakers found |
| Windows ARM64, Cobalt 100 | Parakeet | 2.0 s | 0.069 (0.080) | 844 MB | 0.082 |
| | Canary | 1.3 s | 0.091 | 400 MB | 0.172 |
| | Diarization | 0.2 s | 0.259 | 316 MB | 2 speakers found |
| Linux x64 (baseline), EPYC 7763 | Parakeet | 2.0 s | 0.126 (0.083) | 1,074 MB | 0.083 |
| | Canary | 1.0 s | 0.129 | 463 MB | 0.166 |
| | Diarization | 0.3 s | 0.232 | 376 MB | 2 speakers found |

- Live transcription runs 6 to 20 times faster than real time; the slowest utterance (about 4 s
  of speech) took 0.2–0.8 s. Transcripts are the same on every system.
- Memory: peak working set on Windows, VmHWM on Linux. Windows gave the memory back once the
  models were dropped (59 MB left); Linux kept about 700 MB resident.
- Build: `sherpa-onnx` 2.0.3 downloads prebuilt static libraries for Windows x64 and ARM64 (127
  MB compressed, no CMake needed). They use the static C runtime: the sidecar must be built with
  `-C target-feature=+crt-static` (otherwise `LNK4098`, an unsupported runtime mix). No Windows GPU
  build is published; the CPU is enough.
- On these hyperthreaded runners 2 threads beat 4 for Parakeet: base the thread count on physical
  cores.
- A runner is not a laptop. Still to measure on a typical 4–8 core laptop (x64 and ARM64): on
  battery and in power-saver mode, with a call and a browser open, two channels at once, cold load
  after a reboot, an 8 GB machine, a real-voice recording.

### Capture and call detection

- **Call app**: WASAPI process loopback (`ActivateAudioInterfaceAsync` on
  `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`), one capture per watched app's root process, including
  its process tree, mixed and resampled to 16 kHz mono. No permission prompt for a desktop app.
  Microsoft documents build 20348 as the minimum: target Windows 11, Windows 10 22H2 at best
  effort. The [`wasapi`](https://github.com/HEnquist/wasapi-rs) crate (MIT) wraps it in safe Rust;
  `cpal` only captures a whole device. For a browser the tree includes every other tab.
- **Microphone**: shared-mode WASAPI, a separate channel. Echo cancellation: reuse the Linux
  sidecar's WebRTC AEC3 (`aec.rs`) with the call app's sound as reference. Windows' own AEC
  depends on the driver and only takes a whole output device as reference. Risk: the
  `webrtc-audio-processing` crate does not build its bundled copy with MSVC yet (fix open, not
  merged). Outcome: on Windows `aec.rs` uses `sonora`, a pure Rust port of the same WebRTC code.
  Measured in December 2026 with a virtual cable from the output to the microphone (Windows Server 2025,
  Windows 11 on Arm): the microphone hears an app 23 to 43 ms after the app's own capture hands its sound over, and
  the echo goes; it hears it 5 to 21 ms *before* the whole output's capture does (a Teams call), and the echo
  stayed, about −30 dBFS, for all or part of the call. The canceller only removes a sound it was given first, so
  the microphone now waits 60 ms before it: with the same recordings, nothing is left in either case (−100 dBFS).
  In a Teams call, the canceller was also given the silence of the app's own capture until the switch to the whole
  output: the first 10 to 11 seconds stayed whole. It is now given what the output plays from the start of the capture.
  The canceller pairs the two sounds as they come. Measured on made-up voices: what is played, late once by 40 ms or more
  (its thread waited for its turn), brings the echo back for up to 3.5 s; a pause that the output does not hand over, for half a
  second. A longer wait of the microphone only moves the limit. It now waits for what is late and no longer (`in_step.rs`):
  with six delays a minute, of up to 200 ms, the echo was back for 9 to 15 % of the time, and is not back once. The capture
  threads also take the turn that Windows keeps for sound (MMCSS, « Pro Audio »).
- **Call detection**: active capture sessions (`IAudioSessionManager2`) → process ids → parent
  chain → watched app, replacing `/proc` and PulseAudio. **Titles**: `EnumWindows` +
  `GetWindowTextW`, no permission needed; WebView2 processes are shared between apps. Those of the new Teams were read in the code
  and the language files that its web app loads (December 2026): « (unread) tab | name | organisation | account | Microsoft
  Teams | pinned ». The tab is on the main window alone (« Calendrier », « Réunions », « Conversation | person »), the
  organisation and the account are there for a user who has several, and the windows that go with a meeting begin with other
  words: `calling-locale-<language>.js` has them beside `{{meetingTitle}}` and `{{callMonitorTitle}}`; we know those in English
  and in French. A window of one pixel is called « Teams NRC ». In a real call (30 December 2026, #958), the meeting took the right name. Its call process,
  `ms-teams_modulehost.exe`, was played by a stand-in started by one named `ms-teams.exe`, before the call and during it
  (December 2026): the call is seen and the others' voices are kept.
- **Protocol** (`docs/contracts.md` §2): no new command or event. To generalise: `WatchApp.bundles`
  holds executable names (a `windows_call_apps()` catalogue; today Windows would get the macOS
  bundle ids), `devices.id` is a Windows endpoint id, `permissions.microphone` comes from the
  privacy settings (`request_permission` opens `ms-settings:privacy-microphone`), and a
  whole-device capture mode like Linux's `KHAIRAN_TAP_MODE=global` becomes the Teams fallback.
- `unsafe` is unavoidable in 3–5 functions (window enumeration, device-change listener), each
  reviewed as for `pulse.rs`.

### Rest of the desktop (core, CLI, app)

The core, protocol and CLI probably compile already (almost every `cfg(unix)` has a fallback),
so most gaps would be **silent wrong behaviour**, not build errors. Not checked with
`cargo check --target x86_64-pc-windows-msvc` (the target is not installed on the machine used).

- **Must fix first**: `paths.rs` merges `PATH` with `:` and drops every entry containing `:`, so
  every `C:\…` entry is lost and no program is found. Use `std::env::join_paths`.
- **Agent processes**: timeout and cancel only kill the direct child (`process_group`/`killpg` are
  Unix): use a Job Object. npm-installed CLIs are `.cmd` shims, and since Rust 1.77.2 arguments
  that cannot be safely escaped for `cmd.exe` are refused: prefer the native `.exe`, keep prompts
  on stdin.
- **Small items**: `.exe` suffix where binaries are looked up (sidecar, `khairan-llm`, `khairan`),
  `%LOCALAPPDATA%` instead of the roaming `%APPDATA%` for the database, audio and about 700 MB of
  models, owner-only ACLs instead of 0600/0700, `O_NOFOLLOW` equivalent, heartbeat process check,
  CLI close signals, process priority (`BELOW_NORMAL_PRIORITY_CLASS` instead of `nice`), RAM and
  disk probes, locale, a `"windows"` platform value, `khairan doctor` checks (Windows build,
  WebView2, call apps), custom agent command (`sh -c`).
- **Calendar**: reading `.ics` files and URLs ports easily; classic Outlook through COM is fragile,
  the new Outlook has no local API, and Microsoft Graph is not local-first.
- **Tauri**: tray, global shortcuts, autostart and single instance should work as they are. The
  windows use macOS-only transparency effects: a Windows config needs Mica or an opaque
  background. Toasts need an AppUserModelID, so only an installed build shows them. Done in #968:
  `tauri.windows.conf.json` (opaque main window), see `docs/HANDOFF.md`, Windows port.
- **Kept audio and imports**: the encoders and converters used today (`ffmpeg`, GStreamer,
  `opusenc`, `antiword`) are not on Windows: Media Foundation or a Rust encoder. For now (#968) the
  kept audio stays a WAV file on Windows; AAC through Media Foundation is left for later.
- **Local AI** (`khairan-llm`): llama.cpp builds with MSVC (Build Tools, CMake, libclang), with the
  same AVX2 flags as `make llm` (the `GGML_*` variables reach CMake as they are).

### Agents and the read-only policy

Rule 2 can be kept on Windows; the policy does not block the port, but not every CLI qualifies.

| CLI | On native Windows | Read-only policy |
|---|---|---|
| Claude Code | native `claude.exe` (installer, winget, npm) | **holds fully** once the hook is ported: launch it in exec form (no shell between Claude Code and `khairan policy-hook`; in PowerShell 5.1 `\|\| exit 2` does not parse) and set `CLAUDE_CODE_USE_POWERSHELL_TOOL=0` (a PowerShell tool outside the allowlist is refused anyway, so this fails closed). Its own OS sandbox is WSL-only, but Sténo does not use it |
| Codex | native, with Windows sandbox modes | **only** with the MXC or elevated sandbox: in the unelevated mode OpenAI calls network blocking "advisory", so a shell could reach the network with the user's credentials. Disabled on Windows until Sténo can check the mode |
| Gemini CLI | npm | same CLI-level layers as on macOS and Linux |
| OpenCode | native, WSL recommended | same CLI-level layers; experimental until a live refusal test |
| Custom command | `sh -c` | disabled on Windows |

The hook's path checks (`policy/paths.rs`, `shell.rs`) are POSIX-only. Most mismatches are
refused (fail closed), with one real hole to close before shipping: an NTFS alternate data stream
(`key.pem::$DATA`) would slip past an exclusion such as `*.pem`. The Windows path layer (drive
letters, `\\?\` and MSYS paths, UNC and device names, case-insensitive roots, `:` refused after the
drive) is the biggest item of this area. Done in #966: `policy/winpath.rs` and `docs/adapters.md`; its
tests run in CI's `windows` job. Done in #967: the hook in exec form on Windows (Claude
Code 2.1.295 or later required), `CLAUDE_CODE_USE_POWERSHELL_TOOL=0` (`1` without Git Bash after
version 2.1.1, or Claude Code does not start: `docs/adapters.md`), the Git Bash check in
`khairan doctor`, and Codex off on Windows (`docs/adapters.md` gives each CLI's Windows status).
The acceptance tests run on Windows with the fake CLIs (CI's `windows` job). Still to do: `khairan doctor --live` with
an account for each CLI.

### Installer, signing and updates

- **Installer**: Tauri NSIS, per user (`%LOCALAPPDATA%`, no admin prompt, silent update with
  `/S`), WebView2 bootstrapper, in a `tauri.windows.conf.json`. MSI only if companies ask for
  managed rollout. Then a winget manifest.
- **Update verification**: `install.sh`, `/bin/sh` and `ssh-keygen` are not there (OpenSSH Client
  is an optional Windows feature). Replace `ssh-keygen -Y verify` with a Rust verifier (done for
  version tags on every system, #969: `crates/khairan-core/src/updates/sshsig.rs`, ready for
  `SHA256SUMS.sig`), then download, check `SHA256SUMS.sig`, the hash and the Authenticode
  signature, and run the installer. A PowerShell script for the first install.
- **Signing**: see point 2 of the verdict. The Authenticode key would live in a cloud service
  called from CI; the release key that signs `SHA256SUMS` stays off GitHub.
- **CI**: a `windows-latest` job (checks, tests, clippy for `cfg(windows)` code, NSIS bundle,
  silent install), about 45–60 min cold; `release.yml` gets a fifth file; `deny.toml` gets the
  Windows target.

### Step 2 work items

Sizes: S ≤ 3 days, M ≤ 2 weeks, L > 2 weeks.

| Area | Item | Size |
|---|---|---|
| Gate | Teams desktop capture on a real Windows machine (done, #958) | S |
| Gate | Code-signing identity (Artifact Signing or SignPath) | L (calendar) |
| Capture | Move the system-independent modules out of `khairan-audio-linux` into a shared crate (done; the capture session and jobs in #961) | M |
| Capture | `khairan-audio-windows`: per-process capture, mixing, Teams fallback (written, issue #961; run on GitHub's machines with stand-ins for Zoom and Teams) | L |
| Capture | Microphone, device changes, WebRTC AEC on MSVC, headset detection (written in #961; AEC through `sonora`, a pure Rust port, in #989, on by default in the sidecar) | M |
| Capture | Call detection and titles | M |
| Capture | Permissions, call-app catalogue, contract and docs (done in #961) | S |
| Models | Un-gate sherpa-onnx, `+crt-static`, local model folder, stale-download check, ACLs on recordings, thread count (done in `khairan-audio-common`, issue #963; the sidecar still has to set `+crt-static`) | M |
| Models | Laptop benchmark campaign (x64, ARM64, battery, two channels in a call) | M |
| Desktop | `PATH`, `.exe` names, data folders, ACLs, heartbeat, priority, locale, platform, doctor | M |
| Desktop | Job Objects for agent processes, `.cmd` shims | M |
| Desktop | Tauri Windows config (window look, toasts), kept-audio encoding | M |
| Desktop | `khairan-llm` on MSVC | M |
| Policy | Windows path layer in the hook, with its tests run on Windows | L |
| Policy | Hook in exec form, Codex sandbox check, custom command off, Windows fake CLIs in CI | M |
| Release | NSIS config, Rust signature verifier, Windows updater, `install.ps1`, CI and release jobs, winget | L |

## S7 — Voices: telling them apart, and knowing them again (issue #1029)

Measured on 25 December 2026 on an Apple silicon Mac, with LibriSpeech dev-clean: 40 people reading
English books aloud, CC BY 4.0, not in the repository. The recordings were put end to end as made-up
meetings of 2 to 6 people.

### Limits

Nobody talks over anybody, everybody reads, and only English was tried. A real call is harder: the
numbers compare versions and models with each other, they do not promise a result.

### The same voice in another meeting

Each person's voiceprint in one meeting is compared with everybody's in another one, made from
other chapters and passed through a call codec (Opus, 16 kbit/s). 30 people, about 75 s of speech each,
870 pairs of different people.

| Threshold (cosine) | macOS, found again | macOS, wrong pairs | Linux, found again | Linux, wrong pairs |
|---|---|---|---|---|
| 0.50 | 29 of 30 | 1 | 28 of 30 | 19 |
| 0.60 | 29 of 30 | 0 | 24 of 30 | 0 |
| 0.65 | 29 of 30 | 0 | 24 of 30 | 0 |
| 0.70 | 28 of 30 | 0 | 21 of 30 | 0 |

- **macOS**: `DiarizationResult.speakerDatabase` of FluidAudio, 256 numbers per person, already
  computed by the diarization.
- **Linux and Windows**: the ERes2Net model that `khairan-audio-common` already downloads, run
  on the speech of each person (the true turns, here, not those the diarization found). The diarization of
  sherpa-onnx does not give its own: a second pass is needed, about half a second per person.
- With 15 s of speech per person, two voices mixed up by the diarization give a voiceprint that matches
  the wrong person (one pair at 0.82 on macOS): a minimum of speech is needed, not only a threshold.
- The numbers of the two models cannot be compared with each other.
- Measured again on 26 December 2026 with the diarization of Linux and Windows as it is since #1479, on the
  turns it finds itself: 26 of 30 people at 0.60, 25 at 0.65, no wrong pair at either; the closest two
  different people are at 0.57 (0.56 on macOS).

### FluidAudio versions

Number of people found, and share of the speech given to the wrong person, with
`khairan-audio --job`:

| | 0.18.5 | 0.18.7 | 0.18.8 |
|---|---|---|---|
| 60 meetings, 10 to 20 s per person: wrong number of people | 13 | 29 | 6 |
| the same: speech given to the wrong person | 4.5 % | 17.0 % | 2.5 % |
| 30 meetings, 30 to 45 s per person: wrong number of people | 0 | 2 | 0 |
| the same: speech given to the wrong person | 0.9 % | 1.7 % | 0.9 % |
| 18 meetings, more than a minute per person | same result | same result | same result |

An update of FluidAudio can change how voices are told apart without failing a test: measure it again
before merging one.

## S8 — Search by meaning (issue #1176)

Measured on 26 December 2026. Nothing shipped. The embedding models ran with the llama.cpp of
`crates/khairan-llm` (`llama-cpp-2` 0.1.161, a throwaway `embed` command), on GitHub runners; the
scan of the vectors ran on an Apple M4 Max and on a Linux runner. On 45 queries that share no words
with the text they look for, today's search (FTS5, every word required) finds **nothing**; the
five models find 72 % to 92 % of the right texts in their first five results.

### Candidates

| Model (Q8_0 GGUF) | Licence | File | Vector | Texts/s¹ | Peak memory¹ | One text² |
|---|---|---|---|---|---|---|
| multilingual-e5-small | MIT | 132 MB | 384 | 20 / 5 | 406–610 MB | 0.67 s |
| granite-embedding-97m-multilingual-r2 | Apache-2.0 | 115 MB | 384 | 19 / 6 | 283–425 MB | 0.55 s |
| granite-embedding-311m-multilingual-r2 | Apache-2.0 | 347 MB | 768 | 5 / 1.6 | 571–778 MB | 0.75 s |
| Qwen3-Embedding-0.6B | Apache-2.0 | 639 MB | 1024 | 1 / 0.3 | 1.1–1.4 GB | 0.71 s |
| bge-m3 | MIT | 635 MB | 1024 | 2 / 0.6 | 0.9–1.1 GB | 0.72 s |

¹ Texts of about 60 / 200 words, 4 threads on one `ubuntu-24.04` runner (Xeon 8370C, 2 physical
cores), process peak RSS. ² A whole process: start, load, one short text.

- Licences as the model pages state them (Hugging Face API, `cardData.license`). Files and
  revisions: e5 `janusz-bit/multilingual-e5-small-gguf`@57c0a8f1 (SHA-256 3a98dd88…), granite
  `mykor/granite-embedding-{97m,311m}-multilingual-r2-GGUF`@45ce642d, @4413a1d4 (25155b89…,
  960116d2…), `Qwen/Qwen3-Embedding-0.6B-GGUF`@370f27d7 (06507c7b…), `ggml-org/bge-m3-Q8_0-GGUF`@9eba04c5
  (aa473d51…). Only Qwen and ggml.org are publishers or llama.cpp's own: **IBM and intfloat publish no
  GGUF**, the other three are community conversions.
- Every model gives the same vectors as its publisher's own code (`sentence-transformers`, 119
  texts, cosine ≥ 0.997), with mean pooling (e5, `query:` / `passage:` prefixes), CLS (granite,
  bge-m3) and last token (Qwen, with its query instruction).
- llama.cpp is enough: no new runtime, no new dependency.

### Quality

Test set in `fixtures/search-by-meaning.json`: made-up notes and meeting extracts (56, French and
some English, about 15 subjects), 45 queries, 8 exact-word queries (ticket numbers, names), 10
queries with no answer. Recall at 5, int8 vectors (within 0.01 of float32), texts cut in paragraphs
or 3-sentence windows:

| | Recall@5 | Cut whole instead | With a threshold³ | Wrong results per query³ | No-answer queries showing something³ | Exact words |
|---|---|---|---|---|---|---|
| FTS5, as the search screen | 0.00 | | | 0 | 0 of 10 | 1.00 |
| FTS5, any word (not in the app) | 0.17 | | | 1.6 | 6 of 10 | 1.00 |
| e5-small | 0.72 | 0.68 | 0.66 | 3.4 | 7 of 10 | 1.00 |
| granite-97m | 0.85 | 0.81 | 0.77 | 2.5 | 3 of 10 | 0.94 |
| granite-311m | 0.90 | 0.86 | 0.81 | 2.5 | 3 of 10 | 1.00 |
| Qwen3 0.6B | 0.82 | 0.88 | 0.74 | 2.7 | 1 of 10 | 1.00 |
| bge-m3 | 0.92 | 0.88 | 0.84 | 1.8 | 0 of 10 | 1.00 |

³ The threshold that still keeps 90 % of what the first five results find. It differs per model
(0.39 for Qwen, 0.78 for granite-97m, 0.83 for e5) and was chosen on this very set: real results
will be worse.

- **Without a threshold** every query shows five results, about 4 of them wrong, including all 10
  queries with no answer. With the small models the threshold does not separate cleanly: the best
  result of a query with no answer (median 0.78 for granite-97m) is close to a right one (0.81).
  Show few results, set apart, never as exact matches. With three results and the threshold,
  granite-97m finds 69 % with 1.6 wrong per query (bge-m3: 81 %, 1.2).
- **FTS5 + vectors** (exact matches first, then close ones): the same recall as vectors alone on
  these queries, and exact words back to 1.00 (with a threshold, vectors alone can find as little as
  0.31 of the exact words).
- **Cutting**: small pieces do 3 to 5 points better than one vector per text (Qwen: 6 worse). The test
  texts are short; long notes should gain more.

### Search and storage (no model needed)

Random unit vectors. Scenario: 50,000 notes of 3 pieces and 500 meetings of 45 minutes of 70
pieces, **about 200,000 vectors** (an assumption, not measured on a real history). One query,
keeping the best 20, one thread; file cached.

| 200,000 vectors | File (flat / SQLite) | M4 Max: in memory / read in blocks / SQLite | Linux (EPYC 9V74): same | Peak memory (memory / blocks / SQLite) |
|---|---|---|---|---|
| 384, int8 | 77 / 85 MB | 1 / 5 / 30 ms | 16 / 24 / 62 ms | 78 / 4 / 4 MB |
| 384, float32 | 307 / 413 MB | 5 / 22 / 81 ms | | 309 / 14 / 4 MB |
| 768, int8 | 154 / 167 MB | 2 / 10 / 43 ms | 30 / 48 / 102 ms | 155 / 8 / 4 MB |
| 1024, float32 | 819 / 924 MB | 15 / 61 / 157 ms | 25 / 122 / 281 ms | 821 / 35 / 5 MB |

- **A plain scan is enough**: no index library. At 500,000 vectors, 384 int8 stays at 75 ms in SQLite
  on the M4 Max with 4 MB of memory. Reading from SQLite (or in blocks) keeps memory bounded whatever
  the size; loading the whole file does not.
- int8 loses nothing measurable and takes a quarter of float32. Fewer dimensions (granite-311m,
  Qwen) lose little (0.89 and 0.82–0.87 at 256) but are not needed at these sizes.

**Where**: a separate SQLite file (`vectors.db`) next to `khairan.db`, written by the core only.

| | Table in `khairan.db` | Separate file (recommended) |
|---|---|---|
| Backups (`VACUUM INTO`, 7 daily and 2 pre-migration) | copied each time: up to 9 × 85 MB | never |
| Migrations | a numbered migration, kept for ever | rebuildable: dropped and computed again when the model or the cutting changes |
| « Tout supprimer » | one more table | delete the file |
| Sync between devices | must be kept out by each path | never read by the sync |
| Deletion | triggers in the same transaction | the core's job, see below |

A vector can give away its text: the file is the user's only (0600) and follows the text.
Confidential content may be indexed, nothing leaving the computer. Two databases share no trigger,
so: the results are joined back through the `live_*` views and the aside, echo and confidentiality
filters (a stale row never shows); deleting or putting in the trash removes the rows in the same
core call, with `secure_delete` on (a few ms for one document in int8); each indexing pass removes the
orphans (source gone or text changed, by hash). Asides, voice requests and the trash are never cut
into pieces; a restored meeting is indexed again.

### Cost of indexing

Computed from the figures above, not measured end to end. 200,000 pieces of 150 tokens (30 million tokens, a heavy history), one process, low priority:

| | granite-97m | e5-small | granite-311m | bge-m3 | Qwen3 |
|---|---|---|---|---|---|
| First indexing, Linux runner (4 threads) | 5 h | 5 h | 17 h | 44 h | 83 h |
| 10,000 pieces (1,000 notes, 100 meetings) | 15 min | 15 min | 1 h | 2 h | 4 h |
| One saved note of 3 pieces | < 1 s | 1 s | 1.7 s | 3 s | 5 s |

Never while listening (as local summaries: `reserve_local`, deferred), one local model at a time,
in a short-lived process (#1001, #1002) that takes a few hundred pieces (load 0.3–0.6 s), newest
first, resumable, paused on battery. A saved note is indexed after a pause in typing. A search loads
the model once (0.6 s): the exact matches show at once, the close ones after.

### Limits

- **56 texts**: finding five among 56 is far easier than among 200,000. Quality on a real history
  was not measured.
- Test set written by the same hand as the measure, clean text: no transcription errors, no spoken
  French, no accent. Only two queries in English.
- Speed and memory from virtual machines. On a `macos-15` runner (M1, 3 virtual cores) e5-small did
  46 / 12 texts/s and granite-97m 43 / 12 with 2 threads; 4 threads on 3 cores and its virtual GPU
  were 7 to 100 times slower. **Not measured**: a real Mac or laptop with the models, Metal,
  battery, Windows, a phone.
- « Related » under a note (text against text, no query) was not measured.

To run the measure again: a `khairan-llm embed` command (texts in, vectors out, with the pooling
above), a script that cuts `fixtures/search-by-meaning.json`, adds the prefixes, keeps each text's
best piece and computes the figures, and a workflow that downloads each file at the revision above,
checks its SHA-256 and runs it on a runner.

### Recommendation

**Do it**, with **granite-embedding-97m-multilingual-r2** (Q8_0, 115 MB, Apache-2.0), llama.cpp in
`khairan-llm`, and int8 vectors in `vectors.db`. It is the smallest and fastest of the five and
finds far more than e5-small of the same size. bge-m3 and granite-311m find a little more for 3 to 6
times the download, and a first indexing 3 to 9 times longer.

**Smallest first version**: off by default; turning it on downloads the model (checksum checked, as
`agent/local-models.json`) and indexes notes and meetings; turning it off deletes `vectors.db`. The
search screen adds « Proche par le sens » under the exact matches, at most three results above a
threshold, each with its passage. No « Related » under notes yet, no phone, no question to the AI.
Before shipping: measure on a real Mac and laptop, and on a larger history with real transcripts.

**The maintainer must decide**:

1. Whether to do it, and with which model (granite-97m, or 311m for 5 more points).
2. A decision entry: D-016, as amended by D-024 and D-026, lists what the local AI may do; computing
   embeddings, confidential content included, is a new use.
3. Where the GGUF comes from: IBM publishes none. Pin the community file by checksum, or convert and
   host our own.

## S9 — Other languages (issue #1027)

**Recommendation: do it, with NVIDIA's Nemotron 3.5 ASR Streaming 0.6B, for the end-of-meeting
re-transcription of the languages the current model does not cover.** One model, both runtimes we already
ship (sherpa-onnx 2.0.4 on Linux and Windows, FluidAudio 0.18.5 on macOS), no new dependency, and it
wrote nothing on silence, noise or music. Canary stays for its languages (on Linux it beats Nemotron there). The maintainer turned Nemotron down once
for the live French transcription (worse than Parakeet on a real call, 35 s to load); this is another use:
the languages today's models do not write, and only after the meeting.

| System | Runtime | The user downloads | On disk |
|---|---|---|---|
| Linux, Windows | sherpa-onnx, int8 | 475 MB | 685 MB |
| macOS | FluidAudio `StreamingNemotronMultilingualAsrManager` | about 665 MB (from the file sizes) | about 665 MB |

**Licence: OpenMDW-1.1 for all three files** (read on 26 December 2026): use, change and redistribution
allowed, company use included ("to deal in the Model Materials without restriction"); whoever distributes
keeps a copy of the licence and the notices; the rights end for whoever sues over the model's patents or
copyrights. So Khairan would ship that copy and NVIDIA's attribution.

| File | Card fields, as written | The card's sentence about the terms | Revision read |
|---|---|---|---|
| NVIDIA's checkpoint, `nvidia/nemotron-3.5-asr-streaming-0.6b` (not downloaded by users) | `license: other`, `license_name: openmdw-1.1`, `license_link: https://openmdw.ai/license/1-1/` | "Governing Terms: Use of the model is governed by the [OpenMDW-1.1](https://openmdw.ai/license/1-1/) license." and "This model is ready for commercial use." | `ea30d66d` |
| sherpa-onnx archive, `…-1120ms-int8-2026-06-11.tar.bz2` | none: **no licence file in the archive**, and no licence line | its `README.md` only says "This model is from https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b" (then the chunk size and the language strings) | SHA-256 `adbdd5e9…` |
| FluidInference's Core ML conversion | `license: other`, `license_name: openmdw-1.1`, `license_link: https://openmdw.ai/license/1-1/` | "This CoreML port is a derivative of those weights and is distributed under the same **OpenMDW-1.1** license; commercial use and redistribution are permitted under its terms." | `a70b9d1c` |

Why public pages disagree: both cards changed licence. NVIDIA's named the « NVIDIA Software and Model
Evaluation License » from 15 May 2026, the `nvidia-open-model-license` on 4 June (its text already saying
OpenMDW-1.1), and OpenMDW-1.1 since 5 June. FluidInference's named the evaluation licence from 30 May until
it was corrected on 3 July. Two limits:

- the sherpa-onnx archive is dated 11 June, after NVIDIA's change, but does not record which revision it
  was exported from, and grants nothing itself: the licence is NVIDIA's;
- FluidInference's card says "Built on the **2026-05-29** base-checkpoint update", when NVIDIA's card still
  named the evaluation licence. Both cards now say OpenMDW-1.1, but neither says that the change covers
  that earlier checkpoint. Before shipping on macOS, have FluidInference or NVIDIA confirm it, or convert
  again from a later revision.

### Today

The live model (Parakeet TDT v3) writes these languages as made-up Latin words: character error rate
159 % in Japanese, word error rate 126 % in Arabic, 100 % in Hindi. It still finds where the sentences
are (nothing written for 3 clips of 100 in Japanese and Hindi, none in Arabic), so the re-transcription
can work from them. The live filter drops few of them (13, 0 and 6 of 100, most for a quiet recording).

### What the pinned versions can run

Read in the sources of sherpa-onnx 2.0.4 and FluidAudio 0.18.5; languages and licences from the model pages.

| Model | ja ar hi zh ko | Download | Licence | sherpa-onnx | FluidAudio |
|---|---|---|---|---|---|
| Nemotron 3.5 ASR Streaming 0.6B | all five | 475 MB | OpenMDW-1.1 | yes | yes |
| Whisper large-v3-turbo | all five | 564 MB | MIT | yes | no |
| Whisper small | all five | 0.6 GB | MIT | yes | no |
| Qwen3-ASR 0.6B | all five | 879 MB | Apache 2.0 | yes | no |
| Cohere Transcribe 03-2026 | no Hindi | 1.7 GB | Apache 2.0 | yes | yes (1.8 GB encoder) |
| SenseVoice Small | no Arabic, no Hindi | 0.17 GB | FunASR Model License 1.1 (its own) | yes | yes |
| Canary 1B v2 (macOS today) | none | | | | yes |

The rest are single-language models.

**Apple's SpeechAnalyzer** (macOS 26 or later; the app supports 14.2) runs on the computer (WWDC25,
session 277). On macOS 26.6.1 `SpeechTranscriber` lists ja, ko, zh and European languages, **no Arabic,
no Hindi**; `DictationTranscriber` (system dictation) adds ar-SA and hi-IN. Only the lists were read.

### Method

FLEURS `dev` split (google/fleurs at `70bb2e84`, CC BY 4.0): the first 100 sentences of each language
up to 28 s, read aloud. Errors after NFKC, lower case, punctuation removed; Arabic also without vowel
marks and tatweel, with one form of alef; Japanese by character with no spaces (CER), so a word written
in kanji instead of kana counts as wrong, as does a number written in digits. The harness is a throwaway
example in `khairan-audio-common`: Silero, the segmenter and both filters are the sidecar's own code.
Linux: `ubuntu-24.04` runners, x86-64, 4 vCPU on 2 cores, 16 GB.

### Accuracy, sentence by sentence (word error rate / character error rate, %)

| Model | Japanese (CER) | Arabic | Hindi | French | English |
|---|---|---|---|---|---|
| **Nemotron** (sherpa-onnx) | **13.8** | **11.0** / 5.2 | **13.2** / 6.2 | 11.1 / 5.8 | 10.2 / 6.2 |
| Nemotron (Core ML, `macos-15`) | 12.7 | 11.4 / 5.4 | 13.2 / 6.1 | 10.0 / 5.3 | 10.2 / 6.4 |
| Whisper turbo | 4.1 | 12.9 / 4.9 | 64.4 / 51.0 (see below) | 6.0 / 2.5 | 4.9 / 2.3 |
| Qwen3-ASR 0.6B | 11.8 | 27.9 / 10.8 | 21.2 / 9.6 | 12.3 / 6.2 | 6.7 / 3.7 |
| Canary 180M Flash (today) | | | | 9.1 / 5.2 | 8.1 / 5.1 |
| Parakeet (today, live) | 159.2 | 125.6 / 120.3 | 99.8 / 101.2 | 4.9 / 2.2 | 5.6 / 2.4 |

Linux figures: processors with VNNI (see below). Whisper is clearly the best in Japanese. Its Hindi
figure comes from a default of sherpa-onnx that stops at 6 tokens per second of audio: with the limit
raised, 20 Hindi clips go from 65.8 to 29.9 %.

### Cost on Linux

| Model | Load | Speed, 10 min recording (2 threads / 4) | Peak memory |
|---|---|---|---|
| Nemotron | 2 s | 9.4× / 6.3× real time | 1.0 GB |
| Whisper turbo | 3 s | 5.2× / 4.4× | 2.3 GB |
| Qwen3-ASR | 4 to 6 s | 6.4× / 4.9× | 3.2 GB |

Canary, for comparison: 1 s, 0.65 GB, 12× sentence by sentence. Two threads (one per core, the sidecar's rule) beat four. The jobs ran on different processors, so
speeds compare roughly. One sentence at a time is slower for Nemotron (3.4×): each gets 1.5 s of
added silence to flush its last chunk.

### Silence, noise, music

A script made 10 minutes of each (digital zeros and microphone hiss; white noise, a fan, knocks; chords,
a melody and a drum). Through voice detection, silence and noise give no sentence with any model; music
gives two short bursts: Nemotron writes nothing, Canary « À », Qwen3 « システム。 », Whisper « ご視聴 ».
The product only re-transcribes what the live model wrote, so the worst case is a stray sound that got
that far: 90 excerpts of 20 s of the same files, in Japanese, Arabic and Hindi, given to each model.

| Model | Excerpts with made-up text | Passing the end filter (`post::usable`) | Passing the live filter too |
|---|---|---|---|
| Nemotron | 0 of 270 | 0 | 0 |
| Whisper turbo | 270 of 270 | 265 | 175 |
| Qwen3-ASR | 269 of 270 | 205 | 152 |
| Canary (today, French, 90) | 67 of 90 | 44 | 35 |

The live filter stops silence by its level only; its list of filler words is English. Whisper's
« ご視聴ありがとうございました » and « ترجمة نانسي قنقر » pass both filters.

### A 10-minute recording, cut by the sidecar's voice detection

The same sentences end to end with 0.3 to 2.5 s pauses, cut as `transcribe_file` does it.

| Model | Japanese CER | Arabic WER | Hindi WER |
|---|---|---|---|
| Nemotron | 19.8 (12.2 one by one) | 14.0 (10.5) | 15.8 (12.9) |
| Whisper turbo | 15.4 (3.5) | 16.7 (14.3) | 67.9 (65.4) |
| Qwen3-ASR | 19.1 (12.1) | 31.0 (28.4) | 21.2 (20.8) |

Joining sentences costs every model some words; the end filter refused 3 of 50 Arabic pieces and 1 of
52 Hindi pieces of Nemotron, none in Japanese.

### The wrong language

Nemotron told the wrong language (French audio read as Japanese, Japanese as French…) writes **nothing**
for 16 to 19 clips of 20. Told `auto`, it does as well as told the right one (20 clips each: Japanese
11.4 / 11.6, Arabic 12.8 / 12.4, Hindi 11.5 / 11.7, French 12.5 / 12.1). So give it `auto`, or treat
an empty answer as « keep the live text ». Meetings mixing languages were not measured.

### The processor changes the text

The int8 models were run again on the same 10 clips per language on several runners. Three with an Intel
Xeon or AMD EPYC 9V74 (with VNNI instructions) gave identical text. Three with an AMD EPYC 7763 (without
VNNI) agreed with each other and not with those:

| Model (error rate, %: CER in Japanese, WER elsewhere) | ja | ar | hi | fr |
|---|---|---|---|---|
| Nemotron, with VNNI → without | 9.6 → 10.3 | 7.3 → 7.8 | 6.7 → 6.7 | 13.0 → 13.4 |
| Whisper turbo | 3.1 → 33.5 | 13.4 → 37.4 | 67.1 → 90.5 | 5.1 → 5.5 |
| Whisper turbo, raised token limit | 3.1 → 179 | 13.4 → 178 | 33.3 → 253 | 5.1 → 5.5 |
| Qwen3-ASR | 10.9 → 9.2 | 22.3 → 24.0 | 13.1 → 15.9 | 12.6 → 10.6 |
| Canary, Parakeet (today, French) | | | | 10.6 → 9.8, 7.1 → 7.1 |

A full Whisper run with the raised limit on such a runner looped (Hindi: 99 of 100 clips refused). The likely
cause is the known int8 overflow of ONNX Runtime on x86 without VNNI (only one processor model without it
was met). Many computers have no VNNI, so this **rules out the Whisper turbo int8 export**. Nemotron holds.

### macOS

One `macos-15` job (15.8.3, virtual Apple M1, no Neural Engine), FluidAudio 0.18.5's
`nemotron-multilingual-benchmark`, 1.12 s chunks, the same clips (accuracy above): 4.5 to 5.3× real time
and 1.3 to 1.8 GB resident, which say nothing of a real Mac. Model:
`FluidInference/Nemotron-3.5-ASR-Streaming-Multilingual-0.6b-CoreML` at `a70b9d1c`, `multilingual/1120ms`.

**On a real Mac** (network reaching Hugging Face), oldest chip available and a recent one: build
`fluidaudiocli` at v0.18.5 (`swift build -c release --product fluidaudiocli`); download that folder and
add `encoder-v2/1120ms/encoder_v2.mlmodelc` (M2 and M3 need it); run twice (the first load compiles)
`/usr/bin/time -l fluidaudiocli nemotron-multilingual-transcribe --model-dir <folder> --language auto
--input <recording.wav>`; note load time, speed, `footprint`, and whether the Neural Engine is used.

### What the product change would touch

- **Language lists, four places**: `FINAL_LANGUAGES` in `khairan-audio-common/src/models.rs` (which
  model) and in `khairan-core/src/settings/audio.rs` (what is accepted), `SPOKEN_LANGUAGES` and
  `LINUX_TRANSCRIPTION_LANGUAGES` in `app/ui/src/lib/languages.ts` (tied to `translate.rs` by a test),
  and `CanaryLanguage(rawValue:)` in `FluidAudioBackend.swift`.
- **Settings**: choosing a new language asks before downloading (size shown, free space checked) and
  says the live transcript will not be readable, so live questions and the wake word will not work.
- **Sidecars**: a pinned asset (new models release, `RELEASING.md`), an online recognizer beside Canary,
  the same in Swift, `transcribe_file` included; `NOTICE.md`.
- **Sentences the new model leaves empty** keep the unreadable live text: remove or mark them.

### Not measured, and running it again

Not measured: Chinese and Korean (publisher's claim only), a real meeting, people talking over each
other, accents, a laptop, ARM64 Linux, Windows, a real Mac, mixed languages, Arabic right to left in the
interface, the vocabulary correction on Japanese, Whisper small, SenseVoice, Cohere, Apple's framework.

To run it again: on a throwaway branch, a workflow on `ubuntu-24.04` downloads by revision and SHA-256
the FLEURS files and the sherpa-onnx `asr-models` archives (Whisper turbo `b11acbbc…`, Qwen3 int8
2026-03-25 `393f8a14…`, Nemotron 1120 ms int8 2026-06-11 `adbdd5e9…`), and runs the clips, the made
files and the long recordings through a small binary of `khairan-audio-common`.

## Done in this environment (Linux)

- `cargo test --workspace --exclude khairan-app`: the unit tests and the acceptance tests
  (§5.6 sourced requests / session / refusals, §6.5 wake word 18+/20 and 0 false triggers,
  §7.3 report and correlation, exclusions, confidentiality).
- Performance: full-text search over 500 meetings / 150,000 sentences: ~16 ms; filtered
  list: ~75 ms (`cargo test -p khairan-core --release --test perf -- --ignored`).
- `khairan simulate fixtures/daily-45min.jsonl`: the 45-min daily goes through the whole
  pipeline (simulated sidecar → meeting → 2 voice commands → report).
- Tauri app launched under Xvfb with the real core, the simulated sidecar and the fake agent:
  wizard, live meeting, requests, report, correlation checked on screen.
- UI: `npm run check` with no errors, bundle ~104 KB gzip (target < 300 KB).
