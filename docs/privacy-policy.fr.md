*[← README](../README.fr.md) · [English](privacy-policy.md)*

# Politique de confidentialité de Khairan

Pour l'app Khairan sur iPhone, sur les téléphones Android, sur Apple Watch et sur les montres Wear OS. Dernière
modification le 28 décembre 2026.

Khairan est une app gratuite dont le code est public. « Nous », c'est **Nakile Solutions**, qui la publie : ses coordonnées
sont dans les [mentions légales](https://khairan.app/mentions-legales/) de khairan.app. Pour Khairan sur un ordinateur, voir
[Confidentialité](guide/privacy.fr.md).

## En bref

- Vos notes, vos réunions et vos enregistrements restent sur votre téléphone. Nous ne recevons rien : il n'y a ni
  compte, ni serveur de Khairan, ni publicité, ni mesure d'audience.
- Le son d'une réunion ne quitte jamais votre téléphone. Le téléphone en écrit le texte, puis efface le son, sauf si
  vous choisissez de le garder.
- Un texte ne quitte votre téléphone que si vous le décidez : vous le partagez, vous reliez votre ordinateur, ou vous
  demandez à l'IA de cet ordinateur un compte rendu ou une réponse.
- Ce que vous marquez comme confidentiel ne quitte jamais votre téléphone, sauf si vous le partagez vous-même.

## Ce qui reste sur votre téléphone

- **Vos notes, vos projets, vos réunions et vos réglages** sont dans le dossier de l'app, fermé aux autres apps. Ils
  ne sont pas dans les sauvegardes d'iCloud ni de Google. Un ordinateur relié ou un export est votre autre copie.
- **Les photos de vos notes** sont gardées telles que l'appareil photo les a faites : une photo peut dire où et quand
  elle a été prise. Cela va où va la photo : sur un ordinateur relié, dans un export, ou avec la photo quand vous la
  partagez seule. Le PDF d'une note ne le dit pas. Sur iPhone, vous pouvez enlever le lieu au moment de choisir la photo
  (« Options »).
- **Le son.** Khairan n'enregistre que si vous le lancez, avec le micro de votre téléphone ou de votre montre. Le
  téléphone écrit lui-même le texte. Il efface ensuite le son, sauf si « Conserver l’audio » est activé dans les
  réglages.
- **Les voix.** Pour savoir qui parle, le téléphone compare entre elles les voix d'une même réunion. Ce qu'il a mesuré
  est effacé avec le son : il ne reconnaît personne d'une réunion à l'autre.
- **Votre agenda**, si vous laissez Khairan le lire : les événements des 14 prochains jours, pour afficher votre
  journée, vous rappeler une réunion et lui donner son nom. Khairan n'y écrit rien. Quand vous enregistrez une de ces
  réunions, son titre, ses invités (noms et adresses e-mail) et le texte de l'invitation sont gardés avec elle, et vont
  où elle va.
- **La réunion que votre ordinateur écoute.** Tant que l'app est ouverte, un ordinateur relié lui dit le titre de cette
  réunion, son projet, l'app de l'appel, depuis quand il l'écoute et s'il est en pause : rien de ce qui s'y dit, et rien
  d'une réunion confidentielle. Votre téléphone ne le garde que si vous posez une question sur cette réunion.
- **Un journal technique**, pour comprendre une panne. Il ne quitte votre téléphone que si vous l'envoyez (Réglages →
  À propos). La copie que vous envoyez ne contient ni vos notes, ni vos réunions, ni leurs titres.

## Ce qui quitte votre téléphone, et quand

