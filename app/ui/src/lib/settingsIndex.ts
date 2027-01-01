// Every setting of the Settings screen, for its search and for ⌘K (#1320): its section, how to
// reach it on screen, its name (the same translation key as on screen, never a second wording), the
// words of its description and a few other words people use.
//
// A new setting, or a new section: add its entries here. `settings-index.test.ts` opens every
// section and fails when a control on screen is missing from this list, or an entry leads nowhere.

import { TIER_ROWS } from './agents';
import { t, tk } from './i18n.svelte';
import { matchScore, normalize } from './palette';
import { isLinux, isMac, isWindows } from './platform';
import { SETTINGS_SECTIONS, type SettingsSection } from './sections';
import { SHORTCUT_IDS } from './shortcuts';

export type Setting = {
  id: string;
  section: SettingsSection;
  /** Marked with `tk`: the name read on screen. */
  name: string;
  /** The title it sits under on screen (its row, else its group), when that is not its name. */
  under?: string;
  /** Sentences of its description, as on screen. */
  desc?: string[];
  /** Other words it is looked for by. */
  words?: string;
  /** Folded under « Avancé » at the end of its section. */
  advanced?: boolean;
  /** CSS selector of the element to reach; without one, what bears the name (`locate`). */
  at?: string;
  /** Holds several fields that are not settings of their own (a list, a set of choices). */
  group?: boolean;
  /** The setting that leads to this one, when this one only shows once that one is on. */
  or?: string;
  /** Absent: every system. */
  when?: () => boolean;
};

type Entry = Omit<Setting, 'section'>;

const mac = () => isMac;
const linux = () => isLinux;
const windows = () => isWindows;
/** Where calendar files and addresses are added (`CalendarSources.svelte`). */
const addsCalendars = () => isWindows || isLinux;
/** Where « Dicter ici » is offered (`offeredShortcuts`). */
const typesHere = () => isMac || isWindows;

const AGENT: Entry[] = [
  { id: 'provider', name: tk('Agent par défaut'), desc: [tk('Agent officiel utilisé avec votre abonnement, pour tout usage sans réglage particulier. Aucun appel d’API payante.')], words: tk('ia intelligence artificielle claude codex gemini fournisseur abonnement'), group: true },
  { id: 'agent-test', name: tk('Tester l’agent'), under: tk('Agent par défaut') },
  { id: 'agent-detect', name: tk('Détecter à nouveau'), under: tk('Agent par défaut') },
  { id: 'custom-command', name: tk('Commande'), words: tk('chemin programme personnalisé ligne de commande'), at: '#custom-cmd', or: 'provider' },
  { id: 'tiers', name: tk('Modèles et réflexion'), desc: [tk('Les recherches consomment le plus : un modèle rapide avec une réflexion moyenne convient souvent en direct. Le compte rendu peut viser plus haut.')], words: tk('modèle effort rapide qualité'), at: '.tiers' },
  ...TIER_ROWS.map((r): Entry => ({ id: `tier-${r.id}`, name: r.label, under: tk('Modèles et réflexion'), desc: [r.hint], words: tk('modèle réflexion effort agent'), at: `[data-tier="${r.id}"]`, group: true })),
  { id: 'local-ai', name: tk('IA locale (comptes rendus)'), desc: [tk('Un modèle qui tourne sur cet ordinateur rédige les comptes rendus, sans connexion ni abonnement : rien ne sort de l’ordinateur. Il ne répond à aucune question, ne compare pas les comptes rendus avec le code et ne vérifie pas les actions : ces usages restent à votre agent IA.')], words: tk('hors ligne télécharger modèle confidentiel'), at: '[data-section="local-models"]', group: true },
  { id: 'quota-backup', name: tk('Agent de secours si le quota est épuisé'), words: tk('limite quota remplacement') },
  { id: 'skills', name: tk('Utiliser mes skills'), under: tk('Pendant les recherches'), desc: [tk('Claude Code : l’agent peut charger vos skills (Jira, Datadog, code…) pour aller droit aux bonnes requêtes. Toujours en lecture seule : un skill qui publie reste bloqué.')], words: tk('compétences recherches jira') },
  { id: 'agent-skill', name: tk('Khairan dans votre agent'), words: tk('skill mcp installer claude code') },
  { id: 'cli-link', name: tk('Commande « khairan » dans le Terminal'), words: tk('chemin programme path ligne de commande'), or: 'agent-skill', when: mac },
  { id: 'api-key', name: tk('Autoriser l’utilisation d’une clé API'), under: tk('Clé API'), desc: [tk('Désactivé par défaut : Khairan n’utilise que l’abonnement connecté dans l’agent. Une clé API peut entraîner une facturation.')], words: tk('clé api payant facturation coût token') },
  { id: 'max-parallel', name: tk('Tâches IA en parallèle'), under: tk('Limites'), words: tk('limites simultanées vitesse quota'), advanced: true },
  { id: 'tool-budget', name: tk('Appels d’outils par demande'), under: tk('Limites'), words: tk('limites budget quota recherches'), at: '#live-budget', advanced: true },
  { id: 'live-context', name: tk('Contexte envoyé (secondes)'), under: tk('Limites'), words: tk('limites transcription durée'), advanced: true },
];

