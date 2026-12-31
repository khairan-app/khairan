*English below.*

## Français

**Des corrections, dont deux pour installer Khairan sous Windows et son IA locale.** Khairan pour Windows 11 reste en bêta : [comment l'installer](https://github.com/khairan-app/khairan/blob/v2.1.1/docs/guide/installation.fr.md#windows-bêta), ce que Windows affiche alors, et ce qui manque encore.

- **Windows** : la commande d'installation marche partout où Khairan marche. Dans une fenêtre PowerShell réglée en UTF-8, elle refusait à tort la signature de Khairan. Sur un PC Windows 11 à processeur ARM, elle refusait d'installer, alors que Khairan y fonctionne, plus lentement.
- **IA locale** (Mac, Linux et Windows) : si la connexion se fige ou se coupe un moment pendant le téléchargement d'un modèle, il reprend de lui-même là où il en était. Il pouvait rester bloqué, sans fin et sans rien dire. Après une coupure plus longue, Khairan vous le dit, et « Télécharger » reprend au même endroit.
- **Réunions Teams** (Mac, Linux et Windows) : une réunion appelée « Réunion | Budget » ou « Budget | Teams » garde son nom entier. Quand il se perdait, un mot de vos **Réunions exclues** (Réglages → Confidentialité) qui s'y trouvait ne la rendait pas confidentielle.
- **Khairan en anglais** (Mac, Linux et Windows) : dans « Aujourd'hui », les heures comme « 09:30 AM » tiennent sur une ligne. Le script d'installation parle anglais jusqu'au bout.

**Claude Code sous Windows** : installez aussi [Git pour Windows](https://git-scm.com/download/win). Dans cette version, Claude Code refuse de démarrer sans lui quand Khairan l'appelle ; la prochaine s'en passera.

**Sur un PC neuf**, si l'écoute démarre dans les premières secondes, Khairan peut dire que le modèle de transcription est indisponible (`invalid peer certificate`). Laissez-le ouvert une minute, quittez-le depuis son icône, près de l'heure, puis rouvrez-le. La prochaine version n'aura plus ce défaut.

Vous avez déjà Khairan ? Réglages → Mises à jour → « Installer », puis redémarrez Khairan.

[Le guide](https://github.com/khairan-app/khairan/blob/v2.1.1/README.fr.md) · [Ce qu'a apporté la 2.1.0](https://github.com/khairan-app/khairan/releases/tag/v2.1.0) · [Toutes les modifications](https://github.com/khairan-app/khairan/compare/v2.1.0...v2.1.1)

## English

**Fixes, two of them for installing Khairan on Windows and its local AI.** Khairan for Windows 11 is still in beta: [how to install it](https://github.com/khairan-app/khairan/blob/v2.1.1/docs/guide/installation.md#windows-beta), what Windows shows then, and what is not there yet.

- **Windows**: the install command works wherever Khairan does. In a PowerShell window set to UTF-8, it wrongly refused Khairan's signature. On a Windows 11 PC with an ARM processor, it refused to install, although Khairan runs there, more slowly.
- **Local AI** (Mac, Linux and Windows): when the connection freezes or drops for a moment while a model downloads, the download goes on by itself from where it was. It could stay stuck for ever, without a word. After a longer cut, Khairan tells you, and "Download" goes on from the same place.
- **Teams meetings** (Mac, Linux and Windows): a meeting called "Meeting | Budget" or "Budget | Teams" keeps its whole name. When the name was lost, a word of your **Excluded meetings** (Settings → Privacy) that it held did not make the meeting confidential.
- **Khairan in English** (Mac, Linux and Windows): on "Today", hours such as "09:30 AM" keep to one line. The install script speaks English to the end.

**Claude Code on Windows**: also install [Git for Windows](https://git-scm.com/download/win). In this version, Claude Code refuses to start without it when Khairan calls it; the next one will do without.

**On a new PC**, when listening starts within the first seconds, Khairan may say that the transcription model is unavailable (`invalid peer certificate`). Leave it open for a minute, quit it from its icon, by the clock, then open it again. The next version will no longer have this defect.

Already have Khairan? Settings → Updates → "Install", then restart Khairan.

[The guide](https://github.com/khairan-app/khairan/blob/v2.1.1/README.md) · [What 2.1.0 brought](https://github.com/khairan-app/khairan/releases/tag/v2.1.0) · [All changes](https://github.com/khairan-app/khairan/compare/v2.1.0...v2.1.1)
