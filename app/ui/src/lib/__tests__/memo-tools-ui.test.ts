// MemoEditor tools UI (#1174): Find & Replace bar (Ctrl+F, Escape, Replace all + Undo,
// reference address untouched), initialFind from Search, Outline shown only with headings,
// and whole-note + selection word/character count.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { EditorView } from '@codemirror/view';
import { undo } from '@codemirror/commands';
import type { Memo } from '../types';
import MemoEditor from '../../routes/notes/MemoEditor.svelte';

const mocks = vi.hoisted(() => ({
  getMemo: vi.fn(),
  updateMemo: vi.fn(),
  listMemoFiles: vi.fn(),
  dictationState: vi.fn(),
}));

vi.mock('../api', () => ({
  isTauri: false,
  isHttp: false,
  api: new Proxy(
    {},
    {
      get(_t, k) {
        if (k === 'getMemo') return mocks.getMemo;
        if (k === 'updateMemo') return mocks.updateMemo;
        if (k === 'listMemoFiles') return mocks.listMemoFiles;
        if (k === 'dictationState') return mocks.dictationState;
        if (k === 'resolveLinks') return vi.fn().mockResolvedValue([]);
        if (k === 'backlinks') return vi.fn().mockResolvedValue({ items: [], total: 0 });
        if (k === 'listProjects') return vi.fn().mockResolvedValue([]);
        if (k === 'listTags') return vi.fn().mockResolvedValue([]);
        return vi.fn().mockResolvedValue(null);
      },
    },
  ),
  onEvent: () => () => {},
}));

const AT = '2026-12-20T10:00:00+01:00';

function baseMemo(overrides: Partial<Memo> = {}): Memo {
  return {
    id: 31,
    title: 'Carnet Phare',
    body: '# Introduction\nPoint phare avec [Phare](steno:meeting/phare-7).\n\n## Budget\nSuivi phare.',
    project_id: null,
    confidential: false,
    source: 'typed',
    tags: [],
    created_at: AT,
    updated_at: AT,
    revision: 1,
    rewrite: null,
    rewrite_pending: false,
    assist: null,
    assist_pending: false,
    ...overrides,
  };
}

