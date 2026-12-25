// The history of a note (#1168): what the panel shows of the differences, restoring from the
// editor as one undoable edit, and what the editor says replaces a text.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { computeEditHunks } from '../assistDiff';
import { MAX_BLOCK_LINES, foldHunks } from '../memoHistory';
import { createMockBackend } from '../mock';
import type { Memo, MemoVersion, MemoVersionText } from '../types';
import { dialogs } from '../ui.svelte';
import MemoEditor from '../../routes/notes/MemoEditor.svelte';

const mocks = vi.hoisted(() => ({
  getMemo: vi.fn(),
  updateMemo: vi.fn(),
  listMemoVersions: vi.fn(),
  getMemoVersion: vi.fn(),
  deleteMemoVersions: vi.fn(),
  dismissMemoRewrite: vi.fn(),
}));

vi.mock('../api', () => ({
  isTauri: false,
  isHttp: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
  openExternal: () => {},
}));

describe('foldHunks', () => {
  const lines = (n: number, of = 'ligne') => Array.from({ length: n }, (_, i) => `${of} ${i}`);

  it('keeps two unchanged lines around a change and counts the others', () => {
    const before = lines(10);
    const after = [...before];
    after[5] = 'autre';
    expect(foldHunks(computeEditHunks(before.join('\n'), after.join('\n')))).toEqual([
      { kind: 'fold', lines: 3 },
      { kind: 'equal', text: 'ligne 3\nligne 4' },
      { kind: 'del', text: '- ligne 5' },
      { kind: 'add', text: '+ autre' },
      { kind: 'equal', text: 'ligne 6\nligne 7' },
      { kind: 'fold', lines: 2 },
    ]);
  });

  it('shows a single hidden line rather than counting it', () => {
    expect(foldHunks(computeEditHunks('a\nb\nc\nd', 'a\nb\nc\ne'))[0]).toEqual({ kind: 'equal', text: 'a\nb\nc' });
  });

  it('cuts a passage of a great many lines', () => {
    const blocks = foldHunks(computeEditHunks('', lines(MAX_BLOCK_LINES + 30).join('\n')));
    const add = blocks.find((b) => b.kind === 'add')!;
    expect(add.kind === 'add' && add.text.split('\n').length).toBe(MAX_BLOCK_LINES);
    expect(blocks.at(-1)).toEqual({ kind: 'cut', lines: 30 });
  });
});

