// A meeting with a summary shows it first, with « Mes notes » folded right below (#1252).
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
import type { MeetingDetail, Note } from '../types';
import { router } from '../router.svelte';
import { projects } from '../projects.svelte';
import { toasts } from '../ui.svelte';
import MeetingDetailView from '../../routes/MeetingDetail.svelte';

const mocks = vi.hoisted(() => ({
  getMeeting: vi.fn(),
  updateNote: vi.fn(),
  addNote: vi.fn(),
  deleteNote: vi.fn(),
  restoreNote: vi.fn(),
  resolveLinks: vi.fn(),
  findLinkTargets: vi.fn(),
  // What the summary section (on the same page) reads.
  getMeetingContext: async () => ({ meeting_id: 'm-450', text: '', template: null, files: [] }),
  getSettings: async () => ({}),
  getTranscript: async () => [],
  listReportTemplates: async () => [],
  getParticipants: async () => [],
  handlers: {} as Record<string, ((p: unknown) => void)[]>,
}));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: vi.fn(),
  // Every other call answers nothing: the Notes section only needs these.
  api: new Proxy(
    {},
    { get: (_, k: string) => (k in mocks && k !== 'handlers' ? mocks[k as 'getMeeting'] : async () => null) },
  ),
  onEvent: (name: string, fn: (p: unknown) => void) => {
    (mocks.handlers[name] ??= []).push(fn);
    return () => {
      mocks.handlers[name] = mocks.handlers[name].filter((f) => f !== fn);
    };
  },
  onResync: () => () => {},
}));

const ID = 'm-450';
/** The notes as the core has them: what `get_meeting` answers. */
let stored: Note[] = [];

const note = (id: number, text: string): Note => ({
  id,
  meeting_id: ID,
  ts: '2026-11-24T10:05:00+01:00',
  text,
  source: 'user',
  at_s: null,
  kind: 'text',
  private: false,
});
const REPORT = {
  version: 1,
  markdown: '## En bref\n- La démo est prête.\n',
  generated_at: '2026-11-24T10:40:00+01:00',
  provider: null,
  model: null,
  correlated: false,
  edited: false,
  correlation_stale: false,
} as unknown as NonNullable<MeetingDetail['report']>;
/** Whether the core has a summary for the meeting. */
let hasReport = false;
const detail = (): MeetingDetail => ({
  meeting: {
    id: ID,
    title: 'Revue du sprint Cygne',
    title_source: null,
    started_at: '2026-11-24T10:00:00+01:00',
    ended_at: '2026-11-24T10:30:00+01:00',
    status: 'done',
    confidential: false,
    agent_provider: null,
    correlation: 'off',
    call_app: null,
    project_id: null,
  },
  speakers: [],
  notes: stored.map((n) => ({ ...n })),
  requests: [],
  report: hasReport ? REPORT : null,
  report_versions: hasReport ? [{ version: 1, generated_at: REPORT.generated_at, correlated: false, edited: false }] : [],
  refs: [],
  decisions: [],
  actions: [],
  drafts: [],
});

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

/** What another part of the app does: something changed, every open meeting reloads. */
async function emit(name: string, payload: unknown = null) {
  for (const fn of mocks.handlers[name] ?? []) fn(payload);
  await settle();
}

function editorView(): EditorView {
  const el = target.querySelector<HTMLElement>('#notes .cm-editor');
  if (!el) throw new Error('no #notes .cm-editor');
  const v = EditorView.findFromDOM(el);
  if (!v) throw new Error('no EditorView');
  return v;
}

const lineText = (n: number) => editorView().state.doc.line(n).text;
const allLines = () => editorView().state.doc.toString().split('\n');

function replaceLine(lineNumber: number, text: string) {
  const v = editorView();
  const l = v.state.doc.line(lineNumber);
  v.dispatch({ changes: { from: l.from, to: l.to, insert: text }, selection: { anchor: l.from + text.length } });
  flushSync();
}

function blurEditor() {
  editorView().contentDOM.dispatchEvent(new FocusEvent('blur'));
  flushSync();
}

