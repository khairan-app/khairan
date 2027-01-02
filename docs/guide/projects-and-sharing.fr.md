*[← README](../../README.fr.md) · [English](projects-and-sharing.md)*

# Projets et partage

## Projets

**Projets** : regroupez les réunions à la main (comité hebdomadaire, suivi d'un client…) et
retrouvez au même endroit leurs réunions, comptes rendus, actions en attente et décisions. Chaque
projet a un contexte de base (texte et documents de référence) et un format de compte rendu repris
pour chacune de ses réunions ; choisissez le projet en démarrant l'écoute (Khairan présélectionne le
plus probable ; aussi depuis la barre de menus et ⌘K) ou après, et filtrez réunions et actions par
projet.

Les réunions récurrentes déjà dans l'historique sont suggérées comme projets, à relire avant tout
rattachement.

Un projet s'ouvre sur une **Vue d'ensemble** : son état, les actions en attente (en retard d'abord),
la prochaine réunion et les dernières décisions, avec la question à l'IA. Quatre autres onglets
contiennent le reste : **Réunions** (chaque réunion qui a un compte rendu le déplie sur place, et un
interrupteur les déplie tous), **Notes et extraits**, **Actions et décisions**, et **Contexte et
réglages**.

### Comptes rendus, langue et réglages

Un projet peut fixer la langue de ses réunions (un client anglophone, par exemple) : transcription,
retranscription et compte rendu. Chaque compte rendu d'un projet commence par « Depuis la dernière
fois » : ce que sont devenues les actions et questions laissées ouvertes par les réunions
précédentes (une action reprise en réunion n'est pas dupliquée). Régénérer un compte rendu garde
votre avancement sur ses actions : celles cochées faites (même reformulées), celles notées pendant
l'écoute, et une échéance qu'une réunion suivante a déplacée.

Un projet peut aussi restreindre les réglages de Khairan pour ses réunions : dossiers lisibles et
connecteurs, vérification avec le code et les outils, conservation plus courte des transcriptions,
ou toutes confidentielles. Il peut aussi utiliser un autre agent, modèle ou niveau de réflexion par
usage (recherches, compte rendu, notes). Un projet confidentiel porte un cadenas dans son en-tête et
dans la liste des projets.

### Exporter, fusionner et chercher

Un projet s'exporte en modèle TOML et s'importe sur un autre ordinateur ou chez un collègue (sans
dépôts, connecteurs ni documents ; l'import ne change jamais l'agent utilisé), et tout un projet
s'exporte en un seul document Markdown (contexte, état, actions, décisions et tous les comptes
rendus). Deux projets peuvent être fusionnés en un seul (un projet confidentiel, seulement dans un
autre projet confidentiel), et la Recherche peut se limiter à un projet (la question à l'IA aussi).

### Ce que l’agent fait pour un projet

Pendant l'écoute d'une réunion de projet, « *Khairan, où en est l'action sur le verrou de créneau ?*
» répond à partir des actions en attente du projet (avec leur vérification), de ses décisions
valables et de son état.

L'agent peut vérifier les actions en attente d'un projet, en lecture seule, dans ses dépôts et
connecteurs : pour chacune, il propose un état avec sa preuve (changement fusionné, ticket fermé…),
que vous confirmez ou écartez. Khairan ne ferme jamais une action tout seul.

### Actions dites faites, et actions oubliées

Quand quelqu'un dit, dans une réunion du projet, qu'une action laissée ouverte par une réunion
précédente est faite, Khairan propose de la cocher, avec la phrase et la réunion : « Dite faite le
12 mars : « … » ». Vous pouvez la **Cocher** ou la **Laisser ouverte** : une action laissée ouverte
n'est plus proposée pour ce que cette réunion a dit, même si son compte rendu est réécrit. La
proposition s'affiche sur la réunion, dans « Décisions & actions », sur le projet et dans le brief
avant la prochaine réunion ; quand la vérification de l'agent a aussi trouvé quelque chose, les deux
s'affichent ensemble. Un aparté n'est jamais cité, une réunion confidentielle ne propose rien, et une
réunion mise à la corbeille emporte ses propositions.

Une action ouverte, sans échéance, dont aucun compte rendu n'a parlé depuis un mois est listée à
part, sous **Toujours d'actualité ?** : **Garder** (la question ne revient pas avant un mois),
**Donner une date** ou **Abandonner**. Il n'y a pas de notification. Tout cela reste sur l'ordinateur
qui a écrit les comptes rendus : vos autres appareils ne reçoivent que l'action une fois cochée,
datée ou abandonnée.

À la demande, l'agent rédige aussi un état du projet (où il en est, points d'attention, prochaines
étapes), tenu à jour après chaque nouveau compte rendu et oublié quand une de ses réunions devient
confidentielle, est supprimée (mise à la corbeille comprise) ou change de projet (jusqu'au compte
rendu suivant). Les actions en attente et les décisions de cette réunion ne sont plus envoyées non
plus ; ce que disent déjà les comptes rendus enregistrés d'autres réunions y reste, sauf si vous les
régénérez, et une échéance qu'elle a donnée à l'action d'une autre réunion reste aussi. L'agent peut
aussi proposer une mise à jour du contexte de base, appliquée seulement si vous l'acceptez. Quand
une réunion prend une décision qui en remplace une plus ancienne du projet, le compte rendu le
signale et l'ancienne décision apparaît comme remplacée (vous pouvez indiquer qu'elle tient
toujours).

