*[← README](../../README.fr.md) · [English](notes.md)*

# Notes et Aujourd’hui

Les notes passent d’abord. L’écran d’accueil, « Aujourd’hui », commence par un champ qui ajoute une
ligne à la note du jour, puis montre votre journée, vos actions ouvertes et vos notes récentes. Les
notes s’écrivent en Markdown et peuvent citer des réunions, des extraits, des personnes, des
projets, des actions, des décisions et d’autres notes.

## Aujourd’hui

**Aujourd’hui** : Khairan s'ouvre sur « Aujourd’hui » (premier dans la barre latérale, puis Notes,
Réunions, Projets, Décisions & actions, En direct et Réglages, ⌘1 à ⌘7). Il liste dans l'ordre du
temps les réunions, les notes et les événements du calendrier du jour, avec une ligne « maintenant
», un champ pour écrire tout de suite, cinq actions ouvertes (celles en retard d'abord, signalées
comme telles) et les notes récentes. « Nouvelle note » (⌘N) est en haut de la barre latérale, et «
Récents » y mélange les dernières notes et réunions.

### La note du jour

**La note du jour** : à côté du champ, « Note du jour » (le choix au départ) ou « Nouvelle note » ;
le dernier choix est gardé sur cet ordinateur. Avec « Note du jour », Entrée ajoute une ligne
précédée de l'heure à la fin de la note d'aujourd'hui et vous restez sur l'accueil ; la note est
créée à sa première ligne, avec pour titre la date (vous pouvez la renommer). Vos
[appareils reliés](sync.fr.md) partagent cette note unique du jour.

C'est une note comme les autres (recherche, étiquettes, projet, confidentialité, historique, export)
: ce que vous y choisissez vaut pour la note entière. Dans « La journée », une carte en montre les
trois dernières lignes et l'ouvre ; confidentielle, elle n'en montre aucune. Avec « Nouvelle note »,
Entrée crée une note séparée et l'ouvre.

### Les jours précédents

**Les jours précédents** : dans « Notes », les notes du jour sont rassemblées derrière une ligne, «
Notes du jour », après les notes épinglées, avec leur nombre et le jour de la dernière ; elle
s'ouvre par mois, cinq jours d'abord, et reste comme vous l'avez laissée. La recherche les trouve
toujours une par une, un filtre compte celles qu'il garde, une note épinglée est avec les épinglées.
Au-dessus d'une note du jour ouverte, des flèches vont aux jours précédents et suivants qui en ont
une, avec « Aujourd'hui » et « Jours précédents » (les sept derniers) ; se déplacer ne crée rien.
L'accueil propose « Notes des jours précédents » dès qu'il y en a.

**Sur un téléphone**, « Aujourd’hui » a une carte « Note du jour » sous « Écrire une note… » : ses trois
dernières lignes, qui l’ouvrent, et « Ajouter une ligne », qui prend une ou plusieurs lignes de texte dans
un volet. Ce que vous y avez tapé est encore là si vous fermez le volet sans l’ajouter. Dans « Notes »,
« Notes du jour » ouvre une page des jours, mois par mois ; il n’y a pas de flèches d’un jour à l’autre.

### La capture rapide

**La capture rapide** (⌃⌥C, Ctrl+Alt+C sous Linux et Windows ; « Écrire une note » dans le panneau
de la barre de menu) : une petite fenêtre par-dessus l'application où vous êtes, avec le même choix
entre « Note du jour » et « Nouvelle note » (son projet et « Confidentielle »). ⌘↩ (Ctrl+Entrée)
enregistre et la ferme, Entrée va à la ligne ; sous macOS, l'application où vous étiez reprend la
main. Échap la ferme en gardant le texte, qui revient à l'ouverture suivante. Elle reste ouverte
pendant que vous copiez depuis une autre application ; sous macOS, si vous changez d'espace ou passez à
une application en plein écran, refaites ⌃⌥C pour l'y amener. Pendant une réunion confidentielle, elle
s'ouvre sur une nouvelle note confidentielle. Elle n'écoute jamais et n'appelle jamais l'IA.

### Dicter là où est le curseur

