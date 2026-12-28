// Where the user is in the phone app: four tabs, each with its own pile of pages, and the layers
// (sheets, dialogs) open above them. Every page of the pile stays mounted, so that coming back
// finds it as it was left. On a wide screen two pages of the pile show side by side, a list and what
// was chosen in it (`viewOf`): a phone that folds or unfolds shows the same pile otherwise, and loses nothing.
import { setNavigator, type Route } from '../lib/router.svelte';
import type { Action } from '../lib/types';

export const TABS = ['today', 'notes', 'meetings', 'actions'] as const;
export type Tab = (typeof TABS)[number];

/** Where a photo goes in the text of its note, and when the camera was opened for it. */
export type AwaitedPhoto = { at: number; since: number };
export type Page =
  | { kind: 'note'; id: number | null; project?: number | null; folder?: number | null; find?: string; start?: 'write' | 'list' | 'photo'; /** Asked for when the phone closed the app. */ photo?: AwaitedPhoto }
  | { kind: 'history'; id: number }
  /** « Notes du jour »: the days, gathered apart from the list of notes. */
  | { kind: 'days' }
  | { kind: 'meeting'; id: string; segment?: number; /** The question whose answer is looked for. */ question?: string; /** The sentence the transcript was at when the phone closed the app. */ read?: number }
  | { kind: 'example' }
  | { kind: 'search'; query?: string; of?: 'meeting' | 'memo' }
  | { kind: 'trash'; of: 'notes' | 'meetings' }
  | { kind: 'settings'; part?: SettingsPart }
  | { kind: 'link' }
  | { kind: 'linked' }
  | { kind: 'sync' }
  | { kind: 'device'; id: string }
  | { kind: 'held' }
  /** « Importer des notes »: `project` or `folder`, where the list it was asked from was. */
  | { kind: 'import'; project?: number | null; folder?: number | null }
  /** An action beside its list. On one page it is a sheet (`ActionSheet.svelte`). */
  | { kind: 'action'; id: number; action: Action };
export type SettingsPart = 'appearance' | 'colours' | 'language' | 'calendar' | 'mic' | 'transcription' | 'watch' | 'privacy' | 'export' | 'about' | 'licences';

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
  /** The screen shows two pages side by side (`room.svelte.ts`). */
  two: boolean;
  /** The page last touched in each tab, 0 for the tab's own: the one that is shown when there is room for one only. */
  at: Record<Tab, number>;
  /** The first opening takes the whole screen, and so does what it opens. */
  bare: boolean;
}>({ tab: 'today', piles: empty(), instant: false, meetingsProject: null, two: false, at: { today: 0, notes: 0, meetings: 0, actions: 0 }, bare: false });

let keys = 0;
const guards = new Map<number, LeaveGuard>();
/** What each open layer does when the user goes back, the last opened at the end. */
const layers: { close: () => void }[] = [];
/** How many are open: the pages, and the layers below the last, are out of reach meanwhile. */
export const shownLayers = $state({ count: 0 });

/** The tab's own page, in `View`. */
export const ROOT = -1;
/** What a tab shows, as places in its pile. `list`: `null` when the page has the whole screen. `page`: `null` when nothing is chosen yet. */
export type View = { list: number | null; page: number | null };

/** Pages that are a list of others: beside what is chosen in them when there is room. */
export const isList = (page: Page): boolean => page.kind === 'search' || page.kind === 'days' || (page.kind === 'settings' && !page.part);
const listAt = (pile: Entry[], i: number) => i === ROOT || isList(pile[i].page);
function touchedAt(tab: Tab): number {
  const key = nav.at[tab];
  if (!key) return ROOT;
  const i = nav.piles[tab].findIndex((e) => e.key === key);
  return i < 0 ? nav.piles[tab].length - 1 : i;
}

/** `two`: as if there were room for two, or not. */
export function viewOf(tab: Tab, two = nav.two): View {
  const pile = nav.piles[tab];
  const top = pile.length - 1;
  if (!two || (tab === 'today' && (nav.bare || top < 0))) return { list: null, page: touchedAt(tab) };
  if (isWhole(pile[top]?.page)) return { list: null, page: top };
  let list = top;
  while (!listAt(pile, list)) list--;
  if (list < top) return { list, page: top };
  // Opened from a page (a name in a note): that page stays beside it.
  return { list, page: top >= 0 && !listAt(pile, top - 1) ? top - 1 : null };
}

