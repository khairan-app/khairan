*[← README](../../README.md) · [Français](sync.fr.md)*

# Sync your devices

Khairan works without syncing anything. If you use it on several computers, Settings → Sync lets them
share your notes, your projects and your meetings. There are three ways, all off at first, and you can
turn on several:

- **directly between your devices**, over Wi-Fi or Tailscale;
- **through your online storage** (iCloud Drive, Google Drive, OneDrive, Dropbox or Nextcloud), with
  encrypted files;
- **through a folder or a git repository**: your notes are Markdown files there, which you can open in
  another app ([Syncing with a folder](notes.md#syncing-with-a-folder)). It is the only way that
  encrypts nothing, and it carries notes only.

Nothing goes through a Khairan server: there is none. There is no account to create either.

The rest of this page is about the first two ways, which link your devices together.

## What is exchanged

- Your notes outside meetings, with their tags, folders and attached files.
- Your projects, with their context and documents.
- Your meetings, once finished: transcript, corrections, notepad, summary, decisions, actions,
  extracts, names of the speakers.
- What you delete or move to the trash.

**Never leave**:

- **audio**, kept or not, nor the sound and video files attached to a note;
- **what is confidential**: a confidential note, meeting or project. If you make confidential a note
  that your other devices already have, they are told so and it becomes confidential there too, and
  nothing else leaves;
- asides and the private lines of a meeting's notepad;
- a meeting under way, or only planned, until it is finished. Of the one your computer listens to,
  [a linked phone](phone.md) shows the title, the project, the app of the call and since when, never what
  is said.

These also stay on the computer they are on: your settings, your note templates, your summary formats,
the earlier versions of a summary and its translations.

All your linked devices share one note of the day. Lines added on two devices that could not reach each
other are put together. When both devices wrote freely in it, one text stays and the other is kept in a
"… (conflict <date>)" note. As for any note, nothing is exchanged of a confidential one.

The text of a note may arrive before its images and files. Their place in it then says "not here yet",
and they show there as soon as they have come.

What arrives starts nothing: no AI call, no notification, no export.

## Linking two computers

1. On the first computer, in Settings → Sync, turn on "Directly between your devices", then "Link
   another device". A code appears. It is good for 10 minutes, once.
2. Copy it and send it to the other computer, in a message to yourself for example. Keep it to
   yourself: it gives access to your notes and meetings.
3. On the other computer, choose "Link this computer to another one", paste the code, then "Link".

The notes, projects and meetings of the two computers are put together, and nothing is erased. Two
projects with the same name become one, and if their contexts differ, one of the two is kept as a
document of the project. You can keep using Khairan meanwhile.

To link a third computer, ask either of the two for a code.

## Linking a phone

The Android app is in beta, the iPhone one in development: [Khairan on your phone and your
watch](phone.md) says what they do and how to install the beta.

1. On the computer, in Settings → Sync, turn on "Directly between your devices", then "Link another
   device". A QR code appears, with the same code as text. It is good for 10 minutes, once.
2. On the phone, open Khairan and tap "Link to a computer". This button is also in Settings → Sync.
3. Scan the QR code. If it is not read, copy the code on the computer, send it to the phone and tap
   "Paste a code".

The phone and the computer have to be on the same Wi-Fi, or linked by Tailscale: the phone does not go
through your online storage. It syncs while Khairan is open on it.

## Directly between your devices

Both computers have to be on, with Khairan open, and on the same network. When you are elsewhere,
[Tailscale](https://tailscale.com) links them if it is installed on both; Khairan uses it and changes
nothing in it.

What you change reaches the other device within seconds. A device that is off, or on another network,
shows as "Out of reach" and catches up when it is back.

Exchanges are encrypted from one device to the other, and each checks that the other is one of yours.
macOS asks once whether Khairan may access the local network: without your agreement, the two computers
do not see each other.

The firewall of Windows also asks whether to allow Khairan, when you turn on "Directly between your
devices". Without your agreement, your other devices do not find this computer, and a phone cannot link
to it. To change your mind: Windows Security → Firewall & network protection → Allow an app through
firewall, then "Change settings", and tick "Private" and "Public" for Khairan. Windows wants an
administrator account for that.

## Through your online storage

"Choose…" offers the online storage found on this computer, or any folder you like. Khairan creates a
"Khairan" folder there, and only puts encrypted files in it. Choose the same folder on each of your
computers, linked with a code as above.

This way also works while the other computer is off. Changes arrive at the pace of your online service,
usually within a minute or two.

- **Your service cannot read these files**: the key stays on your devices. It sees how many there are,
  their size and their date.
- **This is not a backup.** If you lose all your linked devices, the key is lost and these files can no
  longer be read.
- "Stop" no longer uses that storage, and leaves the files already written there.

## The same Markdown folder on two computers

If your notes are also in a folder of Markdown files, an Obsidian vault for example, your online
service or git may bring that folder to both of your computers. Once they are linked, **only one keeps
it up to date**: the one that has for the longest time. Otherwise each change would come there twice.
On the other one, Settings → Sync says "“Office computer” already keeps this folder up to date", and
your notes stay in sync there.

- **"Keep it up to date here"** has this computer take over, and the other one stops as soon as it
  hears of it. What you wrote in the files meanwhile joins your notes, or is kept next to them. A file
  you renamed renames its note, unless that one changed too; a file you moved goes back to where its
  note is.
- **"Keep both up to date"** is for two separate folders, with no online service or git repository
  between them.
- If no computer keeps that folder up to date any more, Khairan says so in the list of notes and waits
  for your choice: nothing resumes by itself.

When it starts, and when the computer wakes up, Khairan checks with your other computers before it
touches these folders, for 30 seconds at most. The computer that takes over also leaves a small file in
the hidden folder `.khairan`, so that the other one knows even when it is out of reach: leave it there.

## When two devices change the same thing

The latest change wins, one thing at a time: the title changed on one and the tag added on the other
are both kept.

A text written on both sides is never lost. One of the two stays in place, the other is kept next to
it: a note "… (conflict <date>)", a document "Context replaced on …" in the project, one more line in
the meeting's notepad. Two transcripts of the same meeting are put together into one.

The history of a note also keeps the text that another device replaced, with the words "Before syncing
with another device".

## What you delete

A note or a meeting moved to the trash on one device goes to the trash on the others too, for 30 days.
What is permanently deleted is deleted everywhere.

If many things disappear at once on another device (more than 20 notes or meetings, and more than a
fifth of them), or when two computers meet for the first time, nothing is deleted here unless you say
so. Settings → Sync tells you what is gone there ("Show the list") and leaves you the choice: "Delete
here too", or "Keep everything", which also puts everything back on your other devices.

The time transcripts are kept only applies on the computer where you set it.

## Removing a device, or stopping

"Remove", next to a device, takes it out of the group: what it already has stays there, and it receives
nothing more. If it is lost or no longer yours, also take away its access to your online storage, in the
settings of that service: it still has the key of the files there.

"Stop syncing" takes this computer out of the group. The data stays here and on the others.

## Different versions of Khairan

Your devices do not need the same version: from 2.0.0 on, every version exchanges with every other
one. When one knows something more, the other leaves it aside without erasing anything, and receives it
once updated. Settings → Sync says so under the device concerned, and which of the two to update.

## Backups and copies

After an older backup is put back, Khairan notices, catches up on what is missing with the other devices
and asks you before deleting anything.

If you copy Khairan's data folder to another computer, syncing stops there so that the two are not mixed
up: link it as a new computer.
