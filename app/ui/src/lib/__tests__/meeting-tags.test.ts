// Meeting tags (#1034): the helpers, the tag editor with its suggestions, a meeting's tags saved
// at once, the tag filter of the Meetings list and of the search, and tagging a selection.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingFilter, MeetingSummary } from '../types';
import { router } from '../router.svelte';
import { projects } from '../projects.svelte';
import { toasts } from '../ui.svelte';
import { cleanTag, matchingTags, sortTags } from '../tags';
import TagInput from '../components/TagInput.svelte';
import MeetingTags from '../components/MeetingTags.svelte';
import BulkTagDialog from '../components/BulkTagDialog.svelte';
import { meetingDialogs } from '../meetingActions.svelte';
import Meetings from '../../routes/Meetings.svelte';
import Search from '../../routes/Search.svelte';

const mocks = vi.hoisted(() => ({
  listMeetings: vi.fn(),
  listTags: vi.fn(),
  setMeetingTags: vi.fn(),
  tagMeetings: vi.fn(),
  search: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  fileBase64: async () => '',
  // Every other call answers nothing: these screens only need the ones above.
  api: new Proxy(
    {},
    { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => (k === 'suggestProjects' ? [] : null)) },
  ),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const summary = (id: string, title: string, tags?: string[]): MeetingSummary => ({
  id, title, title_source: 'user', started_at: '2026-11-24T10:00:00+01:00', ended_at: '2026-11-24T10:45:00+01:00', status: 'done',
  confidential: false, agent_provider: null, correlation: 'off', call_app: null, project_id: null,
  correlated: false, open_actions: 0, segment_count: 0, snippet: null, tags,
});
const MEETINGS = [
  summary('synthetic-a', 'Revue Nova', ['Recrutement']),
  summary('synthetic-b', 'Point Cygne', ['recrutement', 'à relire']),
  summary('synthetic-c', 'Atelier Cygne'),
];
// In the core's order (reading order, case and accents aside).
const KNOWN = [
  { tag: 'à relire', meetings: 1 },
  { tag: 'Budget', meetings: 1 },
  { tag: 'Recrutement', meetings: 2 },
];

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

const input = (label: string) => target.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
const options = () => [...target.querySelectorAll<HTMLElement>('[role="option"]')].map((o) => o.textContent?.trim());
const chips = (label: string) =>
  [...target.querySelectorAll<HTMLElement>(`[role="group"][aria-label="${label}"] .tag`)].map((c) => c.firstChild?.textContent?.trim());
const button = (text: string, root: ParentNode = target) => [...root.querySelectorAll('button')].find((b) => b.textContent?.trim() === text);
function type(field: HTMLInputElement, text: string) {
  field.focus();
  field.value = text;
  field.dispatchEvent(new Event('input', { bubbles: true }));
}
const key = (field: HTMLElement, k: string) => field.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
function choose(select: HTMLSelectElement, value: string) {
  select.value = value;
  select.dispatchEvent(new Event('change', { bubbles: true }));
}

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  for (const m of Object.values(mocks)) m.mockReset();
  mocks.listTags.mockResolvedValue(KNOWN);
  mocks.listMeetings.mockImplementation(async (f: MeetingFilter) =>
    MEETINGS.filter((m) => !f.tag || m.tags?.some((x) => x.toLowerCase() === f.tag!.toLowerCase())).map((m) => ({ ...m })),
  );
  mocks.search.mockResolvedValue([]);
  toasts.list = [];
  projects.list = [];
  projects.loaded = true;
});

afterEach(async () => {
  for (const c of components) await unmount(c);
  components = [];
  meetingDialogs.tagging = null;
  target.remove();
});

describe('tag helpers', () => {
  it('cleans a typed tag as the core does', () => {
    expect(cleanTag('  ##Recrutement  ')).toBe('Recrutement');
    expect(cleanTag('à\n  relire')).toBe('à relire');
    expect(cleanTag(' # ')).toBeNull();
  });

  it('sorts case and accents aside, and suggests what starts with the draft first', () => {
    expect(sortTags(['budget', 'Zéro', 'à relire', 'Atelier'])).toEqual(['à relire', 'Atelier', 'budget', 'Zéro']);
    const known = ['Budget', 'Recrutement', 'pré-recrutement', 'Relire'];
    expect(matchingTags(known, 'rec', [])).toEqual(['Recrutement', 'pré-recrutement']);
    // A tag already on the meeting is never offered again, whatever its case.
    expect(matchingTags(known, 'rec', ['recrutement'])).toEqual(['pré-recrutement']);
    expect(matchingTags(known, '', [], 2)).toEqual(['Budget', 'pré-recrutement']);
  });
});

