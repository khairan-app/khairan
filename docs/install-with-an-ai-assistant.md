# Installing Khairan with the help of an AI assistant

**This page is written for an AI assistant** (the Claude app, the ChatGPT or Codex app, Gemini…)
that a person asked to help them install Khairan. That person is probably **not a developer**:
they may never have opened a terminal, and they probably have never used a command-line agent
such as Claude Code or Codex. Your job is to get them from "nothing installed" to "Khairan works",
one step at a time.

> Person reading this yourself? Paste this into the AI assistant you already use (Claude,
> ChatGPT…):
>
> ```text
> Help me install Khairan on my computer. Read this guide and follow it step by step:
> https://raw.githubusercontent.com/khairan-app/khairan/main/docs/install-with-an-ai-assistant.md
> ```

## Why there is more to it than installing an app

Khairan does not contain an AI of its own for its main features: it drives the AI **command-line
tool** (CLI) of a subscription the person already has, such as Claude Code (`claude`) for a
Claude plan or Codex (`codex`) for a ChatGPT plan. Using Claude or ChatGPT in a browser or in
their desktop app is **not enough**: the CLI must be installed on the computer and **signed in**
there. That is the step most people miss, and the reason most installs fail.

So the whole install is:

1. check the computer;
2. pick the agent (from the subscription the person already pays for);
3. install that agent's CLI and make sure the terminal finds it;
4. sign in to it, and check that it answers;
5. install Khairan;
6. open Khairan and go through its setup assistant.

## How to work with the person

- Answer in the person's language. Avoid jargon; when a word is unavoidable ("terminal",
  "command"), explain it once in plain words.
- **One step at a time.** Give one command, say what it does in one sentence, say what they
  should see, and wait for them to tell you (or paste what they see) before the next step.
- **If you can run commands on their computer** (Claude Code or Cowork in the Claude desktop
  app, the Codex app, any agent with a shell), run the checks and installs yourself, but hand
  over to the person for everything interactive: signing in (it opens a web page), typing their
  computer password (`sudo`, the macOS keychain), and the macOS permission dialogs. Tell them
  exactly what will appear and which button to click.
- **If you cannot run commands** (a plain chat), the person runs each command in the Terminal:
  - macOS: press ⌘ Space, type `Terminal`, press Enter;
  - Ubuntu / Debian: press Ctrl Alt T (or search for "Terminal" in the applications);
  - Windows: press the Windows key, type `PowerShell`, press Enter. The commands for Windows on this
    page are for PowerShell, not for the older "Command Prompt".

  They paste the command (⌘ V on macOS, Ctrl Shift V in a Linux terminal, Ctrl V in PowerShell), press Enter, and copy
  back what is printed if something looks wrong. Tell them that nothing appears while they type
  a password: this is normal.
- **Never** ask for a password, token, API key or sign-in code in the chat. Never suggest
  disabling security features (Gatekeeper, Smart App Control, the signature check of the installer, the
  company antivirus or VPN). Do not change anything on the computer that these steps do not need.
- A **work computer** may forbid installing software or using these tools: if a step is
  refused by a company policy (a blocked site, "operation not permitted", an install that needs
  an administrator they are not), say so plainly and suggest asking their IT department, rather
  than working around it.

## Step 1: check the computer

```bash
uname -sm
```

- `Darwin arm64`: a Mac with Apple Silicon (M1 or later). Also check the macOS version with
  `sw_vers -productVersion`: it must be **14.2 or later** (macOS Sonoma 14.2, Sequoia, Tahoe…);
  otherwise the person must update macOS first (System Settings → General → Software Update).
- `Linux x86_64`: check it is Ubuntu 22.04 or later, or Debian 12 or later:
  `grep PRETTY_NAME /etc/os-release`.
