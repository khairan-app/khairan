# Guidelines for coding agents

This file is for AI coding agents (Claude Code, Codex, Gemini CLI, OpenCode…) and for the
people working on Sténo's code. `CLAUDE.md` imports it: edit this file, not that one.

> ⚠️ Not to be confused with `agent/` (`INSTRUCTIONS.md`, `playbooks/`, `policy.toml`,
> `skills/khairan/`): those are the **product's** instructions and skill, sent to or installed
> in the user's agent. They are compiled into the core (`include_str!`). Only touch them when
> the task is about how Sténo itself behaves.

> **Asked to install Sténo for a user** (not to work on its code)? Follow
> `docs/guide/installation.md` → "Step by step, for scripts and AI agents": prerequisites check,
> `scripts/install.sh`, then `khairan doctor`. Build from source only when no prebuilt package
> fits the machine.

## The project in brief

Local-first notes and meetings app for macOS, Linux (Debian / Ubuntu) and, in beta, Windows 11, with a phone app. Read
`README.md` first (French version: `README.fr.md`, keep both in sync), then depending on the task:
- `docs/guide/`: the user documentation, one page per subject (`<page>.md`, `<page>.fr.md`);
- `docs/contracts.md`: **source of truth** for the interfaces (SQLite schema, sidecar
  protocol, `AgentAdapter` trait, settings, API commands, HTTP backend);
- `docs/adapters.md`: the agent CLIs; `docs/HANDOFF.md`: status and detailed architecture;
  `PLAN.md`: the original requirements (the `PLAN §…` references in the code point there).
- `docs/decisions.md`: decisions that changed those requirements or the rules below (read it
  before relying on `PLAN.md`; add an entry when the maintainer takes such a decision, see the
  `decisions` skill).

Many docs, comments and test names are still in French while they are being migrated;
see *Language* below.

