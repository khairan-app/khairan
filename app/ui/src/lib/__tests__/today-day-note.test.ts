import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DayNote, MemoPage, MemoSummary, MemosChanged } from '../types';
import { router } from '../router.svelte';
import { toasts } from '../ui.svelte';
import { homeDraft } from '../homeDraft.svelte';
import { isoDate } from '../format';
import Today from '../../routes/Today.svelte';

// The note of the day on the home screen (#1178): what the field does with each choice, the card,
// and when the card is read again.

const mocks = vi.hoisted(() => ({
  listMeetings: vi.fn(),
  listMemoSummaries: vi.fn(),
  listActions: vi.fn(),
  upcoming: vi.fn(),
  getDayNote: vi.fn(),
  addDayNoteLine: vi.fn(),
  createMemo: vi.fn(),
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

const memo = (id: number, more: Partial<MemoSummary> = {}): MemoSummary => {
  const at = new Date().toISOString();
  return {
    id, title: `Note Cygne ${id}`, first_line: '', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [],
    created_at: at, updated_at: at, revision: 1, ...more,
  };
};
const note = (more: Partial<DayNote> = {}): DayNote => ({
  id: 7, day: isoDate(new Date()), confidential: false, lines: [{ time: '09:10', text: 'Relire le plan Hublot' }], line_count: 1, ...more,
});
const page = (memos: MemoSummary[]): MemoPage => ({ memos, next: null, total: memos.length });
const changed = (m: MemoSummary | null, more: Partial<MemosChanged> = {}): MemosChanged => ({
  id: m?.id ?? null, change: 'body', memo: m, write_id: null, links_changed: false, ...more,
});

let memos: MemoSummary[];
let dayNote: DayNote | null;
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
/** Past the delay before the card is read again. */
async function emit(ev: MemosChanged) {
  for (const f of mocks.handlers.get('steno://memos') ?? []) f(ev);
  await new Promise((r) => setTimeout(r, 350));
  await settle();
}

const field = () => target.querySelector<HTMLInputElement>('input.capture')!;
const radio = (name: string) => [...target.querySelectorAll<HTMLButtonElement>('[role="radio"]')].find((b) => b.textContent?.trim() === name)!;
const card = () => target.querySelector<HTMLAnchorElement>('a[data-day-note]');
const hint = () => target.querySelector('#capture-hint')!.textContent!.replace(/\s+/g, ' ').trim();
const status = () => target.querySelector('p[role="status"]')!.textContent;
async function type(text: string) {
  field().value = text;
  field().dispatchEvent(new Event('input', { bubbles: true }));
  await settle();
}
async function enter(text: string) {
  await type(text);
  field().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
  await settle();
}

beforeEach(() => {
  localStorage.clear();
  homeDraft.text = '';
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers.clear();
  memos = [];
  dayNote = null;
  for (const [k, m] of Object.entries(mocks)) if (k !== 'handlers') (m as ReturnType<typeof vi.fn>).mockReset();
  mocks.listMeetings.mockResolvedValue([]);
  mocks.listMemoSummaries.mockImplementation(async () => page(memos));
  mocks.listActions.mockResolvedValue([]);
  mocks.upcoming.mockResolvedValue({ planned: [], with_notes: [], events: [], calendar: 'granted' });
  mocks.getDayNote.mockImplementation(async () => dayNote);
  mocks.addDayNoteLine.mockImplementation(async (text: string) => (dayNote = note({ lines: [{ time: '09:10', text }] })));
  toasts.list.length = 0;
  router.route = { path: '/today', parts: ['today'], query: {} };
  location.hash = '#/today';
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.remove();
  vi.useRealTimers();
});

describe('Today: the field', () => {
  it('fills the note of the day at first, and says so under the field', async () => {
    await show();

    expect(radio('Note du jour').getAttribute('aria-checked')).toBe('true');
    expect(field().getAttribute('aria-label')).toBe('Ajouter à la note du jour…');
    expect(hint()).toMatch(/^Entrée ajoute une ligne, avec l’heure, à la note du \p{L}+ \d/u);
    expect(mocks.addDayNoteLine).not.toHaveBeenCalled();
  });

  it('keeps the last choice on this computer', async () => {
    await show();
    radio('Nouvelle note').click();
    await settle();
    expect(field().getAttribute('aria-label')).toBe('Écrire une nouvelle note…');
    expect(hint()).toBe('Entrée crée une note séparée et l’ouvre.');

    await unmount(component!);
    await show();
    expect(radio('Nouvelle note').getAttribute('aria-checked')).toBe('true');
  });

  it('adds the line, empties, keeps the focus, stays, and shows it', async () => {
    await show();
    field().focus();
    await enter('  Relire le plan Hublot ');

    expect(mocks.addDayNoteLine).toHaveBeenCalledWith('Relire le plan Hublot', expect.any(Number));
    expect(field().value).toBe('');
    expect(document.activeElement).toBe(field());
    expect(location.hash).toBe('#/today');
    expect(card()?.textContent).toContain('Relire le plan Hublot');
    expect(card()?.getAttribute('href')).toBe('#/notes/7');
    expect(status()).toBe('Ligne ajoutée à la note du jour.');
    expect(mocks.createMemo).not.toHaveBeenCalled();
    expect(localStorage.getItem('steno.home-draft')).toBeNull();
  });

  it('does nothing on Enter in an empty field', async () => {
    await show();
    await enter('   ');

    expect(mocks.addDayNoteLine).not.toHaveBeenCalled();
    expect(mocks.createMemo).not.toHaveBeenCalled();
    expect(location.hash).toBe('#/today');
  });

  it('keeps a refused text in the field, before what was typed since', async () => {
    let refuse!: (e: unknown) => void;
    mocks.addDayNoteLine.mockImplementation(() => new Promise((_, no) => (refuse = no)));
    await show();
    await enter('Trop long');
    await type('suite');
    refuse('La note du jour est pleine (1 Mio au plus).');
    await settle();

    expect(field().value).toBe('Trop long suite');
    expect(toasts.list.map((x) => x.text)).toEqual(['La note du jour est pleine (1 Mio au plus).']);
    expect(status()).toBe('');
  });

  it('sends a second line only once the first has arrived', async () => {
    const answers: (() => void)[] = [];
    mocks.addDayNoteLine.mockImplementation((text: string) => new Promise((ok) => answers.push(() => ok(note({ lines: [{ time: '09:10', text }] })))));
    await show();
    await enter('Premier');
    await enter('Second');
    expect(mocks.addDayNoteLine.mock.calls.map((c) => c[0])).toEqual(['Premier']);

    answers[0]();
    await settle();
    expect(mocks.addDayNoteLine.mock.calls.map((c) => c[0])).toEqual(['Premier', 'Second']);
    answers[1]();
    await settle();
    expect(card()?.textContent).toContain('Second');
  });

  it('writes a note of its own with « Nouvelle note », as before', async () => {
    mocks.createMemo.mockResolvedValue({ id: 12 });
    await show();
    radio('Nouvelle note').click();
    await enter('Une idée');

    expect(mocks.createMemo).toHaveBeenCalledWith({ body: 'Une idée' });
    expect(mocks.addDayNoteLine).not.toHaveBeenCalled();
    expect(location.hash).toBe('#/notes/12?focus=end');
  });
});

describe('Today: the card of the note of the day', () => {
  it('is not there while the note does not exist', async () => {
    memos = [memo(1)];
    await show();

    expect(card()).toBeNull();
  });

  it('shows the note once: neither in the day’s notes nor in « Notes récentes »', async () => {
    memos = [memo(7, { title: 'Mardi 15 décembre 2026' }), memo(1)];
    dayNote = note({ line_count: 4 });
    await show();

    expect(card()?.textContent).toContain('4 lignes');
    expect(target.querySelectorAll('a[href="#/notes/7"]')).toHaveLength(1);
    expect(target.querySelector('section[aria-labelledby="rec-h"]')?.textContent).toContain('Note Cygne 1');
    expect(target.textContent).not.toContain('Mardi 15 décembre 2026');
  });

  it('shows no text for a confidential note', async () => {
    dayNote = note({ confidential: true, lines: [], line_count: 0 });
    await show();

    expect(card()?.textContent).toContain('Confidentielle');
    expect(card()?.textContent).not.toContain('ligne');
  });

  it('is read once, and not again for another note', async () => {
    memos = [memo(1)];
    dayNote = note();
    await show();
    await emit(changed(memo(1, { revision: 2 })));
    await emit(changed(null, { id: 1, change: 'deleted' }));

    expect(mocks.getDayNote).toHaveBeenCalledTimes(1);
  });

  it('is not read back for its own line', async () => {
    await show();
    await enter('Une ligne');
    await emit(changed(memo(7), { write_id: mocks.addDayNoteLine.mock.calls[0][1] }));

    expect(mocks.getDayNote).toHaveBeenCalledTimes(1);
  });

  it('follows its note, and several notes changed at once', async () => {
    dayNote = note();
    await show();
    dayNote = note({ lines: [{ time: '10:00', text: 'Changée ailleurs' }] });
    await emit(changed(memo(7, { revision: 2 })));
    expect(card()?.textContent).toContain('Changée ailleurs');

    dayNote = note({ confidential: true, lines: [], line_count: 0 });
    await emit(changed(null));
    expect(card()?.textContent).toContain('Confidentielle');
    expect(card()?.textContent).not.toContain('Changée ailleurs');
  });

  it('loses its text at once when its note becomes confidential', async () => {
    dayNote = note();
    await show();
    mocks.getDayNote.mockImplementation(() => new Promise(() => {}));
    for (const f of mocks.handlers.get('steno://memos') ?? []) f(changed(memo(7, { confidential: true })));
    flushSync();

    expect(card()?.textContent).not.toContain('Relire le plan Hublot');
    expect(card()?.textContent).toContain('Confidentielle');
  });

  it('appears for a note created elsewhere', async () => {
    await show();
    dayNote = note();
    await emit(changed(memo(7)));

    expect(card()?.textContent).toContain('Relire le plan Hublot');
  });

  it('follows the new day at midnight, as the text under the field', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout', 'setInterval', 'clearInterval'] });
    vi.setSystemTime(new Date(2026, 11, 15, 23, 59, 0));
    dayNote = note();
    component = mount(Today, { target });
    await vi.advanceTimersByTimeAsync(10);
    flushSync();
    expect(card()).not.toBeNull();
    expect(hint()).toContain('mardi 15 décembre');

    dayNote = null;
    await vi.advanceTimersByTimeAsync(61_000);
    flushSync();
    expect(card()).toBeNull();
    expect(hint()).toContain('mercredi 16 décembre');
  });
});