### Calendrier, premiers pas et brief

La série d'une réunion récurrente du calendrier peut être rattachée à un projet : ses prochaines
occurrences le rejoignent d'elles-mêmes.

Tant qu'un projet n'a aucune réunion, sa page propose la suite : démarrer l'écoute, rattacher des
réunions, écrire une note, ou préparer son contexte de base avec quelques questions facultatives
(objectif, interlocuteurs, échéances, vocabulaire, points d'attention).

Avant une réunion, la préparation d'une réunion prévue affiche un brief : actions ouvertes (en
retard d'abord, avec la vérification de l'agent), décisions de la dernière réunion et questions
restées ouvertes. La vue d'ensemble du projet montre les mêmes éléments, avec la prochaine réunion
prévue. Quand l'écoute démarre dans une réunion d'un projet, une
notification rappelle ses actions en retard. La page du projet permet aussi de poser une question à
l'IA sur ses seules réunions (« qu'a-t-on décidé pour l'export ? »).

## Exports

- **Exports** : copie mise en forme pour Teams/Slack/mail, Markdown, PDF, fichier Word (`.docx` : le
  compte rendu, les actions en tableau, vos notes, sans la transcription) qu'un collègue peut
  modifier, transcription `.txt`, sous-titres `.srt` / `.vtt`, et un fichier `.khairan` pour un
  autre utilisateur de Khairan (ci-dessous). Sur Mac et Windows, le PDF est proposé sous le titre de la
  réunion ou de la note.
- **Depuis le téléphone** (application en cours de développement) : le bouton de partage d'une réunion
  donne son compte rendu à une autre application, en texte ou en PDF, sans la transcription.

## Partager une réunion

**Partager une réunion avec un autre utilisateur de Khairan** : dans le menu d'export d'une réunion,
« Partager en fichier Khairan… » demande si la transcription en fait partie, puis enregistre un
fichier `.khairan` (compte rendu avec ses liens https vers le code et les outils, décisions, actions
avec leur vérification, noms des participants et, si demandé, la transcription sans les apartés). En
option, « Protéger par un mot de passe » chiffre le fichier (8 caractères au moins ; il ne peut pas
être récupéré : transmettez-le au destinataire par un autre moyen que le fichier).