const REPOS: Entry[] = [
  { id: 'repo-add', name: tk('Ajouter un dossier…'), desc: [tk('(jamais modifier) pendant les demandes en direct et la vérification avec le code et les outils.')], words: tk('dépôt code git source lire') },
  { id: 'repo-label', name: tk('Libellé du dépôt'), words: tk('nom dossier'), or: 'repo-add' },
  { id: 'repo-live', name: tk('En direct'), words: tk('dépôt pendant la réunion'), or: 'repo-add' },
  { id: 'repo-check', name: tk('Vérification du code'), words: tk('dépôt après le compte rendu'), or: 'repo-add' },
  { id: 'repo-globs', name: tk('Exclusions (un motif glob par ligne)'), desc: [tk('Fichiers que l’agent ne lit pas directement (Claude Code uniquement). Une recherche dans tout le dépôt ou l’historique Git peut encore les montrer.')], words: tk('fichiers ignorer cacher secrets confidentialité'), at: '.globs textarea', or: 'repo-add' },
  { id: 'repo-remove', name: tk('Retirer'), words: tk('dépôt supprimer dossier'), at: '.repo [data-remove]', or: 'repo-add' },
];

const CONNECTORS: Entry[] = [
  { id: 'connectors', name: tk('Connecteurs'), words: tk('mcp jira confluence datadog slack sql lecture seule outils'), at: '.tbl' },
  { id: 'connectors-refresh', name: tk('Rafraîchir') },
  { id: 'connector-live', name: tk('En direct'), words: tk('connecteur pendant la réunion'), at: '.tbl td:nth-child(3) input', or: 'connectors' },
  { id: 'connector-check', name: tk('Vérification du code'), words: tk('connecteur après le compte rendu'), at: '.tbl td:nth-child(4) input', or: 'connectors' },
];

const CORRELATION: Entry[] = [
  { id: 'check-mode', name: tk('Mode'), desc: [tk('Croise le compte rendu avec le code et les connecteurs cochés.')], words: tk('vérification automatique à la demande désactivée'), group: true },
  { id: 'check-budget', name: tk('Nombre maximal de recherches'), desc: [tk('Appels d’outils au maximum par vérification.')], words: tk('budget limite quota') },
  { id: 'check-exclude', name: tk('Exclusions'), desc: [tk('Jamais de vérification si le titre contient l’un de ces mots. Jamais pour une réunion confidentielle.')], words: tk('mots exclus titre') },
];

const REPORTS: Entry[] = [
  { id: 'report-format', name: tk('Format par défaut'), words: tk('résumé modèle de compte rendu') },
  { id: 'report-delay', name: tk('Délai avant la rédaction'), desc: [tk('« Me demander à chaque fois » : vous rédigez le compte rendu quand vous voulez. Avec un délai, il est toujours rédigé, après ce temps laissé pour ajouter contexte et documents.')], words: tk('résumé automatique attente') },
  { id: 'report-ask', name: tk('Proposer contexte, documents et format à l’arrêt'), under: tk('À l’arrêt de l’écoute'), words: tk('à l’arrêt de l’écoute fenêtre résumé') },
  { id: 'report-templates', name: tk('Mes formats'), desc: [tk('Enregistrés sur cet ordinateur, réutilisables pour toutes les réunions.')], words: tk('modèles personnalisés résumé consignes exemple'), group: true },
];