describe('MemoEditor find/replace, outline, word count (#1174)', () => {
  let target: HTMLElement;
  let component: Record<string, unknown> | undefined;

  beforeEach(() => {
    vi.useFakeTimers();
    target = document.createElement('div');
    document.body.appendChild(target);
    mocks.getMemo.mockReset().mockResolvedValue(baseMemo());
    mocks.updateMemo.mockReset().mockImplementation(async (_id: number, patch: { body?: string }) => ({
      ...baseMemo(),
      body: patch.body ?? baseMemo().body,
      revision: 2,
    }));
    mocks.listMemoFiles.mockReset().mockResolvedValue([]);
    mocks.dictationState.mockReset().mockResolvedValue({
      id: null,
      state: 'idle',
      memo_id: null,
      text: null,
      confidential: false,
      error: null,
      level: null,
    });
  });

  afterEach(async () => {
    if (component) await unmount(component);
    component = undefined;
    target.remove();
    vi.useRealTimers();
  });

  async function settle(ms = 0) {
    if (ms) await vi.advanceTimersByTimeAsync(ms);
    for (let i = 0; i < 6; i++) {
      await vi.advanceTimersByTimeAsync(0);
      flushSync();
    }
    await tick();
  }

  function bodyView(): EditorView {
    const cm = target.querySelector<HTMLElement>('.cm-editor')!;
    return EditorView.findFromDOM(cm)!;
  }

  it('opens Find & Replace with ⌘F, replaces all in one undoable step without touching reference addresses, and closes on Escape', async () => {
    component = mount(MemoEditor, { target, props: { id: 31 } });
    await settle();

    // The tests run with a macOS user agent: Ctrl+F is the editor's "cursor right" there.
    const section = target.querySelector<HTMLElement>('section.editor')!;
    section.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', ctrlKey: true, bubbles: true, cancelable: true }));
    await settle();
    expect(target.querySelector('[data-note-find-bar]')).toBeNull();
    section.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', metaKey: true, bubbles: true, cancelable: true }));
    await settle();

    const findInput = target.querySelector<HTMLInputElement>('[data-note-find-input]')!;
    expect(findInput).not.toBeNull();
    findInput.value = 'phare';
    findInput.dispatchEvent(new Event('input', { bubbles: true }));
    await settle(150);

    expect(target.querySelector('[data-note-find-count]')!.textContent).toBe('1/3');

    // Expand replace row and click "Tout remplacer".
    target.querySelector<HTMLButtonElement>('[data-note-replace-toggle]')!.click();
    await settle();
    const repInput = target.querySelector<HTMLInputElement>('[data-note-replace-input]')!;
    repInput.value = 'Fanal';
    repInput.dispatchEvent(new Event('input', { bubbles: true }));
    await settle();

    target.querySelector<HTMLButtonElement>('[data-note-replace-all]')!.click();
    await settle();

    expect(bodyView().state.doc.toString()).toBe(
      '# Introduction\nPoint Fanal avec [Fanal](steno:meeting/phare-7).\n\n## Budget\nSuivi Fanal.',
    );

    // One Undo step reverts all replacements at once.
    undo(bodyView());
    expect(bodyView().state.doc.toString()).toBe(baseMemo().body);

    // Escape closes the find bar.
    findInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await settle();
    expect(target.querySelector('[data-note-find-bar]')).toBeNull();
  });

  it('replaces the current text right after an edit, not where a match was before it (#1174)', async () => {
    component = mount(MemoEditor, { target, props: { id: 31 } });
    await settle();
    const section = target.querySelector<HTMLElement>('section.editor')!;
    section.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', metaKey: true, bubbles: true, cancelable: true }));
    await settle();
    const findInput = target.querySelector<HTMLInputElement>('[data-note-find-input]')!;
    findInput.value = 'phare';
    findInput.dispatchEvent(new Event('input', { bubbles: true }));
    await settle(150);
    target.querySelector<HTMLButtonElement>('[data-note-replace-toggle]')!.click();
    await settle();
    const repInput = target.querySelector<HTMLInputElement>('[data-note-replace-input]')!;
    repInput.value = 'Fanal';
    repInput.dispatchEvent(new Event('input', { bubbles: true }));
    await settle();

    // Text typed at the start shifts every match; Replace comes before the delayed refresh.
    bodyView().dispatch({ changes: { from: 0, insert: 'Note : ' } });
    target.querySelector<HTMLButtonElement>('[data-note-replace-one]')!.click();
    flushSync();
    expect(bodyView().state.doc.toString()).toBe(
      'Note : # Introduction\nPoint Fanal avec [Phare](steno:meeting/phare-7).\n\n## Budget\nSuivi phare.',
    );
  });

  it('opens from Search with initialFind highlighting and jumping to the first match', async () => {
    component = mount(MemoEditor, { target, props: { id: 31, initialFind: 'Budget' } });
    await settle();

    expect(target.querySelector<HTMLInputElement>('[data-note-find-input]')?.value).toBe('Budget');
    expect(target.querySelector('[data-note-find-count]')!.textContent).toBe('1/1');
    const sel = bodyView().state.selection.main;
    expect(bodyView().state.sliceDoc(sel.from, sel.to)).toBe('Budget');
  });

  it('hides the Outline button when there are no headings, and shows & jumps when headings exist', async () => {
    mocks.getMemo.mockResolvedValue(baseMemo({ body: 'Simple paragraphe sans titre.' }));
    component = mount(MemoEditor, { target, props: { id: 31 } });
    await settle();
    expect(target.querySelector('[data-note-outline-toggle]')).toBeNull();

    await unmount(component);
    mocks.getMemo.mockResolvedValue(baseMemo());
    component = mount(MemoEditor, { target, props: { id: 31 } });
    await settle();

    const btn = target.querySelector<HTMLButtonElement>('[data-note-outline-toggle]')!;
    expect(btn).not.toBeNull();
    btn.click();
    await settle();

    const items = target.querySelectorAll<HTMLButtonElement>('[data-note-outline-item]');
    expect(items).toHaveLength(2);
    expect(items[0].textContent).toBe('Introduction');
    expect(items[1].textContent).toBe('Budget');

    items[1].click();
    await settle();
    const pos = bodyView().state.selection.main.from;
    expect(bodyView().state.doc.sliceString(pos, pos + 9)).toBe('## Budget');
  });

  it('shows word & character count for the note and switches to selection count when text is selected', async () => {
    mocks.getMemo.mockResolvedValue(baseMemo({ body: 'Bonjour tout le monde ici.' }));
    component = mount(MemoEditor, { target, props: { id: 31 } });
    await settle();

    const stats = target.querySelector('[data-note-stats]')!;
    expect(stats.textContent).toContain('5 mots');
    expect(stats.textContent).toContain('26 caractères');

    bodyView().dispatch({ selection: { anchor: 0, head: 12 } }); // "Bonjour tout"
    await settle();
    expect(stats.textContent).toContain('Sélection');
    expect(stats.textContent).toContain('2 mots');
    expect(stats.textContent).toContain('12 caractères');
  });
});
