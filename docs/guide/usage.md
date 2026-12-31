*[← README](../../README.md) · [Français](usage.fr.md)*

# Usage

| Where | What |
|---|---|
| Menu bar (status bar on Linux, notification area on Windows) | Start / stop listening, in-person meeting, pause, mute mic, what is wrong with the listening (as on Live), latest answers, open Khairan |
| Notifications | A click opens the page that it speaks of (a summary, an answer…). On Windows, also in the notification centre, and once you have quit Khairan, which then opens on Today |
| Window | Today, Notes, Meetings (summary, transcript, requests, notes, context), Projects, Decisions & actions, Live, Settings (Search: ⌘K) · zoom ⌘+ / ⌘− / ⌘0 (Linux and Windows: Ctrl); on Windows, the text size chosen in Settings › Accessibility also enlarges Khairan and its windows |
| Voice | "*Hey Khairan, search / check / take a note / summarize / cancel…*", "*Hey Khairan, stop listening*" (French or English; wake word and verbs are configurable in Settings → Voice, the verbs under "Advanced") |
| Shortcuts | ⌃⌥S start/stop · ⌃⌥Space aside (hold) · ⌃⌥N quick request · ⌃⌥M mark this moment in the notes · ⌃⌥D dictate a note (hold) · « Dictate here » (hold, macOS and Windows, no key until you pick one: [dictating where the cursor is](notes.md#dictating-where-the-cursor-is)) · ⌃⌥J new note · ⌃⌥C quick capture (Windows: Ctrl+Alt+…, with the Alt key on the left, since AltGr always types its character; Linux: Ctrl+Alt+… too, or `khairan-app --toggle / --start / --stop / --aside / --note / --mark / --dictate / --new-note / --capture` bound in the desktop settings). Each one is set in Settings › Audio & transcription with a key recorder (Edit, then press the keys): one or two modifiers (⌃ ⌥ ⇧ ⌘) and one other key, or the same modifier pressed twice (`Alt+Alt`, `Shift+Shift`, `Fn+Fn` on macOS; on Windows, neither Alt nor the Windows key for « Dictate here »), nothing else; two shortcuts cannot share a value. A double press is watched by the audio helper, which only sees that a key is down (never which letters you type), and only while a double press is set: on macOS it needs the Accessibility permission, on Linux it works on X11 sessions only (not Wayland, even with XWayland), and on Windows it needs no permission but a lone Alt tap still opens the focused app's menu bar and a lone Windows tap opens Start. A shortcut that cannot be registered (taken by another app, no longer valid) is reported once by a notification and no longer shown in the menu. You can also dictate straight into an open note with the "Dictate here" button; closing the note before the text arrives still adds it at the end of the note, a transcription can be cancelled while it runs, and starting a meeting during a dictation ends the dictation first (its words become a note, never part of the meeting) |
| CLI | `khairan ask "what did we decide about the export?"` · `khairan export <id> [--format txt\|srt\|vtt\|docx]` · `khairan export <id> --format khairan [--transcript] [--password-file <file>] [--out <dir>]` · `khairan export-project <id> [--transcript] [--password-file <file>] [--out <dir>]` · `khairan import <file>.khairan [--project <id>] [--confidential] [--update] [--password-file <file>]` · `khairan import <file>.khairan --merge-into <meeting id>` · `khairan export-selection --meetings <id>… \| --projects <id>… --out <dir> [--transcript] [--password-file <file>]` · `khairan import <file>.zip [--project <id>] [--confidential] [--update] [--password-file <file>]` · `khairan import <recording or transcript> [--title <title>] [--date <date>] [--project <id or name>] [--confidential] [--context <text>]` · `khairan import <folder or Granola export.csv> [--project <id or name>] [--confidential]` · `khairan meetings delete <id>… [--yes]` · `khairan doctor` · `khairan mcp` · `khairan mcp call <tool>` · `khairan listen status \| start [--title <title>] [--project <id or name>] \| stop` · `khairan skill install` · every command: [`docs/cli.md`](../cli.md) |

**Settings**: the field at the top finds any setting by its name, its description or a word such as
"dark", "key" or "Obsidian". ⌘K finds them by their name or such a word, four at most. Choosing one opens its section and shows it.
The rare settings are folded under "Advanced" at the end of their section: parallel AI tasks, tool
calls per request and seconds of context (AI agent), wake word variants and command verbs (Voice),
the silence that ends a sentence and adding a call app by its identifier (Audio & transcription), the
pattern of Jira keys (Profile).

**Help**: Settings → Help (also in ⌘K) links to this documentation, lists the keyboard shortcuts,
checks the installation (what `khairan doctor` checks) and opens the bug form in your browser with
only the version and the platform filled in.

`khairan ask` exits with 0 only when it printed an answer: 1 when there is none (agent failure,
request cancelled, timed out), 3 when the request is refused by design (confidential meeting or
project, local AI only, publishing outside), so `khairan ask "…" > answer.md && …` stops there.

## Khairan in your agent

- **Khairan in your agent**: a skill and the MCP server installed in one click in Claude Code,
  Codex… ("*rewrite yesterday's summary as a client email*", "*what are my open actions?*", "*where
  does project Cygne stand?*", "*stick to project Cygne*").

Give your agent read-only access to your notes and meetings: `khairan skill install` (or Settings → AI agent → "Khairan in your agent"). The skill is copied to `~/.claude/skills` and
`~/.agents/skills`, and the `khairan` MCP server is registered in Claude Code, Codex and Gemini CLI;
running it again repairs a registration that still points to a former `steno` (after moving from
`make install` to the `.deb`, for instance). For OpenCode, add a local MCP server that runs
`khairan mcp` to its configuration by hand ([docs/adapters.md](../adapters.md)).
`khairan skill uninstall` removes the skill and the server again.

## Languages and appearance

- UI and summaries in **English or French** (follows the system automatically); light, dark or
  automatic appearance, in thirteen themes that colour the whole window, sidebar included (Khairan,
  Ocean, Lagoon, Forest, Olive, Sand, Terracotta, Peony, Dusk, Amethyst, Graphite, High contrast,
  Midnight), each in a light and a dark version checked to keep readable contrast (WCAG AA; AAA for
  High contrast). Thirteen app icons to choose from, or the one matching the theme (Settings →
  Profile): in the Dock on macOS while Khairan is open, on its windows on Windows and on Linux
  (depending on the desktop; GNOME on Wayland keeps the original icon).
- On a Mac, Khairan never replaces a word while you write: macOS's automatic correction is off in
  it, because its bubble kept the app from answering shortcuts for as long as it was shown.

## Team settings

A team can share a starter configuration: transcription vocabulary, voice verbs, words that
keep a meeting out of the check against the code, excluded meeting titles, shorter retention. Start from
[`docs/team-settings.example.toml`](../team-settings.example.toml) (made-up values), or
export your own: Settings → Import / export → "Generate TOML", or
`khairan settings export team-settings.toml`. Each member imports it from the same screen (choose
the file or paste it) or with `khairan settings import team-settings.toml`; `khairan settings show`
prints the result.

The file holds no path and no personal data. An import never changes your name, role, appearance, theme, app icon,
devices, shortcuts, export folder, custom agent command or chosen agents, nor your API key,
automatic update and consent reminder choices. Vocabulary, code check exclusions and excluded
titles are added to yours, never removed; retention can only get shorter and tool-call budgets
only smaller; the automatic check against the code is never turned on; a call app the file adds comes disabled.
The interface language and the consent message are shared when the file has them. Full rules:
[`docs/contracts.md`](../contracts.md) §4.
