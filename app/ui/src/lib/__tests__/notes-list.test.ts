import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
import type { Memo, MemoFilter, MemoPage, MemoSummary } from '../types';
import { router } from '../router.svelte';
import { projects } from '../projects.svelte';
import { iso, seedMemos } from '../mock-data';
import { referenceText } from '../references';
import Notes from '../../routes/Notes.svelte';

// The Notes screen: the list (most recently updated first, lock, project chip), its filters and
// search, the routes, its pages, the row patched from `steno://memos` and the reload, coalesced,
// when an event names no note.

const mocks = vi.hoisted(() => ({
  listMemos: vi.fn(),
  listMemoSummaries: vi.fn(),
  listDayNotes: vi.fn(async () => ({ memos: [], next: null, total: 0 })),
  listTags: vi.fn(),
  getMemo: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = mocks.handlers.get(name) ?? new Set();
    set.add(f);
    mocks.handlers.set(name, set);
    return () => set.delete(f);
  },
  onResync: () => () => {},
}));

/** A note without its body, as `list_memo_summaries` gives it (references read as their labels). */
function summary({ body, ...m }: Memo): MemoSummary {
  const [first_line = '', excerpt = ''] = body.split('\n').map((l) => referenceText(l).trim()).filter(Boolean);
  return { ...m, first_line, excerpt };
}

/** `steno://memos` when several notes changed at once: the list reads again. */
const MANY = { id: null, change: 'meta', memo: null };
const emitMemos = (payload: unknown) => {
  for (const f of mocks.handlers.get('steno://memos') ?? []) f(payload);
};
/**
 * A save stamped now, written as the core writes it (`now_iso()`: local time with its offset, like
 * the fixtures): the list compares these strings, so a UTC `Z` stamp would sort by the wrong day
 * and hour against them.
 */
const savedNow = () => iso(new Date());
const seedSummary = (id: number, extra: Partial<MemoSummary> = {}): MemoSummary => ({ ...summary(seedMemos().find((m) => m.id === id)!), ...extra });

/** 120 notes, one minute apart, answered by pages as the core does (keyset after `(updated_at, id)`). */
const many: MemoSummary[] = Array.from({ length: 120 }, (_, k) => ({
  id: 120 - k, title: `Note numéro ${120 - k}`, first_line: '', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [],
  created_at: '2026-12-01T09:00:00.000Z', updated_at: new Date(Date.UTC(2026, 11, 10, 12, 0) - k * 60_000).toISOString(), revision: 1,
}));
function paged(f: MemoFilter = {}): MemoPage {
  const a = f.after;
  const rest = a ? many.filter((m) => m.updated_at < a.updated_at || (m.updated_at === a.updated_at && m.id < a.id)) : many;
  const memos = rest.slice(0, f.ranked ? 200 : (f.limit ?? 50));
  const last = memos[memos.length - 1];
  return { memos, next: !f.ranked && rest.length > memos.length && last ? { updated_at: last.updated_at, id: last.id } : null, total: many.length };
}
/** The list's end sentinel watchers: jsdom has no `IntersectionObserver`. */
let observers: { cb: IntersectionObserverCallback; seen: Element[] }[] = [];
class FakeObserver {
  entry: { cb: IntersectionObserverCallback; seen: Element[] };
  constructor(cb: IntersectionObserverCallback) {
    this.entry = { cb, seen: [] };
    observers.push(this.entry);
  }
  observe(el: Element) {
    this.entry.seen.push(el);
  }
  unobserve() {}
  disconnect() {
    this.entry.seen = [];
  }
}
/** The sentinel comes into view. */
const reachEnd = () => {
  for (const o of observers) for (const el of o.seen) o.cb([{ isIntersecting: true, target: el } as unknown as IntersectionObserverEntry], o as never);
};
const afterCalls = () => mocks.listMemoSummaries.mock.calls.filter(([f]) => (f as MemoFilter | undefined)?.after);

