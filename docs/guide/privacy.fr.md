*[← README](../../README.fr.md) · [English](privacy.md)*

# Confidentialité

- **L'audio ne quitte jamais votre ordinateur.** La transcription tourne en local. Les fichiers audio
  temporaires sont supprimés une fois la réunion traitée : après le compte rendu, réussi ou en
  échec, ou dès la fin d'une réunion confidentielle sans compte rendu local (rétention réglable, 0 jour par défaut).
  L'enregistrement d'une réunion dont le texte reste à écrire (une première réunion arrêtée avant
  l'arrivée du modèle de transcription) est gardé jusqu'à ce que ce texte soit écrit ou la réunion
  supprimée, même quand Khairan ne réessaie plus tout seul : c'est tout ce qui reste de ce qui s'est dit.
  À part lui, seul l'audio que vous avez demandé à conserver pour réécouter une réunion reste plus longtemps
  (désactivé par défaut, réunion par réunion) : un fichier compact par réunion dans le dossier
  `audio/` à côté de la base (droits 600), où votre micro est muet pendant toute la durée d'un
  aparté et d'où les phrases dites en aparté sont coupées, jamais pour une réunion
  confidentielle (la marquer confidentielle le supprime), supprimé avec la réunion, par la durée
  de conservation des transcriptions ou avec « Supprimer l'audio » ; une réunion à la corbeille le
  garde jusqu'à sa suppression définitive, 30 jours au plus. Il n'est dans aucun export,
  fichier `.khairan`, outil MCP ni prompt ([`docs/decisions.md`](../decisions.md), D-004).
- **Voix mémorisées** (Réglages → Confidentialité, désactivé par défaut) : Khairan peut retenir
  comment sonne la voix d'une personne, pour proposer son nom dans une réunion suivante. Seulement
  les voix que vous choisissez, avec la case « Se souvenir de sa voix sur cet ordinateur » quand vous
  nommez quelqu'un. Les personnes concernées doivent être d'accord : en Europe, une voix qui sert à
  reconnaître quelqu'un est une donnée biométrique. La voix est gardée comme une courte suite de
  nombres, pas comme du son, dans le dossier `voices/` de cet ordinateur. Elle n'est dans aucune
  sauvegarde, aucun export, fichier `.khairan`, réponse de `khairan mcp` ni prompt, ne part jamais vers
  vos autres appareils ni vers un serveur d'entreprise, et n'est jamais envoyée à une IA. Ce qui attend
  que vous nommiez une voix est effacé au bout de 7 jours. Retirez une personne dans la liste sous
  l'interrupteur. Une réunion rendue confidentielle reprend ce qui en avait été appris. Jamais pour une
  réunion confidentielle. Voir aussi [Réunions](meetings.fr.md).
- **Les notes hors réunion** (section « Notes ») sont stockées sur votre ordinateur comme les
  réunions. Une note confidentielle n'en sort jamais : aucun appel à une IA, et `khairan mcp`
  répond « note introuvable » comme pour une note inconnue. Seules les notes non confidentielles
  peuvent être lues par votre agent, par `khairan mcp`, en lecture seule. Une note qui cite un
  contenu confidentiel (une réunion, un extrait, un projet, une autre note…) devient
  confidentielle, et indique quelle référence en est la cause ; vous seul la rendez à nouveau
  publique, une fois qu'il n'y a plus de référence confidentielle. Les exports et `khairan mcp`
  montrent une personne citée telle qu'elle est écrite dans la note, sans la rechercher. Avec
  `khairan` coché comme connecteur des recherches de Khairan, votre agent peut lire n'importe quelle
  note publique pendant qu'il répond : dès qu'une note publique non vide devient confidentielle ou
  est supprimée, une recherche en cours est arrêtée, et les réponses qui peuvent citer une note ne sont plus renvoyées
  à un agent ni rendues par `khairan mcp` (vous les voyez toujours).
- **Les photos d'une note** sont gardées telles que l'appareil photo les a faites. Une photo peut dire où
  et quand elle a été prise. Cela la suit sur vos autres appareils, dans un export, dans un dossier
  Markdown, et quand vous partagez la photo elle-même. Une note imprimée ou enregistrée en PDF ne le dit
  pas.
- **« Dicter ici »** (macOS et Windows, désactivé tant que vous n’avez pas choisi son raccourci) tape ce
  que vous dictez dans l’app de votre choix ; ce que cette app en fait ensuite la regarde. Rien n’est
  tapé dans un champ de mot de passe ; un terminal ou un bureau à distance, lui, peut ne pas dire qu’il
  demande un mot de passe. Le collage, si vous le choisissez sur Mac, passe par le presse-papiers, marqué
  pour ce Mac seulement et comme à ne pas garder par les gestionnaires de presse-papiers (qui ne le
  respectent pas tous), et jamais pendant une réunion confidentielle. Plus de détails dans
  [Notes](notes.fr.md#dicter-là-où-est-le-curseur).
- **Tout est stocké localement** : base `~/Library/Application Support/Khairan/khairan.db` sur
  macOS, `~/.local/share/Khairan/khairan.db` sous Linux, `%LOCALAPPDATA%\Khairan\khairan.db` sous Windows
  (lisible par votre compte seulement ; sous Windows, aussi par les administrateurs de l’ordinateur, comme vos autres fichiers).
  Pas de serveur Khairan, pas de télémétrie, pas de compte. Sous Windows, le composant d’Edge qui dessine les pages (WebView2)
  demande à Microsoft ses propres réglages et mises à jour, sans rien de ce que contient Khairan
  ([`SECURITY.md`](../../SECURITY.md), en anglais). Tous les fichiers et dossiers que Khairan garde, et ceux que vous pouvez ajouter pour
  le personnaliser : [`docs/files.md`](../files.md) (en anglais).
- **Vos autres appareils** ne reçoivent vos notes, vos projets et vos réunions finies que si vous
  l'activez dans Réglages → Synchronisation : directement d'un appareil à l'autre, ou par votre propre
  espace en ligne, chiffrés dans les deux cas. Pendant que votre ordinateur écoute une réunion, un
  téléphone relié en montre aussi le titre, jamais ce qui s'y dit. L'audio, les apartés et ce qui est
  confidentiel ne partent jamais : [Synchroniser vos appareils](sync.fr.md).
- **Verrouiller l'application du téléphone** (en cours de développement). Sur Android : Réglages →
  Confidentialité → « Verrouiller Khairan », désactivé par défaut. Votre visage, votre empreinte ou le
  code du téléphone est demandé à l'ouverture, puis au retour après plus d'une minute. Les
  notifications et les widgets ne montrent alors plus aucun titre ni texte. Un enregistrement en
  cours continue, et ses boutons marchent sans déverrouiller. C'est une porte, pas un chiffrement.
  Sur un iPhone, c'est iOS qui verrouille : maintenez le doigt sur l'icône de Khairan, puis touchez
  « Exiger Face ID » (ou « Exiger Touch ID », ou « Exiger le code »). Ce que cette application garde,
  envoie et demande est dans sa [politique de confidentialité](../privacy-policy.fr.md).
- **Tout supprimer** (Réglages → Confidentialité) efface les réunions, les notes hors réunion, les projets, les dépôts
  et connecteurs enregistrés, les voix mémorisées, la corbeille, les sauvegardes et les journaux, et réécrit la base pour qu'aucun
  texte supprimé n'y reste. Sous Windows et Linux, les calendriers ajoutés dans les réglages sont effacés aussi,
  adresses privées comprises, ainsi que, sous Windows, ce que le composant d’Edge qui dessine les pages en a retenu. Sous Linux, le `calendars.txt` que vous avez écrit à la main et les agendas de GNOME ne changent pas. Les autres réglages sont conservés ; les sessions de Claude Code et Codex sont nettoyées,
  pas l'historique des autres CLI d'agent (périmètre exact dans [`SECURITY.md`](../../SECURITY.md)). Si un programme tient un de ces
  fichiers à ce moment-là, le reste est effacé et Khairan dit ce qui reste.
- **Sauvegardes** (copies complètes de la base, droits 600) dans le dossier `backups/` à côté
  d'elle : une par jour d'utilisation, gardée 7 jours au plus (moins avec une rétention des
  transcriptions plus courte), et les deux dernières faites avant une mise à jour de la base.
  Quand vous supprimez définitivement une réunion ou une note (depuis sa corbeille, en la vidant,
  ou après ses 30 jours), ou que la rétention supprime des transcriptions, Khairan les
  remplace toutes dans la minute (au prochain démarrage si Khairan était fermé) par une copie
  neuve qui ne les contient plus. Tant qu'une réunion ou une note supprimée reste dans sa corbeille
  (30 jours), elle reste dans la base et les sauvegardes (et l'audio conservé d'une réunion sur le
  disque) pour pouvoir être restaurée, mais disparaît des listes, de la recherche, des exports et
  du serveur MCP. Pour effacer tout de suite : « Supprimer définitivement » ou « Vider la
  corbeille ». De même, un passage effacé d'une note reste
  dans son historique 90 jours au plus, sauf si vous supprimez cet historique.
  Une sauvegarde qui échoue (disque plein…) n'empêche jamais la rétention ni la suppression des
  anciens fichiers audio, mais tant qu'aucune n'a pu être refaite, les anciennes gardent ce que
  vous avez supprimé ; vous êtes prévenu par une notification (une fois par jour) et
  `khairan doctor` en donne la cause.
- **Supprimer définitivement une réunion** supprime aussi les sessions que Claude Code et Codex en ont gardées
  dans leur propre historique (`~/.claude/projects/`, `~/.codex/sessions/`) ; l'historique des
  autres agents n'est pas nettoyé (voir `SECURITY.md`).
- **Seul du texte est envoyé, et seulement à l'agent IA que vous avez choisi** : à votre
  demande, en fin de réunion pour le compte rendu, et pour la vérification avec le code et les outils si vous l'activez.
  Il est traité selon les conditions de l'éditeur de cet agent. Avec l'**IA locale**, le
  compte rendu est rédigé sur votre ordinateur : rien n'est envoyé. Son modèle n'est téléchargé
  depuis Hugging Face que si vous le demandez (somme de contrôle vérifiée) ; elle n'a aucun
  outil, aucun accès au réseau et tourne dans un processus séparé.
- **Réunion confidentielle** (ou projet) : aucun appel à une IA qui quitte l'ordinateur, et elle
  est exclue des questions sur l'historique et de `khairan mcp`. Avec un modèle local téléchargé,
  son compte rendu est rédigé sur votre ordinateur par l'IA locale seulement (Réglages →
  Confidentialité, « Compte rendu local pour les réunions confidentielles », activé par défaut ;
  désactivez-le pour n'avoir aucun compte rendu) ; jamais de vérification avec le code, de question ni d'export
  automatique. Les réunions dont le titre contient « 1:1 », « RH »,
  « entretien » ou « perso » ne sont jamais vérifiées avec le code (réglable). Cela porte sur ce que Khairan
  envoie, pas sur ce qu'un agent peut lire de lui-même : pendant une exécution pour une **autre**
  réunion, Codex, OpenCode, Grok Build, Antigravity ou une commande personnalisée peuvent lire la
  base de Khairan sur votre disque, et un texte glissé dans cette réunion peut les y pousser. Si cela
  compte pour vous, utilisez Claude Code (et l'IA locale pour les comptes rendus) : voir
  [`SECURITY.md`](../../SECURITY.md) (en anglais). Khairan affiche un avertissement quand vous choisissez
  l’un de ces agents, ou Gemini CLI, dont il ne limite pas non plus les lectures ; le choix n’est
  jamais bloqué. Antigravity peut aussi écrire des fichiers sur votre ordinateur, malgré les
  réglages de lecture seule de Khairan : Khairan vous en prévient quand vous le choisissez.
- **Réunions exclues** (Réglages → Confidentialité) : une réunion dont le titre contient l'un de
  ces mots est quand même transcrite, mais rendue confidentielle, jamais envoyée à une IA qui
  quitte l'ordinateur. Le titre
  est vérifié au démarrage et à chaque changement (fenêtre d'appel, événement du calendrier,
  renommage) ; un tel appel ne déclenche pas non plus la notification « appel détecté ».
- **Export automatique** (Réglages → Confidentialité, désactivé par défaut) : un fichier Markdown
  par réunion résumée, `<dossier>/<id de la réunion>.md`. Une réunion rendue confidentielle
  (directement ou par son projet) ou supprimée perd ce fichier ; les autres fichiers du dossier ne
  sont jamais touchés.
  **Format coffre de notes** (Obsidian et équivalents, désactivé par défaut, au même endroit) : des
  noms lisibles qui gardent un identifiant court, `2026-12-04 Comité hebdo [a1b2c3].md` ; un en-tête
  YAML (`date`, `project`, `participants`, `tags` avec les étiquettes de la réunion, `duration` en minutes, `steno_id`) ; des liens
  `[[…]]` facultatifs vers le projet et les participants ; les actions en cases à cocher
  (`- [ ] qui: quoi (échéance)`, `- [x]` une fois faites) ; une décision qui en remplace une
  précédente le dit. Renommer une réunion ou son projet réécrit le fichier sous son nouveau nom ;
  une réunion confidentielle ou supprimée perd son fichier, retrouvé par l'identifiant court de
  son nom (jamais un fichier dont l'en-tête désigne une autre réunion). Changer de format réécrit
  les fichiers déjà écrits. Les titres de section suivent la langue de l'interface.
- **Les apartés** (raccourci maintenu) sont exclus du compte rendu, de l'export, de la
  recherche, de `khairan mcp` et des notifications.
- **L'agent ne fait que lire** et ne reçoit pas les clés d'API de l'environnement qui le
  feraient passer de votre abonnement à la facturation à l'usage, sauf activation explicite.
  La limite de lecture aux dépôts cochés et le budget d'appels d'outils ne sont appliqués
  qu'avec Claude Code (tableau par agent dans [`SECURITY.md`](../../SECURITY.md#the-agent-only-reads), en anglais).
- **Prévenez les participants** que la réunion est transcrite : Khairan propose un message prêt
  à coller dans le chat de l'appel (dans la langue de l'interface tant que vous ne le modifiez pas). Selon votre pays et votre contexte, leur consentement peut
  être obligatoire (RGPD en Europe). Le rappel s'affiche sur l'écran En direct et dans le panneau de
  la barre de menu ; le masquer dans l'un le masque dans l'autre pour cette réunion. Un avis plus complet pour les invitations : [Prévenir les participants](#prévenir-les-participants).

Détails et signalement des failles : [`SECURITY.md`](../../SECURITY.md).

## Prévenir les participants

Selon votre pays et votre lieu de travail, les personnes que vous transcrivez doivent parfois être
prévenues avant (RGPD en Europe). Deux textes y aident, en français et en anglais :

- le **message court** pour le chat de l'appel (Réglages → Confidentialité → « Prévenir les
  participants », modifiable), que le rappel copie au début de chaque écoute ;
- l'**avis détaillé** ci-dessous, pour une invitation à la réunion : Réglages → Confidentialité →
  « Copier l'avis en français » / « Copier l'avis en anglais » le copie avec vos propres durées de
  conservation (les textes ci-dessous reprennent celles par défaut : audio temporaire supprimé après
  le traitement, transcriptions conservées jusqu'à ce que vous les supprimiez). Avec « Retenir la voix des personnes » activé, l'avis copié a une
phrase de plus : la voix peut être mémorisée sur votre ordinateur, avec leur accord, et est effacée sur
demande.

Adaptez-les à votre situation (par exemple une adresse de contact, ou ce qui se passe pour une
réunion confidentielle). Ils informent les participants ; ce n'est pas un avis juridique, et ils ne
remplacent pas les règles de votre organisation.

```text
Information : transcription de cette réunion

J’utilise Khairan, un assistant de réunion, pour transcrire cette réunion et en préparer le compte rendu.

- La transcription se fait sur mon ordinateur : l’audio ne le quitte jamais.
- Seul le texte est envoyé, et uniquement à l’assistant IA que j’ai choisi, pour rédiger le compte rendu.
- L’enregistrement audio temporaire est supprimé dès que la réunion est traitée. Je ne garde l’audio d’une réunion que si je choisis de pouvoir la réécouter ; il reste alors sur mon ordinateur.
- La transcription et le compte rendu restent sur mon ordinateur jusqu’à ce que je les supprime.
- Vous pouvez me demander de ne pas vous transcrire, ou de supprimer la transcription, le compte rendu et l’audio de cette réunion : il suffit de me le dire ou de m’écrire.
```

```text
Notice: this meeting is transcribed

I use Khairan, a meeting assistant, to transcribe this meeting and prepare its minutes.

- Transcription runs on my computer: the audio never leaves it.
- Only text is sent, and only to the AI assistant I chose, to write the minutes.
- The temporary audio recording is deleted as soon as the meeting is processed. I keep a meeting’s audio only if I choose to be able to play it back; it then stays on my computer.
- The transcript and the minutes stay on my computer until I delete them.
- You can ask me not to transcribe you, or to delete this meeting’s transcript, minutes and audio: just tell me or write to me.
```
