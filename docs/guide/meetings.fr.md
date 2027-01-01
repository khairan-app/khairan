*[← README](../../README.fr.md) · [English](meetings.md)*

# Réunions

Quand vous lancez l’écoute pendant un appel (Teams, Slack, Zoom, Webex, Discord, FaceTime, Google
Meet…) ou une réunion en présentiel, Khairan la transcrit, et la page de la réunion se lit comme un
seul document, avec la transcription dans un panneau latéral.

## Écoute et transcription

- **Écoute manuelle** : rien n'est enregistré sans votre action. Quand un appel commence dans une
  app de visio, Khairan le propose ; vous démarrez depuis la barre de menu, ⌃⌥S (Ctrl+Alt+S sous
  Linux et Windows) ou la fenêtre. Arrêt en un clic, au raccourci ou à la voix (« *OK Khairan, arrête l'écoute*
  ») : l'écoute s'arrête aussitôt. Arrêt par erreur ? « Reprendre l'écoute », dans la fenêtre qui
  s'ouvre alors ou sur la page de la réunion, continue la même réunion, pendant 15 minutes après
  l'arrêt et tant qu'aucune autre n'a commencé. Quand l'appel d'où part une réunion se termine,
  Khairan le signale une fois, si l'appel ne revient pas dans les 30 secondes : une notification et
  l'écran En direct (et l'îlot) disent que l'appel est terminé et que l'écoute continue, avec un
  bouton « Arrêter l'écoute ». Rien ne s'arrête tout seul. Pendant une pause, le message est masqué.
  Réglages → Audio & transcription désactive ce signalement.
- **Après un arrêt** : une fenêtre propose de rédiger le compte rendu maintenant ou plus tard ; elle
  passe au premier plan quand l'arrêt vient d'ailleurs (barre de menu, îlot, raccourci, voix).
  Contexte, documents et format sont facultatifs, repliés derrière une ligne. Une réunion
  confidentielle n'affiche pas la fenêtre.
  - Elle demande aussi comment faire pour les prochaines réunions : « Toujours rédiger le compte
    rendu » (rédigé après le délai choisi dans Réglages → Comptes rendus, sans cette fenêtre) ou
    « Me demander à chaque fois ». La question revient tant que vous n'avez pas répondu ou choisi
    dans Réglages → Comptes rendus, et n'est pas posée quand aucun agent ne peut rédiger.
  - « Ne plus proposer » désactive la fenêtre ; aucun compte rendu n'est alors rédigé tout seul,
    sauf si vous le choisissez.
  - Les réunions des sept derniers jours restées sans compte rendu sont listées sur l'accueil, trois
    au plus ; « Masquer » retire celles affichées.
- **Transcription en direct** sur votre ordinateur, avec votre voix (« Moi », micro) séparée de celle
  des autres (son de l'app de l'appel). Khairan écoute le micro choisi dans Réglages → Audio &
  transcription, ou sinon celui par défaut de l'ordinateur ; sous Windows, sans choix, il passe à
  celui que votre app d'appel utilise. Sur Mac, sous Linux et jusqu'à la version 2.1.1 sous Windows,
  si elle en utilise un autre que celui par défaut, choisissez le même dans Khairan. Si vous lancez
  l'écoute avant l'appel, Khairan dit que seul votre micro est transcrit pour l'instant, et transcrit
  les autres dès qu'on les entend ; jusqu'à la version 2.1.1, il l'écrit en rouge, après
  « tap_failed », alors que rien n'est en panne. Pause, micro coupé dans Khairan, suppression d'une
  phrase, filtre des phrases inventées sur du bruit. Votre vocabulaire (noms de services, d'équipe,
  de produits) corrige leur orthographe, et les sigles épelés sont écrits comme tels (« p d f » →
  « PDF », « plan b » → « plan B »).
