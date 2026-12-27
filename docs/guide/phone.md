*[← README](../../README.md) · [Français](phone.fr.md)*

# Khairan on your phone and your watch

The Android app is in beta: [join the test](https://khairan.app/en/beta/) to install it from Google Play.
The iPhone app is in development: it is not on the App Store yet. This page says what they do.

The app is free, with no account. It works alone, or linked to your computer.

## What you need

- **An iPhone** with iOS 26 or later, or **an Android phone** with Android 10 or later. Android shows the
  app with a component that Google Play keeps up to date, “Android System WebView” or Chrome: if yours is
  too old, Khairan says so and opens its page in Google Play.
- **To record a meeting**: a phone able to write its text itself, since the sound never leaves it. On
  Android, it needs at least 4 GB of memory. A phone that is not able to says so before recording, and
  everything else works.
- **On the wrist**, if you want it: an Apple Watch with watchOS 26 or later, or a watch with Wear OS 5 or
  later.

## Alone, or linked to your computer

| | Phone alone | Linked to a computer |
|---|---|---|
| Write, file and find your notes | Yes | Yes, the same notes as on the computer |
| Record a meeting and write its text | Yes | Yes |
| Read the meetings of the computer | No | Yes |
| Get a summary, with its decisions and actions | No | Yes |
| Ask the AI a question | No | Yes |

The phone holds no AI to write a summary or an answer: the one you chose on your computer does it, when you
ask. To link them: [Linking a phone](sync.md#linking-a-phone).

## Recording a meeting

1. Tap the microphone, in the middle of the bar at the bottom. Choose a meeting of the day, or name another
   one. You can choose its project, and make it confidential.
2. Tell the people present, and ask for their agreement.
3. Tap "Start recording". Nothing is recorded before that.

Put the phone on the table: it hears everybody better there. The recording goes on when the screen locks and
when you open another app. "Mark", "Pause" and "Stop" stay at hand: in the Dynamic Island and on the lock
screen of an iPhone, in a notification on Android.

During the meeting:

- "Live" shows the text, a few seconds after the words;
- "Notes" keeps what you type, at its place in the meeting;
- "Ask" puts a question to the AI of your computer ([below](#summaries-and-questions));
- "Mark" keeps a moment to find again;
- "Aside": what is said during an aside is never read by an AI and goes to no other device.

**Khairan records what the phone's microphone hears.** It records neither a call made with that phone, nor a
video call open in another app. When a call or another app takes the microphone, the recording pauses and a
notification says so. It only goes on when you tap "Resume".

**The phone writes the text itself**, without a network. It downloads what it needs once, over Wi-Fi only
unless you decide otherwise (Settings → Transcription): about 530 MB on Android; on an iPhone, the model of your
language, provided by Apple, and about 40 MB to tell voices apart. You can record before that: the text comes
later. On Android the language is recognized by itself; on an iPhone, choose it before you start.

**The sound is deleted as soon as the text is written**, unless "Keep the audio" is on. If there is no room
left, if the battery runs out or if the phone closes Khairan, everything before that is kept.

## Reading a meeting

"Meetings" gathers those of all your linked devices: summary, decisions, actions, notes and transcript. Touch
and hold a sentence to copy or correct it; tap the name of a speaker to change it. Khairan heard two voices
where there is one person? Give them the same name: they become one at the top of the transcript, where you
choose whose sentences to read. "Actions" lists what is left to do: tick or correct an action there. A
triangle marks the overdue ones, in the app and in the "To do" widget.

No meeting yet? "See an example meeting", in "Today", opens a made-up one.

## Summaries and questions

With a computer linked, a meeting without a summary offers "Generate as soon as possible". To ask a question,
tap "Ask a question…" on the page of a meeting, or "Ask" while you record.

**The first time**, Khairan tells you which AI is going to read, what it will read and which company receives
it, then asks for your agreement. It asks again if another AI may read. To take it back: Settings → Privacy →
"Withdraw my consent for AI".

If the computer is off or out of reach, your request waits for its return. A notification tells you when the
answer or the summary is there. With the app closed it may be late: the phone decides when Khairan may look.

**While your computer listens to a meeting**, "Today" shows its title, the app of the call and since when it
listens, never what is said there. Tap it to ask a question: your computer answers with what it has heard, and
your questions join the meeting when it reaches the phone.

A confidential meeting has neither a summary nor an answer on the phone: nothing of it leaves. If your computer
listens to one, it says nothing of it to the phone.

## Widgets and shortcuts

- **iPhone**: "Next meeting", "New note" and "To do" on the home screen; "Next meeting", "New note" and "Record
  a meeting" on the lock screen.
- **Android**: "Next meeting", "Today", "To do", "Write a note…", "Notes" and "To do, in one figure".
- Siri, Control Center and the Quick Settings: [Before and during a
  meeting](meetings.md#before-and-during-a-meeting).

An action can be ticked in "To do" without opening Khairan. No widget starts a recording: it opens the page
where you start it. Of a confidential meeting they only show the time; of a confidential note, nothing.

## On a watch

The watch shows your next meeting, your actions to tick and the main points of the last summary.

- **While the phone records**, it marks a moment, pauses and stops. With a computer linked, it also puts a
  question: one of the two it offers, or yours, dictated, which only leaves when you tap "Send". Agree on the
  phone first, by putting a first question there.
- **Without the phone**, it records a meeting or a note with its own microphone. The sound goes to the phone
  as soon as it is beside the watch, and nowhere else, then is deleted from the watch. The phone writes its
  text.

The watch and the phone speak directly to each other, without a server. Nothing confidential ever goes to the
watch: record those meetings with the phone. Settings → Watch chooses what it shows and whether it may use its
microphone.

## Your data

- With no computer linked, **your notes and your meetings are only on your phone**: they are in no online
  backup. To keep a copy of them: [Exporting from a phone](notes.md#exporting-from-a-phone).
- To bring notes in: [Importing on a phone](notes.md#on-a-phone), [sharing from another
  app](notes.md#sharing-from-another-app-to-a-phone).
- To have the app ask for your face, your fingerprint or your code when it opens: [Privacy](privacy.md).
- What the app keeps, sends and asks access to: [privacy policy](../privacy-policy.md).

## If something goes wrong

- **"Khairan could not open"**: nothing was deleted. The screen says why; tap "Try again".
- **A meeting has no text**: its page says why. As long as the text is not written, the sound is kept on the
  phone, and "Try again" starts over.
- **Nothing comes from the computer**: check that it is on, that Khairan is open there, and that the phone is on
  the same Wi-Fi or on Tailscale. Then Settings → Sync → "Sync now".
- **Khairan does not come back to where you were**: a phone short of memory closes the apps it no longer shows.
  For an hour, Khairan opens again on the same page, at the same line; after that, on "Today". What you wrote is
  kept in both cases.
- **Anything else**: Settings → About → "Send the technical log". It contains neither your notes nor your
  meetings.
