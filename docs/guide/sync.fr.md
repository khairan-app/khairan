*[← README](../../README.fr.md) · [English](sync.md)*

# Synchroniser vos appareils

Khairan fonctionne sans rien synchroniser. Si vous l'utilisez sur plusieurs ordinateurs, Réglages →
Synchronisation leur fait partager vos notes, vos projets et vos réunions. Il y a trois chemins,
tous éteints au départ, et vous pouvez en activer plusieurs :

- **en direct entre vos appareils**, par le Wi-Fi ou par Tailscale ;
- **par votre espace en ligne** (iCloud Drive, Google Drive, OneDrive, Dropbox ou Nextcloud), avec des
  fichiers chiffrés ;
- **par un dossier ou un dépôt git** : vos notes y sont des fichiers Markdown, que vous pouvez ouvrir
  dans une autre application ([Synchroniser avec un dossier](notes.fr.md#synchroniser-avec-un-dossier)).
  C'est le seul chemin qui ne chiffre rien et qui ne porte que des notes.

Rien ne passe par un serveur de Khairan : il n'y en a pas. Il n'y a pas de compte à créer non plus.

La suite de cette page parle des deux premiers chemins, qui relient vos appareils entre eux.

## Ce qui est échangé

- Vos notes hors réunion, avec leurs tags, leurs dossiers et leurs fichiers joints.
- Vos projets, avec leur contexte et leurs documents.
- Vos réunions, une fois finies : transcription, corrections, bloc-notes, compte rendu, décisions,
  actions, extraits, noms des intervenants.
- Ce que vous supprimez ou mettez à la corbeille.

**Ne partent jamais** :

- **l'audio**, gardé ou non, ni les fichiers son et vidéo joints à une note ;
- **ce qui est confidentiel** : une note, une réunion ou un projet confidentiels. Si vous rendez
  confidentielle une note que vos autres appareils ont déjà, ils l'apprennent et elle le devient aussi
  chez eux, sans que rien d'autre ne parte ;
- les apartés et les lignes privées du bloc-notes d'une réunion ;
- une réunion en cours ou seulement prévue, tant qu'elle n'est pas finie. De celle que votre ordinateur
  écoute, [un téléphone relié](phone.fr.md) montre le titre, le projet, l'application de l'appel et depuis
  quand, jamais ce qui s'y dit.

Restent aussi sur l'ordinateur où ils sont : vos réglages, vos modèles de note, vos formats de compte
rendu, les versions précédentes d'un compte rendu et ses traductions.

Tous vos appareils reliés partagent une seule note du jour. Les lignes ajoutées sur deux appareils qui ne
pouvaient pas se joindre sont réunies. Quand les deux y ont écrit librement, un texte reste et l'autre
est gardé dans une note « conflit ». Comme pour toute note, rien d’une note confidentielle n’est échangé.

Le texte d'une note peut arriver avant ses images et ses fichiers. Leur place y est alors marquée « pas
encore arrivé », et ils s'y affichent dès qu'ils sont là.

Ce qui arrive ne déclenche rien : ni appel à une IA, ni notification, ni export.

## Relier deux ordinateurs

1. Sur le premier ordinateur, dans Réglages → Synchronisation, activez « En direct entre vos
   appareils », puis « Relier un autre appareil ». Un code s'affiche. Il est valable 10 minutes, une
   seule fois.
2. Copiez-le et envoyez-le à l'autre ordinateur, par exemple dans un message à vous-même. Gardez-le
   pour vous : il donne accès à vos notes et à vos réunions.
3. Sur l'autre ordinateur, choisissez « Relier cet ordinateur à un autre », collez le code, puis
   « Relier ».

Les notes, les projets et les réunions des deux ordinateurs sont réunis et rien n'est effacé. Deux
projets du même nom n'en font plus qu'un, et si leurs contextes diffèrent, l'un des deux est gardé
comme document du projet. Vous pouvez continuer à utiliser Khairan pendant ce temps.

Pour relier un troisième ordinateur, demandez un code à n'importe lequel des deux.

## Relier un téléphone

L'application Android est en bêta, celle pour iPhone en cours de développement : [Khairan sur votre
téléphone et votre montre](phone.fr.md) dit ce qu'elles font et comment installer la bêta.

1. Sur l'ordinateur, dans Réglages → Synchronisation, activez « En direct entre vos appareils », puis
   « Relier un autre appareil ». Un QR code s'affiche, avec le même code en texte. Il est valable
   10 minutes, une seule fois.
2. Sur le téléphone, ouvrez Khairan et touchez « Relier à un ordinateur ». Ce bouton est aussi dans
   Réglages → Synchronisation.
3. Scannez le QR code. S'il n'est pas lu, copiez le code sur l'ordinateur, envoyez-le au téléphone et
   touchez « Coller un code ».

Le téléphone et l'ordinateur doivent être sur le même Wi-Fi, ou reliés par Tailscale : le téléphone ne
passe pas par votre espace en ligne. Il se synchronise quand Khairan y est ouvert.

## En direct entre vos appareils

Les deux ordinateurs doivent être allumés, avec Khairan ouvert, et sur le même réseau. Quand vous êtes
ailleurs, [Tailscale](https://tailscale.com) les relie s'il est installé sur les deux ; Khairan
l'utilise sans rien y changer.

Ce que vous changez arrive sur l'autre appareil en quelques secondes. Un appareil éteint, ou sur un
autre réseau, est noté « Hors de portée » et rattrape son retard à son retour.

Les échanges sont chiffrés d'un appareil à l'autre, et chacun vérifie que l'autre est bien un des
vôtres. macOS demande une fois si Khairan peut accéder au réseau local : sans votre accord, les deux
ordinateurs ne se voient pas.

Le pare-feu de Windows demande lui aussi s'il faut autoriser Khairan, quand vous activez « En direct
entre vos appareils ». Sans votre accord, vos autres appareils ne trouvent pas cet ordinateur, et un
téléphone ne peut pas s'y relier. Pour changer d'avis : Sécurité Windows → Pare-feu et protection du
réseau → Autoriser une application via le pare-feu, puis « Modifier les paramètres » et cochez
« Privé » et « Public » pour Khairan. Windows demande pour cela un compte administrateur.

## Par votre espace en ligne

« Choisir… » propose les espaces en ligne trouvés sur cet ordinateur, ou le dossier de votre choix.
Khairan y crée un dossier « Khairan », où il ne met que des fichiers chiffrés. Choisissez le même
dossier sur chacun de vos ordinateurs, reliés par un code comme ci-dessus.

Ce chemin marche aussi quand l'autre ordinateur est éteint. Les changements arrivent au rythme de
votre service en ligne, d'ordinaire en une ou deux minutes.

- **Votre service ne peut pas lire ces fichiers** : la clé reste sur vos appareils. Il voit combien il
  y en a, leur taille et leur date.
- **Ce n'est pas une sauvegarde.** Si vous perdez tous vos appareils reliés, la clé est perdue et ces
  fichiers ne peuvent plus être lus.
- « Arrêter » cesse d'utiliser cet espace et y laisse les fichiers déjà écrits.

## Un même dossier Markdown sur deux ordinateurs

Si vos notes sont aussi dans un dossier de fichiers Markdown, un coffre Obsidian par exemple, votre
service en ligne ou git peut amener ce dossier sur vos deux ordinateurs. Quand ils sont reliés, **un
seul le tient à jour** : celui qui le fait depuis le plus longtemps. Sinon, chaque changement y
arriverait deux fois. Sur l'autre, Réglages → Synchronisation indique « « Ordinateur du bureau » tient
déjà ce dossier à jour », et vos notes y restent synchronisées.

- **« Le tenir à jour ici »** fait prendre la suite à cet ordinateur, et l'autre s'arrête dès qu'il
  l'apprend. Ce que vous avez écrit dans les fichiers entre-temps rejoint vos notes, ou est gardé à
  côté. Un fichier renommé renomme sa note, sauf si elle a changé aussi ; un fichier déplacé revient à
  la place de sa note.
- **« Tenir les deux à jour »** est fait pour deux dossiers séparés, qu'aucun service en ligne ni
  dépôt git ne relie.
- Si plus aucun ordinateur ne tient ce dossier à jour, Khairan vous le dit dans la liste des notes et
  attend votre choix : rien ne reprend tout seul.

À son démarrage et au réveil de l'ordinateur, Khairan prend des nouvelles de vos autres ordinateurs
avant de toucher à ces dossiers, 30 secondes au plus. L'ordinateur qui prend la suite laisse aussi un
petit fichier dans le dossier caché `.khairan`, pour que l'autre le sache même hors de portée :
laissez-le en place.

## Quand deux appareils changent la même chose

Le changement le plus récent l'emporte, chose par chose : le titre changé sur l'un et le tag ajouté
sur l'autre sont gardés tous les deux.

Un texte écrit des deux côtés n'est jamais perdu. L'un des deux reste en place, l'autre est gardé à
côté : une note « … (conflit <date>) », un document « Contexte remplacé le … » dans le projet, une
ligne de plus dans le bloc-notes de la réunion. Deux transcriptions de la même réunion sont réunies en
une seule.

L'historique d'une note garde aussi le texte qu'un autre appareil a remplacé, avec la mention « Avant
la synchronisation avec un autre appareil ».

## Ce que vous supprimez

Une note ou une réunion mise à la corbeille sur un appareil y va aussi sur les autres, pour 30 jours.
Ce qui est supprimé définitivement l'est partout.

Si beaucoup de choses disparaissent d'un coup sur un autre appareil (plus de 20 notes ou réunions, et
plus d'un cinquième d'entre elles), ou à la première rencontre de deux ordinateurs, rien n'est
supprimé ici sans votre accord. Réglages → Synchronisation vous dit ce qui a disparu là-bas (« Voir la
liste ») et vous laisse le choix : « Supprimer ici aussi », ou « Tout garder », qui remet aussi tout sur
vos autres appareils.

La durée de conservation des transcriptions ne joue que sur l'ordinateur où vous l'avez réglée.

## Retirer un appareil, ou tout arrêter

« Retirer », à côté d'un appareil, l'écarte du groupe : ce qu'il a déjà y reste, et il ne reçoit plus
rien. S'il est perdu ou s'il n'est plus à vous, retirez-lui aussi l'accès à votre espace en ligne,
dans les réglages de ce service : il garde la clé des fichiers qui s'y trouvent.

« Ne plus synchroniser » sort cet ordinateur du groupe. Les données restent ici et sur les autres.

## Des versions différentes de Khairan

Vos appareils n'ont pas besoin d'avoir la même version : à partir de la 2.0.0, toutes les versions
échangent entre elles. Quand l'une connaît quelque chose de plus, l'autre le laisse de côté sans rien
effacer, et le reçoit une fois mise à jour. Réglages → Synchronisation l'indique sous l'appareil
concerné et dit lequel des deux mettre à jour.

## Sauvegardes et copies

Après la remise en place d'une ancienne sauvegarde, Khairan le voit, rattrape ce qui manque auprès des
autres appareils et vous demande avant de supprimer quoi que ce soit.

Si vous copiez le dossier de données de Khairan sur un autre ordinateur, la synchronisation s'y arrête
pour ne pas confondre les deux : reliez-le comme un nouvel ordinateur.
