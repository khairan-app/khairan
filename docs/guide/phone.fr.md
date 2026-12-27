*[← README](../../README.fr.md) · [English](phone.md)*

# Khairan sur votre téléphone et votre montre

L'application Android est en bêta : [rejoignez le test](https://khairan.app/beta/) pour l'installer depuis
Google Play. Celle pour iPhone est en cours de développement : elle n'est pas encore sur l'App Store.
Cette page dit ce qu'elles font.

L'application est gratuite et sans compte. Elle marche seule, ou reliée à votre ordinateur.

## Ce qu'il vous faut

- **Un iPhone** avec iOS 26 ou plus, ou **un téléphone Android** avec Android 10 ou plus. Android affiche
  l'application avec un composant que Google Play met à jour, « Android System WebView » ou Chrome : si le
  vôtre est trop ancien, Khairan le dit et ouvre sa page dans Google Play.
- **Pour enregistrer une réunion** : un téléphone capable d'en écrire lui-même le texte, parce que le
  son ne le quitte jamais. Sur Android, il lui faut au moins 4 Go de mémoire. Un téléphone qui n'en est
  pas capable le dit avant d'enregistrer, et tout le reste marche.
- **Au poignet**, si vous le voulez : une Apple Watch avec watchOS 26 ou plus, ou une montre avec
  Wear OS 5 ou plus.

## Seul, ou relié à votre ordinateur

| | Téléphone seul | Relié à un ordinateur |
|---|---|---|
| Écrire, ranger et retrouver vos notes | Oui | Oui, les mêmes notes que sur l'ordinateur |
| Enregistrer une réunion et en écrire le texte | Oui | Oui |
| Relire les réunions de l'ordinateur | Non | Oui |
| Avoir un compte rendu, avec ses décisions et ses actions | Non | Oui |
| Poser une question à l'IA | Non | Oui |