Sur Mac et sous Windows, « Dicter ici » écrit ce que vous dites dans l’app au premier plan : un
courriel, une messagerie, un document. Le raccourci est désactivé tant que vous n’en choisissez pas
un dans Réglages → Audio & transcription : par exemple ⌥ deux fois sur Mac, Ctrl deux fois sous
Windows, en gardant la touche enfoncée. Maintenez-le, parlez, relâchez : le texte est transcrit sur
votre ordinateur et tapé là où est le curseur. Ce n’est pas le bouton « Dicter ici » d’une note, qui
écrit dans cette note.

- Le texte est tapé, sur une seule ligne : jamais de retour ni de tabulation, pour que rien ne
  parte ni ne s’exécute.
- Rien n’est tapé dans un champ de mot de passe, et ce texte n’est pas gardé. Certaines apps sont
  protégées en permanence, par exemple un terminal dont la « saisie clavier sécurisée » est activée :
  là non plus, rien n’est tapé et le texte n’est pas gardé. Tout autre terminal, ou un bureau à
  distance, ne dit pas qu’il demande un mot de passe : le texte y est tapé.
- Si l’app au premier plan (sous Windows, la fenêtre) a changé après que vous avez relâché les
  touches, ou si le texte n’a pas pu être inséré, il est gardé dans une note dictée et une
  notification dit pourquoi.
- Sinon il n’est pas gardé dans vos notes, sauf si vous activez « Garder aussi une copie dans les
  notes ».

Sur Mac, Khairan doit être autorisé dans Accessibilité ; les réglages proposent d’ouvrir cet écran. Si
une app refuse la frappe, choisissez « Coller le texte » : votre presse-papiers est remis ensuite.
Pendant une réunion confidentielle, le texte est tapé quand même. macOS peut vous demander de laisser
Khairan lire le presse-papiers, ce qu’il faut pour le remettre ; si vous refusez, le texte est tapé.

Sous Windows, il n’y a aucune autorisation à donner, et le texte est toujours tapé. Il va dans une note
dictée quand la fenêtre au premier plan a été ouverte en tant qu’administrateur, où Windows ne laisse
aucune autre app écrire, ou quand l’app ne dit pas ce qu’est le champ, qui peut être celui d’un mot de
passe. Ni Alt deux fois ni la touche Windows deux fois ne peuvent être le raccourci : seule, Alt donne
le clavier au menu de l’app et la touche Windows ouvre le menu Démarrer. Avec Maj, gardez la touche de
gauche enfoncée : Windows propose ses touches filtres quand celle de droite le reste huit secondes.

### Brouillons, premiers pas et barre latérale

Ce que vous tapez dans le champ y reste en brouillon, sur cet ordinateur seulement, même si la
fenêtre se ferme ou si Khairan redémarre, jusqu'à ce qu'Entrée l'envoie ; Échap l'efface, et «
Rétablir le brouillon » dans le message qui s'affiche le ramène. Un brouillon n'est pas encore une
note : il n'a pas d'interrupteur « Confidentielle ».

Tant qu'il n'y a ni note ni réunion, une carte dit par où commencer (voir un exemple de réunion,
écrire une note, écouter une réunion, en importer une, afficher votre calendrier), jusqu'à ce que
vous la masquiez. L'exemple est une réunion inventée, montrée sur la page d'une réunion, en lecture
seule, où chaque décision et chaque action mène à ce qui s'est dit ; rien n'en est enregistré ni
envoyé. Les actions ouvertes et les notes récentes n'apparaissent que lorsqu'il y en a.

Rien ne démarre seul : l'écran n'écoute pas, n'appelle pas l'IA et ne demande l'accès au calendrier
que si vous cliquez sur le bouton de cette carte.