/** The page the user looks at: with two, the one beside the list. */
export function topEntry(): Entry | undefined {
  const v = viewOf(nav.tab);
  return nav.piles[nav.tab][v.page ?? v.list ?? ROOT];
}

/** What is open beside the list shown, for the line that opened it. One value for the thousands of lines that look at it. */
const beside = $derived.by(() => {
  if (!nav.two) return '';
  const { list, page } = viewOf(nav.tab);
  if (list === null || page === null) return '';
  const p = nav.piles[nav.tab][page < list ? page : list + 1].page;
  return lineOf(p.kind, 'id' in p ? p.id : p.kind === 'settings' ? (p.part ?? null) : null);
});
const lineOf = (kind: Page['kind'], id: number | string | null) => `${kind} ${id}`;
/** Whether what this line opens is on screen, next to it: `aria-current` of its button. */
export const isBeside = (kind: Page['kind'], id: number | string | null = null): 'true' | undefined => (beside === lineOf(kind, id) ? 'true' : undefined);

/** Two pages side by side, or one. The page last touched is the one that stays. */
export function setTwo(on: boolean): void {
  if (nav.two === on) return;
  nav.instant = true;
  nav.two = on;
}
/** What comes next opens above all that this tab holds, and nothing of it is left. */
export function onTop(): void {
  nav.at[nav.tab] = nav.piles[nav.tab].at(-1)?.key ?? 0;
}
/** `key` is touched: 0 for the tab's own page. */
export function touched(key: number): void {
  if (nav.at[nav.tab] !== key) nav.at[nav.tab] = key;
}

const samePage = (a: Page, b: Page) => a.kind === b.kind && ('id' in a && 'id' in b ? a.id !== null && a.id === b.id : ALONE.has(a.kind));
/** Pages there is one of: a second tap never opens another. */
const ALONE = new Set<Page['kind']>(['link', 'linked', 'sync', 'held', 'import', 'days']);
/** Pages that take the whole screen, without the tabs. */
const WHOLE = new Set<Page['kind']>(['link', 'linked']);
export const isWhole = (page: Page | undefined): boolean => !!page && WHOLE.has(page.kind);

/** Opens a page from the one last touched. What was opened from that one before goes, if it lets go; a list opened from a list
 * leaves it beside. */
