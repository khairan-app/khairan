# khairan-audio (Linux) — Sténo's audio sidecar

Rust binary launched by the Sténo core on Linux, the counterpart of the macOS Swift sidecar
(`audio/KhairanAudio`). Same **JSON lines** protocol over stdin/stdout (`docs/contracts.md` §2),
logs **only on stderr**. No audio ever leaves the computer; only the models are downloaded
(once).

| Role | macOS (Swift) | Linux (this crate) |
|---|---|---|
| Microphone (`me` channel) | AVAudioEngine + voice processing | PulseAudio / PipeWire recording stream + WebRTC AEC3 echo cancellation (`aec.rs`) |
| Call audio (`them` channel) | Core Audio process tap on the app's processes | monitor of **each playback stream** of the app (`pa_stream_set_monitor_stream`), mixed together (`capture.rs`) |
| Call detection | an app process using audio input | a recording stream from a real microphone (not a monitor) opened by the app (`calls.rs`) |
| Process ownership | bundle ID prefix, otherwise parent PID | executable name prefix, Flatpak / Snap ID, otherwise parent PID, otherwise `application.name` (never for a browser) |
| Call title | accessibility | X11 / XWayland windows (`x11.rs`), same heuristics (`titles.rs`) |
| VAD, ASR | Silero, Parakeet TDT v3 (FluidAudio, Neural Engine) | Silero, Parakeet TDT v3 int8 (sherpa-onnx, ONNX Runtime on CPU) |
| Re-transcription | Canary 1B v2 | Canary 180M Flash (fr, en, es, de) |
| Diarization | FluidAudio | pyannote segmentation 3.0 + 3D-Speaker ERes2Net (sherpa-onnx) |
| Devices | Core Audio UID | PulseAudio node name (`alsa_input.usb-…`), stable across reconnections |
| Calendar | EventKit | Evolution Data Server (local cache), `.ics` files or `https://` addresses from `calendars.txt` (by hand) and `calendars-added.txt` (Settings) (`calendar.rs`, `ical.rs`) |
| Permissions | TCC | none: `microphone` / `system_audio` = `granted` as soon as the sound server responds, `accessibility` = `granted` if X11 is reachable, `calendar` = `granted` if a source exists |

sherpa-onnx's diarization does not give the vectors of the voices it finds, so the embedding model
runs once more, per voice, on its own speech, once the diarizer is freed (`khairan-audio-common`,
`voiceprint.rs`), for two uses:

- join the voices that are one person ([Speakers told apart](#speakers-told-apart)), always;
- the voiceprints, when asked (`"voiceprints": true`, `docs/contracts.md` §2). Never logged nor
  written to disk.

The system-independent parts are faithful ports of the Swift code, with their tests: protocol,
segmenter, false-sentence filter, vocabulary correction, spelled-out letters, re-transcription, diarization
formatting, title heuristics, device sorting, sound cue.

The false-sentence filter (`filters.rs`) gets a confidence on Linux as on macOS, so its two
confidence rules (a 1 to 3 word sentence under 0.35, an English interjection under 0.8) apply. An
interjection of less than 1.5 seconds is dropped whatever the score, unless it is an answer
("Yes.", "No.", "OK.", "Yeah.", "Right.").
The score is the mean probability of the sentence's tokens, clamped to [0.1, 1.0] like
FluidAudio's `ASRResult.confidence` (`token_confidence` in `models.rs`). sherpa-onnx's Parakeet
greedy decoder gives the log-probability of each token (`ys_log_probs`), which the Rust binding
exposes from sherpa-onnx 2.0.4; the 2.0.3 binding dropped it. No proxy score is used: one derived
from the VAD would either stay above the thresholds (every frame counted as speech is above 0.35)
or depend on the silence around the sentence and also drop real short answers ("Oui.").

The scores are comparable, not identical: macOS runs Parakeet TDT v3 through FluidAudio (CoreML),
Linux and Windows run the int8-quantized model on the CPU through sherpa-onnx, so the probabilities
differ a little, and a sentence near a threshold can fall on the other side. The final
re-transcription (Canary) is not filtered, so it needs no score.

Measured performance (4 x86_64 cores): Parakeet transcribes about ten times faster than real
time (5 s of audio in 0.4 s); model loaded in 2 s.

When the computer cannot keep up (both channels share one recognizer, on a slow or busy CPU),
utterances wait longer and longer before being transcribed (`backlog.rs`). Above 30 s of delay the
core gets a recoverable `asr_failed` saying so; at most 120 s of speech waits per channel, beyond
which the oldest utterances are dropped so the live transcript catches up, and the core is told how
many seconds were skipped (`asr_skipped`; at most one of these reports every 5 minutes). After
`stop`, the backlog is transcribed for at most 4 s (the core waits 5 s for `stopped`); what is left is
reported with `asr_skipped` too before `stopped`, never dropped silently.

## Build

```sh
make deps      # apt packages (once)
make sidecar   # downloads sherpa-onnx (curl), builds, copies into app/src-tauri/binaries/
```

By hand: `SHERPA_ONNX_ARCHIVE_DIR=<archive-dir> cargo build --release -p khairan-audio-linux`
(without this variable, the `sherpa-onnx-sys` build script downloads the archive itself). The
`aec` feature (on by default) builds WebRTC with meson and ninja.
Cargo names the binary `target/release/khairan-audio-linux` (not `khairan-audio`, which
`tauri-build` writes from `app/src-tauri/binaries/`); `make sidecar` copies it to
`app/src-tauri/binaries/khairan-audio-<triple>`, and it is installed as `khairan-audio`.

On macOS, this crate builds as an empty binary (the Swift sidecar is used instead):
`cargo test --workspace` works everywhere.

### Layout

The code that does not depend on Linux lives in `crates/khairan-audio-common`, a library meant to
be shared with a future sidecar for another system (`docs/spikes.md`, S6): protocol handling
(`protocol.rs`), logs, speech models (`models.rs`: download, SHA-256 checks, loading), the live
pipeline (`pipeline.rs`, `backlog.rs`, `segmenter.rs`, `levels.rs`, `resample.rs`), sentence
filters and post-processing (`filters.rs`, `post.rs`), WebRTC echo cancellation (`aec.rs`), WAV
files (`wav.rs`), recording import (`media.rs`, `filejob.rs`), voiceprints (`voiceprint.rs`), iCalendar expansion (`ical.rs`),
and the pure heuristics: call start and end and process attribution (`calls.rs`), window titles
(`titles.rs`), device order and sound cue (`devices.rs`), and the system-independent half of a
capture session (`session.rs`: pipelines, files, levels, mixing of the app streams, aside, pause
and mute) and of the controller (`jobs.rs`: the answer to `stop`, wake word test transcription,
diarization, retranscription, recording import). Its pure modules build and are tested
on every system; its `speech` feature (models, pipeline) and `aec` feature (WebRTC) are turned on
by this crate on Linux only. `wav.rs`, `media.rs`, `filejob.rs` and `pipeline.rs` still use Unix
file permissions (`cfg(unix)`).

This crate keeps what depends on Linux: PulseAudio / PipeWire (`pulse.rs`, the streams of
`capture.rs`, the
transport and headphone guesses of `devices.rs`), `/proc` (`procinfo.rs`), the call monitor
(`calls.rs`), X11 windows (`x11.rs`), double-press shortcuts (`hotkeys.rs`), the Evolution, `calendars.txt` and `calendars-added.txt` sources (`calendar.rs`),
the protocol controller (`controller.rs`, which drives these) and the command-line tools
(`tools.rs`).

## Sleep

While a session listens, and not while paused, the sidecar asks the desktop not to suspend the computer
by itself (`awake.rs`); the screen may go off. It runs the desktop's own tool around a `cat` that ends
when the request is dropped or the sidecar dies, and kills the tool of a dropped request, which may be
stuck before it ran `cat`. A resume while listening keeps the tool that is running; one that ended
(crashed, or refused under GNOME) is asked again at the next resume only. `kde-inhibit` runs its command
even when refused, so it counts as held until the next pause:

| `XDG_CURRENT_DESKTOP` | Command | Package | To see it |
|---|---|---|---|
| contains `KDE` | `kde-inhibit --power` | `kde-cli-tools` | the battery applet of Plasma |
| anything else | `gnome-session-inhibit --inhibit suspend` | `gnome-session-bin` | `gnome-session-inhibit --list` |

Why not the others: logind's `idle` lock (`systemd-inhibit`) does not stop GNOME's automatic suspend,
which asks its session manager only, and a logind `sleep` lock would also refuse the suspend the user
asks for. The portal (`org.freedesktop.portal.Inhibit`) and the session manager's own D-Bus methods forget
a request as soon as its caller leaves the bus, so they need a D-Bus library in the sidecar, not a
one-shot `gdbus call`. A desktop that refuses, or a missing tool, is logged and never delays listening.
Other desktops (Xfce, MATE, Cinnamon…) are asked through `gnome-session-inhibit` too, but nothing is
guaranteed there.

## Double-press shortcuts

Shortcuts such as `Alt+Alt` (the `hotkeys` command) work in **X11 sessions only**: `hotkeys.rs`
listens to XInput 2.1+ raw key events, which never swallow a key, and only while at least one
double-press shortcut is set (no X connection otherwise). In a Wayland session (even with
XWayland, which sees keys only while an X11 window has the focus) or without an X server, the
sidecar logs `hotkeys unavailable: ...` once and the desktop actions remain. `Fn` bindings are
skipped. Only the binding id is logged and sent, never a key.

## Models

Directory: `KHAIRAN_MODELS_DIR`, otherwise `$KHAIRAN_HOME/models`, otherwise `~/.local/share/Khairan/models`.
`khairan-audio --prefetch-models` (run by `make install`) downloads everything (≈ 700 MB) from
[`models-1`](https://github.com/khairan-app/khairan/releases/tag/models-1), a release of this
repository that holds nothing else; otherwise each model is downloaded on first use. A download that is
cut, or receives nothing for 30 s, goes on from where it was; after 5 minutes without one more byte it
fails (`model_missing`, retried from its beginning at the next `start`). There is no limit on its total
duration. A `stop` during the first download of the transcription model does not wait for it: the
utterances waiting for the model are dropped and the download goes on in the background. The core
then asks for the text of the recording (`transcribe_file` with `live`), which waits for the model.

Recording never waits for a model. The voice detection model (Silero) is downloaded on the model
loading thread, before the transcription model when both are missing; until it is there, an
energy-based detection finds the sentences, then the channels switch to Silero. `stop` answers
`stopped` within 4.5 s even if the session is still draining: its audio keeps being written.

Each download is checked against a SHA-256 pinned in `crates/khairan-audio-common/src/models.rs`
(`Asset::sha256`) before it is moved into place; one that does not match is refused
(`model_missing`), never installed. The files of `models-1` are exact copies of those the
sherpa-onnx project publishes. That project replaces its files under the same name (Parakeet's
archive changed three times in two days, in December 2026), and every new install then refused
them; GitHub does not let the files of a published release of ours change (`RELEASING.md`,
"Speech models"). Pinned files:

| Model | File | Size | SHA-256 |
|---|---|---|---|
| Parakeet TDT v3 (live) | `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2` | 488 MB | `45894326…9f9d` |
| Silero VAD | `silero_vad.onnx` | 0.6 MB | `9e2449e1…1fd6` |
| Canary 180M Flash (retranscription) | `sherpa-onnx-nemo-canary-180m-flash-en-es-de-fr-int8.tar.bz2` | 154 MB | `7a38ed8b…9ab9` |
| pyannote segmentation 3.0 | `sherpa-onnx-pyannote-segmentation-3-0.tar.bz2` | 7 MB | `24615ee8…6488` |
| 3D-Speaker ERes2Net | `3dspeaker_speech_eres2net_base_sv_zh-cn_3dspeaker_16k.onnx` | 40 MB | `f1ee61be…1498` |

### Memory

Parakeet's archive holds `ort.config`, a setting of ONNX Runtime (`session.disable_prepacking`)
that Khairan loads it with. Without it, ONNX Runtime also keeps a rearranged copy of the weights in
memory. With it, they stay in their file, which the system maps and can take back when it runs
short. The text is the same, word for word; writing it takes longer, and stays eight to fifteen
times shorter than the speech. Measured on 25 December 2026 on GitHub's machines, with the number of
threads Khairan uses there (one per core, four at most), over 241.5 s of synthetic French speech,
without → with:

| Machine | Memory once loaded | Time to write the text |
|---|---|---|
| Linux x64, 2 cores | 647 → 138 MB | 17 → 22 s |
| Linux ARM64, 4 cores | 655 → 139 MB | 9.5 → 16.5 s |
| Windows x64, 2 cores | 668 → 158 MB | 20 → 27 s |
| Windows ARM64, 4 cores | 674 → 168 MB | 14 → 20 s |

Memory is what belongs to the process alone on Linux (`RssAnon`), its working set on Windows.

A model installed before 2.0 has no `ort.config`: it stays, and loads as before. To get the new
one, remove the `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8` folder from the models directory: it is
downloaded again on first use.

`make sidecar` checks the sherpa-onnx library archive the same way, against
`sherpa-onnx.sha256` (one line per version and architecture): after a `sherpa-onnx` upgrade, add
the new archives' `sha256sum` there.

### Speakers told apart

sherpa-onnx's clustering joins two groups of sentences only when all of them are alike. Alone, it
splits each person in several voices, more of them as the meeting gets longer, and no threshold of
it suits short and long meetings alike. So the voices it finds are compared in a second pass, and
the closest are joined until none are close enough (`voiceprint::joined`); one heard alone for less
than half a second, and like no other, is left out. It adds about a tenth to the time of the
diarization.

Measured on 2026-12-26 with made-up meetings of 2 to 8 people, put together from public recordings of
read speech (LibriSpeech); "call" is the same sound through a call's codec (Opus, 16 kbit/s):

| Meetings | People | Voices, clustering alone | Voices, joined | Speech given to the wrong person |
|---|---|---|---|---|
| 10 of about a minute | 30 | 41 | 29 | 9.5 % → 2.4 % |
| 10 of about a minute, call | 33 | 62 | 33 | 16.9 % → 2.6 % |
| 9 of 3 to 7 minutes | 30 | 102 | 33 | 25.5 % → 2.8 % |
| 9 of 3 to 7 minutes, call | 30 | 158 | 30 | 41.8 % → 0.5 % |
| 6 of 8 to 19 minutes, a third of the replies under 2 s | 28 | 291 | 34 | 52.5 % → 6.3 % |
| the same, call | 28 | 384 | 32 | 59.4 % → 9.4 % |

What is left in excess is mostly one reader recorded in two different rooms. The values were chosen on
89 such meetings: lower, two people of a call become one, which nothing separates again; higher, one
person is still found twice.

## Recording import (`transcribe_file`)

The core starts a second `khairan-audio` process per import and sends it `transcribe_file`. The same
command, sent to the live session's process with `live`, writes the text of a meeting that ended before
the live model was there (`docs/contracts.md` §1), with Parakeet whatever the language. The file
is decoded with [symphonia](https://github.com/pdeljanov/Symphonia) (pure Rust, MPL-2.0): WAV,
AIFF, CAF, MP3, AAC and ALAC in MP4/M4A/MOV, FLAC, Vorbis in Ogg and Matroska/WebM. Limits:

- **Opus** (Ogg, WebM) and ALAC inside a `.mov` are not decoded natively: they go through an
  installed `ffmpeg`, which the core finds (`paths::resolve_program`) and passes to the sidecar in
  `KHAIRAN_FFMPEG`; the sidecar never looks it up itself. Without it the import fails with « install
  ffmpeg to import Opus files ». The `.deb` does not depend on ffmpeg (Tauri's package settings
  have no `Suggests`, and `Recommends` would install it for everyone): `sudo apt install ffmpeg`.
- DRM-protected files (iTunes `drms` / `sinf` boxes) answer `file_protected`.
- Transcription uses Canary 180M Flash for French, English, Spanish and German, otherwise
  Parakeet; diarization reads the whole decoded 16 kHz WAV into memory (about 230 MB per hour of audio).

The decoded WAV lives in the core's temporary folder and is deleted at the end, also on
cancellation (`cancel_file`).

## Options and variables

```
khairan-audio                         protocol mode
khairan-audio --list-devices          microphones and outputs with their identifier
khairan-audio --list-audio-processes [--apps teams,slack]
                                    application audio streams and the app recognized for each
khairan-audio --spike-record <s> <dir> [--apps …]   records me.wav and them.wav (replacing earlier ones)
khairan-audio --spike-transcribe <f.wav>                transcribes a file (VAD + Parakeet)
khairan-audio --prefetch-models
```

| Variable | Effect |
|---|---|
| `KHAIRAN_TAP_MODE=global` | plan B: all audio from the default output instead of the apps' streams |
| `KHAIRAN_AEC=0` / `KHAIRAN_AEC=1` | echo cancellation disabled / forced (default: enabled only when the default output is not a headset, re-evaluated on every output change). If the participants' sentences also appear as yours with a Bluetooth speaker that reports no device type, force it with `KHAIRAN_AEC=1` |
| `KHAIRAN_VAD=energy` | energy-based VAD instead of Silero |
| `KHAIRAN_MODELS_DIR` | models directory |
| `KHAIRAN_PRELOAD_MODELS=1` | loads Parakeet at startup |
| `KHAIRAN_MODELS_OFFLINE=1` | never downloads a model: a missing one fails at once (the protocol tests set it, so `start` needs no network) |
| `KHAIRAN_EMAIL` | the user's address(es), used to identify "me" among the invitees |
| `KHAIRAN_AUDIO_DEBUG=1` | verbose logs; only these DEBUG lines carry the words of the sentences the filter drops or keeps as doubtful and the call window title (INFO lines give the channel, length, duration and whether a title was found). The core copies stderr into `khairan.log`, DEBUG lines only when `RUST_LOG` allows `debug`: leave it off before attaching logs to a bug report |

## Tests performed (PulseAudio server, virtual outputs and microphone)

- simulated call (fake `slack` process that records the microphone and plays the participants'
  voices): call detected, only the app's stream captured, sentences transcribed on both channels,
  `stop`, diarization (two voices told apart; see [Speakers told apart](#speakers-told-apart) for more), Canary re-transcription, `wake_test`, `shutdown`;
- speaker echo fed back into the microphone at −9 dB: without AEC the participants' voices are
  transcribed on the `me` channel; with AEC they disappear, and the user's speech is still
  transcribed even while the participants are talking;
- without echo (headset): AEC3 muffled the beginning of sentences spoken while the participants
  were talking, until it converged; hence automatic activation on speakers only (headset output:
  "headphones" / "headset" port, `device.form_factor` headset/headphone/hands-free/handset; a
  Bluetooth output counts as a headset only when it publishes no loudspeaker form factor such as
  `speaker`, `portable`, `hifi` or `car`);
- selected microphone unplugged (`device_missing`, fallback to the default) then plugged back in
  (resumed), `set_input`, sound server restart while listening (reconnection, streams reopened);
- full chain `khairan serve` → core → this sidecar → meeting notes (fake agent).

Not tested for lack of hardware: real Teams for Linux / Slack / Zoom clients, native PipeWire
(only PulseAudio was used; PipeWire serves the same API through pipewire-pulse), Bluetooth headsets.
