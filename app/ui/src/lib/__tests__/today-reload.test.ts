import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MemoFilter, MemoPage, MemoSummary, MemosChanged } from '../types';
import Today from '../../routes/Today.svelte';

// The home screen patches its notes from `steno://memos` (the day and the rail), reloads only the
// meetings on a meetings or report event, and everything when the window gets the focus back.

const mocks = vi.hoisted(() => ({
  listMemoSummaries: vi.fn(),
  listMeetings: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy(
    {},
    {
      get: (_, k: string) => {
        if (k === 'listMemoSummaries') return mocks.listMemoSummaries;
        // The one-row « any meeting at all » read of the first day (#1317) is not one of the day's.
        if (k === 'listMeetings') return (f: { limit?: number }) => (f.limit === 1 ? Promise.resolve([]) : mocks.listMeetings(f));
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
async function settle(ms = 0) {
  if (ms) await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
/** Minutes before now (noon, a fixed day: see `beforeEach`). */
const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString();
const yesterday = () => {
  const d = new Date();
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() - 1, 12).toISOString();
};
const memo = (id: number, title: string, created_at: string, updated_at = created_at): MemoSummary => ({
  id, title, first_line: '', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [], created_at, updated_at, revision: 1,
});
const page = (memos: MemoSummary[]): MemoPage => ({ memos, next: null, total: memos.length });
const rail = () => [...target.querySelectorAll('section[aria-labelledby="rec-h"] li.nt a')].map((a) => a.textContent ?? '');
const day = () => target.querySelector('section[aria-labelledby="day-h"]')?.textContent ?? '';
function emit(name: string, payload: unknown) {
  for (const f of mocks.handlers.get(name) ?? []) f(payload);
}

beforeEach(async () => {
  // Only the clock is faked (noon, local time): a few minutes back is always the same day.
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(2026, 11, 17, 12, 0));
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers.clear();
  mocks.listMeetings.mockReset().mockResolvedValue([]);
  const morning = memo(1, 'Note du matin', ago(10));
  const older = memo(2, 'Plan de la semaine', yesterday());
  mocks.listMemoSummaries.mockReset().mockImplementation(async (f: MemoFilter = {}) =>
    f.createdFrom !== undefined ? page([morning]) : page([morning, older]),
  );
  component = mount(Today, { target });
  await settle();
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.remove();
  vi.useRealTimers();
});

describe('Today: targeted reloads', () => {
  it('a memos event patches the day and the rail without calling the core', async () => {
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(2);
    expect(rail()[0]).toContain('Note du matin');

    const ev: MemosChanged = { id: 3, change: 'body', memo: memo(3, 'Idée de midi', ago(5)), write_id: null, links_changed: false };
    emit('steno://memos', ev);
    await settle();
    expect(day()).toContain('Idée de midi');
    expect(rail()[0]).toContain('Idée de midi');
    expect(rail()[1]).toContain('Note du matin');

    // A note created yesterday and saved now: first in the rail, never in the day.
    emit('steno://memos', { id: 2, change: 'body', memo: memo(2, 'Plan de la semaine', yesterday(), ago(0)), write_id: null, links_changed: false } satisfies MemosChanged);
    await settle();
    expect(rail()[0]).toContain('Plan de la semaine');
    expect(day()).not.toContain('Plan de la semaine');

    // Deleted: it leaves the day (the rail is not full, it leaves it too).
    emit('steno://memos', { id: 3, change: 'deleted', memo: null, write_id: null, links_changed: false } satisfies MemosChanged);
    await settle();
    expect(day()).not.toContain('Idée de midi');
    expect(rail().join()).not.toContain('Idée de midi');
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(2);
    expect(mocks.listMeetings).toHaveBeenCalledTimes(1);
  });

  it('several notes changed at once read the notes again, not the meetings', async () => {
    emit('steno://memos', { id: null, change: 'meta', memo: null, write_id: null, links_changed: false } satisfies MemosChanged);
    emit('steno://memos', { id: null, change: 'meta', memo: null, write_id: null, links_changed: false } satisfies MemosChanged);
    await settle(400);
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(4);
    expect(mocks.listMeetings).toHaveBeenCalledTimes(1);
  });

  it('a meetings or report event reloads the meetings, not the notes', async () => {
    emit('steno://meetings', null);
    await settle();
    expect(mocks.listMeetings).toHaveBeenCalledTimes(2);
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(2);

    emit('steno://report', { meeting_id: 'synthetic-m', version: 2 });
    await settle();
    expect(mocks.listMeetings).toHaveBeenCalledTimes(3);
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(2);
  });

  it.each(['day', 'rail'] as const)('a note changed after the %s is read but before the other list is never shown as it was', async (first) => {
    // One list's answer lands first, read before the note was made confidential; the change's
    // event comes next, then the other list's answer (read after it). Neither keeps the old text.
    const before = { ...memo(3, '', ago(1)), first_line: 'Budget secret du trimestre' };
    const after: MemoSummary = { ...before, confidential: true, updated_at: ago(0), revision: 2 };
    let answerDay!: (p: MemoPage) => void;
    let answerRail!: (p: MemoPage) => void;
    mocks.listMemoSummaries.mockImplementation((f: MemoFilter = {}) =>
      new Promise<MemoPage>((r) => (f.createdFrom !== undefined ? (answerDay = r) : (answerRail = r))),
    );
    window.dispatchEvent(new Event('focus'));
    await settle();
    if (first === 'day') answerDay(page([before]));
    else answerRail(page([before]));
    await settle();
    emit('steno://memos', { id: 3, change: 'meta', memo: after, write_id: null, links_changed: false } satisfies MemosChanged);
    await settle();
    if (first === 'day') answerRail(page([after]));
    else answerDay(page([after]));
    await settle();
    const shown = () => `${day()} ${rail().join(' ')}`;
    expect(rail()[0]).toContain('Note confidentielle');
    expect(day()).toContain('Note confidentielle');
    expect(shown()).not.toContain('Budget secret');
    // Right from the event: no reload was needed, and none comes later to show it again.
    await settle(400);
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(4);
    expect(shown()).not.toContain('Budget secret');
  });

  it('focus reloads everything', async () => {
    window.dispatchEvent(new Event('focus'));
    await settle();
    expect(mocks.listMeetings).toHaveBeenCalledTimes(2);
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(4);
  });
});
