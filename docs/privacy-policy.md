*[← README](../README.md) · [Français](privacy-policy.fr.md)*

# Khairan privacy policy

For the Khairan app on iPhone, Android phones, Apple Watch and Wear OS watches. Last changed on
28 December 2026.

Khairan is a free app whose code is public. "We" means **Nakile Solutions**, which publishes it: its address is in the
[legal notice](https://khairan.app/en/legal-notice/) of khairan.app. For Khairan on a computer, see
[Privacy](guide/privacy.md).

## In short

- Your notes, your meetings and your recordings stay on your phone. We receive nothing: there is no account,
  no Khairan server, no advertising and no audience measurement.
- The sound of a meeting never leaves your phone. The phone writes its text, then erases the sound, unless
  you choose to keep it.
- Text leaves your phone only when you decide it: you share it, you link your computer, or you ask the AI of
  that computer for a summary or an answer.
- What you mark as confidential never leaves your phone, unless you share it yourself.

## What stays on your phone

- **Your notes, your projects, your meetings and your settings** are in the app's own folder, closed to the
  other apps. They are left out of the backups of iCloud and Google. A linked computer or an export is your
  other copy.
- **The photos of your notes** are kept as the camera made them: a photo may hold where and when it was taken. That
  goes where the photo goes: to a linked computer, into an export, or with the photo when you share it by itself. The
  PDF of a note does not hold it. On an iPhone, you can leave the place out when you choose a photo ("Options").
- **Sound.** Khairan records only when you start it, with the microphone of your phone or of your watch. The
  phone writes the text itself. It then erases the sound, unless "Keep the audio" is on in the settings.
- **Voices.** To tell who speaks, the phone compares the voices of one meeting with one another. What it
  measured is erased with the sound: it recognises nobody from one meeting to the next.
- **Your calendar**, if you let Khairan read it: the events of the next 14 days, to show your day, to remind
  you of a meeting and to name it. Khairan writes nothing in it. When you record one of these meetings, its
  title, its guests (names and email addresses) and the text of the invitation are kept with it, and go where
  it goes.
- **The meeting your computer listens to.** While the app is open, a linked computer tells it the title of that meeting,
  its project, the app of the call, since when it listens and whether it is paused: nothing of what is said there, and
  nothing of a confidential meeting. Your phone keeps it only if you put a question about that meeting.
- **A technical log**, to understand a failure. It leaves your phone only if you send it (Settings → About).
  The copy you send holds neither your notes, nor your meetings, nor their titles.

## What leaves your phone, and when

| When | What leaves | Where it goes |
|---|---|---|
| You share, copy or export something | What you chose | To the app or the person you chose |
| You link a computer | Your notes with their images and files, your projects, and the text of your finished meetings. Never a sound or a video, and nothing confidential | To your own devices, directly from one to the other, over your local network or your Tailscale network. It is encrypted on the way: no server can read it |
| You ask for a summary or put a question | The text of the meeting, the notes you took in it and your questions. When your computer is the one that listens to the meeting, only your question. The AI may also read what you let it read on your computer, such as your other meetings and your notes | To your linked computer, then to the company behind the AI you chose there, for example Anthropic for Claude Code, OpenAI for Codex or Google for Gemini CLI. If that AI is a local one, nothing leaves your computer |
| The phone needs what writes the text of your meetings | Nothing of yours. The site that gives the file sees your IP address, as any site does | To GitHub ([its policy](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)) and, on an iPhone, to Apple ([its policy](https://www.apple.com/legal/privacy/)) for the model of your language |

Once on your computer, your notes and your meetings follow the settings of Khairan on that computer: its backups,
its AI, and the folder or the online storage that you may have chosen there. See [Privacy](guide/privacy.md) and
[Sync your devices](guide/sync.md).

We sell nothing and pass nothing on: we have nothing.

## Your consent for AI

Before the first summary or the first question, Khairan tells you which AI will read, what it will read, and which
company receives it, then asks for your consent. Until you give it, your phone and your watch ask nothing of that AI.
Khairan asks you again when another AI may read, for example once you have chosen another one on your computer.

If you set up an AI of your own on the computer, Khairan cannot always name it or its company, and says so. For a
local AI, it asks you nothing: what it reads stays on your computer.

You can withdraw it in Settings → Privacy → "Withdraw my consent for AI". The questions still waiting for their
answer are given up, and so are the summaries that no computer has started. Khairan will ask you again next time.

A company that already received a text keeps it under its own terms: it is the one to ask for its deletion.

## Your watch

The watch talks only to your phone, when it is near, and nothing goes through a server. It shows what you choose
in Settings → Watch: your next meetings, your last summary, your actions, your latest questions. What it records goes
to the phone, then is erased from the watch. Neither the title nor the text of what is confidential goes to it.

With an Apple Watch, the iPhone leaves the system what the watch face shows, to be handed over when the two meet:
the title and the hours of your next meeting, and the recording in progress.

## What Khairan asks access to

| Access | What for |
|---|---|
| Microphone | To record a meeting when you start it, and for the video you add to a note |
| Calendar | To show your meetings and remind you of them, without changing anything |
| Camera | To take the photo of a note, and to read the code that your computer shows |
| Local network (iPhone, and Android 17 or later) | To reach your computers |
| Notifications | For the recording in progress, the reminders, and the summaries and answers you asked for. They are made on your phone, not by a server |
| Adding to your photos (iPhone) | To save the image you ask it to save. Khairan does not see the others |
| Face or fingerprint (Android) | To lock Khairan, if you ask for it. The system checks them and only says yes or no |
| Microphone and notifications of the watch | To record from your wrist, and to tell you there |

You can refuse any of them: only what needs it does not work.

## How long it is kept, and how to erase it

- Your notes and your meetings are kept until you delete them. They then spend 30 days in the trash, which you can
  empty before.
- The earlier versions of a note are kept 90 days at most. You can erase them before.
- What you delete is deleted on your linked devices too, when they next talk to one another. If it is a lot at once, they
  ask you first.
- Uninstalling Khairan erases all that it kept on your phone. An iPhone may keep a random number that Khairan uses
  to recognise it and that says nothing about you.
- What your other devices have already received stays there when you unlink your phone or uninstall the app. Delete
  it there too if you no longer want it.

We hold none of it, so there is nothing we could show you, correct or erase.

## How it is protected

- You can lock Khairan with your face, your fingerprint or the phone's code: Settings → Privacy.
- The widgets, the notifications and the watch never show the title or the text of what is confidential.
- Your linked devices recognise one another by their keys, and what they exchange is encrypted (TLS 1.3).
- The code of Khairan is public: anyone can check what this page says. The details are in
  [`SECURITY.md`](../SECURITY.md#the-phone-app).

## The people you record

Before each recording, Khairan reminds you to tell the people present and to ask for their agreement, unless you turned
this reminder off. The law may require it, depending on your country and your workplace. What you record, and what you do
with it, is your responsibility.

## What the App Store and Google Play tell us

Apple and Google tell the makers of an app how many times it was installed. They also give them figures on its use
and its crashes, from the people who agreed to share their diagnostics in the settings of their phone. These figures
come from Apple and Google: Khairan has no code for that. On Android, Khairan also turns off the usage statistics
that the system component showing its pages (WebView) would send to Google. When it starts, that component still asks
the phone's Google services for its own fonts, as in every app whose pages it shows: an app cannot turn that off, and
nothing you write is in that request.

## Changes to this page

This page changes with the app. All its versions are public:
[history](https://github.com/khairan-app/khairan/commits/main/docs/privacy-policy.md).

## Write to us

For any question about your data: **contact@khairan.app**. We use your address and your message only to answer you,
and erase them if you ask. In Europe, you may also turn to the data protection authority of your country.
