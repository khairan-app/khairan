import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../i18n.svelte';
import type { CalendarSource } from '../types';
import CalendarSources from '../components/CalendarSources.svelte';

// What the settings say of each calendar, for every kind, with and without a name to show, written by hand or not. An address that
// was added in Settings may come without its computer's name: it is no line written by hand.

const world = vi.hoisted(() => ({ linux: false, list: [] as unknown[] }));
vi.mock('../platform', async (original) => ({
  ...(await original<typeof import('../platform')>()),
  isMac: false,
  get isLinux() { return world.linux; },
  get isWindows() { return !world.linux; },
}));
vi.mock('../api', () => ({
  isTauri: true,
  api: new Proxy({}, { get: (_, k) => async () => (k === 'listCalendarSources' ? structuredClone(world.list) : null) }),
  onEvent: () => () => {},
}));

let component: ReturnType<typeof mount> | undefined;
afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  document.body.innerHTML = '';
  setLang('fr');
});

const HAND = ['Ligne écrite à la main dans calendars.txt', 'Line written by hand in calendars.txt'];
const ADDRESS = ['Adresse https://', 'https:// address'];
const UNNAMED = ['Calendrier sans nom', 'Unnamed calendar'];
const REFUSED = ['Entrée refusée', 'Refused entry'];
const on = (host: string) => [`Adresse sur ${host}`, `Address on ${host}`];
const same = (name: string) => [name, name];

/** System, kind, label, written by hand; then the name and the line of its row, in French and in English. */
type Row = ['windows' | 'linux', string, string | null, boolean, string[], string[]];
const ROWS: Row[] = [
  ['windows', 'address', 'calendar.example.org', false, same('calendar.example.org'), on('calendar.example.org')],
  ['windows', 'address', null, false, UNNAMED, ADDRESS],
  ['windows', 'file', 'team.ics', false, same('team.ics'), ['Fichier team.ics', 'File team.ics']],
  ['windows', 'file', null, false, UNNAMED, ['Fichier .ics', '.ics file']],
  // Settings writes no refused entry: on Windows it is a line of the one list, which a hand may write too.
  ['windows', 'refused', 'calendar.example.org', false, same('calendar.example.org'), on('calendar.example.org')],
  ['windows', 'refused', null, false, REFUSED, HAND],
  ['linux', 'address', 'calendar.example.org', false, same('calendar.example.org'), on('calendar.example.org')],
  ['linux', 'address', null, false, UNNAMED, ADDRESS],
  ['linux', 'file', 'team.ics', false, same('team.ics'), ['Fichier team.ics', 'File team.ics']],
  ['linux', 'file', null, false, UNNAMED, ['Fichier .ics', '.ics file']],
  // In `calendars-added.txt`, which only Settings writes: changed from outside.
  ['linux', 'refused', 'calendar.example.org', false, same('calendar.example.org'), on('calendar.example.org')],
  ['linux', 'refused', null, false, REFUSED, ['Ligne non reconnue', 'Unrecognized line']],
  ['linux', 'address', 'calendar.example.org', true, same('calendar.example.org'), on('calendar.example.org')],
  ['linux', 'address', null, true, UNNAMED, ADDRESS],
  ['linux', 'file', 'team.ics', true, same('team.ics'), ['Fichier team.ics', 'File team.ics']],
  // A path from the current folder, or an address without its `https:`: nothing tells them apart.
  ['linux', 'file', null, true, UNNAMED, HAND],
  ['linux', 'refused', 'calendar.example.org', true, same('calendar.example.org'), on('calendar.example.org')],
  ['linux', 'refused', null, true, REFUSED, HAND],
  ['linux', 'list', 'calendars.txt', true, same('calendars.txt'), ['Votre liste écrite à la main', 'Your list written by hand']],
];

async function row(source: CalendarSource): Promise<HTMLElement> {
  world.list = [source];
  const target = document.createElement('div');
  document.body.appendChild(target);
  component = mount(CalendarSources, { target });
  return vi.waitFor(() => {
    flushSync();
    const li = target.querySelector<HTMLElement>('.list li');
    expect(li).not.toBeNull();
    return li!;
  });
}

describe.each([['fr', 0], ['en', 1]] as const)('a calendar in the settings, in %s', (lang, at) => {
  it.each(ROWS)('%s: %s, label %s, by hand %s', async (os, kind, label, by_hand, name, line) => {
    world.linux = os === 'linux';
    setLang(lang);
    const li = await row({ id: 'x', kind, label, name: null, state: kind === 'refused' ? 'refused' : 'ok', by_hand });
    expect(li.querySelector('strong')?.textContent).toBe(name[at]);
    expect(li.querySelector('.head + p')?.textContent).toBe(line[at]);
    // What a screen reader says of the button; none for what Khairan never changes.
    const remove = [`Retirer « ${name[at]} »`, `Remove “${name[at]}”`][at];
    expect(li.querySelector('button')?.getAttribute('aria-label') ?? null).toBe(by_hand ? null : remove);
    const badge = ['Écrit à la main', 'Written by hand'][at];
    expect([...li.querySelectorAll('.badge')].some((b) => b.textContent === badge)).toBe(by_hand && kind !== 'list');
  });

  it('keeps the line of an address without its computer’s name once the calendar says its own', async () => {
    setLang(lang);
    const li = await row({ id: 'x', kind: 'address', label: null, name: 'Chorale', state: 'ok', by_hand: false });
    expect(li.querySelector('strong')?.textContent).toBe('Chorale');
    expect(li.querySelector('.head + p')?.textContent).toBe(ADDRESS[at]);
    expect(li.querySelector('button')?.getAttribute('aria-label')).toBe(['Retirer « Chorale »', 'Remove “Chorale”'][at]);
  });
});
