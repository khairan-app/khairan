*[← README](../../README.fr.md) · [English](summaries-and-agents.md)*

# Comptes rendus et agents IA

Chaque décision et chaque action d’un compte rendu renvoie aux phrases dont elle vient. Khairan
répond aussi à vos questions à la voix en cherchant dans votre code, Jira, Confluence ou Datadog.

## Comptes rendus

- **Compte rendu** : décisions, actions qui / quoi / échéance, questions ouvertes, points
  techniques, vos notes. Les apartés n'y figurent jamais.
- **Comptes rendus sourcés** : chaque décision et action d'un compte rendu renvoie aux phrases d'où
  elle vient, sans appel IA supplémentaire. Dans la section Compte rendu, ▶ les fait écouter quand
  l'audio est gardé et « Voir dans la transcription » ouvre la transcription sur elles, surlignées ;
  les pages Décisions & actions et projet y renvoient aussi. Une décision n'en a que si sa ligne
  garde le texte du compte rendu ; modifier le compte rendu à la main les garde, le rédiger à
  nouveau les remplace.
- **Contexte et documents** : texte libre et documents joints (PDF, Excel, CSV, Word, Markdown… ;
  pas de PDF chiffré) pour orienter le compte rendu ; une section « ⚠️ Changements importants »
  signale ce qui contredit le contexte. Le compte rendu est rédigé quand vous le demandez. Il peut
  aussi être rédigé seul, tout de suite ou après un délai qui laisse le temps de les ajouter :
  choisissez « Toujours rédiger le compte rendu » dans la fenêtre après un arrêt, ou un délai dans
  Réglages → Comptes rendus (« Me demander à chaque fois » revient en arrière).
- **Formats de sortie** : standard, daily, point client, atelier, arbitrage, mail de synthèse,
  message Slack/Teams, et vos propres formats enregistrés sur l'ordinateur, écrits à la main ou
  déduits d'un compte rendu que vous aimez. Une réunion récurrente reprend le format choisi la
  dernière fois.

## Modifier un compte rendu