describe('the history panel', () => {
  let target: HTMLElement;
  let component: ReturnType<typeof mount> | undefined;
  let stored: Memo;
  const version: MemoVersion = { id: 7, saved_at: '2026-12-20T11:00:00Z', written_at: '2026-12-20T10:00:00Z', reason: 'ai', chars: 21 };
  const versionText: MemoVersionText = { ...version, body: 'Compter les lanternes' };

  async function settle() {
    for (let i = 0; i < 10; i++) {
      await vi.advanceTimersByTimeAsync(0);
      flushSync();
    }
    await tick();
  }
  const q = <T extends HTMLElement>(s: string) => target.querySelector<T>(s);
  const view = () => EditorView.findFromDOM(q('[data-memo-body]')!)!;
  const patches = () => mocks.updateMemo.mock.calls.map(([, p]) => p as Record<string, unknown>);

  async function open() {
    component = mount(MemoEditor, { target, props: { id: 12 } });
    await settle();
    q<HTMLButtonElement>('[aria-label="Actions sur la note"]')!.click();
    await settle();
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((b) => b.textContent?.trim() === 'Historique')!.click();
    await settle();
  }
  async function pickVersion() {
    q('[data-memo-version="7"]')!.click();
    await settle();
  }

  beforeEach(() => {
    vi.useFakeTimers();
    target = document.createElement('div');
    document.body.appendChild(target);
    stored = {
      id: 12, title: 'Quai', body: 'Compter les barques', project_id: null, folder_id: null, confidential: false, source: 'typed', tags: [],
      created_at: '2026-12-20T09:00:00Z', updated_at: '2026-12-20T11:00:00Z', revision: 3,
    };
    mocks.getMemo.mockReset().mockImplementation(async () => ({ ...stored }));
    mocks.updateMemo.mockReset().mockImplementation(async (_: number, p: Partial<Memo>) => {
      stored = { ...stored, body: p.body ?? stored.body, title: p.title ?? stored.title, revision: stored.revision + 1 };
      return { ...stored };
    });
    mocks.listMemoVersions.mockReset().mockResolvedValue([version]);
    mocks.getMemoVersion.mockReset().mockResolvedValue(versionText);
    mocks.deleteMemoVersions.mockReset().mockResolvedValue(1);
    mocks.dismissMemoRewrite.mockReset().mockImplementation(async () => ({ ...stored }));
  });
  afterEach(() => {
    if (component) unmount(component);
    component = undefined;
    target.remove();
    dialogs.current = null;
    vi.useRealTimers();
  });

  it('lists the versions, reads the text of the one picked and says what restoring changes', async () => {
    await open();
    expect(q('[data-memo-version="7"]')!.textContent).toContain('21 caractères');
    expect(q('[data-memo-version="7"]')!.textContent).toContain('Avant une modification par l’IA');
    expect(mocks.getMemoVersion).not.toHaveBeenCalled();
    await pickVersion();
    expect(mocks.getMemoVersion).toHaveBeenCalledWith(12, 7);
    const preview = q('[data-memo-version-preview]')!;
    expect(preview.querySelector('.del')!.textContent).toBe('- Compter les barques');
    expect(preview.querySelector('.add')!.textContent).toBe('+ Compter les lanternes');
    q('[data-memo-version-full]')!.click();
    await settle();
    expect(q('[data-memo-version-preview]')!.textContent!.trim()).toBe('Compter les lanternes');
  });

  it('says what replaced each text, and nothing of an ordinary edit', async () => {
    const reasons = ['edit', 'ai', 'restore', 'conflict', 'sync', 'device'] as const;
    mocks.listMemoVersions.mockResolvedValue(reasons.map((reason, i) => ({ ...version, id: i + 1, reason })));
    await open();
    expect(reasons.map((_, i) => q(`[data-memo-version="${i + 1}"] .why`)?.textContent ?? null)).toEqual([
      null,
      'Avant une modification par l’IA',
      'Avant une restauration',
      'Remplacée par « Garder ma version »',
      'Avant une modification dans le dossier synchronisé',
      'Avant la synchronisation avec un autre appareil',
    ]);
  });

  it('saves what was typed, then restores as one undoable edit that keeps the text replaced', async () => {
    await open();
    await pickVersion();
    view().dispatch({ changes: { from: view().state.doc.length, insert: ' du quai' } });
    q('[data-memo-version-restore]')!.click();
    await settle();
    expect(view().state.doc.toString()).toBe('Compter les lanternes');
    expect(patches()).toHaveLength(2);
    expect(patches()[0]).toMatchObject({ body: 'Compter les barques du quai' });
    expect(patches()[0]).not.toHaveProperty('replacing');
    expect(patches()[1]).toMatchObject({ body: 'Compter les lanternes', replacing: 'restore' });
    // Read again after the saves, and nothing left to restore.
    expect(mocks.listMemoVersions.mock.calls.length).toBeGreaterThan(1);
    expect(q<HTMLButtonElement>('[data-memo-version-restore]')!.disabled).toBe(true);

    undo(view());
    expect(view().state.doc.toString()).toBe('Compter les barques du quai');
    await vi.advanceTimersByTimeAsync(5_000);
    expect(patches().at(-1)).toMatchObject({ body: 'Compter les barques du quai' });
    expect(patches().at(-1)).not.toHaveProperty('replacing');
  });

  it('says so again when the save that replaces the text is tried again after a failure', async () => {
    await open();
    await pickVersion();
    mocks.updateMemo.mockRejectedValueOnce(new Error('disque plein'));
    q('[data-memo-version-restore]')!.click();
    await settle();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(patches()).toHaveLength(2);
    expect(patches()[1]).toMatchObject({ body: 'Compter les lanternes', replacing: 'restore' });
  });

  it('marks an accepted rewrite as a text of the AI', async () => {
    stored.rewrite = { body: 'Compter les barques.', base_revision: 3, agent: 'local', created_at: '2026-12-20T11:00:00Z' };
    component = mount(MemoEditor, { target, props: { id: 12 } });
    await settle();
    q('[data-memo-rewrite-accept]')!.click();
    await settle();
    expect(patches()).toHaveLength(1);
    expect(patches()[0]).toMatchObject({ body: 'Compter les barques.', replacing: 'ai' });
  });

  it('deletes the history once confirmed', async () => {
    await open();
    q('[data-memo-history-delete]')!.click();
    await settle();
    expect(mocks.deleteMemoVersions).not.toHaveBeenCalled();
    mocks.listMemoVersions.mockResolvedValue([]);
    dialogs.current!.resolve(true);
    await settle();
    expect(mocks.deleteMemoVersions).toHaveBeenCalledWith(12);
    expect(q('[data-memo-history-empty]')).not.toBeNull();
  });
});

describe('the fake backend keeps versions as the core does', () => {
  it('keeps a replaced text, a dropped block, and forgets them on request', async () => {
    const b = createMockBackend();
    const m = await b.invoke<Memo>('create_memo', { title: 'Quai', body: 'un' });
    await b.invoke('update_memo', { id: m.id, body: 'deux' });
    expect(await b.invoke('list_memo_versions', { id: m.id })).toEqual([]);
    await b.invoke('update_memo', { id: m.id, body: 'trois', replacing: 'ai' });
    const [v] = await b.invoke<MemoVersion[]>('list_memo_versions', { id: m.id });
    expect(v).toMatchObject({ reason: 'ai', chars: 4 });
    expect(v).not.toHaveProperty('body');
    expect((await b.invoke<MemoVersionText>('get_memo_version', { id: m.id, versionId: v.id })).body).toBe('deux');
    expect(await b.invoke('delete_memo_versions', { id: m.id })).toBe(1);
    await b.invoke('update_memo', { id: m.id, body: 'mot '.repeat(200) });
    await b.invoke('update_memo', { id: m.id, body: 'mot' });
    expect(await b.invoke<MemoVersion[]>('list_memo_versions', { id: m.id })).toHaveLength(1);
  });
});
