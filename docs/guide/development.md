*[← README](../../README.md) · [Français](development.fr.md)*

# Architecture and development

## Architecture

```
audio/KhairanAudio/   Swift sidecar: Core Audio capture (process tap of the call app,
                     HAL microphone), WebRTC echo cancellation, Silero VAD, Parakeet v3 and
                     Canary ASR (FluidAudio), diarization → JSON lines
crates/khairan-audio-linux/
                     Rust sidecar for Linux, same protocol: PulseAudio / PipeWire capture
                     (call app streams, microphone), WebRTC echo cancellation, Silero VAD,
                     Parakeet v3 and Canary ASR (sherpa-onnx), diarization, EDS calendar
crates/khairan-audio-windows/
                     Rust sidecar for Windows (preview, not run on a real machine yet):
                     WASAPI capture (call app process trees, microphone), same pipeline
crates/khairan-audio-common/
                     Rust: the system-independent part of these sidecars (protocol, models,
                     pipeline, filters, echo cancellation, WAV, recording import)
crates/khairan-aec/   Rust: that echo cancellation as a library for the Swift sidecar
crates/khairan-core/  Rust: SQLite (WAL + FTS5), job queue, wake word, echo filter,
                     agent adapters, read-only policy, summary, context
crates/khairan-protocol/
                     Rust: wire types of the sidecar protocol, shared by the core and the
                     Linux sidecar
crates/khairan-llm/   local AI helper (`khairan-llm`, llama.cpp): writes summaries offline,
                     the JSON block constrained to its schema
crates/khairan-cli/   `khairan` CLI: ask, doctor, init, export, mcp, serve, replay, simulate
app/src-tauri/       Tauri 2 app (menu bar, notifications, global shortcuts)
app/ui/              Svelte 5 + Vite UI
agent/               the agent's instructions, playbooks and skill, read-only policy
fixtures/            45-minute synthetic meeting, fake agent CLIs and sidecar protocol golden files for tests
docs/                component contracts, agent adapters, spikes, handoff
```

## Development

```bash
make test        # Rust (unit, acceptance, perf), Swift (macOS), Vitest, Playwright
make serve       # UI + real core in the browser: the address it prints (http://127.0.0.1:4180/?backend=http&token=…)
make simulate    # replays the sample meeting through the whole pipeline (fake agent, .dev-home folder)
make dev         # app with hot reload, simulated sidecar, fake agent
cd app/ui && npm run dev   # the UI alone, with sample data
```

Component interfaces are described in [`docs/contracts.md`](../contracts.md), agent CLIs in
[`docs/adapters.md`](../adapters.md), the original plan in [`PLAN.md`](../../PLAN.md), the project
status in [`docs/HANDOFF.md`](../HANDOFF.md).

What Khairan 2.x keeps stable for your scripts and tools (`.khairan` files, the MCP server's tools,
the `khairan` CLI, team settings, exports) and what stays internal (the HTTP backend, the sidecar
protocol, the database schema): [`docs/contracts.md`, Compatibility](../contracts.md#compatibility).
