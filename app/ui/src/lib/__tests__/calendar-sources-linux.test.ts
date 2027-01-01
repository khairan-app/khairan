import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { CalendarSource } from '../types';
import CalendarSources from '../components/CalendarSources.svelte';

// Linux: what the user wrote by hand in `calendars.txt` is shown as such, and is not Settings' to remove.

const answers = vi.hoisted(() => ({ list: [] as unknown[], left: [] as unknown[] }));
vi.mock('../platform', async (original) => ({ ...(await original<typeof import('../platform')>()), isWindows: false, isLinux: true, isMac: false, platform: 'linux' }));
vi.mock('../api', () => ({
  isTauri: true,
  api: new Proxy({}, {
    get: (_, k) => async () => {
      if (k === 'removeCalendarSource') answers.list = answers.left;
      return k === 'listCalendarSources' || k === 'removeCalendarSource' ? structuredClone(answers.list) : null;
    },
  }),
  onEvent: () => () => {},
}));
vi.mock('../ui.svelte', async (original) => ({ ...(await original<typeof import('../ui.svelte')>()), confirmDialog: async () => true }));

const source = (given: Partial<CalendarSource>): CalendarSource => ({ id: given.label ?? 'x', kind: 'address', label: null, name: null, state: 'ok', by_hand: true, ...given });
let component: ReturnType<typeof mount> | undefined;
let target: HTMLElement;

async function show(list: CalendarSource[]) {
  answers.list = list;
  target = document.createElement('div');
  document.body.appendChild(target);
  component = mount(CalendarSources, { target });
  await vi.waitFor(() => {
    flushSync();
    expect(target.querySelectorAll('.list li').length).toBe(list.length);
  });
  return [...target.querySelectorAll('.list li')].map((li) => ({
    text: (li.textContent ?? '').replace(/\s+/g, ' '),
    removable: !!li.querySelector('button'),
  }));
}

afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  target.remove();
});

describe('the calendars in the settings on Linux', () => {
  it('shows a line written by hand as such, and removes only what was added here', async () => {
    const rows = await show([
      source({ label: 'calendar.example.org' }),
      source({ id: 'nameless', kind: 'file', state: 'unreadable' }),
      source({ id: 'http', kind: 'refused', label: 'agenda.example.org', state: 'refused' }),
      source({ label: 'choir.ics', kind: 'file', by_hand: false }),
    ]);
    expect(rows.map((r) => [r.text.includes('Écrit à la main'), r.removable])).toEqual([[true, false], [true, false], [true, false], [false, true]]);
    expect(rows[1].text).toContain('Ligne écrite à la main dans calendars.txt');
    expect(target.textContent).toContain('votre fichier calendars.txt');
    expect(target.textContent).toContain('GNOME');
  });

  it('says that the list written by hand cannot be read, and still shows the others', async () => {
    const rows = await show([source({ id: 'calendars.txt', kind: 'list', label: 'calendars.txt', state: 'unreadable' }), source({ label: 'choir.ics', kind: 'file', by_hand: false })]);
    expect(rows[0].text).toContain('UTF-8');
    expect(rows.map((r) => r.removable)).toEqual([false, true]);
  });

  it('says why a calendar that is written by hand too is still there once removed', async () => {
    const WHY = 'Retiré des Réglages. Il reste dans cette liste, car il est aussi écrit dans votre fichier calendars.txt.';
    const choir = source({ id: 'choir', label: 'choir.ics', kind: 'file', by_hand: false });
    const team = source({ id: 'team', label: 'calendar.example.org', by_hand: false });
    await show([team, choir]);
    const said = () => target.querySelector('[role="status"]')?.textContent;
    const remove = async (left: CalendarSource[]) => {
      answers.left = left;
      target.querySelector<HTMLButtonElement>('.list li button')!.click();
      await vi.waitFor(() => {
        flushSync();
        expect(said()).not.toBe('');
        expect(target.querySelectorAll('.list li button').length).toBe(left.filter((s) => !s.by_hand).length);
      });
    };

    await remove([{ ...team, by_hand: true }, choir]);
    const rows = [...target.querySelectorAll('.list li')].map((li) => li.textContent ?? '');
    expect(rows.map((r) => [r.includes('Écrit à la main'), r.includes(WHY)])).toEqual([[true, true], [false, false]]);
    expect(said()).toBe(WHY);

    // One that Settings alone had: nothing to explain, and what was said of the other is over.
    await remove([{ ...team, by_hand: true }]);
    expect(said()).toBe('Calendrier retiré.');
    expect(target.querySelector('.list')?.textContent).not.toContain(WHY);
  });
});
