<p align="center"><img src="app/src-tauri/icons/128x128.png" width="96" alt=""></p>

# Khairan

*[English](README.md) · Français*

<!-- until-2.0.0: the 2.0.0 release PR removes this block (RELEASING.md) -->
> **Khairan 2.0.0 n'est pas encore publié.** Cette page le décrit ; la dernière version publiée est
> encore **Sténo 1.2.1**. La [commande d'installation](#installation) ci-dessous installe celle-là :
> l'app s'appelle Sténo (`Steno.app` sur Mac) et sa commande est `steno` ; lancez donc `steno doctor`
> là où cette page dit `khairan doctor`. Elle n'a pas de `.dmg` et, sur Mac, elle n'est pas
> notariée : l'installeur la signe sur votre ordinateur. Voir le
> [README de Sténo 1.2.1](https://github.com/khairan-app/khairan/blob/v1.2.1/README.fr.md).
<!-- /until-2.0.0 -->

**Vos notes et vos réunions, au même endroit, sur votre ordinateur.**

Khairan garde vos notes, transcrit vos réunions et en tire des comptes rendus sourcés ; tout reste
sur votre Mac ou votre ordinateur Linux (Debian, Ubuntu). Il utilise l’agent IA que vous avez déjà
(Claude Code, Codex, Gemini CLI, OpenCode…), avec votre abonnement, ou un modèle local qui
fonctionne hors ligne. L’audio ne sort jamais de votre ordinateur, où il est transcrit, et
**Khairan ne publie jamais rien** : il lit, vous publiez.

*Visite en une minute (sous-titres en français) :*

https://github.com/user-attachments/assets/105980e3-199a-4d61-aa63-8473f7afd498

![Aujourd’hui, l’écran d’accueil](docs/screenshots/aujourdhui-clair.png)

![La page d’une réunion et son compte rendu](docs/screenshots/detail-compte-rendu-clair.png)

## Où vont mes données ?

| Quoi | Où |
|---|---|
| Capture de l'audio et transcription | Sur votre ordinateur, toujours. |
| Réunions, comptes rendus, recherche, sauvegardes | Sur votre ordinateur (SQLite). Pas de serveur Khairan, pas de compte, pas de télémétrie. |
| Synchronisation entre vos appareils | Éteinte tant que vous ne l'activez pas : directement de l'un à l'autre, ou par votre propre espace en ligne, chiffrée. Jamais l'audio ni ce qui est confidentiel. |
| Compte rendu, questions à la voix, liens avec votre code et vos outils | L'agent IA que vous choisissez : votre CLI d'agent (Claude Code, Codex, Gemini CLI…), qui envoie du texte à son éditeur selon ses conditions, ou l'**IA locale**, qui n'envoie rien. Du texte seulement, jamais d'audio. |
| Réunions confidentielles et apartés | Khairan ne les envoie jamais à une IA qui sort de votre ordinateur (agents qui peuvent lire votre disque : voir [Confidentialité](#confidentialité)). |

Transcrire une réunion peut demander le consentement des participants selon votre pays : Khairan
propose un message à coller dans le chat de l'appel. Détails dans
[Confidentialité](#confidentialité) et [`SECURITY.md`](SECURITY.md).

## Fonctionnalités

- [**Notes et Aujourd’hui**](docs/guide/notes.fr.md) : une note du jour, des notes Markdown qui citent réunions, personnes et actions.
- [**Réunions**](docs/guide/meetings.fr.md) : écoute à votre demande seulement, transcription sur votre ordinateur, intervenants.
- [**Import**](docs/guide/meetings.fr.md#import) : enregistrements, transcriptions d’autres outils, votre historique Granola.
- [**Comptes rendus sourcés**](docs/guide/summaries-and-agents.fr.md) : chaque décision et action renvoie aux phrases dont elle vient.
- [**Votre agent ou un modèle local**](docs/guide/summaries-and-agents.fr.md#ia-locale) : Claude Code, Codex, Gemini CLI, OpenCode…, ou l’IA locale.
- [**Questions**](docs/guide/summaries-and-agents.fr.md#questions) : à la voix ou sur votre historique, avec votre code et vos outils.
- [**Projets**](docs/guide/projects-and-sharing.fr.md) : réunions, actions en attente et décisions au même endroit.
- [**Exports et partage**](docs/guide/projects-and-sharing.fr.md#exports) : Word, PDF, Markdown, sous-titres et fichiers `.khairan`.
- [**Synchronisation entre vos appareils**](docs/guide/sync.fr.md) : par le Wi-Fi, Tailscale, votre espace en ligne ou un dossier de fichiers Markdown.
- [**Confidentialité**](docs/guide/privacy.fr.md) : réunions confidentielles, apartés, sauvegardes, tout supprimer.
- [**Raccourcis, ligne de commande et réglages d’équipe**](docs/guide/usage.fr.md) : et Khairan dans votre agent.

## Installation

**Scripts et agents IA :** les commandes exactes, avec une vérification après chaque étape, dans
[Pas à pas, pour les scripts et les agents IA](docs/guide/installation.fr.md#pas-à-pas-pour-les-scripts-et-les-agents-ia).

- **macOS** 14.2 ou plus récent (la version précompilée vise Apple Silicon), ou **Linux** :
  Ubuntu 22.04+, Debian 12+ (le `.deb` précompilé est pour amd64).
- Environ 2 Go d'espace disque pour les modèles audio.
- Un CLI d'agent installé et connecté (`claude`, `codex`, `gemini`, `opencode`…) ou, pour rédiger
  les comptes rendus seulement, l'IA locale (un modèle à télécharger). Utiliser Claude ou ChatGPT
  dans le navigateur ou leur application ne suffit pas : voir
  [Jamais utilisé Claude Code ni Codex ?](#jamais-utilisé-claude-code-ni-codex-).

Sur macOS comme sur Linux, la même commande installe Khairan et la CLI `khairan` :

```bash
curl -fsSL https://khairan.app/install -o install.sh && sh install.sh
```

Lancez ensuite Khairan, puis `khairan doctor`. Le `.dmg`, la compilation depuis les sources, les
mises à jour et la désinstallation : [Installation complète](docs/guide/installation.fr.md).

### Jamais utilisé Claude Code ni Codex ?

Khairan a besoin de la version **en ligne de commande** de votre agent IA, installée et connectée
sur votre ordinateur. Si vous ne connaissez Claude ou ChatGPT que dans le navigateur ou leur
application, laissez cette application vous guider : collez-lui ce message.

```text
Aide-moi à installer Khairan sur mon ordinateur. Lis ce guide et suis-le étape par étape :
https://raw.githubusercontent.com/khairan-app/khairan/main/docs/install-with-an-ai-assistant.md
```

Le guide ([docs/install-with-an-ai-assistant.md](docs/install-with-an-ai-assistant.md), en
anglais, mais l'assistant vous répond dans votre langue) lui explique comment vérifier votre
ordinateur, installer le CLI de l'agent (Claude Code, Codex ou Gemini CLI) et vous y connecter,
installer Khairan et passer son premier lancement, une étape à la fois.

## FAQ

**L'app est-elle signée et notarisée par Apple ?** L'app publiée l'est, à partir de la 2.0.0 :
elle est signée avec un Apple Developer ID et notarisée, et le script d'installation garde cette
signature. Le script vérifie aussi le paquet avant de l'installer (son SHA-256 doit figurer dans le
`SHA256SUMS` de la release, signé avec la clé de publication une fois que le mainteneur a vérifié
l'attestation GitHub du paquet).

Une app que vous compilez depuis les sources (`make install`) n'est pas notarisée : elle est signée
sur votre Mac avec un certificat créé une fois dans votre trousseau (« Khairan Local Signing »),
pour que macOS garde les autorisations micro et audio système d'une compilation à l'autre (si ce
certificat est inutilisable, elle est signée « ad hoc » et macOS redemande les autorisations après
chaque installation). Voir [Installation](#installation) et [`SECURITY.md`](SECURITY.md#signing).

**Est-ce qu'il rejoint l'appel comme un robot ?** Non. Il écoute votre ordinateur : votre micro
et le son de l'application d'appel. Personne dans l'appel ne le voit, c'est pourquoi Khairan
propose un message pour prévenir les participants. Il ne capte que l'audio, jamais l'écran ni la
vidéo.

**Quels modèles de transcription ?** Parakeet v3 et Canary, exécutés sur votre ordinateur
(FluidAudio, avec la détection de voix Silero, sur macOS ; sherpa-onnx sur Linux). Ils sont
téléchargés une fois, à l'installation.

**Combien ça coûte ?** Khairan est gratuit (MIT). Les comptes rendus et les questions utilisent
l'abonnement de la CLI d'agent que vous avez déjà, ou l'IA locale, qui ne coûte rien. Khairan ne
transmet pas les clés d'API de l'environnement à l'agent : il ne le fait jamais passer à la
facturation à l'usage sans votre accord.

**Windows ?** Pas encore pris en charge : le portage est en cours. Un sidecar audio Windows
existe (`crates/khairan-audio-windows` : capture WASAPI de l'application d'appel et du micro, mêmes
modèles de transcription, détection des appels et de leur titre, annulation d'écho) mais n'a
pas encore tourné sur une vraie machine. Ce que demande le portage, avec des mesures des
modèles de transcription sous Windows, est décrit dans
[`docs/spikes.md`, S6](docs/spikes.md#s6--windows-issue-946) (en anglais).

## Confidentialité

L'audio ne quitte jamais votre ordinateur, et seul du texte est envoyé, seulement à l'agent IA
choisi, et à vos autres appareils si vous en reliez. Réunions confidentielles, apartés, sauvegardes et
suppression : [Confidentialité, en détail](docs/guide/privacy.fr.md). Détails et signalement des
failles : [`SECURITY.md`](SECURITY.md).

### Prévenir les participants

Selon votre pays et votre lieu de travail, les personnes que vous transcrivez doivent parfois être
prévenues avant (RGPD en Europe). Le message pour le chat de l'appel et l'avis détaillé à copier :
[Prévenir les participants](docs/guide/privacy.fr.md#prévenir-les-participants).

## Documentation

- [Réunions](docs/guide/meetings.fr.md)
- [Notes et Aujourd’hui](docs/guide/notes.fr.md)
- [Projets et partage](docs/guide/projects-and-sharing.fr.md)
- [Comptes rendus et agents IA](docs/guide/summaries-and-agents.fr.md)
- [Synchroniser vos appareils](docs/guide/sync.fr.md)
- [Installation](docs/guide/installation.fr.md)
- [Utilisation et réglages d’équipe](docs/guide/usage.fr.md)
- [Confidentialité et participants](docs/guide/privacy.fr.md)
- [Architecture et développement](docs/guide/development.fr.md)

## Contribuer

Les contributions sont bienvenues : ouvrez une issue pour en discuter avant une grosse
modification, et lancez `make test` avant de proposer une pull request. La branche `main`
n'accepte que des pull requests dont la CI est verte et dont les commits sont **signés**
(GPG ou SSH). Le code, les commits, les pull requests et la documentation technique sont en
**anglais** (une partie des anciens documents et commentaires est encore en cours de traduction
depuis le français).

Comment contribuer : [`CONTRIBUTING.md`](CONTRIBUTING.md) (en anglais). Règles du projet, y compris pour les agents de développement (Claude Code,
Codex…) : [`AGENTS.md`](AGENTS.md). Chaque participant respecte le
[code de conduite](CODE_OF_CONDUCT.md) (en anglais). Publication d'une version : [`RELEASING.md`](RELEASING.md).

## Contributeurs

<a href="https://github.com/khairan-app/khairan/graphs/contributors">
  <img src="https://raw.githubusercontent.com/khairan-app/khairan/assets/contributors.svg" alt="Contributeurs de Khairan" />
</a>

## Licence

[MIT](LICENSE) © 2026 Nakile Solutions and the Khairan contributors. Les modèles audio et les
bibliothèques tierces ont leur propre licence : voir [`NOTICE.md`](NOTICE.md).

---

<sub>Site : <a href="https://khairan.app">khairan.app</a></sub>
