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
  report: null,
  report_versions: [],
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
  router.route = { path: `/meetings/${ID}`, parts: ['meetings', ID], query: { tab: 'notes' } };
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
  component = mount(MeetingDetailView, { target, props: { id: ID } });
  await settle();
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('a note being edited when the meeting reloads', () => {
  it('keeps what the user typed and saves it when they leave the field', async () => {
    replaceLine(1, 'Relancer Iris sur le devis avant vendredi');

    await emit('steno://meetings');
    expect(mocks.getMeeting).toHaveBeenCalledTimes(2);
    expect(lineText(1)).toBe('Relancer Iris sur le devis avant vendredi');

    blurEditor();
    await settle();
    expect(mocks.updateNote).toHaveBeenCalledWith(1, 'Relancer Iris sur le devis avant vendredi');
    expect(stored[0].text).toBe('Relancer Iris sur le devis avant vendredi');
  });

  it('keeps the edit across a report reload too', async () => {
    replaceLine(2, 'Prévoir la démo de jeudi à 14 h');
    await emit('steno://report', { meeting_id: ID });
    expect(lineText(2)).toBe('Prévoir la démo de jeudi à 14 h');
  });

  it('shows the new text of a note changed elsewhere while nobody edits it', async () => {
    stored[1].text = 'Démo déplacée à vendredi';
    await emit('steno://meetings');
    expect(lineText(2)).toBe('Démo déplacée à vendredi');
  });

  it('keeps the user’s version over a change made elsewhere, and saves it', async () => {
    replaceLine(1, 'Ma version');
    stored[0].text = 'Version d’une autre fenêtre';
    await emit('steno://meetings');
    expect(lineText(1)).toBe('Ma version');

    blurEditor();
    await settle();
    expect(stored[0].text).toBe('Ma version');
  });

  it('keeps an unsaved edit when the route goes to another section or opens the transcript', async () => {
    replaceLine(1, 'Relancer Iris lundi');
    router.route = { ...router.route, query: { tab: 'report' } };
    await settle();
    router.route = { ...router.route, query: { tab: 'transcript' } };
    await settle();
    expect(lineText(1)).toBe('Relancer Iris lundi');
  });

  it('saves an unsaved edit when the meeting is left without blurring the field', async () => {
    replaceLine(1, 'Relancer Iris lundi');
    await unmount(component!);
    component = null;
    await settle();
    expect(mocks.updateNote).toHaveBeenCalledWith(1, 'Relancer Iris lundi');
  });

  it('does not save a note that was not changed', async () => {
    editorView().focus();
    blurEditor();
    await emit('steno://meetings');
    await unmount(component!);
    component = null;
    await settle();
    expect(mocks.updateNote).not.toHaveBeenCalled();
  });

  it('keeps the text in the editor and warns when a note being edited is deleted elsewhere', async () => {
    replaceLine(2, 'Prévoir la démo de jeudi avec Hugo');
    stored = stored.filter((n) => n.id !== 2);
    await emit('steno://meetings');

    expect(allLines()).toContain('Relancer Iris sur le devis');
    expect(allLines()).toContain('Prévoir la démo de jeudi avec Hugo');
    expect(toasts.list.length).toBe(1);
    expect(mocks.updateNote).not.toHaveBeenCalled();
  });
});

describe('a new note being typed when the meeting reloads', () => {
  it('keeps the text in the editor', async () => {
    replaceLine(3, 'Penser au budget');
    await emit('steno://meetings');
    expect(allLines()).toContain('Penser au budget');
  });
});
