import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Meeting, MeetingSummary, Upcoming, UpcomingEvent } from '../types';
import { router } from '../router.svelte';
import { projects } from '../projects.svelte';
import { toasts } from '../ui.svelte';
import { closeContextMenu, contextMenu } from '../contextMenu.svelte';
import Meetings from '../../routes/Meetings.svelte';

const mocks = vi.hoisted(() => ({ listMeetings: vi.fn(), upcoming: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  // Every other call answers nothing: the list only needs `listMeetings` and `upcoming`.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onResync: () => () => {},
  onEvent: () => () => {},
}));

const HOUR = 3_600_000;
const at = (offsetMs: number) => new Date(Date.now() + offsetMs).toISOString();

function planned(id: string, title: string, startedAt: string): Meeting {
  return {
    id, title, title_source: 'user', started_at: startedAt, ended_at: null, status: 'planned',
    confidential: false, agent_provider: null, correlation: 'off', call_app: null,
  } as Meeting;
}
function event(id: string, title: string, start: string, guests = 0): UpcomingEvent {
  return {
    id, title, start, end: start, all_day: false, location: null, url: null, notes: null, calendar: 'Travail',
    attendees: Array.from({ length: guests }, (_, i) => ({ name: `Invité ${i}`, email: null, status: 'accepted', organizer: false, me: false })),
    meeting_id: null,
  } as UpcomingEvent;
}
const held: MeetingSummary = {
  id: 'held', title: 'Revue des maquettes', title_source: 'user', started_at: at(-26 * HOUR), ended_at: at(-25 * HOUR), status: 'done',
  confidential: false, agent_provider: null, correlation: 'off', call_app: null, project_id: null,
  correlated: false, open_actions: 0, segment_count: 0, snippet: null,
};

let upcoming: Upcoming;
let target: HTMLElement;
let component: ReturnType<typeof mount> | null = null;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
async function show() {
  component = mount(Meetings, { target });
  await settle();
}
async function remount() {
  if (component) await unmount(component);
  component = null;
  await show();
}

const section = () => target.querySelector<HTMLElement>('.upcoming');
const rows = () => [...target.querySelectorAll('.upcoming .mitem .title')].map((e) => e.textContent?.trim());
const button = (name: string) => [...target.querySelectorAll<HTMLButtonElement>('.upcoming button')].find((b) => b.textContent?.trim() === name);
const toggle = () => target.querySelector<HTMLButtonElement>('.upcoming button[aria-expanded]')!;

