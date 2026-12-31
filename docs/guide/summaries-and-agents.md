*[← README](../../README.md) · [Français](summaries-and-agents.fr.md)*

# Summaries and AI agents

Each decision and action of a summary points at the sentences it comes from. Khairan also answers
your spoken questions by searching your code, Jira, Confluence or Datadog.

## Summaries

- **Summary**: decisions, actions (who / what / when), open questions, technical points, your notes.
  Asides never appear in it.
- **Sourced summaries**: each decision and action of a summary points at the sentences it comes
  from, with no extra AI call. In the Summary section, ▶ plays them when the audio is kept and "Show
  in the transcript" opens the transcript at them, highlighted; the Decisions & actions and project
  pages link to them too. A decision gets them only when its line is the summary's own wording;
  editing the summary by hand keeps them, writing it again replaces them.
- **Context and documents**: free text and attached documents (PDF, Excel, CSV, Word, Markdown…; not
  encrypted PDFs) to steer the summary; an "⚠️ Important changes" section flags whatever contradicts
  the context. The summary is written when you ask for it. It can be written on its own instead,
  immediately or after a delay that leaves time to add them: choose "Always write the summary" in
  the window after a stop, or a delay in Settings → Summaries ("Ask me every time" goes back).
- **Output formats**: standard, daily, client meeting, workshop, decision meeting, summary email,
  Slack/Teams message, and your own formats saved on your computer, written by hand or derived from
  a summary you like. A recurring meeting reuses the format chosen last time.

## Change a summary

- **Translate the summary** (Summary section, "Translate…"): the summary in French, English,
  Spanish, German, Italian, Portuguese or Dutch, written on request by the agent that writes your
  summaries, without any tool. The original never changes: a switch shows one or the other, the
  translation is read-only and marked when the summary has changed since, and copying, PDF, Markdown
  and Word take what is on screen. A confidential meeting is translated by the local AI only (its
  translations have not been measured yet).
- **Translate the transcript** (transcript panel, "Translate…"): the sentences of a finished meeting
  in the same languages. A transcript is long, so a dialog first says how many sentences and requests
  it takes and which agent gets them; it counts in your subscription. Asides are not sent, nor names,
  speakers or times. The original never changes: a switch shows one or the other, each translated
  sentence keeps its speaker, time and playback, and a sentence not translated yet stays in the
  original. After a cancellation, a failure or a used-up quota, "Continue" sends only the missing ones;
  correcting a sentence (in the original) removes its translation. Copying, text, `.srt`, `.vtt` and
  PDF take what is on screen, with the original times. A confidential meeting is translated by the
  local AI only, which can take a long time (not measured). Search and `khairan mcp` read the
  original.
- **Edit the summary by hand** (Summary section, « Edit »): your text is saved as a new version, and
  the agent's versions stay in the history; « Restore this version » makes an earlier one current
  again, as a copy. Exports, the copy for chat and mail, `.khairan` files and `khairan mcp` read the
  edited text. « Regenerate » asks before it replaces your edits. Editing this text does not change
  the decisions and actions tables: they are corrected on their own, see below.
- **Correct an action or a decision** where it is shown (pencil): an action's text, owner and due
  date, a decision's text, on the Summary tab, in « Decisions & actions », on a project and on a
  person. An action that was never agreed can be removed, and brought back from the message that
  follows. What you correct stays when the summary is written again, and a removed action does not
  come back. No AI is called, so it works on a confidential meeting; exports, `.khairan` files and
  `khairan mcp` show the corrected version.
- **Tick an action off** on the home screen, « Decisions & actions », a project or a person: a
  message says so, and its « Undo » puts the action back where it was.
- **Checkboxes of your notes**: « Decisions & actions » also lists those written outside meetings,
  in a group of their own ([Notes](notes.md)).

## Your agent and your tools

- **Check against the code and tools** ("correlation" in the code; off, on demand or automatic): the
  summary is cross-checked against your repositories and connectors.
- **AI quota used up**: when your plan's limit is reached, the summary (and the check against the
  code and tools, project status, action check) is not lost: it waits, still "in preparation", and
  is tried again on its own at the reset time the agent gives (else after 15 min, 30 min, 1 h, then
  every 2 h), with a clear notification and "Try again now" on the meeting page. A question asked
  during a meeting fails at once with a clear message. The transcript stays on your computer, and
  nothing is sent to another agent behind your back: the meeting page offers "Use Codex for this
  summary" among your other installed agents (this time only), and Settings → AI agent → "Backup
  agent when the quota is used up" (off by default) hands such jobs to the agent you pick. Never for
  a confidential meeting or project, and always under the same read-only policy.
- **AI agent missing**: when the agent chosen for summaries is not installed, the transcript is kept
  and the meeting page offers Settings → AI agent, your other installed agents for this summary, or
  the local AI. Nothing is sent to another agent without your click.
- **No agent yet**: when none is installed, Settings → AI agent explains what an agent is and how to
  get one, with "Detect again" and the local AI.

## Local AI

**Local AI for summaries and note rewrites** (optional, supported in 1.0; the measurements are in
[`docs/local-model.md`](../local-model.md)): a model that runs on your computer writes the
summaries, translates them and transcripts, and rewrites notes on request ("Rewrite" in the note's AI menu, confidential
notes included), offline and without a subscription. A note too long for it is refused with a message,
never rewritten in part.

Settings → AI agent → Local AI lists a catalogue of models (fast, balanced, best quality) with their
download size, the memory they need, their languages and license, and which ones this computer can
run with an estimated time per meeting. The model recommended for this computer comes first: of those
Khairan has tested on a made-up meeting, the one with the best score that this computer can run. A
model that failed the test is no longer offered, unless you already have it. A model not tested yet is
marked as such; download the one you want (nothing is downloaded at install time), delete it any time.
If the connection drops for a moment, the download goes on by itself from where it was. After a longer
cut, Khairan tells you, and "Download" goes on from the same place.

It only writes summaries, translates them and transcripts, and rewrites notes: as the default agent, questions, the
check against the code and tools, action checks, project status and meeting preparation are greyed
out (choose an AI agent for "Searches and code check" and "Notes and recaps" to keep them). It runs
after the meeting, at a lower priority than transcription.

## Questions

- **Voice commands**: "*Hey Khairan, search Datadog errors on ms-booking since yesterday*",
  recognized even mid-sentence, in French or English, or as an aside (hold ⌃⌥Space, or Ctrl+Alt+Space
  on Windows; on Linux, Ctrl+Alt+Space toggles; without a shortcut, hold the "Hold for an aside" button
  of the "Live" screen). Short answer as a notification, full sourced answer in the app. With
  Claude Code, the agent can rely on **your skills** (Jira, Datadog, code…), always read-only.
- **History**: full-text search (meeting titles included), decisions and actions, natural-language
  questions, and a read-only MCP server (`khairan mcp`) for your agents, which also exposes projects
  (status, open actions with their checks, standing decisions), your extracts and your notes outside
  meetings (`list_notes`, `get_note`, with their folder), and filters every tool by project and notes
  by folder. Your past questions to the AI and their answers are listed on the Search page while its
  field is empty (latest first, by project), also from "See all" in the menu bar panel.
