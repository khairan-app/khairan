*[← README](../../README.fr.md) · [English](installation.md)*

# Installation

## Prérequis

**Partout**
- Au moins un CLI d'agent installé et connecté : `claude`, `codex`, `gemini`, `opencode`…
  Utiliser Claude ou ChatGPT dans le navigateur ou leur application ne suffit pas : voir
  [Jamais utilisé Claude Code ni Codex ?](../../README.fr.md#jamais-utilisé-claude-code-ni-codex-).
  Claude Code et Codex sont pris en charge : vérifiés de bout en bout sur une vraie installation.
  Gemini CLI, OpenCode et Grok Build sont marqués « Expérimental » dans les Réglages, et leur
  lecture seule n'est pas garantie. Antigravity est expérimental aussi, et **peut écrire des
  fichiers** sur votre ordinateur malgré les réglages de lecture seule de Khairan : Khairan vous
  prévient quand vous le choisissez ([`docs/adapters.md`](../adapters.md)).
- Environ 2 Go d'espace disque pour les modèles audio.
- IA locale facultative pour les comptes rendus : 2 à 9 Go de plus pour le modèle téléchargé,
  et 8 à 20 Go de mémoire selon le modèle. Un Mac Apple Silicon rédige un compte rendu en
  quelques minutes ; sous Linux et Windows, elle tourne sur le processeur (avec AVX2, 2013 ou plus
  récent) et prend plus de temps (`khairan doctor` donne une estimation).

**macOS** : macOS 14.2 ou plus récent. La version précompilée vise les Mac Apple Silicon ; un
Mac Intel compile depuis les sources (non testé).

**Linux** (Ubuntu 22.04+, Debian 12+) : bureau avec PipeWire (et `pipewire-pulse`, présent par
défaut sur Ubuntu et Debian récents) ou PulseAudio. Un processeur récent à 4 cœurs suffit : la
transcription tourne sur le CPU (environ dix fois plus vite que le temps réel). Le `.deb`
précompilé est pour amd64 et fonctionne sur toutes les versions citées (glibc 2.35 ou plus
récente) ; arm64 compile depuis les sources.

**Windows** (bêta) : Windows 11, sur un ordinateur à processeur Intel ou AMD (x64) ou, plus lentement,
à processeur ARM. Voir [Windows (bêta)](#windows-bêta), qui remplace les sections sur la version
précompilée.

**Version précompilée seulement** : `curl` et `ssh-keygen` (OpenSSH, pour vérifier le
téléchargement), présents sur macOS, Debian et Ubuntu ; si `ssh-keygen` manque :
`sudo apt install openssh-client`. Aucun compte GitHub n'est nécessaire.

**Compilation depuis les sources seulement** :
- macOS : les outils de développement Xcode (`xcode-select --install`, Swift 5.10+) ;
- Linux : les paquets de compilation, installés par `make deps` (`build-essential`, `meson`,
  `clang`, `libwebkit2gtk-4.1-dev`, `libpulse-dev`…). Le `meson` d'Ubuntu 22.04 est trop
  ancien (0.63 ou plus récent est nécessaire) : lancez aussi `pipx install meson` ;
- les deux : Rust stable 1.94 ou plus récent (`rustup`), Node 26.13.1 ou plus récent (pour
  compiler l'interface) et CMake (il compile llama.cpp pour l'IA locale ; `brew install cmake`
  sur macOS, dans `make deps` sous Linux).

## Version précompilée (Mac Apple Silicon, Debian / Ubuntu amd64)

Ni Rust, ni Node, ni Xcode :

- **macOS ou Linux (Debian / Ubuntu amd64) — script d'installation, recommandé** (installe aussi
  le CLI `khairan` et pré-télécharge les modèles de transcription) : le script vérifie le SHA-256
  du paquet dans le `SHA256SUMS` signé (`ssh-keygen`), conserve la signature Apple Developer ID
  sur macOS (les autorisations sont gardées d'une mise à jour à l'autre) et installe le `.deb`
  avec `apt` sous Linux.

```bash
curl -fsSL https://khairan.app/install -o install.sh && sh install.sh
```

Si `khairan.app` est refusé (certains filtres web d'entreprise le bloquent), prenez le même script
sur GitHub :

```bash
curl -fsSL https://github.com/khairan-app/khairan/releases/latest/download/install.sh -o install.sh && sh install.sh
```

`https://khairan.app/install` redirige vers ce fichier, le `install.sh` joint à la dernière version publiée.
C'est [`scripts/install.sh`](../../scripts/install.sh) tel qu'au tag signé de la version, listé dans
son `SHA256SUMS` signé : lisez-le avant de le lancer si vous le souhaitez. Une version précise :
`sh install.sh 2.0.0`.

Ce qu'il installe : sur macOS, `/Applications/Khairan.app` (`APP_DIR=…` pour changer) et le CLI
`~/.local/bin/khairan` (`BIN_DIR=…`), puis les modèles de transcription ; sur Linux, le paquet
Khairan `.deb` (app, CLI, entrée de menu), puis les modèles de transcription (environ 700 Mo, une
seule fois). Lancez ensuite Khairan, puis `khairan doctor`. Avec le `.deb` seul (`apt install`),
les modèles sont téléchargés quand ils servent pour la première fois, à la première réunion ou à la
première dictée : Khairan le signale et transcrit dès qu'ils sont prêts.
`khairan-audio --prefetch-models` les télécharge tous à l'avance.

Sur macOS, une fois Khairan.app installé, le script supprime le `Steno.app` de Sténo 1.x du même
dossier, seulement si son identifiant d'app est celui de Sténo (`app.getsteno.steno`) et que
Sténo ne tourne pas : un Sténo ouvert n'est jamais quitté (il enregistre peut-être une réunion),
le script le signale ; quittez Sténo, puis supprimez `Steno.app` ou relancez le script. Vos
données sont gardées : Khairan les lit. `~/.local/bin/steno` devient un lien vers `khairan`, pour que les agents qui lancent encore
`steno mcp` continuent de fonctionner jusqu'à ce que vous réinstalliez le skill (Réglages → Agent
IA). `make install` fait de même.

Sur macOS, `~/.local/bin/khairan` est un lien vers la commande qui est dans l'app : elle a toujours la
version de l'app, que vous mettiez Khairan à jour depuis l'app, avec ce script ou avec un nouveau
`.dmg`. Jusqu'à la 2.0.0, le script y mettait une copie, qu'un nouveau `.dmg` laissait à l'ancienne
version : Khairan la remplace par le lien quand il démarre.

Tant que `Steno.app` est encore là (dans `/Applications`, `~/Applications` ou à côté de
Khairan.app), l'écran **Aujourd'hui** de Khairan propose de le mettre à la corbeille : **Mettre
Sténo à la corbeille** (seulement sur votre clic, récupérable dans la corbeille, son ouverture à
la connexion retirée aussi), **Plus tard** (redemande au prochain lancement) ou **Ne plus
demander**. Tant que Sténo est ouvert, il n'est ni déplacé ni quitté : quittez-le d'abord, puis
cliquez sur **Vérifier à nouveau**.

**macOS, avec [Homebrew](https://brew.sh/fr/)** :

```bash
brew install --cask khairan-app/tap/khairan
```

Il installe le `.dmg` décrit plus bas, et la commande `khairan`, qui est celle de l'app. Les modèles
de transcription se téléchargent à la première réunion ; pour les avoir tout de suite :
`/Applications/Khairan.app/Contents/MacOS/khairan-audio --prefetch-models`. Si Khairan est déjà
installé dans la même version, ajoutez `--adopt` pour le confier à Homebrew sans rien y changer. Les
mises à jour proposées par Khairan marchent toujours (elles mettent aussi la commande dans
`~/.local/bin`), et `brew upgrade` les installe aussi : quittez d'abord Khairan, car Homebrew ne le
fait jamais à votre place (une réunion est peut-être en cours). La recette est dans
[`khairan-app/homebrew-tap`](https://github.com/khairan-app/homebrew-tap) ; elle prend une nouvelle
version dans la journée qui suit sa publication.

**macOS, installation manuelle — `.dmg`** : téléchargez **`Khairan-X.Y.Z-macos-arm64.dmg`** depuis
la [dernière release](https://github.com/khairan-app/khairan/releases/latest) (signé avec un
certificat Apple Developer ID et notarisé par Apple), ouvrez-le et glissez **Khairan** sur
**Applications**, comme le montre la fenêtre. Ouvrez ensuite Khairan depuis Applications, pas depuis
cette fenêtre, et éjectez l'image disque.
Le CLI `khairan` est dans l'app (`Khairan.app/Contents/MacOS/khairan`), qui s'en
sert pour le skill des agents ; pour taper `khairan` dans le Terminal, cliquez sur **Rendre
disponible** dans Réglages → Agent IA (cela crée le lien `~/.local/bin/khairan`, et vous donne la
ligne à ajouter au profil de votre shell si `~/.local/bin` n'est pas dans votre `PATH`). Les
modèles de transcription se téléchargent à la première réunion, et le `.dmg` laisse en place un
ancien `Steno.app` : Khairan propose de le mettre à la corbeille (voir plus haut).

**Depuis Sténo 1.x avec le `.dmg`** : il ne remplace pas non plus la commande de Sténo
(`~/.local/bin/steno`), qui ne trouve plus vos données. Si votre agent lisait vos réunions avec
Sténo, cliquez sur **Mettre à jour** dans Réglages → Agent IA, sous « Khairan dans votre agent ». Si
vos scripts appellent `steno`, cliquez au même endroit sur **Rendre disponible**, puis lancez
`ln -sf khairan ~/.local/bin/steno`, comme le fait le script d'installation.

Pour compiler depuis les sources (contributeurs, Mac Intel, autres systèmes Linux), suivez les
sections ci-dessous.

## Pas à pas, pour les scripts et les agents IA

Les commandes exactes, avec une vérification après chaque étape. Chaque message d'échec dit ce
qui manque et comment l'installer.

Sous Windows, les deux commandes de [Windows (bêta)](#windows-bêta) font tout.

1. **Prérequis** (version précompilée) :
   ```bash
   uname -sm                  # attendu : « Darwin arm64 » ou « Linux x86_64 »
   sw_vers -productVersion    # macOS seulement : 14.2 ou plus récent
   command -v curl ssh-keygen # les deux doivent être trouvés
   ```
   `ssh-keygen` absent (Debian / Ubuntu) : `sudo apt install openssh-client`.
2. **Installation** (sans question, sauf `sudo` sous Linux) :
   ```bash
   curl -fsSL https://khairan.app/install -o install.sh && sh install.sh
   ```
   Le succès se termine par `✅ Khairan X.Y.Z is installed`. Si la vérification de la
   signature échoue, rien n'est installé. Sous macOS, une fin par `⚠️  Khairan X.Y.Z is installed, but its
   audio component (khairan-audio) could not start` signifie que l'enregistrement ne fonctionnera pas :
   lancer `~/.local/bin/khairan doctor`.
3. **Vérification** :
   ```bash
   ~/.local/bin/khairan --version   # macOS (Linux : khairan --version)
   ~/.local/bin/khairan doctor      # ce qui manque encore (agent, autorisations, modèles…)
   ```
   Si `khairan` est introuvable sur macOS, ajoutez `~/.local/bin` au `PATH`.
4. **Premier lancement** : ouvrez Khairan (macOS : `open /Applications/Khairan.app`). L'assistant
   demande les autorisations macOS (micro, son du système) : seul l'utilisateur peut les
   accorder, dans les fenêtres affichées par macOS.

S'il n'y a pas de paquet précompilé pour la machine (Mac Intel, Linux arm64, autre
distribution), compilez depuis les sources : `git clone https://github.com/khairan-app/khairan.git khairan && cd khairan`,
puis `make deps` (Linux seulement) et `make install`. `make install` vérifie d'abord ses
prérequis et dit comment installer ceux qui manquent.

| Message | Solution |
|---|---|
| `curl: (22) … 403` pour `khairan.app` | un filtre web refuse le site : `curl -fsSL https://github.com/khairan-app/khairan/releases/latest/download/install.sh -o install.sh && sh install.sh` |
| `could not find the latest release` | jusqu'à la version 2.1.1, quand beaucoup d'ordinateurs partagent la même adresse sur Internet : `sh install.sh X.Y.Z`, avec le numéro de la [dernière version](https://github.com/khairan-app/khairan/releases/latest) |
| `ssh-keygen is needed` | `sudo apt install openssh-client`, puis relancer |
| `predates signed releases` | version publiée avant les sommes de contrôle signées : installer une version récente, ou `brew install gh` / `sudo apt install gh` |
| `verification failed` | rien n'a été installé ; réessayer plus tard, le signaler si cela persiste |
| `prebuilt packages are for Apple Silicon Macs only` / `for amd64 only` | compiler depuis les sources |
| `The Xcode developer tools are missing` | `xcode-select --install`, puis relancer |
| `Node.js … is too old` / `Node.js 26 is missing` | `brew install node@26` / `nvm install 26` |
| `Rust is missing` | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh`, nouveau terminal |
| `Missing: … Install the build packages: make deps` | `make deps` |

## macOS

```bash
git clone https://github.com/khairan-app/khairan.git khairan && cd khairan
make install     # compile le sidecar audio, l'interface et l'app, signature locale,
                 # installe /Applications/Khairan.app et la CLI ~/.local/bin/khairan,
                 # télécharge les modèles audio
open /Applications/Khairan.app
```

L'app est compilée sur votre Mac, sans compte développeur Apple : macOS ne la bloque pas
puisqu'elle n'a pas été téléchargée. Elle est signée avec un certificat local créé une fois
dans votre trousseau (« Khairan Local Signing »), pour que les autorisations macOS (micro, audio
système…) soient conservées d'une mise à jour à l'autre. À chaque installation, macOS demande
d'autoriser `codesign` à utiliser cette clé : choisissez « Autoriser », pas « Toujours
autoriser » (voir `SECURITY.md`). Pour l'installer ailleurs : `make install APP_DIR=~/Applications`.

Au premier lancement, l'assistant vous guide en trois étapes : permissions macOS (micro, audio
du système, accessibilité facultative) ou, sous Linux, vérification du son et des raccourcis ;
choix et test de l'agent (cette étape demande aussi votre nom, facultatif) ; mot d'appel et test
vocal. « Terminer » est sur la troisième. En dessous, une page facultative, **Relier Khairan à
votre code et à vos outils**, rassemble les dépôts lisibles, les connecteurs et la vérification
avec le code ; les trois sont aussi dans les Réglages. Équivalent en ligne de commande :
`khairan init`. Diagnostic à tout moment : `khairan doctor`. Sans aucun agent installé, l'étape
de l'agent propose d'en installer un, de rédiger les comptes rendus avec l'IA locale (modèle
téléchargé seulement à votre demande) ou de continuer sans IA. La page facultative n'est alors
pas proposée, ni quand l'IA locale est choisie pour tout.

## Linux (Debian, Ubuntu)

```bash
git clone https://github.com/khairan-app/khairan.git khairan && cd khairan
make deps        # paquets de compilation (une fois, demande sudo)
make install     # compile le sidecar audio, l'interface et l'app, installe dans ~/.local
                 # (app, raccourci de bureau « Khairan », CLI ~/.local/bin/khairan),
                 # télécharge les modèles audio (≈ 700 Mo)
```

Lancez « Khairan » depuis les applications. Rien n'est installé hors de votre dossier personnel
(`~/.local/lib/khairan`, `~/.local/share/applications`, `~/.local/bin`) ; les données vont dans
`~/.local/share/Khairan` et les modèles dans `~/.local/share/Khairan/models`. Il n'y a pas
d'autorisation système à accorder : le micro et le son des apps de visio passent par le serveur
son de votre session.

Paquet Debian à la place : `make deb` produit `target/release/bundle/deb/Khairan_<version>_*.deb`
(`sudo apt install ./target/release/bundle/deb/*.deb`) ; les modèles sont alors téléchargés au
premier lancement. C'est l'un ou l'autre : `make install` s'arrête quand le paquet `khairan` (ou le paquet `steno` de Sténo 1.x) est
installé (deux entrées « Khairan » dans le menu, et `~/.local/bin/khairan` masquerait la CLI du
paquet). Désinstallez d'abord le paquet (`sudo apt remove khairan` ; vos données dans
`~/.local/share/Khairan` sont conservées), ou lancez `make install FORCE=1`. Installer le paquet
avec `scripts/install.sh` supprime une version compilée auparavant.

Particularités de Linux :
- **Apps de visio** : client Teams non officiel (Teams for Linux), Slack, Zoom, Webex, Discord
  (paquets .deb, Snap ou Flatpak) ; Teams et Meet dans un navigateur via l'entrée
  « Navigateur ». Khairan capte le son de l'app de l'appel seule, pas celui des autres apps.
- **Raccourcis globaux** : ils fonctionnent sous X11, double appui compris (`Alt+Alt`). Sous Wayland (session par défaut
  d'Ubuntu), créez-les dans Paramètres › Clavier › Raccourcis personnalisés avec les commandes
  que Khairan affiche (`khairan-app --toggle`, `--aside`, `--note`, `--mark`, `--dictate`, `--new-note`, `--capture`, `--start [--title=…] [--project=<id>]`, `--stop`). Le menu de l'icône et le
  raccourci de bureau proposent aussi ces actions.
- **Barre d'état** : sous GNOME, l'icône de Khairan demande l'extension « AppIndicator »
  (installée par défaut sur Ubuntu). L'icône, blanche sur un contour sombre, se lit sur les
  barres sombres comme claires (KDE Plasma, Xfce, MATE…) ; un point rouge indique que Khairan
  écoute.
- **Titre de l'appel** : lu sur les fenêtres X11 (les apps Electron passent souvent par
  XWayland) ; sinon la réunion prend le titre du calendrier ou un titre daté.
- **Calendrier** : celui de GNOME Agenda / Evolution (comptes en ligne compris) est lu
  automatiquement. Autres calendriers, après la version 2.1.1 : dans Réglages → Son et raccourcis → Calendriers,
  ajoutez un fichier `.ics` ou l'adresse `https://` d'un agenda (par exemple l'« adresse secrète au format iCal » d'un
  agenda Google, ou un calendrier Outlook publié). Ses réunions à venir paraissent alors dans « Aujourd'hui » et
  « Réunions ». Au même endroit, chaque agenda est dit lu, illisible ou injoignable, et se retire. Khairan ne fait que
  lire : rien n'est écrit dans un agenda. Une adresse secrète reste sur cet ordinateur, dans un fichier que vous seul
  pouvez lire, et n'est plus jamais affichée. Les adresses doivent commencer par
  `https://` (ou `webcal://`) : une adresse en `http://` enverrait le lien secret en clair,
  elle est donc refusée ; une adresse `https://` qui
  redirige vers `http://` est refusée de la même façon. Khairan lit les 100 premières
  entrées de chaque liste (celle des réglages et la vôtre, ci-dessous) et laisse de côté un calendrier de plus de 64 Mo. Les adresses sont relues en
  arrière-plan : une adresse qui ne répond pas garde sa dernière copie et ne retarde pas les autres.
  Vous pouvez aussi les écrire à la main, une adresse ou un fichier `.ics` par ligne, dans
  `~/.local/share/Khairan/calendars.txt` : les réglages les montrent comme écrits à la main, et Khairan ne change jamais
  ce fichier. S'il contient une adresse secrète, `chmod 600` vous en réserve la lecture.
- **Langues** : la retranscription de fin de réunion (Canary 180M Flash sous Linux) se fait en
  français, anglais, espagnol et allemand. Dans une autre langue, choisie dans les réglages ou par
  un projet, la réunion garde la transcription du direct ; le compte rendu suit toujours la langue
  du projet.
- **Haut-parleurs** : l'annulation d'écho (WebRTC) retire la voix des participants de votre
  micro quand le son sort par des haut-parleurs ; elle se désactive d'elle-même avec un casque.
- **Anciens fichiers Word `.doc`** (documents de contexte) : il faut `antiword` ou `catdoc`. Le
  `.deb` recommande `catdoc`, qu'`apt` installe par défaut ; sinon, `sudo apt install catdoc`.
  Les `.docx`, `.odt`, PDF et tableurs fonctionnent sans rien installer.
- **Réunion en présentiel, sur un portable** : pendant qu'il écoute, et pas pendant une pause,
  Khairan demande à GNOME ou à KDE Plasma de ne pas mettre l'ordinateur en veille de lui-même ;
  l'écran peut s'éteindre. Sur les autres bureaux, Khairan ne garantit rien : désactivez-y la mise en
  veille automatique le temps de la réunion. Fermer le capot peut toujours mettre l'ordinateur en
  veille. Si le bureau refuse, Khairan écoute quand même et l'écrit dans son journal.

## Windows (bêta)

Khairan pour Windows est en **bêta** : cette version est plus récente que celles pour Mac et Linux, et
a tourné sur bien moins d'ordinateurs. Ce qui lui manque encore est listé plus bas ; ce qui ne va pas
se signale dans [les tickets](https://github.com/khairan-app/khairan/issues).

**Avec le script, recommandé.** Ouvrez PowerShell (menu Démarrer, tapez `PowerShell`), puis :

```powershell
irm https://github.com/khairan-app/khairan/releases/latest/download/install.ps1 -OutFile install.ps1
powershell -ExecutionPolicy Bypass -File install.ps1
```

Il télécharge l'installateur, le vérifie avec le `SHA256SUMS` signé de la version, installe Khairan
pour votre compte seulement (sans administrateur), puis télécharge les modèles de transcription
(environ 700 Mo, une seule fois). Si la vérification échoue, rien n'est installé. Elle passe par
`ssh-keygen`, présent dans Windows 11 (la fonctionnalité facultative « Client OpenSSH ») et dans Git
pour Windows. Le script est [`scripts/install.ps1`](../../scripts/install.ps1), listé lui aussi dans
le `SHA256SUMS` signé : lisez-le avant de le lancer si vous le souhaitez. Une version précise :
ajoutez `-Version X.Y.Z`. Ouvrez ensuite Khairan depuis le menu Démarrer. Le script fourni avec la 2.1.0
refuse un ordinateur à processeur ARM : installez alors à la main, comme ci-dessous. Celui de la 2.1.0 et
celui de la 2.1.1 peuvent s'arrêter sur « (403) Interdit » quand beaucoup d'ordinateurs partagent la même
adresse sur Internet, comme dans une entreprise : relancez-le en donnant la version.

**À la main.** Téléchargez **`Khairan-X.Y.Z-windows-x64-setup.exe`** depuis la
[dernière version publiée](https://github.com/khairan-app/khairan/releases/latest) et ouvrez-le.
Khairan n'a pas de certificat payant pour Windows, qui ne sait donc pas qui a fait l'installateur :

- votre navigateur peut demander s'il faut conserver le fichier : conservez-le ;
- Windows affiche ensuite **Windows a protégé votre ordinateur** : cliquez sur **Informations
  complémentaires**, puis sur **Exécuter quand même** ;
- le **Contrôle intelligent des applications**, activé sur certains ordinateurs récents (Sécurité
  Windows → Contrôle des applications et du navigateur), peut refuser l'installateur, sans bouton pour
  continuer. Ne le désactivez pas : fermez son message et ouvrez le fichier une seconde fois, ce qui a
  suffi dans nos essais. S'il refuse encore, passez par le script ci-dessus, qu'il a laissé installer
  Khairan ;
- un ordinateur géré par une entreprise peut refuser toute app que son service informatique n'a pas
  approuvée : demandez-lui.

Un Windows « en mode S » n'ouvre que les applications du Microsoft Store : Khairan ne peut pas y être
installé. Quitter ce mode est gratuit, mais
[définitif](https://support.microsoft.com/fr-fr/windows/windows-10-and-windows-11-in-s-mode-faq-851057d6-1ee9-b9e5-c30b-93baebeebc85).

Les modèles de transcription sont alors téléchargés quand ils servent pour la première fois, à la
première réunion ou à la première dictée : Khairan le signale et transcrit dès qu'ils sont prêts. Sur un
PC neuf, la 2.1.0 et la 2.1.1 peuvent dire que le modèle de transcription est indisponible
(`invalid peer certificate`) si l'écoute démarre dans les premières secondes : Windows ne sait pas encore qui
garantit GitHub. Laissez Khairan ouvert une minute, quittez-le depuis son icône, près de l'heure, puis
rouvrez-le.

**Derrière le proxy d'une entreprise.** Après la version 2.1.1, Khairan télécharge ses modèles de
transcription et ses mises à jour par le proxy réglé dans Windows, comme votre navigateur. Il ne
s'identifie pas auprès d'un proxy qui demande qui vous êtes, et vous le dit alors : demandez à ceux qui
s'occupent du réseau de laisser passer sans identification les adresses que Khairan contacte
([`SECURITY.md`](../../SECURITY.md#what-leaves-your-computer-and-to-whom), en anglais). Quand le réseau
bloque l'une d'elles, « Modèle de transcription indisponible » dit laquelle.

**Un antivirus** peut supprimer ou bloquer un des programmes d'une app que Windows ne connaît pas. Quand
c'est `khairan-audio.exe`, celui qui écoute, Khairan le dit (après la version 2.1.1) et ne commence pas une
réunion qu'il n'entendrait pas. Autorisez ce programme dans l'antivirus, refaites l'installation s'il a été
supprimé (vos réunions, vos notes et vos réglages restent), puis démarrez à nouveau l'écoute.

**Premier lancement.** L'assistant est le même que sur Mac, avec une seule autorisation : Windows
demande seulement que les applications de bureau aient accès au micro (Paramètres › Confidentialité
et sécurité › Microphone). Khairan reste ensuite dans la zone de notification, près de l'heure, même
fenêtre fermée. Windows range souvent les nouvelles icônes derrière la flèche **^** : faites glisser
celle de Khairan hors de là pour la garder sous les yeux.

**Agent IA.** Claude Code 2.1.295 ou plus récent est pris en charge. Pour l'installer, dans
PowerShell : `irm https://claude.ai/install.ps1 | iex`, puis lancez `claude` une fois pour vous
connecter. Avec [Git pour Windows](https://git-scm.com/download/win), il peut aussi lancer les
commandes en lecture que Khairan autorise ; sans lui, il lit vos fichiers et y cherche quand même.
Jusqu'à la version 2.1.1, installez-le : Claude Code refuse sinon de démarrer pour Khairan.
Codex et la commande personnalisée sont désactivés sous Windows, où Khairan ne peut pas encore
garantir qu'ils ne font que lire ([`docs/adapters.md`](../adapters.md), en anglais). L'IA locale
fonctionne comme ailleurs.

**Un appel dans l'app Teams.** Windows ne laisse aucune autre app écouter un tel appel seul : Khairan
transcrit donc tout ce que joue la même sortie audio, notifications, musique et autres apps
comprises. Il le dit quand cela commence. Ce qu'il entend ainsi fait partie du texte de la réunion :
votre agent IA le lit pour rédiger le compte rendu. Pour laisser le reste de côté, choisissez un
casque dans Teams, pour le haut-parleur et pour le micro, et gardez les autres sons sur les
haut-parleurs : Khairan vous entend alors par le casque lui aussi, sauf si vous avez choisi un autre
micro dans Réglages → Audio & transcription → Micro. Jusqu'à la version 2.1.1, choisissez-y vous-même
celui du casque.

**Un appel dans un navigateur** (Google Meet…). Cochez **Navigateur (Google Meet…)** dans Réglages →
Audio & transcription → Apps de visio : l'entrée est désactivée au départ, car Khairan transcrit alors
tout ce que joue le navigateur, autres onglets compris.

**Une réunion en présentiel, sur un portable.** Pendant qu'il écoute, Khairan empêche Windows de se
mettre en veille. Sur batterie, il garde aussi l'écran allumé, sans quoi l'ordinateur s'endormirait
quand même ; branché, l'écran peut s'éteindre. Laissez l'ordinateur ouvert : fermer le capot le met
d'ordinaire en veille, et l'enregistrement reprend quand vous le rouvrez.

**Votre calendrier.** Après la version 2.1.1 : dans Réglages → Micro et son → Calendriers, ajoutez un
fichier `.ics` ou l'adresse `https://` d'un agenda (l'« adresse secrète au format iCal » d'un agenda Google,
ou un calendrier Outlook publié). Ses réunions à venir paraissent alors dans « Aujourd'hui » et
« Réunions », avec leurs invités. Au même endroit, chaque agenda est dit lu, illisible ou injoignable, et
se retire. Khairan ne fait que lire : rien n'est écrit dans un agenda. Une adresse secrète reste sur cet
ordinateur et n'est plus jamais affichée. Une adresse est relue quand les
agendas sont de nouveau demandés, au plus tôt 10 minutes après sa dernière lecture ; une adresse en échec, au
plus tôt 1, 5, puis 15 minutes après son dernier essai. Les 100 premières entrées sont lues, jusqu'à 64 Mo
par agenda ; un fichier doit être sur un disque de cet ordinateur, pas sur
le réseau. Les comptes de Windows ne sont pas lus : Khairan vous reconnaît parmi les invités à votre nom, donné
dans Réglages → Profil, ou à l'adresse secrète de votre agenda Google si la liste n'a pas aussi celle d'une
autre personne. Si vous comptez encore parmi vos invités, définissez la
[variable d'environnement](../environment-variables.md) `KHAIRAN_EMAIL` avec toutes vos adresses (séparées par
des virgules) et rouvrez Khairan.

**Où sont les choses.** L'app et sa ligne de commande sont dans `%LOCALAPPDATA%\Programs\Khairan` ;
vos notes, vos réunions, vos réglages et les modèles de transcription dans `%LOCALAPPDATA%\Khairan`.
La ligne de commande n'est pas dans le `PATH` : dans PowerShell,
`& "$env:LOCALAPPDATA\Programs\Khairan\khairan.exe" doctor` dit ce qui manque.

**Désinstaller.** Paramètres › Applications › Applications installées › Khairan › Désinstaller. Khairan se
ferme ; ses programmes, ses raccourcis et son ouverture au démarrage de la session s'en vont, et il est retiré
de Claude Code, de Codex et de Gemini CLI si vous l'y aviez ajouté (OpenCode : à la main). Si l'un d'eux n'a pas
répondu et le cherche encore : `claude mcp remove khairan`, `codex mcp remove khairan` ou
`gemini mcp remove --scope user khairan`. Vos notes, vos réunions, vos réglages et les modèles de transcription
restent dans `%LOCALAPPDATA%\Khairan` : supprimez ensuite ce dossier pour les effacer aussi. La case de la fenêtre du désinstalleur n'efface que les préférences
d'affichage, même si les versions 2.1.0 et 2.1.1 l'appellent « Supprimer les données de l'application ». Ces
deux versions laissent aussi Khairan dans vos agents IA : avant de désinstaller, lancez
`& "$env:LOCALAPPDATA\Programs\Khairan\khairan.exe" skill uninstall` dans PowerShell.

**Ce qui manque encore :**
- les agendas des apps Outlook ou Calendrier de Windows elles-mêmes : seuls les fichiers et adresses que
  vous ajoutez sont lus ;
- la retranscription de fin de réunion dans d'autres langues que le français, l'anglais, l'espagnol
  et l'allemand, comme sous Linux ;
- des fichiers compacts pour les réunions dont vous choisissez de garder le son : environ 115 Mo par
  heure ;
- l'import des enregistrements Opus sans `ffmpeg`, et des anciens fichiers Word `.doc`
  (enregistrez-les en `.docx`) ;
- un paquet propre aux ordinateurs à processeur ARM : celui-ci y fonctionne, plus lentement (un appel est
  transcrit au fur et à mesure, et le résumé peut mettre autant de temps à venir que l'appel a duré).

## Après l'installation

**Mises à jour** : Khairan vérifie sur GitHub si une nouvelle version est publiée et la signale
dans la barre latérale. « Installer » (Réglages → Mises à jour) procède alors de l'une de deux
façons, et il ne reste qu'à redémarrer :
- si vous avez compilé Khairan depuis les sources, il met vos sources sur la version publiée puis
  relance `make install`, en basse priorité (`nice`, et la classe disque « idle » sous Linux)
  pour qu'une réunion qui commence pendant la compilation ne soit pas ralentie ;
- si vous avez installé la version précompilée, il télécharge la nouvelle, vérifie sa
  signature et l'installe. Sur Mac, l'app garde sa signature Apple Developer ID et sa
  notarisation, donc ses autorisations aussi ; sous Linux, `pkexec` demande votre mot de passe. Sous
  Windows, la nouvelle version est mise en place quand vous redémarrez ou quittez Khairan, en quelques
  secondes : rouvert entre-temps, il se ferme, puis revient. Il lui faut
  500 Mo libres sur le disque : avec moins, Khairan le dit et garde la version que vous avez, comme quand
  une installation échoue.

L'installation peut être automatique (hors réunion). À la main : `git pull && make install`,
`sh install.sh`, ou `khairan update --install` ; sous Windows, relancez le script d'installation, ou
ouvrez l'installateur de la nouvelle version, qui prend la place de l'ancienne.

**Passer d'une version compilée à la version précompilée** : si vos sources ne peuvent pas être
mises à jour (modifications locales, autre branche, outil de compilation manquant), Réglages →
Mises à jour propose d'installer la version précompilée à la place, après confirmation
(`khairan update --install --prebuilt` en ligne de commande). Vous pouvez aussi lancer à tout
moment la commande d'installation ci-dessus. Les mises à jour suivantes passent ensuite par la
version précompilée. Vos réunions et vos réglages sont conservés ; sur Mac, la signature passe de
votre certificat local à l'Apple Developer ID : macOS peut redemander les autorisations. Sous Linux, le script d'installation retire
l'ancienne version de `~/.local` (`lib/khairan`, `bin/khairan`, `bin/steno`, `bin/khairan-app`, l'entrée du menu),
pour que le menu n'affiche pas Khairan en double.

**Lancement à l'ouverture de session** : l'assistant de premier lancement demande si Khairan
s'ouvre à l'ouverture de session (coché par défaut) ; vous pouvez le changer à tout moment dans
Réglages → Profil → Ouverture de session. Khairan démarre alors dans la barre des menus (barre
d'état sous Linux, zone de notification sous Windows), sans fenêtre, et n'écoute pas tant que vous ne démarrez pas l'écoute.
L'entrée du système est `~/Library/LaunchAgents/Khairan.plist` sur Mac et
`~/.config/autostart/Khairan.desktop` sous Linux (sous Windows, Khairan est dans Paramètres ›
Applications › Démarrage) ; l'entrée `Steno` d'une version 1.x est remplacée par celle-ci au premier
démarrage.

**Désinstaller** (sous Windows, voir [Windows (bêta)](#windows-bêta)) : décochez d'abord Réglages → Profil → Ouverture de session, ce qui retire cette
entrée (supprimer l'app la laisse en place). Si vous avez ajouté Khairan à votre agent
(`khairan skill install`, ou les Réglages), lancez `khairan skill uninstall` : il retire le skill de
`~/.claude/skills/khairan` et `~/.agents/skills/khairan`, et le serveur MCP `khairan` de Claude Code,
Codex et Gemini CLI, qui sinon continueraient de lancer un serveur disparu (OpenCode : retirez-le
de sa configuration à la main) ; le skill et le serveur `steno` d'une installation de Sténo 1.x
partent aussi. Quittez ensuite Khairan et supprimez-le : sur Mac,
`/Applications/Khairan.app`, `~/.local/bin/khairan` et `~/.local/bin/steno` (avec Homebrew,
`brew uninstall --cask khairan` supprime l'app ; les deux autres n'existent que si Khairan s'est mis à
jour lui-même) ; sous Linux,
`sudo apt remove khairan` pour le paquet précompilé, ou pour une version compilée
`~/.local/lib/khairan`, `~/.local/bin/khairan`, `~/.local/bin/steno`, `~/.local/bin/khairan-app`,
`~/.local/share/applications/khairan.desktop`, `~/.local/share/mime/packages/khairan.xml` et les
icônes `khairan.png` de
`~/.local/share/icons/hicolor/*/apps/`. Depuis une copie des sources, `make uninstall` fait les
deux (le skill, puis ces fichiers). Si l'app n'est déjà plus là, supprimez l'entrée d'ouverture de
session à la main : `rm ~/Library/LaunchAgents/Khairan.plist` (Mac) ou
`rm ~/.config/autostart/Khairan.desktop` (Linux), `Steno.*` pour une version 1.x. Vos réunions, vos réglages et les modèles de
reconnaissance vocale restent dans `~/Library/Application Support/Khairan/` et
`~/.local/share/Khairan/` (Mac), `~/.local/share/Khairan/` (Linux), ou les dossiers `Steno/` qu'une installation 1.x a créés : supprimez-les aussi pour tout
effacer, avec le cache (`~/Library/Caches/Khairan` sur Mac, `~/.cache/Khairan` sous Linux). Sur Mac,
l'identité « Khairan Local Signing » reste dans le trousseau de session (Trousseaux d'accès :
supprimez-la), et les autorisations accordées restent listées jusqu'à
`tccutil reset All app.khairan.app`.

**Si Khairan ne peut pas démarrer** (sa base ne s'ouvre pas : disque plein, ou base écrite par une
version plus récente après un retour à une version plus ancienne), il en donne la raison dans un
message, puis se ferme. Dans le second cas, vos données sont intactes : réinstallez la version
plus récente plutôt que de supprimer `khairan.db`. Le détail est dans `khairan.log`, dans
`~/Library/Application Support/Khairan/logs/` sur Mac, `~/.local/share/Khairan/logs/` sous Linux et
`%LOCALAPPDATA%\Khairan\logs\` sous Windows.

**Journaux** : `khairan.log` (l'app) et `update.log` (les mises à jour) sont dans ce dossier
`logs/`. Leur taille reste bornée : au-delà de 10 Mo, le fichier est renommé en `khairan.log.1`
(ou `update.log.1`), à la place du précédent, au démarrage suivant de Khairan (à la mise à jour
suivante pour `update.log`). Une action refusée y est écrite sans ce que son message cite (un
titre, un libellé : `«…»`) : un refus qui nomme un contenu confidentiel ne l'y écrit pas. Plus
de détails dans le journal (`RUST_LOG=debug`) et toutes les
autres variables d'environnement lues par Khairan :
[`docs/environment-variables.md`](../environment-variables.md) (en anglais).