beforeEach(() => {
  localStorage.clear();
  target = document.createElement('div');
  document.body.appendChild(target);
  location.hash = '#/meetings';
  router.route = { path: '/meetings', parts: ['meetings'], query: {} };
  toasts.list = [];
  projects.list = [];
  projects.loaded = true;
  mocks.listMeetings.mockReset();
  mocks.listMeetings.mockImplementation(async () => [held]);
  mocks.upcoming.mockReset();
  // Two planned meetings and three calendar events, given out of order on purpose.
  upcoming = {
    planned: [planned('p2', 'Atelier Hirondelle', at(5 * HOUR)), planned('p1', 'Daily Cygne', at(1 * HOUR))],
    with_notes: ['p1'],
    events: [
      event('e3', 'Point client Brindille', at(30 * HOUR)),
      event('e1', 'Revue Nova', at(3 * HOUR), 2),
      event('e2', 'Rétro Moineau', at(26 * HOUR)),
    ],
    calendar: 'granted',
  };
  mocks.upcoming.mockImplementation(async () => upcoming);
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('« À venir », compact', () => {
  it('shows the first three by start time, planned meetings and calendar events mixed', async () => {
    await show();

    expect(rows()).toEqual(['Daily Cygne', 'Revue Nova', 'Atelier Hirondelle']);
    expect(section()?.querySelector('.label')?.textContent).toContain('À venir · 5');
    // A planned meeting stays a link with its « Prévue » pill, an event keeps « Préparer ».
    const first = section()!.querySelector<HTMLAnchorElement>('a.mitem.planned')!;
    expect(first.getAttribute('href')).toContain('/meetings/p1');
    expect(first.textContent).toContain('Prévue');
    expect(section()!.querySelector('.mitem.event button')?.textContent?.trim()).toBe('Préparer');
    expect(button('Voir les 2 autres')).toBeTruthy();
    expect(section()?.getAttribute('aria-label')).toBe('À venir');
  });

  it('right-click on a planned meeting offers its actions, without « Sélectionner »', async () => {
    await show();
    const e = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 20, clientY: 20 });
    section()!.querySelector('a.mitem.planned')!.dispatchEvent(e);
    expect(e.defaultPrevented).toBe(true);
    expect(contextMenu.current?.label).toContain('Daily Cygne');
    expect(contextMenu.current?.items.map((i) => i.label)).toEqual([
      'Ouvrir', 'Renommer…', 'Changer de projet…', 'Étiquettes…', 'Marquer confidentielle', 'Supprimer…',
    ]);
    closeContextMenu();
  });

  it('expands to every item, then back to three', async () => {
    await show();

    button('Voir les 2 autres')!.click();
    await settle();
    expect(rows()).toEqual(['Daily Cygne', 'Revue Nova', 'Atelier Hirondelle', 'Rétro Moineau', 'Point client Brindille']);
    expect(button('Voir les 2 autres')).toBeUndefined();

    button('Afficher moins')!.click();
    await settle();
    expect(rows()).toHaveLength(3);
    expect(button('Voir les 2 autres')).toBeTruthy();
  });

  it('says « Voir l’autre » when only one is hidden', async () => {
    upcoming.events.pop();
    await show();

    expect(rows()).toHaveLength(3);
    expect(button('Voir l’autre')).toBeTruthy();
  });

  it('has no « Voir » button with three items or fewer', async () => {
    upcoming.events = [event('e1', 'Revue Nova', at(3 * HOUR))];
    await show();

    expect(rows()).toEqual(['Daily Cygne', 'Revue Nova', 'Atelier Hirondelle']);
    expect([...target.querySelectorAll('.upcoming button')].some((b) => b.textContent?.includes('Voir'))).toBe(false);
  });

  it('collapses to its header from the toggle, and remembers it', async () => {
    await show();
    expect(toggle().getAttribute('aria-expanded')).toBe('true');

    toggle().click();
    await settle();
    expect(toggle().getAttribute('aria-expanded')).toBe('false');
    expect(rows()).toEqual([]);
    expect(button('Voir les 2 autres')).toBeUndefined();
    // « Prévoir » stays reachable while collapsed.
    expect(button('Prévoir')).toBeTruthy();

    await remount();
    expect(toggle().getAttribute('aria-expanded')).toBe('false');
    expect(rows()).toEqual([]);

    toggle().click();
    await settle();
    expect(rows()).toHaveLength(3);
    await remount();
    expect(rows()).toHaveLength(3);
  });

  it('does not remember « Voir les autres »', async () => {
    await show();
    button('Voir les 2 autres')!.click();
    await settle();
    expect(rows()).toHaveLength(5);

    await remount();
    expect(rows()).toHaveLength(3);
  });

  it('keeps the empty message', async () => {
    upcoming = { planned: [], with_notes: [], events: [], calendar: 'granted' };
    await show();

    expect(section()?.textContent).toContain('Aucune réunion à venir.');
    expect(rows()).toEqual([]);
  });

  it('says which planned meetings have notes (#1173)', async () => {
    await show();
    const row = (title: string) => [...target.querySelectorAll('.upcoming .mitem')].find((e) => e.textContent?.includes(title));
    expect(row('Daily Cygne')?.textContent).toContain('Notes');
    toggle();
    expect(row('Atelier Hirondelle')?.textContent ?? '').not.toContain('Notes');
  });
});
