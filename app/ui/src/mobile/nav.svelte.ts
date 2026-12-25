// Where the user is in the phone app: four tabs, each with its own pile of pages, and the layers
// (sheets, dialogs) open above them. Every page of the pile stays mounted, so that coming back
// finds it as it was left.
import { setNavigator, type Route } from '../lib/router.svelte';

export const TABS = ['today', 'notes', 'meetings', 'actions'] as const;
export type Tab = (typeof TABS)[number];

export type Page =
  | { kind: 'note'; id: number | null; project?: number | null; folder?: number | null; find?: string; start?: 'write' | 'list' | 'photo' }
  | { kind: 'history'; id: number }
  | { kind: 'meeting'; id: string; segment?: number }
  | { kind: 'example' }
  | { kind: 'search'; query?: string; of?: 'meeting' | 'memo' }
  | { kind: 'trash'; of: 'notes' | 'meetings' }
  | { kind: 'settings'; part?: SettingsPart }
  | { kind: 'link' }
  | { kind: 'linked' }
  | { kind: 'sync' }
  | { kind: 'device'; id: string }
  | { kind: 'held' };
export type SettingsPart = 'appearance' | 'colours' | 'language' | 'calendar' | 'mic' | 'transcription' | 'watch' | 'privacy' | 'about';

export type Entry = { key: number; page: Page };

/** `false`: the page stays (the user chose so); it may ask before it answers. */
export type LeaveGuard = () => boolean | Promise<boolean>;

const empty = (): Record<Tab, Entry[]> => ({ today: [], notes: [], meetings: [], actions: [] });

export const nav = $state<{
  tab: Tab;
  piles: Record<Tab, Entry[]>;
  /** Pages change at once: the finger has already moved them, or a tab was left. */
  instant: boolean;
  /** The lists' own place, set by a link to a project (`/projects/<id>`). */
  meetingsProject: number | null;
}>({ tab: 'today', piles: empty(), instant: false, meetingsProject: null });

let keys = 0;
const guards = new Map<number, LeaveGuard>();
/** What each open layer does when the user goes back, the last opened at the end. */
const layers: { close: () => void }[] = [];
/** How many are open: the pages, and the layers below the last, are out of reach meanwhile. */
export const shownLayers = $state({ count: 0 });

export const topEntry = (): Entry | undefined => nav.piles[nav.tab].at(-1);

const samePage = (a: Page, b: Page) => a.kind === b.kind && ('id' in a && 'id' in b ? a.id !== null && a.id === b.id : ALONE.has(a.kind));
/** Pages there is one of: a second tap never opens another. */
const ALONE = new Set<Page['kind']>(['link', 'linked', 'sync', 'held']);
/** Pages that take the whole screen, without the tabs. */
const WHOLE = new Set<Page['kind']>(['link', 'linked']);
export const isWhole = (page: Page | undefined): boolean => !!page && WHOLE.has(page.kind);

export function push(page: Page): void {
  const top = topEntry();
  // Twice the same tap, or a link to the page shown.
  if (top && samePage(top.page, page)) return;
  nav.instant = false;
  nav.piles[nav.tab].push({ key: ++keys, page });
}

/** Gives the page its new content: a new note gets its number. */
export function become(key: number, page: Page): void {
  for (const pile of Object.values(nav.piles)) {
    const entry = pile.find((e) => e.key === key);
    if (entry) entry.page = page;
  }
}

/** Asks `guard` before the page `key` is left; the returned function forgets it. */
export function guardLeave(key: number, guard: LeaveGuard): () => void {
  guards.set(key, guard);
  return () => guards.delete(key);
}

/** A sheet or a dialog opened: going back closes it first. The returned function takes it away. */
export function openLayer(close: () => void): () => void {
  const layer = { close };
  layers.push(layer);
  shownLayers.count = layers.length;
  return () => {
    const i = layers.indexOf(layer);
    if (i >= 0) layers.splice(i, 1);
    shownLayers.count = layers.length;
  };
}
export const layerOpen = () => layers.length > 0;
/** All of them, the last opened first. */
export function closeLayers(): void {
  for (const layer of [...layers].reverse()) layer.close();
}

