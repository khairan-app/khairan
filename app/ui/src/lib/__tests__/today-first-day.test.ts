import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Action, MemoPage, MemoSummary, Upcoming } from '../types';
import { router } from '../router.svelte';
import { toasts } from '../ui.svelte';
import Today from '../../routes/Today.svelte';

// The first day (#1317): while Khairan holds no note and no meeting, the home screen says where to
// start. The open actions and the recent notes are only shown when they hold something.

const mocks = vi.hoisted(() => ({
  listMeetings: vi.fn(),
  listMemoSummaries: vi.fn(),
  listActions: vi.fn(),
  upcoming: vi.fn(),
  setActionStatus: vi.fn(),
  requestPermission: vi.fn(),
  openPermissionSettings: vi.fn(),
  startMeeting: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  fileBase64: async () => '',
  openExternal: () => {},
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = mocks.handlers.get(name) ?? new Set();
    set.add(f);
    mocks.handlers.set(name, set);
    return () => set.delete(f);
  },
  onResync: () => () => {},
}));

const at = new Date().toISOString();
const memo = (id: number): MemoSummary => ({
  id, title: `Note Cygne ${id}`, first_line: '', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [],
  created_at: at, updated_at: at, revision: 1,
});
const page = (memos: MemoSummary[]): MemoPage => ({ memos, next: null, total: memos.length });
const meeting = { id: 'm-synthetic', title: 'Revue Nova', status: 'planned', started_at: at, ended_at: null, confidential: false };
const action: Action = {
  id: 1, meeting_id: 'm-synthetic', owner: null, text: 'Relancer le fournisseur', due: null, status: 'open', meeting_title: 'Revue Nova',
};

/** What the core holds, changed by a test before an event or a reload. */
let meetings: unknown[];
let memos: MemoSummary[];
let actions: Action[];
let calendar: Upcoming['calendar'];

let target: HTMLElement;
let component: ReturnType<typeof mount> | undefined;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
async function show() {
  component = mount(Today, { target });
  await settle();
}
async function emit(name: string, payload: unknown = null) {
  for (const f of mocks.handlers.get(name) ?? []) f(payload);
  await settle();
}

const card = () => target.querySelector('section[aria-labelledby="start-h"]');
const button = (text: string) => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === text);
const capture = () => target.querySelector<HTMLInputElement>('input.capture')!;
const rail = (id: 'act-h' | 'rec-h') => target.querySelector(`section[aria-labelledby="${id}"]`);
const CALENDAR = 'Afficher les réunions de mon calendrier';

beforeEach(() => {
  localStorage.clear();
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers.clear();
  meetings = [];
  memos = [];
  actions = [];
  calendar = 'granted';
  for (const [k, m] of Object.entries(mocks)) if (k !== 'handlers') (m as ReturnType<typeof vi.fn>).mockReset();
  mocks.listMeetings.mockImplementation(async () => meetings);
  mocks.listMemoSummaries.mockImplementation(async () => page(memos));
  mocks.listActions.mockImplementation(async () => actions);
  mocks.upcoming.mockImplementation(async () => ({ planned: [], with_notes: [], events: [], calendar }));
  mocks.setActionStatus.mockResolvedValue(null);
  mocks.requestPermission.mockResolvedValue(null);
  mocks.openPermissionSettings.mockResolvedValue(null);
  toasts.list.length = 0;
  router.route = { path: '/today', parts: ['today'], query: {} };
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.remove();
  vi.useRealTimers();
});