describe('the tag editor', () => {
  it('offers the known tags while typing and takes one with the arrow keys', async () => {
    components.push(mount(TagInput, { target, props: { values: ['Budget'], label: 'Étiquettes', suggestions: ['Budget', 'Recrutement', 'Relire'] } }));
    await settle();
    const field = input('Étiquettes : ajouter');
    expect(field.getAttribute('role')).toBe('combobox');
    type(field, 're');
    await settle();
    expect(field.getAttribute('aria-expanded')).toBe('true');
    expect(options()).toEqual(['Recrutement', 'Relire']);

    key(field, 'ArrowDown');
    key(field, 'ArrowDown');
    await settle();
    expect(field.getAttribute('aria-activedescendant')).toMatch(/-1$/);
    key(field, 'Enter');
    await settle();
    expect(chips('Étiquettes')).toEqual(['Budget', 'Relire']);
    expect(field.value).toBe('');

    // Another spelling of a tag already there is not added twice.
    type(field, 'budget');
    key(field, 'Enter');
    await settle();
    expect(chips('Étiquettes')).toEqual(['Budget', 'Relire']);
  });

  it('closes the suggestions on Escape without letting the key go further', async () => {
    const outside = vi.fn();
    window.addEventListener('keydown', outside);
    components.push(mount(TagInput, { target, props: { values: [], label: 'Étiquettes', suggestions: ['Recrutement'] } }));
    await settle();
    const field = input('Étiquettes : ajouter');
    type(field, 'rec');
    await settle();
    expect(options()).toEqual(['Recrutement']);
    key(field, 'Escape');
    await settle();
    expect(field.getAttribute('aria-expanded')).toBe('false');
    expect(outside).not.toHaveBeenCalled();
    window.removeEventListener('keydown', outside);
  });
});

describe('a meeting page', () => {
  it('saves each change of the tags at once, with the spelling the core keeps', async () => {
    mocks.setMeetingTags.mockImplementation(async (_id: string, tags: string[]) => tags.map((x) => (x === 'recrutement' ? 'Recrutement' : x)));
    components.push(mount(MeetingTags, { target, props: { meetingId: 'synthetic-c', tags: [] } }));
    await settle();
    const field = input('Étiquettes de la réunion : ajouter');
    expect(field.placeholder).toBe('Ajouter une étiquette…');
    type(field, 'recrutement');
    key(field, 'Enter');
    await settle();
    expect(mocks.setMeetingTags).toHaveBeenCalledWith('synthetic-c', ['recrutement']);
    expect(chips('Étiquettes de la réunion')).toEqual(['Recrutement']);

    target.querySelector<HTMLButtonElement>('button[aria-label="Retirer Recrutement"]')!.click();
    await settle();
    expect(mocks.setMeetingTags).toHaveBeenLastCalledWith('synthetic-c', []);
    expect(chips('Étiquettes de la réunion')).toEqual([]);
  });

  it('puts the tags back and says why when the core refuses them', async () => {
    mocks.setMeetingTags.mockRejectedValue('étiquette trop longue (plus de 40 caractères)');
    components.push(mount(MeetingTags, { target, props: { meetingId: 'synthetic-a', tags: ['Recrutement'] } }));
    await settle();
    const field = input('Étiquettes de la réunion : ajouter');
    type(field, 'Budget');
    key(field, 'Enter');
    await settle();
    expect(chips('Étiquettes de la réunion')).toEqual(['Recrutement']);
    expect(toasts.list.map((x) => x.text).join(' ')).toContain('trop longue');
  });
});