- On Windows `uname` does not exist. Run this instead:
  `"$env:PROCESSOR_ARCHITECTURE $([Environment]::OSVersion.Version.Build)"`. It must print `AMD64` or `ARM64`,
  and a number of at least 22000 (Windows 11). With Windows 10, there is no package: say so and stop here.
  With `ARM64`, the package for `AMD64` runs too, more slowly: tell the person. The script of step 5
  installs it from version 2.1.1 on. The one of 2.1.0 refuses it: the person then downloads the package
  and opens it themselves, as the page below says.
  Khairan for Windows is in **beta**: tell the person, and what it does not have yet
  ([Windows (beta)](https://github.com/khairan-app/khairan/blob/main/docs/guide/installation.md#windows-beta)).
- `Darwin x86_64` (Intel Mac), `Linux aarch64`, or another Linux distribution: there is no
  ready-made package. Khairan has to be built from source, which is a developer task: point the
  person to ["Step by step, for scripts and AI agents"](https://github.com/khairan-app/khairan/blob/main/docs/guide/installation.md#step-by-step-for-scripts-and-ai-agents) and stop here unless
  they are comfortable with it.

Also check about 3 GB of free disk space (`df -h ~`; in PowerShell,
`(Get-Item $env:LOCALAPPDATA).PSDrive`). The local AI of step 2 takes 3 to 10 GB more, depending on the
model: Khairan shows the size of each, and refuses a download that would leave less than 1 GB free.

## Step 2: pick the agent

Ask which AI subscription the person **already pays for**, personally or through work:

| Subscription | Agent CLI to install | Command |
|---|---|---|
| Claude (Pro, Max, Team, Enterprise) | Claude Code | `claude` |
| ChatGPT (Plus, Pro, Business, Enterprise, Edu) | Codex | `codex` |
| Google AI (Gemini) | Gemini CLI | `gemini` |

If they have both Claude and ChatGPT, prefer **Claude Code**: it is the agent Khairan supports
best (it can also use the person's connectors, such as Jira or Slack, read-only). On Windows, Codex is
turned off in Khairan for now: with a ChatGPT plan only, offer the local AI below and skip to
step 5, as without a subscription. A free plan is usually not enough for regular use. With a work
account, the organisation may have to allow the CLI first: if signing in is refused in step 4, that
is the likely reason.

No subscription at all? Khairan can still transcribe, and it can write summaries with a **local
AI model** that runs offline on the computer (Settings → AI agent → Local AI, in Khairan, after
step 5); spoken questions and searches need an agent. Skip to step 5 in that case.

## Step 3: install the agent's CLI

First check whether it is already there (replace `claude` by `codex` or `gemini`):

```bash
command -v claude || ls ~/.local/bin/claude
```

In PowerShell: `Get-Command claude`. If a path is printed, skip to step 4.

### Claude Code

```bash
curl -fsSL https://claude.ai/install.sh | bash
```

On Windows, in PowerShell:

```powershell
irm https://claude.ai/install.ps1 | iex
```

It installs `claude` in `~/.local/bin`. If the download is blocked (a company network) and
Homebrew is installed (`command -v brew`): `brew install --cask claude-code`. Last resort, if
Node.js 18 or later is installed (`node --version`): `npm install -g @anthropic-ai/claude-code`.

### Codex

On macOS with Homebrew (`command -v brew`): `brew install --cask codex`. Otherwise, with Node.js
18 or later (`node --version`): `npm install -g @openai/codex`. Neither available: check the
current instructions at <https://github.com/openai/codex> (the releases page has ready-made
binaries); do not make the person install Homebrew or Node.js just for this unless they agree.

### Gemini CLI

With Homebrew: `brew install gemini-cli`. Otherwise, with Node.js 20 or later:
`npm install -g @google/gemini-cli`.

### Make sure the terminal finds it

Open a **new** Terminal window (the old one does not see new folders) and run
`claude --version` (or `codex --version`, `gemini --version`). If the answer is
`command not found` but the file exists (`ls ~/.local/bin/claude`), add that folder to the
terminal's search path:

```bash
# macOS (zsh, the default shell)
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
# Ubuntu / Debian (bash)
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc
```

```powershell
# Windows
[Environment]::SetEnvironmentVariable('Path', [Environment]::GetEnvironmentVariable('Path', 'User') + ";$env:USERPROFILE\.local\bin", 'User')
```

Then open a new Terminal window and try `--version` again. (Khairan itself also looks in the usual
folders, `~/.local/bin`, Homebrew, npm, even when the terminal does not.)

## Step 4: sign in, and check that the agent answers

Signing in opens a web page in the browser: **the person must do it themselves**, in the
Terminal (an assistant running commands in the background cannot complete it).

- **Claude Code**: run `claude`. On first start it asks for a text style, then how to sign in:
  choose **"Claude account with subscription"**, sign in in the browser page that opens, come
  back to the Terminal, accept the prompts, then type `/exit` and press Enter.
  If it asks "Do you trust the files in this folder?", answer yes (it is their home folder).
- **Codex**: run `codex login` and choose **"Sign in with ChatGPT"** in the browser page. On a
  computer where the browser page cannot come back to the terminal, use
  `codex login --device-auth` and follow the code it shows.
- **Gemini CLI**: run `gemini`, choose **"Login with Google"**, then type `/quit`.

Then check that the agent really answers, without any interaction (this is exactly how Khairan
will call it):

```bash
claude -p "Reply with the single word OK"
codex exec --skip-git-repo-check "Reply with the single word OK"
gemini -p "Reply with the single word OK"
```

(Only the line for their agent.) The answer must be `OK`. Common problems:

| What is printed | What to do |
|---|---|
| `Not logged in`, `Please run /login`, `401`, `authentication` | sign in again (above) |
| `Invalid API key` (Claude) | an `ANTHROPIC_API_KEY` variable overrides the subscription: check `echo $ANTHROPIC_API_KEY`; if set, ask the person where it comes from before removing it |
| usage limit, quota, `429` | the plan's limit is reached, or the plan does not include the CLI: wait, or check the plan |
| certificate, `self-signed`, `ECONNRESET`, timeout | the company network intercepts the connection: their IT department has to allow it |
| "your organization has disabled…" | the work account does not allow the CLI: ask the account administrator |

Do not go on to step 5 until the agent answers `OK`.

## Step 5: install Khairan

```bash
curl -fsSL https://github.com/khairan-app/khairan/releases/latest/download/install.sh -o install.sh && sh install.sh
```

On Windows, in PowerShell:

```powershell
irm https://github.com/khairan-app/khairan/releases/latest/download/install.ps1 -OutFile install.ps1
powershell -ExecutionPolicy Bypass -File install.ps1
```

This downloads the installer from GitHub (the shorter `https://khairan.app/install` gives the
same installer, but a new website may be blocked by a company network). The installer
downloads the latest release, **checks its signature**, and installs nothing if the check fails.
It takes a few minutes (it also downloads the speech models, about 700 MB).

What the person will see:

- **macOS**: nothing to accept, the app is signed and notarized by Apple. It installs
  `/Applications/Khairan.app` and the `khairan` command in `~/.local/bin`.
- **Ubuntu / Debian**: the Terminal asks for their password (`sudo`) to install the package.
  If `ssh-keygen is needed` appears: `sudo apt install openssh-client`, then run the install
  command again.

- **Windows**: nothing to accept. If `ssh-keygen (OpenSSH) is needed` appears: Settings › System ›
  Optional features › Add a feature › « OpenSSH Client », then run the last command again.

Success ends with `✅ Khairan X.Y.Z is installed` (Windows: `Khairan X.Y.Z is installed in …`). Any other ending: read the
troubleshooting table of ["Step by step, for scripts and AI agents"](https://github.com/khairan-app/khairan/blob/main/docs/guide/installation.md#step-by-step-for-scripts-and-ai-agents) for the message shown.

On a Mac, the person can also install the app without a command: download it from
<https://khairan.app>, open the `.dmg`, and drag **Khairan** onto **Applications**, as its window
shows. The speech models are then downloaded at the first meeting.

Then check what is still missing:

```bash
~/.local/bin/khairan doctor                              # macOS
/Applications/Khairan.app/Contents/MacOS/khairan doctor  # macOS, installed from the .dmg
khairan doctor                                           # Linux
```

```powershell
& "$env:LOCALAPPDATA\Programs\Khairan\khairan.exe" doctor   # Windows (or the folder that the installer named)
```

It lists the agent found, the speech models and the permissions. Missing permissions are
normal at this point: they are granted in the next step.

## Step 6: open Khairan

- macOS: `open /Applications/Khairan.app` (or from Launchpad / the Applications folder). Khairan
  lives in the **menu bar**, at the top right of the screen: its window opens from there.
- Linux: "Khairan" in the applications menu.
- Windows: "Khairan" in the Start menu. It lives in the **notification area**, at the bottom right by
  the clock, often behind the **^** arrow.

The setup assistant opens. Guide the person through it:

1. **Permissions** (macOS): microphone, then system audio recording (so Khairan hears the other
   people in a call), optionally accessibility. macOS shows its own dialogs or opens System
   Settings: they must switch Khairan on there themselves. If a switch was refused by mistake:
   System Settings → Privacy & Security → the matching item → enable Khairan. On Windows, only the
   microphone may be refused: Settings › Privacy & security › Microphone → let desktop apps use it.
2. **Agent**: pick the one signed in at step 4 and test it. The test should succeed, since the
   same check passed in the Terminal. Without an agent, this page offers the local AI for the
   summaries, or to go on without AI.
3. **Wake word**: keep it or change it, then finish. Below it, linking their code and tools
   (repositories, connectors, check against the code) is optional: skip it unless they write code.

To try it: start listening from the menu bar, talk for a minute, stop. A transcript and a
summary appear in the meeting's page.

## If something is still wrong

Run `khairan doctor` again and read its advice: each line says what is missing and how to fix it.
If the problem remains, the person can open an issue at
<https://github.com/khairan-app/khairan/issues> with what `khairan doctor` prints. Issues are public:
have them remove anything personal (names, folder paths) before posting.
