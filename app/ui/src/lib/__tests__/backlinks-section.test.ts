// « Cité dans » (#1094) on a page: shown only when a note cites the target, folded state remembered,
// paged, and read again only when the citing notes may have changed (never at an autosave), once
// for a burst of events.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Backlink, BacklinkPage, MemosChanged, MemoSummary } from '../types';
import Backlinks from '../components/Backlinks.svelte';

const mocks = vi.hoisted(() => ({
  listBacklinks: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));
vi.mock('../api', () => ({
  api: { listBacklinks: (...a: unknown[]) => mocks.listBacklinks(...a) },
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = mocks.handlers.get(name) ?? new Set();
    set.add(f);
    mocks.handlers.set(name, set);
    return () => set.delete(f);
  },
}));

const emit = (name: string, payload: unknown) => mocks.handlers.get(name)?.forEach((f) => f(payload));
const entry = (memo_id: number): Backlink => ({
  memo_id, title: `Suivi ${memo_id}`, confidential: false, updated_at: new Date().toISOString(), snippet: `Voir Plan ${memo_id}`,
});
const summary = (id: number): MemoSummary => ({
  id, title: `Suivi ${id} bis`, first_line: '', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [],
  created_at: '2026-12-01T10:00:00+01:00', updated_at: new Date().toISOString(), revision: 3,
});
const autosave = (id: number): MemosChanged => ({ id, change: 'body', memo: summary(id), write_id: null, links_changed: false });

let pages: BacklinkPage[] = [];
let components: ReturnType<typeof mount>[] = [];

async function settle() {
  for (let i = 0; i < 5; i++) await tick();
  flushSync();
}

function show(props: Record<string, unknown>) {
  const target = document.createElement('div');
  document.body.appendChild(target);
  components.push(mount(Backlinks, { target, props: { kind: 'note', target: '12', ...props } }));
  return target;
}

beforeEach(() => {
  vi.useFakeTimers();
  pages = [];
  mocks.listBacklinks.mockReset();
  mocks.listBacklinks.mockImplementation(async () => structuredClone(pages.shift() ?? { backlinks: [], next: null, total: 0 }));
  mocks.handlers.clear();
  localStorage.clear();
});
afterEach(() => {
  components.forEach((c) => unmount(c));
  components = [];
  document.body.innerHTML = '';
  vi.useRealTimers();
});

