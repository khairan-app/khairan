// App logo and icon variants (`profile.app_icon`). The mark is two open pages framing a
// fountain-pen nib in negative space. `Logo.svelte` draws it, and `app/ui/scripts/app-icons.mjs`
// renders each variant to `app/src-tauri/icons/variants/<id>.png`, the images the app puts in the
// Dock (macOS) or on its windows (Linux). The ids match `APP_ICONS` in
// `crates/khairan-core/src/settings/mod.rs`. Erasable TypeScript only: the script imports this file
// with Node's type stripping.

/** The mark, in a 100 × 100 box: left page/petal, right page/petal, and nib slit + breather hole. */
export const MARK_LEFT =
  'M19.5 19.5 C34.5 20.5 44.8 28.4 48.4 39.6 C47 47.2 43.4 55.4 39.5 63 C42.8 68 45.2 73.5 45.8 80.5 C30.2 80.2 19.5 70.6 19.5 55 Z';
export const MARK_RIGHT =
  'M80.5 19.5 C65.5 20.5 55.2 28.4 51.6 39.6 C53 47.2 56.6 55.4 60.5 63 C57.2 68 54.8 73.5 54.2 80.5 C69.8 80.2 80.5 70.6 80.5 55 Z';
export const MARK_CENTER =
  'M49.55 41.8 L50.45 41.8 L51.0 60.4 A2.65 2.65 0 1 1 49.0 60.4 Z';

export type AppIcon =
  | 'classic' | 'paper' | 'ocean' | 'lagoon' | 'forest' | 'olive' | 'sand' | 'terracotta' | 'peony' | 'dusk'
  | 'amethyst' | 'graphite' | 'midnight';
/** What `profile.app_icon` holds: an icon, or `theme` for the colour theme's own. */
export type AppIconChoice = 'theme' | AppIcon;
export const THEME_ICON: AppIconChoice = 'theme';

export interface AppIconStyle {
  id: AppIcon;
  /** French name (`t(label)` translates it). */
  label: string;
  /** Tile gradient, top to bottom. */
  top: string;
  bottom: string;
  /** Primary mark colour: 4.5:1 or more against every part of the tile (`app-icons.test.ts`). */
  stroke: string;
  /** Optional subtle second tone for the right petal (also 4.5:1 or more against the tile). */
  stroke2?: string;
  /** Hairline around a light tile, so it keeps its shape on a light Dock or desktop. */
  edge?: string;
}

/** Each icon, the app bundle's own first. */
export const APP_ICONS: readonly AppIconStyle[] = [
  { id: 'classic', label: 'Khairan', top: '#f4f7f2', bottom: '#dde8df', stroke: '#135842', stroke2: '#1d7055', edge: '#c6d6ca' },
  { id: 'paper', label: 'Papier', top: '#f3e6cc', bottom: '#d8c39e', stroke: '#1f2433', edge: '#cbb690' },
  { id: 'ocean', label: 'Océan', top: '#1f6396', bottom: '#103e66', stroke: '#f1f0ec' },
  { id: 'lagoon', label: 'Lagon', top: '#167370', bottom: '#0b4847', stroke: '#f1f0ec' },
  { id: 'forest', label: 'Forêt', top: '#2c7a32', bottom: '#14481a', stroke: '#f1f0ec' },
  { id: 'olive', label: 'Olive', top: '#76701c', bottom: '#4a4510', stroke: '#f7f5e6' },
  { id: 'sand', label: 'Sable', top: '#80655a', bottom: '#4c3830', stroke: '#fbf3ec' },
  { id: 'terracotta', label: 'Terre cuite', top: '#b0503a', bottom: '#7c3322', stroke: '#fbf3ec' },
  { id: 'peony', label: 'Pivoine', top: '#b13d6c', bottom: '#7a2048', stroke: '#fdf1f5' },
  { id: 'dusk', label: 'Crépuscule', top: '#b04a6a', bottom: '#29295e', stroke: '#fdf1f5' },
  { id: 'amethyst', label: 'Améthyste', top: '#6d43a0', bottom: '#43266c', stroke: '#f1f0ec' },
  { id: 'graphite', label: 'Graphite', top: '#56575a', bottom: '#1c1c1d', stroke: '#e9e9e6' },
  { id: 'midnight', label: 'Minuit', top: '#0c0c0d', bottom: '#000000', stroke: '#ffffff', edge: '#3d3d42' },
];

/** The bundle's own icon: never rendered, the app shows it as it is. */
export const DEFAULT_APP_ICON: AppIcon = 'classic';

/** The style of icon `id` (an unknown one: the default). */
export function appIconStyle(id: string | null | undefined): AppIconStyle {
  return APP_ICONS.find((i) => i.id === id) ?? APP_ICONS[0];
}