| Quand | Ce qui part | Où cela va |
|---|---|---|
| Vous partagez, copiez ou exportez quelque chose | Ce que vous avez choisi | Vers l'app ou la personne que vous avez choisie |
| Vous reliez un ordinateur | Vos notes avec leurs images et leurs fichiers, vos projets, et le texte de vos réunions terminées. Jamais un son ni une vidéo, et rien de confidentiel | Vers vos propres appareils, directement de l'un à l'autre, par votre réseau local ou votre réseau Tailscale. C'est chiffré en chemin : aucun serveur ne peut le lire |
| Vous demandez un compte rendu ou posez une question | Le texte de la réunion, les notes que vous y avez prises et vos questions. Si c'est votre ordinateur qui écoute la réunion, seulement votre question. L'IA peut aussi lire ce que vous lui laissez lire sur votre ordinateur, comme vos autres réunions et vos notes | Vers votre ordinateur relié, puis vers l'entreprise de l'IA que vous y avez choisie, par exemple Anthropic pour Claude Code, OpenAI pour Codex ou Google pour Gemini CLI. Si c'est une IA locale, rien ne quitte votre ordinateur |
| Le téléphone a besoin de ce qui écrit le texte de vos réunions | Rien de vous. Le site qui donne le fichier voit votre adresse IP, comme tout site | Vers GitHub ([sa politique, en anglais](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)) et, sur iPhone, vers Apple ([sa politique](https://www.apple.com/legal/privacy/fr-ww/)) pour le modèle de votre langue |

Une fois sur votre ordinateur, vos notes et vos réunions suivent les réglages de Khairan sur cet ordinateur : ses
sauvegardes, son IA, et le dossier ou l'espace en ligne que vous avez pu y choisir. Voir [Confidentialité](guide/privacy.fr.md) et
[Synchroniser vos appareils](guide/sync.fr.md).

Nous ne vendons rien et ne transmettons rien : nous n'avons rien.

## Votre accord pour l'IA

Avant le premier compte rendu ou la première question, Khairan vous dit quelle IA va lire, ce qu'elle va lire et quelle
entreprise le reçoit, puis vous demande votre accord. Tant que vous ne l'avez pas donné, votre téléphone et votre montre
ne demandent rien à cette IA. Khairan vous le redemande quand une autre IA peut lire, par exemple si vous en avez choisi
une autre sur votre ordinateur.

Si vous avez installé vous-même une IA sur l'ordinateur, Khairan ne peut pas toujours la nommer, ni nommer son
entreprise, et il vous le dit. Pour une IA locale, il ne vous demande rien : ce qu'elle lit reste sur votre ordinateur.

Vous pouvez le retirer dans Réglages → Confidentialité → « Retirer mon accord pour l’IA ». Les questions qui attendent
encore leur réponse sont abandonnées, comme les comptes rendus qu'aucun ordinateur n'a commencés. Khairan vous le
redemandera la prochaine fois.

Une entreprise qui a déjà reçu un texte le garde selon ses propres règles : c'est à elle qu'il faut en demander
l'effacement.

## Votre montre

La montre ne parle qu'à votre téléphone, quand il est à portée, et rien ne passe par un serveur. Elle montre ce que vous
choisissez dans Réglages → Montre : vos prochaines réunions, votre dernier compte rendu, vos actions, vos dernières
questions. Ce qu'elle enregistre va au téléphone, puis s'efface de la montre. Ni le titre ni le texte de ce qui est
confidentiel n'y vont.

Avec une Apple Watch, l'iPhone confie au système ce que montre le cadran, pour qu'il le remette quand les deux se
retrouvent : le titre et les heures de votre prochaine réunion, et l'enregistrement en cours.

## Ce à quoi Khairan demande accès

| Accès | Pour quoi |
|---|---|
| Micro | Pour enregistrer une réunion quand vous le lancez, et pour la vidéo que vous ajoutez à une note |
| Agenda | Pour afficher vos réunions et vous les rappeler, sans rien y changer |
| Appareil photo | Pour prendre la photo d'une note, et lire le code que votre ordinateur affiche |
| Réseau local (iPhone, et Android 17 ou plus récent) | Pour joindre vos ordinateurs |
| Notifications | Pour l'enregistrement en cours, les rappels, et les comptes rendus et réponses que vous avez demandés. Elles sont faites sur votre téléphone, pas par un serveur |
| Ajout à vos photos (iPhone) | Pour enregistrer l'image que vous lui demandez d'enregistrer. Khairan ne voit pas les autres |
| Visage ou empreinte (Android) | Pour verrouiller Khairan, si vous le demandez. C'est le système qui vérifie, et il répond seulement oui ou non |
| Micro et notifications de la montre | Pour enregistrer depuis votre poignet, et vous y prévenir |

Vous pouvez refuser chacun d'eux : seul ce qui en a besoin ne marche pas.

## Combien de temps, et comment effacer

- Vos notes et vos réunions sont gardées jusqu'à ce que vous les supprimiez. Elles passent alors 30 jours dans la
  corbeille, que vous pouvez vider avant.
- Les versions précédentes d'une note sont gardées 90 jours au plus. Vous pouvez les effacer avant.
- Ce que vous supprimez l'est aussi sur vos appareils reliés, dès qu'ils se parlent de nouveau. S'il y en a beaucoup d'un
  coup, ils vous le demandent d'abord.
- Désinstaller Khairan efface tout ce qu'il gardait sur votre téléphone. Un iPhone peut garder un nombre tiré au hasard,
  qui sert à Khairan à le reconnaître et qui ne dit rien de vous.
- Ce que vos autres appareils ont déjà reçu y reste quand vous séparez votre téléphone ou désinstallez l'app.
  Supprimez-le là-bas aussi si vous n'en voulez plus.

Nous n'avons rien de tout cela : il n'y a donc rien que nous puissions vous montrer, corriger ou effacer.

## Comment c'est protégé

- Vous pouvez verrouiller Khairan avec votre visage, votre empreinte ou le code du téléphone : Réglages → Confidentialité.
- Les widgets, les notifications et la montre ne montrent jamais le titre ni le texte de ce qui est confidentiel.
- Vos appareils reliés se reconnaissent par leurs clés, et ce qu'ils échangent est chiffré (TLS 1.3).
- Le code de Khairan est public : chacun peut vérifier ce que dit cette page. Le détail est dans
  [`SECURITY.md`](../SECURITY.md#the-phone-app) (en anglais).

## Les personnes que vous enregistrez

Avant chaque enregistrement, Khairan vous rappelle de prévenir les personnes présentes et de demander leur accord, sauf si
vous avez désactivé ce rappel. La loi peut l'exiger, selon votre pays et votre lieu de travail. Ce que vous enregistrez, et
ce que vous en faites, est sous votre responsabilité.

## Ce que l'App Store et Google Play nous disent

Apple et Google disent à ceux qui font une app combien de fois elle a été installée. Ils leur donnent aussi des chiffres
sur son utilisation et ses plantages, venus des personnes qui ont accepté de partager leurs diagnostics dans les réglages
de leur téléphone. Ces chiffres viennent d'Apple et de Google : Khairan n'a aucun code pour cela. Sur Android, Khairan
désactive aussi les statistiques d'utilisation que le composant du système qui affiche ses pages (WebView) enverrait à
Google. Quand il démarre, ce composant demande tout de même ses propres polices de caractères aux services Google du
téléphone, comme dans toutes les applications dont il affiche les pages : une application ne peut pas l'en empêcher, et
rien de ce que vous écrivez n'est dans cette demande.

## Les changements de cette page

Cette page change avec l'app. Toutes ses versions sont publiques :
[historique](https://github.com/khairan-app/khairan/commits/main/docs/privacy-policy.fr.md).

## Nous écrire

Pour toute question sur vos données : **contact@khairan.app**. Nous ne nous servons de votre adresse et de votre message
que pour vous répondre, et les effaçons si vous le demandez. En Europe, vous pouvez aussi vous adresser à l'autorité de
protection des données de votre pays (en France, la CNIL).