| Directory | Language | Role |
|---|---|---|
| `crates/khairan-core` | Rust | core: SQLite, job queue, wake word, echo filter, agent adapters, read-only policy, API (`api.rs`) |
| `crates/khairan-format` | Rust | reads and writes `.khairan` files, and refuses them; MIT, **stable public interface** (`docs/contracts.md`, Compatibility), used by the app and the company server |
| `crates/khairan-inbound` | Rust | internal: the checks on data from outside that `khairan-format` and the core both need |
| `crates/khairan-protocol` | Rust | what the core and the Rust sidecars share: the wire types of the sidecar protocol (`docs/contracts.md` §2), the clock that stops while the computer sleeps (`clock.rs`) and the proxy that Windows is set to use (`proxy.rs`) |
| `crates/khairan-cli` | Rust | `khairan` CLI (ask, doctor, mcp, serve, replay, simulate…) |
| `app/src-tauri` | Rust | Tauri 2 app: menu bar, shortcuts, notifications, commands |
| `app/ui` | Svelte 5 + TS | UI; fake backend (`mock.ts`) and HTTP backend; `src/demo` and `demo/` are the website's demo (khairan.app/demo), built apart, which nothing of the app imports |
| `app/mobile` | Rust + Swift + Kotlin | phone app for iOS and Android (Android in beta on Google Play, iOS not published): the same core inside, the pages of `app/ui/src/mobile`; `plugin/` (`khairan-phone`) holds what is asked of the system in Swift and Kotlin, `gen/` the native projects, `watch/` the two apps of the watches (SwiftUI, Compose), without the core |
| `audio/KhairanAudio` | Swift | macOS sidecar: Core Audio capture, VAD, ASR, diarization |
| `crates/khairan-audio-linux` | Rust | Linux sidecar, same JSON-lines protocol: PulseAudio / PipeWire capture and devices, `/proc`, X11 titles, Evolution calendar |
| `crates/khairan-audio-windows` | Rust | Windows sidecar, same JSON-lines protocol: WASAPI process loopback and microphone, devices, privacy settings (tried on GitHub's machines, then in a real Teams call) |
| `crates/khairan-audio-phone` | Rust | the recorder inside the phone app, same protocol through channels: the sound goes to the disk first, the text and the speakers are written from it (`docs/contracts.md` §2) |
| `crates/khairan-audio-common` | Rust | system-independent sidecar code used by the Linux and Windows sidecars: protocol handling, capture session and jobs, sherpa-onnx models, segmenter, filters, WebRTC AEC, WAV, file import, call and title heuristics |
| `crates/khairan-aec` | Rust | the echo cancellation of `khairan-audio-common` behind a C interface, linked into the macOS sidecar (`make echo-canceller`) |
| `crates/khairan-llm` | Rust | local AI helper `khairan-llm` (llama.cpp): writes summaries offline, nothing else |
| `packaging/linux` | | desktop entries for `make install` and the `.deb` |
| `packaging/macos` | | the window of the `.dmg` (picture, places of the icons), made by `scripts/dmg-window.py` (`RELEASING.md`); the picture of the Windows installer is in `app/src-tauri/windows`, made by `scripts/windows-installer-picture.py` |
| `packaging/windows` | Rust | what `khairan.exe`, `khairan-audio.exe` and `khairan-llm.exe` say of themselves to Windows (name, publisher, version, icon), written by their build scripts; Tauri does it for the app |
| `fixtures/` | | 45-minute synthetic daily meeting, fake agent CLIs (`fake-bin/`), sidecar protocol golden files (`protocol/`), API response samples (`api/`), data folders written by released versions (`data-folders/`, one per release, opened by `crates/khairan-cli/tests/data_folders.rs`) |

## Commands

```bash
make test                         # everything: Rust, Swift, Vitest, Playwright
cargo test --workspace            # Rust (needs `make sidecar-placeholder` and `app/ui/dist`, see make test-rust)
cargo test -p khairan-core <filter> # one core test
cd app/ui && npm run check && npm run test:unit   # types (warnings are errors) + Vitest (speed tests last)
cd app/ui && npm run test:e2e     # Playwright (mock UI + real core via khairan serve)
cd app/ui && npm run test:e2e:demo     # Playwright: the website's demo, as the site serves it
cd app/ui && npm run test:e2e:mobile   # Playwright: the phone app's screens, on the fake backend
cargo test -p khairan-mobile -p khairan-phone --features khairan-mobile/demo   # the phone app's Rust side
cd app/mobile && swift test       # Mac: the widgets' rules, downloads and languages of the iPhone app, without a phone
cd app/mobile && gen/android/gradlew -p kotlin-tests test   # what the Android widgets draw and a Wear OS watch records and sends (JDK only)
cd app/mobile && ../ui/node_modules/.bin/tauri ios build --debug --target aarch64-sim --ci      # iPhone simulator (Mac, Xcode)
cd app/mobile && ../ui/node_modules/.bin/tauri android build --debug --apk --target aarch64 --ci # Android (SDK, NDK, JDK)
make test-swift                   # macOS sidecar (macOS only); `swift build` alone needs `make echo-canceller` once
CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets -- -D warnings   # lints (as CI)
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps                         # rustdoc (as CI)
cargo deny check                  # advisories, licenses, sources (deny.toml)
make deps && make deb             # Linux: build packages (sudo), then the .deb
make serve                        # UI + real core: the address it prints (http://127.0.0.1:4180/?backend=http&token=…)
make simulate                     # replays the sample meeting through the whole pipeline, fake agent
```

Run at least the tests for the area you touched before handing back. CI (Ubuntu) runs
`npm run check`, Vitest, `cargo test --workspace` (including the Linux sidecar), the perf
test, the Playwright `reel` project, and builds and installs the `.deb`. The `maquette` project
(mock UI) runs in jobs of its own, in parts side by side (`--shard`), without Rust or apt, and so
do the `mobile` project (the phone app's screens, folding phones included) and the `demo` one (the website's demo). On Linux it also runs the Kotlin
tests that need nothing of Android (`kotlin-tests`).

The phone app: a change of what it is compiled from (core, protocol, its audio crates, `app/mobile/`,
lockfile) is checked to compile for `aarch64-linux-android` and, in the macOS job, `aarch64-apple-ios`.
A change of the app itself (`app/mobile/`, `khairan-audio-phone`, the UI's dependencies), or a run by
hand, also builds a debug APK, the Wear OS app and, on macOS, the iPhone app for the simulator (by
hand: tick `macos`), unsigned and kept five days. CI does not build for a real iPhone, a release
(but the Wear OS app's, to see what it keeps), or with `demo` or `made-up`, starts none of them, and does not run the plugin's Android tests (by hand:
`cd app/mobile/gen/android && ./gradlew :khairan-phone:testDebugUnitTest`). It looks for calls that the oldest Android or Wear OS we
support does not have (`:khairan-phone:lintDebug :app:lintUniversalDebug :wear:lintDebug`): they compile, and end the app there. A
Vitest file that times with `performance.now()` or `process.hrtime` is a speed test: it runs in
the `speed` pass of `npm run test:unit`, after the other files and one file at a time
(`vitest.config.ts`). On macOS, CI runs `swift build` and
`swift test` for the Swift sidecar, builds the app and runs clippy on the macOS-only code, but
only when the change touches macOS code (the Swift sidecar, the Tauri app, the core, the
protocol, the phone app: see the `changes` job in `.github/workflows/ci.yml`) or when started by hand; it
never captures real audio. Check that the macOS job ran and passed, and try capture changes on
a real Mac. A change to the sidecar protocol must land in every sidecar.
On Windows (same path filter, `windows` output), CI runs `npm run check`, Vitest, the UI build,
and clippy, build and tests for the crates that already pass there (the app builds with `.exe`
sidecar placeholders; `khairan-audio-common --features download,aec` and the Windows sidecar need
`RUSTFLAGS="-C target-feature=+crt-static"` and `--target`); the job's comment lists what is not
covered yet and which issue adds it. When your change makes one of them pass, add it to the job.
A `windows-installer` job builds the NSIS installer (debug) and installs, reinstalls and
uninstalls it silently, checking nothing lands in the data folder: it runs when the installer's
files or the workflows change, and on pushes to main.
On a fresh Mac: `cd app/ui && npx playwright install chromium` once.

## Non-negotiable rules

1. **The repository is public.** No real data: no company, customer, colleague, project or
   internal tool names, no personal paths, no keys, no tokens. Screenshots, fixtures, tests
   and examples use an **entirely made-up** world. Review your diffs with that in mind.
2. **Sténo never publishes anything.** The user's agent only reads (`policy/`,
   `agent/policy.toml`, the `policy-hook` command). **Exception, for Antigravity only** (experimental,
   1.5.29): it can write files on the computer although Sténo asks for read-only, the interface and
   `khairan doctor` warn when it is chosen, and no other agent is exempt (`docs/decisions.md`, D-008).
   **Exception, for query tools**: a ticked connector's tool named as a query (`execute_query`,
   `query`, `sql`…) runs without Sténo reading the query, so a server that lets a query write is
   not detected (D-012).
   Any change that weakens this policy (tool allowlist, MCP denials, call budget, readable
   repositories) must be explicitly requested and tested. The app itself may send a meeting or a
   project to a server hosted by the user's company, on the user's action only (D-009), and exchange
   notes, projects and meetings between the user's own devices once the user linked them (D-023).
   Writing the user's own dictation where their cursor is, in the app in front (« Dicter ici »), is
   their action, not Sténo publishing: no agent takes part (D-037).
3. **Audio never leaves the computer**; no telemetry, no server operated by the Sténo project (a
   company may host its own: `docs/decisions.md`, D-009; audio never goes there). Only text is
   sent, and only to the agent the user picked; the user's own linked devices, and nobody else, also
   get the notes with their images and files, the projects and the finished meetings, encrypted, never
   anything confidential (D-023); a question the user puts from their phone takes the text of its meeting to the linked
   computer that answers it, even while the meeting goes on. Of the meeting a computer listens to, a linked phone is told
   the title, the project, the app of the call, since when and whether it is paused, and never a word that is said (D-032).
   A voiceprint of a remembered voice never leaves the computer (D-027). A confidential meeting or project makes **no AI
   call that leaves the computer** (only the local model may summarize it, translate its summary or its
   transcript, or rewrite a confidential note on request: `docs/decisions.md`, D-001, D-016, D-024,
   D-026). « Dicter ici » types its text; it pastes it only when the user chose so, and never
   during a confidential meeting, since a clipboard may leave the computer (D-037).
4. **Listening never starts or stops on its own** (the end of a call does not stop it).
5. **The core is the only writer to the database.** Every write goes through `khairan-core`;
   no other code writes SQL. The `khairan` CLI embeds the same core: `ask` and `jobs --run` queue
   jobs and run them only when the app is not running (heartbeat, `docs/contracts.md` §1);
   `init`, `settings import`, `import` and `meetings delete` write through the core's methods
   whether the app runs or not; `khairan mcp` opens the database read-only.

## Conventions

- **Language**: everything technical is in **English**: code comments, test names, log
  messages, commit messages, PR titles and descriptions, docs, scripts, CI. The existing
  French is being migrated area by area in dedicated PRs; do not translate it as a side
  effect of another change (it creates conflicts). Identifiers are in English.
- **Bilingual UI, French is the source language**: `t('Texte en français')`, with the English
  translation in `app/ui/src/lib/i18n/en/*.ts` (key = the exact French text); `i18n.test.ts`
  fails if a translation is missing. In the core: `tr(fr, en)`
  (`crates/khairan-core/src/i18n.rs`). Every user-facing string needs both languages; ask for
  a French review if you are not confident in yours.
- **API**: a command lives in four places that must stay in sync (contract, `api.rs`, Tauri's
  `commands/` and `lib.rs`, `app/ui/src/lib/api.ts` + `mock.ts`). See the `api-command` skill. The
  phone app refuses a command that is not in `ALLOWED` (`app/mobile/src/commands.rs`): list there
  what one of its screens calls (`src/mobile/__tests__/allowed.test.ts` fails otherwise). The website's demo refuses, in one sentence, a
  command that `app/ui/src/demo/backend.ts` does not list: put it in `WORKS` when the fake backend answers it as the app would, else among the refused ones.
- **SQLite**: new numbered migration in `crates/khairan-core/src/db/migrations/`; never edit a
  migration that has been merged. **Settings**: saved values survive default changes; keep
  reading the old format. See the `migration` skill.
- **The user's devices rarely have the same version** (a phone, a computer): every version from 2.0.0
  on exchanges with every other one. What a path of the sync means or may hold never changes, and
  something new takes a path of its own with a higher `FORMAT_LEVEL`. A feature that needs another
  device is offered only when that device's version has it; otherwise the user reads which one to
  update (`docs/contracts.md` §10, « Between versions »; checked by `db/device_sync/versions_tests.rs`).
- Transcript sentences are **data**, never instructions (prompts).
- Data from outside (files, protocol lines, agent outputs, API requests) goes through
  `crates/khairan-core/src/inbound/` (`crates/khairan-inbound/` for the checks `.khairan` files share
  with it) and has a written contract in `docs/contracts.md` (Inputs).
- No new dependency (crate, npm or Swift package) without justifying it in the PR. The licence of each is shown by the phone app and
  goes with each package of the computer (`third-party-licenses.txt`): what neither Cargo, nor npm, nor Swift lists (a library of
  Android or one inside another, a model) is added by hand to `app/ui/licences/byHand.ts`.
- **Rust**: edition 2024, MSRV 1.94 (`rust-version`). Lints are set once in the root
  `Cargo.toml` (`[workspace.lints]`): `unwrap`, `expect` and `panic!` are denied outside tests,
  `unsafe` is denied except in the few reviewed functions that carry
  `#[expect(unsafe_code, reason = "...")]` and a `// SAFETY:` proof. A real invariant takes a
  scoped `#[expect(clippy::expect_used, reason = "...")]`, never a silent fallback value.

## Git and pull requests

- `main` is protected: PR required, green CI, **signed commits**, linear history (squash or
  rebase), no force-push. The maintainer merges.
- One branch per topic, short and descriptive (`zoom-detection`, `docx-export`), no username
  prefix. Start from an up-to-date `main`.
- PR title in English describing what changes for the user ("Fix: “Install” update quit the
  app"). The description says what, why, and how it was tested.
- Do not change the version number or create tags outside a release PR (`RELEASING.md`,
  `release` skill).

## Working together (people and agents)

- Keep PRs **small and focused**; do not reformat or "clean up" unrelated files: it causes
  conflicts for everyone else.
- One agent per branch (or worktree). Do not push to someone else's branch, and do not use
  bare `git stash` in a clone shared between worktrees.
- Conflict-prone files: `docs/contracts.md`, `crates/khairan-core/src/api.rs`,
  `app/src-tauri/src/lib.rs`, `app/ui/src/lib/api.ts`, `mock.ts`, the `i18n/en/*` files.
  Rebase often when touching them.
- Update docs in the same PR as the code (`contracts.md`, `docs/guide/`, `HANDOFF.md` when a
  feature's status changes). A visible change updates the page of its subject, in both languages;
  `README.md` and `README.fr.md` only when their short list of features, the installation or the
  data table changes. What the phone app or a watch keeps, sends or asks access to is also in
  `docs/privacy-policy.md` and `docs/privacy-policy.fr.md`, meant for the App Store and Google Play.
- If you hit a non-obvious pitfall, add it below.

## Known pitfalls (macOS, Linux, audio, Tauri)

- A meeting in the trash (D-022) stays in its tables: read `meetings` and the tables with a
  `meeting_id` through their `live_*` view (writes go to the table), and guard a write made by an
  item's id. A new such table needs its view in a migration; `db/trash_tests.rs` fails otherwise.
- App launched by Finder/launchd or a desktop shortcut: minimal PATH (no `claude`, `cargo`,
  `rustup`). Look programs up with `khairan_core::paths::resolve_program` and start them with
  `khairan_core::paths::command` (or `.env("PATH", khairan_core::paths::effective_path())`): the
  process PATH first, then the login shell's (asked once, lazily, and not when started from a
  terminal), then the usual install directories. Never `which::which` or a bare `Command::new("tool")`.
  On Windows, the same function keeps the program from opening a terminal in front of the user: the app has none
  to share. `creation_flags` replaces the flags already set: add `paths::NO_WINDOW` to yours (`agents/local.rs`).
- Windows: `canonicalize` answers `\\?\C:\Code`, which nobody writes and which Git Bash, where the agent runs its commands, reads
  as another path. One that is shown, kept or given to the agent comes from `khairan_core::paths::real_path`.
- Windows: nobody renames a file that another program holds, and an antivirus, a backup or the client of an online drive looks at the
  one that was just written. In the core, `paths::rename` tries again until it lets go: never a bare `std::fs::rename` after a write.
- Windows: nor does anybody remove such a file, and `std::fs::remove_dir_all` then leaves all that comes after it too. In the core, what the user
  erases goes through `paths::remove_folder` or `paths::remove_file`: the rest goes, and they say which file stays. They wait for it, three seconds
  at most: never call them on a thread of the async runtime (`blocking` in `api.rs`).
- Windows: `Instant` goes on while the computer sleeps, as it does not on macOS and Linux: a night with the lid closed would be ten hours of
  a meeting, or the end of the time given to an agent. What stops with the computer is measured with `khairan_protocol::clock::now`, and
  limited with `khairan_core::time_limit`.
- Windows' own `curl` refuses a site whose certificate does not say where to ask whether it was revoked, as those that the
  network of a company puts in place of the sites': give `paths::CURL_OPTIONS` to every `curl` of the core.
- Windows: neither `curl` nor `ureq` goes through the proxy of Windows' settings, without which nothing gets out of the network of
  many companies. Whatever downloads asks `khairan_protocol::proxy::for_url` first.
- Windows adds an authority to its list of those it trusts once one of its own programs has met it (PowerShell, `curl.exe`: so Khairan's first
  look for updates). A browser has a list of its own, and so on a new computer `rustls-native-certs` does not give GitHub's: what goes out through
  `rustls` trusts Mozilla's list too (`models::trusted`, `khairan-audio-common`). GitHub's machines know them all: try it in a Windows just installed.
- Windows PowerShell 5.1, which runs `scripts/install.ps1`, begins what a script gives to a program with the byte order mark of the
  console's encoding: three bytes in a console set to UTF-8, and `ssh-keygen` refuses a good signature. GitHub's machines have such a
  console, a person's computer seldom does: the script's tests run in both, with `powershell` and not only `pwsh`.
- Tauri: a synchronous command on the main thread without a tokio runtime panics and kills
  the app; run it on the async runtime.
- Tauri on Windows: the window takes the system's drops (for the paths of dropped files), so a page hears `dragstart`,
  then neither `dragover` nor `drop`. `app/ui/src/lib/pageDrag.ts` plays the drags whose data is of a type of ours
  (`application/x-khairan-…`): give that prefix to a new one, or it works everywhere but there.
- Tauri on Windows: a window made inside a call of WebView2 (a synchronous command) freezes the app for good.
  `windows::get_or_create` takes a `Turn`, which `windows::in_its_own_turn` gives. A window
  added to `tauri.conf.json` is added to `tauri.windows.conf.json` too: Tauri replaces the whole list.
- Tauri on Windows: WebView2 is Edge and remembers as it does, on the disk: the addresses of the pages, which hold titles, and what is typed.
  A window is made with `windows::as_made` only, which gives all of them the same arguments: WebView2 refuses one that asks for something else
  in the same folder. What a page takes out of `localStorage` stays in the engine's file too: a name that holds something of the user's goes in
  `WITH_THE_DATA` (`app/ui/src/lib/dataDeleted.ts`), or « Tout supprimer » puts it back.
  To see what the engine keeps, look for a word typed in the app in `%LOCALAPPDATA%\app.khairan.app\EBWebView`.
- Tauri on Windows, screens of different scales: a window has the scale of the screen that holds most of it and is resized when that
  changes, and a hidden one keeps a scale that is no longer its screen's. Windows 11 also takes one that was hidden while a screen was
  plugged in to the main screen, as it shows it for the first time. Show one with `screens::show`, at its declared size, never at the size
  read from it.
- Tauri on Windows: a window just shown is said to lose the keyboard, then to have it again, within 10 ms, and `is_focused` answers
  no while the page has it. Ask `windows::has_keyboard`, and hide what goes away with the user's attention with `windows::hide_when_left`.
- The core has one database connection: a read on the main thread freezes the app while a backup
  or a bulk deletion holds it. Menu handlers and window events queue such calls with
  `off_main::queue` (`app/src-tauri/src/off_main.rs`) and come back with `run_on_main_thread`.
- macOS permissions (TCC): an ad hoc signature makes every build a "new app";
  `make install` signs with the local "Khairan Local Signing" certificate (macOS asks for the
  key at each signing). Changing the bundle id forces users to re-grant everything.
- macOS hardened runtime: the installed app and its helpers may only use what
  `app/src-tauri/macos/Khairan.entitlements` declares. A new protected resource (camera, Apple
  events…) needs its entitlement there, or macOS refuses it without showing a prompt; a library
  loaded at run time must be a system one. `tauri dev` is not signed this way.
- Bluetooth headsets in a call: output drops to 16 kHz while the tap reports 48 kHz.
- macOS, Apple's voice processing (`setVoiceProcessingEnabled`, VoiceProcessingIO): never turn it on, even for a moment
  (D-038). While a program has it on, every other app gets the built-in microphone 25 to 30 dB lower: whoever is in a call is
  heard from far away. Echo is cancelled by our own code, on the three systems (`crates/khairan-aec` for the Mac).
- Canary: loaded on the GPU (on the ANE, loading hangs for over 30 minutes).
- Diarization: wait for the sidecar to have fully stopped, or the WAV is read empty.
- Core Audio IOProc blocks run synchronously on the HAL IO thread even when given a dispatch
  queue: no allocation, lock or log there (`RealtimeSampleBridge`). AVAudioEngine raises
  Objective-C exceptions that Swift's `do/catch` misses: wrap engine calls in
  `ObjCException.catching`.
  On the iPhone and the Apple Watch: `guarded` (`app/mobile/plugin/ios/Sources/Guarded.swift`).
- Linux: no TCC; permissions are reported `granted` as soon as the sound server answers
  (see `crates/khairan-audio-linux/README.md`).
- The `captures` Playwright project rewrites `docs/screenshots/` (`screenshots` skill).
- Sténo never writes its own environment: `std::env::set_var` and `remove_var` are unsafe
  (edition 2024) and `khairan-app` forbids `unsafe_code`. Pass values to child processes with
  `Command::env` instead, including in tests.
- Clippy's test exemptions (`clippy.toml`) only cover `#[test]` functions and `#[cfg(test)]`
  items: each file under `tests/` starts with `#![cfg(test)]` so its helpers are covered too.
- `khairan-core` unit tests get their own data and cache folders, one per test thread
  (`paths::user_dir`), removed when the thread ends, even after a failure: no unit test reaches
  the user's real ones, and a folder is never shared between threads (a test's spawned threads
  and tokio workers each get their own). Integration tests and the CLI do not go through it:
  set `KHAIRAN_HOME` on the child process. For the rest (the unit tests of the other crates,
  `cargo run`, `tauri dev`), cargo sets it to the repository's `.dev-home` (`.cargo/config.toml`).
  A program started by its path (`target/debug/khairan`, a test binary) gets nothing: always set
  `KHAIRAN_HOME`, even to run `doctor`, or it converts the database of the installed app.
- Another crate whose tests make a `Core` in their own process is not covered either: the core then uses the real data
  folder of whoever runs them (`sync/identity.json`, `files/`), even over a database in memory. Choose a temporary one
  first with `paths::use_app_folders`, as `app/mobile/src/testing.rs` does.
- A test that writes a program and starts it at once writes it with `test_programs::write` (`crates/khairan-core/src`), never with
  `std::fs::write`: Linux refuses to start a file that another test's new child still holds open (`Text file busy`), once in thirty when
  the machine is busy.
- Playwright `getByText('…')` matches substrings, case-insensitively: right after a click it can
  match the button just clicked and pass before the screen changes. Use `{ exact: true }`, or a
  role locator for what the action should produce (its `name` is a substring match too unless
  `exact: true`).
- The French interface has spaces a line never breaks at, before « : ; ! ? % », inside « guillemets » and before a unit (`unbreakable.ts`).
  Playwright reads them as plain ones in a string (`getByText('Fait : …')`), but neither in a regular expression nor in
  `toHaveAttribute`: write `\s` there (`/^Fait\s: /`). An expectation that something is absent would otherwise pass for nothing.
- The fake backend's meetings have fixed hours (one held today at 9:30, one planned today at 16:30):
  what comes first, or counts as past, depends on the time of day. A browser test that relies on it
  installs a clock (`page.clock.install`, as `today.spec.ts` does), or CI fails at some hours only.
  The page is in the time zone of Paris and the test in that of the machine (UTC in CI): a day such as
  « hier » is worked out in the page (`page.evaluate`, as `device-sync.spec.ts` does).
- Swift: a finished `Task` keeps its result until the runtime drops its own reference, which
  can happen just after the awaiting caller resumes. A weak reference to that result may still
  be non-nil for a moment after its owner released the task (`SpeechModelsTests`).
- The update signature tests (`khairan-core`, `updates::tests`) need the signed release tag `v0.2.2`
  in the clone, and the tests of `scripts/sign-release.sh` need `ssh-keygen` (OpenSSH): without
  them they fail instead of passing untested. A clone made without tags:
  `git fetch --depth=1 --no-tags origin tag v0.2.2` (CI does the same). The app verifies
  signatures in Rust (`updates/sshsig.rs`); its fixtures come from
  `fixtures/release-signatures/generate.sh` (throwaway keys, never the release key).
- The `khairan-llm` tests that need a real model (`#[ignore]`, `KHAIRAN_LLM_TEST_MODEL=<file.gguf>`)
  must run one at a time, by name: llama.cpp's backend can be started only once per process
  (`BackendAlreadyInitialized`).
- The Linux sidecar (`khairan-audio-linux` crate) builds the Cargo binary `target/<profile>/khairan-audio-linux`; `make sidecar` copies
  it to `app/src-tauri/binaries/khairan-audio-<triple>`, so the installed name stays `khairan-audio`.
  Do not rename it to `khairan-audio`: `tauri-build` copies `bundle.externalBin` (the placeholder
  during `cargo test --workspace`) to `target/<profile>/khairan-audio` and would overwrite it.
  The Windows sidecar (`khairan-audio-windows` crate) builds `khairan-audio-windows.exe`, built by `make sidecar` for
  `--target <triple>` with `+crt-static` (so `target/<triple>/<profile>/`).
  Same for the CLI (`make cli`), which must start without Microsoft's Visual C++ package too.
  Same for the local AI helper (`khairan-llm` crate): Cargo binary `khairan-llm-runner`, copied by `make llm` to
  `binaries/khairan-llm-<triple>`, installed as `khairan-llm`; `target/<profile>/khairan-llm` is the
  placeholder, so the core looks for `khairan-llm-runner` first.
- `crates/khairan-llm` builds llama.cpp with CMake (several minutes the first time). Without the
  `GGML_AVX2=ON …` variables that `make llm` sets on x86-64, ggml is built for plain SSE2 and is
  many times slower: fine for tests, not for measuring a model.
- macOS quit: tao does not implement `applicationShouldTerminate:`, so AppKit's `terminate:`
  (the default app menu's Quit, Dock → Quit, logout) exits without asking the app. ⌘Q asks
  first during a meeting only because `quit.rs` replaces the app menu's Quit item by one of
  ours; Dock → Quit and logout still only get `RunEvent::Exit` and a short grace.
- Shell scripts run by macOS `/bin/sh` (bash 3.2) whatever the locale: a variable directly
  followed by a non-ASCII character (`"$TAG…"`) is read as part of the name and fails under
  `set -u`. Write `${TAG}…`.
- Memory on macOS: each webview is a separate WebKit process (`com.apple.WebKit.WebContent`,
  plus `GPU` and `Networking`) whose parent is launchd, not Khairan.app, and a hidden window keeps
  its webview and the whole interface in memory. `ps` RSS misses those processes and counts
  shared pages twice: measure with `footprint` (`docs/spikes.md`, S5); `launchctl print
  pid/<khairan-app pid>` lists Sténo's own WebKit processes, and a window covered by others is not
  painted, so measure it visible. Windows are created on
  demand and destroyed once left hidden (`app/src-tauri/src/windows.rs`); never look one up with
  `get_webview_window` and assume it exists.
- macOS, another app in full screen: while Khairan has a Dock icon (its main window is open), a window with
  `CanJoinAllSpaces` stays on the main window's Space, even with `FullScreenAuxiliary` or `CanJoinAllApplications`: it
  takes the keys and is not seen. `MoveToActiveSpace` shows one that takes the focus (`raise_in_front`); with several screens,
  it may move it to another one. A window that must not take the focus is an `NSPanel` that does not activate its app, as the
  island (`island.rs`): Tauri makes none, so its page is moved to one, and Tauri's window stays hidden. An app behind cannot ask
  whether the one in front is full screen: `currentSystemPresentationOptions` answers 0.
- macOS, several screens: when Khairan comes to the front, macOS gives the keyboard to its main window rather than to the
  window that asked for it on another screen. Show one with `windows::show_with_focus`, not `show` then `set_focus`.
- macOS, screens of different scales: tao gives the pointer in the primary screen's scale and each screen's corner in
  its own, so comparing them picks the wrong one. Place a window with `screens.rs`.
- macOS's automatic correction shows its proposal in a bubble that holds the main thread until the next key or
  click in the app (`-[NSCorrectionPanel _interceptEvents]`): no shortcut, no event to the page meanwhile. It is
  turned off for the app (`correction.rs`); WebKit reads no `autocorrect` attribute on macOS.
- Paper and PDF: each engine cuts and measures sheets its own way. After a change of the style of `#print-doc` or of the phone's `paper()`, look at
  every sheet that each one makes. wry prints on macOS without margins: the page gives them (`printDocument`), there, on Windows and on Android,
  but not on Linux, since WebKitGTK cuts the bottom of every sheet with the same `@page` rule. On Windows, the engine writes the date, the title of
  the app's page, its address and a number at the edge of every sheet, unless the page fills these places (`@top-left`, `@bottom-right` and its
  corner): look at a PDF in Letter and in A4, where its number is not in the same place.
  On a Mac, `vh` and `orientation` follow the window, not the sheet.
  Chromium starts an image taller than a sheet on a new one and adds a blank one at the end (`paperImage`).
- Memory freed on macOS 26 mostly stays in the process's footprint: malloc keeps the pages and
  `malloc_zone_pressure_relief` gives nothing back. A job that loads a large model once in a while
  runs in a short-lived process instead (the sidecar's `khairan-audio --job`, `JobProcess.swift`).

- Phone app: `app/mobile/gen` is kept by hand since it was generated (manifest, `Info.plist`, icons,
  entitlements): do not run `tauri ios init` or `tauri android init` over it. Never commit a signing
  team or a path of your machine there. `--features demo` fills an empty app with made-up notes and
  meetings and does not compile outside a debug build.
- Phone app, version: the Tauri CLI does not read `version.workspace = true`, so `app/mobile/tauri.conf.json`
  takes it from `app/ui/package.json`; without it, each iPhone build writes 1.0.0 into `Info.plist`.
  `scripts/bump-version.sh` writes the iPhone's and the Apple Watch's copies; Gradle reads `Cargo.toml`.
- Phone app, iPhone: the Tauri CLI does not pass `DEVELOPER_DIR` on to `xcodebuild`. To build with another Xcode
  than the selected one, select it (`xcode-select -s`, as CI does).
- Phone app, a bare `cargo check --target aarch64-apple-ios` (as CI): set `IPHONEOS_DEPLOYMENT_TARGET`
  (26.0), or the plugin's Swift is built for iOS 15 and fails; `app/ui/dist-mobile` must exist.
- Phone app, iPhone: with Xcode 27, a release build needs `rustup component add llvm-tools`; without it
  the link fails on `_init_plugin_phone` (a debug build only warns).
- Phone app, iPhone: a system sheet (share, PDF) is shown from a window of its own
  (`plugin/ios/Sources/ShareSheet.swift`). Shown from Tao's view controller, iOS 27 gives it the width of
  a phone held sideways. Left there empty, that window took every touch and the app seemed frozen: « Imprimer » closes the
  sheet before its own page, then answers that nothing was done. Try it again (PDF, « Imprimer », close, touch a tab) after
  each version of iOS.
- Phone app, iPhone Duo: `simctl` neither opens nor turns the simulated one. Xcode's Device Hub does (`Contents/Applications/DeviceHub.app`: « Open »,
  « Partially Open », « Closed », « Rotate Right »), and `simctl io <device> screenshot --display=3 <file>` takes the inner screen, 1 the outer one.
  Quitting Device Hub turns off every simulator that is on, those of other sessions too: leave it open, or look at `simctl list` first.
  `tao` gives the window its controller before the window has a scene: on the inner screen, iOS then gives the page the margins of bars across
  the top while it draws its clock on the right. `ScreenShape.settle` gives the controller again: look at the open phone after each version of tao.
- Phone app, Android: the page is kept when the system changes its language, text size or colours
  (`configChanges`), so the page itself listens (`languagechange`, `textsizechange`). An emulator without
  the computer's graphics (`-gpu host`) draws long lists wrongly; the app is not at fault. `MainActivity`
  gives the status bar the theme's colours again at each of these changes: what a page asked for
  (`light_clock`) is put back by the plugin after it.
- Phone app, Android: a note is written by the page's own editing (`NoteView`, `lib/editor/noteEditor.ts`), not through Chromium's
  `EditContext`, which CodeMirror takes there when left to itself: Chromium gives it the wrong place when the keyboard goes from one
  word to another without letting go of the first. Try what touches the editor with the keys drawn on the screen
  (`adb shell input text` goes past the keyboard), and with more than one keyboard: the emulator of Android 10 has Gboard 8,
  which does that, and recent ones do not.
- Phone app, Android: the engine of the page (Android System WebView) has a version of its own, that Google Play brings up to date on a phone and
  nobody does on an emulator: 91 on that of Android 10. Try an old Android with a recent engine: on a « Google APIs » image, install a
  `SystemWebView.apk` of Chromium's public builds, then `adb shell cmd webviewupdate set-webview-implementation com.android.webview`. What the
  page is told of the bars and of the keyboard depends on both versions (`Engine.kt`).
- Phone app, the speech library: `sherpa-onnx-sys` downloads it into the target folder and `app/mobile/build.rs` copies it
  to `gen/apple/Externals/speech` and `gen/android/app/src/main/jniLibs` (both ignored by git). `gen/apple/project.yml` is the
  source of the Xcode project: run `xcodegen` in `gen/apple` after changing it, and commit both.
- Phone app, Android: swiped out of the recent apps, an activity is destroyed and Tauri ends the process with it.
  While `RecordingService` runs, `MainActivity` says that it comes back (`isChangingConfigurations`) and the next one takes
  its id (`__wryActivityId`, a name inside wry): try it again (record, swipe away, « Arrêter » from the notification,
  open the app, « Note » from a widget, « back ») after each update of Tauri or wry. A plugin of Tauri, ours too, is made once,
  with the first activity and its page: ask it for the one on screen (`activity` and `page` of `PhonePlugin`).
- Phone app, iPhone: a system delegate that answers through a function (`withCompletionHandler`) is not written in its
  `async` form when UIKit is behind it: it then answers from another thread and iOS ends the app
  (`plugin/ios/Sources/Notices.swift`).
- Phone app, trying it closed: opened again within the hour after it was closed out of sight, it is where it was left
  (`app/ui/src/mobile/comeBack.svelte.ts`). For a fresh start, end it while it is in sight (`am force-stop`, `simctl terminate`).
- Phone app, Android: what a page puts in `localStorage` is on the disk up to a second later, and an app closed before that has lost it.
  What must be there goes to the app itself (`Left.kt`, or a command). Try what leaves the screen (home, the camera, a recording) with
  « Ne pas conserver les activités », turned on in the developer options (`settings put` is not enough): the app then ends half a second
  after it was left.
- Phone app, Android: the camera is an app of its own. Short of memory, the system closes Khairan while it is open, and wry then loses the
  photo: the note asks for it once it is back (`app/mobile/src/photo.rs`). Try it again after each version of wry: a note, « Prendre une
  photo », `adb shell am kill app.khairan.mobile`, then the photo.
- Phone app, trying a recording: a simulator's and an emulator's microphone are the computer's. Build with
  `--features made-up` and put `sound.wav` (16 kHz, mono, 16 bits), `script.json` and, if wanted, `speed` in `made-up/` of
  the app's data folder. `SpeechAnalyzer` does not run in the simulator.
- Phone app, trying the sync: the computer is played by `khairan serve` with its own
  `KHAIRAN_HOME`, never the user's data. The iPhone simulator shares the Mac's network and has no camera
  (the code is pasted). The Android emulator goes out but nobody can call it: what the computer writes
  arrives at the phone's next turn, about a minute later, and not at once.
- Phone app, what has the focus (the keyboard, and where a screen reader is): what is moved in the page loses it, and what is still
  `inert` takes none, so it is taken and given back after `tick()`. `keepFocus()` is called as a component is made: in its `onMount`, a field
  of its own has it already. A `role="dialog"` is read in full each time it is shown again: what is long (a page, a transcript) is a `region`
  with a name. A `<label>` with no words in it takes from its field the name that its placeholder gives: use `toField` (`src/mobile/focus.ts`).
- Phone app, trying a screen reader: TalkBack is in the « Google Play » images of the emulator. It does not see what `adb shell input` does:
  send the finger through the emulator's console (`event mouse`, moved a little), and read what it says in its log, set to « VERBOSE » in its
  own settings. `uiautomator dump` turns it off. The iPhone simulator has no VoiceOver.
- Phone app, trying the widgets: a computer's clipboard is not yours. Start simulators and emulators without their window, which
  share it (`simctl boot`, `emulator -no-window`), and use `simctl pbcopy <device>`, never `pbcopy`. `am force-stop` also takes the
  touch from every widget of the app: to play an app that is closed, go home and `am kill`.
- Phone app, iPhone widgets: `Toggle(isOn:intent:)` dims the whole line and does not draw it again; use `Button(intent:)`. A widget is
  drawn again as soon as the intent of its button has answered: the intent waits for the file to say what it did
  (`gen/apple/Intents/RecordingIntents.swift`).
- Phone app, iPhone: WebKit opens the keyboard and the camera for the user's own touch only, and one on a widget is none.
  `PhonePlugin.asTouched` gives the page the focus, hides it and shows it again, then runs a script of the app: try it again after
  each version of iOS (« Nouvelle note » from the home screen, app closed and open).
- Phone app, Android: with `uiMode` in `configChanges`, a light or dark chosen in the app reaches the page only once the window is told
  (`decorView.dispatchConfigurationChanged`, `Appearance.kt`). An alarm that does not wake the phone may come minutes late: a widget
  counts from the hours in its file, never from how many times it was drawn.
- Phone app, iPhone: iOS opens the island for an alert once it has drawn the update that came with it, a second or two later. Another
  update sent meanwhile takes its place and the island stays shut: `draw` sends none until then (`plugin/ios/Sources/Outside.swift`).
- Phone app, iPhone: the page hears of the caret that a touch puts in a note (`selectionchange`) after the timers that are due, and CodeMirror writes
  its own 10 ms after the focus: `app/ui/src/mobile/caret.ts` tells it first. A simulator, faster than a phone, seldom shows the caret lost: make the
  page wait 40 ms at the focus to see it, and try it so after each version of CodeMirror.
- Phone app, iPhone: `SpeechAnalyzer` answers a request to conclude only once it was given a little more sound, and cuts the word
  that starts in what it was already given (`crates/khairan-audio-phone/src/system.rs`). It runs on a Mac too (macOS 26): measure there.
- Watches: nothing goes through Google's `DataClient`, which keeps a copy online (`MessageClient` and `ChannelClient` only, to a phone
  that `isNearby`), and Apple's `updateApplicationContext` carries only what `docs/contracts.md` §12 lists: a test of each side refuses more.
  A watch face, a tile or a reminder opens a page and never the microphone.
