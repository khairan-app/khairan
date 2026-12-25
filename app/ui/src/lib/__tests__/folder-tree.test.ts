// The note folders' tree in the sidebar (#1221): the WAI-ARIA tree keys, the place it shows in the
// Notes list, and its actions (create, rename, move, delete with a confirmation).
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MemoFolder, MemoFolderTree, ProjectSummary } from '../types';

const mocks = vi.hoisted(() => ({
  tree: { folders: [], roots: [] } as MemoFolderTree,
  listMemoFolders: vi.fn(),
  createMemoFolder: vi.fn(),
  renameMemoFolder: vi.fn(),
  moveMemoFolder: vi.fn(),
  deleteMemoFolder: vi.fn(),
  moveMemo: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (mocks as Record<string, unknown>)[k] ?? (async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

import FolderTree from '../components/FolderTree.svelte';
import { closeContextMenu, contextMenu } from '../contextMenu.svelte';
import { dialogs } from '../ui.svelte';
import { expandedNodes, notesPlace } from '../memoFolders.svelte';
import { projects } from '../projects.svelte';

const folder = (id: number, name: string, parent: number | null, project: number | null, total = 0): MemoFolder => ({
  id, parent_id: parent, project_id: project, name, position: id, created_at: '2026-12-01T09:00:00+01:00', notes: total, total,
});
const project = (id: number, name: string, confidential = false): ProjectSummary => ({
  id, name, context: '', template: null, archived: false, confidential, created_at: '2026-12-01T09:00:00+01:00', updated_at: null,
  meeting_count: 0, open_actions: 0, last_meeting_at: null, next_meeting_at: null,
});

async function settle() {
  for (let i = 0; i < 4; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
const items = () => [...target.querySelectorAll<HTMLElement>('[role="treeitem"]')];
const names = () => items().map((el) => el.querySelector('.name')?.textContent);
const focused = () => (document.activeElement as HTMLElement | null)?.querySelector('.name')?.textContent;
const key = (k: string) => {
  document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true }));
  flushSync();
};
/** Answers the dialog the tree opened. */
async function answer(v: string | boolean | null) {
  await settle();
  const d = dialogs.current;
  expect(d).not.toBeNull();
  dialogs.current = null;
  d!.resolve(v);
  await settle();
}

let target: HTMLElement;
let component: ReturnType<typeof mount> | undefined;
beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  localStorage.clear();
  expandedNodes.keys = [];
  notesPlace.project = 'all';
  notesPlace.folder = null;
  dialogs.current = null;
  closeContextMenu();
  projects.list = [project(10, 'Cygne'), project(20, 'Phare', true)];
  mocks.tree = {
    folders: [folder(1, 'Lectures', null, null, 3), folder(2, 'Romans', 1, null, 2), folder(5, 'Suivi', null, 10, 1)],
    roots: [{ project_id: null, notes: 1, total: 4 }, { project_id: 10, notes: 0, total: 1 }],
  };
  for (const f of [mocks.listMemoFolders, mocks.createMemoFolder, mocks.renameMemoFolder, mocks.moveMemoFolder, mocks.deleteMemoFolder, mocks.moveMemo]) f.mockReset();
  mocks.listMemoFolders.mockImplementation(async () => mocks.tree);
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.remove();
});

describe('FolderTree', () => {
  it('moves with the tree keys, opens and closes nodes, and shows the place chosen', async () => {
    component = mount(FolderTree, { target });
    await settle();
    expect(target.querySelector('[role="tree"]')).not.toBeNull();
    expect(names()).toEqual(['Sans projet', 'Cygne', 'Phare']);
    // One item in the tab order.
    expect(items().filter((el) => el.tabIndex === 0)).toHaveLength(1);
    items()[0].focus();
    expect(items()[0].getAttribute('aria-expanded')).toBe('false');
    key('ArrowRight');
    expect(names()).toEqual(['Sans projet', 'Lectures', 'Cygne', 'Phare']);
    expect(items()[0].getAttribute('aria-expanded')).toBe('true');
    key('ArrowRight');
    await settle();
    expect(focused()).toBe('Lectures');
    expect(items()[1].getAttribute('aria-level')).toBe('2');
    key('ArrowRight');
    key('ArrowRight');
    await settle();
    expect(focused()).toBe('Romans');
    key('ArrowLeft');
    await settle();
    expect(focused()).toBe('Lectures');
    key('Enter');
    expect([notesPlace.folder, notesPlace.project]).toEqual([1, 'all']);
    expect(items()[1].getAttribute('aria-selected')).toBe('true');
    key('End');
    await settle();
    expect(focused()).toBe('Phare');
    key(' ');
    expect([notesPlace.folder, notesPlace.project]).toEqual([null, '20']);
    // The nodes opened are kept on this computer.
    expect(JSON.parse(localStorage.getItem('khairan.notes.folders.expanded') ?? '[]')).toEqual(['p:none', 'f:1']);
  });

  it('creates a sub-folder under the focused folder, and renames one with F2', async () => {
    expandedNodes.keys = ['p:none'];
    component = mount(FolderTree, { target });
    await settle();
    items()[1].focus();
    mocks.createMemoFolder.mockImplementation(async (name: string, at: { parentId?: number }) => {
      const f = folder(9, name, at.parentId ?? null, null);
      mocks.tree = { ...mocks.tree, folders: [...mocks.tree.folders, f] };
      return f;
    });
    (target.querySelector('[data-folder-new]') as HTMLButtonElement).click();
    await answer('Polars');
    expect(mocks.createMemoFolder).toHaveBeenCalledWith('Polars', { parentId: 1 });
    expect(names()).toContain('Polars');
    items()[1].focus();
    key('F2');
    expect(dialogs.current?.input?.value).toBe('Lectures');
    await answer('Lectures du soir');
    expect(mocks.renameMemoFolder).toHaveBeenCalledWith(1, 'Lectures du soir');
  });

  it('deletes a folder only once confirmed, saying how many notes go to the trash', async () => {
    expandedNodes.keys = ['p:none'];
    component = mount(FolderTree, { target });
    await settle();
    items()[1].focus();
    key('Delete');
    await settle();
    expect(dialogs.current?.danger).toBe(true);
    expect(dialogs.current?.message).toMatch(/3 notes/);
    await answer(null);
    expect(mocks.deleteMemoFolder).not.toHaveBeenCalled();
    items()[1].focus();
    key('Delete');
    mocks.deleteMemoFolder.mockResolvedValue(3);
    await answer(true);
    expect(mocks.deleteMemoFolder).toHaveBeenCalledWith(1);
    // A root is not deleted.
    items()[0].focus();
    key('Delete');
    await settle();
    expect(dialogs.current).toBeNull();
  });

  it('asks before a folder moved by drag and drop makes its notes confidential', async () => {
    expandedNodes.keys = ['p:none'];
    component = mount(FolderTree, { target });
    await settle();
    const data = new Map<string, string>();
    const transfer = {
      get types() {
        return [...data.keys()];
      },
      setData: (k: string, v: string) => data.set(k, v),
      getData: (k: string) => data.get(k) ?? '',
      effectAllowed: 'all',
      dropEffect: 'none',
    };
    const drag = (el: HTMLElement, type: string) => {
      const e = new Event(type, { bubbles: true, cancelable: true }) as DragEvent;
      Object.defineProperty(e, 'dataTransfer', { value: transfer });
      el.dispatchEvent(e);
      flushSync();
      return e;
    };
    const lectures = items()[1];
    drag(lectures, 'dragstart');
    // Never into itself.
    expect(drag(lectures, 'dragover').defaultPrevented).toBe(false);
    const phare = items().find((el) => el.dataset.treeKey === 'p:20')!;
    expect(drag(phare, 'dragover').defaultPrevented).toBe(true);
    drag(phare, 'drop');
    await settle();
    expect(dialogs.current?.title).toMatch(/projet confidentiel/);
    await answer(true);
    expect(mocks.moveMemoFolder).toHaveBeenCalledWith(1, { projectId: 20 });
    // A note of the list dropped on a folder goes into it.
    data.clear();
    data.set('application/x-khairan-note', '7');
    const suivi = items().find((el) => el.dataset.treeKey === 'p:10')!;
    drag(suivi, 'drop');
    await settle();
    expect(mocks.moveMemo).toHaveBeenCalledWith(7, { projectId: 10 });
  });

  const rightClick = (name: string) => {
    items().find((el) => el.querySelector('.name')?.textContent === name)!.querySelector('.name')!
      .dispatchEvent(new MouseEvent('contextmenu', { clientX: 30, clientY: 30, bubbles: true, cancelable: true }));
    flushSync();
    return contextMenu.current!;
  };
  const entry = (label: string) => contextMenu.current!.items.find((i) => i.label === label)!;

  it('right-click opens the menu of that folder, not of the current one, and leaves the list as it is', async () => {
    expandedNodes.keys = ['p:none', 'f:1'];
    component = mount(FolderTree, { target });
    await settle();
    items()[1].click();
    flushSync();
    expect(notesPlace.folder).toBe(1);
    expect(rightClick('Romans').label).toBe('Actions sur « Romans »');
    expect(notesPlace.folder).toBe(1);
    void entry('Renommer…').action();
    await settle();
    expect(dialogs.current?.input?.value).toBe('Romans');
    await answer('Essais');
    expect(mocks.renameMemoFolder).toHaveBeenCalledWith(2, 'Essais');
  });

  it('right-click on a project’s root: nothing to rename or delete, a folder to create in it', async () => {
    component = mount(FolderTree, { target });
    await settle();
    rightClick('Cygne');
    expect(entry('Renommer…').disabled).toBe(true);
    expect(entry('Supprimer…').disabled).toBe(true);
    void entry('Nouveau dossier…').action();
    await settle();
    expect(dialogs.current?.title).toBe('Nouveau dossier dans « Cygne »');
  });
});
