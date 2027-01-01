# Where Sténo keeps its files

Everything Sténo writes stays on your computer, in two folders of your own: the **data folder**
and the **cache folder**. `KHAIRAN_HOME` moves both (the cache becomes `$KHAIRAN_HOME/cache`).

| | macOS | Linux | Windows (beta) |
|---|---|---|---|
| Data folder | `~/Library/Application Support/Khairan/` | `~/.local/share/Khairan/` | `%LOCALAPPDATA%\Khairan\` |
| Cache folder | `~/Library/Caches/Khairan/` | `~/.cache/Khairan/` | `%LOCALAPPDATA%\Khairan\cache\` |

A folder named `Steno` that Sténo 1.x created keeps being used as long as no `Khairan` folder exists.

The data folder, the cache folder and their `runs/`, `backups/` and `logs/` folders are readable
by your account only (mode 700). On Windows they get an access list of their own, which every
file inside inherits: your account, `SYSTEM` and the administrators, as your profile folder gives,
even when `KHAIRAN_HOME` points elsewhere. A folder whose access list you already protected yourself
is left as it is. They stay out of the roaming `%APPDATA%`.

## Data folder

| Path | What | Can I delete it? |
|---|---|---|
| `khairan.db` (and `khairan.db-wal`, `khairan.db-shm` while Khairan runs; `steno.db` in a Sténo 1.x folder until Khairan renames it) | The database: meetings, transcripts, summaries, projects, settings. | Only to erase everything, Sténo closed. Settings → Privacy → "Delete all data" is the safe way. |
| `backups/` | Full copies of the database: `steno-<date>.db`, one per day of use, kept 7 days at most (less with a shorter transcript retention), and `avant-migration-v<N>-<time>.db`, the last two taken before a database update. | Yes, Sténo closed. |
| `logs/khairan.log`, `logs/update.log` | The app's log and the update log. Each is renamed to `.1` (replacing the previous one) when it is over 10 MB, at the next start (next update for `update.log`). More detail with `RUST_LOG=debug`. | Yes. |
| `updates/<version>/` (Windows) | The installer of a new version, downloaded and checked, until Khairan quits or restarts and it runs. The new version removes it soon after it starts. | Yes; it is downloaded again. |
| `runs/<meeting id>/`, `runs/_global/` | One folder per meeting for the agent (and one for questions about past meetings): its instructions in the CLI's format (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `INSTRUCTIONS.md`) and, in `.steno/`, the files of each run (Claude Code settings, read-only policy, prompt file for the CLIs that read it from a file). Kept so that the agent can resume its session. | Yes, with Sténo closed: it is written again at the next request. Deleting a meeting removes its folder. |
| `audio/<meeting id>.m4a` (macOS), `audio/<meeting id>.ogg` (Linux), `audio/<meeting id>.wav` (Windows, not compressed) | A meeting's audio, kept only when you asked for it to play the meeting back (D-004, off by default): your mic and the call mixed; your mic is silent for the whole time of an aside, and the sentences said aside are cut out. Never for a confidential meeting. | Use "Delete the audio" on the meeting's page; deleting the meeting or the transcript retention removes it too. |
| `files/<sha256>` | Files attached to notes outside meetings (#1095), each named by the SHA-256 of its content (one file per content, mode 600). Not in the backups. | No: delete the attachment, or its note, in Sténo; the file goes at once when no other attachment has the same content. "Delete all data" removes the folder. |
| `sync/identity.json` | The keys of this computer for the [sync between your devices](guide/sync.md): its own, and the one the group shares (mode 600). Written the first time you use it; not in the backups. Copied to another computer, it does not work there. | Only to leave the sync by force: this computer then has to be linked again. |
| `voices/people.json`, `voices/waiting/<meeting id>.json` | [Remembered voices](guide/meetings.md) (off by default): the people whose voice you asked Sténo to remember, and the voices waiting for a name (7 days at most). Numbers, never sound. Not in the backups, never copied or sent anywhere. | Use Settings → Privacy: delete a person, or "Delete all data". The folder exists only when there is something to keep. |
| `models/llm/` | Models of the local AI, downloaded from Settings → AI agent → Local AI. | Delete them from Settings. |
| `models/` (Linux, Windows) | Speech models of the Linux and Windows audio sidecars (`KHAIRAN_MODELS_DIR` to move them). | Yes, all but `llm/` (above); they are downloaded again at the next meeting (about 700 MB). |
| `calendars.txt` (Linux, Windows) | Your `.ics` calendar files and addresses, one per line: added in Settings on Windows ([Installation](guide/installation.md#windows-beta)), written by hand on Linux, where Khairan never writes it ([Linux specifics](guide/installation.md#linux-debian-ubuntu)). A private address is a secret. | Yes: its calendars are no longer listed. |
| `calendars-added.txt` (Linux) | The calendar files and addresses added in Settings, one per line, readable by you only (mode 600). | Yes: its calendars are no longer listed. |

On macOS the speech models are kept by the audio sidecar in FluidAudio's own model cache, not in
Sténo's folders, unless `KHAIRAN_MODELS_DIR` names a folder.

## Files you can add to customise Sténo

These files do not exist until you create them in the data folder. Remove one to get the built-in
behaviour back.

| Path | Replaces | Template |
|---|---|---|
| `policy.toml` | Keys of the agent's read-only policy (allowed commands, denied tools…). A key it leaves out keeps the built-in value. It can only add MCP denials, never remove the built-in ones. A file that cannot be read, is over the limits or has an unknown key is ignored as a whole: the built-in policy applies and `khairan.log` says why. Rules and limits: [`docs/adapters.md`](adapters.md) and [contracts §9](contracts.md#policy-file). | [`agent/policy.toml`](../agent/policy.toml) |
| `agent/INSTRUCTIONS.md` | The instructions given to the agent at every run. | [`agent/INSTRUCTIONS.md`](../agent/INSTRUCTIONS.md) |
| `agent/playbooks/<name>.md` | One procedure: `recherche-croisee`, `note`, `compte-rendu`, `correlation`, `verification-actions`, `etat-projet`. | [`agent/playbooks/`](../agent/playbooks/) |
| `agent/local-models.json` | The catalogue of local AI models offered in Settings (used only when it reads as a valid catalogue). | [`agent/local-models.json`](../agent/local-models.json) |

An instruction or procedure file replaces the built-in one entirely: copy the template of your
version and edit it, rather than starting from an empty file.

## Cache folder

| Path | What |
|---|---|
| `opened/<random>/<name>` | A copy of a note's attached file, made to open it in another app (mode 600, folder 700). Removed when Sténo quits, or an hour later after a crash. |
| `<meeting id>/me.wav`, `<meeting id>/them.wav` | The meeting's audio, your microphone and the others, recorded while listening for speaker identification and the end-of-meeting re-transcription. Deleted once the meeting is processed (after its summary, written or failed, or when a confidential meeting without a local summary ends), or later if you set an audio retention (0 days by default). Deleting the meeting deletes it too. When you asked to keep the meeting's audio, it stays until the compact copy in `audio/` is written. |
| `<meeting id>/journal.jsonl` | When each part of that recording started and when the asides did, so the kept audio leaves them out. No words. Deleted with the recording; removing it alone would leave, in the audio kept afterwards, what was said aside and not written. |

## Outside these folders

- The app and the CLI: see [Installation](guide/installation.md).
- Starting at login: `~/Library/LaunchAgents/Khairan.plist` (macOS), `~/.config/autostart/Khairan.desktop` (Linux).
- `%LOCALAPPDATA%\app.khairan.app\` (Windows): what the app's pages keep for themselves (the theme, a draft…), and what WebView2, the part of Edge that draws them, writes as a browser does. Khairan takes out of it the addresses of the pages you opened each time it starts WebView2 again, and with "Delete everything", which takes the drafts out of it too ([`SECURITY.md`](../SECURITY.md)).
- `khairan skill install` copies the skill to `~/.claude/skills/khairan` and `~/.agents/skills/khairan`, and registers the MCP server in your agent CLIs' own configuration ([`docs/adapters.md`](adapters.md#sténo-in-the-users-agent-khairan-skill-install)).
- The automatic export, when turned on, writes `<meeting id>.md` files to the folder you chose.
- The sync through your online storage, when turned on, writes encrypted files (`.kdat`) in a `Khairan` folder of the storage you chose, with a `READ-ME.txt`. "Stop" leaves them there; the last device that leaves the group ("Stop syncing") deletes them.
- Your agent CLIs keep their own session history (for Claude Code `~/.claude/projects/`, for Codex `~/.codex/sessions/`); Sténo removes a permanently deleted meeting's sessions there for these two only.