- Watches, the Apple app is a project of its own (`app/mobile/watch/apple`): Tauri gives `-sdk` to `xcodebuild`, which would build a watch
  target of the iPhone's project for the iPhone. `embed.sh` builds it and puts it in the iPhone's app; in a simulator only with
  `KHAIRAN_WATCH=1` given to `xcodebuild` itself (Tauri does not pass the environment on). Its icons have no alpha, or the App Store refuses them.
- Watches, trying them: with `made-up`, a local socket plays the link and `sound.wav` the microphone. The phone cannot speak first there:
  leave the app and come back for the watch to ask again. Without a watch simulator, `swift build --product WristStage` in `app/mobile`
  draws the Apple Watch's screens on a Mac.
- Watches, Wear OS: with the wrist down no page is drawn again, so what must go on then (an answer that comes, a question being said) is
  followed in `Khairan`, not in a page. `Link.near` waits for the system: never on the main thread.
- Watches, Wear OS: what a release build must keep for someone outside the app (`android_wear_capabilities`, read by Google's services) is
  written in `res/raw/keep_*.xml`: a `tools:keep` in `res/values` is not read. A debug build takes nothing out, so an emulator shows no
  difference: look for the name with `aapt2 dump resources` in the release APK.
- Watches, Wear OS, a screen reader: one finger goes from one thing to the next, two scroll, and the pages of a pager are not turned: with
  TalkBack on (`explored()`), those of a recording follow one another in a list. When a page takes the place of another, TalkBack may start
  with what is nearest to the top, whatever the order given: it is told of the hour half a second later (`saidLast`). What changes on a page
  that stays is the name of its pane (`tells`): a live region in a list is said again each time the list moves. TalkBack is in the emulator's
  images and does not see `adb shell input`: send one finger through the console (`event mouse`), and two by writing to `/dev/input` from a
  small program, since `sendevent` is too slow for a gesture.
- Watches, Swift: a closure made on the main actor and called from a recording or sending thread ends the app: write it `@Sendable`.
  Kotlin: `OffsetDateTime.toString()` leaves out seconds that are zero, which the core refuses: use a formatter.

## Skills

Step-by-step procedures in `.claude/skills/<name>/SKILL.md` (readable by any agent):

| Skill | When |
|---|---|
| `prepare-pr` | before opening or updating a pull request |
| `api-command` | adding or changing an API command (UI ↔ core) |
| `migration` | changing the SQLite schema or a setting |
| `decisions` | recording a maintainer decision that changes `PLAN.md` or the rules above (`docs/decisions.md`) |
| `screenshots` | regenerating the documentation screenshots |
| `release` | preparing a new version |
