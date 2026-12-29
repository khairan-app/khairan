*English below.*

## Français

**Khairan arrive sous Windows 11, en bêta.** Sur Mac, votre voix ne semble plus lointaine aux autres pendant un appel, et vous pouvez dicter dans l'app au premier plan. Sous Linux, presque rien ne change (plus bas).

### Windows (bêta)

Vos notes, vos réunions et les recherches de votre agent, comme sur Mac et Linux. Cette version est plus récente que les deux autres et a tourné sur bien moins d'ordinateurs : dites-nous ce qui ne va pas dans [les tickets](https://github.com/khairan-app/khairan/issues) ou à contact@khairan.app.

**Pour l'installer** (Windows 11, processeur Intel ou AMD 64 bits), téléchargez `Khairan-2.1.0-windows-x64-setup.exe` ci-dessous ou sur [khairan.app](https://khairan.app), puis ouvrez-le. Khairan n'a pas de certificat payant pour Windows, qui vous prévient donc :

- votre navigateur peut demander s'il faut conserver le fichier : conservez-le ;
- Windows affiche « Windows a protégé votre ordinateur » : cliquez sur **Informations complémentaires**, puis sur **Exécuter quand même** ;
- si le **Contrôle intelligent des applications** de Windows est activé, il refuse Khairan.

Ou, dans PowerShell, laissez le script vérifier la signature de l'installateur avant de l'ouvrir. Windows n'affiche alors pas ce message :

```powershell
irm https://github.com/khairan-app/khairan/releases/latest/download/install.ps1 -OutFile install.ps1; powershell -ExecutionPolicy Bypass -File install.ps1
```

**Bon à savoir :**

