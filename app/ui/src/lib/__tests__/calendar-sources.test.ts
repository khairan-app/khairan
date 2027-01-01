import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CalendarSource } from '../types';
import CalendarSources from '../components/CalendarSources.svelte';

// The program that reads the calendars may not have answered the first time: the list comes without any state.

const answers = vi.hoisted(() => ({ list: [] as CalendarSource[], asked: 0, broken: false }));
vi.mock('../api', () => ({
  isTauri: true,
  api: new Proxy({}, {
    get: (_, k) => async () => {
      if (k !== 'listCalendarSources') return null;
      answers.asked += 1;
      if (answers.broken) throw new Error('unreadable list');
      return structuredClone(answers.list);
    },
  }),
  onEvent: () => () => {},
}));

const team = (state: string | null): CalendarSource => ({ id: '0123456789abcdef', kind: 'address', label: 'calendar.example.org', name: null, state, by_hand: false });

let component: ReturnType<typeof mount> | undefined;
let target: HTMLElement;

beforeEach(() => {
  vi.useFakeTimers();
  answers.list = [team(null)];
  answers.asked = 0;
  answers.broken = false;
  target = document.createElement('div');
  document.body.appendChild(target);
});

afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  target.remove();
  vi.useRealTimers();
});

const later = async (ms: number) => {
  await vi.advanceTimersByTimeAsync(ms);
  flushSync();
};
const said = () => target.textContent ?? '';
const refresh = () => [...target.querySelectorAll('button')].find((b) => b.textContent === 'Rafraîchir');

describe('the calendars in the settings', () => {
  it('asks again about a calendar whose state is not known yet', async () => {
    component = mount(CalendarSources, { target });
    await later(0);
    answers.list = [team('ok')];
    await later(3000);
    expect(said()).toContain('Lu');
    expect(refresh()).toBeUndefined();
  });

  it('stops asking after a while, and offers to ask again', async () => {
    component = mount(CalendarSources, { target });
    await later(60_000);
    expect(answers.asked).toBe(11);
    answers.list = [team('ok')];
    refresh()!.click();
    await later(0);
    expect(said()).toContain('Lu');
    expect(refresh()).toBeUndefined();
  });

  it('does not say there is no calendar when the list cannot be read, and offers to read it again', async () => {
    answers.broken = true;
    component = mount(CalendarSources, { target });
    await later(0);
    expect(said()).not.toContain('Aucun calendrier ajouté.');
    answers.broken = false;
    answers.list = [team('ok')];
    refresh()!.click();
    await later(0);
    expect(said()).toContain('calendar.example.org');
    expect(refresh()).toBeUndefined();
  });
});