export function push(page: Page): void {
  const tab = nav.tab;
  const pile = nav.piles[tab];
  const at = touchedAt(tab);
  // Twice the same tap, or a link to the page shown.
  for (const e of [pile.at(-1), pile[at]])
    if (e && samePage(e.page, page)) {
      nav.at[tab] = e.key;
      // The same meeting, at another place of it.
      if (page.kind === 'meeting' && page.question) e.page = page;
      return;
    }
  const entry = { key: ++keys, page };
  const place = (kept: Entry[], above: Entry[]) => {
    nav.instant = nav.two && !isWhole(page);
    nav.piles[tab] = [...kept, entry, ...above];
    nav.at[tab] = entry.key;
  };
  const above = pile.slice(at + 1);
  if (!above.length || isList(page)) return place(pile.slice(0, at + 1), above);
  const goes = letGo(above);
  if (goes === true) place(pile.slice(0, at + 1), []);
  else if (goes) void goes.then((yes) => yes && place(nav.piles[tab].filter((e) => !above.includes(e)), []));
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
/** All of them, the last opened first, and the transcript that a page found again has yet to open (`comeBack.svelte.ts`). */
export function closeLayers(): void {
  for (const layer of [...layers].reverse()) layer.close();
  for (const { page } of nav.piles[nav.tab]) if (page.kind === 'meeting') delete page.read;
}

let asking = false;
/** Asks each of `entries` whether it lets go, the last opened first. At once when none has a question. `false` too while another is asked. */
function letGo(entries: Entry[]): boolean | Promise<boolean> {
  if (asking) return false;
  const left = [...entries].reverse();
  const next = (): boolean | Promise<boolean> => {
    for (let e = left.shift(); e; e = left.shift()) {
      const answer = guards.get(e.key)?.() ?? true;
      if (answer === false) return false;
      if (answer !== true) return answer.then((yes) => yes && next());
    }
    return true;
  };
  const answer = next();
  if (typeof answer === 'boolean') return answer;
  asking = true;
  return answer.finally(() => (asking = false));
}

/** Takes the page shown away, or the one of `key`, if it lets go; `true` once it has gone. */
export async function pop(o: { instant?: boolean; force?: boolean; key?: number } = {}): Promise<boolean> {
  const tab = nav.tab;
  const pile = nav.piles[tab];
  const v = viewOf(tab);
  const i = o.key === undefined ? (v.page ?? v.list ?? ROOT) : pile.findIndex((e) => e.key === o.key);
  if (i < 0) return false;
  // The parts of the settings go with them; a note found by a search stays when the search is closed.
  const gone = pile[i].page.kind === 'settings' && listAt(pile, i) ? pile.slice(i) : [pile[i]];
  const goes = o.force || letGo(gone);
  if (goes !== true && !(await goes)) return false;
  nav.instant = !!o.instant || nav.two;
  const left = nav.piles[tab].filter((e) => !gone.includes(e));
  if (gone.some((e) => e.key === nav.at[tab])) nav.at[tab] = left[Math.min(i, left.length) - 1]?.key ?? 0;
  nav.piles[tab] = left;
  return true;
}

/** Goes back to the tab's own page, page after page as long as they let go. */
async function toRoot(tab: Tab): Promise<void> {
  while (nav.piles[tab].length) if (!(await pop({ key: nav.piles[tab].at(-1)!.key }))) return;
}
/** The tab starts again from its own page: what it showed is left. */
export function restart(tab: Tab): void {
  nav.piles[tab] = [];
  nav.at[tab] = 0;
}

/** What back would leave in this tab, and the page under it (`null`: the tab's own). `undefined`: nothing, or only what shows beside its list. */
export function wayBack(tab: Tab): { key: number; to: Page | null } | undefined {
  const pile = nav.piles[tab];
  const v = viewOf(tab);
  const leave = (i: number) => (i < 0 ? undefined : { key: pile[i].key, to: pile[i - 1]?.page ?? null });
  if (v.list === null) return leave(v.page ?? ROOT);
  if (v.page !== null && v.page - 1 > v.list) return leave(v.page);
  return leave(v.list);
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
  const leave = wayBack(nav.tab);
  if (leave) {
    void pop({ key: leave.key });
    return true;
  }
  if (nav.tab !== 'today') {
    nav.instant = true;
    nav.tab = 'today';
    return true;
  }
  return false;
}

/** Shows a tab. On the tab already shown: back to its list, which is shown already when there is room for two. */
export async function switchTab(tab: Tab): Promise<'switched' | 'root' | 'top'> {
  if (nav.tab !== tab) {
    nav.instant = true;
    nav.tab = tab;
    return 'switched';
  }
  if (!nav.piles[tab].length || (tab !== 'today' && viewOf(tab).list === ROOT)) return 'top';
  await toRoot(tab);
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
    restart('meetings');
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

/** The tab shown, the pages open in each, and the place there of the one last touched (`ROOT`: the tab's own). */
export type Piles = { tab: Tab; piles: Record<Tab, Page[]>; last: Record<Tab, number> };
/** As the app starts: what was open the time before (`comeBack.svelte.ts`). */
export function reopen(was: Piles): void {
  const piles = empty();
  const at = { today: 0, notes: 0, meetings: 0, actions: 0 };
  for (const tab of TABS) {
    piles[tab] = was.piles[tab].map((page) => ({ key: ++keys, page }));
    at[tab] = piles[tab][was.last[tab]]?.key ?? 0;
  }
  Object.assign(nav, { tab: was.tab, piles, at, instant: true });
}

/** Tests only: as when the app starts. */
export function resetNavigation(): void {
  nav.tab = 'today';
  nav.piles = empty();
  nav.instant = false;
  nav.meetingsProject = null;
  nav.two = nav.bare = false;
  nav.at = { today: 0, notes: 0, meetings: 0, actions: 0 };
  guards.clear();
  layers.length = shownLayers.count = 0;
  asking = false;
}