- Les recherches et les comptes rendus passent par Claude Code : Khairan n'utilise pas encore Codex sous Windows. Pour les comptes rendus seuls, une IA locale peut suffire.
- Pendant un appel dans l'app Teams, Khairan transcrit tout ce que joue la même sortie audio, notifications et musique comprises, et votre agent lit ce texte. Avec un casque choisi dans Teams, les autres sons restent sur les haut-parleurs, hors de la transcription ; choisissez alors son micro dans Khairan aussi (Réglages → Audio & transcription).
- Il manque encore votre calendrier, et [quelques autres choses](https://github.com/khairan-app/khairan/blob/v2.1.0/docs/guide/installation.fr.md#windows-bêta).

### Mac et Linux

- **Mac** : pendant que Khairan écoutait, votre voix pouvait sembler très lointaine aux autres si votre app d'appel utilisait le micro du Mac. C'est corrigé : Khairan ne change plus rien au micro que reçoivent les autres apps. Sur haut-parleurs, il retire lui-même la voix des autres de ce qu'il écrit sous « Moi ».
- **Mac** : « Dicter ici » écrit ce que vous dictez là où est votre curseur : un courriel, une messagerie, un document. Choisissez son raccourci dans Réglages → Audio & transcription, maintenez-le, parlez, relâchez. La transcription se fait sur votre Mac, et rien n'est tapé dans un champ de mot de passe. macOS demande l'autorisation Accessibilité. [Le détail](https://github.com/khairan-app/khairan/blob/v2.1.0/docs/guide/notes.fr.md#dicter-là-où-est-le-curseur)
- **Mac** : la commande `khairan`, que votre agent utilise, suit désormais la version de l'app, même mise à jour par le `.dmg` ou par Homebrew.
- **Mac** : si vous êtes passé de Sténo 1.2.1 à Khairan 2.0.0 par Réglages → Mises à jour, macOS peut redemander ses autorisations (micro, son du système, calendrier) après cette mise à jour, comme annoncé avec la 2.0.0. Ce sera la dernière fois.
- **Mac et Linux** : une réunion Teams prend son propre nom. Elle pouvait s'appeler « Rejoindre la réunion », « Affichage compact de réunion », « Réunions » ou comme votre organisation.
- **Mac et Linux** : pendant une réunion, l'avertissement en rouge sur un micro débranché, ou sur une app d'appel pas encore ouverte, disparaît dès que tout remarche. Il restait jusqu'à la fin.
- **Mac et Linux** : dans une transcription, un intervenant que vous avez renommé s'affiche avec son seul nom, sans « Eux-1 » à côté. Dans une fenêtre étroite, les boutons sous une action vérifiée par votre agent tiennent de nouveau dans leur cadre.
- **Linux** : on ne lit plus la fenêtre de derrière à travers la capture rapide et le petit panneau.

### Téléphone relié

La prochaine version de l'app de téléphone montrera la réunion que votre ordinateur écoute, et vous pourrez y poser une question à son sujet. L'ordinateur n'en dit au téléphone que le titre, le projet, l'application de l'appel, depuis quand il écoute et s'il est en pause : jamais ce qui s'y dit, et rien d'une réunion confidentielle. D'ici là, rien ne change.

[Le guide](https://github.com/khairan-app/khairan/blob/v2.1.0/README.fr.md) · [Toutes les modifications](https://github.com/khairan-app/khairan/compare/v2.0.0...v2.1.0)

## English

**Khairan comes to Windows 11, in beta.** On Mac, you no longer sound far away to the others in a call, and you can dictate into the app in front. On Linux, almost nothing changes (below).

### Windows (beta)

Your notes, your meetings and your agent's searches, as on Mac and Linux. This version is younger than the other two and has run on far fewer computers: tell us what goes wrong in [the issues](https://github.com/khairan-app/khairan/issues) or at contact@khairan.app.

**To install it** (Windows 11, 64-bit Intel or AMD processor), download `Khairan-2.1.0-windows-x64-setup.exe` below or from [khairan.app](https://khairan.app), then open it. Khairan has no paid certificate for Windows, so Windows warns you:

- your browser may ask whether to keep the file: keep it;
- Windows shows "Windows protected your PC": click **More info**, then **Run anyway**;
- if Windows' **Smart App Control** is on, it refuses Khairan.

Or, in PowerShell, let the script check the installer's signature before opening it. Windows then does not show that message:

```powershell
irm https://github.com/khairan-app/khairan/releases/latest/download/install.ps1 -OutFile install.ps1; powershell -ExecutionPolicy Bypass -File install.ps1
```

**Good to know:**

- Searches and summaries go through Claude Code: Khairan does not use Codex on Windows yet. For summaries alone, a local AI can do.
- During a call in the Teams app, Khairan transcribes everything that the same audio output plays, notifications and music included, and your agent reads that text. With a headset chosen in Teams, the other sounds stay on the loudspeakers, out of the transcript; then choose its microphone in Khairan too (Settings → Audio & transcription).
- Your calendar is not there yet, nor are [a few other things](https://github.com/khairan-app/khairan/blob/v2.1.0/docs/guide/installation.md#windows-beta).

### Mac and Linux

- **Mac**: while Khairan was listening, you could sound very far away to the others if your call app used the Mac's own microphone. This is fixed: Khairan no longer changes anything in the microphone that other apps get. On loudspeakers, it takes the others' voices out of what it writes under "Me" by itself.
- **Mac**: "Dictate here" writes what you dictate where your cursor is: a mail, a chat, a document. Pick its shortcut in Settings → Audio & transcription, hold it, speak, release. The transcription is done on your Mac, and nothing is typed into a password field. macOS asks for the Accessibility permission. [More](https://github.com/khairan-app/khairan/blob/v2.1.0/docs/guide/notes.md#dictating-where-the-cursor-is)
- **Mac**: the `khairan` command, which your agent uses, now always has the app's version, also after an update by the `.dmg` or by Homebrew.
- **Mac**: if you went from Sténo 1.2.1 to Khairan 2.0.0 through Settings → Updates, macOS may ask for its permissions again (microphone, system audio, calendar) after this update, as announced with 2.0.0. It will be the last time.
- **Mac and Linux**: a Teams meeting goes by its own name. It could be called "Meeting join", "Meeting compact view", or like your organisation.
- **Mac and Linux**: during a meeting, the red warning about an unplugged microphone, or about a call app that is not open yet, goes away as soon as everything works again. It used to stay until the end.
- **Mac and Linux**: in a transcript, a speaker you renamed is shown by their name alone, without "Eux-1" beside it. In a narrow window, the buttons under an action checked by your agent fit in their frame again.
- **Linux**: the window behind is no longer read through quick capture and the small panel.

### A linked phone

The next version of the phone app will show the meeting your computer listens to, and you will be able to ask a question about it there. The computer only tells the phone its title, its project, the app of the call, since when it listens and whether it is paused: never what is said, and nothing of a confidential meeting. Until then, nothing changes.

[The guide](https://github.com/khairan-app/khairan/blob/v2.1.0/README.md) · [All changes](https://github.com/khairan-app/khairan/compare/v2.0.0...v2.1.0)
