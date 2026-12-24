import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MemoFilter, MemoPage, MemoSummary } from '../types';
import Today from '../../routes/Today.svelte';

// The home screen reads the day's notes and the rail's latest notes in two calls: the rail
// failing alone fails silently (it keeps its rows) and never marks the day as failed.

const mocks = vi.hoisted(() => ({
  listMemoSummaries: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy(
    {},
    {
      get: (_, k: string) => {
        if (k === 'listMemoSummaries') return mocks.listMemoSummaries;
        if (k === 'upcoming') return async () => ({ planned: [], events: [] });
        if (k === 'liveState') return async () => null;
        return async () => [];
      },
    },
  ),
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = mocks.handlers.get(name) ?? new Set();
    set.add(f);
    mocks.handlers.set(name, set);
    return () => set.delete(f);
  },
  onResync: () => () => {},
}));

let target: HTMLElement;
let component: ReturnType<typeof mount> | undefined;
async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
const at = new Date().toISOString();
const memo = (id: number, title: string): MemoSummary => ({
  id, title, first_line: '', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [],
  created_at: at, updated_at: at, revision: 1,
});
const page = (memos: MemoSummary[]): MemoPage => ({ memos, next: null, total: memos.length });
const rail = () => target.querySelector('section[aria-labelledby="rec-h"]')?.textContent ?? '';
const day = () => target.querySelector('section[aria-labelledby="day-h"]')?.textContent ?? '';

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers.clear();
  mocks.listMemoSummaries.mockReset();
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.remove();
});

describe('Today: recent notes rail', () => {
  it('a failing rail keeps its rows and leaves the day loaded', async () => {
    // The day's call carries `createdFrom`; the rail's does not.
    let railFails = false;
    let dayNotes = [memo(1, 'Note du matin')];
    mocks.listMemoSummaries.mockImplementation(async (f: MemoFilter = {}) => {
      if (f.createdFrom !== undefined) return page(dayNotes);
      if (railFails) throw new Error('rail call failed');
      return page([memo(1, 'Note du matin'), memo(2, 'Plan de la semaine')]);
    });
    component = mount(Today, { target });
    await settle();
    expect(rail()).toContain('Plan de la semaine');

    railFails = true;
    dayNotes = [memo(3, 'Note de midi'), memo(1, 'Note du matin')];
    // A full reload (the window gets the focus back): a `steno://memos` event now patches the rail
    // without calling the core, so it can no longer make the rail's call fail.
    window.dispatchEvent(new Event('focus'));
    await settle();

    expect(mocks.listMemoSummaries).toHaveBeenCalledWith({ limit: 6 });
    expect(target.querySelector('[role="alert"]')).toBeNull();
    expect(day()).toContain('Note de midi');
    expect(rail()).toContain('Plan de la semaine');
    expect(rail()).not.toContain('Note de midi');
  });
});