describe('Backlinks', () => {
  it('shows nothing when no note cites the target', async () => {
    const el = show({});
    await settle();
    expect(mocks.listBacklinks).toHaveBeenCalledTimes(1);
    expect(el.querySelector('[data-backlinks]')).toBeNull();
  });

  it('lists the citing notes with their count, then pages with « Afficher plus »', async () => {
    pages = [
      { backlinks: [entry(4), entry(5)], next: { updated_at: '2026-12-01T10:00:00+01:00', id: 5 }, total: 3 },
      { backlinks: [entry(6)], next: null, total: 3 },
    ];
    const el = show({});
    await settle();
    const head = el.querySelector<HTMLButtonElement>('h2 button')!;
    expect(head.textContent).toContain('Cité dans');
    expect(head.textContent).toContain('3');
    expect(head.getAttribute('aria-expanded')).toBe('true');
    expect([...el.querySelectorAll('a')].map((a) => a.getAttribute('href'))).toEqual(['#/notes/4', '#/notes/5']);
    expect(el.textContent).toContain('Voir Plan 4');
    el.querySelector<HTMLButtonElement>('button.more')!.click();
    await settle();
    expect(mocks.listBacklinks).toHaveBeenLastCalledWith({ kind: 'note', target: '12', limit: 20, cursor: { updated_at: '2026-12-01T10:00:00+01:00', id: 5 } });
    expect(el.querySelectorAll('a').length).toBe(3);
    expect(el.querySelector('button.more')).toBeNull();
  });

  it('remembers its folded state per kind', async () => {
    pages = [{ backlinks: [entry(4)], next: null, total: 1 }];
    const el = show({});
    await settle();
    el.querySelector<HTMLButtonElement>('h2 button')!.click();
    flushSync();
    expect(el.querySelector('ul')).toBeNull();
    expect(JSON.parse(localStorage.getItem('steno.backlinks.collapsed')!)).toEqual({ note: true });
  });

  it('reads again at the pass of a linked folder that follows a rename, not at that of an autosave', async () => {
    show({});
    await settle();
    const save = async (memo: Partial<MemoSummary>) => {
      emit('steno://memos', { ...autosave(12), memo: { ...summary(12), ...memo } });
      await vi.advanceTimersByTimeAsync(1_000);
      const before = mocks.listBacklinks.mock.calls.length;
      emit('steno://memo-sync', {});
      emit('steno://memo-sync', {});
      await vi.advanceTimersByTimeAsync(1_000);
      return mocks.listBacklinks.mock.calls.length - before;
    };
    // The first save seen may be a rename: its former title is not known.
    expect(await save({})).toBe(1);
    expect(await save({ excerpt: 'suite' })).toBe(0);
    expect(await save({ title: 'Budget 2027', excerpt: 'suite et fin' })).toBe(1);
    expect(await save({ title: 'Budget 2027' })).toBe(0);
    expect(await save({ title: 'Budget 2027', folder_id: 3 })).toBe(1);
  });

  it('never reads again at an autosave, once for a burst of changes to what notes cite', async () => {
    pages = [{ backlinks: [entry(4)], next: null, total: 1 }];
    const el = show({});
    await settle();
    expect(mocks.listBacklinks).toHaveBeenCalledTimes(1);
    // Autosaves: of a listed note (its title is patched), of another note.
    emit('steno://memos', autosave(4));
    emit('steno://memos', autosave(9));
    flushSync();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(mocks.listBacklinks).toHaveBeenCalledTimes(1);
    expect(el.textContent).toContain('Suivi 4 bis');
    // A burst: a reference added, a note deleted, several notes at once.
    pages = [{ backlinks: [entry(4), entry(8)], next: null, total: 2 }];
    emit('steno://memos', { ...autosave(8), links_changed: true });
    emit('steno://memos', { id: 3, change: 'deleted', memo: null, write_id: null, links_changed: false });
    emit('steno://memos', { id: null, change: 'meta', memo: null, write_id: null, links_changed: false });
    await vi.advanceTimersByTimeAsync(1_000);
    await settle();
    expect(mocks.listBacklinks).toHaveBeenCalledTimes(2);
    expect(el.querySelectorAll('a').length).toBe(2);
  });

  it('on an extract card: a count, folded, that unfolds the list', async () => {
    pages = [
      { backlinks: [entry(4)], next: null, total: 2 },
      { backlinks: [entry(4), entry(5)], next: null, total: 2 },
    ];
    const el = show({ kind: 'extract', target: '3', compact: true });
    await settle();
    expect(mocks.listBacklinks).toHaveBeenCalledWith({ kind: 'extract', target: '3', limit: 1 });
    const count = el.querySelector<HTMLButtonElement>('button.count-btn')!;
    expect(count.textContent).toContain('Cité dans 2 notes');
    expect(count.getAttribute('aria-expanded')).toBe('false');
    count.click();
    await settle();
    expect(el.querySelectorAll('a').length).toBe(2);
    expect(localStorage.getItem('steno.backlinks.collapsed')).toBeNull();
  });

  it('on a person page, reads again after a merge or a separation', async () => {
    pages = [{ backlinks: [entry(4)], next: null, total: 1 }];
    show({ kind: 'person', target: 'ines garnier' });
    await settle();
    emit('steno://meetings', null);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(mocks.listBacklinks).toHaveBeenCalledTimes(2);
  });
});
