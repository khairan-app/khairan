<p align="center"><img src="app/src-tauri/icons/128x128.png" width="96" alt=""></p>

# Khairan

*English · [Français](README.fr.md)*

<!-- until-2.0.0: the 2.0.0 release PR removes this block (RELEASING.md) -->
> **Khairan 2.0.0 is not published yet.** This page describes it; the latest release is still
> **Sténo 1.2.1**. The [install command](#installation) below installs that one: the app is called
> Sténo (`Steno.app` on a Mac) and its command is `steno`, so run `steno doctor` where this page says
> `khairan doctor`. It has no `.dmg`, and on a Mac it is not notarized: the installer signs it on
> your computer. Read the
> [README of Sténo 1.2.1](https://github.com/khairan-app/khairan/blob/v1.2.1/README.md).
<!-- /until-2.0.0 -->

**Your notes and your meetings in one place, on your own computer.**

Khairan keeps your notes, transcribes your meetings and writes sourced summaries of them; everything
stays on your Mac or Linux computer (Debian, Ubuntu). It uses the AI agent you already have (Claude
Code, Codex, Gemini CLI, OpenCode…), with your own subscription, or a local model that works
offline. Audio never leaves your computer, where it is transcribed, and **Khairan never publishes
anything**: it reads, you publish.

*One-minute tour:*

https://github.com/user-attachments/assets/9541ed06-d9bd-410f-96b4-951504dd28b7

![Today, the home screen](docs/screenshots/en/today-light.png)

![A meeting page and its summary](docs/screenshots/en/meeting-summary-light.png)

## Where does my data go?

| What | Where |
|---|---|
| Audio capture and transcription | On your computer, always. |
| Meetings, summaries, search, backups | On your computer (SQLite). No Khairan server, no account, no telemetry. |
| Sync between your own devices | Off until you turn it on: directly from one to the other, or through your own online storage, encrypted. Never audio nor anything confidential. |
| Summary, spoken questions, links with your code and tools | The AI agent you choose: your agent CLI (Claude Code, Codex, Gemini CLI…), which sends text to its vendor under its terms, or the **local AI**, which sends nothing. Only text, never audio. |
| Confidential meetings and asides | Khairan never sends them to an AI that leaves your computer (agents that can read your disk: see [Privacy](#privacy)). |

Recording a meeting may require the participants' consent, depending on your country: Khairan
offers a message to paste into the call chat. Details in [Privacy](#privacy) and
[`SECURITY.md`](SECURITY.md).

## Features

- [**Notes and Today**](docs/guide/notes.md): a note of the day, Markdown notes that cite your meetings, people and actions.
- [**Meetings**](docs/guide/meetings.md): listening only when you ask, transcription on your computer, speakers.
- [**Import**](docs/guide/meetings.md#import): recordings, transcripts made by other tools, your Granola history.
- [**Sourced summaries**](docs/guide/summaries-and-agents.md): each decision and action points at the sentences it comes from.
- [**Your agent or a local model**](docs/guide/summaries-and-agents.md#local-ai): Claude Code, Codex, Gemini CLI, OpenCode…, or the local AI.
- [**Questions**](docs/guide/summaries-and-agents.md#questions): by voice or about your history, answered from your code and tools.
- [**Projects**](docs/guide/projects-and-sharing.md): meetings, pending actions and decisions in one place.
- [**Exports and sharing**](docs/guide/projects-and-sharing.md#exports): Word, PDF, Markdown, subtitles and `.khairan` files.
- [**Sync between your devices**](docs/guide/sync.md): over Wi-Fi, Tailscale, your online storage or a folder of Markdown files.
- [**Privacy**](docs/guide/privacy.md): confidential meetings, asides, backups, deleting everything.
- [**Shortcuts, command line and team settings**](docs/guide/usage.md): and Khairan in your agent.

## Installation

**Scripts and AI agents:** exact commands, with a check after each step, in
[Step by step, for scripts and AI agents](docs/guide/installation.md#step-by-step-for-scripts-and-ai-agents).

- **macOS** 14.2 or later (the prebuilt release is for Apple Silicon), or **Linux**: Ubuntu 22.04+,
  Debian 12+ (the prebuilt `.deb` is for amd64).
- About 2 GB of disk space for the audio models.
- An agent CLI installed and signed in (`claude`, `codex`, `gemini`, `opencode`…), or, to write
  the summaries only, the local AI (a model you download). Using Claude or ChatGPT in a browser or
  their desktop app is not enough: see [Never used Claude Code or Codex?](#never-used-claude-code-or-codex).

On macOS and on Linux, the same command installs Khairan and the `khairan` CLI:

```bash
curl -fsSL https://khairan.app/install -o install.sh && sh install.sh
```

Then launch Khairan and run `khairan doctor`. The `.dmg`, building from source, updates and
uninstalling: [Installation, in full](docs/guide/installation.md).

### Never used Claude Code or Codex?

Khairan needs the **command-line** version of your AI agent, installed and signed in on your
computer. If you only know Claude or ChatGPT from the browser or their desktop app, let that app
walk you through it: paste this message into it.

```text
Help me install Khairan on my computer. Read this guide and follow it step by step:
https://raw.githubusercontent.com/khairan-app/khairan/main/docs/install-with-an-ai-assistant.md
```

The guide ([docs/install-with-an-ai-assistant.md](docs/install-with-an-ai-assistant.md)) tells
the assistant how to check your computer, install and sign in to the agent's CLI (Claude Code,
Codex or Gemini CLI), install Khairan and go through its first launch, one step at a time.

## FAQ

**Is the app signed and notarized by Apple?** The published app is, from 2.0.0: it is signed with
an Apple Developer ID and notarized, and the install script keeps that signature. The script also
checks the package before installing it (its SHA-256 must be in the release's `SHA256SUMS`, signed
with the release key once the maintainer checked the package's GitHub artifact attestation).

An app you build from source (`make install`) is not notarized: it is signed on your Mac with a
certificate created once in your keychain ("Khairan Local Signing"), so macOS keeps the microphone
and system audio permissions from one build to the next (if that certificate cannot be used, it is
signed ad hoc and macOS asks for the permissions again after each install). See
[Installation](#installation) and [`SECURITY.md`](SECURITY.md#signing).

**Does it join the call as a bot?** No. It listens to your computer: your microphone and the
call app's audio. Nobody in the call sees it, which is why Khairan offers a message to tell the
participants. It captures audio only, never the screen or video.

**Which speech models does it use?** Parakeet v3 and Canary, run on your computer (FluidAudio,
with Silero voice detection, on macOS; sherpa-onnx on Linux). They are downloaded once, at
installation.

**What does it cost?** Khairan is free (MIT). Summaries and questions use the subscription of the
agent CLI you already have, or the local AI, which costs nothing. Khairan does not pass the
environment's API keys to the agent, so it never switches it to API billing unless you allow it.

**Windows?** Not supported yet: the port is in progress. A Windows audio sidecar exists
(`crates/khairan-audio-windows`: WASAPI capture of the call app and the microphone, the same speech
models, call detection and call titles, echo cancellation) but has not been run on a real
machine yet. What the port takes, with measurements of the speech models on Windows, is in
[`docs/spikes.md`, S6](docs/spikes.md#s6--windows-issue-946).

## Privacy

Audio never leaves your computer, and only text is sent, only to the AI agent you chose, and to your
own other devices if you link some. Confidential meetings, asides, backups and deletion:
[Privacy, in full](docs/guide/privacy.md). Details and vulnerability reporting:
[`SECURITY.md`](SECURITY.md).

### Telling participants

Depending on your country and workplace, the people you transcribe may have to be told first
(GDPR in Europe). The message for the call chat and the detailed notice to copy:
[Telling participants](docs/guide/privacy.md#telling-participants).

## Documentation

- [Meetings](docs/guide/meetings.md)
- [Notes and Today](docs/guide/notes.md)
- [Projects and sharing](docs/guide/projects-and-sharing.md)
- [Summaries and AI agents](docs/guide/summaries-and-agents.md)
- [Sync your devices](docs/guide/sync.md)
- [Installation](docs/guide/installation.md)
- [Usage and team settings](docs/guide/usage.md)
- [Privacy and telling participants](docs/guide/privacy.md)
- [Architecture and development](docs/guide/development.md)

## Contributing

Contributions are welcome: open an issue to discuss before a large change, and run
`make test` before opening a pull request. The `main` branch only accepts pull requests with
green CI and **signed** commits (GPG or SSH). Code, commits, pull requests and technical docs
are in **English** (some older docs and comments are still being migrated from French).

How to contribute: [`CONTRIBUTING.md`](CONTRIBUTING.md). Project rules, including for coding
agents (Claude Code, Codex…): [`AGENTS.md`](AGENTS.md).
Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md).
Releasing a version: [`RELEASING.md`](RELEASING.md).

## Contributors

<a href="https://github.com/khairan-app/khairan/graphs/contributors">
  <img src="https://raw.githubusercontent.com/khairan-app/khairan/assets/contributors.svg" alt="Khairan contributors" />
</a>

## License

[MIT](LICENSE) © 2026 Nakile Solutions and the Khairan contributors. Audio models and third-party
libraries have their own licenses: see [`NOTICE.md`](NOTICE.md).

---

<sub>Website: <a href="https://khairan.app">khairan.app</a></sub>