let components: ReturnType<typeof mount>[] = [];
let target: HTMLElement;
async function settle(ms = 0) {
  if (ms) await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
const titles = () => [...target.querySelectorAll('.mlist a.mitem .title')].map((e) => e.textContent?.trim());
const choose = (select: HTMLSelectElement, value: string) => {
  select.value = value;
  select.dispatchEvent(new Event('change', { bubbles: true }));
};
async function open(path = '/notes') {
  const parts = path.split('/').filter(Boolean);
  router.route = { path, parts, query: {} };
  components.push(mount(Notes, { target }));
  await settle();
}

beforeEach(() => {
  observers = [];
  vi.stubGlobal('IntersectionObserver', FakeObserver);
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers.clear();
  mocks.listMemos.mockReset();
  mocks.listMemoSummaries.mockReset();
  mocks.listMemoSummaries.mockImplementation(async (f: MemoFilter = {}): Promise<MemoPage> => {
    const memos = seedMemos()
      .filter((m) => f.projectId === undefined || m.project_id === f.projectId)
      .filter((m) => !f.noProject || m.project_id === null)
      .filter((m) => !f.tag || m.tags.includes(f.tag))
      .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
      .map(summary);
    return { memos, next: null, total: memos.length };
  });
  mocks.getMemo.mockReset();
  mocks.getMemo.mockImplementation(async (id: number) => seedMemos().find((m) => m.id === id));
  mocks.listTags.mockResolvedValue([
    { tag: 'budget', meetings: 3, memos: 0 },
    { tag: 'idée', meetings: 0, memos: 1 },
  ]);
  projects.list = [
    { id: 1, name: 'CYGNE', archived: false },
    { id: 2, name: 'Brindille', archived: false },
  ] as never;
  projects.loaded = true;
});
afterEach(async () => {
  for (const c of components) await unmount(c);
  components = [];
  target.remove();
  vi.unstubAllGlobals();
});

describe('Notes list', () => {
  it('lists the notes, most recently updated first, with the lock and the project chip', async () => {
    await open();
    expect(titles()).toEqual(['Idées pour la reprise sur erreur', 'Préparer mon point individuel', 'Pistes pour la réservation de salles', 'Atelier du jeudi']);
    const rows = [...target.querySelectorAll('.mlist a.mitem')];
    expect(rows[0].querySelector('[title="Confidentielle"]')).toBeNull();
    expect(rows[1].querySelector('[title="Confidentielle"]')).not.toBeNull();
    expect(rows[2].querySelector('[title="Confidentielle"]')).toBeNull();
    expect(rows[2].querySelector('.pill.proj')?.textContent).toContain('CYGNE');
    expect(rows[3].querySelector('.pill.tag')?.textContent).toContain('idée');
    expect(rows[3].getAttribute('href')).toBe('#/notes/2');
  });

  it('offers only the tags used on notes, and filters by tag and by project', async () => {
    await open();
    const tag = target.querySelector<HTMLSelectElement>('select[aria-label="Étiquette"]')!;
    expect([...tag.options].map((o) => o.value)).toEqual(['', 'idée']);
    choose(tag, 'idée');
    await settle();
    expect(mocks.listMemoSummaries).toHaveBeenLastCalledWith(expect.objectContaining({ tag: 'idée', limit: 50, ranked: false }));
    expect(titles()).toEqual(['Atelier du jeudi']);
    choose(tag, '');
    const project = target.querySelector<HTMLSelectElement>('select[aria-label="Projet"]')!;
    choose(project, '1');
    await settle();
    expect(mocks.listMemoSummaries).toHaveBeenLastCalledWith(expect.objectContaining({ projectId: 1 }));
    expect(titles()).toEqual(['Pistes pour la réservation de salles']);
  });

  it('searches the notes through list_memo_summaries, best match first', async () => {
    await open();
    expect(mocks.listMemoSummaries).toHaveBeenLastCalledWith({ limit: 50, pinsFirst: true, groupDayNotes: true, ranked: false });
    const field = target.querySelector<HTMLInputElement>('input[type="search"]')!;
    field.value = 'atelier';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await settle(300);
    expect(mocks.listMemoSummaries).toHaveBeenLastCalledWith({ query: 'atelier', limit: 50, ranked: true });
  });

  it('shows the first line under a titled note, from its summary', async () => {
    await open();
    const row = [...target.querySelectorAll('.mlist a.mitem')].find((a) => a.getAttribute('href') === '#/notes/4')!;
    expect(row.querySelector('.snippet')?.textContent).toBe('Voir Daily CYGNE pour le contexte.');
  });

  it('never reads full notes for the list', async () => {
    await open();
    choose(target.querySelector<HTMLSelectElement>('select[aria-label="Projet"]')!, '1');
    await settle();
    for (let i = 0; i < 3; i++) emitMemos(MANY);
    await settle(450);
    expect(mocks.listMemoSummaries).toHaveBeenCalled();
    expect(mocks.listMemos).not.toHaveBeenCalled();
  });

  it('New note goes to /notes/new', async () => {
    await open();
    const link = [...target.querySelectorAll('a')].find((e) => e.textContent?.includes('Nouvelle note'));
    expect(link?.getAttribute('href')).toBe('#/notes/new');
    await open('/notes/new');
    const body = target.querySelector<HTMLElement>('[data-memo-body]')!;
    expect(EditorView.findFromDOM(body)?.state.doc.toString()).toBe('');
  });

  it('shows an empty state on /notes and the editor on /notes/<id>, marking the open note', async () => {
    await open('/notes');
    expect(target.querySelector('.detailpane .empty')).not.toBeNull();
    for (const c of components) await unmount(c);
    components = [];
    await open('/notes/2');
    expect(target.querySelector('a.mitem.sel')?.getAttribute('href')).toBe('#/notes/2');
    expect(target.querySelector('.detailpane .empty')).toBeNull();
    expect(target.querySelector<HTMLTextAreaElement>('textarea[data-memo-title]')?.value).toBe('Atelier du jeudi');
  });

  it('reloads once for a burst of steno://memos events', async () => {
    await open();
    const calls = mocks.listMemoSummaries.mock.calls.length;
    for (let i = 0; i < 3; i++) emitMemos(MANY);
    await settle(450);
    expect(mocks.listMemoSummaries.mock.calls.length).toBe(calls + 1);
  });

  it('a note saved elsewhere moves to the top of the list without a call', async () => {
    await open();
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(1);
    emitMemos({ id: 2, change: 'body', memo: seedSummary(2, { first_line: 'Un atelier long.', updated_at: savedNow() }) });
    await settle(450);
    expect(titles()[0]).toBe('Atelier du jeudi');
    expect(titles()).toHaveLength(4);
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(1);
  });

  it('a patched note that leaves the filter disappears; search results update in place', async () => {
    await open();
    choose(target.querySelector<HTMLSelectElement>('select[aria-label="Étiquette"]')!, 'idée');
    await settle();
    expect(titles()).toEqual(['Atelier du jeudi']);
    const calls = mocks.listMemoSummaries.mock.calls.length;
    emitMemos({ id: 2, change: 'meta', memo: seedSummary(2, { tags: [] }) });
    await settle(450);
    expect(titles()).toEqual([]);
    expect(mocks.listMemoSummaries.mock.calls.length).toBe(calls);

    choose(target.querySelector<HTMLSelectElement>('select[aria-label="Étiquette"]')!, '');
    // Best match first, not the most recent first.
    mocks.listMemoSummaries.mockImplementation(async (): Promise<MemoPage> => ({ memos: [seedSummary(4), seedSummary(2), seedSummary(1)], next: null, total: 3 }));
    const field = target.querySelector<HTMLInputElement>('input[type="search"]')!;
    field.value = 'budget';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await settle(300);
    expect(titles()).toEqual(['Idées pour la reprise sur erreur', 'Atelier du jeudi', 'Pistes pour la réservation de salles']);
    const searched = mocks.listMemoSummaries.mock.calls.length;
    emitMemos({ id: 2, change: 'body', memo: seedSummary(2, { title: 'Atelier budget', updated_at: savedNow() }) });
    // A note the search did not find is never added.
    emitMemos({ id: 3, change: 'body', memo: seedSummary(3, { updated_at: savedNow() }) });
    await settle(450);
    expect(titles()).toEqual(['Idées pour la reprise sur erreur', 'Atelier budget', 'Pistes pour la réservation de salles']);
    expect(mocks.listMemoSummaries.mock.calls.length).toBe(searched);
  });

  it('scrolling to the end loads the next page once', async () => {
    mocks.listMemoSummaries.mockImplementation(async (f?: MemoFilter) => paged(f));
    await open();
    expect(titles()).toHaveLength(50);
    const first = paged({ limit: 50 });
    reachEnd();
    reachEnd();
    await settle();
    expect(afterCalls()).toHaveLength(1);
    expect(afterCalls()[0][0]).toEqual(expect.objectContaining({ after: first.next, limit: 50 }));
    const ids = [...target.querySelectorAll('.mlist a.mitem')].map((a) => a.getAttribute('href'));
    expect(ids).toHaveLength(100);
    expect(new Set(ids).size).toBe(100);
    expect(titles()[50]).toBe('Note numéro 70');
  });

  it('ArrowDown on the last loaded row loads the next page and moves to it', async () => {
    mocks.listMemoSummaries.mockImplementation(async (f?: MemoFilter) => paged(f));
    await open();
    const rows = () => [...target.querySelectorAll<HTMLAnchorElement>('.mlist a.mitem')];
    rows()[49].focus();
    rows()[49].dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }));
    rows()[49].dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }));
    await settle();
    expect(afterCalls()).toHaveLength(1);
    expect(rows()).toHaveLength(100);
    expect(document.activeElement).toBe(rows()[50]);
    expect(rows()[50].getAttribute('href')).toBe('#/notes/70');
  });

  it('offers « Afficher les notes plus anciennes » while there is a next page', async () => {
    mocks.listMemoSummaries.mockImplementation(async (f?: MemoFilter) => paged(f));
    await open();
    const more = () => [...target.querySelectorAll('button')].find((b) => b.textContent?.includes('Afficher les notes plus anciennes'));
    more()!.click();
    await settle();
    expect(titles()).toHaveLength(100);
    more()!.click();
    await settle();
    expect(titles()).toHaveLength(120);
    expect(more()).toBeUndefined();
  });

  it('a page emptied by patches reads the list again instead of saying no note matches', async () => {
    // Every note carries the tag; the core answers by tag, without the notes untagged meanwhile.
    const untagged = new Set<number>();
    mocks.listMemoSummaries.mockImplementation(async (f: MemoFilter = {}) => {
      const page = paged({ ...f, ranked: false });
      if (!f.tag) return page;
      const all = many.filter((m) => !untagged.has(m.id));
      const a = f.after;
      const rest = a ? all.filter((m) => m.updated_at < a.updated_at || (m.updated_at === a.updated_at && m.id < a.id)) : all;
      const memos = rest.slice(0, f.limit ?? 50);
      const last = memos.at(-1);
      return { memos, next: rest.length > memos.length && last ? { updated_at: last.updated_at, id: last.id } : null, total: all.length };
    });
    await open();
    choose(target.querySelector<HTMLSelectElement>('select[aria-label="Étiquette"]')!, 'idée');
    await settle();
    expect(titles()).toHaveLength(50);
    // The tag is removed from the 50 notes loaded, one by one.
    for (const m of many.slice(0, 50)) {
      untagged.add(m.id);
      emitMemos({ id: m.id, change: 'meta', memo: { ...m, tags: [] } });
    }
    flushSync();
    expect(target.querySelector('.mlist .empty')).toBeNull();
    await settle(450);
    expect(titles()).toHaveLength(50);
    expect(titles()[0]).toBe('Note numéro 70');
    expect([...target.querySelectorAll('button')].some((b) => b.textContent?.includes('Afficher les notes plus anciennes'))).toBe(true);
  });

  it('within the search debounce, a patch follows the order of the list shown, not the query typed', async () => {
    await open();
    mocks.listMemoSummaries.mockImplementation(async (f: MemoFilter = {}): Promise<MemoPage> =>
      f.query ? { memos: [seedSummary(4), seedSummary(2), seedSummary(1)], next: null, total: 3 } : { memos: [seedSummary(1), seedSummary(2)], next: null, total: 2 });
    const field = target.querySelector<HTMLInputElement>('input[type="search"]')!;
    field.value = 'budget';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await settle(300);
    expect(titles()).toEqual(['Idées pour la reprise sur erreur', 'Atelier du jeudi', 'Pistes pour la réservation de salles']);
    // The query is cleared: until the debounce reads the list again, the ranked results stay ranked.
    field.value = '';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    emitMemos({ id: 3, change: 'body', memo: seedSummary(3, { updated_at: savedNow() }) });
    flushSync();
    expect(titles()).toEqual(['Idées pour la reprise sur erreur', 'Atelier du jeudi', 'Pistes pour la réservation de salles']);
  });

  it('the next page follows the list shown, not a query still being typed', async () => {
    mocks.listMemoSummaries.mockImplementation(async (f?: MemoFilter) => paged(f));
    await open();
    const field = target.querySelector<HTMLInputElement>('input[type="search"]')!;
    field.value = 'atelier';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    reachEnd();
    await settle();
    expect(afterCalls()).toHaveLength(1);
    expect(afterCalls()[0][0]).not.toHaveProperty('query');
  });

  it('leaving the screen within the search debounce reads nothing more', async () => {
    await open();
    const field = target.querySelector<HTMLInputElement>('input[type="search"]')!;
    field.value = 'atelier';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await unmount(components.pop()!);
    mocks.listMemoSummaries.mockClear();
    await settle(250);
    expect(mocks.listMemoSummaries).not.toHaveBeenCalled();
  });

  it('a new list asks for its own next page even while the previous list\'s page is being read', async () => {
    let release: (p: MemoPage) => void = () => {};
    mocks.listMemoSummaries.mockImplementation(async (f: MemoFilter = {}) => (f.after && !f.projectId ? new Promise<MemoPage>((r) => (release = r)) : paged(f)));
    await open();
    reachEnd();
    await settle();
    expect(afterCalls()).toHaveLength(1);
    choose(target.querySelector<HTMLSelectElement>('select[aria-label="Projet"]')!, '1');
    await settle();
    reachEnd();
    await settle();
    expect(afterCalls()).toHaveLength(2);
    expect(afterCalls()[1][0]).toEqual(expect.objectContaining({ projectId: 1 }));
    // The old page, read for the previous list, is dropped.
    release(paged({ after: afterCalls()[0][0].after }));
    await settle();
    expect(titles()).toHaveLength(100);
    expect(new Set(titles()).size).toBe(100);
  });

  it('the end of the list reached while a filter is being read asks for no page of the old list', async () => {
    let release: (p: MemoPage) => void = () => {};
    mocks.listMemoSummaries.mockImplementation(async (f: MemoFilter = {}) => (f.projectId && !f.after ? new Promise<MemoPage>((r) => (release = r)) : paged(f)));
    await open();
    expect(titles()).toHaveLength(50);
    choose(target.querySelector<HTMLSelectElement>('select[aria-label="Projet"]')!, '1');
    await settle();
    // The old list is still shown and its end comes into view while the project's list is read.
    reachEnd();
    await settle();
    expect(afterCalls()).toHaveLength(0);
    const filtered = many.slice(0, 3).map((m) => ({ ...m, project_id: 1 }));
    release({ memos: filtered, next: null, total: 3 });
    await settle();
    expect(titles()).toEqual(filtered.map((m) => m.title));
  });

  it('arrow keys on « Afficher les notes plus anciennes »: up opens the last row, down stays', async () => {
    mocks.listMemoSummaries.mockImplementation(async (f?: MemoFilter) => paged(f));
    await open();
    const rows = () => [...target.querySelectorAll<HTMLAnchorElement>('.mlist a.mitem')];
    const button = [...target.querySelectorAll('button')].find((b) => b.textContent?.includes('Afficher les notes plus anciennes'))!;
    button.focus();
    button.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }));
    await settle();
    expect(document.activeElement).toBe(button);
    expect(afterCalls()).toHaveLength(0);
    button.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true, cancelable: true }));
    await settle();
    expect(document.activeElement).toBe(rows()[49]);
    expect(router.route.path).toBe('/notes/71');
  });

  it('the result count says the total', async () => {
    mocks.listMemoSummaries.mockImplementation(async (f?: MemoFilter) => paged(f));
    await open();
    choose(target.querySelector<HTMLSelectElement>('select[aria-label="Étiquette"]')!, 'idée');
    await settle();
    expect(titles()).toHaveLength(50);
    expect(target.querySelector('[role="status"]')?.textContent).toBe('120 notes trouvées');
  });
});