beforeEach(async () => {
  target = document.createElement('div');
  document.body.appendChild(target);
  router.route = { path: `/meetings/${ID}`, parts: ['meetings', ID], query: {} };
  hasReport = false;
  location.hash = `#/meetings/${ID}`;
  mocks.handlers = {};
  stored = [note(1, 'Relancer Iris sur le devis'), note(2, 'Prévoir la démo de jeudi')];
  mocks.getMeeting.mockReset().mockImplementation(async () => detail());
  mocks.updateNote.mockReset().mockImplementation(async (id: number, text: string) => {
    const n = stored.find((x) => x.id === id);
    if (!n) throw new Error('note introuvable');
    n.text = text;
    return null;
  });
  mocks.addNote.mockReset().mockImplementation(async (_: string, text: string) => {
    const n = note(100 + stored.length, text);
    stored.push(n);
    return { ...n };
  });
  mocks.deleteNote.mockReset().mockImplementation(async (id: number) => {
    stored = stored.filter((x) => x.id !== id);
    return null;
  });
  mocks.restoreNote.mockReset().mockImplementation(async (_: string, n: Pick<Note, 'text' | 'ts' | 'at_s' | 'kind' | 'private' | 'source'>) => {
    const created: Note = { id: 200 + stored.length, meeting_id: ID, ...n };
    stored.push(created);
    return { ...created };
  });
  mocks.resolveLinks.mockReset().mockResolvedValue([]);
  mocks.findLinkTargets.mockReset().mockResolvedValue([]);
  toasts.list = [];
  projects.list = [];
  projects.loaded = true;
});

/** Opens the meeting page, as a fresh visit. */
async function openPage(query: Record<string, string> = {}) {
  if (component) await unmount(component);
  router.route = { ...router.route, query };
  component = mount(MeetingDetailView, { target, props: { id: ID } });
  await settle();
}

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

/** The page's sections, in document order. */
const order = () => [...target.querySelectorAll('.doc > section[id]')].map((s) => s.id);
const fold = () => target.querySelector<HTMLButtonElement>('#notes-title button');
const notesShown = () => !editorView().dom.closest('[hidden]');
const addNote = () => [...target.querySelectorAll<HTMLButtonElement>('#notes button')].find((b) => b.textContent?.trim() === 'Ajouter une note');

describe('a meeting with a summary (#1252)', () => {
  beforeEach(() => {
    hasReport = true;
  });

  it('puts the summary first and the notes right below, folded, with their count', async () => {
    await openPage();
    expect(order().slice(0, 2)).toEqual(['report', 'notes']);
    expect(fold()?.getAttribute('aria-expanded')).toBe('false');
    expect(fold()?.textContent).toContain('Mes notes');
    expect(fold()?.textContent).toContain('2 notes');
    expect(notesShown()).toBe(false);
    fold()!.click();
    await settle();
    expect(fold()?.getAttribute('aria-expanded')).toBe('true');
    expect(notesShown()).toBe(true);
    expect(lineText(1)).toBe('Relancer Iris sur le devis');
  });

  it('opens the notes for a route that leads to them', async () => {
    for (const query of [{ tab: 'notes' }, { focus: 'notes' }] as Record<string, string>[]) {
      await openPage(query);
      expect(fold()?.getAttribute('aria-expanded'), JSON.stringify(query)).toBe('true');
      expect(notesShown()).toBe(true);
    }
  });

  it('opens the notes when the route changes to them while the page is open', async () => {
    await openPage();
    router.route = { ...router.route, query: { tab: 'notes' } };
    await settle();
    expect(notesShown()).toBe(true);
  });

  it('keeps « Ajouter une note » at hand with no note, and puts the cursor in the notes', async () => {
    stored = [];
    await openPage();
    expect(notesShown()).toBe(false);
    addNote()!.click();
    await settle();
    expect(notesShown()).toBe(true);
    expect(editorView().dom.contains(document.activeElement)).toBe(true);
    expect(addNote()).toBeUndefined();
  });

  it('offers no « Ajouter une note » when there are notes', async () => {
    await openPage();
    expect(addNote()).toBeUndefined();
  });
});

describe('a summary that arrives while the page is open (#1252)', () => {
  it('moves nothing and keeps the text, the cursor and the focus; the next opening puts it first', async () => {
    await openPage();
    expect(order().slice(0, 2)).toEqual(['notes', 'report']);
    expect(fold()).toBeNull();
    const view = editorView();
    view.focus();
    replaceLine(1, 'Relancer Iris lundi');
    const cursor = view.state.selection.main.head;

    hasReport = true;
    await emit('steno://report', { meeting_id: ID });

    expect(target.querySelector('#report')?.textContent).toContain('La démo est prête.');
    expect(order().slice(0, 2)).toEqual(['notes', 'report']);
    expect(fold()).toBeNull();
    expect(editorView()).toBe(view);
    expect(notesShown()).toBe(true);
    expect(view.state.selection.main.head).toBe(cursor);
    expect(view.dom.contains(document.activeElement)).toBe(true);
    expect(lineText(1)).toBe('Relancer Iris lundi');

    await openPage();
    expect(order().slice(0, 2)).toEqual(['report', 'notes']);
    expect(stored[0].text).toBe('Relancer Iris lundi');
  });
});