const VOICE: Entry[] = [
  { id: 'wake-word', name: tk('Mot d’appel'), words: tk('réveil commande vocale ok khairan') },
  { id: 'wake-test', name: tk('Tester…'), under: tk('Mot d’appel'), words: tk('essayer mot d’appel micro') },
  { id: 'strict', name: tk('Mode strict'), desc: [tk('Exige un préfixe avant le mot d’appel.')], words: tk('faux déclenchements'), group: true },
  { id: 'prefixes', name: tk('Préfixes'), under: tk('Mode strict'), words: tk('ok dis mot d’appel'), or: 'strict' },
  { id: 'feedback', name: tk('Retour sonore'), desc: [tk('Quand une commande est détectée. Jamais dans l’audio de l’appel.')], words: tk('son bip signal casque') },
  { id: 'feedback-device', name: tk('Jouer sur'), under: tk('Retour sonore'), words: tk('sortie audio haut-parleur casque'), or: 'feedback' },
  { id: 'aside', name: tk('Aparté'), words: tk('couper le micro privé raccourci') },
  { id: 'variants', name: tk('Variantes acceptées'), desc: [tk('Erreurs de transcription courantes du mot d’appel. Les mots courants en réunion sont refusés.')], words: tk('mot d’appel orthographe'), advanced: true, group: true },
  { id: 'verbs', name: tk('Verbes par intention'), words: tk('commandes vocales cherche vérifie note résume annule arrête'), advanced: true, group: true },
];

const AUDIO: Entry[] = [
  { id: 'microphone', name: tk('Micro'), words: tk('microphone casque entrée périphérique'), group: true },
  { id: 'call-detect', name: tk('Proposer de démarrer l’écoute quand un appel commence'), under: tk('Apps de visio'), desc: [tk('Une notification seulement : l’appel reste aussi signalé dans Khairan.')], words: tk('notification détection visio'), at: '[data-setting="call-detect"]' },
  { id: 'call-end', name: tk('Signaler la fin d’un appel pendant l’écoute'), under: tk('Apps de visio'), words: tk('notification visio'), at: '[data-setting="call-end"]' },
  { id: 'call-apps', name: tk('Apps de visio'), words: tk('teams slack zoom webex discord navigateur meet appel'), at: '.apps, .apps [data-app] input[role="switch"]' },
  { id: 'final-transcription', name: tk('Retranscription finale'), desc: [tk('À la fin de la réunion, un modèle plus précis réécrit la transcription dans la langue choisie (évite le mélange français / anglais). Premier usage : téléchargement d’environ 1 Go.')], words: tk('langue transcription anglais français') },
  { id: 'vocabulary', name: tk('Vocabulaire'), desc: [tk('Noms de services, d’équipe, produits : aide la transcription.')], words: tk('mots noms propres orthographe') },
  { id: 'island', name: tk('Afficher l’île'), under: tk('Île pendant l’écoute'), words: tk('île pendant l’écoute encoche notch fenêtre flottante'), when: mac },
  { id: 'shortcuts', name: tk('Raccourcis globaux'), words: tk('clavier touches hotkey') },
  ...SHORTCUT_IDS.map((s): Entry => ({ id: `shortcut-${s.id}`, name: s.label, under: tk('Raccourcis globaux'), words: tk('raccourci clavier touches'), at: `[data-setting="shortcut-${s.id}"]`, ...(s.id === 'dictate_here' ? { when: typesHere } : {}) })),
  { id: 'dictation-insertion', name: tk('Insertion du texte'), under: tk('Raccourcis globaux'), words: tk('dicter ici taper coller curseur presse-papiers'), at: '[data-setting="dictation-insertion"]', or: 'shortcut-dictate_here', when: mac },
  { id: 'dictation-copy', name: tk('Garder aussi une copie dans les notes'), under: tk('Raccourcis globaux'), words: tk('dicter ici dictée note conserver'), at: '[data-setting="dictation-copy"]', or: 'shortcut-dictate_here', when: typesHere },
  { id: 'silence', name: tk('Fin de phrase'), desc: [tk('Silence qui termine une phrase.')], words: tk('silence pause coupure millisecondes'), advanced: true },
  { id: 'call-add', name: tk('Ajouter une app'), under: tk('Apps de visio'), words: tk('visio identifiant bundle programme flatpak technique'), advanced: true },
];

/** The page where a calendar file or address is added, opened on that setting. */
export const ADD_CALENDAR = '/settings?section=permissions&setting=calendars';

