## Français

*English below.*

**Khairan est le nouveau nom de Sténo.** Que faire dépend de la version que vous avez.

**Vous avez Sténo 1.2.1** : mettez à jour depuis Réglages → Mises à jour. Sur Mac, macOS redemande ses autorisations (micro, son du système, calendrier), et **pourra les redemander encore une fois à la mise à jour suivante**. Pour éviter cette seconde fois, ne passez pas par Réglages → Mises à jour : quittez Sténo et installez Khairan avec le `.dmg` ou la commande ci-dessous.

**Vous avez une version plus ancienne** : elle ne sait pas installer la 2.0.0 toute seule. Quittez Sténo et installez Khairan avec le `.dmg` (Mac) ou la commande ci-dessous (Mac et Linux). Sur Mac, macOS redemande ses autorisations (micro, son du système, calendrier), une seule fois.

**La commande**, à lancer dans un terminal (Mac Apple Silicon, Debian / Ubuntu amd64) :
`curl -fsSL https://khairan.app/install -o install.sh && sh install.sh`

Dans les deux cas, vos réunions, notes et réglages sont conservés. Installé depuis les sources (`make install`) ? Quelle que soit votre version, mettez à jour directement vers la 2.0.0 ; sur Mac, macOS redemande ses autorisations.

### Ce qui change dans vos habitudes

- **Le passage est sans retour** : à son premier lancement, Khairan sauvegarde vos données puis les convertit, et Sténo ne les trouve plus. Sur Mac, Khairan propose de mettre l'ancienne app à la corbeille.
- **Votre agent lisait vos réunions avec Sténo ?** Après une installation par le `.dmg`, ouvrez Réglages → Agent IA et cliquez sur « Mettre à jour », sous « Khairan dans votre agent » : l'ancienne commande `steno` ne trouve plus vos données.
- **Votre mot d'appel reste le même** : dites toujours « OK Sténo », ou écrivez « Khairan » dans Réglages → Voix.
- **Une note ou une réunion supprimée reste 30 jours dans la corbeille.** Pour l'effacer tout de suite, ouvrez la corbeille et choisissez « Supprimer définitivement ».
- **Sur l'accueil, ce que vous écrivez s'ajoute à la note du jour.** Choisissez « Nouvelle note » pour créer une note à part, comme avant.
- **Les réglages s'enregistrent tout seuls.** Les plus rares sont repliés sous « Avancé » ; le champ du haut les trouve tous.

### Nouveautés

**Plusieurs ordinateurs**

- Retrouvez vos notes, vos projets et vos réunions terminées sur tous vos ordinateurs, en direct (Wi-Fi ou Tailscale) ou par votre espace en ligne (iCloud Drive, Google Drive, OneDrive, Dropbox, Nextcloud). À activer dans Réglages → Synchronisation.
- Les échanges sont chiffrés, sans compte ni serveur de Khairan. L'audio et ce qui est confidentiel ne partent jamais.
- L'app pour téléphone Android est en bêta : [essayez-la](https://khairan.app/beta/). Celle pour iPhone n'est pas encore publiée.

**Notes**

- Des dossiers, des notes épinglées, un tri, et plusieurs notes déplacées ou supprimées à la fois.
- L'historique de chaque note, pour comparer et restaurer une version précédente.
- Des images, des fichiers joints, des tableaux et des modèles de note.
- Un dossier Markdown ou un coffre Obsidian synchronisé avec vos notes, ou importé une fois.
- La capture rapide, pour écrire une note depuis n'importe quelle app (⌃⌥C sur Mac, Ctrl+Alt+C sous Linux), et la dictée, en maintenant ⌃⌥D (Ctrl+Alt+D).
- L'IA à la demande : reformuler, corriger, raccourcir, traduire. Rien n'est écrit sans votre accord, et seule l'IA locale peut lire une note confidentielle.
- Une note se copie mise en forme, s'imprime ou s'enregistre en PDF.

**Réunions et projets**

- La page d'une réunion commence par le compte rendu. Vous pouvez le traduire, l'enregistrer en fichier Word, et corriger ses actions et ses décisions.
- La transcription se traduit aussi, sous-titres compris.
- Préparez les points à aborder avant la réunion : le compte rendu dit lesquels l'ont été.
- Khairan peut retenir la voix des personnes, avec leur accord, pour proposer leur nom aux réunions suivantes. C'est désactivé au départ (Réglages → Confidentialité), et ces voix ne quittent pas votre ordinateur.
- Khairan vous prévient quand l'appel est terminé alors que l'écoute continue.
- Un projet s'ouvre sur une vue d'ensemble, avec cinq onglets au lieu de neuf.

**Recherche**

- ⌘K (Ctrl+K sous Linux) trouve aussi les notes. La recherche trouve une réunion par son titre, et liste vos questions passées à l'IA avec leurs réponses.

**Linux**