let asking = false;
/** Takes the page shown away, if it lets go; `true` once it has gone. */
export async function pop(o: { instant?: boolean; force?: boolean } = {}): Promise<boolean> {
  const tab = nav.tab;
  const top = nav.piles[tab].at(-1);
  if (!top || asking) return false;
  if (!o.force) {
    asking = true;
    try {
      const answer = guards.get(top.key)?.() ?? true;
      if (!(typeof answer === 'boolean' ? answer : await answer)) return false;
    } finally {
      asking = false;
    }
  }
  nav.instant = !!o.instant;
  nav.piles[tab] = nav.piles[tab].filter((e) => e.key !== top.key);
  return true;
}

/**
 * Android's back, and the way back of every screen: the layer above, then the page, then « Aujourd’hui ».
 * `false`: there is nothing to leave, the app itself goes to the background.
 */
export function back(): boolean {
  const layer = layers.at(-1);
  if (layer) {
    layer.close();
    return true;
  }
  if (nav.piles[nav.tab].length) {
    void pop();
    return true;
  }
  if (nav.tab !== 'today') {
    nav.instant = true;
    nav.tab = 'today';
    return true;
  }
  return false;
}

/** Shows a tab. On the tab already shown: back to its list, page after page as long as they let go. */
export async function switchTab(tab: Tab): Promise<'switched' | 'root' | 'top'> {
  if (nav.tab !== tab) {
    nav.instant = true;
    nav.tab = tab;
    return 'switched';
  }
  if (!nav.piles[tab].length) return 'top';
  while (nav.piles[tab].length) if (!(await pop())) break;
  return 'root';
}

const number = (s: string | undefined) => (s !== undefined && /^\d+$/.test(s) ? Number(s) : null);
const SECTIONS: Record<string, { tab: Tab; kind?: Page['kind'] }> = {
  today: { tab: 'today' },
  notes: { tab: 'notes', kind: 'note' },
  meetings: { tab: 'meetings', kind: 'meeting' },
  actions: { tab: 'actions' },
};

/** The computer's addresses, that the shared code gives (`navigate('/notes/12')`), as pages of the phone. */
export function goTo(route: Route): void {
  const [section = 'today', id] = route.parts;
  const q = route.query;
  if (section === 'notes' && id === 'new') return push({ kind: 'note', id: null, project: number(q.project), folder: number(q.folder) });
  if ((section === 'notes' || section === 'meetings') && id === 'trash') return push({ kind: 'trash', of: section });
  if (section === 'notes' && number(id) !== null) return push({ kind: 'note', id: number(id), ...(q.find ? { find: q.find } : {}) });
  if (section === 'meetings' && id) return push({ kind: 'meeting', id, ...(number(q.segment) !== null ? { segment: number(q.segment)! } : {}) });
  if (section === 'search') return push({ kind: 'search', query: q.q ?? '' });
  if (section === 'people' && id) return push({ kind: 'search', query: q.name ?? id });
  if (section === 'settings') return push({ kind: 'settings' });
  if (section === 'projects') {
    nav.meetingsProject = number(id);
    nav.instant = true;
    nav.piles.meetings = [];
    nav.tab = 'meetings';
    return;
  }
  const to = SECTIONS[section];
  if (!to) return;
  // « The list »: from one of its own pages (its note was just deleted), the page before it.
  const top = topEntry();
  if (top && to.kind && top.page.kind === to.kind) return void pop({ force: true });
  nav.instant = true;
  nav.tab = to.tab;
}

function opened(section: string): string | undefined {
  const page = topEntry()?.page;
  if (!page) return undefined;
  if (section === 'notes' && page.kind === 'note') return page.id === null ? 'new' : String(page.id);
  if (section === 'meetings' && page.kind === 'meeting') return page.id;
  return undefined;
}

export function startNavigation(): void {
  setNavigator({ go: goTo, opened });
}

/** Tests only: as when the app starts. */
export function resetNavigation(): void {
  nav.tab = 'today';
  nav.piles = empty();
  nav.instant = false;
  nav.meetingsProject = null;
  guards.clear();
  layers.length = shownLayers.count = 0;
  asking = false;
}