const PERMISSIONS: Entry[] = [
  { id: 'perm-server', name: tk('Serveur son'), words: tk('pulseaudio pipewire'), at: '.perms li:nth-child(1)', when: linux },
  { id: 'perm-mic', name: tk('Micro'), words: tk('autorisation droit microphone'), at: '.perms li:nth-child(1)', when: () => !isLinux },
  { id: 'perm-mic-linux', name: tk('Micro'), words: tk('microphone capture'), at: '.perms li:nth-child(2)', when: linux },
  { id: 'perm-audio', name: tk('Audio du système'), words: tk('autorisation droit enregistrement son'), at: '.perms li:nth-child(2)', when: () => !isLinux && !isWindows },
  { id: 'perm-audio-windows', name: tk('Audio des apps'), words: tk('son capture'), at: '.perms li:nth-child(2)', when: windows },
  { id: 'perm-audio-linux', name: tk('Audio des apps'), words: tk('son capture'), at: '.perms li:nth-child(3)', when: linux },
  { id: 'perm-accessibility', name: tk('Accessibilité'), words: tk('autorisation droit titre de l’appel'), at: '.perms li:nth-child(3)', when: mac },
  { id: 'perm-calendar', name: tk('Calendriers'), words: tk('autorisation droit agenda'), at: '.perms li:nth-child(4)', when: mac },
  { id: 'calendars', name: tk('Calendriers'), words: tk('agenda ics google outlook réunions adresse'), at: '[data-setting="calendars"]', when: addsCalendars },
  { id: 'desktop-shortcuts', name: tk('Son et raccourcis'), words: tk('raccourcis globaux clavier commandes wayland bureau'), at: '.dsc', when: linux },
];

const PRIVACY: Entry[] = [
  { id: 'keep-audio', name: tk('Conserver l’audio des nouvelles réunions'), under: tk('Réécoute des réunions'), desc: [tk('Pour réécouter une phrase depuis la transcription. Une seule piste compacte, sans les apartés, qui reste sur cet ordinateur : jamais exportée, partagée ni envoyée à une IA, et jamais pour une réunion confidentielle.')], words: tk('réécoute des réunions enregistrement') },
  { id: 'audio-retention', name: tk('Fichiers audio temporaires'), words: tk('durée de conservation supprimer jours'), at: '#audio-ret' },
  { id: 'transcript-forever', name: tk('Conserver indéfiniment'), under: tk('Transcriptions'), words: tk('transcriptions durée de conservation') },
  { id: 'transcript-retention', name: tk('Transcriptions'), words: tk('durée de conservation supprimer jours'), at: '#transcript-ret', or: 'transcript-forever' },
  { id: 'export-dir', name: tk('Export automatique'), desc: [tk('Un fichier markdown par réunion terminée.')], words: tk('dossier obsidian sauvegarde fichiers') },
  { id: 'export-vault', name: tk('Format coffre de notes (Obsidian…)'), under: tk('Export automatique'), words: tk('export yaml cases à cocher'), or: 'export-dir' },
  { id: 'export-wikilinks', name: tk('Liens [[…]] vers le projet et les participants'), under: tk('Export automatique'), words: tk('export obsidian wikilinks'), or: 'export-dir' },
  { id: 'consent-reminder', name: tk('Le rappeler au début de chaque écoute'), under: tk('Prévenir les participants'), words: tk('prévenir les participants rgpd consentement') },
  { id: 'consent-message', name: tk('Prévenir les participants'), desc: [tk('Le RGPD impose d’informer les personnes transcrites. Le message se copie depuis la vue En direct, pour le coller dans le chat de l’appel.')], words: tk('message consentement avis copier invitation'), at: '#consent-msg, .field:has(#consent-msg)' },
  { id: 'remember-voices', name: tk('Retenir la voix des personnes'), under: tk('Voix des personnes'), desc: [tk('Seulement les voix que vous choisissez, gardées sur cet ordinateur, pour proposer le nom la fois suivante. Les personnes concernées doivent être d’accord.')], words: tk('reconnaître intervenants empreinte vocale') },
  { id: 'excluded-titles', name: tk('Réunions exclues'), desc: [tk('Transcrites, mais marquées confidentielles si le titre contient l’un de ces mots.')], words: tk('titres confidentiel') },
  { id: 'confidential-summary', name: tk('Compte rendu local pour les réunions confidentielles'), under: tk('Réunions confidentielles'), desc: [tk('Aucun appel à une IA qui quitte l’ordinateur : ni agent IA, ni agent de secours, ni vérification avec le code et les outils, ni question, ni export automatique.')], words: tk('confidentialité ia locale') },
  { id: 'memo-files', name: tk('Pièces jointes des notes'), words: tk('taille stockage disque fichiers') },
  { id: 'wipe', name: tk('Tout supprimer'), desc: [tk('Efface toutes les données de Khairan sur cet ordinateur. Les réglages sont conservés.')], words: tk('effacer données réinitialiser'), when: () => !addsCalendars() },
  { id: 'wipe-calendars', name: tk('Tout supprimer'), desc: [tk('Efface toutes les données de Khairan sur cet ordinateur, calendriers ajoutés compris. Les autres réglages sont conservés.')], words: tk('effacer données réinitialiser'), when: addsCalendars },
];

