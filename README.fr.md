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
sur votre Mac ou votre ordinateur Linux (Debian, Ubuntu).

Les notes passent d’abord. L’écran d’accueil, « Aujourd’hui », commence par un champ qui ajoute une
ligne à la note du jour, puis montre votre journée, vos actions ouvertes et vos notes récentes. Les notes s’écrivent en
Markdown et peuvent citer des réunions, des extraits, des personnes, des projets, des actions, des
décisions et d’autres notes. Quand vous lancez l’écoute pendant un appel (Teams, Slack, Zoom, Webex,
Discord, FaceTime, Google Meet…) ou une réunion en présentiel, Khairan la transcrit, et la page de la
réunion se lit comme un seul document, avec la transcription dans un panneau latéral. Chaque
décision et chaque action d’un compte rendu renvoie aux phrases dont elle vient. Khairan répond aussi
à vos questions à la voix en cherchant dans votre code, Jira, Confluence ou Datadog. Il utilise
l’agent IA que vous avez déjà (Claude Code, Codex, Gemini CLI, OpenCode…), avec votre abonnement, ou
un modèle local qui fonctionne hors ligne. L’audio et la transcription ne sortent jamais de votre
ordinateur, et **Khairan ne publie jamais rien** : il lit, vous publiez.

*Visite en une minute (sous-titres en français) :*

https://github.com/user-attachments/assets/105980e3-199a-4d61-aa63-8473f7afd498

![Aujourd’hui, l’écran d’accueil](docs/screenshots/aujourdhui-clair.png)

![La page d’une réunion et son compte rendu](docs/screenshots/detail-compte-rendu-clair.png)

## Où vont mes données ?

