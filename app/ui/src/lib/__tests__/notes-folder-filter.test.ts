// The Notes list shown for a folder of the sidebar tree (#1221): it asks the core for that folder
// and its sub-folders, keeps a note moved into one of them and drops one moved out, and a note
// row says its folder.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MemoFilter, MemoFolder, MemoFolderTree, MemoPage, MemoSummary } from '../types';

const mocks = vi.hoisted(() => ({
  listMemoSummaries: vi.fn(),
  listDayNotes: vi.fn(async () => ({ memos: [], next: null, total: 0 })),
  listMemoFolders: vi.fn(),
  listTags: vi.fn(async () => []),
  listTrashedMemos: vi.fn(async () => ({ memos: [], total: 0 })),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  isHttp: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = mocks.handlers.get(name) ?? new Set();
    set.add(f);
    mocks.handlers.set(name, set);
    return () => set.delete(f);
  },
  onResync: () => () => {},
}));

import Notes from '../../routes/Notes.svelte';
import { router } from '../router.svelte';
import { projects } from '../projects.svelte';
import { notesPlace, showFolder } from '../memoFolders.svelte';

const folder = (id: number, name: string, parent: number | null): MemoFolder => ({
  id, parent_id: parent, project_id: null, name, position: id, created_at: '2026-12-01T09:00:00+01:00', notes: 0, total: 0,
});
const tree: MemoFolderTree = { folders: [folder(1, 'Lectures', null), folder(2, 'Romans', 1), folder(3, 'Idées', null)], roots: [] };
const note = (id: number, title: string, folder_id: number | null, minutes = 0): MemoSummary => ({
  id, title, first_line: '', excerpt: '', project_id: null, folder_id, confidential: false, source: 'typed', tags: [],
  created_at: '2026-12-10T09:00:00+01:00', updated_at: new Date(Date.UTC(2026, 11, 10, 12, minutes)).toISOString(), revision: 1,
});
let notes: MemoSummary[] = [];

async function settle(ms = 0) {
  if (ms) await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
const titles = () => [...target.querySelectorAll('.mlist a.mitem .title')].map((e) => e.textContent?.trim());
const emitMemos = (payload: unknown) => {
  for (const f of mocks.handlers.get('steno://memos') ?? []) f(payload);
};

let target: HTMLElement;
let component: ReturnType<typeof mount> | undefined;
beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers.clear();
  notes = [note(1, 'Dune', 2, 3), note(2, 'Le Horla', 1, 2), note(3, 'Vélo', 3, 1), note(4, 'Sans dossier', null, 0)];
  mocks.listMemoFolders.mockReset();
  mocks.listMemoFolders.mockResolvedValue(tree);
  mocks.listMemoSummaries.mockReset();
  mocks.listMemoSummaries.mockImplementation(async (f: MemoFilter = {}): Promise<MemoPage> => {
    // As the core: the folder and its sub-folders.
    const keep = f.folderId === 1 ? [1, 2] : f.folderId === undefined ? null : [f.folderId];
    const memos = notes.filter((m) => keep === null || (m.folder_id != null && keep.includes(m.folder_id)));
    return { memos, next: null, total: memos.length };
  });
  projects.list = [];
  projects.loaded = true;
  router.route = { path: '/notes', parts: ['notes'], query: {} };
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.remove();
});

describe('Notes list of a folder', () => {
  it('asks for the folder shown and keeps its sub-folders’ notes when they change', async () => {
    component = mount(Notes, { target });
    await settle();
    expect(titles()).toEqual(['Dune', 'Le Horla', 'Vélo', 'Sans dossier']);
    showFolder(1);
    await settle();
    expect(mocks.listMemoSummaries).toHaveBeenLastCalledWith(expect.objectContaining({ folderId: 1 }));
    expect(mocks.listMemoSummaries.mock.lastCall?.[0]).not.toHaveProperty('projectId');
    expect(titles()).toEqual(['Dune', 'Le Horla']);
    expect(target.querySelector('[data-notes-folder]')?.textContent?.trim()).toBe('Lectures');
    // « Nouvelle note » files the new note in the folder shown.
    expect(target.querySelector('a.btn[href*="notes/new"]')?.getAttribute('href')).toBe('#/notes/new?folder=1');
    // A row says its folder.
    expect(target.querySelector('.mlist a.mitem')?.textContent).toContain('Romans');

    const calls = mocks.listMemoSummaries.mock.calls.length;
    // Moved into a sub-folder: it joins; moved out: it leaves. No list read for either.
    emitMemos({ id: 3, change: 'meta', memo: note(3, 'Vélo', 2, 5), write_id: null, links_changed: false });
    await settle(50);
    expect(titles()).toEqual(['Vélo', 'Dune', 'Le Horla']);
    emitMemos({ id: 2, change: 'meta', memo: note(2, 'Le Horla', 3, 2), write_id: null, links_changed: false });
    await settle(50);
    expect(titles()).toEqual(['Vélo', 'Dune']);
    expect(mocks.listMemoSummaries.mock.calls.length).toBe(calls);

    // The chip's ✕ shows every note again.
    (target.querySelector('[data-notes-folder] button') as HTMLButtonElement).click();
    await settle();
    expect(notesPlace.folder).toBeNull();
    expect(mocks.listMemoSummaries.mock.lastCall?.[0]).not.toHaveProperty('folderId');
  });
});