const UPDATES: Entry[] = [
  { id: 'update-status', name: tk('Mises à jour'), words: tk('version installer vérifier redémarrer'), at: '.upd' },
  { id: 'update-check', name: tk('Vérifier les nouvelles versions'), under: tk('Vérification des mises à jour'), desc: [tk('Au démarrage, puis toutes les 6 heures.')], words: tk('mise à jour') },
  { id: 'update-auto', name: tk('Installer les nouvelles versions automatiquement'), under: tk('Installation automatique'), desc: [tk('Jamais pendant une réunion. Le redémarrage reste à votre initiative.')], words: tk('mise à jour') },
];

const PROFILE: Entry[] = [
  { id: 'name', name: tk('Nom'), words: tk('mon prénom identité') },
  { id: 'role', name: tk('Rôle'), words: tk('métier fonction poste') },
  { id: 'team', name: tk('Équipe'), words: tk('service groupe') },
  { id: 'language', name: tk('Langue'), desc: [tk('Interface et comptes rendus. Auto suit la langue du système.')], words: tk('anglais français traduction') },
  { id: 'appearance', name: tk('Apparence'), desc: [tk('Auto suit le réglage du système.')], words: tk('sombre clair nuit dark mode'), group: true },
  { id: 'color-theme', name: tk('Thème'), desc: [tk('Barre latérale, fonds, texte et boutons, en clair comme en sombre. Chaque thème garde les contrastes de lecture (WCAG AA ; AAA pour Contraste élevé).')], words: tk('couleurs contraste'), group: true },
  { id: 'app-icon', name: tk('Icône de l’app'), words: tk('dock logo'), group: true },
  { id: 'launch-at-login', name: tk('Ouvrir Khairan à l’ouverture de session'), under: tk('Ouverture de session'), words: tk('démarrage automatique au démarrage de l’ordinateur') },
  { id: 'slash-search', name: tk('Touche « / » pour chercher'), under: tk('Raccourci de recherche'), words: tk('raccourci de recherche clavier') },
  { id: 'jira-pattern', name: tk('Motif des clés Jira'), desc: [tk('Expression régulière.')], words: tk('ticket regex'), advanced: true },
];

const IMPORT: Entry[] = [
  { id: 'settings-export', name: tk('Exporter'), words: tk('toml équipe partager configuration sauvegarder'), desc: [tk('Partagez une configuration de départ avec l’équipe (vocabulaire, verbes, exclusions). Le fichier TOML ne contient ni chemin ni donnée personnelle.')] },
  { id: 'settings-import', name: tk('Importer'), words: tk('toml équipe configuration restaurer') },
];

const NOTES_SYNC: Entry[] = [
  { id: 'sync-direct', name: tk('En direct entre vos appareils'), desc: [tk('Par le Wi-Fi, ou par Tailscale quand vous êtes ailleurs. Chiffré d’un appareil à l’autre.')], words: tk('synchronisation synchroniser relier appareil ordinateur téléphone code'), at: '#sync-direct' },
  { id: 'sync-space', name: tk('Par votre espace en ligne'), desc: [tk('iCloud, Google Drive, OneDrive, Dropbox ou Nextcloud. Fichiers chiffrés. Marche aussi quand l’ordinateur est éteint.')], words: tk('synchronisation synchroniser relier appareil ordinateur cloud nuage'), at: '#sync-space' },
  { id: 'synced-folders', name: tk('Par un dossier ou un dépôt git'), desc: [tk('Projets et dossiers de notes gardés en accord avec un dossier sur le disque : chaque note y est un fichier Markdown. Khairan ne lance jamais git et n’y écrit jamais une note confidentielle.')], words: tk('dossiers synchronisés synchronisation obsidian coffre délier git'), at: '#sync-folder' },
];

