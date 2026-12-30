# khairan-audio for Windows

Sténo's audio sidecar on Windows 11 (build 20348 or later, for per-process capture): the same JSON lines protocol as the
macOS and Linux sidecars (`docs/contracts.md` §2, Windows section). **Beta** (D-036): tried on GitHub's Windows
machines with stand-ins for Zoom, Slack and Teams, then in a real Teams call (issue #958), not yet in a real one
with Zoom or Slack.

## What it does

- **The participants' sound**: WASAPI *process loopback* of each watched app's root processes,
  process tree included (`ms-teams.exe` and its helpers), converted to 16 kHz mono and mixed.
  Processes are scanned every second during a capture: an app started late is added, one that
  quit is dropped, a capture Windows ends is reopened after 5 s.
- **Silence fallback**: if an app's own capture stays silent while Windows' audio meters show
  the app playing (its audio session for 5 s, 2 s once it has been quiet for 10 s, or only its output
  for 20 s when no session can be tied to it and no other program is heard there), the sidecar captures everything that output plays
  instead, for the rest of the session, and tells the user (`output_captured`). Notifications and
  other apps are then captured too. Teams always ends there: Windows keeps the « Communications » streams, among them
  the voice of its calls, from process loopback. The last minute of the output is kept in memory
  until an app's own capture has delivered a minute of sound and misses nothing, so the call is
  transcribed from its first words all the same. The capture then follows the app to another output, and takes the
  default one within a second when its own goes away (a headset unplugged during the call), or 5 s after the last try
  when it had just been opened.
  The same goes for an app whose own capture Windows refuses to open twice in a row.
- **Microphone**: shared-mode WASAPI on the chosen endpoint, reopened when it is unplugged or
  `set_input` changes it. Without a choice: the default one, followed when it changes, or the one that
  the call's app records when it is another (`MicChoice`, from the scan below), as for a headset chosen
  in Teams alone.
- **Call detection**: every 2 s, the active audio sessions of the microphones give the processes
  that record one; each is tied to a watched app by its executable name or its parent chain. A
  call starts as soon as an app records, and ends after two scans in a row without it (the same
  rules as on Linux). WebView2 processes (`msedgewebview2.exe`, shared by Teams, Outlook and
  others) only belong to the app that started them.
- **Call title**: the visible windows of the app's processes (`EnumWindows`), read when the call
  starts and until a title is found, with the shared heuristics: Teams' meeting window, Slack's
  huddle, Zoom's meeting, a browser's active tab (Google Meet). Edge's "and N more pages" is
  removed. No permission needed; `null` when no window says it.
- **Devices**: `devices` is sent again on every device change (WASAPI notifications).
- **Permissions**: the microphone from the privacy settings in the registry;
  `request_permission` opens Settings › Privacy & security › Microphone.
- **Echo cancellation**: WebRTC AEC3 on the microphone, on with loudspeakers and off with a headset as on
  Linux (`KHAIRAN_AEC=0|1` forces it). Its reference is all that the output of the call plays, heard for it during the
  whole capture: the apps' own captures, which may miss a voice, only replace it when that output cannot be opened. On Windows
  `khairan-audio-common` runs it through `sonora`, a pure Rust port of WebRTC's audio processing
  (`aec` feature, on by default), because the C++ build of `webrtc-audio-processing` does not
  build with MSVC. The microphone waits 60 ms before it (`HELD_BACK`): the whole output's sound may
  arrive after its echo. It waits up to 250 ms more for a sound that comes late, and a pause of the output is told as
  silence (`in_step.rs`): the canceller loses the echo for seconds when the two sounds are not side by side.
- **Capture threads** take the turn that Windows keeps for sound (MMCSS), so that a busy computer does not make them late.
- **Double-press shortcuts** (`Alt+Alt`, the `hotkeys` command): a low-level keyboard hook
  (`WH_KEYBOARD_LL`), installed only while at least one double-press shortcut is set and removed
  with the last one. It never swallows a key (`CallNextHookEx`) and sends only the shortcut's id,
  never a key. `Fn` bindings are skipped (Windows never sees that key).
- **« Dicter ici »** (`insert_text`, D-037): types a dictation in the window that was in front when the shortcut was
  released, and in no other. `khairan_audio_common::insertion` holds the rules, `keyboard.rs` what they ask of Windows:
  the keys (`SendInput`, characters and not keys of a layout), the field that has the keyboard (UI Automation, and the style of the old
  edit controls), whether the window's program was opened as an administrator. Nothing is typed into a password field (a
  terminal or a remote desktop does not say when it asks for one), nor where Windows does not say what the field is. The
  keyboard hook leaves these keys aside (a mark of ours in `dwExtraInfo`).
  Never through the clipboard, which keeps a history on Windows and may go to the user's other computers.
- **Transcription**: the shared pipeline of `khairan-audio-common` (Silero VAD, Parakeet v3,
  Canary for retranscription, pyannote diarization, voiceprints when asked), with sherpa-onnx linked statically.

## Not yet

- **Calendar** (`calendar_events` answers an empty list).
- **Call titles from UI Automation**: a browser's title is its active tab only, so a Meet tab
  behind another tab gives no title.

## Build

```sh
make sidecar      # Git Bash: builds and copies to app/src-tauri/binaries/khairan-audio-<triple>.exe
```

By hand: `RUSTFLAGS="-C target-feature=+crt-static" cargo build --release -p khairan-audio-windows
--target x86_64-pc-windows-msvc`. The static C runtime is required by sherpa-onnx's Windows
library; `--target` keeps the flag off build scripts and the rest of the workspace. On macOS and
Linux the crate builds a binary that only says it is for Windows, and its pure logic (sample
conversion, root processes, call detection and titles, silence fallback, endpoint types, privacy
values, what a field may be, messages) is
tested there too.

## Checking capture on a real machine

```sh
khairan-audio --list-devices
khairan-audio --list-audio-processes --apps teams,meet   # root processes, playing sessions and their peak
khairan-audio --list-calls                  # processes recording a microphone, apps in a call, their windows and title
khairan-audio --spike-record 30 C:\Temp\steno --apps teams   # me.wav and them.wav, levels every second
```

## Environment variables

| Variable | Effect |
|---|---|
| `KHAIRAN_TAP_MODE=global` | captures everything the default output plays, instead of the call apps |
| `KHAIRAN_AEC=0` / `KHAIRAN_AEC=1` | echo cancellation off / on whatever the output |
| `KHAIRAN_VAD=energy` | energy VAD instead of Silero |
| `KHAIRAN_MODELS_DIR=<dir>` | models folder |
| `KHAIRAN_PRELOAD_MODELS=1` | loads the transcription model at launch |
| `KHAIRAN_MODELS_OFFLINE=1` | never downloads a model (tests) |
| `KHAIRAN_AUDIO_DEBUG=1` | detailed logs on stderr |

## Layout

`controller.rs` (protocol loop), `session.rs` (streams of a capture, around
`khairan_audio_common::session`), `stream.rs` (one WASAPI capture thread), `devices.rs` (endpoints,
notifications, meters), `processes.rs` (Toolhelp snapshot), `privacy_settings.rs` (registry),
`window_titles.rs` (top-level windows), `keyboard.rs` (typing a dictation), `hotkeys.rs` (double presses), `tools.rs` (command-line diagnostics); pure, tested
everywhere: `convert.rs`, `targets.rs`, `calls.rs`, `fallback.rs`, `endpoints.rs`, `privacy.rs`,
`messages.rs`.