Il n'y a pas d'IA dans le téléphone pour rédiger ou répondre : c'est celle que vous avez choisie sur
votre ordinateur qui le fait, à votre demande. Pour les relier : [Relier un
téléphone](sync.fr.md#relier-un-téléphone).

## Enregistrer une réunion

1. Touchez le micro, au milieu de la barre du bas. Choisissez une réunion du jour, ou donnez un nom à
   une autre. Vous pouvez choisir son projet, et la rendre confidentielle.
2. Prévenez les personnes présentes, et demandez leur accord.
3. Touchez « Démarrer l’enregistrement ». Rien n'est enregistré avant.

Posez le téléphone sur la table : il entend mieux tout le monde. L'enregistrement continue quand l'écran
se verrouille et quand vous ouvrez une autre application. « Marquer », « Pause » et « Arrêter » restent
sous la main : dans la Dynamic Island et sur l'écran verrouillé d'un iPhone, dans une notification sur
Android.

Pendant la réunion :

- « En direct » montre le texte, quelques secondes après la parole ;
- « Notes » garde ce que vous tapez, à sa place dans la réunion ;
- « Demander » pose une question à l'IA de votre ordinateur ([plus bas](#compte-rendu-et-questions)) ;
- « Marquer » garde un moment à retrouver ;
- « Aparté » : ce qui est dit pendant un aparté n'est jamais lu par une IA et ne part sur aucun autre
  appareil.

**Khairan enregistre ce que le micro du téléphone entend.** Il n'enregistre ni un appel passé avec ce
téléphone, ni une visio ouverte dans une autre application. Quand un appel ou une autre application prend
le micro, l'enregistrement se met en pause et une notification le dit. Il ne reprend que si vous touchez
« Reprendre ».

**Le téléphone écrit le texte lui-même**, sans réseau. Il télécharge une seule fois ce qu'il lui faut,
en Wi-Fi seulement sauf si vous en décidez autrement (Réglages → Transcription vocale) : environ 530 Mo sur
Android ; sur iPhone, le modèle de votre langue, fourni par Apple, et environ 40 Mo pour distinguer les
voix. Vous pouvez enregistrer avant : le texte viendra après. Sur Android, la langue est reconnue toute
seule ; sur iPhone, choisissez-la avant de démarrer.

**Le son est effacé dès que le texte est écrit**, sauf si « Conserver l’audio » est activé. S'il n'y a
plus de place, si la batterie se vide ou si le téléphone ferme Khairan, tout ce qui précède est gardé.

## Relire une réunion

« Réunions » rassemble celles de tous vos appareils reliés : compte rendu, décisions, actions, notes et
transcription. Gardez le doigt sur une phrase pour la copier ou la corriger ; touchez le nom d'un
intervenant pour le changer. Khairan a entendu deux voix là où il n'y a qu'une personne ? Donnez-leur le
même nom : elles n'en font plus qu'une en haut de la transcription, où l'on choisit de qui lire les phrases.
« Actions » liste ce qui reste à faire : une action s'y coche et s'y corrige. Un triangle signale celles qui
sont en retard, dans l'app comme dans le widget « À faire ».

Vous n'avez pas encore de réunion ? « Voir une réunion d’exemple », dans « Aujourd’hui », en ouvre une
inventée.

## Compte rendu et questions

Avec un ordinateur relié, une réunion sans compte rendu propose « Générer dès que possible ». Pour poser
une question, touchez « Poser une question… » sur la page d'une réunion, ou « Demander » pendant que vous
enregistrez.

**La première fois**, Khairan vous dit quelle IA va lire, ce qu'elle lira et quelle entreprise le reçoit,
puis demande votre accord. Il le redemande si une autre IA peut lire. Pour le retirer : Réglages →
Confidentialité → « Retirer mon accord pour l’IA ».

Si l'ordinateur est éteint ou hors de portée, votre demande attend son retour. Une notification vous dit
quand la réponse ou le compte rendu est là. Application fermée, elle peut tarder : c'est le téléphone qui
décide quand Khairan peut regarder.

**Quand c'est votre ordinateur qui écoute une réunion**, « Aujourd’hui » montre son titre, l'application de
l'appel et depuis quand il l'écoute, jamais ce qui s'y dit. Touchez-la pour poser une question : votre
ordinateur répond avec ce qu'il a entendu, et vos questions rejoignent la réunion quand elle arrive sur le
téléphone.

Une réunion confidentielle n'a ni compte rendu ni réponse sur le téléphone : rien n'en part. Si votre
ordinateur en écoute une, il n'en dit rien au téléphone.

## Widgets et raccourcis

- **iPhone** : « Prochaine réunion », « Nouvelle note » et « À faire » sur l'écran d'accueil ; « Prochaine
  réunion », « Nouvelle note » et « Enregistrer une réunion » sur l'écran verrouillé.
- **Android** : « Prochaine réunion », « Aujourd’hui », « À faire », « Écrire une note… », « Notes » et
  « À faire, en un chiffre ».
- Siri, le Centre de contrôle et les réglages rapides : [Avant et pendant une
  réunion](meetings.fr.md#avant-et-pendant-une-réunion).

Une action se coche dans « À faire » sans ouvrir Khairan. Aucun widget ne démarre un enregistrement : il
ouvre la page où vous le démarrez. D'une réunion confidentielle, ils ne montrent que l'heure ; d'une note
confidentielle, rien.

## Sur une montre

La montre montre votre prochaine réunion, vos actions à cocher et l'essentiel du dernier compte rendu.

- **Pendant que le téléphone enregistre**, elle marque un moment, met en pause et arrête. Avec un
  ordinateur relié, elle pose aussi une question : l'une des deux proposées, ou la vôtre, dictée, qui ne
  part que si vous touchez « Envoyer ». Donnez d'abord votre accord sur le téléphone, en y posant une
  première question.
- **Sans le téléphone**, elle enregistre une réunion ou une note avec son propre micro. Le son passe au
  téléphone dès qu'il est à côté, et nulle part ailleurs, puis s'efface de la montre. C'est le téléphone
  qui en écrit le texte.

La montre et le téléphone se parlent directement, sans serveur. Ce qui est confidentiel ne va jamais sur
la montre : enregistrez ces réunions avec le téléphone. Réglages → Montre choisit ce qu'elle montre et si
elle peut se servir de son micro.

## Vos données

- Sans ordinateur relié, **vos notes et vos réunions ne sont que sur votre téléphone** : elles ne sont
  dans aucune sauvegarde en ligne. Pour en garder une copie : [Exporter depuis un
  téléphone](notes.fr.md#exporter-depuis-un-téléphone).
- Faire entrer des notes : [Importer sur un téléphone](notes.fr.md#sur-un-téléphone), [partager depuis une
  autre app](notes.fr.md#partager-depuis-une-autre-app-vers-un-téléphone).
- Demander votre visage, votre empreinte ou votre code à l'ouverture : [Confidentialité](privacy.fr.md).
- Ce que l'application garde, envoie et demande : [politique de
  confidentialité](../privacy-policy.fr.md).

## En cas de problème

- **« Khairan n’a pas pu s’ouvrir »** : rien n'a été effacé. L'écran dit pourquoi ; touchez « Réessayer ».
- **Une réunion n'a pas de texte** : sa page dit pourquoi. Tant qu'il n'est pas écrit, le son est gardé
  sur le téléphone, et « Réessayer » recommence.
- **Rien n'arrive de l'ordinateur** : vérifiez qu'il est allumé, que Khairan y est ouvert, et que le
  téléphone est sur le même Wi-Fi ou sur Tailscale. Puis Réglages → Synchronisation → « Synchroniser
  maintenant ».
- **Khairan ne revient pas là où vous en étiez** : un téléphone qui manque de mémoire ferme les applications
  qu'il ne montre plus. Pendant une heure, Khairan se rouvre à la même page et à la même ligne ; après, sur
  « Aujourd’hui ». Ce que vous avez écrit est gardé dans les deux cas.
- **Autre chose** : Réglages → À propos → « Envoyer le journal technique ». Il ne contient ni vos notes ni
  vos réunions.