const HELP: Entry[] = [
  { id: 'documentation', name: tk('Documentation'), words: tk('aide manuel guide faq questions fréquentes'), at: '.links' },
  { id: 'doctor', name: tk('Vérifier l’installation'), under: tk('Installation'), words: tk('diagnostic problème doctor') },
  { id: 'report-problem', name: tk('Signaler un problème'), under: tk('Un problème ?'), words: tk('bug erreur contact') },
  { id: 'keyboard-help', name: tk('Raccourcis clavier'), words: tk('touches aide-mémoire'), at: '.card:has(dl)' },
];

const BY_SECTION: Record<SettingsSection, Entry[]> = {
  agent: AGENT,
  repos: REPOS,
  connectors: CONNECTORS,
  correlation: CORRELATION,
  reports: REPORTS,
  voice: VOICE,
  audio: AUDIO,
  permissions: PERMISSIONS,
  privacy: PRIVACY,
  updates: UPDATES,
  profile: PROFILE,
  import: IMPORT,
  'notes-sync': NOTES_SYNC,
  help: HELP,
};

/** The settings shown on this system, in the order of the sections. */
export const settingsHere = (): Setting[] =>
  SETTINGS_SECTIONS.flatMap((s) => BY_SECTION[s.id].filter((e) => e.when?.() ?? true).map((e) => ({ ...e, section: s.id })));

/** A setting's name as a result shows it (« Version installée : » loses its colon). */
export const settingName = (s: Setting) => t(s.name).replace(/\s*:$/, '');

export const sectionName = (s: Setting) => t(SETTINGS_SECTIONS.find((x) => x.id === s.section)!.label);

/** Where a setting is, in full: « Audio & transcription › Avancé › Apps de visio ». */
export const settingPlace = (s: Setting) => [sectionName(s), s.advanced ? t('Avancé') : '', s.under ? t(s.under) : ''].filter(Boolean).join(' › ');

/**
 * The settings that hold every word of `query`, in the language of the interface, without minding
 * accents or capitals: by their name first, then by their description, other words and section.
 * `short`, for ⌘K where settings must leave room to notes and meetings: name and other words only.
 */
export function searchSettings(query: string, { short = false } = {}): Setting[] {
  if (normalize(query).length < 2) return [];
  return settingsHere()
    .map((s, i) => {
      const byName = matchScore(settingName(s), query);
      const rest = [settingName(s), s.words ? t(s.words) : '', ...(short ? [] : [sectionName(s), ...(s.desc ?? []).map((d) => t(d))])].join(' ');
      return { s, i, score: byName ? 100 + byName : matchScore(rest, query) ? 1 : 0 };
    })
    .filter((x) => x.score)
    .sort((a, b) => b.score - a.score || a.i - b.i)
    .map((x) => x.s);
}

const CONTROLS = 'input, select, textarea, button, a[href], [role="radiogroup"], [role="group"]';
const squash = (s: string | null | undefined) => (s ?? '').replace(/\s+/g, ' ').trim();

/** The name a control or a group of controls is read by. */
function accessibleName(el: Element): string {
  const own = el.getAttribute('aria-label');
  if (own) return squash(own);
  const by = el.getAttribute('aria-labelledby');
  if (by) return squash(el.ownerDocument.getElementById(by)?.textContent);
  const label = (el as HTMLInputElement).labels?.[0];
  if (label) return squash((label.querySelector(':scope > span') ?? label).textContent);
  return el.matches('button, a') ? squash(el.textContent) : '';
}

/**
 * The elements of an open section that show a setting, the one to reach first. Without a selector:
 * the controls bearing its name, else the row bearing it.
 */
export function locate(root: ParentNode, s: Setting): HTMLElement[] {
  if (s.at) return [...root.querySelectorAll<HTMLElement>(s.at)];
  const name = squash(t(s.name));
  const named = [...root.querySelectorAll<HTMLElement>(CONTROLS)].filter((el) => accessibleName(el) === name);
  if (named.length) return named;
  return [...root.querySelectorAll<HTMLElement>('.field')].filter((row) => squash(row.querySelector('.field-label > :first-child')?.textContent) === name);
}
