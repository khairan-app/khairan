# Environment variables

Every environment variable Khairan itself reads, in one place. None is needed in normal use: the app
works with none set. Each `KHAIRAN_…` variable of the two tables below is also read under the name
Sténo 1.x gave it, `STENO_…` (the `KHAIRAN_…` one wins when both are set), so scripts written for
Sténo keep working. The sidecar READMEs keep the details of the audio ones
([`audio/KhairanAudio/README.md`](../audio/KhairanAudio/README.md),
[`crates/khairan-audio-linux/README.md`](../crates/khairan-audio-linux/README.md)).

The app passes its own environment on to the programs it starts (audio sidecar, local AI helper,
install script), so a variable set when the app is launched reaches them too. An app started from
the Dock, Finder or a desktop entry may not get the variables of your shell: start it from a
terminal to try one (`/Applications/Khairan.app/Contents/MacOS/khairan-app` on macOS, `khairan-app` on
Linux).

## For users

| Variable | Read by | Default | Effect |
|---|---|---|---|
| `RUST_LOG` | app, CLI | `info` (app), `warn` (CLI) | Log detail (`debug`, `trace`, or per module, e.g. `khairan_core=debug`). The app writes to `logs/khairan.log` in the data folder; the CLI to stderr. |
| `KHAIRAN_AUDIO_DEBUG` | both sidecars | off | Verbose sidecar logs, copied into `khairan.log` only when `RUST_LOG` allows `debug`. These lines hold transcript words and call window titles: leave it off before attaching logs to a bug report. macOS: any value turns it on; Linux: `1`. |
| `KHAIRAN_HOME` | core (app, CLI), Linux and Windows sidecars | unset | Moves everything Sténo keeps: the data folder becomes `$KHAIRAN_HOME` (database, backups, logs, run folders, `policy.toml`, `agent/` overrides), the cache (meeting audio) becomes `$KHAIRAN_HOME/cache`, and on Linux the speech models (`$KHAIRAN_HOME/models`), `calendars.txt` and `calendars-added.txt` follow. The macOS sidecar keeps its models where they are (see `KHAIRAN_MODELS_DIR`). Used for tests and to keep a separate profile. |
| `KHAIRAN_MODELS_DIR` | both sidecars | Linux: `$KHAIRAN_HOME/models`, else `~/.local/share/Khairan/models` (or `Steno/models` when only Sténo 1.x's folder exists; `%LOCALAPPDATA%\Khairan\models` on Windows); macOS: FluidAudio's own cache | Folder of the speech models. |
| `KHAIRAN_PRELOAD_MODELS` | both sidecars | off | `1` loads the live transcription model when the sidecar starts instead of at the first `start` (faster first sentence, more memory while idle). |
| `KHAIRAN_TAP_MODE` | both sidecars | apps | `global` captures all of the computer's audio output except Sténo, instead of the call apps only (plan B when an app plays its audio through a process Sténo does not recognise). |
| `KHAIRAN_VAD` | both sidecars | Silero | `energy` uses an energy-based voice detector instead of Silero. |
| `KHAIRAN_AEC` | Linux sidecar | automatic | `0` turns echo cancellation off, `1` forces it on (default: on only when the default output is not a headset). |
| `KHAIRAN_EMAIL` | Linux and Windows sidecars | the address of your Google calendar, when its secret address is in the list and nobody else's is; Linux: GNOME online accounts too | All your addresses, comma-separated, to recognise you among a calendar event's attendees when neither these nor your name in the settings do. |
| `KHAIRAN_CANARY_UNITS` | macOS sidecar | GPU | `ane` loads the end-of-meeting Canary model on the Neural Engine instead of the GPU. Not advised: on the machines tried, loading on the Neural Engine took over 30 minutes. |
| `KHAIRAN_SOURCE_DIR` | core | the clone the binary was built from | For a build from source: the clone that Settings → Updates → "Install" moves to the new version and builds again. Must hold `.git` and a `Makefile`. |

## For development and packaging

| Variable | Read by | Default | Effect |
|---|---|---|---|
| `KHAIRAN_SIDECAR` | app, `khairan serve` | `khairan-audio` next to the executable, else on the `PATH` (app); none (`khairan serve`) | Command that replaces the audio sidecar, split on spaces, e.g. `khairan replay fixtures/daily-45min.jsonl --speed 20` (`make dev`, `make serve`). Read by release builds too. |
| `KHAIRAN_SERVE_TOKEN` | `khairan serve` | random | API token of the HTTP backend (32 characters at least); used by the end-to-end tests. |
| `KHAIRAN_LLM` | core, development builds only | `khairan-llm` next to the program | Path of the local AI helper. A release build ignores it. |
| `KHAIRAN_LLM_DEBUG` | `khairan-llm` | off | Any value keeps llama.cpp's own logs (silenced otherwise). |
| `KHAIRAN_SUDO` | `scripts/install.sh` | `sudo` | Command used for `apt` on Linux. "Install" in the app sets it to `pkexec`, which asks for the password graphically. |
| `APP_DIR`, `BIN_DIR` | `scripts/install.sh` | `/Applications`, `~/.local/bin` | Where the macOS install puts `Khairan.app` and the `khairan` CLI. |
| `KHAIRAN_RELEASE_KEY` | `scripts/sign-release.sh` | `git config user.signingkey` | Key that signs a release's `SHA256SUMS` (`RELEASING.md`). |

Test-only variables (`KHAIRAN_LLM_TEST_MODEL`, `KHAIRAN_EVAL_*`, `KHAIRAN_ACCEPTANCE_CHILD`,
`KHAIRAN_LOCAL_EVAL_CHILD`) are described in the tests that read them. `KHAIRAN_CMD_PROMPT_FILE`,
`KHAIRAN_CMD_RUN_DIR`, `KHAIRAN_CMD_MODEL` and `KHAIRAN_CMD_EFFORT` are not read from your environment:
Khairan sets them for the custom agent command ([`docs/adapters.md`](adapters.md#custom)), and under
their Sténo 1.x names (`STENO_CMD_…`) as well, for a command line written with those.

## Variables of other programs

Sténo also reads a few variables that belong to the agent CLIs: `CLAUDE_CONFIG_DIR` and
`CODEX_HOME` (where Claude Code and Codex keep their sessions and skills), and the API keys it
removes from the agent's environment unless allowed (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`,
`GEMINI_API_KEY`…; [`docs/adapters.md`](adapters.md#principe-commun)).