Réduire la barre latérale (`⌘\`, `Ctrl+\` sous Linux et Windows, ou le bouton) laisse un étroit rail
d’icônes (recherche, nouvelle note, sections, écoute) au lieu de la masquer.

## Notes hors réunion

**Notes hors réunion** : la section « Notes » (deuxième dans la barre latérale, après « Aujourd’hui
») garde ce qui n'est pas une réunion : un titre, un texte Markdown enregistré au fil de la frappe
(et quand vous quittez ou redémarrez Khairan) et mis en forme sur place (aperçu en direct), avec une
barre de mise en forme (dans un panneau étroit, ses boutons les moins utilisés sont dans un menu « …
»), ⌘B / ⌘I / ⌘K / ⌘E (Ctrl sous Linux et Windows), des listes qui continuent avec Entrée (une
seconde Entrée en sort) et s'imbriquent avec Tab (un élément numéroté sous celui du dessus aussi ;
Maj-Tab le ramène), ⌘↵ (Ctrl+Entrée) pour cocher ou décocher la tâche de la ligne courante, et un
menu `/` (pas dans le code ; son séparateur laisse une ligne vide sous une ligne de texte, qui
deviendrait sinon un titre), vos étiquettes (la même liste que pour les réunions), un projet
facultatif et un interrupteur « Confidentielle ». Une note d'un projet confidentiel est
confidentielle, et le reste si le projet est supprimé, déplacé ou rendu public.

La recherche, ⌘K (par le titre ou le texte), le filtre par étiquette et les pages de projet les
trouvent, et « Exporter en Markdown » en enregistre une dans un fichier. Le menu « ⋯ » d'une note la
copie mise en forme pour un mail, Teams ou Slack (« Copier le texte ») ou en Markdown, et l'imprime
ou l'enregistre en PDF ; copier une sélection dans l'éditeur donne du texte mis en forme à ces
endroits et du Markdown dans un champ de texte brut (au-delà de 100 000 caractères, seulement le
Markdown). Dans la copie ou l'impression d'une note entière, une référence part sous le nom actuel
de ce qu'elle désigne (tel que tapé dans une note publique s'il est confidentiel), un extrait
intégré avec ses phrases, un fichier joint sous son nom de fichier, et les images ne sont montrées
que sur le papier. Une photo y va sans ce que l'appareil photo a écrit dans son fichier, comme
l'endroit où elle a été prise.

La conservation ne supprime jamais les notes ; « Tout supprimer » si. Votre agent lit les notes non
confidentielles par `khairan mcp` (`list_notes`, `get_note`).

### Les notes prises en réunion

**Les notes prises en réunion** : ce que vous avez tapé dans « Mes notes » pendant ou avant une
réunion apparaît aussi dans « Notes », une ligne par réunion, à sa place dans l'ordre choisi : le
titre de la réunion, le moment où vous y avez écrit pour la dernière fois, la première ligne de vos
notes, la date de la réunion (« Réunion du … ») et son projet. La ligne est en lecture seule : un clic ouvre la réunion sur « Mes notes », et on ne peut ni la
sélectionner, ni la déplacer, ni l'épingler, ni la supprimer depuis cette liste.

La liste « Toutes les notes » (au départ, à chaque visite) se limite aussi aux notes « Hors
réunion » ou « Prises en réunion ». Un projet garde les réunions de ce projet ; un dossier ou une
étiquette ne concerne que les notes hors réunion. Une recherche trouve aussi les notes prises en
réunion, sous « Prises en réunion », après les autres : chaque mot tapé doit être dans le titre de la
réunion ou quelque part dans vos notes, et jusqu'à 200 réunions sont listées. Au retour dans « Notes »
après avoir ouvert une réunion depuis une ligne, la liste est telle que vous l'avez laissée
(recherche, filtres, ordre, position), une fois. « Modifiées récemment » suit la dernière
ligne écrite, « Date de création » la date de la réunion, « Titre » son titre.

Une réunion confidentielle n'y montre que son titre et un cadenas, et ce qui a été tapé pendant un
aparté n'y est ni montré ni cherché. « Notes récentes » sur l'accueil et l'onglet « Notes » d'un
projet ne listent que les notes hors réunion.

### Listes, enregistrement et conflits

Enregistrer une note ne refait que ce qui a changé, et le menu `[[` ne lit jamais le texte des notes
; le menu `@` lit une fois les personnes de vos réunions, puis à nouveau seulement après un
changement. La liste des notes en charge 50 à la fois, et la page d'un projet 100, avec « Afficher
les notes plus anciennes » ; une recherche montre les 200 notes qui correspondent le mieux. Les
listes montrent le début de chaque note en texte simple, sans ses marques Markdown, la dernière
modifiée en premier, même après un changement d'heure ou un changement de fuseau horaire.

Une note confidentielle ne montre jamais son texte dans une liste (Notes, notes d'un projet,
Aujourd’hui, Récents) : seulement son titre, ou « Note confidentielle » si elle n'en a pas ; la
Recherche montre toujours le passage qui correspond à ce que vous avez cherché.

Une note est enregistrée 400 ms après la dernière touche ; au-delà de 100 000 caractères, l'attente
s'allonge, jusqu'à 1,5 s à partir de 500 000. Quand on tape sans pause, elle est tout de même
enregistrée toutes les 5 secondes. Quitter la note l'enregistre toujours aussitôt. Si un
enregistrement échoue, la note le dit (« Pas enregistrée », avec « Réessayer »), garde son texte et
réessaie seule après 5 s, 15 s puis chaque minute ; la quitter à ce moment demande d'abord
confirmation. Le texte d'une note est limité à 1 Mo : au-delà de 90 %, la note indique sa taille, et
une note trop longue n'est pas enregistrée tant qu'elle n'est pas raccourcie. Une note supprimée
ailleurs pendant qu'elle est ouverte le dit aussitôt, n'enregistre plus rien et peut être recréée
avec le texte qu'elle affichait.

Une modification faite ailleurs (une autre fenêtre, un autre onglet `khairan serve`) n'est jamais
écrasée sans demander : chaque note a une révision, et un enregistrement fait sur une révision plus
ancienne est refusé. Une modification venue d'ailleurs s'affiche aussitôt dans un champ que vous ne
modifiez pas, et dans celui où vous êtes quand vous le quittez ou revenez à la fenêtre ; si vous y
aviez déjà tapé, la note affiche « Modifiée ailleurs · ce que vous avez écrit n'est pas enregistré
», n'enregistre plus, garde votre texte et propose « Garder ma version » (écrite par-dessus l'autre)
ou « Prendre l'autre version » (demande d'abord : votre texte est alors perdu). La quitter à ce
moment demande d'abord confirmation. Une modification faite ailleurs seulement sur ses étiquettes,
son projet ou sa confidentialité ne demande jamais rien. Une ligne seulement ajoutée ailleurs, comme
une ligne de la note du jour pendant que cette note est ouverte, non plus : elle s'affiche sous ce que
vous tapez, et les deux sont enregistrés.

Dans une très longue note, la mise en forme au-delà d'environ 20 000 caractères d'un même paragraphe
s'affiche en texte brut, mais les références restent des pastilles.

### Tableaux et blocs de code

Un tableau Markdown s'affiche en tableau (en-tête, cellules, alignement), et en Markdown tant que le
curseur y est ; un clic dans une cellule la modifie.

Un bloc de code qui nomme son langage (` ```rust `, ` ```ts `, ` ```python `, ` ```json `,
` ```bash `, ` ```sql `… une quarantaine de langages) est coloré, dans des couleurs adaptées aux
apparences claire et sombre, et un bouton « Copier » sur sa première ligne copie son code. La
coloration d'un langage est chargée depuis l'app la première fois qu'une note l'utilise : rien n'est
téléchargé, rien dans le bloc n'est exécuté, et le texte de la note comme ses exports restent tels
qu'écrits. Un bloc sans langage, d'un langage inconnu ou de plus de 50 000 caractères reste d'une
seule couleur.

### Citer d’autres contenus

Une note peut citer d'autres contenus : tapez `[[` pour citer une note, ou `@` pour citer une
réunion, un extrait, une personne, un projet, une action ou une décision, puis choisissez-la dans le
menu (filtre par type avec Alt-← / Alt-→). Le menu trouve les contenus anciens comme les récents :
il parcourt toutes les réunions, tous les extraits, toutes les actions et décisions, quel qu'en soit
le nombre. La référence s'affiche en pastille avec le titre actuel de la cible (un titre très long,
comme le texte d'une action, coupé à 240 caractères), et un clic l'ouvre (⌘-clic ou Ctrl-clic pour
la modifier à la place). `[[` crée aussi une note à la volée quand aucune ne correspond, et la cite
même si vous quittez la page avant qu'elle n'existe. Une cible supprimée reste dans le texte,
barrée, et une nouvelle réunion, prévue ou importée, ne reprend jamais son adresse. « Mettre à jour
les titres », dans le menu de la note, réécrit les libellés avec les titres actuels ; rien d'autre
ne les réécrit.

Une case dont la ligne commence par une action est la tâche de cette action : elle indique si
l'action est faite, où que vous l'ayez cochée, et la cocher dans la note la fait. L'export, la copie
et `khairan mcp` écrivent cet état ; les fichiers d'un dossier lié gardent le texte tel qu'il est
écrit. Dans le menu `/`, « Actions de la réunion… » et « Mes actions ouvertes » insèrent de telles
listes.

Les autres cases à cocher de vos notes sont listées dans « Décisions & actions », sous les actions,
dans « À cocher dans vos notes » : par note, la dernière modifiée en premier. En cocher une là la
coche dans la note, avec « Annuler » ; cliquer sur ses mots ouvre la note à cette ligne. Les filtres
de statut et de projet s'appliquent ; choisir une personne ou une date masque le groupe, une case
n'ayant ni l'une ni l'autre. Les cases sans texte, celles d'un bloc de code et celles qui commencent
par une action (déjà listée au-dessus) sont laissées de côté, comme les cases écrites dans les notes
d'une réunion. Les cases des notes confidentielles n'y apparaissent pas, et une ligne le dit.
L'accueil ne les liste pas.

« Cité dans » liste les notes qui citent ce que vous consultez, les plus récemment modifiées
d'abord, avec la ligne qui le cite : en bas d'une note, sous le compte rendu d'une réunion (notes
citant la réunion, ses actions, décisions ou extraits), sur la page d'une personne (sous toutes les
graphies fusionnées) et dans l'onglet « Notes et extraits » d'un projet ; chaque extrait d'une réunion indique
combien de notes le citent. Une note confidentielle n'y figure que par son titre. Cette liste reste
sur cet ordinateur : ni `khairan mcp` ni l'agent ne la voient.

### Importer des notes

Les notes existantes s'importent depuis un fichier `.md`, `.markdown` ou `.txt`, un dossier (coffre
Obsidian, export Markdown Notes Apple, Bear, Notion ou Joplin) ou une archive `.zip` avec le
bouton « Importer des notes… », en haut de la liste des notes : titres, dates, étiquettes, dossiers, liens entre
notes importées et pièces jointes sont conservés, aperçus avant toute écriture, et un second import
des mêmes fichiers ne crée aucun doublon (un fichier modifié est importé comme nouvelle note, et un
fichier dont la note est dans la corbeille est importé à nouveau). Les notes vont où vous voulez
dans le même arbre de projets et de dossiers que la barre latérale : « Sans projet », la racine d'un
projet ou n'importe quel dossier, ses sous-dossiers recréés dedans (le dossier ou le projet affiché
par la liste est proposé d'office ; ou « Importer des notes ici… » dans le menu de l'arbre des
dossiers). Un import de dossier lit au plus 512 Mo, comme une archive `.zip`. Tout reste local, sans
appel d'IA.

#### Sur un téléphone

Dans l'app du téléphone, **Réglages → Importer des notes** (ou « Importer des notes… » sur une liste
vide) fait entrer des fichiers texte et Markdown, un ou plusieurs, et des archives `.zip` qui en
contiennent. L'app dit combien de notes sont nouvelles, combien sont déjà là et quels fichiers elle
ne peut pas lire, puis demande où les ranger et si elles sont confidentielles. Rien ne quitte le
téléphone.

- **Notes d'Apple** (iOS 26 ou plus) : ouvrez une note, touchez le bouton Partager, puis « Exporter
  au format Markdown »
  ([mode d'emploi d'Apple](https://support.apple.com/fr-fr/guide/iphone/iphdf551cfa2/ios)). Si vous
  obtenez un dossier, compressez-le dans Fichiers et choisissez le `.zip`.
- **Samsung Notes** : ouvrez une note et, dans son menu (les trois points), enregistrez-la comme
  fichier texte
  ([mode d'emploi de Samsung, en anglais](https://www.samsung.com/us/support/answer/ANS10001384/)).
  Les images et l'écriture à la main ne viennent pas avec.

Les dates des fichiers sont conservées. Si Khairan se ferme pendant un import, les notes déjà
entrées restent : choisissez les mêmes fichiers pour avoir le reste, sans doublon. Les fichiers Word
ne sont pas encore lus.

### Partager depuis une autre app vers un téléphone

Dans une autre app (une page, une photo, un message, un fichier), touchez **Partager** et choisissez **Khairan** : cela
devient une note, une seule, quoi que vous partagiez, jusqu’à 20 éléments. Une page de navigateur garde son titre, son
lien et le texte sélectionné ; les images et les fichiers sont dans la note (20 Mo par fichier au plus). Rien d’autre ne
se passe : aucun appel à une IA, aucun enregistrement, rien n’est envoyé. Ce qui ne peut pas être gardé est dit.

- **Android** : Khairan s’ouvre et montre la note. Avec « Verrouiller Khairan », la note est créée une fois que vous avez
  déverrouillé.
- **iPhone** : une petite fenêtre montre ce qui sera gardé, avec un champ pour un titre. La note est dans Khairan à sa
  prochaine ouverture.

Des fichiers texte (`.md`, `.txt`) et des archives `.zip` partagés seuls ouvrent **Importer des notes**, les fichiers déjà
donnés : c’est ainsi qu’une note sort de Notes d’Apple ou de Samsung Notes.

### Exporter depuis un téléphone

L'application du téléphone (en cours de développement) peut mettre vos notes dans un fichier :
**Réglages → Exporter mes notes**. Sans ordinateur relié, **vos notes ne sont que sur votre
téléphone** : Android ne copie rien de Khairan dans son cloud ni sur un nouveau téléphone, et un
iPhone les laisse hors de ses sauvegardes. Cet export est alors le seul moyen de les en sortir.
Faites-en un de temps en temps, et avant de changer de téléphone.

Le fichier `.zip` contient vos notes, avec leurs images et leurs fichiers joints, dans leurs dossiers
(un projet devient un dossier), et vos réunions terminées (compte rendu et transcription). Les
apartés et ce qui est dans la corbeille n'y sont jamais. Les notes et les réunions confidentielles
sont laissées de côté, et l'écran dit combien, sauf si vous cochez « Inclure ce qui est
confidentiel » ; qui reçoit le fichier peut alors les lire. Enregistrez-le dans Fichiers ou
envoyez-le : la copie faite par Khairan est ensuite effacée.

« Importer des notes », sur un ordinateur ou [sur un téléphone](#sur-un-téléphone), le relit : notes, dossiers, étiquettes, dates, images et
fichiers, et ce qui était confidentiel le reste (mettez d'abord Khairan à jour sur l'ordinateur :
une version plus ancienne les importe comme des notes ordinaires, cochez alors la case
confidentielle de l'import). Les réunions reviennent sous forme de notes, dans un dossier
« Réunions », sans leur enregistrement ni leurs actions. Un très grand historique donne plusieurs
fichiers : importez-les un par un sur un ordinateur, choisissez-les tous à la fois sur un téléphone
(1 Go au plus).

### Synchroniser avec un dossier

Un projet ou un dossier de notes peut aussi rester synchronisé avec un dossier du disque, comme un
coffre Obsidian : « Synchroniser avec un dossier… » dans le menu de l'arbre des dossiers, ou «
Garder synchronisé avec ce dossier » à l'import d'un dossier (un dossier de notes à son nom est
alors créé dans la destination). Chaque note devient un fichier Markdown de ce dossier
(`/home/demo/Coffre/Plans/Budget.md` pour la note « Budget » du dossier « Plans ») et chaque fichier
Markdown du dossier devient une note ; une note enregistrée dans Khairan réécrit son fichier
quelques secondes plus tard, et les modifications faites dans le dossier (dans un autre éditeur,
après un `git pull`) sont prises en compte en quelques secondes tant que Khairan tourne, et à son
prochain démarrage pour celles faites pendant qu'il était fermé. Khairan ne lance jamais git : quand
le dossier est dans un dépôt git, la fenêtre prévient que les notes écrites là peuvent être publiées
par vos propres outils.

Les notes confidentielles ne sont jamais écrites dans le dossier (une note devenue confidentielle
voit son fichier retiré, mais un historique git ou une sauvegarde peut en garder des versions
antérieures), et un projet confidentiel ne peut pas être synchronisé (un projet devenu confidentiel
met son lien en pause). Une note modifiée des deux côtés garde les deux versions (celle du dossier
devient une note « … (conflit <date>) »), un fichier supprimé du dossier met sa note dans la
corbeille pendant 30 jours, et une note mise à la corbeille dans Khairan retire son fichier (dans le
`.trash/` du coffre s'il en a un). Quand beaucoup de fichiers disparaissent d'un coup (plus de 20 et
plus d'un cinquième d'entre eux : un disque débranché, un `git checkout`), la synchronisation se met
en pause et ne met rien à la corbeille tant que vous n'avez pas choisi « Reprendre » (fichiers
réécrits à partir des notes) ou « Mettre à la corbeille » (leurs notes). Quand le dossier est
introuvable (un disque non monté), la synchronisation se met aussi en pause et reprend d'elle-même à
son retour. L'arbre signale les lignes synchronisées et leur état, et Réglages →
Synchronisation liste chaque lien avec « Délier » (notes et fichiers restent). Chaque fichier reçoit
une ligne `khairan_id` dans son en-tête, ses autres propriétés gardées telles quelles ; les fichiers
cachés, et ceux d'un autre type que Khairan n'a pas écrits, ne sont jamais modifiés. Si un autre de
vos ordinateurs reliés tient déjà ce dossier à jour, celui-ci le lui laisse : voir [Un même dossier
Markdown sur deux ordinateurs](sync.fr.md#un-même-dossier-markdown-sur-deux-ordinateurs).

Une image ou un fichier du dossier qu'une note intègre (`![[plan.png]]`, `![](../../Images/plan.png)`)
s'affiche dans la note et devient une de ses pièces jointes, 20 Mo au plus, mise à jour quand le
fichier change. Dans l'autre sens, un fichier que vous joignez dans Khairan est copié dans le
dossier (avec les autres images du coffre, sinon dans `attachments/`) et le fichier de la note
pointe vers lui : Obsidian l'affiche aussi. La copie part quand vous supprimez la pièce jointe ou
rendez la note confidentielle.

Dans une note synchronisée, un lien Obsidian (`[[Budget]]`, `[[Plans/Budget|le budget]]`) ouvre la
note du même dossier qu'il nomme et compte dans « Cité dans » ; il reste tel quel dans le fichier,
et reste du texte quand aucune note, ou plusieurs, portent ce nom. Le menu `[[` en écrit un quand
vous choisissez une note du même dossier : Obsidian le suit aussi. Renommez ou déplacez une note
dans Khairan : les liens des autres notes du dossier prennent son nouveau nom quelques secondes plus
tard ; au-delà de 10 notes à modifier, Khairan demande d'abord.

### Menu IA, recherche et plan

Le bouton **IA** d'une note ouvre un seul menu. **Reformuler**, toujours sur toute la note, corrige la
ponctuation, les majuscules et les fautes de frappe ou de dictée. Les autres actions portent sur la
sélection, ou sur toute la note : corriger l'orthographe, clarifier, raccourcir, développer, structurer
ou traduire le texte (revu en suivi de modifications Markdown brut, accepté ou rejeté bloc par bloc),
proposer des liens vérifiés vers vos réunions, notes, projets et personnes publics, ou extraire des
actions en liste de cases. Rien n'est écrit avant validation, et un seul Annuler revient en arrière.

Le menu dit quelle IA lira la note, et si le texte quitte votre ordinateur. Une note confidentielle
n'est jamais lue que par l'IA locale, pour **Reformuler**. Une action indisponible reste dans le menu,
grisée, avec la raison.

Dans une note, **⌘F / Ctrl+F** ouvre la barre Rechercher et remplacer (**⌥⌘F / Ctrl+H** avec le
champ de remplacement ; les libellés des liens sont cherchés sans jamais réécrire leur adresse
`steno:`, un remplacement qui casserait un lien est ignoré, « Tout remplacer » s'annule en une fois,
et ouvrir une note depuis la recherche globale saute directement à la première occurrence) ; un
**Plan** latéral liste les titres (masqué s'il n'y en a aucun), et le bas de la note affiche le
nombre de mots et de caractères (ou celui de la sélection).

### Épingler, trier et corbeille

Les notes peuvent être **épinglées** en haut de la liste Notes et de l'onglet « Notes et extraits » de leur projet
(présentation locale uniquement, jamais envoyée au serveur MCP), **triées** par dernière
modification, date de création ou titre (choix conservé sur cet ordinateur) et **dupliquées** (en
conservant texte, étiquettes, projet, confidentialité et pièces jointes). Les notes supprimées
passent dans une **Corbeille** en bas de Notes (avec toast Annuler — une note vide est simplement
supprimée, sans rien à annuler —, Restaurer, Supprimer définitivement et Vider la corbeille) pendant
30 jours avant d'être définitivement effacées.

### Historique et modèles

Chaque note garde un **historique** de son texte (menu `⋯` → **Historique**) : Khairan en garde une
version toutes les 10 minutes quand vous écrivez, aussitôt quand vous supprimez un long passage, et
toujours avant un remplacement par l'IA ou une restauration. Choisissez une version pour voir ce qui
changerait, puis **Restaurer cette version** (texte seul : le titre, les étiquettes et le projet ne
bougent pas ; le texte remplacé rejoint l'historique). 50 versions par note, pendant 90 jours au
plus ; **Supprimer l'historique** les efface.

Une note que vous réécrivez souvent peut être gardée comme **modèle** (menu `⋯` → **Enregistrer
comme modèle…** : son texte, ses étiquettes et son projet). Partez d'un modèle avec la flèche à côté
de **Nouvelle note**, ou insérez-en un en écrivant avec `/` → **Modèle…** ; `{date}`, `{heure}` et
`{titre}` sont remplis. Trois sont fournis (entretien en tête-à-tête, revue de la semaine, fiche de
lecture). Le modèle d'une note confidentielle ne donne que des notes confidentielles ; les fichiers
joints restent à leur note. Les modèles restent sur cet ordinateur.

### Dossiers et plusieurs notes à la fois

Les notes se rangent dans des **dossiers** : sous « Notes » dans la barre latérale, un seul arbre
réunit vos projets et « Sans projet », chacun avec des dossiers imbriqués que vous créez, renommez,
déplacez (glisser-déposer ou « Déplacer… ») et supprimez (ses notes vont dans la corbeille). Une
note est à un seul endroit : déplacez-la depuis la liste (glissée sur un dossier, ou clic droit → «
Déplacer vers… ») ou depuis son éditeur. Choisir un dossier affiche ses notes et celles de ses
sous-dossiers, et « Nouvelle note » y range la nouvelle note dans ce dossier (ou à la racine de ce
projet). Un dossier n'a pas de confidentialité propre : une note déplacée dans un projet
confidentiel devient confidentielle et le reste, et l'arbre se pilote au clavier (flèches, Entrée,
F2 pour renommer, Suppr).

**Plusieurs notes à la fois** : ⌘-clic (Ctrl-clic sous Linux et Windows) ajoute ou retire une note,
⇧-clic sélectionne une plage, ⌘A / Ctrl+A toutes les notes affichées dans la liste, Échap annule ;
le bouton « Sélectionner des notes » de la liste affiche une case sur chaque ligne. Une barre les
met alors toutes à la corbeille (après une confirmation qui dit combien) ou les déplace dans un
dossier ou un projet (« Déplacer… »), en une fois.

**Clic droit** sur une note : l'ouvrir, la sélectionner, la renommer, l'épingler, la dupliquer, la
déplacer, l'associer à une réunion prévue ou la supprimer, sans l'ouvrir d'abord. Sur une note d'une
sélection, il agit sur toute la sélection. Sur un dossier de l'arbre ou le titre d'un extrait de
réunion, il ouvre le même menu que son bouton `⋯`. Les **réunions** (renommer, changer de projet,
étiquettes, confidentialité, supprimer) et les **projets** (renommer, archiver, exporter, supprimer)
ont le leur dans leur liste, avec les mêmes règles pour une sélection, et les éléments de « Récents
» dans la barre latérale aussi.
