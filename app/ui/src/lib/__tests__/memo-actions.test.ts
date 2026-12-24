import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import { memoMenu, renameMemo } from '../memoActions';
import { memoFolders } from '../memoFolders.svelte';
import { projects } from '../projects.svelte';
import { router } from '../router.svelte';
import type { Memo, MemoFolder, MemoSummary, ProjectSummary } from '../types';
import { dialogs, toasts } from '../ui.svelte';

const memo = (p: Partial<MemoSummary> = {}): MemoSummary => ({
  id: 1, title: 'Atelier du jeudi', first_line: 'Préparer la démo', excerpt: '', project_id: null, confidential: false, source: 'typed',
  tags: [], created_at: '2026-12-01T10:00:00+01:00', updated_at: '2026-12-01T10:00:00+01:00', revision: 3, pinned_at: null, deleted_at: null, folder_id: null, ...p,
});
const labels = (m: MemoSummary, o?: Parameters<typeof memoMenu>[1]) => memoMenu(m, o).map((i) => i.label);
const run = (m: MemoSummary, label: string, o?: Parameters<typeof memoMenu>[1]) => memoMenu(m, o).find((i) => i.label === label)!.action();
const answer = (v: string | false) => {
  const d = dialogs.current;
  dialogs.current = null;
  d?.resolve(v);
};
const at = (hash: string) => {
  location.hash = hash;
  router.route = { path: hash.slice(1), parts: hash.slice(2).split('/').filter(Boolean), query: {} };
};

beforeEach(() => {
  toasts.list = [];
  dialogs.current = null;
  at('#/notes');
});
afterEach(() => vi.restoreAllMocks());

describe('memoMenu', () => {
  it('lists the note’s actions in order', () => {
    const select = { selected: false, toggle: () => {} };
    expect(labels(memo(), { select })).toEqual([
      'Ouvrir', 'Sélectionner', 'Renommer…', 'Épingler', 'Dupliquer', 'Déplacer vers…', 'Associer à une réunion prévue…', 'Supprimer',
    ]);
    expect(memoMenu(memo()).at(-1)).toMatchObject({ danger: true, separatorBefore: true });
  });

  it('says when the note is pinned or selected', () => {
    const all = labels(memo({ pinned_at: '2026-12-02T10:00:00+01:00' }), { select: { selected: true, toggle: () => {} } });
    expect(all).toContain('Désépingler');
    expect(all).toContain('Désélectionner');
  });

  it('has no entry to select where rows cannot be selected', () => {
    expect(labels(memo())).not.toContain('Sélectionner');
  });

  it('selects through the list', () => {
    const toggle = vi.fn();
    void run(memo(), 'Sélectionner', { select: { selected: false, toggle } });
    expect(toggle).toHaveBeenCalledOnce();
  });

  it('shows the error of an action on a note deleted elsewhere', async () => {
    vi.spyOn(api, 'setMemoPinned').mockRejectedValue(new Error('note introuvable'));
    await run(memo(), 'Épingler');
    expect(toasts.list.map((x) => x.kind)).toEqual(['err']);
  });

  // « Récents » offers it on every screen, and only « Notes » keeps the folders up to date.
  it('« Déplacer vers… » offers the folders and the projects where no screen has read them', async () => {
    memoFolders.tree = { folders: [], roots: [] };
    projects.list = [];
    vi.spyOn(api, 'listMemoFolders').mockResolvedValue({ folders: [{ id: 7, name: 'Lectures', parent_id: null, project_id: null, position: 0 } as MemoFolder], roots: [] });
    vi.spyOn(api, 'listProjects').mockResolvedValue([{ id: 2, name: 'Nova', archived: false } as ProjectSummary]);
    const save = vi.spyOn(api, 'moveMemo').mockResolvedValue({} as never);
    const done = run(memo({ folder_id: 7 }), 'Déplacer vers…');
    await vi.waitFor(() => expect(dialogs.current).not.toBeNull());
    const { options, value } = dialogs.current!.choices!;
    expect(options.map((o) => o.label.trim())).toEqual(['Sans projet', 'Lectures', 'Nova']);
    expect(options.find((o) => o.value === value)!.label.trim()).toBe('Lectures');
    answer(options[2].value);
    await done;
    expect(save).toHaveBeenCalledExactlyOnceWith(1, { projectId: 2 });
  });

  it('deleting the note shown goes back to the list, another one stays', async () => {
    vi.spyOn(api, 'deleteMemo').mockResolvedValue({ trashed: true } as never);
    at('#/notes/2');
    await run(memo(), 'Supprimer');
    expect(location.hash).toBe('#/notes/2');
    at('#/notes/1');
    await run(memo(), 'Supprimer');
    expect(location.hash).toBe('#/notes');
  });

  it('tells the list about the trash after a deletion and its undo', async () => {
    const onTrashChange = vi.fn();
    vi.spyOn(api, 'deleteMemo').mockResolvedValue({ trashed: true } as never);
    const restore = vi.spyOn(api, 'restoreMemo').mockResolvedValue({} as Memo);
    await run(memo(), 'Supprimer', { onTrashChange });
    expect(onTrashChange).toHaveBeenCalledTimes(1);
    toasts.list[0].action!.run();
    await vi.waitFor(() => expect(onTrashChange).toHaveBeenCalledTimes(2));
    expect(restore).toHaveBeenCalledWith(1);
  });
});

describe('renameMemo', () => {
  async function rename(m: MemoSummary, v: string | false) {
    const update = vi.spyOn(api, 'updateMemo').mockResolvedValue(m);
    const done = renameMemo(m);
    expect(dialogs.current?.input?.value).toBe(m.title);
    answer(v);
    await done;
    return update;
  }

  it('shows, once emptied, what the lists will name the note', async () => {
    const done = renameMemo(memo());
    expect(dialogs.current?.input?.placeholder).toBe('Préparer la démo');
    answer(false);
    await done;
  });
  it('saves the title only', async () => {
    expect(await rename(memo(), 'Atelier Nova')).toHaveBeenCalledExactlyOnceWith(1, { title: 'Atelier Nova' });
  });
  it('accepts an empty name: the list then shows the first line', async () => {
    expect(await rename(memo(), '')).toHaveBeenCalledExactlyOnceWith(1, { title: '' });
  });
  it('saves nothing when cancelled or unchanged', async () => {
    expect(await rename(memo(), false)).not.toHaveBeenCalled();
    expect(await rename(memo(), 'Atelier du jeudi ')).not.toHaveBeenCalled();
  });
});
