import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
import type { MeetingDetail, Note } from '../types';
import NotesTab from '../../routes/meeting/NotesTab.svelte';

// « Mes notes » on the meeting page, wired like `MeetingDetail` (its `detail.notes` mirrors the
// editor): regressions found in the review of #1199.

const mocks = vi.hoisted(() => ({
  addNote: vi.fn(),
  updateNote: vi.fn(),
  deleteNote: vi.fn(),
  restoreNote: vi.fn(),
  getMeeting: vi.fn(),
  resolveLinks: vi.fn(),
  findLinkTargets: vi.fn(),
  handlers: {} as Record<string, ((p: unknown) => void)[]>,
}));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: vi.fn(),
  api: new Proxy({}, { get: (_, k: string) => (k in mocks && k !== 'handlers' ? mocks[k as 'addNote'] : async () => null) }),
  onEvent: (name: string, fn: (p: unknown) => void) => {
    (mocks.handlers[name] ??= []).push(fn);
    return () => {
      mocks.handlers[name] = mocks.handlers[name].filter((f) => f !== fn);
    };
  },
}));

const ID = 'synthetic-cygne';
const note = (id: number, text: string, extra: Partial<Note> = {}): Note => ({
  id,
  meeting_id: ID,
  ts: '2026-11-24T10:05:00+01:00',
  text,
  source: 'user',
  at_s: 300,
  kind: 'text',
  private: false,
  ...extra,
});

function makeDetail(notes: Note[]): MeetingDetail {
  return {
    meeting: {
      id: ID, title: 'Point Cygne', title_source: 'user', started_at: '2026-11-24T10:00:00+01:00',
      ended_at: '2026-11-24T10:45:00+01:00', status: 'done', confidential: false, agent_provider: null,
      correlation: 'on_demand', call_app: null, project_id: null,
    },
    speakers: [], notes, requests: [], refs: [], decisions: [], actions: [], drafts: [],
    report: null,
    report_versions: [],
  };
}

const deferred = <T,>() => {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
};

let stored: Note[] = [];
let next = 10;
let target: HTMLElement;
let app: ReturnType<typeof mount> | null = null;
const page = $state<{ detail: MeetingDetail }>({ detail: makeDetail([]) });

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

function view(): EditorView {
  const el = target.querySelector<HTMLElement>('.cm-editor');
  const v = el && EditorView.findFromDOM(el);
  if (!v) throw new Error('no EditorView');
  return v;
}

const lines = () => view().state.doc.toString().split('\n');
const notesEvent = () => {
  for (const fn of mocks.handlers['steno://notes'] ?? []) fn({ meeting_id: ID });
};

beforeEach(async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers = {};
  next = 10;
  stored = [note(1, 'Relancer Malo')];
  mocks.addNote.mockReset().mockImplementation(async (_: string, text: string) => {
    const n = note(next++, text);
    stored.push(n);
    return { ...n };
  });
  mocks.updateNote.mockReset().mockImplementation(async (id: number, text: string) => {
    const n = stored.find((x) => x.id === id);
    if (n) n.text = text;
    return null;
  });
  mocks.deleteNote.mockReset().mockImplementation(async (id: number) => {
    stored = stored.filter((x) => x.id !== id);
    return null;
  });
  mocks.restoreNote.mockReset();
  mocks.resolveLinks.mockReset().mockResolvedValue([]);
  mocks.findLinkTargets.mockReset().mockResolvedValue([]);
  mocks.getMeeting.mockReset().mockImplementation(async () => makeDetail(stored.map((n) => ({ ...n }))));
  page.detail = makeDetail(stored.map((n) => ({ ...n })));
  app = mount(NotesTab, {
    target,
    props: {
      get detail() {
        return page.detail;
      },
      // Like `MeetingDetail`: the page keeps its copy of the notes current.
      onNotesChange: (list: Note[]) => {
        page.detail.notes = list;
      },
    },
  });
  await settle();
});

afterEach(async () => {
  if (app) await unmount(app);
  app = null;
  target.remove();
  vi.useRealTimers();
});

