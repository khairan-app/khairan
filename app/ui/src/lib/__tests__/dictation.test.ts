import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
import { dictationInsertion } from '../dictation';
import type { DictationStatus, Memo } from '../types';
import { router } from '../router.svelte';
import MemoEditor from '../../routes/notes/MemoEditor.svelte';

const mocks = vi.hoisted(() => ({
  getMemo: vi.fn(),
  createMemo: vi.fn(),
  updateMemo: vi.fn(),
  listMemoFiles: vi.fn(),
  dictationState: vi.fn(),
  startDictation: vi.fn(),
  stopDictation: vi.fn(),
  cancelDictation: vi.fn(),
  handOverDictation: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));

vi.mock('../api', () => ({
  isTauri: false,
  isHttp: false,
  api: new Proxy(
    {},
    {
      get: (_, k: string) =>
        k in mocks && k !== 'handlers' ? mocks[k as keyof typeof mocks] : async () => null,
    },
  ),
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = mocks.handlers.get(name) ?? new Set();
    set.add(f);
    mocks.handlers.set(name, set);
    return () => set.delete(f);
  },
  onResync: () => () => {},
  openExternal: () => {},
}));

const idleDictation = (): DictationStatus => ({
  id: null,
  state: 'idle',
  memo_id: null,
  text: null,
  confidential: false,
  error: null,
  level: null,
});

const baseMemo = (extra: Partial<Memo> = {}): Memo => ({
  id: 7,
  title: 'Notes projet',
  body: 'Première ligne.',
  project_id: null,
  confidential: false,
  source: 'typed',
  tags: [],
  created_at: '2026-12-20T09:00:00Z',
  updated_at: '2026-12-20T09:00:00Z',
  revision: 1,
  ...extra,
});

function emitDictation(st: DictationStatus) {
  for (const h of mocks.handlers.get('steno://dictation') ?? []) h(st);
  flushSync();
}

describe('dictationInsertion', () => {
  it('adds spacing only where adjacent words touch', () => {
    expect(dictationInsertion('', 0, 0, 'Bonjour.')).toBe('Bonjour.');
    expect(dictationInsertion('Bonjour.', 8, 8, 'Suite.')).toBe(' Suite.');
    expect(dictationInsertion('Bonjour. ', 9, 9, 'Suite.')).toBe('Suite.');
    expect(dictationInsertion('Bonjour.\n', 9, 9, 'Suite.')).toBe('Suite.');
    expect(dictationInsertion('Un deux', 2, 2, 'petit')).toBe(' petit');
    expect(dictationInsertion('Un deux', 3, 3, 'petit')).toBe('petit ');
    expect(dictationInsertion('Un deux trois', 3, 7, 'quatre')).toBe('quatre');
    expect(dictationInsertion('()', 1, 1, 'ok')).toBe('ok');
    expect(dictationInsertion('Bonjour.', 8, 8, '   ')).toBe('');
  });
});

