import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Action } from '../types';
import { i18n } from '../i18n.svelte';
import Today from '../../routes/Today.svelte';

// The home screen keeps five open actions: the overdue ones come first, so that one from an older
// meeting is never cut, and they carry the same mark as on the other screens (#1284).

const mocks = vi.hoisted(() => ({ listActions: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: () => {},
  api: new Proxy(
    {},
    {
      get: (_, k: string) => {
        if (k === 'listActions') return mocks.listActions;
        if (k === 'upcoming') return async () => ({ planned: [], with_notes: [], events: [] });
        if (k === 'listMemoSummaries') return async () => ({ memos: [], next: null, total: 0 });
        if (k === 'liveState') return async () => null;
        return async () => [];
      },
    },
  ),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const TODAY = '2026-11-26';
const action = (id: number, due: string | null): Action => ({
  id, meeting_id: `synthetic-${id}`, owner: null, text: `Tâche Cygne ${id}`, due, status: 'open', meeting_title: 'Revue Nova',
});

let target: HTMLElement;
let component: ReturnType<typeof mount> | undefined;
async function show(actions: Action[]) {
  mocks.listActions.mockResolvedValue(actions);
  component = mount(Today, { target });
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
const rows = () => [...target.querySelectorAll<HTMLElement>('section[aria-labelledby="act-h"] li')];
const ids = () => rows().map((li) => Number(li.textContent?.match(/Tâche Cygne (\d+)/)?.[1]));
/** The words a screen reader reads before the date of each row (`null`: no mark). */
const marks = () => rows().map((li) => li.querySelector('.sr-only')?.textContent ?? null);

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(2026, 10, 26, 10, 0));
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.listActions.mockReset();
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.remove();
  i18n.lang = 'fr';
  vi.useRealTimers();
});

describe('Today: open actions', () => {
  it('shows the overdue actions first, even the last of more than five', async () => {
    await show([action(1, null), action(2, '2099-06-01'), action(3, null), action(4, null), action(5, null), action(6, null), action(7, '2026-11-02')]);

    expect(ids()).toEqual([7, 1, 2, 3, 4]);
  });

  it('keeps the order received among the overdue actions, and among the others', async () => {
    await show([action(1, '2099-06-01'), action(2, '2026-11-20'), action(3, null), action(4, '2026-11-02')]);

    expect(ids()).toEqual([2, 4, 1, 3]);
  });

  it('does not treat an action due today as overdue', async () => {
    await show([action(1, null), action(2, TODAY), action(3, '2026-11-25')]);

    expect(ids()).toEqual([3, 1, 2]);
    expect(marks()).toEqual(['En retard :', null, null]);
  });

  it('neither moves nor marks an action without a due date', async () => {
    await show([action(1, null), action(2, '2099-06-01')]);

    expect(ids()).toEqual([1, 2]);
    expect(marks()).toEqual([null, null]);
    expect(rows()[0].querySelector('.due')).toBeNull();
  });

  it('marks an overdue date as the other screens do, with an icon and words', async () => {
    await show([action(1, '2026-11-02')]);

    const chip = rows()[0].querySelector('.due.late');
    expect(chip?.querySelector('.sr-only')?.textContent).toBe('En retard :');
    expect(chip?.querySelector('svg.icon')).not.toBeNull();
  });

  it('reads the mark in English in the English interface', async () => {
    i18n.lang = 'en';
    await show([action(1, '2026-11-02')]);

    expect(marks()).toEqual(['Overdue:']);
  });
});