- **Traduire le compte rendu** (section Compte rendu, « Traduire… ») : le compte rendu en français,
  anglais, espagnol, allemand, italien, portugais ou néerlandais, écrit sur demande par l'agent qui
  rédige vos comptes rendus, sans aucun outil. L'original ne change jamais : un choix affiche l'un
  ou l'autre, la traduction est en lecture seule et signalée quand le compte rendu a changé depuis,
  et la copie, le PDF, le Markdown et le Word prennent ce qui est à l'écran. Une réunion
  confidentielle n'est traduite que par l'IA locale (ses traductions n'ont pas encore été mesurées).
- **Traduire la transcription** (panneau de la transcription, « Traduire… ») : les phrases d'une
  réunion terminée, dans les mêmes langues. Une transcription est longue : une fenêtre dit d'abord
  combien de phrases et de demandes cela représente et quel agent les reçoit ; cela compte dans votre
  abonnement. Les apartés ne sont pas envoyés, ni les noms, les intervenants ou les heures.
  L'original ne change jamais : un choix affiche l'un ou l'autre, chaque phrase traduite garde son
  intervenant, son heure et son écoute, et une phrase pas encore traduite reste en version originale.
  Après une annulation, un échec ou un quota épuisé, « Continuer » n'envoie que les phrases qui
  manquent ; corriger une phrase (dans l'original) retire sa traduction. La copie, le texte, le
  `.srt`, le `.vtt` et le PDF prennent ce qui est à l'écran, avec les heures de l'original. Une
  réunion confidentielle n'est traduite que par l'IA locale, ce qui peut être long (non mesuré). La
  recherche et `khairan mcp` lisent l'original.
- **Modifier le compte rendu à la main** (section Compte rendu, « Modifier ») : le texte est
  enregistré comme une nouvelle version, et les versions de l'agent restent dans l'historique ; «
  Restaurer cette version » en refait une version courante, sous forme de copie. Les exports, la
  copie pour Teams, Slack ou un mail, les fichiers `.khairan` et `khairan mcp` lisent le texte
  modifié. « Régénérer » demande avant de remplacer vos modifications. Modifier ce texte ne change
  pas les tableaux de décisions et d'actions : ils se corrigent à part, voir ci-dessous.
- **Corriger une action ou une décision** là où elle s'affiche (crayon) : le texte, le responsable
  et l'échéance d'une action, le texte d'une décision, dans l'onglet Compte rendu, dans « Décisions
  & actions », sur un projet et sur une personne. Une action qui n'a jamais été convenue se
  supprime, et se rétablit depuis le message qui suit. Vos corrections restent quand le compte rendu
  est réécrit, et une action supprimée ne revient pas. Aucune IA n'est appelée, cela marche donc sur
  une réunion confidentielle ; les exports, les fichiers `.khairan` et `khairan mcp` montrent la
  version corrigée.
- **Cocher une action comme faite** sur l'accueil, dans « Décisions & actions », sur un projet ou
  sur une personne : un message le dit, et son « Annuler » remet l'action à sa place.
- **Cases à cocher de vos notes** : « Décisions & actions » liste aussi celles écrites hors
  réunion, dans un groupe à part ([Notes](notes.fr.md)).

## Votre agent et vos outils

- **Vérification avec le code et les outils** (la « corrélation » dans le code ; désactivée, à la
  demande ou automatique) : le compte rendu est croisé avec vos dépôts et connecteurs.
- **Quota de l'IA épuisé** : quand la limite de votre abonnement est atteinte, le compte rendu (et
  la vérification avec le code et les outils, l'état du projet, la vérification des actions) n'est
  pas perdu : il attend, toujours « en préparation », et repart seul à l'heure de réinitialisation
  donnée par l'agent (sinon après 15 min, 30 min, 1 h, puis toutes les 2 h), avec une notification
  claire et « Réessayer maintenant » sur la page de la réunion. Une question posée pendant une
  réunion échoue tout de suite avec un message clair. La transcription reste sur votre ordinateur,
  et rien n'est envoyé à un autre agent dans votre dos : la page de la réunion propose « Utiliser
  Codex pour ce compte rendu » parmi vos autres agents installés (cette fois seulement), et Réglages
  → Agent IA → « Agent de secours si le quota est épuisé » (désactivé par défaut) confie ces tâches
  à l'agent choisi. Jamais pour une réunion ou un projet confidentiel, et toujours avec la même
  politique en lecture seule.
- **Agent IA absent** : quand l'agent choisi pour les comptes rendus n'est pas installé, la
  transcription est conservée et la page de la réunion propose Réglages → Agent IA, vos autres
  agents installés pour ce compte rendu, ou l'IA locale. Rien n'est envoyé à un autre agent sans
  votre clic.
- **Pas encore d'agent** : quand aucun n'est installé, Réglages → Agent IA explique ce qu'est un
  agent et comment en avoir un, avec « Détecter à nouveau » et l'IA locale.

## IA locale

**IA locale pour les comptes rendus et la reformulation de notes** (facultative, prise en charge en
1.0 ; les mesures sont dans [`docs/local-model.md`](../local-model.md)) : un modèle qui tourne sur
votre ordinateur rédige les comptes rendus, les traduit et reformule vos notes sur demande (« Reformuler »
dans le menu IA de la note, notes confidentielles comprises), sans connexion ni abonnement. Une note trop longue
pour lui est refusée avec un message, jamais reformulée en partie.

Réglages → Agent IA → IA locale propose un catalogue de modèles (rapide, équilibré, meilleure
qualité) avec leur taille de téléchargement, la mémoire nécessaire, leurs langues et leur licence,
et ceux que cet ordinateur peut faire tourner avec une estimation du temps par réunion. Le modèle
conseillé pour cet ordinateur vient en premier : parmi ceux que Khairan a testés sur une réunion
inventée, celui qui a la meilleure note et que cet ordinateur peut faire tourner. Un modèle qui a échoué
au test n’est plus proposé, sauf si vous l’avez déjà. Un modèle pas encore testé est signalé comme tel ;
téléchargez celui que vous voulez (rien n'est téléchargé à l'installation), supprimez-le quand vous voulez.
Si la connexion se coupe un moment, le téléchargement reprend de lui-même là où il en était. Après une
coupure plus longue, Khairan vous le dit, et « Télécharger » reprend au même endroit.

Elle ne fait que rédiger les comptes rendus, les traduire ainsi que les transcriptions, et reformuler
les notes : comme agent par
défaut, questions, vérification avec le code et les outils, vérification des actions, état des
projets et préparation des réunions sont grisés (choisissez un agent IA pour « Recherches et
vérification du code » et « Notes et récapitulatifs » pour les garder). Elle tourne après la
réunion, avec une priorité plus basse que la transcription.

## Questions

- **Commandes vocales** : « *OK Khairan, cherche les erreurs Datadog sur ms-booking depuis hier* »,
  reconnues même en pleine phrase, en français ou en anglais, ou en aparté (⌃⌥Espace maintenu,
  Ctrl+Alt+Espace sous Windows ; sous Linux, Ctrl+Alt+Espace en bascule ; sans raccourci, le bouton
  « Maintenir pour un aparté » de l'écran « En direct »). Réponse courte en notification, réponse
  complète et sourcée dans l'app. Avec Claude Code, l'agent peut s'appuyer sur **vos skills** (Jira,
  Datadog, code…), toujours en lecture seule.
- **Historique** : recherche plein texte (titres des réunions compris), décisions et actions,
  questions en langage naturel, et serveur MCP `khairan mcp` (lecture seule) pour vos agents, qui
  expose aussi les projets (état, actions en attente avec leur vérification, décisions valables), vos
  extraits et vos notes hors réunion (`list_notes`, `get_note`, avec leur dossier), et filtre chaque
  outil par projet et les notes par dossier. Vos demandes à l’IA et leurs réponses sont listées dans
  la Recherche tant que le champ est vide (les dernières d’abord, par projet), aussi depuis « Tout
  voir » dans le panneau de la barre de menu.