describe('« Mes notes » on the meeting page (#1199 review)', () => {
  it('saves what was typed while the previous save was in flight', async () => {
    const first = deferred<null>();
    mocks.updateNote.mockImplementationOnce(async (id: number, text: string) => {
      await first.promise;
      stored.find((x) => x.id === id)!.text = text;
      return null;
    });
    const v = view();
    v.dispatch({ changes: { from: v.state.doc.line(1).to, insert: ' abc' } });
    await vi.advanceTimersByTimeAsync(450);
    await settle();
    expect(mocks.updateNote).toHaveBeenCalledWith(1, 'Relancer Malo abc');

    v.dispatch({ changes: { from: v.state.doc.line(1).to, insert: 'd' } });
    first.resolve(null);
    await settle();
    await vi.advanceTimersByTimeAsync(450);
    await settle();

    expect(mocks.updateNote).toHaveBeenLastCalledWith(1, 'Relancer Malo abcd');
    expect(stored[0].text).toBe('Relancer Malo abcd');
    expect(page.detail.notes.map((n) => n.text)).toEqual(['Relancer Malo abcd']);
  });

  it('reads the meeting once for a burst of steno://notes events', async () => {
    mocks.getMeeting.mockClear();
    for (let i = 0; i < 20; i++) notesEvent();
    await vi.advanceTimersByTimeAsync(400);
    await settle();
    expect(mocks.getMeeting).toHaveBeenCalledTimes(1);
  });

  it('keeps a line created while a read was under way, and never shows it twice', async () => {
    mocks.getMeeting.mockClear();
    // A read starts before the line is created and answers after: it does not know the note.
    const before = makeDetail(stored.map((n) => ({ ...n })));
    const slow = deferred<MeetingDetail>();
    mocks.getMeeting.mockImplementationOnce(() => slow.promise);
    notesEvent();
    await vi.advanceTimersByTimeAsync(200);
    expect(mocks.getMeeting).toHaveBeenCalledTimes(1);

    const v = view();
    v.dispatch({ changes: { from: v.state.doc.length, insert: '\nAppeler le fournisseur' } });
    await settle();
    expect(mocks.addNote).toHaveBeenCalledWith(ID, 'Appeler le fournisseur');
    notesEvent();

    slow.resolve(before);
    await settle();
    expect(lines()).toContain('Appeler le fournisseur');

    // The next read knows the note: still one line.
    await vi.advanceTimersByTimeAsync(400);
    await settle();
    expect(mocks.getMeeting).toHaveBeenCalledTimes(2);
    expect(lines().filter((l) => l === 'Appeler le fournisseur')).toHaveLength(1);
  });

  it('does not show twice a note that a read returns while its line is still being created', async () => {
    mocks.getMeeting.mockClear();
    const slow = deferred<MeetingDetail>();
    mocks.getMeeting.mockImplementationOnce(() => slow.promise);
    notesEvent();
    await vi.advanceTimersByTimeAsync(200);
    expect(mocks.getMeeting).toHaveBeenCalledTimes(1);

    const created = deferred<Note>();
    mocks.addNote.mockImplementationOnce(() => created.promise);
    const v = view();
    v.dispatch({ changes: { from: v.state.doc.length, insert: '\nAppeler le fournisseur' } });
    await settle();
    expect(mocks.addNote).toHaveBeenCalledWith(ID, 'Appeler le fournisseur');

    // The core created the note before answering the read, but the answer to add_note comes later.
    const n = note(next++, 'Appeler le fournisseur');
    stored.push(n);
    slow.resolve(makeDetail(stored.map((x) => ({ ...x }))));
    await settle();
    expect(lines().filter((l) => l === 'Appeler le fournisseur')).toHaveLength(1);

    created.resolve({ ...n });
    notesEvent();
    await vi.advanceTimersByTimeAsync(400);
    await settle();
    expect(mocks.getMeeting).toHaveBeenCalledTimes(2);
    expect(lines().filter((l) => l === 'Appeler le fournisseur')).toHaveLength(1);
    expect(view().state.doc.toString()).toBe('Relancer Malo\n\nAppeler le fournisseur');
  });
});