- **Première réunion** (sous Linux et Windows, après la version 2.1.1) : si le modèle de transcription
  n'est pas encore sur l'ordinateur, il se télécharge dès que vous lancez l'écoute ; si la connexion
  est coupée, le téléchargement reprend où il en était. Vous pouvez arrêter avant qu'il soit là : la
  réunion est enregistrée depuis le début, et Khairan écrit alors son texte à partir de
  l'enregistrement, puis le compte rendu demandé. La page de la réunion dit où il en est et une
  notification vous prévient. Si vous quittez Khairan entre-temps, il s'y remet quand vous le
  rouvrez. Si le modèle ne peut pas être téléchargé, la page dit pourquoi et Khairan réessaie tout
  seul pendant une semaine, ou tout de suite avec « Réessayer maintenant ». L'enregistrement est
  gardé jusqu'à ce que son texte soit écrit ou la réunion supprimée.
- **Île** (macOS) : pendant l'écoute, une petite île noire en haut au centre de l'écran, fondue dans
  l'encoche de la caméra (une pastille sous la barre de menus sur les écrans sans encoche), montre
  que Khairan écoute et depuis combien de temps. Au survol : les dernières phrases (un clic ouvre la
  transcription en direct), Arrêter et Demander à Khairan. Elle reste visible par-dessus une app en
  plein écran. Masquée quand la fenêtre de Khairan est au premier plan, jamais de texte en aparté ni
  en réunion confidentielle ; désactivable dans Réglages → Audio & transcription.
- **Réunions en présentiel** : tout passe par le micro de l'ordinateur, les intervenants sont
  distingués en fin de réunion.