- À la fin d'une réunion, une même personne n'est presque plus comptée plusieurs fois.
- Une nouvelle installation télécharge à nouveau les modèles de transcription, que la 1.2.1 refuse depuis le 24 décembre.

### À savoir : l'audio conservé et les apartés

Si vous conservez l'audio de vos réunions, des mots dits en aparté ont pu y rester quand Khairan ne les avait pas transcrits. C'est corrigé : votre micro y est maintenant muet pendant tout l'aparté. Les enregistrements déjà faits ne changent pas ; « Supprimer l'audio », sur la page d'une réunion, efface le sien.

[Le guide](https://github.com/khairan-app/khairan/blob/v2.0.0/README.fr.md) · [Toutes les modifications](https://github.com/khairan-app/khairan/compare/v1.2.1...v2.0.0) · Merci à @sapeyasapeya-create pour sa première contribution.

## English

**Khairan is Sténo's new name.** What to do depends on the version you have.

**You have Sténo 1.2.1**: update from Settings → Updates. On a Mac, macOS asks for its permissions again (microphone, system audio, calendar), and **may ask once more at the next update**. To avoid that second time, do not use Settings → Updates: quit Sténo and install Khairan with the `.dmg` or the command below.

**You have an older version**: it cannot install 2.0.0 by itself. Quit Sténo and install Khairan with the `.dmg` (Mac) or the command below (Mac and Linux). On a Mac, macOS asks for its permissions again (microphone, system audio, calendar), only once.

**The command**, to run in a terminal (Apple Silicon Mac, Debian / Ubuntu amd64):
`curl -fsSL https://khairan.app/install -o install.sh && sh install.sh`

In both cases, your meetings, notes and settings are kept. Built from source (`make install`)? Whatever your version, update straight to 2.0.0; on a Mac, macOS asks for its permissions again.

### What changes in daily use

- **There is no way back to Sténo**: at its first start, Khairan backs up your data, then converts it, and Sténo no longer finds it. On a Mac, Khairan offers to move the old app to the Trash.
- **Did your agent read your meetings with Sténo?** After installing with the `.dmg`, open Settings → AI agent and click "Update", under "Khairan in your agent": the former `steno` command no longer finds your data.
- **Your wake word stays the same**: keep saying "Hey Sténo", or type "Khairan" in Settings → Voice.
- **A deleted note or meeting stays in the trash for 30 days.** To erase it at once, open the trash and choose "Delete permanently".
- **On the home screen, what you write goes into today's note.** Choose "New note" to start a separate one, as before.
- **Settings save themselves.** The rarely used ones are folded under "Advanced"; the field at the top finds them all.

### What's new

**Several computers**

- Find your notes, projects and finished meetings on all your computers, directly (Wi-Fi or Tailscale) or through your online storage (iCloud Drive, Google Drive, OneDrive, Dropbox, Nextcloud). Turn it on in Settings → Sync.
- Exchanges are encrypted, with no account and no Khairan server. Audio and anything confidential never leave.
- The Android phone app is in beta: [try it](https://khairan.app/en/beta/). The iPhone app is not out yet.

**Notes**

- Folders, pinned notes, sorting, and several notes moved or deleted at once.
- The history of each note, to compare and restore an earlier version.
- Images, attached files, tables and note templates.
- A Markdown folder or an Obsidian vault kept in sync with your notes, or imported once.
- Quick capture, to write a note from any app (⌃⌥C on a Mac, Ctrl+Alt+C on Linux), and dictation, by holding ⌃⌥D (Ctrl+Alt+D).
- AI on request: rewrite, correct, shorten, translate. Nothing is written without your agreement, and only the local AI can read a confidential note.
- A note can be copied with its formatting, printed or saved as a PDF.

**Meetings and projects**

- A meeting's page starts with the summary. You can translate it, save it as a Word file, and correct its actions and decisions.
- The transcript can be translated too, subtitles included.
- Prepare the points to raise before a meeting: the summary says which ones were covered.
- Khairan can remember people's voices, with their agreement, to suggest their names in later meetings. This is off at first (Settings → Privacy), and these voices never leave your computer.
- Khairan tells you when the call has ended while it is still listening.
- A project opens on an overview, with five tabs instead of nine.

**Search**

- ⌘K (Ctrl+K on Linux) finds notes too. Search finds a meeting by its title, and lists your past questions to the AI with their answers.

**Linux**

- At the end of a meeting, one person is hardly ever counted as several any more.
- A new installation can download the speech models again, which 1.2.1 has refused since 24 December.

### Good to know: kept audio and asides

If you keep the audio of your meetings, words said during an aside may have stayed in it when Khairan had not transcribed them. This is fixed: your microphone is now silent in it for the whole aside. Recordings already made do not change; "Delete the audio", on a meeting's page, erases that meeting's.

[The guide](https://github.com/khairan-app/khairan/blob/v2.0.0/README.md) · [All the changes](https://github.com/khairan-app/khairan/compare/v1.2.1...v2.0.0) · Thanks to @sapeyasapeya-create for a first contribution.