describe('MemoEditor « Dicter ici » (#1083)', () => {
  let target: HTMLElement;
  let component: ReturnType<typeof mount> | undefined;

  async function settle(ms = 0) {
    if (ms) await vi.advanceTimersByTimeAsync(ms);
    for (let i = 0; i < 6; i++) {
      await vi.advanceTimersByTimeAsync(0);
      flushSync();
    }
    await tick();
  }

  const bodyView = () => EditorView.findFromDOM(target.querySelector<HTMLElement>('[data-memo-body]')!)!;
  const dictateBtn = () => target.querySelector<HTMLButtonElement>('[data-memo-dictate]')!;

  beforeEach(() => {
    vi.useFakeTimers();
    target = document.createElement('div');
    document.body.appendChild(target);
    mocks.handlers.clear();
    mocks.getMemo.mockReset().mockResolvedValue(baseMemo());
    mocks.createMemo.mockReset();
    mocks.updateMemo.mockReset().mockImplementation(async (id: number, patch: { body?: string; title?: string }) => ({
      ...baseMemo({ id }),
      body: patch.body ?? baseMemo().body,
      title: patch.title ?? baseMemo().title,
      revision: 2,
    }));
    mocks.listMemoFiles.mockReset().mockResolvedValue([]);
    mocks.dictationState.mockReset().mockResolvedValue(idleDictation());
    mocks.startDictation.mockReset();
    mocks.stopDictation.mockReset().mockResolvedValue(null);
    mocks.cancelDictation.mockReset().mockResolvedValue(null);
    mocks.handOverDictation.mockReset().mockResolvedValue(null);
    window.location.hash = '#/notes/7';
  });

  afterEach(async () => {
    if (component) await unmount(component);
    component = undefined;
    target.remove();
    vi.useRealTimers();
  });

  it('inserts dictated text at the live cursor without losing edits typed while transcribing', async () => {
    component = mount(MemoEditor, { target, props: { id: 7 } });
    await settle();

    const view = bodyView();
    view.dispatch({ selection: { anchor: view.state.doc.length } });
    mocks.startDictation.mockResolvedValue({
      id: 'd-1',
      state: 'recording',
      memo_id: 7,
      text: null,
      confidential: false,
      error: null,
      level: 0.2,
    });

    // Click « Dicter ici » -> starts dictation targeting memo 7 with hold=false.
    dictateBtn().click();
    await settle();
    expect(mocks.startDictation).toHaveBeenCalledWith(7, false);
    expect(dictateBtn().getAttribute('aria-pressed')).toBe('true');

    // Click again to stop.
    dictateBtn().click();
    await settle();
    expect(mocks.stopDictation).toHaveBeenCalledTimes(1);

    // Core switches to transcribing: button is disabled.
    emitDictation({ id: 'd-1', state: 'transcribing', memo_id: 7, text: null, confidential: false, error: null, level: null });
    expect(dictateBtn().disabled).toBe(true);

    // While transcribing, the user keeps typing in the editor (#1152)!
    view.dispatch({
      changes: { from: view.state.doc.length, insert: ' Ajout manuel.' },
      selection: { anchor: view.state.doc.length + ' Ajout manuel.'.length },
      userEvent: 'input.type',
    });
    flushSync();

    // Dictation finishes: text is inserted at the live cursor after the manual edit.
    emitDictation({ id: 'd-1', state: 'done', memo_id: 7, text: 'Phrase dictée.', confidential: false, error: null, level: null });
    await settle(900);

    expect(view.state.doc.toString()).toBe('Première ligne. Ajout manuel. Phrase dictée.');
    expect(mocks.updateMemo).toHaveBeenCalledWith(
      7,
      expect.objectContaining({ body: 'Première ligne. Ajout manuel. Phrase dictée.', baseRevision: 1 }),
    );
  });

  it('cancels an active recording dictation on Escape and shows inline notice on empty or error', async () => {
    component = mount(MemoEditor, { target, props: { id: 7 } });
    await settle();

    mocks.startDictation.mockResolvedValue({
      id: 'd-2',
      state: 'recording',
      memo_id: 7,
      text: null,
      confidential: false,
      error: null,
      level: 0.1,
    });
    dictateBtn().click();
    await settle();

    target.querySelector('section.editor')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await settle();
    expect(mocks.cancelDictation).toHaveBeenCalledTimes(1);

    // Empty dictation shows « Rien entendu. » without altering body.
    mocks.startDictation.mockResolvedValue({
      id: 'd-3',
      state: 'recording',
      memo_id: 7,
      text: null,
      confidential: false,
      error: null,
      level: 0.1,
    });
    dictateBtn().click();
    await settle();
    emitDictation({ id: 'd-3', state: 'empty', memo_id: 7, text: null, confidential: false, error: null, level: null });
    expect(target.querySelector('[data-memo-dictation-notice]')?.textContent).toContain('Rien entendu.');
    expect(bodyView().state.doc.toString()).toBe('Première ligne.');

    // Error on start (e.g. in-person meeting) shows inline alert.
    mocks.startDictation.mockRejectedValue(new Error('Dictée indisponible pendant une réunion en personne'));
    dictateBtn().click();
    await settle();
    expect(target.querySelector('[data-memo-dictation-notice]')?.textContent).toContain('en personne');
  });

  it('cancels a dictation stuck in transcription', async () => {
    component = mount(MemoEditor, { target, props: { id: 7 } });
    await settle();
    mocks.startDictation.mockResolvedValue({ id: 'd-5', state: 'recording', memo_id: 7, text: null, confidential: false, error: null, level: 0.1 });
    dictateBtn().click();
    await settle();
    emitDictation({ id: 'd-5', state: 'transcribing', memo_id: 7, text: null, confidential: false, error: null, level: null });
    const cancel = target.querySelector<HTMLButtonElement>('[data-memo-dictate-cancel]');
    expect(cancel).not.toBeNull();
    cancel!.click();
    await settle();
    expect(mocks.cancelDictation).toHaveBeenCalledTimes(1);
  });

  it('hands the dictation over to the core when closed before the text came, never after inserting it', async () => {
    component = mount(MemoEditor, { target, props: { id: 7 } });
    await settle();
    mocks.startDictation.mockResolvedValue({ id: 'd-6', state: 'recording', memo_id: 7, text: null, confidential: false, error: null, level: 0.1 });
    dictateBtn().click();
    await settle();
    emitDictation({ id: 'd-6', state: 'transcribing', memo_id: 7, text: null, confidential: false, error: null, level: null });
    await unmount(component);
    component = undefined;
    expect(mocks.handOverDictation).toHaveBeenCalledWith('d-6');
    expect(mocks.cancelDictation).not.toHaveBeenCalled();

    // Inserted by the editor: closing it hands nothing over (the core would write it twice).
    mocks.handOverDictation.mockClear();
    mocks.handlers.clear();
    component = mount(MemoEditor, { target, props: { id: 7 } });
    await settle();
    mocks.startDictation.mockResolvedValue({ id: 'd-7', state: 'recording', memo_id: 7, text: null, confidential: false, error: null, level: 0.1 });
    dictateBtn().click();
    await settle();
    emitDictation({ id: 'd-7', state: 'done', memo_id: 7, text: 'Phrase dictée.', confidential: false, error: null, level: null });
    await settle();
    await unmount(component);
    component = undefined;
    expect(mocks.handOverDictation).not.toHaveBeenCalled();
  });

  it('opens the created dictated note when started on an empty new note', async () => {
    window.location.hash = '#/notes/new';
    component = mount(MemoEditor, { target, props: { id: null } });
    await settle();

    mocks.startDictation.mockResolvedValue({
      id: 'd-4',
      state: 'recording',
      memo_id: null,
      text: null,
      confidential: false,
      error: null,
      level: 0.1,
    });
    dictateBtn().click();
    await settle();
    expect(mocks.startDictation).toHaveBeenCalledWith(null, false);

    emitDictation({ id: 'd-4', state: 'done', memo_id: 99, text: 'Idée rapide.', confidential: false, error: null, level: null });
    await settle();
    expect(router.route.path).toBe('/notes/99');
    expect(router.route.query.focus).toBe('end');
  });
});