- **Retranscription de fin de réunion** avec un modèle plus précis et la langue imposée (celle de
  l'interface par défaut) : fini le mélange français/anglais du direct.
- **Intervenants** : identification en fin de réunion (« Intervenant 1, 2… »), renommables. Si vous
  reprenez une réunion, vos noms restent sur leurs voix ; une voix que Khairan ne peut pas rattacher
  à une précédente reçoit un nouveau numéro, à vous de la nommer.
- **Si vous quittez Khairan ou si l'ordinateur s'éteint**, pendant une réunion ou juste après, elle
  garde son texte. Quand Khairan est rouvert, son enregistrement est retranscrit et ses intervenants
  sont identifiés, comme à la fin de toute réunion (sauf une réunion confidentielle sans compte rendu
  local, dont l'enregistrement n'est pas relu). Jusqu'à la version 2.1.1, l'enregistrement pouvait
  être supprimé avant.
- **Voix mémorisées** (désactivé par défaut) : activez « Retenir la voix des
  personnes » dans Réglages → Confidentialité. Quand vous nommez un intervenant après une réunion, cochez
  « Se souvenir de sa voix sur cet ordinateur » (jamais cochée d'avance). Dans une réunion suivante, une
  voix qui y ressemble affiche le nom suivi d'un point d'interrogation à côté de l'intervenant :
  répondez oui pour le nommer, ou non et ce nom n'est plus proposé pour cette réunion. Rien n'est nommé
  sans votre réponse. Il faut au moins 30 secondes de parole, cela marche mieux en appel ou dans une
  pièce calme, et peut se tromper ou ne rien trouver. Dans une réunion en présentiel, un seul aparté
  suffit pour qu'aucune voix n'en soit gardée. Les personnes concernées doivent être d'accord. Voir
  [Confidentialité](privacy.fr.md).

## Avant et pendant une réunion

- **Préparation des réunions** : réunions à venir (prévues dans Khairan ou lues dans le calendrier :
  Calendrier de macOS ; sous Linux, GNOME Agenda / Evolution, comptes en ligne Google ou Microsoft
  365, et fichiers et adresses `.ics` ajoutés dans les réglages ; sous Windows, ces fichiers et adresses `.ics`), participants invités pour nommer les intervenants, et
  préparation guidée par l'IA (quelques questions, puis un contexte rédigé). Démarrer l'écoute à
  l'heure prévue reprend la réunion préparée.
- **Atteindre l’enregistrement sans chercher l’application du téléphone** (en développement). Sur un
  iPhone, dites à Siri « Enregistrer une réunion avec Khairan », ou retrouvez « Enregistrer une
  réunion » et « Nouvelle note » sous Khairan dans l’app Raccourcis ; la commande « Enregistrer une
  réunion » peut aussi aller dans le Centre de contrôle, sur l’écran verrouillé ou sur le bouton
  Action. Sur Android, ajoutez la tuile « Enregistrer une réunion » aux réglages rapides : glissez
  deux fois vers le bas, touchez le crayon, faites glisser la tuile vers le haut. Chacun ne fait
  qu’ouvrir une page : rien n’est enregistré tant que vous n’avez pas touché « Démarrer
  l’enregistrement ».
- **Notes avant une réunion** : écrivez ce que vous voulez dire, demander ou vérifier sur la page
  d'une réunion prévue (« Préparer », dans Aujourd'hui ou Réunions, s'ouvre directement dessus).
  Quand l'écoute démarre, elles sont les premières lignes du bloc-notes, marquées « avant », et le
  compte rendu dit ce que chacune est devenue. Une réunion jamais écoutée les garde. « Associer à
  une réunion prévue… », dans le menu d'une note, cite cette note en tête. Écrire des notes ne
  démarre jamais l'écoute.
- **Points à aborder** : une case à cocher (`- [ ] …`) dans ces notes est un point à aborder, les
  lignes en retrait dessous étant ses détails. Cochez-la pendant la réunion, la page « En direct »
  les compte. Le compte rendu dit lesquels ont été abordés, dans une carte « Points prévus » que
  vous pouvez corriger, et « Reporter » porte ceux qui restent sur une prochaine réunion, sur un
  clic seulement. La carte reste dans Khairan : elle n'est ni dans le texte du compte rendu, ni dans
  les exports, ni dans les fichiers partagés.
- **Bloc-notes pendant la réunion** : tapez vos notes sur l'écran En direct pendant que Khairan
  écoute (ou dans l'îlot sur macOS). Chaque ligne est placée sur la chronologie de la transcription
  et enregistrée au fil de la frappe ; « Marquer ce moment » (⌘⇧M sur l'écran En direct, ⌃⌥M
  partout) ajoute une ligne sans rien taper ; sur l’écran En direct, le curseur s’y place : ce que
  vous tapez ensuite est son libellé (sauf si vous écrivez dans un autre champ). Le compte rendu
  suit vos titres et vos listes, donne plus de poids à vos notes et cite sous « Mes notes » le
  passage auquel chacune se rapporte. Les notes tapées pendant un aparté n'y figurent pas. Elles
  sont dans les exports Markdown et PDF, les fichiers `.khairan` (avec la transcription) et la
  recherche.

**Rappel avant une réunion.** La page d'une réunion prévue affiche un brief : les actions ouvertes
(en retard d'abord), ce qui a été décidé la dernière fois et les questions restées ouvertes, avec un
lien vers la réunion d'où ils viennent. Dans un projet, c'est celui du projet. Sans projet, il vient
de la réunion précédente de la même série du calendrier ; sans série, de la dernière réunion avec
exactement les mêmes personnes invitées, celles de votre événement d'agenda qui ont décliné
comprises : ils comptent tant que Khairan voit l'événement dans l'agenda, et si tous avaient déjà
décliné quand la réunion a été préparée, rien n'est rappelé. Le brief dit alors « Dernière réunion avec les mêmes invités », garde toutes les actions
encore ouvertes des réunions ainsi reconnues, et nomme la réunion de chaque action qui vient d'une
autre que la dernière. Khairan ne garde pas qui a décliné une réunion passée : il compare les
personnes qu'il a gardées, et une telle réunion compte donc comme une réunion sans elles. « Aujourd'hui » le dit en une ligne sur votre prochaine
réunion (« 3 actions ouvertes, 2 décisions la dernière fois »), qui ouvre le brief ; sur un événement
du calendrier pas encore préparé, elle le prépare aussi, comme « Préparer ». Rien ne s'affiche quand
il n'y a rien à rappeler, une réunion confidentielle ou à la corbeille n'est jamais rappelée, et tout
est calculé sur votre ordinateur, sans IA.

## La page d’une réunion

- **Une page de réunion qui est un seul document** : vos notes, le compte rendu, les extraits et les
  demandes se suivent sur une seule page (dès que la réunion a un compte rendu, il passe en premier,
  vos notes repliées juste en dessous), et la transcription s’ouvre dans un panneau latéral (à côté
  de la page, ou par-dessus si elle est étroite) depuis l’heure d’une note ou une source du compte
  rendu, à la bonne phrase. Au-delà de deux écrans, une ligne de liens vers ses parties reste en
  haut et montre où vous en êtes.
- **Temps de parole** (panneau Transcription) : la part de chaque intervenant et le total, calculés
  sur votre ordinateur à partir des heures des phrases. Tant que les intervenants ne sont pas
  distingués, en fin de réunion : vous face aux autres. Les apartés, les échos et les silences ne
  comptent pas ; quand deux personnes parlent en même temps, ce moment est partagé entre elles. Il
  suit un intervenant renommé, une phrase supprimée et la retranscription ; aucun appel à une IA,
  rien n'est envoyé, affiché aussi pour une réunion confidentielle, et absent du compte rendu, des
  exports et de `khairan mcp`.
- **Correction d'une phrase à la main** une fois la réunion terminée (panneau Transcription, crayon)
  : la recherche, les exports, les fichiers `.khairan` et un nouveau compte rendu lisent la
  correction ; le texte transcrit peut être rétabli, la retranscription de fin de réunion ne la
  défait jamais, et le mot corrigé s'ajoute au vocabulaire en un clic.
- **Réécouter une réunion** (facultatif, désactivé par défaut) : activez « Conserver l'audio de la
  réunion » avant ou pendant l'écoute (ou pour toutes les nouvelles réunions dans Réglages →
  Confidentialité), puis cliquez une phrase de la transcription pour l'entendre : lecture/pause, ±5
  s, vitesse. Une seule piste compacte (votre micro et l'appel mélangés, environ 11 Mo par heure),
  conservée sur cet ordinateur seulement : jamais dans un export, un fichier
  `.khairan`, le serveur MCP ou un compte rendu, et jamais pour une réunion confidentielle. Pendant
  toute la durée d'un aparté, votre micro y est muet (ce que les autres ont dit reste), et les
  phrases dites en aparté sont coupées. «
  Supprimer l'audio » sur la page de la réunion ; il part aussi avec la réunion (quand elle quitte
  la corbeille) et avec la durée de conservation des transcriptions. Les phrases reçues dans un
  fichier `.khairan` fusionné n'ont pas d'audio. Prévenez les participants que la réunion est
  enregistrée.

## Extraits et chapitres

**Extraits** : gardez seulement le moment important d'une réunion. Dans la transcription, « Choisir
un passage » met une case à cocher devant chaque phrase (Espace en coche une, Maj+Espace toutes
celles depuis la dernière cochée, Échap quitte) ; tapez un titre ou un commentaire facultatif puis «
Enregistrer comme extrait ».

Un moment marqué du bloc-notes en devient un aussi (son bouton dans la section Notes : les phrases
dites 30 s avant et après, son libellé pour titre). Les apartés ne peuvent jamais être choisis.

Les extraits sont listés dans la section « Extraits » de la réunion et dans l’onglet « Notes et extraits » du
projet, et la Recherche les trouve par leur titre.

Chacun se copie ou s'enregistre en texte avec sa ligne de contexte (« Comité hebdomadaire, 12 mars
2026, 10:42–10:44 »), en Markdown, ou en fichier `.khairan` (une courte réunion qui ne contient que
ses phrases, protégeable par un mot de passe ; le destinataire l'ouvre comme tout fichier de
réunion), se renomme ou se supprime.

Quand l'audio de la réunion est conservé sur cet ordinateur, « Exporter l'audio… » enregistre aussi
le passage en court fichier audio (`.m4a` sur macOS, `.ogg` sur Linux, `.wav` sur Windows), seulement à votre demande et
là où vous le choisissez : les apartés n'y sont jamais, et il n'est jamais mis dans le fichier
`.khairan`.

Un extrait pointe vers ses phrases au lieu de les copier : une phrase retranscrite ou un intervenant
renommé s'y voit. Supprimer une réunion masque ses extraits avec elle jusqu'à ce qu'elle quitte la
corbeille ; la rendre confidentielle les supprime, et une réunion confidentielle n'en a aucun. Rien
n'est envoyé nulle part : vous transmettez vous-même le texte ou le fichier.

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

## Import

- **Import d'un enregistrement** : un fichier audio ou vidéo (WAV, MP3, M4A/AAC, MP4/MOV, OGG/Opus,
  FLAC…) devient une réunion : « Importer » → « Un enregistrement audio ou vidéo… » dans la fenêtre
  Réunions, ou le fichier déposé dessus, ou `khairan import <fichier>`. Titre, date, projet,
  confidentialité et contexte sont demandés d'abord ; la transcription se fait sur votre ordinateur
  dans la langue du projet (sinon celle des réglages), intervenants distingués, et peut être
  annulée. Pas pendant l'écoute d'une réunion : importez une fois l'écoute arrêtée. Démarrer
  l'écoute annule un import en cours (une réunion en direct ne se refait pas, un import si) :
  Khairan le signale, et vous le relancez après la réunion. Le fichier n'est ni copié ni modifié, et
  aucun compte rendu n'est rédigé sans votre demande. Sous Linux et Windows, Opus et quelques
  autres codecs demandent `ffmpeg` (`sudo apt install ffmpeg`, ou `winget install ffmpeg` ; Khairan ne
  l'installe pas). Sous macOS, le FLAC
  dans Ogg et le WebM/Matroska ne sont pas pris en charge.
- **Une réunion loin de votre ordinateur** : enregistrez-la avec le dictaphone de votre téléphone ou un
  enregistreur, après avoir prévenu les participants. Envoyez ensuite le fichier sur votre
  ordinateur (AirDrop, câble, Quick Share…) et importez-le comme ci-dessus. Khairan propose la date et
  l'heure de l'enregistrement, pas celles de la copie, quand le fichier ou son nom les donne : vérifiez-les
  avant d'importer. Effacez ensuite l'enregistrement du téléphone si vous n'en avez plus besoin.
  L'[application du téléphone](phone.fr.md) (en cours de développement) enregistre la réunion et en écrit le
  texte elle-même.
- **Import d'une transcription** faite par un autre outil : WebVTT (`.vtt`), SubRip (`.srt`), texte
  (`.txt`, une ligne `Nom : phrase` par réplique, horaires facultatifs) ou Markdown (`.md`, gardé
  comme notes de la réunion ; une section « Transcript » ou « Transcription » y est lue comme la
  transcription). « Importer » → « Une transcription (VTT, SRT, texte, Markdown)… » dans la fenêtre
  Réunions, ou le fichier déposé dessus, ou `khairan import <fichier>`. Les intervenants gardent
  leur nom, `Me` (ou `Moi`) c'est vous ; la réunion n'a pas d'audio. Un fichier Markdown dont
  l'en-tête donne un `id` n'est importé qu'une fois. Aucun compte rendu n'est rédigé sans votre
  demande.
- **Import de plusieurs transcriptions, ou de votre historique Granola** (expérimental) : un dossier
  de fichiers de transcription (sous-dossiers compris), comme les fichiers Markdown qu'écrivent les
  outils d'export de Granola, ou le fichier CSV que Granola envoie depuis Réglages → Profil → «
  Generate CSV » (titre, date, participants, vos notes et le résumé de Granola comme notes de la
  réunion, la transcription quand l'export la contient). « Importer » → « Un dossier de
  transcriptions ou un export Granola… » dans la fenêtre Réunions liste ce qui a été trouvé et
  laisse choisir, ou déposez le `.csv` sur la fenêtre, ou `khairan import <dossier ou export.csv>`.
  Les notes déjà importées sont reconnues par leur identifiant Granola et ignorées. Khairan ne lit
  pas les fichiers de Granola (chiffrés) et ne se connecte pas à son service : seulement ce que vous
  avez exporté, sur votre ordinateur.
