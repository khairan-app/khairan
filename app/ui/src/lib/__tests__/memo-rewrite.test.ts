import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import type { Memo } from '../types';
import { capabilities } from '../capabilities.svelte';
import { dialogs } from '../ui.svelte';
import MemoEditor from '../../routes/notes/MemoEditor.svelte';

const mocks = vi.hoisted(() => ({
  getMemo: vi.fn(),
  updateMemo: vi.fn(),
  listMemoFiles: vi.fn(),
  dictationState: vi.fn(),
  rewriteMemo: vi.fn(),
  dismissMemoRewrite: vi.fn(),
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

const baseMemo = (extra: Partial<Memo> = {}): Memo => ({
  id: 12,
  title: 'Brouillon',
  body: 'premiere phrase sans majuscule',
  project_id: null,
  confidential: false,
  source: 'dictated',
  tags: [],
  created_at: '2026-12-20T10:00:00Z',
  updated_at: '2026-12-20T10:00:00Z',
  revision: 1,
  rewrite: null,
  rewrite_pending: false,
  ...extra,
});

describe('MemoEditor « Reformuler » (#1084)', () => {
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
  const rewriteBtn = () => target.querySelector<HTMLButtonElement>('[data-memo-rewrite]')!;

  beforeEach(() => {
    vi.useFakeTimers();
    target = document.createElement('div');
    document.body.appendChild(target);
    mocks.handlers.clear();
    capabilities.local_only = false;
    capabilities.agent_features = true;
    capabilities.local_summary = false;
    capabilities.confidential_summary = false;
    capabilities.local_ready = false;
    mocks.getMemo.mockReset().mockResolvedValue(baseMemo());
    mocks.updateMemo.mockReset().mockImplementation(async (id: number, patch: { body?: string }) => ({
      ...baseMemo({ id }),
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
    mocks.rewriteMemo.mockReset();
    mocks.dismissMemoRewrite.mockReset().mockResolvedValue(baseMemo());
  });

  afterEach(async () => {
    if (component) await unmount(component);
    component = undefined;
    target.remove();
    dialogs.current = null;
    vi.useRealTimers();
  });

  it('disables Rewrite with the reason on a confidential note when no local model is ready', async () => {
    mocks.getMemo.mockResolvedValue(baseMemo({ confidential: true }));
    component = mount(MemoEditor, { target, props: { id: 12 } });
    await settle();

    target.querySelector<HTMLButtonElement>('[data-memo-ai-trigger]')!.click();
    await settle();
    expect(rewriteBtn().getAttribute('aria-disabled')).toBe('true');
    expect(target.querySelector('[data-memo-ai-menu] [data-ai-line]')!.textContent).toContain('modèle local');

    capabilities.local_ready = true;
    flushSync();
    expect(rewriteBtn().getAttribute('aria-disabled')).toBeNull();
  });

  it('shows the waiting proposal side-by-side and applies Replace as one undoable editor edit', async () => {
    const withProposal = baseMemo({
      rewrite: {
        body: 'Première phrase avec majuscule.',
        base_revision: 1,
        agent: 'local',
        created_at: '2026-12-20T10:01:00Z',
      },
    });
    mocks.getMemo.mockResolvedValue(withProposal);
    component = mount(MemoEditor, { target, props: { id: 12 } });
    await settle();

    const panel = target.querySelector<HTMLElement>('[data-memo-rewrite-panel]')!;
    expect(panel).not.toBeNull();
    expect(panel.textContent).toContain('Première phrase avec majuscule.');
    expect(panel.textContent).toContain('IA locale');

    panel.querySelector<HTMLButtonElement>('[data-memo-rewrite-accept]')!.click();
    await settle();

    expect(bodyView().state.doc.toString()).toBe('Première phrase avec majuscule.');
    expect(mocks.dismissMemoRewrite).toHaveBeenCalledWith(12);
    expect(target.querySelector('[data-memo-rewrite-panel]')).toBeNull();

    // Pressing Undo reverts the replacement in one step (audit comment #3).
    undo(bodyView());
    expect(bodyView().state.doc.toString()).toBe('premiere phrase sans majuscule');
  });

  it('asks confirmation before replacing when the note changed since the rewrite was computed', async () => {
    const stale = baseMemo({
      revision: 3,
      body: 'Texte modifié depuis.',
      rewrite: {
        body: 'Ancienne reformulation.',
        base_revision: 1,
        agent: 'claude-code',
        created_at: '2026-12-20T10:01:00Z',
      },
    });
    mocks.getMemo.mockResolvedValue(stale);
    component = mount(MemoEditor, { target, props: { id: 12 } });
    await settle();

    expect(target.querySelector('[data-memo-rewrite-panel]')?.textContent).toContain('modifiée depuis');
    target.querySelector<HTMLButtonElement>('[data-memo-rewrite-accept]')!.click();
    await settle();

    // Confirmation dialog opened; body is untouched until confirmed.
    expect(dialogs.current).not.toBeNull();
    expect(bodyView().state.doc.toString()).toBe('Texte modifié depuis.');
    dialogs.current?.resolve(false);
    await settle();
    expect(bodyView().state.doc.toString()).toBe('Texte modifié depuis.');
  });

  it('asks confirmation before replacing when keys typed since the proposal are not saved yet', async () => {
    mocks.getMemo.mockResolvedValue(
      baseMemo({
        rewrite: { body: 'Première phrase avec majuscule.', base_revision: 1, agent: 'local', created_at: '2026-12-20T10:01:00Z' },
      }),
    );
    component = mount(MemoEditor, { target, props: { id: 12 } });
    await settle();

    // Same revision as the proposal, but the last keys are still waiting for the autosave.
    const view = bodyView();
    view.dispatch({ changes: { from: view.state.doc.length, insert: ' et la fin' }, userEvent: 'input' });
    flushSync();
    target.querySelector<HTMLButtonElement>('[data-memo-rewrite-accept]')!.click();
    await settle();

    expect(dialogs.current).not.toBeNull();
    expect(bodyView().state.doc.toString()).toBe('premiere phrase sans majuscule et la fin');
    dialogs.current?.resolve(false);
    await settle();
    expect(bodyView().state.doc.toString()).toBe('premiere phrase sans majuscule et la fin');
  });

  it('dismisses the proposal on Cancel without altering the note body', async () => {
    mocks.getMemo.mockResolvedValue(
      baseMemo({
        rewrite: { body: 'Autre texte.', base_revision: 1, agent: 'claude-code', created_at: '2026-12-20T10:01:00Z' },
      }),
    );
    component = mount(MemoEditor, { target, props: { id: 12 } });
    await settle();

    target.querySelector<HTMLButtonElement>('[data-memo-rewrite-dismiss]')!.click();
    await settle();

    expect(mocks.dismissMemoRewrite).toHaveBeenCalledWith(12);
    expect(target.querySelector('[data-memo-rewrite-panel]')).toBeNull();
    expect(bodyView().state.doc.toString()).toBe('premiere phrase sans majuscule');
  });
});