| Quoi | Où |
|---|---|
| Capture de l'audio et transcription | Sur votre ordinateur, toujours. |
| Réunions, comptes rendus, recherche, sauvegardes | Sur votre ordinateur (SQLite). Pas de serveur Khairan, pas de compte, pas de télémétrie. |
| Compte rendu, questions à la voix, liens avec votre code et vos outils | L'agent IA que vous choisissez : votre CLI d'agent (Claude Code, Codex, Gemini CLI…), qui envoie du texte à son éditeur selon ses conditions, ou l'**IA locale**, qui n'envoie rien. Du texte seulement, jamais d'audio. |
| Réunions confidentielles et apartés | Khairan ne les envoie jamais à une IA qui sort de votre ordinateur (agents qui peuvent lire votre disque : voir [Confidentialité](#confidentialité)). |

Transcrire une réunion peut demander le consentement des participants selon votre pays : Khairan
propose un message à coller dans le chat de l'appel. Détails dans
[Confidentialité](#confidentialité) et [`SECURITY.md`](SECURITY.md).

## Fonctionnalités

- **Écoute manuelle** : rien n'est enregistré sans votre action. Quand un appel commence dans
  une app de visio, Khairan le propose ; vous démarrez depuis la barre de menu, ⌃⌥S (Ctrl+Alt+S
  sous Linux) ou la fenêtre. Arrêt en un clic, au raccourci ou à la voix (« *OK Khairan, arrête l'écoute* ») :
  l'écoute s'arrête aussitôt. Khairan propose ensuite d'ajouter contexte et documents, et de rédiger
  le compte rendu maintenant ou plus tard ; sa fenêtre passe au premier plan quand l'arrêt vient
  d'ailleurs (barre de menu, îlot, raccourci, voix). Elle peut être désactivée, et une réunion
  confidentielle ne l'affiche pas. Arrêt par erreur ? « Reprendre l'écoute », dans cette fenêtre
  ou sur la page de la réunion, continue la même réunion, pendant 15 minutes après l'arrêt et tant
  qu'aucune autre n'a commencé. Quand l'appel d'où part une réunion se termine, Khairan le signale
  une fois, si l'appel ne revient pas dans les 30 secondes : une notification et l'écran En direct
  (et l'îlot) disent que l'appel est terminé et que l'écoute continue, avec un bouton « Arrêter
  l'écoute ». Rien ne s'arrête tout seul. Pendant une pause, le message est masqué. Réglages → Audio désactive ce signalement.
- **Transcription en direct** sur votre ordinateur, avec votre voix (« Moi », micro) séparée de celle des
  autres (son de l'app de l'appel). Pause, micro coupé dans Khairan, suppression d'une phrase,
  filtre des phrases inventées sur du bruit. Votre vocabulaire (noms de services, d'équipe, de produits)
  corrige leur orthographe, et les sigles épelés sont écrits comme tels (« p d f » → « PDF », « plan b » → « plan B »).
- **Île** (macOS) : pendant l'écoute, une petite île noire en haut au centre de l'écran, fondue
  dans l'encoche de la caméra (une pastille sous la barre de menus sur les écrans sans encoche),
  montre que Khairan écoute et depuis combien de temps. Au survol : les
  dernières phrases (un clic ouvre la transcription en direct), Arrêter et Demander à Khairan. Masquée quand la fenêtre de Khairan est au premier
  plan, jamais de texte en aparté ni en réunion confidentielle ; désactivable dans Réglages → Audio.
- **Réunions en présentiel** : tout passe par le micro de l'ordinateur, les intervenants sont distingués
  en fin de réunion.
- **Retranscription de fin de réunion** avec un modèle plus précis et la langue imposée
  (celle de l'interface par défaut) : fini le mélange français/anglais du direct.
- **Intervenants** : identification en fin de réunion (« Intervenant 1, 2… »), renommables.
- **Une page de réunion qui est un seul document** : vos notes, le compte rendu, les extraits et les
  demandes se suivent sur une seule page (dès que la réunion a un compte rendu, il passe en premier,
  vos notes repliées juste en dessous), et la transcription s’ouvre dans un panneau latéral (à côté
  de la page, ou par-dessus si elle est étroite) depuis l’heure d’une note ou une source du compte
  rendu, à la bonne phrase. Au-delà de deux écrans, une ligne de liens vers ses parties reste en haut
  et montre où vous en êtes.
- **Temps de parole** (panneau Transcription) : la part de chaque intervenant et le total, calculés sur
  votre ordinateur à partir des heures des phrases. Tant que les intervenants ne sont pas distingués,
  en fin de réunion : vous face aux autres. Les apartés, les échos et les silences ne comptent pas ;
  quand deux personnes parlent en même temps, ce moment est partagé entre elles. Il suit un
  intervenant renommé, une phrase supprimée et la retranscription ; aucun appel à une IA, rien n'est
  envoyé, affiché aussi pour une réunion confidentielle, et absent du compte rendu, des exports et de
  `khairan mcp`.
- **Correction d'une phrase à la main** une fois la réunion terminée (panneau Transcription, crayon) :
  la recherche, les exports, les fichiers `.khairan` et un nouveau compte rendu lisent la correction ; le
  texte transcrit peut être rétabli, la retranscription de fin de réunion ne la défait jamais, et le mot
  corrigé s'ajoute au vocabulaire en un clic.
- **Modifier le compte rendu à la main** (section Compte rendu, « Modifier ») : le texte est enregistré
  comme une nouvelle version, et les versions de l'agent restent dans l'historique ; « Restaurer cette
  version » en refait une version courante, sous forme de copie. Les exports, la copie pour Teams, Slack
  ou un mail, les fichiers `.khairan` et `khairan mcp` lisent le texte modifié. « Régénérer » demande avant
  de remplacer vos modifications. Modifier ce texte ne change pas les tableaux de décisions et d'actions :
  ils se corrigent à part, voir ci-dessous.
- **Traduire le compte rendu** (section Compte rendu, « Traduire… ») : le compte rendu en français,
  anglais, espagnol, allemand, italien, portugais ou néerlandais, écrit sur demande par l'agent qui
  rédige vos comptes rendus, sans aucun outil. L'original ne change jamais : un choix affiche l'un ou
  l'autre, la traduction est en lecture seule et signalée quand le compte rendu a changé depuis, et la
  copie, le PDF, le Markdown et le Word prennent ce qui est à l'écran. Une réunion confidentielle n'est
  traduite que par l'IA locale (ses traductions n'ont pas encore été mesurées). La transcription et les
  sous-titres ne sont pas traduits.
- **Corriger une action ou une décision** là où elle s'affiche (crayon) : le texte, le responsable et
  l'échéance d'une action, le texte d'une décision, dans l'onglet Compte rendu, dans « Décisions &
  actions », sur un projet et sur une personne. Une action qui n'a jamais été convenue se supprime, et se
  rétablit depuis le message qui suit. Vos corrections restent quand le compte rendu est réécrit, et une
  action supprimée ne revient pas. Aucune IA n'est appelée, cela marche donc sur une réunion
  confidentielle ; les exports, les fichiers `.khairan` et `khairan mcp` montrent la version corrigée.
- **Cocher une action comme faite** sur l'accueil, dans « Décisions & actions », sur un projet ou sur
  une personne : un message le dit, et son « Annuler » remet l'action à sa place.
- **Import d'un enregistrement** : un fichier audio ou vidéo (WAV, MP3, M4A/AAC, MP4/MOV,
  OGG/Opus, FLAC…) devient une réunion : « Importer » → « Un enregistrement audio ou vidéo… » dans la fenêtre Réunions,
  ou le fichier déposé dessus, ou `khairan import <fichier>`. Titre, date, projet, confidentialité et
  contexte sont demandés d'abord ; la transcription se fait sur votre ordinateur dans la langue du
  projet (sinon celle des réglages), intervenants distingués, et peut être annulée. Pas pendant
  l'écoute d'une réunion : importez une fois l'écoute arrêtée. Démarrer l'écoute annule un import
  en cours (une réunion en direct ne se refait pas, un import si) : Khairan le signale, et vous le
  relancez après la réunion. Le fichier n'est ni copié ni
  modifié, et aucun compte rendu n'est rédigé sans votre demande. Sous Linux, Opus et quelques
  autres codecs demandent `ffmpeg` (`sudo apt install ffmpeg` ; le paquet ne l'installe pas). Sous
  macOS, le FLAC dans Ogg et le WebM/Matroska ne sont pas pris en charge.
- **Import d'une transcription** faite par un autre outil : WebVTT (`.vtt`), SubRip (`.srt`), texte
  (`.txt`, une ligne `Nom : phrase` par réplique, horaires facultatifs) ou Markdown (`.md`, gardé comme
  notes de la réunion ; une section « Transcript » ou « Transcription » y est lue comme la
  transcription). « Importer » → « Une transcription… » dans la fenêtre Réunions, ou le fichier déposé
  dessus, ou `khairan import <fichier>`. Les intervenants gardent leur nom, `Me` (ou `Moi`) c'est vous ;
  la réunion n'a pas d'audio. Un fichier Markdown dont l'en-tête donne un `id` n'est importé qu'une
  fois. Aucun compte rendu n'est rédigé sans votre demande.
- **Import de plusieurs transcriptions, ou de votre historique Granola** (expérimental) : un dossier
  de fichiers de transcription (sous-dossiers compris), comme les fichiers Markdown qu'écrivent les
  outils d'export de Granola, ou le fichier CSV que Granola envoie depuis Réglages → Profil →
  « Generate CSV » (titre, date, participants, vos notes et le résumé de Granola comme notes de la
  réunion, la transcription quand l'export la contient). « Importer » → « Un dossier de transcriptions ou un export Granola… » dans la fenêtre Réunions
  liste ce qui a été trouvé et laisse choisir, ou déposez le `.csv` sur la fenêtre, ou
  `khairan import <dossier ou export.csv>`. Les notes déjà importées sont reconnues par leur
  identifiant Granola et ignorées. Khairan ne lit pas les fichiers de Granola (chiffrés) et ne se
  connecte pas à son service : seulement ce que vous avez exporté, sur votre ordinateur.
- **Réécouter une réunion** (facultatif, désactivé par défaut) : activez « Conserver l'audio de
  la réunion » avant ou pendant l'écoute (ou pour toutes les nouvelles réunions dans Réglages →
  Confidentialité), puis cliquez une phrase de la transcription pour l'entendre : lecture/pause,
  ±5 s, vitesse. Une seule piste compacte (votre micro et l'appel mélangés, environ 11 Mo par
  heure), apartés coupés, conservée sur cet ordinateur seulement : jamais dans un export, un
  fichier `.khairan`, le serveur MCP ou un compte rendu, et jamais pour une réunion confidentielle.
  « Supprimer l'audio » sur la page de la réunion ; il part aussi avec la réunion (quand elle quitte
  la corbeille) et avec la durée de conservation des transcriptions. Les phrases reçues dans un fichier `.khairan` fusionné
  n'ont pas d'audio. Prévenez les participants que la réunion est enregistrée.
- **Commandes vocales** : « *OK Khairan, cherche les erreurs Datadog sur ms-booking depuis
  hier* », reconnues même en pleine phrase, en français ou en anglais, ou en aparté (⌃⌥Espace maintenu ; sous Linux,
  Ctrl+Alt+Espace en bascule). Réponse courte en notification, réponse complète et sourcée
  dans l'app. Avec Claude Code, l'agent peut s'appuyer sur **vos skills** (Jira, Datadog,
  code…), toujours en lecture seule.
- **Compte rendu** : décisions, actions qui / quoi / échéance, questions ouvertes, points
  techniques, vos notes. Les apartés n'y figurent jamais.
- **Bloc-notes pendant la réunion** : tapez vos notes sur l'écran En direct pendant que Khairan
  écoute (ou dans l'îlot sur macOS). Chaque ligne est placée sur la chronologie de la
  transcription et enregistrée au fil de la frappe ; « Marquer ce moment » (⌘⇧M sur l'écran En
  direct, ⌃⌥M partout) ajoute une ligne sans rien taper ; sur
  l’écran En direct, le curseur s’y place : ce que vous tapez ensuite est son libellé (sauf si vous
  écrivez dans un autre champ). Le compte rendu suit vos titres et vos listes, donne plus de poids à vos notes et cite sous « Mes notes » le passage auquel chacune se
  rapporte. Les notes tapées pendant un aparté n'y figurent pas. Elles sont dans les exports
  Markdown et PDF, les fichiers `.khairan` (avec la transcription) et la recherche.
- **IA locale pour les comptes rendus et la reformulation de notes** (facultative, prise en charge en 1.0 ; les mesures sont dans
  [`docs/local-model.md`](docs/local-model.md)) : un modèle qui tourne
  sur votre ordinateur rédige les comptes rendus, les traduit et reformule vos notes sur demande (bouton « Reformuler », notes confidentielles comprises), sans connexion ni abonnement. Une note trop longue pour lui est refusée avec un message, jamais reformulée en partie. Réglages → Agent IA
  → IA locale propose un catalogue de modèles (rapide, équilibré, meilleure qualité) avec leur
  taille de téléchargement, la mémoire nécessaire, leurs langues et leur licence, et ceux que
  cet ordinateur peut faire tourner avec une estimation du temps par réunion. Le modèle conseillé
  pour cet ordinateur vient en premier : un modèle que Khairan a testé, quand cet ordinateur peut le
  faire tourner, car un modèle mesuré est un meilleur conseil qu’un modèle jamais essayé. Un modèle
  pas encore testé est signalé comme tel ; téléchargez celui que vous voulez (rien n'est téléchargé à l'installation), supprimez-le quand vous voulez. Elle
  ne fait que rédiger et traduire les comptes rendus et reformuler les notes : comme agent par défaut, questions, vérification avec le code et les outils,
  vérification des actions, état des projets et préparation des réunions sont grisés (choisissez
  un agent IA pour « Recherches » et « Notes » pour les garder). Elle tourne après la réunion,
  avec une priorité plus basse que la transcription.
- **Contexte et documents** : texte libre et documents joints (PDF, Excel, CSV, Word,
  Markdown… ; pas de PDF chiffré) pour orienter le compte rendu ; une section « ⚠️ Changements
  importants » signale ce qui contredit le contexte. Le compte rendu est rédigé quand vous le
  demandez. Réglages → Comptes rendus permet de le faire rédiger seul, tout de suite ou après un
  délai qui laisse le temps de les ajouter.
- **Préparation des réunions** : réunions à venir (prévues dans Khairan ou lues dans le
  calendrier : Calendrier de macOS ; sous Linux, GNOME Agenda / Evolution, comptes en ligne
  Google ou Microsoft 365, ou fichiers et adresses `.ics`), participants invités pour nommer les intervenants, et préparation
  guidée par l'IA (quelques questions, puis un contexte rédigé). Démarrer l'écoute à l'heure
  prévue reprend la réunion préparée.
- **Notes avant une réunion** : écrivez ce que vous voulez dire, demander ou vérifier sur la page
  d'une réunion prévue (« Préparer », dans Aujourd'hui ou Réunions, s'ouvre directement dessus).
  Quand l'écoute démarre, elles sont les premières lignes du bloc-notes, marquées « avant », et le
  compte rendu dit ce que chacune est devenue. Une réunion jamais écoutée les garde. « Associer à
  une réunion prévue… », dans le menu d'une note, cite cette note en tête. Écrire des notes ne
  démarre jamais l'écoute.
- **Points à aborder** : une case à cocher (`- [ ] …`) dans ces notes est un point à aborder, les
  lignes en retrait dessous étant ses détails. Cochez-la pendant la réunion, la page « En direct » les compte. Le compte rendu dit lesquels ont
  été abordés, dans une carte « Points prévus » que vous pouvez corriger, et « Reporter » porte ceux
  qui restent sur une prochaine réunion, sur un clic seulement. La carte reste dans Khairan : elle
  n'est ni dans le texte du compte rendu, ni dans les exports, ni dans les fichiers partagés.
- **Projets** : regroupez les réunions à la main (comité hebdomadaire, suivi d'un client…) et
  retrouvez au même endroit leurs réunions, comptes rendus, actions en attente et décisions.
  Chaque projet a un contexte de base (texte et documents de référence) et un format de compte
  rendu repris pour chacune de ses réunions ; choisissez le projet en démarrant l'écoute
  (Khairan présélectionne le plus probable ; aussi depuis la barre de menus et ⌘K) ou après, et
  filtrez réunions et actions par projet. Les réunions récurrentes déjà dans
  l'historique sont suggérées comme projets, à relire avant tout rattachement. Un projet peut
  fixer la langue de ses réunions (un client anglophone, par exemple) : transcription,
  retranscription et compte rendu. Chaque compte rendu d'un projet commence par « Depuis la
  dernière fois » : ce que sont devenues les actions et questions laissées ouvertes par les
  réunions précédentes (une action reprise en réunion n'est pas dupliquée). Régénérer un compte
  rendu garde votre avancement sur ses actions : celles cochées faites (même reformulées), celles
  notées pendant l'écoute, et une échéance qu'une réunion suivante a déplacée. Un projet peut
  aussi restreindre les réglages de Khairan pour ses réunions : dossiers lisibles et connecteurs,
  vérification avec le code et les outils, conservation plus courte des transcriptions, ou toutes confidentielles. Il peut
  aussi utiliser un autre agent, modèle ou niveau de réflexion par usage (recherches, compte
  rendu, notes). Un projet s'exporte en modèle TOML et s'importe sur un autre ordinateur ou chez
  un collègue (sans dépôts, connecteurs ni documents ; l'import ne change jamais l'agent utilisé), et tout un projet s'exporte en un seul
  document Markdown (contexte, état, actions, décisions et tous les comptes rendus). Deux projets
  peuvent être fusionnés en un seul (un projet confidentiel, seulement dans un autre projet
  confidentiel), et la Recherche peut se limiter à un projet (la question à
  l'IA aussi). Pendant l'écoute d'une réunion de projet, « *Khairan, où en est l'action sur le verrou
  de créneau ?* » répond à partir des actions en attente du projet (avec leur vérification), de
  ses décisions valables et de son état.
  L'agent peut vérifier les actions en attente d'un projet, en lecture seule, dans ses dépôts
  et connecteurs : pour chacune, il propose un état avec sa preuve (changement fusionné, ticket
  fermé…), que vous confirmez ou écartez. Khairan ne ferme jamais une action tout seul.
  À la demande, l'agent rédige aussi un état du projet (où il en est, points d'attention,
  prochaines étapes), tenu à jour après chaque nouveau compte rendu et oublié quand une de ses
  réunions devient confidentielle, est supprimée (mise à la corbeille comprise) ou change de projet (jusqu'au compte rendu
  suivant). Les actions en attente et les décisions de cette réunion ne sont plus envoyées non
  plus ; ce que disent déjà les comptes rendus enregistrés d'autres réunions y reste, sauf si vous
  les régénérez, et une échéance qu'elle a donnée à l'action d'une autre réunion reste aussi. L'agent peut aussi proposer une mise
  à jour du contexte de base, appliquée seulement si vous l'acceptez. Quand une réunion prend une
  décision qui en remplace une plus ancienne du projet, le compte rendu le signale et l'ancienne
  décision apparaît comme remplacée (vous pouvez indiquer qu'elle tient toujours). La série d'une
  réunion récurrente du calendrier peut être rattachée à un projet : ses prochaines occurrences le
  rejoignent d'elles-mêmes. Tant qu'un projet n'a
  aucune réunion, sa page propose la suite : démarrer l'écoute, rattacher des réunions, écrire une
  note, ou préparer son contexte de base avec quelques questions facultatives (objectif,
  interlocuteurs, échéances, vocabulaire, points d'attention). Avant une réunion, la page du projet et la
  préparation d'une réunion prévue affichent un brief : actions ouvertes (en retard d'abord, avec
  la vérification de l'agent), décisions de la dernière réunion et questions restées ouvertes.
  Quand l'écoute démarre dans une réunion d'un projet, une notification rappelle ses actions en
  retard. La page du projet permet aussi de poser une question à l'IA sur ses seules réunions
  (« qu'a-t-on décidé pour l'export ? »).
- **Formats de sortie** : standard, daily, point client, atelier, arbitrage, mail de synthèse,
  message Slack/Teams, et vos propres formats enregistrés sur l'ordinateur, écrits à la main
  ou déduits d'un compte rendu que vous aimez. Une réunion récurrente reprend le format choisi
  la dernière fois.
- **Vérification avec le code et les outils** (la « corrélation » dans le code ; désactivée, à la
  demande ou automatique) : le compte rendu est croisé avec vos dépôts et connecteurs.
- **Quota de l'IA épuisé** : quand la limite de votre abonnement est atteinte, le compte rendu (et
  la vérification avec le code et les outils, l'état du projet, la vérification des actions) n'est pas perdu : il attend,
  toujours « en préparation », et repart seul à l'heure de réinitialisation donnée par l'agent
  (sinon après 15 min, 30 min, 1 h, puis toutes les 2 h), avec une notification claire et
  « Réessayer maintenant » sur la page de la réunion. Une question posée pendant une réunion échoue
  tout de suite avec un message clair. La transcription reste sur votre ordinateur, et rien n'est
  envoyé à un autre agent dans votre dos : la page de la réunion propose « Utiliser Codex pour ce
  compte rendu » parmi vos autres agents installés (cette fois seulement), et Réglages → Agent IA →
  « Agent de secours si le quota est épuisé » (désactivé par défaut) confie ces tâches à l'agent
  choisi. Jamais pour une réunion ou un projet confidentiel, et toujours avec la même politique en
  lecture seule.
- **Agent IA absent** : quand l'agent choisi pour les comptes rendus n'est pas installé, la
  transcription est conservée et la page de la réunion propose Réglages → Agent IA, vos autres
  agents installés pour ce compte rendu, ou l'IA locale. Rien n'est envoyé à un autre agent sans
  votre clic.
- **Exports** : copie mise en forme pour Teams/Slack/mail, Markdown, PDF, fichier Word (`.docx` :
  le compte rendu, les actions en tableau, vos notes, sans la transcription) qu'un collègue peut
  modifier, transcription `.txt`, sous-titres `.srt` / `.vtt`, et un fichier `.khairan` pour un
  autre utilisateur de Khairan (ci-dessous).
- **Extraits** : gardez seulement le moment important d'une réunion. Dans la transcription,
  « Choisir un passage » met une case à cocher devant chaque phrase (Espace en coche une,
  Maj+Espace toutes celles depuis la dernière cochée, Échap quitte) ; tapez un titre ou un
  commentaire facultatif puis « Enregistrer comme extrait ». Un moment marqué du bloc-notes en
  devient un aussi (son bouton dans la section Notes : les phrases dites 30 s avant et après, son
  libellé pour titre). Les apartés ne peuvent jamais être choisis. Les extraits sont listés
  dans la section « Extraits » de la réunion et dans l’onglet « Extraits » du projet, et la
  Recherche les trouve par leur titre. Chacun se copie ou s'enregistre en texte avec sa ligne de contexte
  (« Comité hebdomadaire, 12 mars 2026, 10:42–10:44 »), en Markdown, ou en fichier `.khairan` (une
  courte réunion qui ne contient que ses phrases, protégeable par un mot de passe ; le
  destinataire l'ouvre comme tout fichier de réunion), se renomme ou se supprime. Quand l'audio
  de la réunion est conservé sur cet ordinateur, « Exporter l'audio… » enregistre aussi le passage
  en court fichier audio (`.m4a` sur macOS, `.ogg` sur Linux), seulement à votre demande et là où
  vous le choisissez : les apartés n'y sont jamais, et il n'est jamais mis dans le fichier `.khairan`.
  Un extrait pointe vers ses phrases au lieu de les copier : une phrase retranscrite ou un intervenant
  renommé s'y voit. Supprimer une réunion masque ses extraits avec elle jusqu'à ce qu'elle quitte la
  corbeille ; la rendre confidentielle les supprime, et
  une réunion confidentielle n'en a aucun. Rien n'est envoyé nulle part : vous transmettez
  vous-même le texte ou le fichier.
- **Chapitres et extraits suggérés** : le compte rendu découpe aussi la réunion en sujets, sans
  appel d'IA de plus (même agent, même politique). La transcription affiche alors une courte table
  des matières et un titre à chaque chapitre ; un clic y mène, et lit l'audio à partir de là quand
  il est conservé. Les chapitres figurent dans les exports Markdown et PDF de la transcription et
  dans les fichiers `.khairan`, suivent le compte rendu (réécrit : nouveaux chapitres ; modifié à la
  main : les mêmes), et un chapitre dont la phrase est supprimée disparaît. Le compte rendu propose
  aussi des extraits pour les moments où ses décisions et actions ont été prises : « Garder »
  l'enregistre comme extrait, « Écarter » l'abandonne, et rien ne devient un extrait sans vous. Les
  apartés ne sont jamais dans un chapitre ni dans une suggestion. Une réunion confidentielle n'a de
  chapitres que de l'IA locale, et jamais d'extrait suggéré.
- **Comptes rendus sourcés** : chaque décision et action d'un compte rendu renvoie aux phrases
  d'où elle vient, sans appel IA supplémentaire. Dans la section Compte rendu, ▶ les fait écouter
  quand l'audio est gardé et « Voir dans la transcription » ouvre la transcription sur elles,
  surlignées ; les pages Décisions & actions et projet y renvoient aussi. Une décision n'en a que
  si sa ligne garde le texte du compte rendu ; modifier le compte rendu à la main les garde, le
  rédiger à nouveau les remplace.
- **Partager une réunion avec un autre utilisateur de Khairan** : dans le menu d'export d'une
  réunion, « Partager en fichier Khairan… » demande si la transcription en fait partie, puis
  enregistre un fichier `.khairan` (compte rendu avec ses liens https vers le code et les outils,
  décisions, actions avec leur vérification, noms des participants et, si demandé, la transcription
  sans les apartés). En option, « Protéger par un mot de passe » chiffre le fichier (8 caractères
  au moins ; il ne peut pas être récupéré : transmettez-le au destinataire par un autre moyen que
  le fichier). La personne qui le reçoit double-clique dessus (macOS et Linux, aussi quand
  Khairan est déjà lancé) ou passe par Réunions → « Importer » → « Un fichier Khairan… » (et saisit le mot de
  passe d'un fichier protégé) : une fenêtre montre
  ce qu'il contient (titre, date, nom de l'expéditeur tel qu'il l'a saisi, nombres, transcription
  ou non) et propose une nouvelle réunion (projet, confidentielle ou non) ou « Fusionner avec une
  réunion existante » : votre réunion du même moment est présélectionnée, ou vous choisissez une de
  vos réunions récentes (recherche par titre). Une fusion réunit les deux transcriptions dans l'ordre
  du temps sans les phrases entendues des deux côtés (les vôtres sont gardées), ajoute les
  décisions, actions et liens que vous n'avez pas encore, ne retire rien, garde le titre, le projet
  et la confidentialité de votre réunion, puis rédige un nouveau compte rendu comme « Régénérer »
  (seulement par l'IA locale pour une réunion confidentielle). Rien n'est écrit avant « Importer » ou
  « Fusionner ». Un fichier déjà importé ou fusionné ouvre sa réunion ; un export plus récent
  propose la mise à jour (pour un fichier fusionné : seul son nouveau contenu est ajouté). Même
  chose en ligne de commande : `khairan export <id> --format khairan [--transcript]
  [--password-file <fichier>]`, `khairan import <fichier>.khairan [--update] [--merge-into <id de
  réunion>] [--password-file <fichier>]` (le mot de passe sur la première ligne du fichier, jamais
  sur la ligne de commande). Un fichier `.steno` de Sténo 1.x s'ouvre et s'importe de la même façon, double-clic compris.
  Jamais une réunion confidentielle ; rien n'est envoyé nulle part, vous transmettez le fichier
  vous-même.
- **Partager tout un projet** : sur la page d'un projet, « Partager le projet (fichier Khairan)… »
  enregistre un seul fichier `.khairan` avec le modèle du projet (contexte de base, format, langue,
  réglages ; ni dépôts, ni connecteurs, ni documents) et ses réunions comme ci-dessus,
  transcriptions comprises si demandé, protégé par un mot de passe en option. Les réunions
  confidentielles sont laissées de côté et nommées avant l'écriture du fichier ; un projet
  confidentiel ne peut pas être partagé. La personne qui le reçoit l'ouvre comme un fichier de
  réunion : une fenêtre montre le projet, ses réunions (celles déjà présentes signalées),
  l'expéditeur, et propose de créer un nouveau projet (son modèle n'élargit jamais ses propres
  réglages) ou d'ajouter les réunions à un projet existant, confidentiel ou non. Une réunion déjà
  présente n'est pas dupliquée ; un export plus récent est proposé en mise à jour ; un second
  fichier du même projet va dans le projet où est allé le premier. Un fichier de projet va dans un
  projet nouveau ou existant ; ses réunions ne sont pas fusionnées une à une avec des réunions
  existantes (seul un fichier de réunion l'est). En ligne de commande :
  `khairan export-project <id> [--transcript] [--password-file <fichier>] [--out <dossier>]`, et
  `khairan import` pour les deux sortes de fichiers.
- **Mettre plusieurs réunions dans un projet d'un coup** : cochez-les dans la liste Réunions, puis
  « Projet… », ou utilisez « Rattacher des réunions… » sur la page d'un projet pour chercher, par
  titre ou par date, celles qui n'en ont pas. Un projet confidentiel est d'abord confirmé, avec le
  nombre de réunions qu'il rend confidentielles. Les comptes rendus déjà rédigés ne sont pas
  refaits : le message le dit.
- **Sélectionner plusieurs réunions ou projets pour les partager ou les supprimer d'un coup** :
  une case à cocher sur chaque ligne des listes Réunions et Projets, « Tout sélectionner » pour
  les lignes affichées (après recherche et filtres), Échap pour tout désélectionner. « Partager… »
  enregistre un fichier `.khairan` par réunion (ou par projet, avec ses réunions), tous dans un même
  `.zip` : vous choisissez une seule fois si les transcriptions y vont, et pouvez donner un mot de
  passe pour tous les fichiers ; les réunions confidentielles, prévues ou en cours d'écoute et les
  projets confidentiels sont laissés de côté et nommés avant l'écriture de l'archive. Le
  destinataire ouvre le `.zip` par Réunions → « Importer » → « Un fichier Khairan… » : une fenêtre liste
  chaque réunion ou projet qu'il contient (ceux déjà là sont signalés) et importe les nouveaux en
  un clic, les réunions dans le projet de son choix ou aucun, chaque projet dans un nouveau projet
  ou celui où il est déjà allé. La fusion reste une action fichier par fichier. Un double-clic sur
  un `.zip` ouvre l'outil d'archives du système ; chaque fichier `.khairan` qu'il contient s'ouvre
  aussi seul. « Supprimer… » : une seule confirmation dit combien seront supprimés et nomme, avec
  la raison, ceux qui sont laissés de côté : une réunion en cours d'écoute ou pas encore eue ; pour
  les projets, le même choix que pour un seul (garder leurs réunions, sans projet, ou les supprimer
  aussi), et un projet dont une réunion est en cours d'écoute est laissé de côté quand ses réunions
  seraient supprimées. Les réunions vont à la corbeille (ci-dessous) ; les projets, avec leur
  contexte et leurs documents, sont supprimés définitivement. Même chose en ligne de commande
  (`meetings delete` supprime définitivement) : `khairan
  export-selection --meetings <id>… | --projects <id>… --out <dossier> [--transcript]
  [--password-file <fichier>]`, `khairan import <fichier>.zip`, `khairan meetings delete <id>… [--yes]`.
- **Une réunion supprimée reste 30 jours dans la corbeille** : depuis sa page, un clic droit, une
  sélection, « Récents » ou avec son projet, sans question pour une seule mais avec « Annuler » dans
  le message (un compte rendu en cours de rédaction est abandonné, et « Annuler » le relance).
  « Corbeille » en bas de Réunions les liste avec le jour de leur suppression et les jours
  restants : « Restaurer » (sans son projet s'il a été supprimé), « Supprimer définitivement » et
  « Vider la corbeille », qui effacent tout de suite et pour de bon la transcription, le compte
  rendu et l'audio conservé. Rien ne lit une réunion dans la corbeille ; la durée de conservation
  choisie dans les Réglages continue de s'y appliquer.
- **Étiquettes** : donnez à une réunion vos propres étiquettes (« recrutement », « à relire »…)
  sous son titre, ou ajoutez et retirez-en une sur chaque réunion sélectionnée avec le bouton
  étiquette de la barre de sélection de la liste Réunions ; les étiquettes déjà utilisées sont suggérées pendant la saisie, et la
  casse ne fait pas deux étiquettes. La liste Réunions (Filtres) et la Recherche n'affichent que les
  réunions qui portent une étiquette. Les étiquettes vont dans l'en-tête `tags` du coffre de notes,
  dans le fichier `.khairan` d'une réunion (l'importer ajoute les étiquettes de l'expéditeur, que vous
  pouvez retirer) et dans `search_meetings` de `khairan mcp` (un filtre `tag`). Vous seul les tapez :
  l'IA n'en propose jamais. Une réunion confidentielle garde ses étiquettes sur cet ordinateur et
  reste hors de `khairan mcp` et des exports, comme avant.
- **Personnes** : le nom d'un participant, sous le titre d'une réunion ou dans la Recherche, ouvre
  sa page : ses réunions, tous projets confondus (la plus récente d'abord), les actions qu'il doit
  encore (celles en retard d'abord) et les décisions de ces réunions. Elle est réunie sur cet
  ordinateur à partir des invités du calendrier, des intervenants nommés et des responsables
  d'actions, sans appel à une IA, sans photo ni recherche ailleurs. Le même nom écrit autrement
  (« L. Martin ») se réunit à la main avec « Même personne qu'un autre nom… », et se sépare d'un
  clic. Les réunions confidentielles y figurent (la page reste sur l'ordinateur) ; `khairan mcp` ne
  donne pas cette page.
- **Historique** : recherche plein texte, décisions et actions, questions en langage naturel,
  et serveur MCP `khairan mcp` (lecture seule) pour vos agents, qui expose aussi les projets (état,
  actions en attente avec leur vérification, décisions valables), vos extraits et vos notes hors réunion
  (`list_notes`, `get_note`, avec leur dossier), et filtre chaque outil par projet et les notes par
  dossier. Vos demandes à l’IA et leurs réponses sont listées dans la Recherche tant que le champ
  est vide (les dernières d’abord, par projet), aussi depuis « Tout voir » dans le panneau de la
  barre de menu.
- **Aujourd’hui** : Khairan s'ouvre sur « Aujourd’hui » (premier dans la barre latérale, puis Notes,
  Réunions, Projets, Décisions & actions, En direct et Réglages, ⌘1 à ⌘7). Il liste dans l'ordre
  du temps les réunions, les notes et les événements du calendrier du jour, avec une ligne
  « maintenant », un champ pour écrire tout de suite, cinq actions ouvertes (celles en retard
  d'abord, signalées comme telles) et les notes récentes. « Nouvelle note » (⌘N) est en haut de la barre latérale, et « Récents » y mélange les
  dernières notes et réunions.
  **La note du jour** : à côté du champ, « Note du jour » (le choix au départ) ou « Nouvelle note » ;
  le dernier choix est gardé sur cet ordinateur. Avec « Note du jour », Entrée ajoute une ligne
  précédée de l'heure à la fin de la note d'aujourd'hui et vous restez sur l'accueil ; la note est
  créée à sa première ligne, avec pour titre la date (vous pouvez la renommer). C'est une note comme
  les autres (recherche, étiquettes, projet, confidentialité, historique, export) : ce que vous y
  choisissez vaut pour la note entière. Dans « La journée », une carte en montre les trois dernières
  lignes et l'ouvre ; confidentielle, elle n'en montre aucune. Avec « Nouvelle note », Entrée crée
  une note séparée et l'ouvre.
  **Les jours précédents** : dans « Notes », les notes du jour sont rassemblées derrière une ligne,
  « Notes du jour », après les notes épinglées, avec leur nombre et le jour de la dernière ; elle
  s'ouvre par mois, cinq jours d'abord, et reste comme vous l'avez laissée. La recherche les trouve
  toujours une par une, un filtre compte celles qu'il garde, une note épinglée est avec les
  épinglées. Au-dessus d'une note du jour ouverte, des flèches vont aux jours précédents et suivants
  qui en ont une, avec « Aujourd'hui » et « Jours précédents » (les sept derniers) ; se déplacer ne
  crée rien. L'accueil propose « Notes des jours précédents » dès qu'il y en a.
  Ce que vous tapez dans le champ y reste en brouillon, sur cet
  ordinateur seulement, même si la fenêtre se ferme ou si Khairan redémarre, jusqu'à ce qu'Entrée
  l'envoie ; Échap l'efface, et « Rétablir le brouillon » dans le message qui s'affiche le
  ramène. Un brouillon n'est pas encore une note : il n'a pas d'interrupteur « Confidentielle ».
  Tant qu'il n'y a ni note ni réunion, une carte dit par où commencer (voir un
  exemple de réunion, écrire une note, écouter une réunion, en importer une, afficher votre
  calendrier), jusqu'à ce que vous la masquiez. L'exemple est une réunion inventée, montrée sur la
  page d'une réunion, en lecture seule, où chaque décision et chaque action mène à ce qui s'est dit ;
  rien n'en est enregistré ni envoyé. Les actions ouvertes et les notes récentes n'apparaissent que lorsqu'il y en a.
  Rien ne démarre seul : l'écran n'écoute pas, n'appelle pas l'IA et
  ne demande l'accès au calendrier que si vous cliquez sur le bouton de cette carte. Réduire la barre latérale (⌘\, Ctrl+\ sous Linux et
  Windows, ou le bouton) laisse un étroit rail d’icônes (recherche, nouvelle note, sections,
  écoute) au lieu de la masquer.
- **Notes hors réunion** : la section « Notes » (deuxième dans la barre latérale, après
  « Aujourd’hui ») garde ce qui n'est pas une réunion : un titre, un texte Markdown enregistré au
  fil de la frappe (et quand vous quittez ou redémarrez Khairan) et mis en forme sur place (aperçu en
  direct), avec une barre de mise en forme (dans un panneau étroit, ses boutons les moins utilisés sont dans un menu « … »), ⌘B / ⌘I / ⌘K / ⌘E (Ctrl sous Linux et Windows), des
  listes qui continuent avec Entrée et s'imbriquent avec Tab (un élément numéroté sous celui du
  dessus aussi ; Maj-Tab le ramène), ⌘↵ (Ctrl+Entrée) pour cocher ou décocher la tâche de la ligne
  courante, et un menu `/` (pas dans le code ; son séparateur laisse une ligne vide sous une ligne
  de texte, qui deviendrait sinon un titre), vos étiquettes (la même liste que pour les réunions), un projet facultatif et un interrupteur « Confidentielle ». Une note d'un projet
  confidentiel est confidentielle, et le reste si le projet est supprimé, déplacé ou rendu public.
  La recherche, ⌘K (par le titre ou le texte), le filtre par étiquette et les pages de projet les
  trouvent, et « Exporter en
  Markdown » en enregistre une dans un fichier. Le menu « ⋯ » d'une note la copie mise en forme pour
  un mail, Teams ou Slack (« Copier le texte ») ou en Markdown, et l'imprime ou l'enregistre en PDF ;
  copier une sélection dans l'éditeur donne du texte mis en forme à ces endroits et du Markdown dans
  un champ de texte brut (au-delà de 100 000 caractères, seulement le Markdown). Dans la copie ou
  l'impression d'une note entière, une référence part sous le nom actuel de ce qu'elle désigne (tel
  que tapé dans une note publique s'il est confidentiel), un extrait intégré avec ses phrases, un
  fichier joint sous son nom de fichier, et les images ne sont montrées que sur le papier. La conservation ne supprime jamais les notes ;
  « Tout supprimer » si. Votre agent lit les notes non confidentielles par `khairan mcp`
  (`list_notes`, `get_note`). Enregistrer une note ne refait que ce qui a changé, et le menu `[[` ne
  lit jamais le texte des notes ; le menu `@` lit une fois les personnes de vos réunions, puis à
  nouveau seulement après un changement. La liste des notes en charge 50 à la fois, et la page d'un
  projet 100, avec « Afficher les notes plus anciennes » ; une recherche montre les 200 notes qui
  correspondent le mieux. Les listes montrent le début de chaque note en texte simple, sans ses
  marques Markdown, la dernière modifiée en premier, même après un changement d'heure ou un
  changement de fuseau horaire. Une note confidentielle ne montre jamais son texte dans une liste
  (Notes, notes d'un projet, Aujourd’hui, Récents) : seulement son titre, ou « Note confidentielle »
  si elle n'en a pas ; la Recherche montre toujours le passage qui correspond à ce que vous avez
  cherché. Une note est enregistrée 400 ms après la dernière touche ; au-delà de 100 000 caractères,
  l'attente s'allonge, jusqu'à 1,5 s à partir de 500 000. Quand on tape sans pause, elle est tout de
  même enregistrée toutes les 5 secondes. Quitter la note l'enregistre toujours aussitôt. Si un
  enregistrement échoue, la note le dit (« Pas enregistrée », avec « Réessayer »), garde son texte
  et réessaie seule après 5 s, 15 s puis chaque minute ; la quitter à ce moment demande d'abord
  confirmation. Le texte d'une note est limité à 1 Mo : au-delà de 90 %, la note indique sa taille,
  et une note trop longue n'est pas enregistrée tant qu'elle n'est pas raccourcie. Une note
  supprimée ailleurs pendant qu'elle est ouverte le dit aussitôt, n'enregistre plus rien et peut
  être recréée avec le texte qu'elle affichait. Une modification faite ailleurs (une autre
  fenêtre, un autre onglet `khairan serve`) n'est jamais écrasée sans demander : chaque note a une
  révision, et un enregistrement fait sur une révision plus ancienne est refusé. Une modification
  venue d'ailleurs s'affiche aussitôt dans un champ que vous ne modifiez pas, et dans celui où vous
  êtes quand vous le quittez ou revenez à la fenêtre ; si vous y aviez déjà tapé, la note affiche
  « Modifiée ailleurs · ce que vous avez écrit n'est pas enregistré », n'enregistre plus, garde
  votre texte et propose « Garder ma version » (écrite par-dessus l'autre) ou « Prendre l'autre
  version » (demande d'abord : votre texte est alors perdu). La quitter à ce moment demande d'abord
  confirmation. Une modification faite ailleurs seulement sur ses étiquettes, son projet ou sa
  confidentialité ne demande jamais rien. Dans une très longue note, la mise en forme au-delà
  d'environ 20 000 caractères d'un même paragraphe s'affiche en texte brut, mais les références
  restent des pastilles.
  Un tableau Markdown s'affiche en tableau (en-tête, cellules, alignement), et en Markdown tant que
  le curseur y est ; un clic dans une cellule la modifie.
  Un bloc de code qui nomme son langage (` ```rust `, ` ```ts `, ` ```python `, ` ```json `,
  ` ```bash `, ` ```sql `… une quarantaine de langages) est coloré, dans des couleurs adaptées aux
  apparences claire et sombre, et un bouton « Copier » sur sa première ligne copie son code. La
  coloration d'un langage est chargée depuis l'app la première fois qu'une note l'utilise : rien
  n'est téléchargé, rien dans le bloc n'est exécuté, et le texte de la note comme ses exports restent
  tels qu'écrits. Un bloc sans langage, d'un langage inconnu ou de plus de 50 000 caractères reste
  d'une seule couleur.
  Une note peut citer d'autres contenus : tapez `[[` pour citer une note, ou `@` pour citer une
  réunion, un extrait, une personne, un projet, une action ou une décision, puis choisissez-la dans
  le menu (filtre par type avec Alt-← / Alt-→). Le menu trouve les contenus anciens comme les
  récents : il parcourt toutes les réunions, tous les extraits, toutes les actions et décisions,
  quel qu'en soit le nombre. La référence s'affiche en pastille avec le titre actuel de la cible
  (un titre très long, comme le texte d'une action, coupé à 240 caractères), et un clic l'ouvre
  (⌘-clic ou Ctrl-clic pour la modifier à la place). `[[`
  crée aussi une note à la volée quand aucune ne correspond, et la cite même si vous quittez la page
  avant qu'elle n'existe. Une cible supprimée reste dans le texte, barrée, et une nouvelle réunion,
  prévue ou importée, ne reprend jamais son adresse. « Mettre à jour les titres », dans le menu de la
  note, réécrit les libellés avec les titres actuels ; rien d'autre ne les réécrit.
  Une case dont la ligne commence par une action est la tâche de cette action : elle indique si
  l'action est faite, où que vous l'ayez cochée, et la cocher dans la note la fait. L'export, la
  copie et `khairan mcp` écrivent cet état ; les fichiers d'un dossier lié gardent le texte tel
  qu'il est écrit. Dans le menu `/`, « Actions de la réunion… » et « Mes actions ouvertes »
  insèrent de telles listes.
  « Cité dans » liste les notes qui citent ce que vous consultez, les plus récemment modifiées
  d'abord, avec la ligne qui le cite : en bas d'une note, sous le compte rendu d'une réunion (notes
  citant la réunion, ses actions, décisions ou extraits), sur la page d'une personne (sous toutes
  les graphies fusionnées) et dans l'onglet Notes d'un projet ; chaque extrait d'une réunion indique
  combien de notes le citent. Une note confidentielle n'y figure que par son titre. Cette liste
  reste sur cet ordinateur : ni `khairan mcp` ni l'agent ne la voient.
  Les notes existantes s'importent depuis un fichier `.md`, `.markdown` ou `.txt`, un dossier
  (coffre Obsidian, export Markdown Notes Apple, Bear, Notion ou Joplin) ou une archive `.zip`
  depuis le menu `⋯` de la page Notes (« Importer des notes… ») : titres, dates, étiquettes, dossiers,
  liens entre notes importées et pièces jointes sont conservés, aperçus avant toute écriture, et un
  second import des mêmes fichiers ne crée aucun doublon (un fichier modifié est importé comme
  nouvelle note, et un fichier dont la note est dans la corbeille est importé à nouveau). Les
  notes vont où vous voulez dans le même arbre de projets et de dossiers que la barre latérale :
  « Sans projet », la racine d'un projet ou n'importe quel dossier, ses sous-dossiers recréés
  dedans (le dossier ou le projet affiché par la liste est proposé d'office ; ou « Importer des
  notes ici… » dans le menu de l'arbre des dossiers). Un import de dossier lit au plus 512 Mo,
  comme une archive `.zip`. Tout reste local, sans appel d'IA.
  Un projet ou un dossier de notes peut aussi rester synchronisé avec un dossier du disque, comme un
  coffre Obsidian : « Synchroniser avec un dossier… » dans le menu de l'arbre des dossiers, ou
  « Garder synchronisé avec ce dossier » à l'import d'un dossier (un dossier de notes à son nom est
  alors créé dans la destination). Chaque note devient un fichier Markdown de ce dossier
  (`/home/demo/Coffre/Plans/Budget.md` pour la note « Budget » du dossier « Plans ») et chaque
  fichier Markdown du dossier devient une note ; une note enregistrée dans Khairan réécrit son
  fichier quelques secondes plus tard, et les modifications faites dans le dossier (dans un autre
  éditeur, après un `git pull`) sont prises en compte en quelques secondes tant que Khairan tourne,
  et à son prochain démarrage pour celles faites pendant qu'il était fermé. Khairan ne lance jamais
  git : quand le dossier est dans un dépôt git, la fenêtre prévient que les notes écrites là peuvent
  être publiées par vos propres outils. Les notes confidentielles ne sont jamais écrites dans le
  dossier (une note devenue confidentielle voit son fichier retiré, mais un historique git ou une
  sauvegarde peut en garder des versions antérieures), et un projet confidentiel ne peut pas être
  synchronisé (un projet devenu confidentiel met son lien en pause). Une note modifiée des deux
  côtés garde les deux versions (celle du dossier devient une note « … (conflit <date>) »), un
  fichier supprimé du dossier met sa note dans la corbeille pendant 30 jours, et une note mise à la
  corbeille dans Khairan retire son fichier (dans le `.trash/` du coffre s'il en a un). Quand
  beaucoup de fichiers disparaissent d'un coup (plus de 20 et plus d'un cinquième d'entre eux : un
  disque débranché, un `git checkout`), la synchronisation se met en pause et ne met rien à la
  corbeille tant que vous n'avez pas choisi « Reprendre » (fichiers réécrits à partir des notes) ou
  « Mettre à la corbeille » (leurs notes). Quand le dossier est introuvable (un disque non monté),
  la synchronisation se met aussi en pause et reprend d'elle-même à son retour. L'arbre signale les
  lignes synchronisées et leur état, et Réglages → Dossiers synchronisés liste chaque lien avec
  « Délier » (notes et fichiers restent). Chaque fichier reçoit une ligne `khairan_id` dans son
  en-tête, ses autres propriétés gardées telles quelles ; les fichiers cachés, et ceux d'un autre
  type que Khairan n'a pas écrits, ne sont jamais modifiés. Une image ou un fichier du dossier qu'une note intègre (`![[plan.png]]`,
  `![](Images/plan.png)`) s'affiche dans la note et devient une de ses pièces jointes, 20 Mo au plus,
  mise à jour quand le fichier change. Dans l'autre sens, un fichier que vous joignez dans Khairan
  est copié dans le dossier (avec les autres images du coffre, sinon dans `attachments/`) et le
  fichier de la note pointe vers lui : Obsidian l'affiche aussi. La copie part quand vous supprimez
  la pièce jointe ou rendez la note confidentielle. Dans une note synchronisée, un lien Obsidian (`[[Budget]]`, `[[Plans/Budget|le
  budget]]`) ouvre la note du même dossier qu'il nomme et compte dans « Cité dans » ; il reste tel
  quel dans le fichier, et reste du texte quand aucune note, ou plusieurs, portent ce nom. Le menu
  `[[` en écrit un quand vous choisissez une note du même dossier : Obsidian le suit aussi. Renommez
  ou déplacez une note dans Khairan : les liens des autres notes du dossier prennent son nouveau nom
  quelques secondes plus tard ; au-delà de 10 notes à modifier, Khairan demande d'abord.
  Sur les notes publiques, le menu **Assistant** demande à votre agent distant (sur toute la
  note ou sur une sélection) de corriger, clarifier, raccourcir, développer, structurer ou traduire
  le texte (revu en suivi de modifications Markdown brut, accepté ou rejeté bloc par bloc), de
  proposer des liens vérifiés vers vos réunions, notes, projets et personnes publics, ou d'extraire
  des actions en liste de cases — rien n'est écrit avant validation, un seul Annuler revient en
  arrière, et l'assistant reste désactivé sur les notes confidentielles.
  Dans une note, **⌘F / Ctrl+F** ouvre la barre Rechercher et remplacer (**⌥⌘F / Ctrl+H** avec le
  champ de remplacement ; les libellés des liens sont cherchés sans jamais réécrire leur adresse
  `steno:`, un remplacement qui casserait un lien est ignoré, « Tout remplacer » s'annule en une fois,
  et ouvrir une note depuis la recherche globale saute directement à la première occurrence) ; un
  **Plan** latéral liste les titres (masqué s'il n'y en a aucun), et le bas de la note affiche le
  nombre de mots et de caractères (ou celui de la sélection).
  Les notes peuvent être **épinglées** en haut de la liste Notes et de l'onglet Notes de leur
  projet (présentation locale uniquement, jamais envoyée au serveur MCP), **triées** par dernière
  modification, date de création ou titre (choix conservé sur cet ordinateur) et **dupliquées**
  (en conservant texte, étiquettes, projet, confidentialité et pièces jointes). Les notes
  supprimées passent dans une **Corbeille** en bas de Notes (avec toast Annuler — une note vide est
  simplement supprimée, sans rien à annuler —, Restaurer, Supprimer définitivement et
  Vider la corbeille) pendant 30 jours avant d'être définitivement effacées.
  Chaque note garde un **historique** de son texte (menu `⋯` → **Historique**) : Khairan en garde une
  version toutes les 10 minutes quand vous écrivez, aussitôt quand vous supprimez un long passage, et
  toujours avant un remplacement par l'IA ou une restauration. Choisissez une version pour voir ce
  qui changerait, puis **Restaurer cette version** (texte seul : le titre, les étiquettes et le
  projet ne bougent pas ; le texte remplacé rejoint l'historique). 50 versions par note, pendant
  90 jours au plus ; **Supprimer l'historique** les efface.
  Une note que vous réécrivez souvent peut être gardée comme **modèle** (menu `⋯` → **Enregistrer
  comme modèle…** : son texte, ses étiquettes et son projet). Partez d'un modèle avec la flèche à
  côté de **Nouvelle note**, ou insérez-en un en écrivant avec `/` → **Modèle…** ; `{date}`,
  `{heure}` et `{titre}` sont remplis. Trois sont fournis (entretien en tête-à-tête, revue de la
  semaine, fiche de lecture). Le modèle d'une note confidentielle ne donne que des notes
  confidentielles ; les fichiers joints restent à leur note. Les modèles restent sur cet ordinateur.
  Les notes se rangent dans des **dossiers** : sous « Notes » dans la barre latérale, un seul arbre
  réunit vos projets et « Sans projet », chacun avec des dossiers imbriqués que vous créez,
  renommez, déplacez (glisser-déposer ou « Déplacer… ») et supprimez (ses notes vont dans la
  corbeille). Une note est à un seul endroit : déplacez-la depuis la liste (glissée sur un dossier,
  ou clic droit → « Déplacer vers… ») ou depuis son éditeur. Choisir un dossier affiche ses notes et
  celles de ses sous-dossiers, et « Nouvelle note » y range la nouvelle note dans ce dossier (ou à
  la racine de ce projet). Un dossier n'a pas de confidentialité propre : une note déplacée
  dans un projet confidentiel devient confidentielle et le reste, et l'arbre se pilote au clavier
  (flèches, Entrée, F2 pour renommer, Suppr).
  **Plusieurs notes à la fois** : ⌘-clic (Ctrl-clic sous Linux et Windows) ajoute ou retire une
  note, ⇧-clic sélectionne une plage, ⌘A / Ctrl+A toutes les notes affichées dans la liste, Échap
  annule ; le bouton « Sélectionner des notes » de la liste affiche une case sur chaque ligne. Une
  barre les met alors toutes à la corbeille (après une confirmation qui dit combien) ou les déplace
  dans un dossier ou un projet (« Déplacer… »), en une fois.
  **Clic droit** sur une note : l'ouvrir, la sélectionner, la renommer, l'épingler, la dupliquer, la
  déplacer, l'associer à une réunion prévue ou la supprimer, sans l'ouvrir d'abord. Sur une note
  d'une sélection, il agit sur toute la sélection. Sur un dossier de l'arbre ou le titre d'un extrait
  de réunion, il ouvre le même menu que son bouton `⋯`. Les **réunions** (renommer, changer de projet,
  étiquettes, confidentialité, supprimer) et les **projets** (renommer, archiver, exporter, supprimer)
  ont le leur dans leur liste, avec les mêmes règles pour une sélection, et les éléments de
  « Récents » dans la barre latérale aussi.
- **Khairan dans votre agent** : un skill et le serveur MCP installés en un clic dans Claude
  Code, Codex… (« *refais le compte rendu d'hier au format client* », « *quelles sont mes
  actions ouvertes ?* », « *où en est le projet Cygne ?* », « *reste sur le projet Cygne* »).
- Interface et comptes rendus en **français ou en anglais** (automatique selon le système) ;
  apparence claire, sombre ou automatique, avec treize thèmes qui colorent toute la fenêtre,
  barre latérale comprise (Khairan, Océan, Lagon, Forêt, Olive, Sable, Terre cuite, Pivoine,
  Crépuscule, Améthyste, Graphite, Contraste élevé, Minuit), chacun en version claire et
  sombre vérifiée pour garder des contrastes de lecture suffisants (WCAG AA ; AAA pour
  Contraste élevé). Treize icônes d'app au choix, ou celle assortie au thème (Réglages →
  Profil) : dans le Dock sur macOS tant que Khairan est ouvert, sur ses fenêtres sous Linux
  (selon le bureau ; GNOME sous Wayland garde l'icône d'origine).

## Prérequis

**Partout**
- Au moins un CLI d'agent installé et connecté : `claude`, `codex`, `gemini`, `opencode`…
  Utiliser Claude ou ChatGPT dans le navigateur ou leur application ne suffit pas : voir
  [Jamais utilisé Claude Code ni Codex ?](#jamais-utilisé-claude-code-ni-codex-).
  Claude Code et Codex sont pris en charge : vérifiés de bout en bout sur une vraie installation.
  Gemini CLI, OpenCode et Grok Build sont marqués « Expérimental » dans les Réglages, et leur
  lecture seule n'est pas garantie. Antigravity est expérimental aussi, et **peut écrire des
  fichiers** sur votre ordinateur malgré les réglages de lecture seule de Khairan : Khairan vous
  prévient quand vous le choisissez ([`docs/adapters.md`](docs/adapters.md)).
- Environ 2 Go d'espace disque pour les modèles audio.
- IA locale facultative pour les comptes rendus : 2 à 8 Go de plus pour le modèle téléchargé,
  et 8 à 18 Go de mémoire selon le modèle. Un Mac Apple Silicon rédige un compte rendu en
  quelques minutes ; sous Linux, elle tourne sur le processeur (avec AVX2, 2013 ou plus récent)
  et prend plus de temps (`khairan doctor` donne une estimation).

**macOS** : macOS 14.2 ou plus récent. La version précompilée vise les Mac Apple Silicon ; un
Mac Intel compile depuis les sources (non testé).

**Linux** (Ubuntu 22.04+, Debian 12+) : bureau avec PipeWire (et `pipewire-pulse`, présent par
défaut sur Ubuntu et Debian récents) ou PulseAudio. Un processeur récent à 4 cœurs suffit : la
transcription tourne sur le CPU (environ dix fois plus vite que le temps réel). Le `.deb`
précompilé est pour amd64 et fonctionne sur toutes les versions citées (glibc 2.35 ou plus
récente) ; arm64 compile depuis les sources.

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

## Installation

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

### Version précompilée (Mac Apple Silicon, Debian / Ubuntu amd64)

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
C'est [`scripts/install.sh`](scripts/install.sh) tel qu'au tag signé de la version, listé dans
son `SHA256SUMS` signé : lisez-le avant de le lancer si vous le souhaitez. Une version précise :
`sh install.sh 2.0.0`.

Ce qu'il installe : sur macOS, `/Applications/Khairan.app` (`APP_DIR=…` pour changer) et le CLI
`~/.local/bin/khairan` (`BIN_DIR=…`), puis les modèles de transcription ; sur Linux, le paquet
Khairan `.deb` (app, CLI, entrée de menu), puis les modèles de transcription (environ 700 Mo, une
seule fois). Lancez ensuite Khairan, puis `khairan doctor`. Avec le `.deb` seul (`apt install`),
les modèles sont téléchargés à la première réunion, qui le signale et transcrit dès qu'ils sont
prêts ; `khairan-audio --prefetch-models` les télécharge à l'avance.

Sur macOS, une fois Khairan.app installé, le script supprime le `Steno.app` de Sténo 1.x du même
dossier, seulement si son identifiant d'app est celui de Sténo (`app.getsteno.steno`) et que
Sténo ne tourne pas : un Sténo ouvert n'est jamais quitté (il enregistre peut-être une réunion),
le script le signale ; quittez Sténo, puis supprimez `Steno.app` ou relancez le script. Vos
données sont gardées : Khairan les lit. `~/.local/bin/steno` devient un lien vers `khairan`, pour que les agents qui lancent encore
`steno mcp` continuent de fonctionner jusqu'à ce que vous réinstalliez le skill (Réglages → Agent
IA). `make install` fait de même.

Tant que `Steno.app` est encore là (dans `/Applications`, `~/Applications` ou à côté de
Khairan.app), l'écran **Aujourd'hui** de Khairan propose de le mettre à la corbeille : **Mettre
Sténo à la corbeille** (seulement sur votre clic, récupérable dans la corbeille, son ouverture à
la connexion retirée aussi), **Plus tard** (redemande au prochain lancement) ou **Ne plus
demander**. Tant que Sténo est ouvert, il n'est ni déplacé ni quitté : quittez-le d'abord, puis
cliquez sur **Vérifier à nouveau**.

<!-- until-2.0.0: the 2.0.0 release PR removes this block (RELEASING.md) -->
> **Le `.dmg` arrive avec la 2.0.0.** Sténo 1.2.1, la dernière version publiée pour l'instant, n'en
> a pas : utilisez le script d'installation ci-dessus.
<!-- /until-2.0.0 -->

**macOS, installation manuelle — `.dmg`** : téléchargez **`Khairan-X.Y.Z-macos-arm64.dmg`** depuis
la [dernière release](https://github.com/khairan-app/khairan/releases/latest) (signé avec un
certificat Apple Developer ID et notarisé par Apple), ouvrez-le et glissez **Khairan.app** dans
**Applications**. Le CLI `khairan` est dans l'app (`Khairan.app/Contents/MacOS/khairan`), qui s'en
sert pour le skill des agents ; pour taper `khairan` dans le Terminal, cliquez sur **Rendre
disponible** dans Réglages → Agent IA (cela crée le lien `~/.local/bin/khairan`, et vous donne la
ligne à ajouter au profil de votre shell si `~/.local/bin` n'est pas dans votre `PATH`). Les
modèles de transcription se téléchargent à la première réunion, et le `.dmg` laisse en place un
ancien `Steno.app` : Khairan propose de le mettre à la corbeille (voir plus haut).

Pour compiler depuis les sources (contributeurs, Mac Intel, autres systèmes Linux), suivez les
sections ci-dessous.

### Pas à pas, pour les scripts et les agents IA

Les commandes exactes, avec une vérification après chaque étape. Chaque message d'échec dit ce
qui manque et comment l'installer.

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
| `ssh-keygen is needed` | `sudo apt install openssh-client`, puis relancer |
| `predates signed releases` | version publiée avant les sommes de contrôle signées : installer une version récente, ou `brew install gh` / `sudo apt install gh` |
| `verification failed` | rien n'a été installé ; réessayer plus tard, le signaler si cela persiste |
| `prebuilt packages are for Apple Silicon Macs only` / `for amd64 only` | compiler depuis les sources |
| `The Xcode developer tools are missing` | `xcode-select --install`, puis relancer |
| `Node.js … is too old` / `Node.js 26 is missing` | `brew install node@26` / `nvm install 26` |
| `Rust is missing` | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh`, nouveau terminal |
| `Missing: … Install the build packages: make deps` | `make deps` |

### macOS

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

Au premier lancement, l'assistant vous guide : permissions macOS (micro, audio du système,
accessibilité facultative) ou, sous Linux, vérification du son et des raccourcis, choix et test de l'agent (cette étape demande aussi votre nom, facultatif), dépôts lisibles, connecteurs, mot
d'appel et test vocal. Équivalent en ligne de commande : `khairan init`. Diagnostic à tout
moment : `khairan doctor`. Sans aucun agent installé, l'étape de l'agent propose d'en installer
un, de rédiger les comptes rendus avec l'IA locale (modèle téléchargé seulement à votre demande)
ou de continuer sans IA.

### Linux (Debian, Ubuntu)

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
  que Khairan affiche (`khairan-app --toggle`, `--aside`, `--note`, `--mark`, `--dictate`, `--new-note`, `--start [--title=…] [--project=<id>]`, `--stop`). Le menu de l'icône et le
  raccourci de bureau proposent aussi ces actions.
- **Barre d'état** : sous GNOME, l'icône de Khairan demande l'extension « AppIndicator »
  (installée par défaut sur Ubuntu). L'icône, blanche sur un contour sombre, se lit sur les
  barres sombres comme claires (KDE Plasma, Xfce, MATE…) ; un point rouge indique que Khairan
  écoute.
- **Titre de l'appel** : lu sur les fenêtres X11 (les apps Electron passent souvent par
  XWayland) ; sinon la réunion prend le titre du calendrier ou un titre daté.
- **Calendrier** : celui de GNOME Agenda / Evolution (comptes en ligne compris) est lu
  automatiquement. Autres calendriers : une adresse ou un fichier `.ics` par ligne dans
  `~/.local/share/Khairan/calendars.txt` (par exemple l'« adresse secrète au format iCal » d'un
  agenda Google, ou un calendrier Outlook publié). Les adresses doivent commencer par
  `https://` (ou `webcal://`) : une adresse en `http://` enverrait le lien secret en clair,
  elle est donc ignorée, avec un avertissement dans le journal ; une adresse `https://` qui
  redirige vers `http://` est refusée de la même façon. Khairan lit les 100 premières
  entrées et laisse de côté un calendrier de plus de 64 Mo. Les adresses sont relues en
  arrière-plan : une adresse qui ne répond pas garde sa dernière copie et ne retarde pas les autres.
- **Langues** : la retranscription de fin de réunion (Canary 180M Flash sous Linux) se fait en
  français, anglais, espagnol et allemand. Dans une autre langue, choisie dans les réglages ou par
  un projet, la réunion garde la transcription du direct ; le compte rendu suit toujours la langue
  du projet.
- **Haut-parleurs** : l'annulation d'écho (WebRTC) retire la voix des participants de votre
  micro quand le son sort par des haut-parleurs ; elle se désactive d'elle-même avec un casque.
- **Anciens fichiers Word `.doc`** (documents de contexte) : il faut `antiword` ou `catdoc`. Le
  `.deb` recommande `catdoc`, qu'`apt` installe par défaut ; sinon, `sudo apt install catdoc`.
  Les `.docx`, `.odt`, PDF et tableurs fonctionnent sans rien installer.

### Après l'installation

**Mises à jour** : Khairan vérifie sur GitHub si une nouvelle version est publiée et la signale
dans la barre latérale. « Installer » (Réglages → Mises à jour) procède alors de l'une de deux
façons, et il ne reste qu'à redémarrer :
- si vous avez compilé Khairan depuis les sources, il met vos sources sur la version publiée puis
  relance `make install`, en basse priorité (`nice`, et la classe disque « idle » sous Linux)
  pour qu'une réunion qui commence pendant la compilation ne soit pas ralentie ;
- si vous avez installé la version précompilée, il télécharge la nouvelle, vérifie sa
  signature et l'installe. Sur Mac, l'app garde sa signature Apple Developer ID et sa
  notarisation, donc ses autorisations aussi ; sous Linux, `pkexec` demande votre mot de passe.

L'installation peut être automatique (hors réunion). À la main : `git pull && make install`,
`sh install.sh`, ou `khairan update --install`.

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
d'état sous Linux), sans fenêtre, et n'écoute pas tant que vous ne démarrez pas l'écoute.
L'entrée du système est `~/Library/LaunchAgents/Khairan.plist` sur Mac et
`~/.config/autostart/Khairan.desktop` sous Linux ; l'entrée `Steno` d'une version 1.x est
remplacée par celle-ci au premier démarrage.

**Désinstaller** : décochez d'abord Réglages → Profil → Ouverture de session, ce qui retire cette
entrée (supprimer l'app la laisse en place). Si vous avez ajouté Khairan à votre agent
(`khairan skill install`, ou les Réglages), lancez `khairan skill uninstall` : il retire le skill de
`~/.claude/skills/khairan` et `~/.agents/skills/khairan`, et le serveur MCP `khairan` de Claude Code,
Codex et Gemini CLI, qui sinon continueraient de lancer un serveur disparu (OpenCode : retirez-le
de sa configuration à la main) ; le skill et le serveur `steno` d'une installation de Sténo 1.x
partent aussi. Quittez ensuite Khairan et supprimez-le : sur Mac,
`/Applications/Khairan.app`, `~/.local/bin/khairan` et `~/.local/bin/steno` ; sous Linux,
`sudo apt remove khairan` pour le paquet précompilé, ou pour une version compilée
`~/.local/lib/khairan`, `~/.local/bin/khairan`, `~/.local/bin/steno`, `~/.local/bin/khairan-app`,
`~/.local/share/applications/khairan.desktop`, `~/.local/share/mime/packages/khairan.xml` et les
icônes `khairan.png` de
`~/.local/share/icons/hicolor/*/apps/`. Depuis une copie des sources, `make uninstall` fait les
deux (le skill, puis ces fichiers). Si l'app n'est déjà plus là, supprimez l'entrée d'ouverture de
session à la main : `rm ~/Library/LaunchAgents/Khairan.plist` (Mac) ou
`rm ~/.config/autostart/Khairan.desktop` (Linux), `Steno.*` pour une version 1.x. Vos réunions, vos réglages et les modèles de
reconnaissance vocale restent dans `~/Library/Application Support/Khairan/` et
`~/.local/share/Khairan/` (Mac) ou `~/.local/share/Khairan/` (Linux), ou les dossiers `Steno/` qu'une installation 1.x a créés : supprimez-les aussi pour tout
effacer, avec le cache (`~/Library/Caches/Khairan` sur Mac, `~/.cache/Khairan` sous Linux). Sur Mac,
l'identité « Khairan Local Signing » reste dans le trousseau de session (Trousseaux d'accès :
supprimez-la), et les autorisations accordées restent listées jusqu'à
`tccutil reset All app.khairan.app`.

**Si Khairan ne peut pas démarrer** (sa base ne s'ouvre pas : disque plein, ou base écrite par une
version plus récente après un retour à une version plus ancienne), il en donne la raison dans un
message, puis se ferme. Dans le second cas, vos données sont intactes : réinstallez la version
plus récente plutôt que de supprimer `khairan.db`. Le détail est dans `khairan.log`, dans
`~/Library/Application Support/Khairan/logs/` sur Mac et `~/.local/share/Khairan/logs/` sous Linux.

**Journaux** : `khairan.log` (l'app) et `update.log` (les mises à jour) sont dans ce dossier
`logs/`. Leur taille reste bornée : au-delà de 10 Mo, le fichier est renommé en `khairan.log.1`
(ou `update.log.1`), à la place du précédent, au démarrage suivant de Khairan (à la mise à jour
suivante pour `update.log`). Une action refusée y est écrite sans ce que son message cite (un
titre, un libellé : `«…»`) : un refus qui nomme un contenu confidentiel ne l'y écrit pas. Plus
de détails dans le journal (`RUST_LOG=debug`) et toutes les
autres variables d'environnement lues par Khairan :
[`docs/environment-variables.md`](docs/environment-variables.md) (en anglais).

## Utilisation

| Où | Quoi |
|---|---|
| Barre de menu (barre d'état sous Linux) | Démarrer / arrêter l'écoute, réunion en présentiel, pause, micro coupé, dernières réponses, ouvrir Khairan |
| Fenêtre | Aujourd’hui, Notes, Réunions (compte rendu, transcription, demandes, notes, contexte), Projets, Décisions & actions, En direct, Réglages (Recherche : ⌘K) · zoom ⌘+ / ⌘− / ⌘0 (Linux : Ctrl) |
| Voix | « *OK Khairan, cherche / vérifie / note / résume / annule…* », « *OK Khairan, arrête l'écoute* » (français ou anglais ; mot d'appel et verbes réglables) |
| Raccourcis | ⌃⌥S démarrer/arrêter · ⌃⌥Espace aparté (maintenir) · ⌃⌥N demande rapide · ⌃⌥M marquer ce moment dans les notes · ⌃⌥D dicter une note (maintenir) · ⌃⌥J nouvelle note (Linux : Ctrl+Alt+…, ou `khairan-app --toggle / --start / --stop / --aside / --note / --mark / --dictate / --new-note` liés dans les réglages du bureau). Chacun se règle dans Réglages › Audio & transcription avec un enregistreur de touches (Modifier, puis appuyez sur les touches) : une ou deux touches spéciales (⌃ ⌥ ⇧ ⌘) et une autre touche, ou deux appuis sur la même touche spéciale (`Alt+Alt`, `Shift+Shift`, `Fn+Fn` sur macOS), rien d’autre ; deux raccourcis ne peuvent pas avoir la même valeur. Un double appui est surveillé par l’assistant audio, qui voit seulement qu’une touche est enfoncée (jamais les lettres tapées), et seulement si un double appui est réglé : sous macOS il demande l’autorisation Accessibilité, sous Linux il ne fonctionne que dans une session X11 (pas Wayland, même avec XWayland), et sous Windows il n’exige aucune autorisation mais un simple appui sur Alt ouvre encore le menu de l’app active et un simple appui sur Windows ouvre le menu Démarrer. Un raccourci impossible à enregistrer (pris par une autre app, devenu invalide) est signalé une fois par une notification et n’est plus affiché dans le menu. Vous pouvez aussi dicter directement dans une note ouverte avec le bouton « Dicter ici » ; fermer la note avant l’arrivée du texte l’ajoute quand même à la fin de la note, une transcription en cours peut être annulée, et démarrer une réunion pendant une dictée termine d’abord la dictée (ses mots deviennent une note, jamais une partie de la réunion) |
| CLI | `khairan ask "qu'a-t-on décidé sur l'export ?"` · `khairan export <id> [--format txt|srt|vtt|docx]` · `khairan export <id> --format khairan [--transcript] [--password-file <fichier>] [--out <dossier>]` · `khairan export-project <id> [--transcript] [--password-file <fichier>] [--out <dossier>]` · `khairan import <fichier>.khairan [--project <id>] [--confidential] [--update] [--password-file <fichier>]` · `khairan import <fichier>.khairan --merge-into <id de réunion>` · `khairan export-selection --meetings <id>… | --projects <id>… --out <dossier> [--transcript] [--password-file <fichier>]` · `khairan import <fichier>.zip [--project <id>] [--confidential] [--update] [--password-file <fichier>]` · `khairan import <enregistrement ou transcription> [--title <titre>] [--date <date>] [--project <id ou nom>] [--confidential] [--context <texte>]` · `khairan import <dossier ou export Granola.csv> [--project <id ou nom>] [--confidential]` · `khairan meetings delete <id>… [--yes]` · `khairan doctor` · `khairan mcp` · `khairan mcp call <outil>` · `khairan listen status | start [--title <titre>] [--project <id ou nom>] | stop` · `khairan skill install` · toutes les commandes : [`docs/cli.md`](docs/cli.md) (en anglais) |

**Aide** : Réglages → Aide (aussi dans ⌘K) mène à cette documentation, liste les raccourcis
clavier, vérifie l’installation (ce que vérifie `khairan doctor`) et ouvre dans votre navigateur le
formulaire de signalement, où seules la version et la plateforme sont remplies.

`khairan ask` ne sort avec 0 que s'il a affiché une réponse : 1 quand il n'y en a pas (échec de
l'agent, demande annulée, délai dépassé), 3 quand la demande est refusée par principe (réunion ou
projet confidentiel, IA locale seule, publication à l'extérieur) ; `khairan ask "…" > reponse.md && …`
s'arrête donc là.

Donner à votre agent l'accès à vos notes et à vos réunions, en lecture seule :
`khairan skill install` (ou Réglages → Agent → « Khairan dans votre agent »). Le skill est copié
dans `~/.claude/skills` et `~/.agents/skills`, et le serveur MCP `khairan` est déclaré dans Claude Code, Codex et Gemini CLI ;
relancer la commande répare une déclaration qui pointe encore vers un ancien `steno` (après le
passage de `make install` au `.deb`, par exemple). Pour OpenCode, ajoutez à la main à sa
configuration un serveur MCP local qui lance `khairan mcp` ([docs/adapters.md](docs/adapters.md)).
`khairan skill uninstall` retire de nouveau le skill et le serveur.

### Réglages d'équipe

Une équipe peut partager une configuration de départ : vocabulaire de transcription, verbes de
la voix, mots qui tiennent une réunion à l'écart de la vérification avec le code, titres de réunion exclus,
conservation plus courte. Partez de
[`docs/team-settings.example.toml`](docs/team-settings.example.toml) (valeurs inventées), ou
exportez les vôtres : Réglages → Import / export → « Générer le TOML », ou
`khairan settings export reglages-equipe.toml`. Chaque membre l'importe depuis le même écran
(choisir le fichier ou coller son contenu) ou avec `khairan settings import reglages-equipe.toml` ;
`khairan settings show` affiche le résultat.

Le fichier ne contient ni chemin ni donnée personnelle. Un import ne change jamais votre nom,
votre rôle, votre apparence, votre thème, votre icône d'app, vos périphériques, vos raccourcis, votre dossier d'export, votre commande
d'agent personnalisée ni vos agents choisis, pas plus que vos choix de clé d'API, de mise à jour
automatique et de rappel du consentement. Le vocabulaire, les mots qui écartent de la vérification avec le code et les
titres exclus s'ajoutent aux vôtres, sans rien retirer ; la conservation ne peut que raccourcir et
les budgets d'appels d'outils que baisser ; la vérification automatique avec le code n'est jamais activée ; une
app de visio ajoutée par le fichier arrive désactivée. La langue de l'interface et le message de
consentement sont partagés quand le fichier les contient. Toutes les règles :
[`docs/contracts.md`](docs/contracts.md) §4 (en anglais).

## Confidentialité

- **L'audio ne quitte jamais votre ordinateur.** La transcription tourne en local. Les fichiers audio
  temporaires sont supprimés une fois la réunion traitée : après le compte rendu, réussi ou en
  échec, ou dès la fin d'une réunion confidentielle sans compte rendu local (rétention réglable, 0 jour par défaut).
  Seul l'audio que vous avez demandé à conserver pour réécouter une réunion reste plus longtemps
  (désactivé par défaut, réunion par réunion) : un fichier compact par réunion dans le dossier
  `audio/` à côté de la base (droits 600), sans les apartés, jamais pour une réunion
  confidentielle (la marquer confidentielle le supprime), supprimé avec la réunion, par la durée
  de conservation des transcriptions ou avec « Supprimer l'audio » ; une réunion à la corbeille le
  garde jusqu'à sa suppression définitive, 30 jours au plus. Il n'est dans aucun export,
  fichier `.khairan`, outil MCP ni prompt ([`docs/decisions.md`](docs/decisions.md), D-004).
- **Les notes hors réunion** (section « Notes ») sont stockées sur votre ordinateur comme les
  réunions. Une note confidentielle n'en sort jamais : aucun appel à une IA, et `khairan mcp`
  répond « note introuvable » comme pour une note inconnue. Seules les notes non confidentielles
  peuvent être lues par votre agent, par `khairan mcp`, en lecture seule. Une note qui cite un
  contenu confidentiel (une réunion, un extrait, un projet, une autre note…) devient
  confidentielle, et indique quelle référence en est la cause ; vous seul la rendez à nouveau
  publique, une fois qu'il n'y a plus de référence confidentielle. Les exports et `khairan mcp`
  montrent une personne citée telle qu'elle est écrite dans la note, sans la rechercher. Avec
  `khairan` coché comme connecteur des recherches de Sténo, votre agent peut lire n'importe quelle
  note publique pendant qu'il répond : dès qu'une note publique non vide devient confidentielle ou
  est supprimée, une recherche en cours est arrêtée, et les réponses qui peuvent citer une note ne sont plus renvoyées
  à un agent ni rendues par `khairan mcp` (vous les voyez toujours).
- **Tout est stocké localement** : base `~/Library/Application Support/Khairan/khairan.db` sur
  macOS, `~/.local/share/Khairan/khairan.db` sous Linux (droits 600). Pas de serveur Khairan, pas de télémétrie,
  pas de compte. Tous les fichiers et dossiers que Khairan garde, et ceux que vous pouvez ajouter pour
  le personnaliser : [`docs/files.md`](docs/files.md) (en anglais).
- **Tout supprimer** (Réglages → Confidentialité) efface les réunions, les notes hors réunion, les projets, les dépôts
  et connecteurs enregistrés, la corbeille, les sauvegardes et les journaux, et réécrit la base pour qu'aucun
  texte supprimé n'y reste. Les réglages sont conservés ; les sessions de Claude Code et Codex sont nettoyées,
  pas l'historique des autres CLI d'agent (périmètre exact dans [`SECURITY.md`](SECURITY.md)).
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
  [`SECURITY.md`](SECURITY.md) (en anglais). Khairan affiche un avertissement quand vous choisissez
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
  qu'avec Claude Code (tableau par agent dans [`SECURITY.md`](SECURITY.md#the-agent-only-reads), en anglais).
- **Prévenez les participants** que la réunion est transcrite : Khairan propose un message prêt
  à coller dans le chat de l'appel (dans la langue de l'interface tant que vous ne le modifiez pas). Selon votre pays et votre contexte, leur consentement peut
  être obligatoire (RGPD en Europe). Le rappel s'affiche sur l'écran En direct et dans le panneau de
  la barre de menu ; le masquer dans l'un le masque dans l'autre pour cette réunion. Un avis plus complet pour les invitations : [Prévenir les participants](#prévenir-les-participants).

Détails et signalement des failles : [`SECURITY.md`](SECURITY.md).

### Prévenir les participants

Selon votre pays et votre lieu de travail, les personnes que vous transcrivez doivent parfois être
prévenues avant (RGPD en Europe). Deux textes y aident, en français et en anglais :

- le **message court** pour le chat de l'appel (Réglages → Confidentialité → « Prévenir les
  participants », modifiable), que le rappel copie au début de chaque écoute ;
- l'**avis détaillé** ci-dessous, pour une invitation à la réunion : Réglages → Confidentialité →
  « Copier l'avis en français » / « Copier l'avis en anglais » le copie avec vos propres durées de
  conservation (les textes ci-dessous reprennent celles par défaut : audio temporaire supprimé après
  le traitement, transcriptions conservées jusqu'à ce que vous les supprimiez).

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

## Architecture

```
audio/KhairanAudio/   sidecar Swift : capture Core Audio (process tap de l'app de l'appel,
                     micro HAL), VAD Silero, ASR Parakeet v3 et Canary (FluidAudio),
                     diarisation → JSON lines
crates/khairan-audio-linux/
                     sidecar Rust pour Linux, même protocole : capture PulseAudio / PipeWire
                     (flux de l'app de l'appel, micro), annulation d'écho WebRTC, VAD Silero,
                     ASR Parakeet v3 et Canary (sherpa-onnx), diarisation, calendrier EDS
crates/khairan-audio-windows/
                     sidecar Rust pour Windows (préversion, pas encore essayé sur une vraie
                     machine) : capture WASAPI (processus de l'app de l'appel, micro), même chaîne
crates/khairan-audio-common/
                     Rust : la partie de ces sidecars indépendante du système (protocole,
                     modèles, chaîne de traitement, filtres, annulation d'écho, WAV, import)
crates/khairan-core/  Rust : SQLite (WAL + FTS5), file de tâches, mot d'appel, anti-écho,
                     adaptateurs d'agent, politique lecture seule, compte rendu, contexte
crates/khairan-protocol/
                     Rust : types du protocole du sidecar, partagés par le cœur et le
                     sidecar Linux
crates/khairan-llm/   assistant de l'IA locale (`khairan-llm`, llama.cpp) : rédige les comptes
                     rendus hors ligne, bloc JSON contraint à son schéma
crates/khairan-cli/   CLI `khairan` : ask, doctor, init, export, mcp, serve, replay, simulate
app/src-tauri/       app Tauri 2 (barre de menu, notifications, raccourcis globaux)
app/ui/              interface Svelte 5 + Vite
agent/               consignes, procédures et skill de l'agent, politique lecture seule
fixtures/            réunion synthétique de 45 min, faux CLI d'agent et fichiers de référence du protocole du sidecar pour les tests
docs/                contrats entre composants, adaptateurs d'agent, spikes, passation
```

## Développement

```bash
make test        # Rust (unitaires, acceptation, perf), Swift (macOS), Vitest, Playwright
make serve       # interface + vrai cœur dans le navigateur : l'adresse affichée (http://127.0.0.1:4180/?backend=http&token=…)
make simulate    # rejoue la réunion d'exemple dans tout le pipeline (faux agent, dossier .dev-home)
make dev         # app avec rechargement à chaud, sidecar simulé, faux agent
cd app/ui && npm run dev   # l'interface seule, avec des données d'exemple
```

Les interfaces entre composants sont décrites dans [`docs/contracts.md`](docs/contracts.md),
les CLI d'agent dans [`docs/adapters.md`](docs/adapters.md), le plan initial dans
[`PLAN.md`](PLAN.md), l'état du projet dans [`docs/HANDOFF.md`](docs/HANDOFF.md).

Ce que Khairan 1.x garde stable pour vos scripts et vos outils (fichiers `.khairan`, outils du
serveur MCP, CLI `khairan`, réglages d'équipe, exports) et ce qui reste interne (backend HTTP,
protocole du sidecar, schéma de la base) : [`docs/contracts.md`, Compatibility](docs/contracts.md#compatibility)
(en anglais).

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

[MIT](LICENSE) © 2026 The Khairan contributors. Les modèles audio et les bibliothèques tierces ont
leur propre licence : voir [`NOTICE.md`](NOTICE.md).

---

<sub>Site : <a href="https://khairan.app">khairan.app</a></sub>
