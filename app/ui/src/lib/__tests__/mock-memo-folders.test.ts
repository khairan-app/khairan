// Note folders (#1221): the fake backend behaves like the core (`db::memo_folders`): one tree of
// projects and nested folders, a note in exactly one place, and no confidentiality of a folder's own.
import { describe, expect, it } from 'vitest';
import type { Memo, MemoFolder, MemoFolderTree, MemoImportOutcome, MemoPage, MemoSummary, MemoTrashPage, MemosChanged } from '../types';
import { createMockBackend } from '../mock';

const refuses = async (p: Promise<unknown>) => {
  try {
    await p;
  } catch (e) {
    return String(e);
  }
  throw new Error('expected a refusal');
};
const SECRET = { repoIds: null, connectors: null, correlation: null, confidential: true, retentionDays: null };

describe('mock note folders', () => {
  it('nests folders with the core rules on names, places and depth', async () => {
    const b = createMockBackend();
    const lectures = await b.invoke<MemoFolder>('create_memo_folder', { name: '  Lectures  ' });
    expect([lectures.name, lectures.parent_id, lectures.project_id, lectures.position]).toEqual(['Lectures', null, null, 0]);
    const romans = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Romans', parentId: lectures.id });
    expect([romans.parent_id, romans.project_id]).toEqual([lectures.id, null]);
    expect(await refuses(b.invoke('create_memo_folder', { name: ' ' }))).toBe('Le nom du dossier est vide.');
    expect(await refuses(b.invoke('create_memo_folder', { name: 'A/B' }))).toBe('Le nom d’un dossier ne contient pas de « / ».');
    expect(await refuses(b.invoke('create_memo_folder', { name: 'x'.repeat(201) }))).toBe('Nom du dossier trop long (plus de 200 caractères).');
    expect(await refuses(b.invoke('create_memo_folder', { name: 'lectures' }))).toBe('Un dossier porte déjà ce nom ici.');
    // The same name in another place is fine: another parent, another project.
    await b.invoke('create_memo_folder', { name: 'Lectures', parentId: lectures.id });
    await b.invoke('create_memo_folder', { name: 'Lectures', projectId: 1 });
    expect(await refuses(b.invoke('create_memo_folder', { name: 'X', parentId: lectures.id, projectId: 1 }))).toBe(
      'Ce dossier n’est pas dans ce projet.',
    );
    expect(await refuses(b.invoke('create_memo_folder', { name: 'X', parentId: 999 }))).toBe('Dossier introuvable.');
    expect(await refuses(b.invoke('create_memo_folder', { name: 'X', projectId: 999 }))).toBe('Projet introuvable.');
    expect(await refuses(b.invoke('rename_memo_folder', { id: romans.id, name: 'LECTURES' }))).toBe('Un dossier porte déjà ce nom ici.');
    expect((await b.invoke<MemoFolder>('rename_memo_folder', { id: romans.id, name: 'Polars' })).name).toBe('Polars');
    let parent = romans.id;
    for (let depth = 3; depth <= 24; depth++) parent = (await b.invoke<MemoFolder>('create_memo_folder', { name: `n${depth}`, parentId: parent })).id;
    expect(await refuses(b.invoke('create_memo_folder', { name: 'trop', parentId: parent }))).toBe('Dossiers trop imbriqués (24 niveaux au plus).');
    expect(await refuses(b.invoke('move_memo_folder', { id: lectures.id, parentId: parent }))).toBe(
      'Un dossier ne peut pas aller dans l’un de ses sous-dossiers.',
    );
  });

  it('counts notes per folder and filters the list by a folder and its sub-folders', async () => {
    const b = createMockBackend();
    const top = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Cygne', projectId: 1 });
    const sub = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Ateliers', parentId: top.id });
    const a = await b.invoke<Memo>('create_memo', { title: 'Dans le dossier', folderId: top.id });
    const c = await b.invoke<Memo>('create_memo', { title: 'Dans le sous-dossier', folderId: sub.id });
    // The folder gives the project; another one is refused.
    expect([a.project_id, a.folder_id, c.folder_id]).toEqual([1, top.id, sub.id]);
    expect(await refuses(b.invoke('create_memo', { title: 'x', folderId: top.id, projectId: 2 }))).toBe('Ce dossier n’est pas dans ce projet.');
    const tree = await b.invoke<MemoFolderTree>('list_memo_folders');
    const counts = Object.fromEntries(tree.folders.map((f) => [f.name, [f.notes, f.total]]));
    expect(counts).toEqual({ Cygne: [1, 2], Ateliers: [1, 1] });
    expect(tree.roots[0].project_id).toBeNull();
    const cygne = tree.roots.find((r) => r.project_id === 1)!;
    expect(cygne.total - cygne.notes).toBe(2);
    const inTop = await b.invoke<MemoPage>('list_memo_summaries', { filter: { folderId: top.id } });
    expect(inTop.memos.map((m) => m.title).sort()).toEqual(['Dans le dossier', 'Dans le sous-dossier']);
    expect((await b.invoke<MemoPage>('list_memo_summaries', { filter: { folderId: sub.id } })).total).toBe(1);
    expect((await b.invoke<MemoPage>('list_memo_summaries', { filter: { folderId: 999 } })).total).toBe(0);
  });

  it('moves a note within its project without changing it, and into a confidential project for good', async () => {
    const b = createMockBackend();
    const here = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Ici', projectId: 1 });
    const m = await b.invoke<Memo>('create_memo', { title: 'Plan', projectId: 1 });
    const events: MemosChanged[] = [];
    await b.listen('steno://memos', (e) => events.push(e));
    const moved = await b.invoke<MemoSummary>('move_memo', { id: m.id, folderId: here.id });
    expect([moved.folder_id, moved.revision, moved.updated_at]).toEqual([here.id, m.revision, m.updated_at]);
    expect(events).toHaveLength(1);
    // Its project changed by `update_memo`: it leaves its folder.
    expect((await b.invoke<Memo>('update_memo', { id: m.id, projectId: 2 })).folder_id).toBeNull();
    await b.invoke('set_project_settings', { id: 1, settings: SECRET });
    const back = await b.invoke<MemoSummary>('move_memo', { id: m.id, folderId: here.id });
    expect([back.project_id, back.confidential, back.revision > moved.revision]).toEqual([1, true, true]);
    // To the root of a public project: still confidential.
    const out = await b.invoke<MemoSummary>('move_memo', { id: m.id, projectId: 2 });
    expect([out.project_id, out.folder_id, out.confidential]).toEqual([2, null, true]);
  });

  it('moves a folder with its sub-folders and notes, trashed ones included, into a confidential project', async () => {
    const b = createMockBackend();
    const top = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Archives' });
    const sub = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Vieux', parentId: top.id });
    const kept = await b.invoke<Memo>('create_memo', { title: 'Gardée', folderId: sub.id });
    const gone = await b.invoke<Memo>('create_memo', { title: 'Jetée', folderId: top.id });
    await b.invoke('delete_memo', { id: gone.id });
    await b.invoke('set_project_settings', { id: 2, settings: SECRET });
    const moved = await b.invoke<MemoFolder>('move_memo_folder', { id: top.id, projectId: 2 });
    expect([moved.project_id, moved.total]).toEqual([2, 1]);
    const tree = await b.invoke<MemoFolderTree>('list_memo_folders');
    expect(tree.folders.find((f) => f.id === sub.id)?.project_id).toBe(2);
    const note = await b.invoke<Memo>('get_memo', { id: kept.id });
    expect([note.project_id, note.folder_id, note.confidential]).toEqual([2, sub.id, true]);
    const trashed = (await b.invoke<MemoTrashPage>('list_trashed_memos')).memos.find((m) => m.id === gone.id)!;
    expect([trashed.project_id, trashed.confidential]).toEqual([2, true]);
    // Back out of the confidential project: nothing becomes public.
    await b.invoke('move_memo_folder', { id: top.id });
    expect((await b.invoke<Memo>('get_memo', { id: kept.id })).confidential).toBe(true);
  });

  it('places a folder among its siblings', async () => {
    const b = createMockBackend();
    const names = ['Un', 'Deux', 'Trois'];
    const made: MemoFolder[] = [];
    for (const name of names) made.push(await b.invoke<MemoFolder>('create_memo_folder', { name }));
    await b.invoke('move_memo_folder', { id: made[2].id, position: 0 });
    const order = (await b.invoke<MemoFolderTree>('list_memo_folders')).folders.map((f) => f.name);
    expect(order).toEqual(['Trois', 'Un', 'Deux']);
  });

  it('deletes a folder: its notes to the trash, restored at their project’s root', async () => {
    const b = createMockBackend();
    const top = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Brouillons', projectId: 1 });
    const sub = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Vieux', parentId: top.id });
    const a = await b.invoke<Memo>('create_memo', { title: 'Un', folderId: top.id });
    await b.invoke<Memo>('create_memo', { title: 'Deux', folderId: sub.id });
    expect(await b.invoke<number>('delete_memo_folder', { id: top.id })).toBe(2);
    expect((await b.invoke<MemoFolderTree>('list_memo_folders')).folders).toEqual([]);
    expect(await refuses(b.invoke('get_memo', { id: a.id }))).toBe('Note introuvable.');
    const restored = await b.invoke<Memo>('restore_memo', { id: a.id });
    expect([restored.project_id, restored.folder_id]).toEqual([1, null]);
    expect(await refuses(b.invoke('delete_memo_folder', { id: top.id }))).toBe('Dossier introuvable.');
  });

  it('keeps folders through a project merge and deletion, and imports notes into their path', async () => {
    const b = createMockBackend();
    const f = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Suivi', projectId: 2 });
    await b.invoke('merge_projects', { from: 2, into: 1 });
    expect((await b.invoke<MemoFolderTree>('list_memo_folders')).folders[0]).toMatchObject({ id: f.id, project_id: 1 });
    await b.invoke('delete_project', { id: 1, deleteMeetings: false });
    expect((await b.invoke<MemoFolderTree>('list_memo_folders')).folders[0]).toMatchObject({ id: f.id, project_id: null });
    await b.invoke('create_memo_folder', { name: 'tech' });
    const out = await b.invoke<MemoImportOutcome>('import_memos', { path: '/home/demo/Coffre' });
    const tree = await b.invoke<MemoFolderTree>('list_memo_folders');
    // `Tech/Architecture.md` reuses the folder « tech » (case aside).
    expect(tree.folders.map((x) => x.name).sort()).toEqual(['Suivi', 'tech']);
    const imported = await Promise.all(out.created.map((id) => b.invoke<Memo>('get_memo', { id })));
    expect(imported.find((m) => m.title === 'Architecture cible')?.folder_id).toBe(tree.folders.find((x) => x.name === 'tech')?.id);
    expect(imported.find((m) => m.title === 'Plan Q3')?.folder_id).toBeNull();
  });

  it('imports notes into a chosen folder, their folders below it, and refuses a folder of another project', async () => {
    const b = createMockBackend();
    await b.invoke('set_project_settings', { id: 1, settings: SECRET });
    const top = await b.invoke<MemoFolder>('create_memo_folder', { name: 'Archives', projectId: 1 });
    const year = await b.invoke<MemoFolder>('create_memo_folder', { name: '2026', parentId: top.id });
    expect(await refuses(b.invoke('import_memos', { path: '/home/demo/Coffre', folderId: year.id, projectId: 2 }))).toBe('Ce dossier n’est pas dans ce projet.');
    expect(await refuses(b.invoke('import_memos', { path: '/home/demo/Coffre', folderId: 999 }))).toBe('Dossier introuvable.');
    const out = await b.invoke<MemoImportOutcome>('import_memos', { path: '/home/demo/Coffre', folderId: year.id });
    const tree = await b.invoke<MemoFolderTree>('list_memo_folders');
    const tech = tree.folders.find((x) => x.name === 'Tech');
    expect([tech?.parent_id, tech?.project_id]).toEqual([year.id, 1]);
    const imported = await Promise.all(out.created.map((id) => b.invoke<Memo>('get_memo', { id })));
    expect(imported.map((m) => [m.title, m.project_id, m.folder_id, m.confidential])).toEqual([
      ['Plan Q3', 1, year.id, true],
      ['Architecture cible', 1, tech?.id, true],
    ]);
  });
});
