*[← README](../../README.md) · [Français](installation.fr.md)*

# Installation

## Requirements

**Everywhere**
- At least one agent CLI installed and signed in: `claude`, `codex`, `gemini`, `opencode`…
  Using Claude or ChatGPT in a browser or their desktop app is not enough: see
  [Never used Claude Code or Codex?](../../README.md#never-used-claude-code-or-codex).
  Claude Code and Codex are supported: checked end to end on a real install. Gemini CLI, OpenCode
  and Grok Build are marked "Experimental" in Settings, and their read-only behaviour is not
  guaranteed. Antigravity is experimental too and **can write files** on your computer despite
  Khairan's read-only settings: Khairan warns when you choose it
  ([`docs/adapters.md`](../adapters.md)).
- About 2 GB of disk space for the audio models.
- Optional local AI for the summaries: 2 to 9 GB more for the model you download, and 8 to
  20 GB of memory depending on the model. An Apple Silicon Mac writes a summary in a few
  minutes; on Linux and Windows it runs on the processor (one with AVX2, 2013 or later) and takes
  longer (`khairan doctor` gives an estimate).

**macOS**: macOS 14.2 or later. The prebuilt release is for Apple Silicon; an Intel Mac builds
from source (untested).

**Linux** (Ubuntu 22.04+, Debian 12+): a desktop with PipeWire (and `pipewire-pulse`, present
by default on recent Ubuntu and Debian) or PulseAudio. A recent 4-core processor is enough:
transcription runs on the CPU (about ten times faster than real time). The prebuilt `.deb` is
for amd64 and runs on every version listed (glibc 2.35 or later); arm64 builds from source.

**Windows** (beta): Windows 11 on a computer with an Intel or AMD processor (x64), or, more slowly,
with an ARM one. See [Windows (beta)](#windows-beta), which replaces the sections about the prebuilt
release.

**Prebuilt release only**: `curl` and `ssh-keygen` (OpenSSH, to verify the download), both
present on macOS, Debian and Ubuntu; if `ssh-keygen` is missing: `sudo apt install openssh-client`.
No GitHub account needed.

**Building from source only**:
- macOS: the Xcode developer tools (`xcode-select --install`, Swift 5.10+);
- Linux: the build packages, installed by `make deps` (`build-essential`, `meson`, `clang`,
  `libwebkit2gtk-4.1-dev`, `libpulse-dev`…). Ubuntu 22.04's `meson` is too old (0.63 or later
  is needed): also run `pipx install meson`;
- both: stable Rust 1.94 or newer (`rustup`), Node 26.13.1 or newer (to build the interface)
  and CMake (it builds llama.cpp for the local AI; `brew install cmake` on macOS, in
  `make deps` on Linux).

## Prebuilt release (Apple Silicon Mac, Debian / Ubuntu amd64)

No Rust, Node or Xcode needed:

- **macOS or Linux (Debian / Ubuntu amd64) — install script, recommended** (also installs the
  `khairan` CLI and pre-downloads the speech models): the script verifies the package's SHA-256
  against the release's signed `SHA256SUMS` (`ssh-keygen`), preserves Apple's Developer ID
  signature on macOS (so permissions are kept across updates), and installs the `.deb` with `apt`
  on Linux.

```bash
curl -fsSL https://khairan.app/install -o install.sh && sh install.sh
```

If `khairan.app` is refused (some company web filters block it), get the same script from GitHub:

```bash
curl -fsSL https://github.com/khairan-app/khairan/releases/latest/download/install.sh -o install.sh && sh install.sh
```

`https://khairan.app/install` redirects to that file, the `install.sh` attached to the latest release.
It is [`scripts/install.sh`](../../scripts/install.sh) as in the release's signed tag, listed in its
signed `SHA256SUMS`: read it before running it if you like. A given version:
`sh install.sh 2.0.0`.

What it installs: on macOS, `/Applications/Khairan.app` (`APP_DIR=…` to change it) and the CLI
`~/.local/bin/khairan` (`BIN_DIR=…`), then the speech models; on Linux, the Khairan `.deb` package
(app, CLI, desktop entry), then the speech models (about 700 MB, once). Then launch Khairan and
run `khairan doctor`. With the `.deb` alone (`apt install`), the models are downloaded when they are
first needed, at the first meeting or the first dictation: Khairan says so and transcribes once they are
ready. `khairan-audio --prefetch-models` downloads them all beforehand.

On macOS, once Khairan.app is installed, the script removes Sténo 1.x's `Steno.app` from the same
folder, only when its bundle identifier is Sténo's (`app.getsteno.steno`) and Sténo is not
running: a running Sténo is never quit (it may be recording a meeting), the script says so;
quit Sténo, then delete `Steno.app` or run the script again. Your data is kept: Khairan reads it. `~/.local/bin/steno`
becomes a link to `khairan`, so agents that still run `steno mcp` keep working until you install
the skill again (Settings → AI agent). `make install` does the same.

On macOS, `~/.local/bin/khairan` is a link to the command inside the app: it always has the app's
version, whether you update Khairan from the app, with this script or with a new `.dmg`. Up to
2.0.0 the script put a copy there, which a new `.dmg` left at the old version: Khairan replaces it
with the link when it starts.

Whenever `Steno.app` is still there (in `/Applications`, `~/Applications` or next to
Khairan.app), Khairan's **Today** screen offers to move it to the Trash: **Move Sténo to the
Trash** (on your click only, recoverable from the Trash, its login item removed too), **Later**
(asks again at the next launch) or **Don't ask again**. While Sténo is open it is never moved
nor quit: quit it first, then click **Check again**.

**macOS, with [Homebrew](https://brew.sh)**:

```bash
brew install --cask khairan-app/tap/khairan
```

It installs the `.dmg` described below, and the `khairan` command, which is the one inside the app.
The speech models download at the first meeting; to have them now:
`/Applications/Khairan.app/Contents/MacOS/khairan-audio --prefetch-models`. If Khairan is already
installed in the same version, add `--adopt` to hand it over to Homebrew without changing it.
Updates offered by Khairan keep working (they also put the command in `~/.local/bin`), and
`brew upgrade` installs them too: quit Khairan first, since Homebrew never does it for you (a
meeting may be going on). The recipe is in
[`khairan-app/homebrew-tap`](https://github.com/khairan-app/homebrew-tap); it takes a new version
within a day of its release.

**macOS, manual install — `.dmg`**: download **`Khairan-X.Y.Z-macos-arm64.dmg`** from the
[latest release](https://github.com/khairan-app/khairan/releases/latest) (signed with Apple
Developer ID and notarized by Apple), open it and drag **Khairan** onto **Applications**, as the
window shows. Then open Khairan from Applications, not from that window, and eject the disk image.
The `khairan` CLI is inside the app (`Khairan.app/Contents/MacOS/khairan`), which uses it for the
agent skill; to type `khairan` in the Terminal, click **Make available** in Settings → AI agent
(it creates the link `~/.local/bin/khairan`, and tells you the line to add to your shell profile
if `~/.local/bin` is not in your `PATH`). The speech models download at the first meeting, and
the `.dmg` leaves a former `Steno.app` in place: Khairan offers to move it to the Trash (see above).

**From Sténo 1.x with the `.dmg`**: it does not replace Sténo's command either
(`~/.local/bin/steno`), which no longer finds your data. If your agent read your meetings with
Sténo, click **Update** in Settings → AI agent, under "Khairan in your agent". If your scripts call
`steno`, click **Make available** there, then run `ln -sf khairan ~/.local/bin/steno`, as the
install script does.

To build from source instead (contributors, Intel Macs, other Linux systems), follow the
sections below.

## Step by step, for scripts and AI agents

Exact commands, with a check after each step. Every failure message says what is missing and
how to install it.

On Windows, the two commands of [Windows (beta)](#windows-beta) do all of it.

1. **Prerequisites** (prebuilt release):
   ```bash
   uname -sm                  # expected: "Darwin arm64" or "Linux x86_64"
   sw_vers -productVersion    # macOS only: 14.2 or later
   command -v curl ssh-keygen # both must be found
   ```
   Missing `ssh-keygen` (Debian / Ubuntu): `sudo apt install openssh-client`.
2. **Install** (non-interactive except for `sudo` on Linux):
   ```bash
   curl -fsSL https://khairan.app/install -o install.sh && sh install.sh
   ```
   Success ends with `✅ Khairan X.Y.Z is installed`. A failed signature check installs nothing.
   On macOS, an ending with `⚠️  Khairan X.Y.Z is installed, but its audio component (khairan-audio) could not start` means recording will not work: run `~/.local/bin/khairan doctor`.
3. **Check**:
   ```bash
   ~/.local/bin/khairan --version   # macOS (Linux: khairan --version)
   ~/.local/bin/khairan doctor      # what is still missing (agent, permissions, models…)
   ```
   If `khairan` is not found on macOS, add `~/.local/bin` to `PATH`.
4. **First launch**: open Khairan (macOS: `open /Applications/Khairan.app`). The setup assistant
   asks for the macOS permissions (microphone, system audio): only the user can grant them,
   in the dialogs macOS shows.

If the machine has no prebuilt package (Intel Mac, arm64 Linux, another distribution), build
from source instead: `git clone https://github.com/khairan-app/khairan.git khairan && cd khairan`,
then `make deps` (Linux only) and `make install`. `make install` checks its prerequisites first
and says how to install any that are missing.

| Message | Fix |
|---|---|
| `curl: (22) … 403` for `khairan.app` | a web filter refuses the site: `curl -fsSL https://github.com/khairan-app/khairan/releases/latest/download/install.sh -o install.sh && sh install.sh` |
| `could not find the latest release` | up to version 2.1.1, when many computers share one address on the Internet: `sh install.sh X.Y.Z`, with the number of the [latest release](https://github.com/khairan-app/khairan/releases/latest) |
| `ssh-keygen is needed` | `sudo apt install openssh-client`, then run again |
| `predates signed releases` | a version released before signed checksums: install a recent one, or `brew install gh` / `sudo apt install gh` |
| `verification failed` | nothing was installed; try again later, report it if it persists |
| `prebuilt packages are for Apple Silicon Macs only` / `for amd64 only` | build from source |
| `The Xcode developer tools are missing` | `xcode-select --install`, then run again |
| `Node.js … is too old` / `Node.js 26 is missing` | `brew install node@26` / `nvm install 26` |
| `Rust is missing` | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh`, new terminal |
| `Missing: … Install the build packages: make deps` | `make deps` |

## macOS

```bash
git clone https://github.com/khairan-app/khairan.git khairan && cd khairan
make install     # builds the audio sidecar, the UI and the app, signs locally,
                 # installs /Applications/Khairan.app and the CLI ~/.local/bin/khairan,
                 # downloads the audio models
open /Applications/Khairan.app
```

The app is built on your Mac, without an Apple developer account: macOS does not block it
since it was not downloaded. It is signed with a local certificate created once in your
keychain ("Khairan Local Signing"), so that macOS permissions (microphone, system audio…) are
kept from one update to the next. At each install, macOS asks to let `codesign` use that key:
choose "Allow", not "Always Allow" (see `SECURITY.md`). To install it elsewhere:
`make install APP_DIR=~/Applications`.

On first launch, the assistant walks you through three steps: macOS permissions (microphone,
system audio, optional accessibility) or, on Linux, a sound and shortcut check; choosing and
testing the agent (that step also asks your name, optional); wake word and voice test. “Finish”
is on the third one. Below it, one optional page, **Connect Khairan to your code and your
tools**, holds the readable repositories, the connectors and the check against the code; all
three are also in Settings. Command-line equivalent: `khairan init`. Diagnostics at any time:
`khairan doctor`. Without any agent installed, the agent step offers to install one, to write the
summaries with the local AI (a model downloaded only if you ask), or to continue without AI. The
optional page is not offered then, nor when the local AI is chosen for everything.

## Linux (Debian, Ubuntu)

```bash
git clone https://github.com/khairan-app/khairan.git khairan && cd khairan
make deps        # build packages (once, asks for sudo)
make install     # builds the audio sidecar, the UI and the app, installs into ~/.local
                 # (app, "Khairan" desktop entry, CLI ~/.local/bin/khairan),
                 # downloads the audio models (≈ 700 MB)
```

Launch "Khairan" from your applications. Nothing is installed outside your home folder
(`~/.local/lib/khairan`, `~/.local/share/applications`, `~/.local/bin`); data goes to
`~/.local/share/Khairan` and models to `~/.local/share/Khairan/models`. There is no system
permission to grant: the microphone and the audio of video-conferencing apps go through your
session's sound server.

Debian package instead: `make deb` produces `target/release/bundle/deb/Khairan_<version>_*.deb`
(`sudo apt install ./target/release/bundle/deb/*.deb`); the models are then downloaded on
first launch. Use one or the other: `make install` stops when the `khairan` package (or Sténo 1.x's `steno` package) is installed
(two "Khairan" entries in the menu, and `~/.local/bin/khairan` would hide the packaged CLI). Remove
the package first (`sudo apt remove khairan`; your data in `~/.local/share/Khairan` is kept), or run
`make install FORCE=1`. Installing the package with `scripts/install.sh` removes a previous
build from source.

Linux specifics:
- **Video-conferencing apps**: the unofficial Teams client (Teams for Linux), Slack, Zoom,
  Webex, Discord (.deb, Snap or Flatpak packages); Teams and Meet in a browser through the
  "Browser" entry. Khairan captures the audio of the call app only, not other apps.
- **Global shortcuts**: they work under X11, including double presses such as `Alt+Alt`. Under Wayland (Ubuntu's default session), create
  them in Settings › Keyboard › Custom Shortcuts with the commands Khairan shows
  (`khairan-app --toggle`, `--aside`, `--note`, `--mark`, `--dictate`, `--new-note`, `--capture`, `--start [--title=…] [--project=<id>]`, `--stop`). The tray icon menu and the desktop entry also
  offer these actions.
- **Status bar**: under GNOME, Khairan's icon needs the "AppIndicator" extension (installed by
  default on Ubuntu). The icon, white on a dark outline, reads on dark and light panels (KDE
  Plasma, Xfce, MATE…); a red dot on it shows that Khairan is listening.
- **Call title**: read from X11 windows (Electron apps often go through XWayland); otherwise
  the meeting takes the calendar title or a dated title.
- **Calendar**: GNOME Calendar / Evolution (online accounts included) is read automatically.
  Other calendars, after version 2.1.1: in Settings → Sound and shortcuts → Calendars, add a `.ics` file or the
  `https://` address of a calendar (for example a Google calendar's "secret address in iCal format", or a published
  Outlook calendar). Its meetings to come then show in Today and Meetings. The same place says whether each calendar is
  read, unreadable or unreachable, and removes it. Khairan only reads: nothing is written to a calendar. A secret address
  is kept on this computer only, in a file that you alone can read, and is never shown again. Addresses must start with
  `https://` (or `webcal://`): a plain `http://` address would send the secret link unencrypted, so it is refused; an
  `https://` address that redirects to `http://` is refused the same way. Khairan
  reads the first 100 entries of each list (that of Settings and yours, below), and leaves out a calendar over 64 MB. Addresses are fetched
  in the background: one that does not answer keeps its last copy and never delays the others.
  You can also write them by hand, one `.ics` URL or file per line, in `~/.local/share/Khairan/calendars.txt`: Settings
  lists them as written by hand, and Khairan never changes that file. If it holds a secret address, `chmod 600` keeps it to you.
- **Languages**: the end-of-meeting re-transcription (Canary 180M Flash on Linux) works in
  French, English, Spanish and German. In another language, chosen in Settings or by a project,
  the meeting keeps its live transcript; the summary still follows the project's language.
- **Speakers**: echo cancellation (WebRTC) removes the participants' voices from your mic when
  sound plays through speakers; it turns itself off with a headset.
- **Old Word `.doc` files** (context documents) need `antiword` or `catdoc`. The `.deb`
  recommends `catdoc`, which `apt` installs by default; otherwise run `sudo apt install catdoc`.
  `.docx`, `.odt`, PDF and spreadsheets work out of the box.
- **A meeting in person, on a laptop**: while it listens, and not while paused, Khairan asks GNOME or
  KDE Plasma not to suspend the computer by itself; the screen may go off. On other
  desktops, Khairan guarantees nothing: turn automatic suspend off there for the length of the meeting. Closing the lid may still put
  the computer to sleep. If the desktop refuses, Khairan listens all the same and says so in its log.

## Windows (beta)

Khairan for Windows is in **beta**: it is younger than the Mac and Linux versions, and has run on far
fewer computers. What it does not have yet is listed below; tell what goes wrong in
[the issues](https://github.com/khairan-app/khairan/issues).

**With the script, recommended.** Open PowerShell (Start menu, type `PowerShell`), then:

```powershell
irm https://github.com/khairan-app/khairan/releases/latest/download/install.ps1 -OutFile install.ps1
powershell -ExecutionPolicy Bypass -File install.ps1
```

It downloads the installer, checks it against the release's signed `SHA256SUMS`, installs Khairan
for your account only (no administrator needed), then downloads the speech models (about 700 MB,
once). If the check fails, nothing is installed. The check uses `ssh-keygen`, which Windows 11 has
(the « OpenSSH Client » optional feature) and which also comes with Git for Windows. The script is
[`scripts/install.ps1`](../../scripts/install.ps1), listed in the signed `SHA256SUMS` too: read it
before running it if you like. A given version: add `-Version X.Y.Z`. Then open Khairan from the
Start menu. The script that came with 2.1.0 refuses a computer with an ARM processor: install by hand
there, as below. Those of 2.1.0 and 2.1.1 may stop with « (403) Forbidden » when many computers share one
address on the Internet, as in a company: run them again with the version.

**By hand.** Download **`Khairan-X.Y.Z-windows-x64-setup.exe`** from the
[latest release](https://github.com/khairan-app/khairan/releases/latest) and open it. Khairan has no
paid certificate for Windows, so Windows does not know who made the installer:

- your browser may ask whether to keep the file: keep it;
- Windows then shows **Windows protected your PC**: click **More info**, then **Run anyway**;
- **Smart App Control**, on some recent computers (Windows Security → App & browser control), may
  refuse the installer, with no button to go on. Do not turn it off: close its message and open the file
  a second time, which was enough in our trials. If it still refuses, use the script above, which it let
  install Khairan;
- a computer managed by a company may refuse any app that its IT department has not approved: ask
  them.

A Windows "in S mode" only opens apps from the Microsoft Store: Khairan cannot be installed there.
Leaving that mode is free, but
[for good](https://support.microsoft.com/en-us/windows/windows-10-and-windows-11-in-s-mode-faq-851057d6-1ee9-b9e5-c30b-93baebeebc85).

The speech models are then downloaded when they are first needed, at the first meeting or the first
dictation: Khairan says so and transcribes once they are ready. On a new PC, 2.1.0 and 2.1.1 may say that
the transcription model is unavailable (`invalid peer certificate`) when listening starts within the first
seconds: Windows does not know yet who vouches for GitHub. Leave Khairan open for a minute, quit it from its
icon, by the clock, then open it again.

**Behind a company's proxy.** After version 2.1.1, Khairan downloads its speech models and its updates
through the proxy that Windows is set to use, as your browser does. It does not sign in to a proxy that
asks who you are, and tells you so: ask those who run the network to let the addresses that Khairan
contacts through without signing in ([`SECURITY.md`](../../SECURITY.md#what-leaves-your-computer-and-to-whom)).
When the network blocks one of them, « Transcription model unavailable » says which.

**An antivirus** may delete or block one of the programs of an app that Windows does not know. When it is
`khairan-audio.exe`, the one that listens, Khairan says so (after version 2.1.1) and starts no meeting that
it would not hear. Allow this program in the antivirus, run the installation again if it was deleted (your
meetings, notes and settings stay), then start listening again.

**First launch.** The assistant is the same as on a Mac, with a single permission: Windows only asks
that desktop apps may use the microphone (Settings › Privacy & security › Microphone). Khairan then
stays in the notification area, by the clock, even with its window closed. Windows often hides new
icons behind the **^** arrow: drag Khairan's out of there to keep it in sight.

**AI agent.** Claude Code 2.1.295 or later is supported. To install it, in PowerShell:
`irm https://claude.ai/install.ps1 | iex`, then run `claude` once to sign in. With
[Git for Windows](https://git-scm.com/download/win), it can also run the read-only commands Khairan
allows; without it, it still reads and searches your files. Up to version 2.1.1, install it: Claude
Code refuses to start for Khairan otherwise. Codex and the custom command are turned off on Windows,
where Khairan cannot guarantee yet that they only read ([`docs/adapters.md`](../adapters.md)). The
local AI works as elsewhere.

**A call in the Teams app.** Windows does not let another app listen to such a call alone, so Khairan
transcribes everything that the same audio output plays: notifications, music and other apps
included. It says so when that starts. What it hears that way is part of the meeting's text, so your
AI agent reads it for the summary. To keep the rest out, choose a headset in Teams, for the speaker and
for the microphone, and leave the other sounds on the loudspeakers: Khairan then hears you through the
headset too, unless you chose another microphone in Settings → Audio & transcription → Microphone. Up
to version 2.1.1, choose the headset's there yourself.

**A call in a browser** (Google Meet…). Tick **Browser (Google Meet…)** in Settings → Audio &
transcription → Video call apps: it is off at first, because Khairan then transcribes everything the
browser plays, other tabs included.

**A meeting in person, on a laptop.** While it listens, Khairan keeps Windows from going to sleep. On
battery, it also keeps the screen on, or the computer would go to sleep all the same; plugged in, the
screen may go off. Keep the computer open: closing the lid usually puts it to sleep, and the recording
goes on when you open it again.

**Your calendar.** After version 2.1.1: in Settings → Microphone and sound → Calendars, add a `.ics`
file or the `https://` address of a calendar (a Google calendar's "secret address in iCal format", or a
published Outlook calendar). Its meetings to come then show in Today and Meetings, with their guests.
The same place says whether each calendar is read, unreadable or unreachable, and removes it. Khairan
only reads: nothing is written to a calendar. A secret address is kept on this computer only and is
never shown again. An address is read again when the calendars are next asked for, 10 minutes after its last
reading at the earliest; one that failed, 1, 5, then 15 minutes after its last try at the earliest. The first 100
entries are read, up to 64 MB a calendar; a file must be on a drive of this computer, not on the network.
Windows' accounts are not read: Khairan knows you among a meeting's guests by your name, as given in Settings →
Profile, or by the secret address of your Google calendar, unless the list also has someone else's. If you are still one of
your own guests, set the `KHAIRAN_EMAIL` [environment variable](../environment-variables.md) to all your addresses
(comma-separated) and open Khairan again.

**Where things are.** The app and its command line are in `%LOCALAPPDATA%\Programs\Khairan`; your
notes, meetings, settings and speech models in `%LOCALAPPDATA%\Khairan`. The command line is not in
the `PATH`: in PowerShell, `& "$env:LOCALAPPDATA\Programs\Khairan\khairan.exe" doctor` says what is
missing.

**Uninstalling.** Settings › Apps › Installed apps › Khairan › Uninstall. Khairan closes; its programs, its
shortcuts and its entry among the apps opened at login go away, and it is taken out of Claude Code, Codex and
Gemini CLI if you had added it there (OpenCode: by hand). If one of them did not answer and still looks for it:
`claude mcp remove khairan`, `codex mcp remove khairan` or `gemini mcp remove --scope user khairan`. Your notes, meetings,
settings and speech models stay in `%LOCALAPPDATA%\Khairan`: delete that folder afterwards to erase them too. The box in the uninstaller's window
erases the display preferences only, although versions 2.1.0 and 2.1.1 call it "Delete the application data".
These two versions also leave Khairan in your AI agents: before uninstalling, run
`& "$env:LOCALAPPDATA\Programs\Khairan\khairan.exe" skill uninstall` in PowerShell.

**Not there yet:**
- the calendars of the Outlook or Windows apps themselves: only the files and addresses you add are read;
- an end-of-meeting re-transcription in other languages than French, English, Spanish and German, as
  on Linux;
- compact files for the meetings whose sound you choose to keep: about 115 MB an hour;
- the import of Opus recordings without `ffmpeg`, and of old Word `.doc` files (save them as `.docx`);
- a package of its own for computers with an ARM processor: this one runs there, more slowly (a call is
  transcribed as it goes, and the summary may take as long to come as the call lasted).

## After installation

**Updates**: Khairan checks GitHub for a new published version and shows it in the sidebar.
"Install" (Settings → Updates) then works in one of two ways, and you only need to restart:
- if you built Khairan from source, it moves your sources to the published version and runs
  `make install` again, at low priority (`nice`, and the idle disk class on Linux) so that a
  meeting starting during the build is not slowed down;
- if you installed the prebuilt release, it downloads the new one, verifies its signature
  and installs it. On a Mac the app keeps its Apple Developer ID signature and notarization, so
  its permissions too; on Linux, `pkexec` asks for your password. On Windows, the new version is put
  in place when you restart or quit Khairan, in a few seconds: opened again meanwhile, it closes, then
  comes back. It needs 500 MB free on the disk: with less, Khairan says so
  and keeps the version you have, as it does when an installation fails.

Installation can be automatic (outside meetings). By hand: `git pull && make install`,
`sh install.sh`, or `khairan update --install`; on Windows, run the installation script again, or open
the installer of the new version, which takes the place of the old one.

**Switching from a build from source to the prebuilt release**: when your sources cannot be
updated (local changes, another branch, a missing build tool), Settings → Updates offers to
install the prebuilt version instead, after you confirm (`khairan update --install --prebuilt`
from the command line). You can also run the install command above at any time. Later updates
then use the prebuilt release. Your meetings and settings are kept; on a Mac the signature changes
from your local certificate to Apple's Developer ID, so macOS may ask for the permissions again. On Linux, the install script removes the old
build from `~/.local` (`lib/khairan`, `bin/khairan`, `bin/steno`, `bin/khairan-app`, the desktop entry), so the
menu does not show Khairan twice.

**Starting at login**: the first-launch assistant asks whether Khairan opens at login (ticked by
default); change it at any time in Settings → Profile → At login. Khairan then starts in the menu
bar (status bar on Linux, notification area on Windows), without a window, and does not listen until you start listening. The
system entry is `~/Library/LaunchAgents/Khairan.plist` on macOS and
`~/.config/autostart/Khairan.desktop` on Linux (on Windows, Khairan is in Settings › Apps › Startup);
the `Steno` entry of a 1.x version is replaced by it at the first start.

**Uninstalling** (on Windows, see [Windows (beta)](#windows-beta)): first untick Settings → Profile → At login, which removes that entry (removing
the app leaves it behind). If you added Khairan to your agent (`khairan skill install`, or Settings),
run `khairan skill uninstall`: it removes the skill from `~/.claude/skills/khairan` and
`~/.agents/skills/khairan`, and the `khairan` MCP server from Claude Code, Codex and Gemini CLI,
which would otherwise keep starting a server that is gone (OpenCode: remove it from its
configuration by hand); the `steno` skill and server of a Sténo 1.x install go too. Then quit Khairan and remove it: on macOS, `/Applications/Khairan.app` and
`~/.local/bin/khairan` and `~/.local/bin/steno` (with Homebrew, `brew uninstall --cask khairan`
removes the app; the other two are there only if Khairan updated itself); on Linux, `sudo apt remove khairan` for the
prebuilt package, or for a build from source `~/.local/lib/khairan`, `~/.local/bin/khairan`,
`~/.local/bin/steno`, `~/.local/bin/khairan-app`, `~/.local/share/applications/khairan.desktop`,
`~/.local/share/mime/packages/khairan.xml` and the `khairan.png` icons in `~/.local/share/icons/hicolor/*/apps/`. From a clone of the sources,
`make uninstall` does both steps (the skill, then those files). If the app is already gone,
delete the login entry by hand: `rm ~/Library/LaunchAgents/Khairan.plist` (macOS) or
`rm ~/.config/autostart/Khairan.desktop` (Linux), `Steno.*` for a 1.x version. Your meetings, settings and speech models stay in
`~/Library/Application Support/Khairan/` and `~/.local/share/Khairan/` (macOS) or
`~/.local/share/Khairan/` (Linux), or the `Steno/` folders a 1.x install created: delete them too to erase everything, with the cache
(`~/Library/Caches/Khairan` on macOS, `~/.cache/Khairan` on Linux). On macOS, the "Khairan Local
Signing" identity stays in the login keychain (Keychain Access: delete it), and the permissions
you granted stay listed until `tccutil reset All app.khairan.app`.

**If Khairan cannot start** (its database cannot be opened: disk full, or a database written by a
newer version after going back to an older one), it says why in a message, then quits. In the
latter case your data is intact: install the newer version again rather than deleting `khairan.db`. The
details are in `khairan.log`, in `~/Library/Application Support/Khairan/logs/` on macOS,
`~/.local/share/Khairan/logs/` on Linux and `%LOCALAPPDATA%\Khairan\logs\` on Windows.

**Logs**: `khairan.log` (the app) and `update.log` (updates) are in that `logs/` folder. They stay
bounded: when a file is over 10 MB, it is renamed to `khairan.log.1` (or `update.log.1`), replacing
the previous one, at the next start of Khairan (at the next update for `update.log`). A refused
action is logged without what its message quotes (a title, a label: `«…»`): a refusal that names
confidential content does not write it there. More detail
in the log (`RUST_LOG=debug`) and every other environment variable Khairan reads:
[`docs/environment-variables.md`](../environment-variables.md).