describe('Today: the first day', () => {
  it('says where to start when there is no note and no meeting', async () => {
    await show();

    expect(card()?.querySelector('h2')?.textContent).toBe('Pour commencer');
    for (const name of ['Écrire une note', 'Écouter une réunion', 'Importer un enregistrement…', 'Importer une transcription…', 'Masquer']) {
      expect(button(name), name).toBeDefined();
    }
    // Any meeting at all, planned and old ones included.
    expect(mocks.listMeetings).toHaveBeenCalledWith({ limit: 1 });
  });

  it.each(['listMeetings', 'listMemoSummaries'] as const)('shows nothing while %s has not answered', async (read) => {
    mocks[read].mockImplementation(() => new Promise(() => {}));
    await show();

    expect(card()).toBeNull();
  });

  it.each(['listMeetings', 'listMemoSummaries', 'upcoming'] as const)('shows nothing when %s fails', async (read) => {
    mocks[read].mockRejectedValue(new Error('read failed'));
    await show();

    expect(card()).toBeNull();
  });

  it('shows nothing with one planned meeting, even one far from today', async () => {
    meetings = [meeting];
    await show();

    expect(card()).toBeNull();
  });

  it('shows nothing with one note', async () => {
    memos = [memo(1)];
    await show();

    expect(card()).toBeNull();
  });

  it('goes away with the first note, without a reload', async () => {
    await show();
    expect(card()).not.toBeNull();

    await emit('steno://memos', { id: 1, change: 'created', memo: memo(1), write_id: null, links_changed: false });

    expect(card()).toBeNull();
  });

  it('goes away with the first meeting, without a reload', async () => {
    await show();
    meetings = [meeting];

    await emit('steno://meetings');

    expect(card()).toBeNull();
  });

  it('is hidden on request, for good, and the focus goes to the capture field', async () => {
    await show();
    button('Masquer')!.focus();
    button('Masquer')!.click();
    await settle();

    expect(card()).toBeNull();
    expect(document.activeElement).toBe(capture());

    await unmount(component!);
    await show();
    expect(card()).toBeNull();
  });

  it('puts the cursor in the capture field to write a first note', async () => {
    await show();
    button('Écrire une note')!.click();
    await settle();

    expect(document.activeElement).toBe(capture());
  });

  it('opens « En direct » without starting to listen', async () => {
    await show();
    button('Écouter une réunion')!.click();
    await settle();

    expect(location.hash).toBe('#/live');
    expect(mocks.startMeeting).not.toHaveBeenCalled();
  });

  it.each(['granted', 'unavailable'] as const)('offers no calendar when access is %s', async (state) => {
    calendar = state;
    await show();

    expect(card()).not.toBeNull();
    expect(button(CALENDAR)).toBeUndefined();
  });

  it('asks for the calendar on the click only, then drops the entry once granted', async () => {
    vi.useFakeTimers();
    calendar = 'unknown';
    const advance = async (ms: number) => {
      await vi.advanceTimersByTimeAsync(ms);
      for (let i = 0; i < 6; i++) {
        await vi.advanceTimersByTimeAsync(0);
        flushSync();
      }
      await tick();
    };
    component = mount(Today, { target });
    await advance(0);
    expect(mocks.requestPermission).not.toHaveBeenCalled();

    button(CALENDAR)!.focus();
    button(CALENDAR)!.click();
    await advance(0);
    expect(mocks.requestPermission).toHaveBeenCalledWith('calendar');

    calendar = 'granted';
    await advance(1000);
    expect(button(CALENDAR)).toBeUndefined();
    expect(document.activeElement).toBe(button('Écrire une note'));
  });

  it('leads to the setting that adds a calendar when a Linux computer has none', async () => {
    calendar = 'none';
    await show();
    button(CALENDAR)!.click();
    await settle();

    expect(location.hash).toBe('#/settings?section=permissions&setting=calendars');
    expect(mocks.requestPermission).not.toHaveBeenCalled();
  });

  it('sends a refused calendar to the system settings', async () => {
    calendar = 'denied';
    await show();
    button('Autoriser l’accès au calendrier dans les Réglages Système')!.click();
    await settle();

    expect(mocks.openPermissionSettings).toHaveBeenCalledWith('calendar');
    expect(mocks.requestPermission).not.toHaveBeenCalled();
  });
});

describe('Today: the right column', () => {
  it('leaves out the open actions and the recent notes while they are empty', async () => {
    await show();

    expect(rail('act-h')).toBeNull();
    expect(rail('rec-h')).toBeNull();
    expect(target.querySelector('aside')).toBeNull();
  });

  it('shows each one once it holds something', async () => {
    meetings = [meeting];
    memos = [memo(1)];
    await show();
    expect(rail('rec-h')).not.toBeNull();
    expect(rail('act-h')).toBeNull();

    actions = [action];
    await emit('steno://report', { meeting_id: 'm-synthetic', version: 1 });
    expect(rail('act-h')).not.toBeNull();
  });

  it('keeps the focus on the screen when the last open action is ticked', async () => {
    meetings = [meeting];
    actions = [action];
    await show();
    const box = target.querySelector<HTMLInputElement>('input.tick')!;
    box.focus();
    actions = [];
    box.click();
    await settle();

    expect(rail('act-h')).toBeNull();
    expect(document.activeElement).toBe(capture());
    expect(toasts.list.at(-1)?.text).toBe('Action marquée comme faite. « Relancer le fournisseur »');
  });
});
