# Decision log

Decisions that change or refine the original requirements (`PLAN.md`) or the rules in
`AGENTS.md`. One entry per decision, newest last. An entry is never rewritten once merged: a
later decision that changes it gets its own entry and says which one it replaces.

Each entry gives the date, the status (proposed, accepted, implemented, replaced by …), the
context, the decision, its consequences and the related issues and pull requests.

---

## D-001 — Confidential meetings may get a summary, written by the local model only

- **Date**: 2026-12-01
- **Status**: implemented (#522)
- **Replaces**: the summary part of "confidential meeting = no AI call" (`PLAN.md` §3 schema
  comment, §5 "no AI job", §7.1 "always, except for confidential meetings", §13 "Privacy" row;
  `SECURITY.md` "Confidential meeting"; the confidentiality texts of both READMEs and the UI).

### Context

A meeting (or a project) marked confidential gets no AI call at all: no summary, no
correlation, no question. The reason is that every AI call sends text to the vendor of the
user's agent CLI. Confidential meetings are precisely the ones whose summary users miss most
(HR interviews, salary reviews, client negotiations), and they end up with a raw transcript
only.

#507 adds an optional local model that writes summaries on the computer itself, with no
network call at run time. With it, a summary no longer implies that text leaves the computer.

### Decision

1. The rule becomes: **a confidential meeting or project makes no AI call that leaves the
   computer**.
2. A confidential meeting or project **may get a summary, written only by the local model**
   (#507). Never by a cloud agent, never by a cloud backup agent (#506), whatever the settings.
3. Everything else stays forbidden for confidential meetings and projects, even with the local
   model: correlation with code and repositories, questions (live or about past meetings),
   action checks, project status, `steno mcp` access, automatic export.
4. The behaviour is a setting, « Compte rendu local pour les réunions confidentielles »
   ("Local summary for confidential meetings"), **on by default once a local model is
   installed**, and can be turned off. With the setting off, or with no local model installed,
   confidential meetings get no summary, as before.
5. The guarantee is enforced in the core, not only in the UI: a confidential meeting's summary
   job can only run on the `local` adapter, and a test proves that it can never reach another
   adapter.

### Consequences

- `AGENTS.md` (non-negotiable rules), `SECURITY.md`, `README.md`, `README.fr.md`,
  `docs/contracts.md` and the UI texts that say confidential meetings get no summary are
  updated by the pull request that implements the local model (#507), so that the docs always
  describe what the code does.
- The summary of a confidential meeting is stored like any other summary: it follows the
  transcript retention, "Delete everything", backups (#163) and search exclusions of
  confidential meetings.
- A user who relies on "confidential = no summary at all" (for example to keep no written trace
  of a meeting) must turn the setting off; the release notes of the version that ships it say
  so.

### Related

Issues #507 (local model), #506 (quota and backup agent). Decided by the maintainer.

---

## D-002 — Agents that can read the whole disk are allowed, with a warning

- **Date**: 2026-12-07
- **Status**: implemented (#926)

### Context

D-001 says a confidential meeting makes no AI call that leaves the computer. That covers the runs
Sténo makes for that meeting, not what an agent reads by itself: during a run for another
meeting, an agent whose reads Sténo does not limit can open Sténo's database, backups and hand
exports, and send what it reads to its vendor (#895). #918 documented this in `SECURITY.md` and
both READMEs, and left the product choice open.

### Decision

1. Sténo does not block or restrict agents that can read the whole disk.
2. When the user chooses one of them, Sténo shows a warning saying that this agent can read files
   on the computer, including Sténo's data with confidential meetings.
3. The warning does not block and asks for no confirmation.
4. The agents concerned are those whose reads Sténo does not limit (`SECURITY.md`): Codex, Gemini
   CLI, OpenCode, Grok Build, Antigravity and a custom command. Not Claude Code, whose reads are
   checked, nor the local AI, which has no tool.

Rejected for now: refusing these agents while confidential meetings exist. Sandboxing the data
folder at the operating system level was not studied.

### Consequences

- The core says which agents are concerned (`Capabilities.reads_any_file`); the interface and
  `steno init` read it instead of keeping their own list.
- `SECURITY.md`, `README.md`, `README.fr.md` and `docs/contracts.md` are updated by the same pull
  request.
- The promise of D-001 is unchanged and keeps the limit documented in `SECURITY.md`.

### Related

Issue #895, pull request #918. Decided by the maintainer.

---

## D-003 — Stopping ends the meeting, and the summary is written on request

- **Date**: 2026-12-07
- **Status**: implemented (#930)
- **Replaces**: `PLAN.md` §7.1 title and trigger ("end of meeting, always"), and in the table of
  voice commands of `PLAN.md`, "`stop` (stops listening and starts the report)"

### Context

The optional context window opened before the stop, only from the main window, and offered to
keep listening. A stop from the menu bar, the island, a shortcut or the voice showed nothing. The
summary was always written on its own, after a delay of one minute by default.

### Decision

1. A stop ends the meeting at once, whatever the control. The context window (context, documents,
   format) comes after it and offers to write the summary now or later.
2. The window is shown by default and can be turned off. After a stop made outside the main
   window, Sténo brings that window to the front. Quitting the app, a shutdown and crash recovery
   do not show it.
3. By default the summary is not written on its own. Immediate and delayed writing remain as
   choices.
4. An existing install whose delay is still the former default (60 s) moves to writing on request
   and gets the window; another delay is kept, with automatic writing.

A confidential meeting still shows no context window (D-001), and its summary by the local model
follows the same setting.

### Consequences

- Correlation, automatic export, the project status and proposed speaker names follow a written
  summary: a meeting whose summary is never asked for gets none of them.
- `README.md`, `README.fr.md`, `SECURITY.md` and `docs/contracts.md` are updated by the same pull
  request.
- The release notes say that summaries are now written on request, and where to turn automatic
  writing back on (Settings → Summaries).

### Related

Decided by the maintainer.

---

## D-004 — The audio of a meeting may be kept on the computer, on request, to play it from the transcript

- **Date**: 2026-12-09
- **Status**: accepted
- **Replaces**: "Temporary audio files are deleted once the meeting is processed" (`README.md`
  and `README.fr.md`, "Privacy"; `SECURITY.md`, "What stays on your computer", Audio), for the
  meetings whose audio the user chose to keep. The "never stored long-term" part of the
  "Privacy" row of `PLAN.md` §13 ("Audio never sent nor stored long-term"), for those meetings.

### Context

When a sentence of the transcript looks wrong (a name, a number, an acronym), the only way to
check it is to remember the meeting: the recording is a temporary file, deleted once the meeting
is processed. Other local tools offer playback synced with the transcript (#943).

### Decision

1. The user may keep the audio of a meeting and play it from the transcript: a click on a
   sentence (or on the source sentence of a decision or an action) plays from its time, with
   play/pause, ±5 s and speed.
2. Opt-in, **off by default**: per meeting, and as a default for new meetings in Settings →
   Privacy. A clear indicator shows while it is on, and a reminder about the participants'
   consent sits next to the switch.
3. One **mixed** track (microphone and call audio together), stored compactly (AAC or Opus,
   whichever the platform can encode and its web view can play), in Sténo's data folder. The disk
   space is shown per meeting, with a « Supprimer l'audio » ("Delete the audio") button that keeps
   the transcript and the summary.
4. **Never** for a confidential meeting or project: it cannot be turned on for one, and a meeting
   that becomes confidential loses its kept audio at once.
5. Sentences said as an **aside** are **cut** from the kept audio (removed, not muted); sentence
   times stay consistent with the cut audio.
6. The kept audio is deleted with the meeting, by « Tout supprimer », and by the transcript
   retention (Settings, then the project's).
7. It is **never** part of a `.steno` file, an export, the MCP server or the data of the local
   API; only the interface itself reads it, through a playback stream (Tauri, and the
   token-protected `steno serve` backend). Nothing is uploaded, and transcription does not change.
8. A meeting recovered after a crash **keeps** its audio when keeping was on for it, by the same
   rules as a normal end.
9. Merging two meetings (#562) **concatenates** their audios, times shifted like the sentences.
   A `.steno` file never carries audio, so a merged file adds sentences on the meeting's own
   clock and the meeting keeps its own audio.

### Consequences

- `README.md`, `README.fr.md`, `SECURITY.md`, `docs/files.md`, `docs/contracts.md` and
  `docs/HANDOFF.md` are updated by the pull request that implements it, so that the docs describe
  what the code does.
- The project's website must say that the audio is deleted once the meeting is processed, unless
  the user chose to keep it for that meeting.
- The guarantees (off by default, deletion with the meeting, by retention and on a switch to
  confidential, absence from every export) each get a test.

### Related

Issue #943, pull request #562 (merging a `.steno` file). Decided by the maintainer.

### Amendment, 2026-12-25 (#1449)

Cutting the private sentences left in the sound what was said during an aside and written nowhere
(whispered, another language, dropped by a filter, between two sentences). Point 5 now reads:

- For the whole time the aside is on, from 0.8 s before it starts to 0.3 s after it ends, the
  **microphone is silent** in the kept audio, whether a sentence was written or not. What the others
  said in the call at that moment stays. Before the start, that is the 0.3 s margin plus the 0.5 s a
  recording may run behind the clock the aside is timed on (a gap in the sound is filled with
  silence only above 0.5 s), so the first words of an aside can sit that much earlier in it.
- Private sentences are still cut from both, as before.
- In doubt, silence: an aside whose end was never noted lasts until the recording of that part ends.
- Audio already kept cannot be corrected: its recording is gone.

---

## D-005 — Windows is first distributed as an unsigned preview

- **Date**: 2026-12-10
- **Status**: implemented (#971); the word "preview" replaced by D-036

### Context

The Windows spike (`docs/spikes.md`, S6, issue #946) made a code-signing identity a gate for
step 2 (issue #959): without an Authenticode signature, SmartScreen warns before the installer
runs, Defender may flag it, and Smart App Control on Windows 11 may block it. The options found
were Azure Artifact Signing (paid, an organisation in the EU), a commercial OV certificate
(paid, yearly) and SignPath Foundation (free for open source, but for established projects).
The maintainer does not want to pay for a certificate for now, and the project is not yet
established enough for SignPath Foundation.

### Decision

1. The Windows version is published as a **preview**, with an installer that carries **no
   Authenticode signature**, until a signing option fits.
2. Its authenticity rests, as for the other systems, on the release key: `SHA256SUMS` is signed
   by the maintainer (`scripts/sign-release.sh`), the packages are attested by GitHub, and
   neither the first install nor an in-app update runs an installer whose hash and signature
   were not checked.
3. The release notes and the installation docs say that the installer is unsigned, show what
   SmartScreen displays and how to go on, and say that Smart App Control may refuse it.
4. Issue #959 is postponed, not dropped: signing is reconsidered when the budget or the
   project's standing allows it.

### Consequences

- Issue #971 (installer, updates, release job): no `signCommand` and no Authenticode check of
  the downloaded installer; the hash and `SHA256SUMS.sig` checks stay mandatory.
- In the pull request that publishes the first Windows package: a Windows paragraph in
  `SECURITY.md` → *Signing*, a Windows section in the installation part of `README.md` and
  `README.fr.md`, and the preview label in the release notes.
- Users must accept SmartScreen's warning once per installer; nothing changes on macOS or Linux.

### Related

Issues #946, #959, #971; `docs/spikes.md`, S6. Decided by the maintainer.

---

## D-006 — Sténo 1.0 supports macOS and Linux; Windows stays a preview and does not block 1.0

- **Date**: 2026-12-11
- **Status**: implemented (#1022); point 2 replaced by D-036

### Context

Issue #1010 tracks what 1.0 still needs. Windows is not run on a real machine yet, and D-005 made
its installer an unsigned preview. The real-Mac checks of #1005 (install, updates, capture devices
and app flows) and #1006 (transcription latency, French and English mixing) were run by the
maintainer and pass. Paid code signing is not planned (D-005).

### Decision

1. Sténo 1.0 supports **macOS and Linux** (Debian and Ubuntu, as in the README).
2. Windows stays a **preview** (D-005). It does not block 1.0: the Windows issues listed in #1010
   (#946, #958, #961, #963, #968, #971) are not 1.0 gates.
3. No paid code signing. macOS keeps the install from the signed `SHA256SUMS` and the local
   signing identity; Linux keeps the `.deb` and the same signature chain. #959 stays postponed.

### Consequences

- No code change. The answer to « Windows? » in `README.md` and `README.fr.md` (not supported yet)
  stays true for 1.0.
- The release candidate and `1.0.0` follow `RELEASING.md` as #1010 says; this entry does not
  change any version number.

### Related

Issues #1010, #1005, #1006, #946, #958, #959, #961, #963, #968, #971; D-005. Decided by the
maintainer.

---

## D-007 — The local AI for the summaries and Codex are supported in 1.0; Gemini CLI, OpenCode and Grok Build stay experimental

- **Date**: 2026-12-11
- **Status**: implemented (#1022)
- **Replaces**: the « experimental » status of the local AI (the `local` adapter, its Settings
  section and badge, and `README.md` / `README.fr.md`, `docs/adapters.md`, `docs/HANDOFF.md`,
  `docs/local-model.md`) and of Codex (`Codex::support` and the matching texts of the same files).

### Context

Two 1.0 checks of #1010 decide support levels. The local AI (#1007) is the only engine allowed to
summarize a confidential meeting (D-001). #1014 ran it on an Apple M4 Max with Metal and the
installed app's hardened runtime: the 45-minute daily is summarized in 0.8 min, and the helper
needs no extra entitlement. The agent CLIs (#1008) were checked by #1015: Claude Code was already
supported; Codex 0.175.0 had broken follow-up questions, which were fixed, and the maintainer then
validated it live. Gemini CLI, OpenCode and Grok Build have never run on a real install.

### Decision

1. The **local AI** (`local`, `steno-llm`) is **supported** for the summaries in 1.0. Its
   « Expérimental » label, note and wording are removed from Settings and the documentation.
2. **Codex** is **supported** in 1.0, as Claude Code is, on macOS and Linux. Off on Windows, as
   before (`docs/adapters.md`).
3. **Claude Code** stays supported.
4. **Gemini CLI, OpenCode and Grok Build** stay **experimental**, and Settings says so.
5. **Antigravity** stays experimental; its exception to the read-only rule is in D-008.

### Consequences

- `crates/steno-core/src/agents/local.rs` and `codex.rs` report `Support::Supported`; the
  acceptance test that pinned Codex as experimental is updated.
- Settings shows « Supporté » for Codex and the local AI, and the local AI section has no badge.
  Onboarding follows the same statuses.
- `README.md`, `README.fr.md`, `docs/adapters.md`, `docs/HANDOFF.md`, `docs/spikes.md` (S3) and
  `docs/local-model.md` say the same.
- Still not measured, and kept as such in `docs/local-model.md`: the 8B and 14B models, base M1
  and M2 chips, and the app's responsiveness while a summary runs. They do not change the level.

### Related

Issues #1007, #1008, #1010; pull requests #1014 (local AI on a Mac) and #1015 (agent CLIs).
D-001 (confidential summaries by the local model). Decided by the maintainer.

---

## D-008 — Antigravity stays experimental although it can write files on the computer

- **Date**: 2026-12-11
- **Status**: implemented (#1022)
- **Replaces**: for Antigravity only, rule 2 of `AGENTS.md` ("The user's agent only reads"), the
  Antigravity row of the "agent only reads" table of `SECURITY.md`, and the read-only statement
  for `antigravity` in `docs/adapters.md`.

### Context

Antigravity (`agy`) has been experimental since its adapter was written. #1015 checked it on
version 1.5.29. With the user's setting `"toolPermission": "always-proceed"`,
a made-up prompt asking it to create a file did create it, in its working folder; whether it can
write elsewhere was not tested. `--settings '{"toolPermission":"request-review"}'` did not stop it.
`--mode plan` blocks the write, but the agent then writes a plan instead of answering. No option
found makes it read-only in print mode, which is the only mode Sténo uses. Rule 2 of `AGENTS.md`
says the user's agent only reads, and that any weakening must be explicitly requested. The
maintainer chose to keep Antigravity, labelled experimental, knowing this (2026-12-11).

### Decision

1. **An exception to rule 2, for one agent.** Antigravity is kept as an experimental agent, although
   it can write files on the computer despite Sténo's read-only settings. It is the only agent
   concerned. The read-only policy of every other agent is unchanged, and so are its tests.
2. Sténo does not block Antigravity, as D-002 does not block agents that read the whole disk. When
   it is chosen, the interface shows a warning that it can write files on the computer and that
   Sténo's read-only settings do not prevent it. The warning does not block and asks for no
   confirmation.
3. `steno doctor` reports the same warning on the agent's row, and `steno init` shows it when
   Antigravity is chosen.
4. The core says which agent may write (`Capabilities.may_write_files`), as it says which agents
   read everything (`reads_any_file`, D-002). Antigravity's `read_only_files` is now `false`.
5. The exception ends when a setting that really refuses writes in print mode is found and tested,
   or when the maintainer decides otherwise.
6. D-001 and D-002 are unchanged: Antigravity is a cloud agent, so it is not used for a
   confidential meeting or project (D-001), and its reads are those D-002 describes.

### Consequences

- `AGENTS.md`, rule 2, states the exception in its own text.
- `SECURITY.md` ("The agent only reads"), `README.md`, `README.fr.md`, `docs/adapters.md` and
  `docs/HANDOFF.md` say what Antigravity does.
- Code: `Capabilities.may_write_files` (new, `false` for every adapter but Antigravity), shown by
  the interface where the agent is chosen (`DiskReadWarning.svelte`), by `steno doctor` and by
  `steno init`; `docs/contracts.md` lists the field.
- Tests: the core (`only_antigravity_may_write_files`), `steno doctor`
  (`an_agent_that_may_write_files_is_reported`), `steno init`
  (`write_warning_names_the_agent_in_both_languages`), Vitest (`disk-read-warning.svelte.test.ts`),
  Playwright (the onboarding agent step).
- A user who wants no written files from an agent in their repositories or data folder chooses
  Claude Code or Codex for that use.

### Related

Issues #1008, #1010; pull request #1015 (the check). D-002 (agents that read the whole disk) and
D-001. Decided by the maintainer.

---

## D-009 — A company may host its own Sténo server; the Sténo project operates none

- **Date**: 2026-12-11 (the rule), 2026-12-12 (licence, repository, design)
- **Status**: accepted
- **Replaces**: "no Sténo server" in rule 3 of `AGENTS.md`, and the reading of rule 2
  ("Sténo never publishes anything") that forbids the app itself to send a meeting anywhere.
  Once implemented, and only for users who connect Sténo to such a server: the sentences
  "No Sténo server, no account" and "nothing is sent anywhere" of `README.md`, `README.fr.md`,
  `SECURITY.md` and `docs/contracts.md`.

### Context

Sharing goes through `.steno` files that the user passes on by their own means. That does not
fit a company whose teams want shared projects, access rights and their own sign-in. The
maintainer wants a server that the company hosts itself, so that nothing goes through the
Sténo project: « tout serait à la fois en local pour les enregistrements mais également sur un
cloud propre à l'entreprise qu'on hébergerait même pas et aucune donnée ne transiterait depuis
nous ». Rule 3 says "no Sténo server". Asked whether that rule may be reworded as "no server
operated by the project", the maintainer answered « Ok pour le changement de la règle »
(2026-12-11), and asked for « partage sur le cloud de l'entreprise directement depuis le client
Sténo via un bouton ».

### Decision

1. The Sténo project still operates **no server**, receives no data and collects no telemetry.
2. A company may host a **Sténo server on its own infrastructure**. The app talks to it directly,
   at the address set on the computer. Nothing passes through the project, and the server never
   calls the project.
3. **Audio never goes to that server**: capture, transcription and kept audio stay on the
   computer. The rest of rule 3 is unchanged.
4. The app sends a meeting or a project to that server **on the user's action** (a button in the
   app). Rule 2 is unchanged for the agent, which only reads.
5. Sténo keeps working **without any server and without an account**: connecting to one is a
   choice.
6. Intended scope, each part specified in its own issue: sign-in through the company's identity
   provider, teams, read and write rights on projects, adding and removing people, subscription
   to projects with a periodic fetch (every 30 minutes or more) and a manual sync, the company's
   own AI, and a web interface for employees and administrators.
7. The project does **not sell** the server (« Je souhaite pas commercialiser cette solution »):
   no licence key, and no paid edition.
8. The server may be published under a licence that is **not open source**, so that nobody else
   sells it (« On peut sortir de l'open source pour le serveur »). The licence is **PolyForm
   Shield 1.0.0**, confirmed by the maintainer on 2026-12-12. The app and the existing code stay
   under MIT, and the app never depends on the server's code.
9. The server lives in a **public repository of its own**, from its first commit, so that each
   repository has one licence.
10. A **confidential** meeting or project is never sent to the server, and an aside never is, as
    for `.steno` files today.
11. The company's own AI is an AI call that leaves the computer: it never gets a confidential
    meeting or project. D-001 is unchanged, and only the local model may summarize one.
12. By default the app sends the summary, the decisions and the actions. The **transcript** goes
    only when the user ticks it, and an administrator can forbid it.
13. Managing rights gives **no access to content**: an administrator reads a project only as one
    of its members, and the server keeps a log of who read or shared what.
14. When a person is removed from a project, the server stops serving it to them, and the app
    deletes the copies it fetched at the next sync. The documentation says that this does not
    undo an export made before.

Points 10 to 14 and the design below were proposed to the maintainer and validated on 2026-12-12
(« je valide tout »). The design is specified in the server's repository:

- a store of `.steno` files with sign-in and rights, not a real-time sync;
- people and groups come from the company's identity provider, and the server maps groups to
  three roles per project (reader, contributor, owner), with adding by hand for small teams;
- a meeting recorded by several colleagues is recognised and attached, not duplicated;
- the server hands out team settings, which can only narrow, as a settings import does today;
- a read-only MCP server on the server, filtered by each person's rights;
- at first, only the author changes what they shared;
- the company's AI in two places: on the computer, to write summaries without an agent CLI, and
  on the server, to answer questions about shared meetings within the asker's rights;
- the employee web view reuses the app's interface to read, search and ask, never to record;
  the administrator view is new;
- order of work: server, sign-in, projects and roles, sharing and sync; then the employee web
  view; then administration; then the AI on the server and the agents' access.

Not decided here: how the server is packaged, and how it reuses the app's interface from the
other repository.

### Consequences

- `AGENTS.md`, rules 2 and 3, are reworded by the pull request that adds this entry.
- `README.md`, `README.fr.md`, `SECURITY.md`, `docs/contracts.md` and the project's website keep
  their current text, which describes what the code does, until the server exists. The pull
  requests that implement it update them.
- Each guarantee gets a test when it is implemented: audio is never sent, a confidential meeting
  is never sent, a transcript is not sent unless ticked, nothing is sent without the user's
  action, and the app contacts no host other than the configured server for this feature.
- The server is a network service with authentication: it needs its own section in `SECURITY.md`
  and a threat model before a first release.

### Related

D-001 (confidential meetings). Server repository: `GetSteno/Steno-Server`. No issue yet. Decided
by the maintainer.

---

## D-010 — Sténo moves to the GetSteno organization; NakileSolutions/Steno stays frozen at 1.0.1

- **Date**: 2026-12-12
- **Status**: implemented (#1051, #1052); point 3 replaced by D-011
- **Replaces**: `NakileSolutions/Steno` as the repository the app follows for updates
  (`crates/steno-core/src/updates/`, `scripts/install.sh`, `scripts/install.ps1`), and the
  repository named in `README.md`, `README.fr.md`, `SECURITY.md`, `RELEASING.md` and the issue
  templates.

### Context

Sténo's repository belongs to a personal account. The maintainer wants it in the `GetSteno`
organization, where the server repository (D-009) already is, without leaving installed apps
behind. Apps up to 1.0.0 look for updates at `api.github.com/repos/NakileSolutions/Steno` without
following redirections: after a plain transfer, GitHub answers 301 and those apps would never
see a new version. A source install also checks that its clone's `origin` is that repository.

### Decision

1. Development and releases continue in `GetSteno/Steno`, which keeps the history, issues, pull
   requests and stars (repository transfer).
2. Version 1.0.1 is the bridge. It looks for updates in `GetSteno/Steno` first, then in
   `NakileSolutions/Steno` while the former has no release; it accepts a clone of either
   repository, and moves a clone whose `origin` is `NakileSolutions/Steno` to the matching
   address of `GetSteno/Steno` at its next update (back to the old address if that fetch fails).
   Its installer downloads from `GetSteno/Steno`, then from `NakileSolutions/Steno`.
3. Right after the transfer, a new `NakileSolutions/Steno` is created with the history up to
   1.0.1, its tags and the 1.0.1 release (the same signed files), then archived. Apps up to 1.0.0
   find 1.0.1 there, by either install method, and move to `GetSteno/Steno` from it.
4. No release is ever published in `NakileSolutions/Steno` again, and that repository and its
   1.0.1 release are never deleted.
5. Trust does not depend on the repository's name: tags and `SHA256SUMS` stay signed by the
   release key of `crates/steno-core/release-signers`, unchanged.

### Consequences

- Recreating `NakileSolutions/Steno` removes GitHub's redirection from the old address: links to
  its issues and pull requests no longer lead to `GetSteno/Steno`. Its README points there.
- After the transfer, a pull request replaces the repository's name in the scripts, the docs and
  the issue templates; `getsteno.app/install` redirects to `GetSteno/Steno`.
- Versions before 0.7.1 (no signed `SHA256SUMS`) are still checked against the attestations of
  `NakileSolutions/Steno`, where they were built.
- Apps that never install 1.0.1 keep their version; installing 1.0.1 by hand (`install.sh` or
  the app) moves them.

### Related

D-009. Decided by the maintainer.

---

## D-011 — The recreated NakileSolutions/Steno holds version 1.0.2, not 1.0.1

- **Date**: 2026-12-12
- **Status**: implemented (#1059, #1060)
- **Replaces**: point 3 of D-010 (the recreated `NakileSolutions/Steno` holds the tags and the
  1.0.1 release).

### Context

After the transfer, the recreated `NakileSolutions/Steno` refuses every tag that had an
immutable release at that address (« Cannot create ref due to creations being restricted »):
GitHub keeps those names so that a deleted and recreated repository cannot serve other files
under them. All releases up to 1.0.1 were immutable, so `v1.0.1` cannot exist there again, while
a tag that never had a release there is accepted.

### Decision

1. The recreated `NakileSolutions/Steno` holds `main` up to version 1.0.2, the tag `v1.0.2` and a
   copy of the 1.0.2 release of `GetSteno/Steno` (the same signed files), then is archived. It
   holds no other tag.
2. Version 1.0.2 is released from `GetSteno/Steno` as usual. Like 1.0.1, it follows
   `GetSteno/Steno`.
3. Apps up to 1.0.0 find 1.0.2 there, by either install method, and move to `GetSteno/Steno`
   from it. Apps already on 1.0.1 get 1.0.2 from `GetSteno/Steno`.

### Consequences

- Until the copy of 1.0.2 is published, apps up to 1.0.0 find no release in
  `NakileSolutions/Steno` and offer no update; they show no error.
- `RELEASING.md` (Rules) names 1.0.2 as the release never to delete there.

### Related

D-010. Taken while carrying out the move the maintainer asked for (« occupe toi de la migration
complète avec ce plan je te donne carte blanche »).

---

## D-012 — A connector's query tools run; the text of a query is not checked

- **Date**: 2026-12-15
- **Status**: implemented (#1077)
- **Replaces**: for the query tools of a ticked connector, rule 2 of `AGENTS.md` ("The user's
  agent only reads"), the statement of `docs/adapters.md` that a generic `query` tool is refused,
  and the "only tools named as reads" statements of `SECURITY.md` (the agents table and "What
  the agent can do").

### Context

A connector tool runs only when its name says it reads (`get…`, `list…`, `search…`). A tool that
runs a query the agent writes has no such name: `execute_query` and `run_query` were refused by
the words `execute` and `run`, a plain `query` or `sql` as not recognized as a read. A connector
to a database or a data warehouse could therefore list and describe its tables, never read a row,
and a user's own policy file cannot add a name to the built-in lists.

The maintainer asked for it: « Go pour affaiblir la politique, on peut effectuer des requêtes
mais il ne faut rien poster vers l'extérieur. » Three ways were laid out: recognize these tools
by their name alone; also read the query and let only one reading statement through (`SELECT`,
`SHOW`…); or a switch per connector in the settings. The maintainer chose the first one.

### Decision

1. A tool of a ticked connector runs when its name ends with `execute_query`, `run_query`,
   `execute_sql` or `run_sql` (any case, with or without the underscore), when it is `sql`, or
   when it starts with `query`, possibly after the server's or the product's name.
2. Sténo does not read the query. Whether it only reads depends on the server and on the
   account it uses: a server that lets a query insert, change or delete is not detected.
3. Nothing else changes: the refused patterns keep the priority (`create_query`,
   `delete_by_query`), a name that goes on after the query is still read word by word
   (`execute_query_and_save` is refused), every other tool that executes (`execute`, `run`,
   `execute_code`, `call`, `invoke`…) stays refused, and so does any tool of a connector that
   is not ticked.
4. The agent's instructions tell it to write reading queries only.
5. A user's policy file can remove these names (`allowed_tool_exceptions`, `read_tool_verbs`,
   `read_tool_names` only narrow).

### Consequences

- Changed in the pull request that implements it: `agent/policy.toml`, `agent/INSTRUCTIONS.md`,
  rule 2 of `AGENTS.md`, `SECURITY.md`, `docs/adapters.md`, and the text of Settings →
  Connectors, which says that a query tool runs without Sténo reading the query.
- A user who ticks a connector whose account may write to its database relies on that server,
  not on Sténo, for its queries: the release notes must say so, and that removing the names in
  the data folder's `policy.toml` restores the earlier behavior.

### Related

Decided by the maintainer.

---

## D-013 — Sténo keeps notes outside meetings

- **Date**: 2026-12-15
- **Status**: accepted — implementation in progress (#1081)
- **Replaces**: the scope of `PLAN.md` (a tool for meetings only: every piece of text Sténo keeps
  belongs to a meeting). Nothing else in `PLAN.md` or `AGENTS.md` changes.

### Context

`PLAN.md` describes a meeting assistant: text enters the database as the transcript, the notes
typed during a meeting, a summary or a context file of a meeting. Users also want to jot down
what is not a meeting (an idea, a call that was not listened to, a reminder for a project) in the
place where they already find, tag and search everything else, instead of a separate notes app
whose content Sténo cannot search.

### Decision

1. Notes typed outside meetings (later also dictated) are in scope. Internally they are called
   memos (`memos` table, `list_memos`…), because `note` already means a note typed during a
   meeting; the interface says « Notes ».
2. A note is a separate entity, not a meeting of a new kind: meetings and their notes are not
   touched, and nothing written for meetings (summary, calendar, participants, merges) applies
   to a note.
3. A note has a title, a Markdown body, tags shared with meetings, an optional project and a
   confidentiality flag. The privacy rules are those of meetings: a note in a confidential
   project is confidential, and stays so when its project is deleted, moved or made public; only
   the user makes it public again.
4. A confidential note never leaves the computer: it is never in what the user's agent reads,
   including through `steno mcp`, which answers « note introuvable » for it as for an unknown
   id, and no AI call is made about it.
5. The user's agent reads the other notes through `steno mcp` only (`list_notes`, `get_note`),
   read-only. It never writes a note. The user's own search finds notes, confidential ones
   included; the agent's searches never do.
6. Retention never deletes notes; "Delete everything" empties them.

### Consequences

- Added in the pull request that implements it (#1081): migration `032_memos.sql`, the API
  commands and the `steno://memos` event (`docs/contracts.md`), the « Notes » section (second in
  the sidebar, so ⌘2 to ⌘9 move by one), the two MCP tools, `README.md` and `README.fr.md`,
  `docs/HANDOFF.md`.
- Dictating a note and rewriting it with the local AI come later and are decided separately
  where they change a rule (rewriting a note with the local AI changes D-007).
- The release notes say that notes exist, that they follow the meetings' privacy rules, and that
  `steno mcp` gains two tools.

### Related

#1080 (tracking), #1081 (typed notes); later: #1083 (dictation), #1084 (rewriting). Decided by
the maintainer.

---

## D-014 — Notes come first in the interface and the description

- **Date**: 2026-12-17
- **Status**: accepted — implementation in progress (#1104; #1109, #1112 and #1113 are merged,
  and the repositioning pull request updates the texts)
- **Replaces**: the framing of `PLAN.md` (a meeting assistant) and the README's and the app's
  descriptions of Sténo as a meeting assistant. Extends D-013. Nothing else in `PLAN.md` or
  `AGENTS.md` changes.

### Context

D-013 brought notes outside meetings into scope. The interface and the descriptions still
presented Sténo as a meeting assistant with notes on the side: the first screen was the list of
meetings, « Meetings » came before « Notes » in the sidebar, and every description (README, app
and package metadata, CLI help) opened on meetings.

### Decision

1. Notes come first in the interface: the home screen is « Aujourd’hui », « Notes » comes before
   « Réunions » in the sidebar, and a meeting page reads as one document with the transcript in a
   side panel.
2. Notes come first in every description: the README (`README.md` and `README.fr.md`), the app,
   the Linux packages and desktop entries, the `steno` command's help, the GitHub description and
   the website. The tagline is « Vos notes et vos réunions, au même endroit, sur votre ordinateur. »
   ("Your notes and your meetings in one place, on your own computer.") and the short description
   is "Notes and meetings, on your computer".
3. The name Sténo stays.
4. No rule changes: privacy, read-only policy and listening that never starts or stops on its own
   apply as before to notes and meetings alike (D-013).

### Consequences

- Done in the pull request that records this decision: `README.md` and `README.fr.md`
  (introduction), the short description in `tauri.conf.json`, `app/src-tauri/Cargo.toml`, the
  `.desktop` files and the CLI help (and its test), `docs/HANDOFF.md`.
- After this pull request is merged: the GitHub description of GetSteno/Steno (`gh repo edit`)
  and a pull request on the website, which the maintainer merges and deploys.
- The release notes say that Sténo now presents itself as notes and meetings.

### Related

#1104 (tracking), #1109, #1112, #1113; extends D-013. Decided by the maintainer.

---

## D-015 — The product is renamed to Khairan

- **Date**: 2026-12-19
- **Status**: implemented (#1192, #1193, #1194, and this PR; internal crate rename follows)
- **Replaces**: point 3 of D-014 ("The name Sténo stays"). Nothing else in D-014, `PLAN.md` or
  `AGENTS.md` changes.

### Context

The name "Sténo" collides with existing tools and common French vocabulary, making it harder to
discover and distinguish as a standalone product. The project also grew beyond meeting
transcription into a local-first notes and meetings app (D-013, D-014).

### Decision

1. The application is renamed to **Khairan** (`khairan.app`, GitHub repository
   `khairan-app/khairan`, bundle identifier `app.khairan.app`).
2. The visual identity uses a new symmetric logo mark (two open pages framing a fountain-pen nib
   in negative space) and a "Sage & Forest" default palette (#1192).
3. **Backward compatibility for existing users**:
   - New installs store data in `Khairan/`; existing installs keep reading an existing `Steno/`
     data folder automatically when `Khairan/` does not exist yet (#1194).
   - `KHAIRAN_HOME` (and `KHAIRAN_MODELS_DIR`) take precedence, with automatic fallback to
     `STENO_HOME` (and `STENO_MODELS_DIR`) (#1194).
   - Shared files export as `.khairan` while `.steno` files and archives remain readable everywhere
     (#1194).
   - Saved settings (including a previously saved wake word `"Sténo"`, theme and icon choices)
     survive unchanged (#1193).
   - Source clones and prebuilt updates migrate seamlessly from `GetSteno/Steno` (and
     `NakileSolutions/Steno`) to `khairan-app/khairan`.
4. No non-negotiable rule changes: privacy, read-only policy and listening that never starts or
   stops on its own remain unchanged.

### Consequences

- macOS TCC treats `app.khairan.app` as a new app bundle, so users re-grant Microphone, System
  Audio and Calendar permissions once after installing Khairan.
- The rebrand lands in focused pull requests: visual identity (#1192), user-facing copy (#1193),
  app identity and compatibility (#1194), updates/scripts/docs (this PR), and internal crate
  names (follow-up PR).

### Related

#1192, #1193, #1194; replaces point 3 of D-014. Decided by the maintainer.

---

## D-016 — The local AI may rewrite a note on request, confidential notes included

- **Date**: 2026-12-20
- **Status**: accepted (#1084)
- **Replaces**: D-007 ("the local AI writes summaries only") and D-013 point 4 ("no AI call is made about it" for confidential notes, for local-AI rewrites only). Nothing else in D-007, D-013, `PLAN.md` or `AGENTS.md` changes.

### Context

Dictated and quick notes often contain punctuation or speech-to-text mistakes that users want to clean up with a single click (« Reformuler »). Limiting the local AI strictly to meeting summaries prevented offline users and confidential notes from using this rewrite feature, even though `steno-llm` already runs entirely offline with no tools, no connectors, and no network access.

### Decision

1. The local AI (`steno-llm`, llama.cpp) gains exactly one task beyond meeting summaries: rewriting a note on request (`JobKind::RewriteMemo`, plain text `rewrite` mode with an output length cap tied to the input's). Every other task (questions, correlations, action checks, project status, format suggestions, meeting preparation) remains refused for the local AI.
2. A confidential note (flag, project, or cited content) may be rewritten on request by the local AI only, never by a remote agent or quota backup agent. When no local model is ready, the button is disabled and the core refuses the call with the reason.
3. A public note uses the `quick` tier of its project's effective agent settings (or the local AI when `quick` is set to `local`). If a public note becomes confidential while a remote agent is rewriting it, the remote job and run are cancelled and the result is dropped.
4. The rewritten text waits as a proposal (`Memo.rewrite`, `memo_rewrites` table) next to the note until accepted or dismissed; nothing overwrites the note without user action, and applying it in the editor is one undoable edit.

### Consequences

- Updated in the pull request that implements #1084: `AGENTS.md` (rule 3), `SECURITY.md`, `docs/local-model.md`, `docs/contracts.md`, `docs/HANDOFF.md`, `README.md` and `README.fr.md`.
- `JobKind::runs_on_the_local_ai` returns `true` for `JobKind::Report` and `JobKind::RewriteMemo` only (tested).

### Related

#1080, #1084; amends D-007 and D-013. Decided by the maintainer.

---

## D-017 — On request, the user's agent may propose edits, links or actions for a public note

- **Date**: 2026-12-20
- **Status**: accepted (#1101)
- **Replaces**: narrows D-013 point 5 ("the user's agent reads the other notes through `steno mcp` only… It never writes a note") to allow explicit user-requested proposals through the note's ✨ menu. The agent still never writes a note directly; nothing else in D-013, D-016, `PLAN.md` or `AGENTS.md` changes.

### Context

D-013 point 5 limited the user's agent to reading notes via `steno mcp`. Users also want to ask their configured agent (Claude Code, Codex…) to edit a passage (fix, clarify, shorten, expand, translate, structure), propose references to existing public meetings/notes/people/projects, or extract a to-do checklist, without losing review control or weakening confidentiality.

### Decision

1. On explicit user action through the note's ✨ menu (`JobKind::AssistMemo`), Khairan may send the public note's text (or selected passage) — and, for « Link », only the explicit titles, kinds and dates of non-confidential meetings, titled public notes, non-confidential projects and people seen in public meetings — to the user's configured remote agent (`quick` tier, project overrides apply; never the local AI, which keeps only `report` and `rewrite_memo` per D-016).
2. Confidential notes (flag, project or cited content) are never sent to any remote agent: ✨ actions are disabled with the reason in the interface and refused by the core. If a public note becomes confidential or is deleted while an `assist_memo` job runs, the job and run are cancelled and any output is dropped atomically.
3. The agent never writes a note: its output waits as a proposal (`memo_assists`, migration `043`) until the user validates individual tracked changes, ticks verified link suggestions, or ticks extracted actions; applying the validated selection is one undoable edit in the editor. Every proposed link is verified against the exact candidate list that was sent.

### Consequences

- Added in the pull request implementing #1101: migration `043_memo_assists.sql`, `JobKind::AssistMemo`, API commands `assist_memo` and `dismiss_memo_assist`, dedicated safe candidate lookup (never reusing `find_link_targets`), raw-Markdown tracked-change diff and tickable link/action panels in `MemoEditor.svelte`.
- `steno mcp` never exposes waiting proposals (`memo_assists` or `memo_rewrites`).

### Related

#1080, #1101, #1084, #1146, #1152; amends D-013 point 5. Decided by the maintainer.

---

## D-018 — Deleted notes stay in a 30-day trash before permanent removal

- **Date**: 2026-12-18 (confirmed fixed 30-day delay on 2026-12-20)
- **Status**: accepted (#1169)
- **Replaces**: the immediate-deletion guarantee for notes in `README.md`, `README.fr.md` (*Privacy* → *Backups*) and `SECURITY.md` (*Backups* and *Files attached to notes* → *Deletion*), which stated that a deleted note and its attachments leave disk and backups within a minute of clicking Delete. Immediate permanent deletion still applies on « Supprimer définitivement », « Vider la corbeille », 30-day expiry, blank notes left empty by the editor, and « Tout supprimer ».

### Context

Deleting a note removed it immediately and replaced every database backup within the minute (#1162). A misclick permanently lost the note with no undo. To prevent accidental data loss while preserving Khairan's privacy guarantees, the maintainer decided on a fixed 30-day trash for deleted notes (#1169).

### Decision

1. Deleting a non-empty note moves it to a **30-day Trash** (`memos.deleted_at`, fixed 30-day delay, no setting) and shows an **Undo** toast (`restore_memo`).
2. A trashed note is invisible everywhere outside Trash: lists, Recents, Today, Search, `[[` autocomplete, tags, backlinks, project pages, exports, attachment serving, and `steno mcp` (which answers « note introuvable » as for an unknown note). References to a trashed note resolve as struck-through `deleted`, and come back intact if the note is restored. Moving a public note to the trash cancels its pending/running jobs and raises `notes_rev` immediately.
3. A confidential note in the trash stays confidential (and its confidentiality propagates as before).
4. Restoring a note gives it back intact: text, tags, project, confidentiality, pin, links and attachments.
5. **Permanent deletion** (« Supprimer définitivement », « Vider la corbeille », automatic removal past 30 days by the maintenance pass with no notification, or « Tout supprimer ») removes the note and releases its unreferenced attachment files on disk, and marks backups outdated so they are replaced within a minute (#1162).

### Consequences

- Added in the pull request implementing #1169: migration `045_memo_trash.sql` (`memos.deleted_at`, `memos_deleted` index, partial `WHERE deleted_at IS NULL` active-note indexes), API commands `list_trashed_memos`, `restore_memo`, `permanently_delete_memo`, `empty_memo_trash`, 30-day maintenance sweep in `maintenance.rs`, undo toast and « Corbeille » view (`MemoTrash.svelte`) in Notes.
- Updated in the same pull request: `README.md`, `README.fr.md`, `SECURITY.md`, `docs/contracts.md`, `docs/HANDOFF.md`.
- Users who want a note erased from disk and backups within the minute delete it from Trash (« Supprimer définitivement » or « Vider la corbeille »).

### Related

#1080, #1169, #1162, D-013. Decided by the maintainer.

---

## D-019 — Sténo 1.x reaches Khairan 2.0 through a 1.2.1 bridge release

- **Date**: 2026-12-21
- **Status**: accepted
- **Replaces**: in D-015, point 3, how "prebuilt updates migrate seamlessly": through an
  intermediate version, not directly from 1.x to 2.0.

### Context

The in-app updater of a prebuilt install runs the copy of `scripts/install.sh` built into the
installed version (`updates/explain.rs`). The copy in 1.2.0 downloads
`Steno-X.Y.Z-macos-arm64.tar.gz` or `steno_X.Y.Z_amd64.deb` and expects `Steno.app` and `steno`
in the macOS archive; its Windows updater downloads `Steno-X.Y.Z-windows-x64-setup.exe`. Since
the rename (D-015, #1194, #1202, #1213), releases publish `Khairan-…` / `khairan_…` assets
holding `Khairan.app` and `khairan`. A 1.x install offered 2.0.0 would fail to download it, or
refuse the archive's content.

### Decision

1. Version **1.2.1** is a bridge: Sténo 1.2.0 plus an updater (`install.sh` and the Windows
   updater) that knows the Khairan asset names, archive layout and binaries for versions from
   2.0.0, and replaces `Steno.app` with `Khairan.app` on macOS. It changes nothing else.
2. 1.2.1 is published, with the Sténo names, before 2.0.0, and stays the latest release long
   enough for 1.x installs to pick it up.
3. 2.0.0 and later publish only the Khairan names. A 1.x install that skipped 1.2.1 is
   reinstalled with the install command of the README (`install.sh` / `install.ps1` from `main`,
   which install either name).

### Consequences

- 1.2.1 is built from the `v1.2.0` tag, not from `main` (which already carries the 2.0 rename).
  The release workflow of that commit checks that the tagged commit is on `main`: the bridge
  needs its own protected branch accepted by that check, set up by the maintainer.
- The release notes of 1.2.1 and 2.0.0 say that 1.x users update to 1.2.1 first, then to 2.0.0
  (macOS asks for its permissions again after 2.0.0: new bundle identifier, D-015).
- `main` publishes no release below 2.0.0 any more.

### Related

D-015, #1194, #1202, #1213. Decided by the maintainer.

---

## D-020 — A note keeps its earlier texts for 90 days

- **Date**: 2026-12-22
- **Status**: accepted (#1168)
- **Replaces**: nothing; completes D-018 (the trash gives back a deleted note, the history an
  overwritten text).

### Context

A note had one text, the last one saved. A passage deleted by mistake, a paste over a selection, a
bad rewrite by the AI or a change made in a linked folder could not be undone once the note was
closed.

### Decision

1. Khairan keeps earlier texts of each note: **50 versions and 90 days at most**, the oldest removed
   first, with **no setting**.
2. A version holds the **text only**: restoring one changes neither the title, the tags nor the
   project.
3. Restoring first keeps the text it replaces, so that it can be undone the same way.
4. A version follows its note: as confidential, in the trash with it, deleted with it. It is never
   read by an agent, `khairan mcp`, the search, an export or the folder sync.
5. The user can delete the history of a note without deleting the note.

### Consequences

- A text the user erases from a note stays in the database (and its backups) for up to 90 days,
  unless its history or the note is deleted. `README.md`, `README.fr.md` and `SECURITY.md` say so.
- A note emptied by mistake goes to the trash when it has earlier versions, instead of being removed
  outright.
- Migration `052_memo_versions.sql`; when a version is written is in `docs/contracts.md` §1.

### Related

#1080, #1168, #1084, #1101, D-016, D-017, D-018. Decided by the maintainer.

---

## D-021 — 1.2.1 is the last 1.x release, and users are told what its update does to the signature

- **Date**: 2026-12-23
- **Status**: accepted
- **Replaces**: in `RELEASING.md`, "Bridge releases (1.2.x)", "`v1.2.2`… if the bridge needs a
  fix". D-019 is unchanged.

### Context

The in-app updater runs the copy of `scripts/install.sh` built into the installed version (D-019).
The copy in 1.2.1 signs every package again with the Mac's local identity, or ad hoc: 2.0.0
installed this way loses its Apple Developer ID signature. The next update, run by 2.0.0's copy,
keeps the Developer ID signature, so the app's signature changes once more and macOS may ask for
its permissions again. Installing 2.0.0 with the `.dmg` or the README's install command keeps the
Developer ID signature from the start (#1341).

### Decision

1. No 1.2.2 is published for this: 1.2.1 stays the last 1.x release, and the next release is
   2.0.0.
2. The loss of the Developer ID signature on the path 1.2.1 → 2.0.0 from within Sténo is accepted.
3. Users are told about it in the 2.0.0 release notes, with the way to avoid the second prompt.

### Consequences

- `RELEASING.md` holds the text for the 2.0.0 notes and the check of this path before the release;
  the `release` skill points to it.
- The path has still to be tried on a real Mac (#1341).

### Related

#1341, D-015, D-019. Decided by the maintainer.

---

## D-022 — Deleted meetings stay in a 30-day trash before permanent removal

- **Date**: 2026-12-23
- **Status**: implemented (#1258)
- **Replaces**: the immediate-deletion guarantee for meetings in `README.md`, `README.fr.md`
  (*Privacy*: deleting a meeting, backups) and `SECURITY.md` (*Kept meeting audio*, *Backups*).

### Context

Deleting a meeting removed it at once, with its transcript, summary and audio, and replaced every
database backup within the minute. A misclick lost a meeting that cannot be held again. Notes have
had a 30-day trash since D-018.

### Decision

1. A deleted meeting goes to a **30-day trash** (fixed, no setting), with « Supprimer
   définitivement » and the emptying of the trash to erase at once.
2. In the trash it is invisible everywhere else, with everything that hangs on it (transcript,
   summary, decisions, actions, notes, audio, tags), and no AI call is made about it. Restoring
   gives it back intact; a confidential meeting stays confidential.
3. The trash never makes data live longer than a privacy setting allows: the transcript and audio
   retentions keep applying in it, and « Tout supprimer » empties it.
4. **Permanent deletion** (from the trash, emptying it, or the maintenance pass past 30 days,
   without a notification) does everything a deletion did before: run and cache folders, the
   agent's session, kept audio, backups marked outdated.
5. `khairan meetings delete` keeps deleting for good.

### Consequences

- First pull request of #1258: migration `054_meeting_trash.sql` (`meetings.deleted_at` and the
  `live_*` views every reader goes through), API commands `trash_meeting`, `trash_meetings`,
  `list_trashed_meetings`, `restore_meeting`, `restore_meetings`, `permanently_delete_meeting`,
  `empty_meeting_trash`, `docs/contracts.md`, `docs/HANDOFF.md`. Nothing changes on screen.
- Second pull request of #1258: every screen moves meetings to the trash (« Annuler » for one; the
  confirmation window for several, with no number to type, as only the projects themselves are
  still deleted for good), « Corbeille » at the bottom of Réunions, the READMEs and `SECURITY.md`.
- Until permanently deleted, a trashed meeting stays in the database and its backups, its kept
  audio on disk.
- A summary being written when a meeting goes to the trash is not written again by restoring it:
  « Annuler » asks for it again, restoring from the trash does not.
- Once its project is deleted, a meeting in the trash cannot be told from one that never had any.

### Related

#1258, #1169, D-004, D-018. Decided by the maintainer.

---

## D-023 — A person's own devices may exchange their notes and meetings

- **Date**: 2026-12-23; what concerns the phone app (points 4, 6 and 10), 2026-12-24
- **Status**: implemented for the computers (#1371, #1372, #1375, #1392, #1425, #1427); point 10 in the phone app (#1539, #1540, #1543, #1552)
- **Replaces**: in rule 3 of `AGENTS.md`, "Only text is sent, and only to the agent the user picked";
  in rule 2, the reading that forbids the app itself to send anything but to a company server
  (D-009). Once it can be turned on, and only for users who do: "Only **text** … is sent, and only to
  the **AI agent CLI you chose**" in `SECURITY.md`, and "On your computer (SQLite)" in `README.md` and
  `README.fr.md`.

### Context

Khairan works alone on one computer. The maintainer wants the notes and the meetings on a second
computer and, later, in a phone app (#1180), without selling anything to individuals: « on gardera
synchro par wifi, git, cloud etc mais pour le wifi on doit proposer un QR Code mais […] on doit
pouvoir utiliser tailscale », then « développe toute la partie synchronisation sur la version
ordinateur » (2026-12-23). The folder of Markdown files (#1245) covers the notes only, in clear text.
Rules 2 and 3 were written for a single computer: read strictly, they forbid what is asked.

The drawings of the phone app raised three questions, answered on 2026-12-24. May the sound go from the
phone to the computer, encrypted, while it is recorded? « Non ». May the phone ask the computer to put a
question to the AI? « Oui ». What becomes of a confidential recording made on the phone? « Pas
transféré ».

### Decision

1. Khairan may exchange a user's projects, note folders, notes and finished meetings **between
   devices of that same user**. Nothing is on by default: the user turns a way on, then links each
   device.
2. Two ways, together or alone: **directly** from one device to another, on the local network or
   through Tailscale when it is installed; or through a **folder of a cloud drive** the user already
   has, where Khairan writes **encrypted files only**. The folder of Markdown files stays as it is, and
   Khairan still never runs git.
3. No account, no server of the project, nothing to pay, no telemetry. The project receives nothing.
4. What never leaves the computer, or the phone, whatever the way, not even for another device of the
   same user: audio, kept or not, and the sound or video files attached to a note; the content of a
   confidential note, meeting or project; asides and echoes; the private lines of the notepad; a meeting
   that is not finished, but for the question of point 10.
5. The direct link is encrypted and each device proves its key to the other. Only a device linked with a
   code gets an answer; a code is good for ten minutes, once. A device can be removed; it keeps what it
   has already received, and the interface says so.
6. What a linked device sends is written without a question for each thing: it is the user's own data. It
   starts **no AI call, no notification and no export**; the question of point 10 is the only exception.
7. Nothing the user wrote is lost without their word: of two texts written at the same time, both are
   kept, and many deletions at once are asked about first.
8. What a user locks as confidential on a device is locked on the others. What was typed there under
   the lock is only ever made public on that device.
9. The agent still only reads, and the company server (D-009) is unchanged.
10. In the phone app, the user may put a question to the AI, during a meeting or after it: a linked
    computer runs it, on the user's action each time, as if it had been asked there (its agent, its
    connectors, its rules), and sends the answer back. The question carries text only, and none is sent
    about something confidential.

### Consequences

- `AGENTS.md`, rules 2 and 3, are reworded by the pull request that adds this entry, which also adds
  the engine and its contract (`docs/contracts.md` §1, §9 and §10). Nothing can be turned on yet.
- `README.md`, `README.fr.md`, `SECURITY.md` and `docs/files.md` keep their text, which describes what
  the app does, until the pull request that lets the user turn it on.
- Points 4 to 8 each have a test. The direct link opens a port on the computer once turned on: it needs
  its own section in `SECURITY.md` before a release.
- The phone app is not built yet: nothing of point 10 exists. It has to turn its recordings into text
  itself, since their sound stays there; #1036 left that to the computer.
- For the release notes: without a linked device, nothing changes.

### Related

#1180 (phone app), #1036 (recording away from the computer), #1245 (notes kept in a folder), D-009.
Decided by the maintainer.

---

## D-024 — A meeting's summary can be translated on request, by the local AI only when confidential

- **Date**: 2026-12-24
- **Status**: accepted (#1028)
- **Replaces**: D-016's consequence that the local AI runs summaries and note rewrites only, and the
  matching sentences of `AGENTS.md` (rule 3), `SECURITY.md`, `docs/local-model.md` and both READMEs.
  Nothing else in D-001, D-007 or D-016 changes.

### Context

A summary is often read by people who speak another language than the meeting (#1028). The summary
is written in the project's language, one language a meeting. The maintainer decided on #1028 how a
translation behaves when the meeting changes, and which languages are offered.

### Decision

1. On request only, the current summary is written in another language among those a project's
   language offers. The summary itself never changes, and decisions, actions, sources, search,
   prompts, `.khairan` files and `khairan mcp` keep reading it.
2. The agent that writes the meeting's summaries translates it, with the summary as its only input
   and no tool, connector or repository.
3. A confidential meeting or project's summary is translated by the local AI only, never by another
   agent nor the quota's backup, and refused with the reason when the local AI cannot. This is
   decided when the job runs. A meeting made confidential while another agent translates it has the
   run cancelled and its text dropped.
4. A translation written before the meeting became confidential stays, like the summary it comes from.
5. A summary that changes keeps its translations, marked as of an earlier version.

### Consequences

- Updated in the pull request that implements the summary's translation: `AGENTS.md` (rule 3),
  `SECURITY.md`, `docs/local-model.md`, `docs/contracts.md`, `docs/HANDOFF.md`, `README.md` and
  `README.fr.md`.
- `JobKind::runs_on_the_local_ai` returns `true` for `Report`, `RewriteMemo` and `TranslateReport`
  only (tested).
- The transcript and the subtitle files are a second step, not covered here.

### Related

#1028; amends D-007 and D-016. Decided by the maintainer.

---

## D-025 — From the phone, the user may have a linked computer write a meeting's summary

- **Date**: 2026-12-25
- **Status**: implemented (#1428)
- **Replaces**: in D-023, point 6, "the question of point 10 is the only exception": the summary asked for
  on the user's action is another one.

### Context

The phone app writes the text of a meeting itself, but runs no AI agent: the drawings the maintainer reviewed on
2026-12-24 have a button there, « Générer dès que possible », that leaves the summary to a linked computer. D-023 lets
the phone put a question to the AI through a computer (point 10), and says that nothing else received starts an AI
call (point 6). Read strictly, it forbids that button.

### Decision

1. In the phone app, the user may ask for the summary of a finished meeting: a linked computer writes it, on the user's
   action each time, as if it had been asked for there (its agent, its connectors, its rules), and it comes back with
   the meeting.
2. One computer writes it, once. Nothing is tried again without the user.
3. No text comes with the request, only which meeting it is about.
4. Never for something confidential, on either device.
5. Everything else received still starts no AI call, no notification and no export.

### Consequences

- `docs/contracts.md` §10 says how, `SECURITY.md` that it exists; each point has a test in the core.
- The computers can write such a summary before any app asks for one: the phone app is not released.

### Related

D-023 (points 6 and 10), #1180 (phone app). Decided by the maintainer.

---

## D-026 — A meeting's transcript can be translated too, sentence by sentence, on request

- **Date**: 2026-12-25
- **Status**: accepted (#1028)
- **Replaces**: D-024's consequence that the transcript and the subtitle files are a second step, and
  its list of the kinds of job the local AI runs; the matching sentences of `AGENTS.md` (rule 3),
  `SECURITY.md` and `docs/local-model.md`. D-024's decision on summaries does not change.

### Context

D-024 translated the summary and left the transcript and `.srt` / `.vtt` for a second step (#1028).
A transcript is far longer than a summary: it leaves in many requests, counts in the user's
subscription, and can keep the local AI busy for a long time.

### Decision

1. On request only, the sentences of a finished meeting are written in another language. The
   transcript itself never changes, and search, chapters, extracts, prompts, `.khairan` files,
   automatic exports, `khairan export` and `khairan mcp` keep reading it.
2. Same languages, same agent and same confidentiality rules as the summary's translation (D-024,
   points 2 to 4), decided when **each request** leaves.
3. Only the text of the sentences is sent: never an aside, an echo, a name, a speaker or a time.
4. Before anything leaves, the app says how many sentences and requests, and which agent gets them.
5. A translation is kept sentence by sentence and goes with its sentence: deleted, corrected or made
   an aside, by whoever writes it. What is written stays after a cancellation or a failure, and only
   the missing sentences are sent again.
6. With a translation shown, copying and the files (`.txt`, `.srt`, `.vtt`, PDF) take it, with the
   times of the original.

### Consequences

- `JobKind::runs_on_the_local_ai` returns `true` for `Report`, `RewriteMemo`, `TranslateReport` and
  `TranslateTranscript` only (tested).
- Translations stay on the computer: device sync does not carry them.
- The quality and the duration of the local AI's translations have not been measured.

### Related

#1028; follows D-024, amends D-007 and D-016. Decided by the maintainer.

---

## D-027 — The voice of a person may be remembered on this computer, to propose their name later

- **Date**: 2026-12-25
- **Status**: implemented (#1494); the 7 days of point 2 on 2026-12-26

### Context

The people of a meeting are « Eux-1 », « Eux-2 »… until the user names them, in every meeting again.
Nothing is remembered from one meeting to the next. #1029 asks to propose a name when a voice
comes back; the maintainer took it on 2026-12-25 (« On prend »).

What has to be kept is a voiceprint: a list of a few hundred numbers from which nobody can hear the
person, but which tells them apart from others. It is personal data about someone who is not the
user, and may count as biometric data. No rule of `AGENTS.md` covers it.

Measured with public recordings (`docs/spikes.md`, S7): the models already installed for the end of a
meeting are enough, on macOS and on Linux. With about a minute of speech and a careful threshold, 24 to
29 of 30 people were found again in another recording, and none was taken for someone else.

### Decision

1. **Off by default.** Settings → Privacy has the switch, with a reminder that the people concerned must
   agree.
2. **One person at a time.** With the switch on, naming a speaker offers to remember their voice; the
   box is never ticked beforehand. Nobody is remembered because they were named. The sound is often
   gone by then: with the switch on, the voiceprints of a meeting's voices wait for a name for **7 days
   at most** after the voices were told apart. Beyond the comparison of point 3, made once at the end of
   the meeting, they are compared with nothing and listed nowhere. They are deleted with the meeting,
   when it becomes confidential, or when the switch is turned off.
3. **A name is proposed, never applied.** At the end of a later meeting, once the voices are told apart,
   a voice that matches shows the name with a question mark, and the user accepts or refuses it. Until
   then no summary, export, question or search uses it. During the meeting, nothing is recognised.
4. When in doubt, nothing is proposed: a voice with too little speech, two remembered people equally
   close, or a match under the threshold.
5. **Never from a confidential meeting or project, nor for one.** What was learnt from a meeting that
   becomes confidential is deleted.
6. Never from an aside, nor from the user's own voice.
7. **The voiceprints never leave the computer**: not in a `.khairan` file, an export, a backup,
   `khairan mcp`, the local API, a prompt, device sync (D-023) or a company server (D-009).
   They are kept in files of their own, outside the database, so that no copy of it holds them.
8. Settings → Privacy lists the people remembered (name, date, number of meetings), each with a
   delete button. Turning the switch off proposes to delete them all. "Delete everything" deletes them.
9. A person's voiceprint comes from the last five meetings where the user confirmed their name; a name
   corrected afterwards takes its own back.
   Deleting one of these meetings does not delete it: the user removes a person from the list.

### Consequences

- The sidecar protocol gains the voiceprints of a diarization, asked for by the core only when the
  switch is on; both sidecars change together. A voiceprint is only compared with those of the
  same model.
- `SECURITY.md`, `docs/files.md`, `docs/contracts.md` and the privacy and meetings pages of the
  guide, in both languages, change in the pull request that adds the feature.
- Tests with made-up data: off by default; nothing kept past the 7 days without the box; nothing from nor for a
  confidential meeting; absent from every export, backup and exchange; deleted on request and by
  "Delete everything".
- Without the switch, nothing changes.

### Related

#1029, part of #1024; #1441 (a resumed meeting keeps its names). Decided by the maintainer.

---

## D-028 — In the work space, the company's AI blocks the other AIs; the personal space is untouched

- **Date**: 2026-12-12 (points 1 to 4 and 9), 2026-12-26 (points 5 to 8)
- **Status**: accepted (#1039)
- **Replaces**: once implemented, and for the work space only: "only to the agent the user picked" in rule 3 of
  `AGENTS.md`, and the rule of `docs/contracts.md` that importing team settings never changes `agent.provider`
  nor the agent of a tier. Point 9 widens "at first, only the author changes what they shared" (D-009).

### Context

D-009 lets a company host its own server and offer its own AI. The same person also uses Khairan for
themselves, on the same computer. Work meetings must follow the company's rules, and personal ones must never
reach the company. Reviewing the server's design on 2026-12-12, the maintainer asked for the company's AI to be
called straight from the computer, for the other AIs to be blocked when the company provides one, and for a
button that switches between personal and work use. How far the block goes was left open until now.

### Decision

1. The app has two spaces, **Personal** and **Work**. A switch changes the whole configuration, and with it the
   meetings and projects shown.
2. Without a work space, nothing changes: no switch, no account, no server.
3. The company's AI is called **directly from the computer**, never through the company's Khairan server.
4. When the company provides an AI and asks for it, the other AIs that the app offers are blocked.
5. The block applies to the **work space only**. The personal space keeps the user's own choices and never
   receives the company's settings.
6. The **local AI stays allowed** in the work space: nothing leaves the computer, and it is the only AI that may
   summarize a confidential meeting (D-001).
7. With the block on, **`khairan mcp` serves the personal space only**: an agent that is not the company's AI
   cannot read the work meetings through it.
8. A meeting or a project changes space **only at the user's request**, never on its own.
9. When a person leaves the company, the meetings they shared stay in their projects, and the owners of each
   project take over their management: update, withdraw, move. The company may have the name replaced with
   "former member". As a last resort an administrator may force a withdrawal, which is logged and does not show
   them the content.

Not decided here: whether a meeting may go from Work to Personal, which takes it out of the company's rules, or
only the other way round. #1041 asks before building it.

### Consequences

- #1041 (the two spaces), #1046 (the company's AI) and #1047 (the block) follow this entry. Point 9 is
  implemented by the server.
- Rule 3 of `AGENTS.md`, `SECURITY.md`, `docs/contracts.md`, the READMEs and the pages of `docs/guide/` keep their
  text, which describes what the code does, until these pull requests change it.
- Tests: with the block, no run of the work space reaches another agent, nor uses an API key of the environment; the
  personal space is unaffected; `khairan mcp` lists no work meeting; a confidential meeting never reaches the
  company's AI (D-009, point 11).

### Related

#1038, #1039, #1041, #1046, #1047; D-001, D-009. Server repository: khairan-app/Steno-Server#25, #87. Decided by the
maintainer.

---

## D-029 — Losing access to a shared meeting also removes what it added to one's own recording

- **Date**: 2026-12-26
- **Status**: accepted (#1045)

### Context

When a person is removed from a project, the app deletes the copies it fetched at the next sync (D-009, point 14).
But a colleague's file can also have been merged into the person's own recording of the same meeting. Its
sentences, decisions and actions are then inside a meeting that this person owns, and D-009 does not say what
becomes of them.

### Decision

1. At the next sync, what was merged from a copy that the person may no longer read is **deleted too**: the
   sentences, decisions and actions that carry its mark (`merged_from`).
2. The person's own recording stays whole: its sentences, summary, notes, decisions and actions.
3. This concerns what came from the company's server only. A `.khairan` file that someone passed on by other
   means is not taken back.

Not decided here: a summary that the person had written after the merge may repeat what the colleague said. #1044
says what becomes of it.

### Consequences

- Implemented with the sync of the shared projects (#1044), which must know which merges came from the server.
- The user is told of it in the page of `docs/guide/` that will describe the sharing, together with the limit of
  D-009: an export made before is not undone.
- Tests: after losing access, nothing that carries the mark is left in the meeting, its search or its exports, and the
  person's own content is unchanged.

### Related

#1038, #1044, #1045; D-009. Server repository: khairan-app/Steno-Server#27. Decided by the maintainer.

---

## D-030 — The search may find notes and meetings by their meaning, with a model that runs on this computer

- **Date**: 2026-12-26
- **Status**: accepted (#1506)
- **Replaces**: once implemented, the list of what the local AI does (D-016, as amended by D-024 and D-026), for this
  use only, and the matching sentences of `AGENTS.md` (rule 3), `SECURITY.md` and `docs/local-model.md`. Every other
  task stays refused for the local AI.

### Context

The search finds words. A note about « retards de livraison » does not find the meeting where « les colis arrivent trop
tard » was said (#1176). The spike (`docs/spikes.md`, S8) measured it on 56 made-up texts: on 45 questions asked with
other words than the text, today's search finds nothing, and a model of 115 MB puts 85 % of the right texts in its
first five results. A real history was not measured, and will do less well.

An embedding model writes no text: it turns a passage into a list of numbers, and close lists mean close subjects. No
earlier decision allows the local AI to do this, least of all for what is confidential.

### Decision

1. The search may show results close in meaning, « Proche par le sens »: **three at most, under the exact matches and
   apart from them**, never as exact matches.
2. **Off by default.** Turning it on downloads the model and indexes the notes and the meetings; turning it off deletes
   what was computed.
3. The model is **granite-embedding-97m-multilingual-r2** (Q8_0, 115 MB, Apache-2.0), run by the llama.cpp of
   `khairan-llm`.
4. **Confidential notes and meetings may be indexed**, because everything is computed and kept on this computer: neither
   the texts, nor what is computed from them, nor a search ever leaves it.
5. IBM publishes no file in the format llama.cpp reads. The app downloads a **community conversion**, at a fixed
   revision and with its checksum verified, as the other local models are. The project does not host its own.
6. It comes **after 2.0.0**.

### Consequences

- What is computed from a text can give the text away: it follows the text's rules. It goes when the text is deleted, put
  in the trash or made an aside, and with "Delete everything"; no export, `.khairan` file, backup, `khairan mcp`, device
  sync (D-023) or company server (D-009) carries it.
- Asides and voice requests are never indexed. Nothing is indexed while listening.
- Before it ships: measured on a real Mac and a laptop, and on a larger history with real transcripts, which stay on the
  computer that measures.
- Not covered: notes "related" to the one being read, the phone, and questions to the AI that would use these results.
- `AGENTS.md` (rule 3), `SECURITY.md`, `docs/local-model.md`, `docs/contracts.md` and the pages of the guide, in both
  languages, change in the pull request that adds the feature.

### Related

#1176 (the spike), #1506 (the feature), part of #1080; D-007, D-016. Decided by the maintainer.

---

## D-031 — The company server has its own web screens, and reads files with a crate shared with the app

- **Date**: 2026-12-27
- **Status**: accepted
- **Replaces**: in D-009, "the employee web view reuses the app's interface", which now means its style and not its
  screens, and the last sentence of its Decision: how the server is packaged and how it reuses the app's interface are
  decided.

### Context

D-009 left open how the server is packaged and how it reuses the interface of this repository. The review of the design
(2026-12-12) read "reuses the app's interface" as its style, not its screens: a company's projects, people and rights are
not a personal app. The server also has to refuse what is not the text of a `.khairan` file, so it must read these files
with the app's rules and limits, when the app's crates are internal and may change in any version.

The maintainer answered the questions that came before any code of the server on 2026-12-27 (« oui à tout pour le
serveur »).

### Decision

1. The server's web application has **its own screens**, written in its repository, with the app's style: theme, icons,
   Markdown rendering, both languages, accessibility checks.
2. This repository provides **a small stable crate, `khairan-format`** (MIT), that reads and writes `.khairan` files. The
   app and the server both use it, so that they agree on what a valid file is.
3. The app still depends on **nothing** of the server's code (D-009).
4. The other answers concern the server alone and are in its `docs/design.md`: the first slice to build, Rust with an
   embedded SQLite database and a single instance, one Linux binary and a container image made from it, sign-in through
   the company's identity provider only, an administrator who joins a project is logged and shown to its owners, the
   audit log without IP addresses and kept one year, no outside contribution at first.

### Consequences

- `khairan-format` is taken out of `khairan-core` (`inbound/`, `share/`) without changing what the app reads or writes.
  It is a stable interface: `docs/contracts.md` (Compatibility) lists it in the pull request that adds it. It comes after
  2.0.0, as the rest of the app's side does (#1041 to #1047).
- How the style is shared with the web application, a package published from here or a copy kept there, is still to
  decide, before that application is written.
- Nothing changes for users of the app.

### Related

D-009, D-028, D-029. Server repository: khairan-app/Steno-Server#3, #4, #5, #6, #7, #10, #13, #16, #17, #88. Decided by
the maintainer.

---

## D-032 — A linked phone shows which meeting the computer listens to

- **Date**: 2026-12-29
- **Status**: implemented (#1543)
- **Replaces**: in point 4 of D-023, "a meeting that is not finished, but for the question of point 10"; in rule 3 of
  `AGENTS.md`, that of the meetings only the finished ones reach another device. The few words of point 1 below leave the
  computer too, for a phone.

### Context

Point 10 of D-023 lets the user put a question from their phone during a meeting. When the computer is the one that listens,
the phone knows nothing of that meeting: to offer the question, it has to know that there is one. The request was « En pleine
réunion si l'ordinateur est connecté ça serait bien de pouvoir poser des questions sur le téléphone » (2026-12-24), and the
approved drawings of the phone app show that meeting on the phone, with its title, its project, the app of the call and how long
it has lasted (screens 31 and 32). Point 4, written the same day, lets nothing but the question leave. The two do not say the
same thing of these few words.

### Decision

1. While the phone app is open, a linked computer says which meeting it listens to: **its title, its project, the app of the
   call, since when, and whether it is paused**. Nothing else: not a word that is said, nor who is there, nor a note.
2. **Nothing is said of a confidential meeting**, or of one of a confidential project, nor that there is one, nor of an aside.
3. By the direct link only, from one of the user's devices to another, never through the folder of a cloud drive.
4. A question about that meeting carries nothing of it but the questions put before and their answers: that computer answers
   from what it has. They stay on the phone, and join the meeting when it comes there, once over.
5. When the meeting is made confidential or deleted on the computer, or when one of the two leaves the group, what the phone
   shows of it goes, with the questions and their answers.
6. The phone starts, pauses and stops nothing on the computer.

### Consequences

- Rule 3 of `AGENTS.md`, `docs/contracts.md` (§1, §5, §9, §10 and §11), `SECURITY.md`, the guide, the privacy policy of the
  phone app and `docs/HANDOFF.md` say so in the pull request that adds this entry, with the feature.
- Points 1, 2, 4 and 5 each have a test.
- The drawings have a tab with what is being said on the computer. It would take the transcript out of the computer while the
  meeting goes on: it is not built, and needs a decision of its own.

### Related

#1180 (phone app); D-023, D-025. Decided by the maintainer.

---

## D-033 — On the company server, a project's owners may remove what others shared, archive the project and delete it

- **Date**: 2026-12-27
- **Status**: accepted
- **Replaces**: in D-009, "at first, only the author changes what they shared", for removing only: an owner may remove
  someone else's meeting, still never change it. D-028, point 9, stays as it is for people who left. In D-031, the
  consequence saying that how the style is shared with the web application is still to decide.

### Context

Four questions were left before the server's web pages. A project's owner could not take out a meeting shared in the wrong
place while its author was away; nothing said who may delete or archive a project, although deleting one removes every
fetched copy; adding somebody by e-mail address trusted a claim that some identity providers let people choose
themselves. The maintainer answered on 2026-12-27.

### Decision

1. An owner of a project may **remove** a meeting that someone else shared into it, never change it. The audit log says
   who did it and whose meeting it was. Who shared it keeps their own meeting.
2. The owners of a project may **delete** it, at once, or **archive** it: read and synced as before, nothing new taken,
   and reopened when they want. An administrator may delete a project only when no owner with an open account is left.
   Authors keep their originals.
3. Somebody is added to a project **only among the people who already signed in once**. There is no invitation by
   e-mail.
4. The server's web application takes the app's style (colours, fonts, icons, Markdown rendering, accessibility checks) as
   **a copy kept in the server's repository**, with the MIT notice, not as a published package.

### Consequences

- `docs/contracts.md` §13 says it in the pull request that adds this entry: `DELETE /meetings/{entry}` for any owner,
  `archived` in `Project`, the errors `archived` and `not_shared`, and `If-Match: *`, so that an update never puts back what
  an owner removed without its author knowing. The app does not call this API yet (#1042 to #1044).
- Nothing is published from this repository for the web application, and nothing changes for users of the app.

### Related

D-009, D-028, D-031. Server repository: khairan-app/Steno-Server#24, #58, #112, #133. Decided by the maintainer.

---

## D-034 — On the company server, the app offers and never acts alone on what was shared, and the server cannot shorten what a computer keeps

- **Date**: 2026-12-27
- **Status**: accepted
- **Replaces**: in D-009, "team settings, which can only narrow, as a settings import does today", for how long things are
  kept: a server hands out no retention.

### Context

The review of the server's design left questions about what follows a share, before the app's side is written. A settings
import can only shorten the retention, which looked like a protection; but shortening it deletes, so a wrong value on the
server would erase transcripts on every connected computer. Nothing said what becomes of a shared meeting that its author
then changes, deletes or makes confidential, nor that the AI agent of each member may read what colleagues share, nor that
a `.khairan` file says which AI and model wrote its summary. The maintainer answered on 2026-12-27.

### Decision

1. **A server cannot shorten how long a computer keeps anything.** The app ignores the retention of the settings and of
   the project templates that come from a server. A settings file or a template that the user imports by hand keeps
   today's rule.
2. When a shared meeting is changed, moved to another project, deleted or made confidential on its author's computer, the
   app **offers** to update, move or withdraw what was shared, and **never does it alone**. A meeting made confidential
   is no longer updated, and the app says that what was shared before stays readable until it is withdrawn.
3. **Each member's own AI may read what is shared** with them, as it reads their own meetings. The app says so when
   somebody shares. A setting that forbids it may come later.
4. The app **does not send the AI and the model** that wrote a summary to a server. A file exported by hand is unchanged.
5. When a company forbids transcripts after some were shared, its server removes them from the meetings already shared
   and keeps the rest. Everybody keeps the transcripts of their own meetings.
6. Two recordings of the same meeting are linked on the server when they overlap by at least half of the shorter one.
   Nothing is merged, and any of those who shared them can undo the link.
7. In the first version, a computer is connected to **one company server at a time**.

### Consequences

- `docs/contracts.md` §13 says it in the pull request that adds this entry. The app does not call this API yet: the code
  and its tests come with #1042 to #1044. Among them: a retention sent by a server changes and deletes nothing; a
  meeting made confidential sends nothing by itself, a withdrawal included; no file sent to a server holds the AI or the
  model.
- The server's part is in its `docs/design.md` (sections 4, 7, 8 and 10).
- Nothing changes for users of the app.

### Related

D-001, D-009, D-028, D-033. Server repository: khairan-app/khairan-server#23, #26, #91, #104, #107, #123, #124. Decided
by the maintainer.

---

## D-035 — On the company server, one may withdraw a share from its pages, and each person says which names are theirs

- **Date**: 2026-12-27
- **Status**: accepted
- **Replaces**: in D-009, "the employee web view reuses the app's interface to read, search and ask", for withdrawing: a
  person may also take back there what they shared.

### Context

Nine questions kept parts of the company server from being built or finished. Some touch what the app does or what the
contract says: a share could be stopped only from the computer it came from; nothing said what happens when the projects
of one person hold more meetings than the app accepts in one answer; nothing limited how much a server stores; and the
actions of a meeting name people in free text, which nothing links to the people of the server. The maintainer answered on
2026-12-27.

### Decision

1. A person may **withdraw from the server's pages** a meeting they shared. Sharing and updating stay in the app, on the
   user's action.
2. When the projects a person follows hold more than 50,000 meetings, **the sync stops and deletes nothing**, and the
   app tells them to unsubscribe from some projects.
3. A company may limit how much **a project, a person and the whole server** hold. None of the three is set by default. A
   refused share says which limit it was.
4. The server's pages show « My actions »: those of the meetings a person may read that carry **a name they declared as
   theirs**, matched exactly. The server guesses nothing, and a declared name gives no access.
5. **Ticking one's own action** on those pages comes later, once the app gives each action an identifier. The tick is kept
   beside the shared file, which does not change.
6. The server speaks to the company's AI the **OpenAI-compatible Chat Completions API**, the one planned for the app
   (#1046), so that a company gives one address to both.
7. Accounts created and closed by the company's directory itself (SCIM) are **not in the first version**: the server asks the
   directory again every 15 minutes.
8. No independent security review is paid for before the first version. A **pre-release, "not for real data", with a call
   for review**, comes first, and the server's `SECURITY.md` says that no independent review took place.

### Consequences

- `docs/contracts.md` §13 says points 1 to 3 in the pull request that adds this entry: `storage_full` and its `limit`, and
  `limit_reached` on `GET /sync`. The app does not call this API yet: the code and its tests come with #1042 to #1044.
  Among them: a sync answered `limit_reached` fetches and deletes nothing. A removal is then enforced on that computer
  only once the person unsubscribed from enough; the server refuses them at once, as always.
- Point 5 needs a new field of the `.khairan` format, written in the contract before anything is built.
- The server's part is in its `docs/design.md` (sections 4, 5, 7, 10, 11 and 13).
- Nothing changes for users of the app, and nothing of the server is published without the maintainer's agreement.

### Related

D-009, D-028, D-031, D-033, D-034. Server repository: khairan-app/khairan-server#67, #69, #76, #77, #93, #102, #108, #115.
Decided by the maintainer.

---

## D-036 — Windows is published as a beta, offered on the website like the Android app

- **Date**: 2026-12-29
- **Status**: accepted
- **Replaces**: in D-005 and D-006 (point 2), the word "preview" for the Windows version. The rest of D-005 stays: no
  Authenticode signature, and what the documentation and the release notes say of it.

### Context

The Windows port (#946) is written, and the installed app was used from end to end on GitHub's Windows machines
(`docs/HANDOFF.md`, Windows port). Phone users already know the word "beta" from the Android app. The maintainer decided on
2026-12-29: « Quand ça sera prêt, mets à jour le site en proposant un .exe ou téléchargement via un .zip ou autre et que
c'est en bêta comme Android ».

### Decision

1. The first release that holds a Windows installer offers it as a **beta**: the same word in its notes, in both READMEs, in
   `docs/guide/installation.md` and on khairan.app.
2. khairan.app **offers it for download**, next to the Mac and Linux versions, with the same badge as the Android app.

### Consequences

- khairan.app gives the installer itself (`Khairan-X.Y.Z-windows-x64-setup.exe`), not an archive: one more thing to open, and
  Windows asks the same. It says next to the button what Windows shows and how to go on (D-005, point 3).
- The website changes once that release is published, not before.
- The repository variable `WINDOWS_RELEASE` is turned on for that release (`RELEASING.md`, Windows package). A release then
  waits for the Windows installer as for the other two packages.
- Nothing changes for macOS and Linux users.

### Related

D-005, D-006; issues #946, #958, #959, #971. Decided by the maintainer.

---

## D-037 — « Dicter ici » types the user's dictation into the app in front

- **Date**: 2026-12-28 (design approved on 2026-12-17, insertion decided on 2026-12-28)
- **Status**: implemented (#1620 on macOS, #1699 on Windows)
- **Replaces**: "It only observes: it never swallows a key" as a description of the whole audio
  sidecar (`docs/contracts.md` §2): that stays true of its watching of shortcuts, and it now also
  types when the core asks. The « Insertion » paragraph of the design approved on 2026-12-17 in
  #1085 (pasting by default). Rules 2 and 3 of `AGENTS.md` are refined, not weakened.

### Context

Dictation (#1083) only writes into Khairan's own notes. #1085 asks for a second shortcut that puts
the dictated text where the cursor is, in whatever app is in front. Writing into another app
touches two rules: Sténo never publishes anything (rule 2), and what is said may not leave the
computer (rule 3), which a clipboard can do (macOS's universal clipboard, Windows's cloud
clipboard, clipboard managers).

### Decision

1. Writing the user's own dictation into the app they chose is the user's action, not Khairan
   publishing something. No agent takes part.
2. A separate shortcut, « Dicter ici », off until the user picks one: hold, speak, release. The
   transcription is local.
3. The text is typed (synthesised keys). It is pasted through the clipboard only when the user
   chose so, and never during a confidential meeting.
4. It never holds a line break nor a tab.
5. Nothing is typed into a protected field (password, secure keyboard entry), and the text is then
   not kept either.
6. It goes only to the app that was in front when the shortcut was released.
7. Nothing else dictated is lost: a text that could not be inserted becomes a dictated note, and a
   notification says why.
8. « Garder aussi une copie dans les notes » is off by default.
9. During a meeting, the rules of a dictated note apply: silence in the meeting's microphone audio,
   refused in person.

### Consequences

- First the core, the settings, the protocol, the interface and macOS; Linux and Windows in a later
  pull request, their sidecars answering « unsupported » meanwhile.
- `AGENTS.md` rules 2 and 3, `SECURITY.md`, `docs/contracts.md`, `docs/HANDOFF.md` and the guide in
  both languages change in the same pull request.
- The macOS Accessibility permission now also serves to type.
- Not merged before a trial on a real Mac.

### Related

#1085, #1083. Decided by the maintainer.

---

## D-038 — On a Mac, the microphone is captured without Apple's voice processing

- **Date**: 2026-12-29
- **Status**: implemented (#1658)
- **Replaces**: in `PLAN.md` §2 and §4.2, the microphone captured by `AVAudioEngine` "with voice processing", hence its
  echo cancellation.

### Context

People who used Khairan in a call, on the loudspeakers of a MacBook Neo, were heard from very far away by the others. While a
program has Apple's voice processing on, macOS hands the built-in microphone to every other program as the raw channels of
its array, 25 to 30 dB lower. Mozilla measured it on M2 to M5 Macs, with macOS 14 to 27, and found no setting of
Apple's that avoids it (bugs 1896938, 2054983 and 2074016). Khairan turned it on in every call: the log of one of these Macs
shows it on, on the built-in microphone, in all of its 15 captures. The maintainer asked for the
fix in 2.1.0. Those who reported it cannot try a version first.

### Decision

1. Khairan **never turns Apple's voice processing on**: what the call app gets from the microphone is the same with
   and without Khairan.
2. On loudspeakers, the others' voices are taken out of the user's microphone by **the echo cancellation of the Linux and Windows
   versions** (WebRTC AEC3), with the call's sound as reference. It is off with headphones and in a room meeting.

### Consequences

- The macOS sidecar links a Rust library (`crates/khairan-aec`): building it from source takes Rust and
  `make echo-canceller`, which `make sidecar` and `make test-swift` call.
- `AGENTS.md`, `NOTICE.md`, the sidecar's README and `docs/HANDOFF.md` say so in the pull request that adds this entry.
- The release notes of 2.1.0 say that the others no longer hear the user from far away.

### Related

#131 (the echo on loudspeakers).