describe('the Meetings list', () => {
  beforeEach(() => {
    location.hash = '#/meetings';
    router.route = { path: '/meetings', parts: ['meetings'], query: {} };
  });

  it('shows each meeting’s tags and filters the list by one', async () => {
    components.push(mount(Meetings, { target }));
    await settle();
    expect(target.textContent).toContain('à relire');
    button('Filtres')!.click();
    await settle();
    const select = target.querySelector<HTMLSelectElement>('#mfilters select[aria-label="Étiquette"]')!;
    expect([...select.options].map((o) => o.textContent?.trim())).toEqual(['Toutes', 'à relire (1)', 'Budget (1)', 'Recrutement (2)']);
    choose(select, 'Recrutement');
    await settle(50);
    expect(mocks.listMeetings).toHaveBeenLastCalledWith(expect.objectContaining({ tag: 'Recrutement' }));
    expect(target.textContent).not.toContain('Atelier Cygne');
    expect(button('Filtres · 1')).toBeTruthy();
  });

  it('adds a tag to every selected meeting', async () => {
    mocks.tagMeetings.mockResolvedValue(2);
    components.push(mount(Meetings, { target }));
    // The window is the shell's: it also opens from « Récents ».
    components.push(mount(BulkTagDialog, { target, props: { get request() { return meetingDialogs.tagging; }, set request(r) { meetingDialogs.tagging = r; } } }));
    await settle();
    input('Sélectionner « Revue Nova »').click();
    input('Sélectionner « Atelier Cygne »').click();
    await settle();
    target.querySelector<HTMLButtonElement>('[role="toolbar"] button[aria-label="Étiquettes…"]')!.click();
    await settle();
    const d = target.querySelector<HTMLDialogElement>('dialog[aria-labelledby="bulk-tags-title"]')!;
    expect(d.open).toBe(true);
    expect(d.textContent).toContain('Étiquettes de 2 réunions');
    // The tags already on them, once each whatever their spelling.
    expect(chips('Étiquettes des réunions sélectionnées')).toEqual(['Recrutement']);

    type(input('Étiquettes des réunions sélectionnées : ajouter'), 'Budget');
    key(input('Étiquettes des réunions sélectionnées : ajouter'), 'Enter');
    await settle();
    expect(mocks.tagMeetings).toHaveBeenCalledTimes(1);
    const [ids, add, remove] = mocks.tagMeetings.mock.calls[0];
    expect([...ids].sort()).toEqual(['synthetic-a', 'synthetic-c']);
    expect(add).toEqual(['Budget']);
    expect(remove).toEqual([]);
    expect(toasts.list.map((x) => x.text)).toContain('Étiquette « Budget » ajoutée à 2 réunions.');

    target.querySelector<HTMLButtonElement>('button[aria-label="Retirer Recrutement"]')!.click();
    await settle();
    expect(mocks.tagMeetings).toHaveBeenLastCalledWith(expect.anything(), [], ['Recrutement']);
  });
});

describe('the tags window of the shell', () => {
  it('suggests the tags that exist when it opens, not when the app started', async () => {
    mocks.listTags.mockResolvedValue([]);
    components.push(mount(BulkTagDialog, { target, props: { get request() { return meetingDialogs.tagging; }, set request(r) { meetingDialogs.tagging = r; } } }));
    await settle();
    mocks.listTags.mockResolvedValue([{ tag: 'Budget', meetings: 1, memos: 0 }]);
    meetingDialogs.tagging = { ids: ['synthetic-a'], tags: [] };
    await settle();
    type(input('Étiquettes des réunions sélectionnées : ajouter'), 'bud');
    await settle();
    expect(options()).toEqual(['Budget']);
  });
});

describe('the search', () => {
  it('keeps the search to the meetings carrying a tag', async () => {
    location.hash = '#/search?q=Nova';
    router.route = { path: '/search', parts: ['search'], query: { q: 'Nova' } };
    components.push(mount(Search, { target }));
    await settle();
    expect(mocks.search).toHaveBeenLastCalledWith('Nova', undefined, undefined);
    const select = target.querySelector<HTMLSelectElement>('select[aria-label="Étiquette"]')!;
    expect(select.options[0].textContent?.trim()).toBe('Toutes les étiquettes');
    choose(select, 'à relire');
    await settle();
    expect(mocks.search).toHaveBeenLastCalledWith('Nova', undefined, 'à relire');
    expect(router.route.query.tag).toBe('à relire');
  });
});