La personne qui le reçoit double-clique dessus (aussi quand Khairan est déjà lancé)
ou passe par Réunions → « Importer » → « Un fichier Khairan (.khairan, .zip)… » (et saisit le mot de
passe d'un fichier protégé) : une fenêtre montre ce qu'il contient (titre, date, nom de l'expéditeur
tel qu'il l'a saisi, nombres, transcription ou non) et propose une nouvelle réunion (projet,
confidentielle ou non) ou « Fusionner avec une réunion existante » : votre réunion du même moment
est présélectionnée, ou vous choisissez une de vos réunions récentes (recherche par titre).

Une fusion réunit les deux transcriptions dans l'ordre du temps sans les phrases entendues des deux
côtés (les vôtres sont gardées), ajoute les décisions, actions et liens que vous n'avez pas encore,
ne retire rien, garde le titre, le projet et la confidentialité de votre réunion, puis rédige un
nouveau compte rendu comme « Régénérer » (seulement par l'IA locale pour une réunion
confidentielle).

Rien n'est écrit avant « Importer » ou « Fusionner ». Un fichier déjà importé ou fusionné ouvre sa
réunion ; un export plus récent propose la mise à jour (pour un fichier fusionné : seul son nouveau
contenu est ajouté).

Même chose en ligne de commande :
`khairan export <id> --format khairan [--transcript] [--password-file <fichier>]`,
`khairan import <fichier>.khairan [--update] [--merge-into <id de réunion>] [--password-file <fichier>]`
(le mot de passe sur la première ligne du fichier, jamais sur la ligne de commande). Un fichier
`.steno` de Sténo 1.x s'ouvre et s'importe de la même façon, double-clic compris. Jamais une réunion
confidentielle ; rien n'est envoyé nulle part, vous transmettez le fichier vous-même.

## Partager tout un projet

**Partager tout un projet** : sur la page d'un projet, « Partager le projet (fichier Khairan)… »
enregistre un seul fichier `.khairan` avec le modèle du projet (contexte de base, format, langue,
réglages ; ni dépôts, ni connecteurs, ni documents) et ses réunions comme ci-dessus, transcriptions
comprises si demandé, protégé par un mot de passe en option. Les réunions confidentielles sont
laissées de côté et nommées avant l'écriture du fichier ; un projet confidentiel ne peut pas être
partagé.

La personne qui le reçoit l'ouvre comme un fichier de réunion : une fenêtre montre le projet, ses
réunions (celles déjà présentes signalées), l'expéditeur, et propose de créer un nouveau projet (son
modèle n'élargit jamais ses propres réglages) ou d'ajouter les réunions à un projet existant,
confidentiel ou non. Une réunion déjà présente n'est pas dupliquée ; un export plus récent est
proposé en mise à jour ; un second fichier du même projet va dans le projet où est allé le premier.
Un fichier de projet va dans un projet nouveau ou existant ; ses réunions ne sont pas fusionnées une
à une avec des réunions existantes (seul un fichier de réunion l'est).

En ligne de commande :
`khairan export-project <id> [--transcript] [--password-file <fichier>] [--out <dossier>]`, et
`khairan import` pour les deux sortes de fichiers.

## Plusieurs réunions ou projets à la fois

- **Mettre plusieurs réunions dans un projet d'un coup** : cochez-les dans la liste Réunions, puis «
  Projet… », ou utilisez « Rattacher des réunions… » sur la page d'un projet pour chercher, par
  titre ou par date, celles qui n'en ont pas. Un projet confidentiel est d'abord confirmé, avec le
  nombre de réunions qu'il rend confidentielles. Les comptes rendus déjà rédigés ne sont pas refaits
  : le message le dit.

**Sélectionner plusieurs réunions ou projets pour les partager ou les supprimer d'un coup** : une
case à cocher sur chaque ligne des listes Réunions et Projets, « Tout sélectionner » pour les lignes
affichées (après recherche et filtres), Échap pour tout désélectionner. « Partager… » enregistre un
fichier `.khairan` par réunion (ou par projet, avec ses réunions), tous dans un même `.zip` : vous
choisissez une seule fois si les transcriptions y vont, et pouvez donner un mot de passe pour tous
les fichiers ; les réunions confidentielles, prévues ou en cours d'écoute et les projets
confidentiels sont laissés de côté et nommés avant l'écriture de l'archive.

Le destinataire ouvre le `.zip` par Réunions → « Importer » → « Un fichier Khairan (.khairan, .zip)…
» : une fenêtre liste chaque réunion ou projet qu'il contient (ceux déjà là sont signalés) et
importe les nouveaux en un clic, les réunions dans le projet de son choix ou aucun, chaque projet
dans un nouveau projet ou celui où il est déjà allé. La fusion reste une action fichier par fichier.
Un double-clic sur un `.zip` ouvre l'outil d'archives du système ; chaque fichier `.khairan` qu'il
contient s'ouvre aussi seul.

« Supprimer… » : une seule confirmation dit combien seront supprimés et nomme, avec la raison, ceux
qui sont laissés de côté : une réunion en cours d'écoute ou pas encore eue ; pour les projets, le
même choix que pour un seul (garder leurs réunions, sans projet, ou les supprimer aussi), et un
projet dont une réunion est en cours d'écoute est laissé de côté quand ses réunions seraient
supprimées. Les réunions vont à la corbeille (ci-dessous) ; les projets, avec leur contexte et leurs
documents, sont supprimés définitivement.

Même chose en ligne de commande (`meetings delete` supprime définitivement) :
`khairan export-selection --meetings <id>… | --projects <id>… --out <dossier> [--transcript] [--password-file <fichier>]`,
`khairan import <fichier>.zip`, `khairan meetings delete <id>… [--yes]`.

## Corbeille, étiquettes et personnes

- **Une réunion supprimée reste 30 jours dans la corbeille** : depuis sa page, un clic droit, une
  sélection, « Récents » ou avec son projet, sans question pour une seule mais avec « Annuler » dans
  le message (un compte rendu en cours de rédaction est abandonné, et « Annuler » le relance). «
  Corbeille » en bas de Réunions les liste avec le jour de leur suppression et les jours restants :
  « Restaurer » (sans son projet s'il a été supprimé), « Supprimer définitivement » et « Vider la
  corbeille », qui effacent tout de suite et pour de bon la transcription, le compte rendu et
  l'audio conservé. Rien ne lit une réunion dans la corbeille ; la durée de conservation choisie
  dans les Réglages continue de s'y appliquer.
- **Étiquettes** : donnez à une réunion vos propres étiquettes (« recrutement », « à relire »…) sous
  son titre, ou ajoutez et retirez-en une sur chaque réunion sélectionnée avec le bouton étiquette
  de la barre de sélection de la liste Réunions ; les étiquettes déjà utilisées sont suggérées
  pendant la saisie, et la casse ne fait pas deux étiquettes. La liste Réunions (Filtres) et la
  Recherche n'affichent que les réunions qui portent une étiquette. Les étiquettes vont dans
  l'en-tête `tags` du coffre de notes, dans le fichier `.khairan` d'une réunion (l'importer ajoute
  les étiquettes de l'expéditeur, que vous pouvez retirer) et dans `search_meetings` de
  `khairan mcp` (un filtre `tag`). Vous seul les tapez : l'IA n'en propose jamais. Une réunion
  confidentielle garde ses étiquettes sur cet ordinateur et reste hors de `khairan mcp` et des
  exports, comme avant.
- **Personnes** : le nom d'un participant, sous le titre d'une réunion ou dans la Recherche, ouvre
  sa page : ses réunions, tous projets confondus (la plus récente d'abord), les actions qu'il doit
  encore (celles en retard d'abord) et les décisions de ces réunions. Elle est réunie sur cet
  ordinateur à partir des invités du calendrier, des intervenants nommés et des responsables
  d'actions, sans appel à une IA, sans photo ni recherche ailleurs. Le même nom écrit autrement («
  L. Martin ») se réunit à la main avec « Même personne qu'un autre nom… », et se sépare d'un clic.
  Les réunions confidentielles y figurent (la page reste sur l'ordinateur) ; `khairan mcp` ne donne
  pas cette page.
