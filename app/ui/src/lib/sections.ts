// Sections de navigation et des réglages. Libellés en français (marqués `tk`) : à traduire
// à l'affichage avec `t(label)`.
import { tk } from './i18n.svelte';
import { isLinux, isWindows } from './platform';

export const SETTINGS_SECTIONS = [
  { id: 'agent', label: tk('Agent IA'), icon: 'agent' },
  { id: 'repos', label: tk('Dépôts'), icon: 'folder' },
  { id: 'connectors', label: tk('Connecteurs'), icon: 'plug' },
  { id: 'correlation', label: tk('Vérification du code'), title: tk('Vérification avec le code et les outils'), icon: 'link2' },
  { id: 'reports', label: tk('Comptes rendus'), icon: 'note' },
  { id: 'voice', label: tk('Voix'), icon: 'mic' },
  { id: 'audio', label: tk('Audio & transcription'), icon: 'wave' },
  // Linux : pas de droits à accorder ; serveur son, capture et raccourcis du bureau.
  { id: 'permissions', label: isLinux ? tk('Son et raccourcis') : isWindows ? tk('Micro et son') : tk('Permissions macOS'), icon: 'lock' },
  { id: 'privacy', label: tk('Confidentialité'), icon: 'shield' },
  { id: 'updates', label: tk('Mises à jour'), icon: 'download' },
  { id: 'profile', label: tk('Profil'), icon: 'user' },
  { id: 'import', label: tk('Import / export'), icon: 'swap' },
  // Its address dates from when it only held the folders on disk: the core's notifications open it.
  { id: 'notes-sync', label: tk('Synchronisation'), icon: 'refresh' },
  { id: 'help', label: tk('Aide'), icon: 'info' },
] as const;
export type SettingsSection = (typeof SETTINGS_SECTIONS)[number]['id'];

// The sidebar entries, also bound to ⌘1–⌘7 in this order. « Nouvelle note » (⌘N) sits above them.
export const MAIN_SECTIONS = [
  { id: 'today', label: tk('Aujourd’hui'), icon: 'sun', path: '/today' },
  { id: 'notes', label: tk('Notes'), icon: 'notes', path: '/notes' },
  { id: 'meetings', label: tk('Réunions'), icon: 'meetings', path: '/meetings' },
  { id: 'projects', label: tk('Projets'), icon: 'project', path: '/projects' },
  { id: 'actions', label: tk('Décisions & actions'), icon: 'actions', path: '/actions' },
  { id: 'live', label: tk('En direct'), icon: 'live', path: '/live' },
  { id: 'settings', label: tk('Réglages'), icon: 'settings', path: '/settings' },
] as const;

// Reached by ⌘K and the search field, not from the sidebar.
export const SEARCH_SECTION = { id: 'search', label: tk('Recherche'), icon: 'search', path: '/search' } as const;

export const ALL_SECTIONS = [...MAIN_SECTIONS, SEARCH_SECTION] as const;
