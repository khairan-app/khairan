*[← README](../../README.fr.md) · [English](usage.md)*

# Utilisation

| Où | Quoi |
|---|---|
| Barre de menu (barre d'état sous Linux, zone de notification sous Windows) | Démarrer / arrêter l'écoute, réunion en présentiel, pause, micro coupé, ce qui ne va pas avec l’écoute (comme dans En direct), dernières réponses, ouvrir Khairan |
| Notifications | Un clic ouvre la page dont elle parle (un compte rendu, une réponse…). Sous Windows, aussi dans le centre de notifications, et même après avoir quitté Khairan, qui s'ouvre alors sur Aujourd’hui |
| Fenêtre | Aujourd’hui, Notes, Réunions (compte rendu, transcription, demandes, notes, contexte), Projets, Décisions & actions, En direct, Réglages (Recherche : ⌘K) · zoom ⌘+ / ⌘− / ⌘0 (Linux et Windows : Ctrl) ; sous Windows, la taille du texte choisie dans Paramètres › Accessibilité agrandit aussi Khairan et ses fenêtres |
| Voix | « *OK Khairan, cherche / vérifie / note / résume / annule…* », « *OK Khairan, arrête l'écoute* » (français ou anglais ; mot d'appel et verbes réglables dans Réglages → Voix, les verbes sous « Avancé ») |
| Raccourcis | ⌃⌥S démarrer/arrêter · ⌃⌥Espace aparté (maintenir) · ⌃⌥N demande rapide · ⌃⌥M marquer ce moment dans les notes · ⌃⌥D dicter une note (maintenir) · « Dicter ici » (maintenir, macOS et Windows, sans touche tant que vous n’en choisissez pas : [dicter là où est le curseur](notes.fr.md#dicter-là-où-est-le-curseur)) · ⌃⌥J nouvelle note · ⌃⌥C capture rapide (Windows : Ctrl+Alt+…, avec la touche Alt de gauche, car AltGr écrit toujours son caractère ; Linux : Ctrl+Alt+… aussi, ou `khairan-app --toggle / --start / --stop / --aside / --note / --mark / --dictate / --new-note / --capture` liés dans les réglages du bureau). Chacun se règle dans Réglages › Audio & transcription avec un enregistreur de touches (Modifier, puis appuyez sur les touches) : une ou deux touches spéciales (⌃ ⌥ ⇧ ⌘) et une autre touche, ou deux appuis sur la même touche spéciale (`Alt+Alt`, `Shift+Shift`, `Fn+Fn` sur macOS ; sous Windows, ni Alt ni la touche Windows pour « Dicter ici »), rien d’autre ; deux raccourcis ne peuvent pas avoir la même valeur. Un double appui est surveillé par l’assistant audio, qui voit seulement qu’une touche est enfoncée (jamais les lettres tapées), et seulement si un double appui est réglé : sous macOS il demande l’autorisation Accessibilité, sous Linux il ne fonctionne que dans une session X11 (pas Wayland, même avec XWayland), et sous Windows il n’exige aucune autorisation mais un simple appui sur Alt ouvre encore le menu de l’app active et un simple appui sur Windows ouvre le menu Démarrer. Un raccourci impossible à enregistrer (pris par une autre app, devenu invalide) est signalé une fois par une notification et n’est plus affiché dans le menu. Vous pouvez aussi dicter directement dans une note ouverte avec le bouton « Dicter ici » ; fermer la note avant l’arrivée du texte l’ajoute quand même à la fin de la note, une transcription en cours peut être annulée, et démarrer une réunion pendant une dictée termine d’abord la dictée (ses mots deviennent une note, jamais une partie de la réunion) |
| CLI | `khairan ask "qu'a-t-on décidé sur l'export ?"` · `khairan export <id> [--format txt\|srt\|vtt\|docx]` · `khairan export <id> --format khairan [--transcript] [--password-file <fichier>] [--out <dossier>]` · `khairan export-project <id> [--transcript] [--password-file <fichier>] [--out <dossier>]` · `khairan import <fichier>.khairan [--project <id>] [--confidential] [--update] [--password-file <fichier>]` · `khairan import <fichier>.khairan --merge-into <id de réunion>` · `khairan export-selection --meetings <id>… \| --projects <id>… --out <dossier> [--transcript] [--password-file <fichier>]` · `khairan import <fichier>.zip [--project <id>] [--confidential] [--update] [--password-file <fichier>]` · `khairan import <enregistrement ou transcription> [--title <titre>] [--date <date>] [--project <id ou nom>] [--confidential] [--context <texte>]` · `khairan import <dossier ou export Granola.csv> [--project <id ou nom>] [--confidential]` · `khairan meetings delete <id>… [--yes]` · `khairan doctor` · `khairan mcp` · `khairan mcp call <outil>` · `khairan listen status \| start [--title <titre>] [--project <id ou nom>] \| stop` · `khairan skill install` · toutes les commandes : [`docs/cli.md`](../cli.md) (en anglais) |

**Réglages** : le champ en haut trouve n'importe quel réglage par son nom, sa description ou un mot
comme « sombre », « clé » ou « Obsidian ». ⌘K les trouve par leur nom ou un tel mot, quatre au plus. En choisir un ouvre sa section et
le montre. Les réglages rares sont repliés sous « Avancé » à la fin de leur section : tâches d'IA en
parallèle, appels d'outils par demande et secondes de contexte (Agent IA), variantes du mot d'appel
et verbes des commandes (Voix), silence qui termine une phrase et ajout d'une app de visio par son
identifiant (Audio & transcription), motif des clés Jira (Profil).

**Aide** : Réglages → Aide (aussi dans ⌘K) mène à cette documentation, liste les raccourcis
clavier, vérifie l’installation (ce que vérifie `khairan doctor`) et ouvre dans votre navigateur le
formulaire de signalement, où seules la version et la plateforme sont remplies.

`khairan ask` ne sort avec 0 que s'il a affiché une réponse : 1 quand il n'y en a pas (échec de
l'agent, demande annulée, délai dépassé), 3 quand la demande est refusée par principe (réunion ou
projet confidentiel, IA locale seule, publication à l'extérieur) ; `khairan ask "…" > reponse.md && …`
s'arrête donc là.

## Khairan dans votre agent

- **Khairan dans votre agent** : un skill et le serveur MCP installés en un clic dans Claude Code,
  Codex… (« *refais le compte rendu d'hier au format client* », « *quelles sont mes actions ouvertes
  ?* », « *où en est le projet Cygne ?* », « *reste sur le projet Cygne* »).

Donner à votre agent l'accès à vos notes et à vos réunions, en lecture seule :
`khairan skill install` (ou Réglages → Agent IA → « Khairan dans votre agent »). Le skill est copié
dans `~/.claude/skills` et `~/.agents/skills`, et le serveur MCP `khairan` est déclaré dans Claude Code, Codex et Gemini CLI ;
relancer la commande répare une déclaration qui pointe encore vers un ancien `steno` (après le
passage de `make install` au `.deb`, par exemple). Pour OpenCode, ajoutez à la main à sa
configuration un serveur MCP local qui lance `khairan mcp` ([docs/adapters.md](../adapters.md)).
`khairan skill uninstall` retire de nouveau le skill et le serveur.

## Langues et apparence

- Interface et comptes rendus en **français ou en anglais** (automatique selon le système) ;
  apparence claire, sombre ou automatique, avec treize thèmes qui colorent toute la fenêtre, barre
  latérale comprise (Khairan, Océan, Lagon, Forêt, Olive, Sable, Terre cuite, Pivoine, Crépuscule,
  Améthyste, Graphite, Contraste élevé, Minuit), chacun en version claire et sombre vérifiée pour
  garder des contrastes de lecture suffisants (WCAG AA ; AAA pour Contraste élevé). Treize icônes
  d'app au choix, ou celle assortie au thème (Réglages → Profil) : dans le Dock sur macOS tant que
  Khairan est ouvert, sur ses fenêtres sous Windows et sous Linux (selon le bureau ; GNOME sous
  Wayland garde l'icône d'origine).
- Sur un Mac, Khairan ne remplace jamais un mot pendant que vous écrivez : la correction automatique
  de macOS y est désactivée, parce que sa bulle empêchait l'app de répondre aux raccourcis tant
  qu'elle restait affichée.

## Réglages d'équipe

Une équipe peut partager une configuration de départ : vocabulaire de transcription, verbes de
la voix, mots qui tiennent une réunion à l'écart de la vérification avec le code, titres de réunion exclus,
conservation plus courte. Partez de
[`docs/team-settings.example.toml`](../team-settings.example.toml) (valeurs inventées), ou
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
[`docs/contracts.md`](../contracts.md) §4 (en anglais).
