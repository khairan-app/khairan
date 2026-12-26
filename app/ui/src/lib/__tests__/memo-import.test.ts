import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MemoImportPreview } from '../types';
import { closeMemoImport, memoImport, openMemoImport, openMemoImportPath, shownPlace } from '../memoImport.svelte';
import { memoFolders, notesPlace } from '../memoFolders.svelte';
import { toasts } from '../ui.svelte';
import { memoSync } from '../memoSync.svelte';
import MemoImportDialog from '../components/MemoImportDialog.svelte';

const env = vi.hoisted(() => ({ tauri: true }));
const mocks = vi.hoisted(() => ({
  pickMemoImport: vi.fn(),
  inspectMemoImport: vi.fn(),
  importMemos: vi.fn(),
  listProjects: vi.fn(),
  listMemoFolders: vi.fn(),
  listMemoSyncLinks: vi.fn(),
  createMemoFolder: vi.fn(),
  linkMemoFolder: vi.fn(),
  deleteMemoFolder: vi.fn(),
}));
vi.mock('../api', () => ({
  get isTauri() {
    return env.tauri;
  },
  api: {
    pickMemoImport: (...a: unknown[]) => mocks.pickMemoImport(...a),
    inspectMemoImport: (...a: unknown[]) => mocks.inspectMemoImport(...a),
    importMemos: (...a: unknown[]) => mocks.importMemos(...a),
    listProjects: (...a: unknown[]) => mocks.listProjects(...a),
    listMemoFolders: (...a: unknown[]) => mocks.listMemoFolders(...a),
    listMemoSyncLinks: (...a: unknown[]) => mocks.listMemoSyncLinks(...a),
    createMemoFolder: (...a: unknown[]) => mocks.createMemoFolder(...a),
    linkMemoFolder: (...a: unknown[]) => mocks.linkMemoFolder(...a),
    deleteMemoFolder: (...a: unknown[]) => mocks.deleteMemoFolder(...a),
  },
  onEvent: () => () => {},
}));

const preview: MemoImportPreview = {
  path: '/home/demo/Coffre',
  name: 'Coffre',
  source: 'folder',
  truncated: false,
  new_count: 2,
  existing_count: 1,
  error_count: 1,
  links_converted: 3,
  unresolved_links: 1,
  attachments: 2,
  items: [
    { key: 'Plan.md', title: 'Plan Q3', created_at: '2026-04-01T09:00:00+02:00', updated_at: '2026-04-05T18:00:00+02:00', tags: ['roadmap'], links: 2, unresolved_links: 1, attachments: 1, existing: null, error: null },
    { key: 'Deja.md', title: 'Déjà là', created_at: '2026-04-02T09:00:00+02:00', updated_at: '2026-04-02T09:00:00+02:00', tags: [], links: 0, unresolved_links: 0, attachments: 0, existing: 12, error: null },
    { key: 'Vide.txt', title: 'Vide', created_at: null, updated_at: null, tags: [], links: 0, unresolved_links: 0, attachments: 0, existing: null, error: 'La note est vide.' },
    { key: 'Archi.md', title: 'Architecture', created_at: '2026-04-03T10:00:00+02:00', updated_at: '2026-04-03T10:00:00+02:00', tags: ['tech'], links: 1, unresolved_links: 0, attachments: 1, existing: null, error: null },
  ],
};

let target: HTMLElement;
const components: ReturnType<typeof mount>[] = [];

async function settle() {
  for (let i = 0; i < 4; i++) {
    await tick();
    await Promise.resolve();
  }
  flushSync();
}

function button(name: string): HTMLButtonElement {
  const b = [...target.querySelectorAll('button')].find((x) => x.textContent?.trim() === name);
  if (!b) throw new Error(`no button ${name}`);
  return b;
}

const boxes = () => [...target.querySelectorAll<HTMLInputElement>('ul input[type="checkbox"]')];

beforeEach(() => {
  env.tauri = true;
  location.hash = '#/notes';
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  for (const m of Object.values(mocks)) m.mockReset();
  mocks.listProjects.mockResolvedValue([]);
  mocks.listMemoFolders.mockResolvedValue({ folders: [], roots: [] });
  mocks.listMemoSyncLinks.mockResolvedValue([]);
  memoSync.links = [];
  notesPlace.project = 'all';
  notesPlace.folder = null;
  target = document.createElement('div');
  document.body.appendChild(target);
  closeMemoImport();
  toasts.list = [];
});

afterEach(() => {
  for (const c of components.splice(0)) unmount(c);
  target.remove();
});

describe('memo import dialog', () => {
  it('picks a folder in the app and previews links and attachments', async () => {
    components.push(mount(MemoImportDialog, { target }));
    openMemoImport();
    await settle();
    mocks.pickMemoImport.mockResolvedValue('/home/demo/Coffre');
    mocks.inspectMemoImport.mockResolvedValue(preview);
    button('Choisir un dossier…').click();
    await settle();
    expect(mocks.pickMemoImport).toHaveBeenCalledWith(true);
    expect(mocks.inspectMemoImport).toHaveBeenCalledWith('/home/demo/Coffre');
    expect(target.textContent).toContain('Dossier · 2 nouvelles notes · 1 déjà présente · 1 non importable');
    expect(target.textContent).toContain('3 liens convertis · 1 lien non résolu · 2 pièces jointes');
  });

  it('outside the app asks for a path', async () => {
    env.tauri = false;
    components.push(mount(MemoImportDialog, { target }));
    openMemoImport();
    await settle();
    expect(target.querySelector('input[aria-label="Chemin du dossier, du fichier (.md, .txt) ou de l’archive (.zip)"]')).not.toBeNull();
    expect(() => button('Choisir un dossier…')).toThrow();
  });

  it('selects only importable notes and imports the chosen subset', async () => {
    components.push(mount(MemoImportDialog, { target }));
    mocks.inspectMemoImport.mockResolvedValue(preview);
    await openMemoImportPath(preview.path);
    await settle();
    expect(memoImport.open).toBe(true);
    expect(boxes().map((b) => [b.checked, b.disabled])).toEqual([
      [true, false],
      [false, true],
      [false, true],
      [true, false],
    ]);
    // Uncheck the last item.
    boxes()[3].click();
    await settle();
    mocks.importMemos.mockResolvedValue({ created: [42], existing: 0, attachments: 1, links_converted: 2, failed: [] });
    button('Importer 1 note').click();
    await settle();
    expect(mocks.importMemos).toHaveBeenCalledWith(preview.path, ['Plan.md'], { projectId: null, confidential: false });
    expect(memoImport.open).toBe(false);
    expect(toasts.list.map((x) => x.text)).toContain('1 note importée.');
  });

  it('displays failed items when import partially fails', async () => {
    components.push(mount(MemoImportDialog, { target }));
    mocks.inspectMemoImport.mockResolvedValue(preview);
    await openMemoImportPath(preview.path);
    await settle();
    mocks.importMemos.mockResolvedValue({
      created: [42],
      existing: 0,
      attachments: 0,
      links_converted: 0,
      failed: [{ key: 'Archi.md', title: 'Architecture', error: 'Ce projet est archivé.' }],
    });
    button('Importer 2 notes').click();
    await settle();
    expect(memoImport.open).toBe(true);
    expect(target.textContent).toContain('1 élément n’a pas pu être importé');
    expect(target.textContent).toContain('Ce projet est archivé.');
    button('Fermer').click();
    await settle();
    expect(memoImport.open).toBe(false);
  });

  describe('destination (#1243)', () => {
    const project = (id: number, name: string, confidential = false) => ({
      id, name, confidential, archived: false, created_at: '2026-01-05T09:00:00Z', updated_at: '2026-01-05T09:00:00Z',
      meeting_count: 0, last_meeting_at: null, color: null,
    });
    const folder = (id: number, name: string, parent_id: number | null, project_id: number | null, position = 0) => ({
      id, name, parent_id, project_id, position, created_at: '2026-01-05T09:00:00Z', notes: 0, total: 0,
    });
    const tree = {
      folders: [folder(7, 'Archives', null, 3), folder(8, '2026', 7, 3), folder(9, 'Vrac', null, null)],
      roots: [],
    };
    const select = () => target.querySelector<HTMLSelectElement>('select[data-memo-import-dest]')!;
    const secretBox = () => [...target.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')].at(-1)!;

    beforeEach(() => {
      mocks.listProjects.mockResolvedValue([project(3, 'Cygne'), project(4, 'Phare', true)]);
      mocks.listMemoFolders.mockResolvedValue(tree);
      memoFolders.tree = tree;
    });

    it('shows the whole tree and imports into the folder it was started from, its sub-folders below it', async () => {
      components.push(mount(MemoImportDialog, { target }));
      openMemoImport({ projectId: 3, folderId: 8 });
      mocks.inspectMemoImport.mockResolvedValue(preview);
      await openMemoImportPath(preview.path);
      await settle();
      const options = [...select().options].map((o) => [o.value, o.textContent?.replace(/\u00a0/g, '·')]);
      expect(options).toEqual([
        ['p:none', 'Sans projet'],
        ['f:9', '···Vrac'],
        ['p:3', 'Cygne'],
        ['f:7', '···Archives'],
        ['f:8', '······2026'],
        ['p:4', 'Phare'],
      ]);
      expect(select().value).toBe('f:8');
      expect(target.textContent).toContain('Les sous-dossiers de l’import sont recréés dans ce dossier.');
      mocks.importMemos.mockResolvedValue({ created: [42, 43], existing: 0, attachments: 0, links_converted: 0, failed: [] });
      button('Importer 2 notes').click();
      await settle();
      expect(mocks.importMemos).toHaveBeenCalledWith(preview.path, ['Plan.md', 'Archi.md'], { folderId: 8, confidential: false });
    });

    it('imports at a project’s root, and a confidential project’s notes are confidential', async () => {
      components.push(mount(MemoImportDialog, { target }));
      openMemoImport({ projectId: null, folderId: null });
      mocks.inspectMemoImport.mockResolvedValue(preview);
      await openMemoImportPath(preview.path);
      await settle();
      expect(select().value).toBe('p:none');
      select().value = 'p:4';
      select().dispatchEvent(new Event('change', { bubbles: true }));
      await settle();
      expect([secretBox().checked, secretBox().disabled]).toEqual([true, true]);
      expect(target.textContent).toContain('comme toutes les notes de ce projet confidentiel');
      select().value = 'p:3';
      select().dispatchEvent(new Event('change', { bubbles: true }));
      await settle();
      expect([secretBox().checked, secretBox().disabled]).toEqual([false, false]);
      mocks.importMemos.mockResolvedValue({ created: [42, 43], existing: 0, attachments: 0, links_converted: 0, failed: [] });
      button('Importer 2 notes').click();
      await settle();
      expect(mocks.importMemos).toHaveBeenCalledWith(preview.path, ['Plan.md', 'Archi.md'], { projectId: 3, confidential: false });
    });

    it('a folder gone meanwhile falls back to « Sans projet »', async () => {
      components.push(mount(MemoImportDialog, { target }));
      openMemoImport({ projectId: 3, folderId: 99 });
      mocks.inspectMemoImport.mockResolvedValue(preview);
      await openMemoImportPath(preview.path);
      await settle();
      expect(select().value).toBe('p:none');
    });

    it('is preselected to the place the Notes list shows', () => {
      expect(shownPlace()).toEqual({ projectId: null, folderId: null });
      notesPlace.project = '3';
      expect(shownPlace()).toEqual({ projectId: 3, folderId: null });
      notesPlace.project = 'none';
      expect(shownPlace()).toEqual({ projectId: null, folderId: null });
      notesPlace.project = 'all';
      notesPlace.folder = 8;
      expect(shownPlace()).toEqual({ projectId: 3, folderId: 8 });
      openMemoImport();
      expect(memoImport.dest).toEqual({ projectId: 3, folderId: 8 });
    });
  });

  describe('« Garder synchronisé avec ce dossier » (#1245)', () => {
    const syncBox = () => target.querySelector<HTMLInputElement>('input[data-memo-import-sync]');
    const syncLink = { id: 5, project_id: null, folder_id: 31, dir: '/home/demo/Coffre', state: 'syncing', last_sync_at: null, last_error: null, files: 0, conflicts: 0, withheld: 0, pending_deletions: 0, kept_by: null, waiting: false, file_errors: [], git: false, pending_wikilinks: null };
    const tree = { folders: [{ id: 9, name: 'Coffre', parent_id: null, project_id: null, position: 0, created_at: '2026-01-05T09:00:00Z', notes: 0, total: 0 }], roots: [] };

    it('is offered for a folder only', async () => {
      components.push(mount(MemoImportDialog, { target }));
      for (const source of ['file', 'zip'] as const) {
        mocks.inspectMemoImport.mockResolvedValue({ ...preview, source });
        await openMemoImportPath(preview.path);
        await settle();
        expect(syncBox()).toBeNull();
      }
      mocks.inspectMemoImport.mockResolvedValue(preview);
      await openMemoImportPath(preview.path);
      await settle();
      expect(syncBox()).not.toBeNull();
    });

    it('links a new folder named after the source instead of importing the chosen notes', async () => {
      mocks.listMemoFolders.mockResolvedValue(tree);
      memoFolders.tree = tree;
      components.push(mount(MemoImportDialog, { target }));
      openMemoImport({ projectId: null, folderId: null });
      mocks.inspectMemoImport.mockResolvedValue(preview);
      await openMemoImportPath(preview.path);
      await settle();
      syncBox()!.click();
      await settle();
      // Every file is synced, and a synced folder is never confidential.
      expect(boxes().every((b) => b.disabled)).toBe(true);
      const secret = [...target.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')].at(-1)!;
      expect([secret.checked, secret.disabled]).toEqual([false, true]);
      expect(target.textContent).toContain('Un dossier « Coffre 2 » est créé dans la destination.');
      mocks.createMemoFolder.mockResolvedValue({ ...tree.folders[0], id: 31, name: 'Coffre 2' });
      mocks.linkMemoFolder.mockResolvedValue(syncLink);
      button('Importer et synchroniser').click();
      await settle();
      expect(mocks.importMemos).not.toHaveBeenCalled();
      expect(mocks.createMemoFolder).toHaveBeenCalledWith('Coffre 2', { projectId: null });
      expect(mocks.linkMemoFolder).toHaveBeenCalledWith('/home/demo/Coffre', { folderId: 31 });
      expect(memoSync.links.map((l) => l.id)).toEqual([5]);
      expect(memoImport.open).toBe(false);
      expect(notesPlace.folder).toBe(31);
    });

    it('removes the folder it created when the link is refused, and is refused at a synced destination', async () => {
      components.push(mount(MemoImportDialog, { target }));
      openMemoImport({ projectId: null, folderId: null });
      mocks.inspectMemoImport.mockResolvedValue(preview);
      await openMemoImportPath(preview.path);
      await settle();
      syncBox()!.click();
      await settle();
      mocks.createMemoFolder.mockResolvedValue({ ...tree.folders[0], id: 32 });
      mocks.linkMemoFolder.mockRejectedValue(new Error('Ce dossier est déjà synchronisé.'));
      button('Importer et synchroniser').click();
      await settle();
      expect(mocks.deleteMemoFolder).toHaveBeenCalledWith(32);
      expect(target.querySelector('[role="alert"]')?.textContent).toBe('Ce dossier est déjà synchronisé.');
      expect(memoImport.open).toBe(true);
    });

    it('is refused at a destination already synced, and in a confidential project', async () => {
      const cygne = { id: 3, name: 'Cygne', confidential: false, archived: false, created_at: '2026-01-05T09:00:00Z', updated_at: null, meeting_count: 0, last_meeting_at: null };
      mocks.listProjects.mockResolvedValue([cygne, { ...cygne, id: 4, name: 'Phare', confidential: true }]);
      mocks.listMemoSyncLinks.mockResolvedValue([{ ...syncLink, folder_id: null, project_id: 3, dir: '/home/demo/Cygne' }]);
      components.push(mount(MemoImportDialog, { target }));
      openMemoImport({ projectId: 3, folderId: null });
      mocks.inspectMemoImport.mockResolvedValue(preview);
      await openMemoImportPath(preview.path);
      await settle();
      expect([syncBox()!.checked, syncBox()!.disabled]).toEqual([false, true]);
      expect(target.textContent).toContain('La destination est déjà synchronisée avec /home/demo/Cygne.');
      const select = target.querySelector<HTMLSelectElement>('select[data-memo-import-dest]')!;
      select.value = 'p:4';
      select.dispatchEvent(new Event('change', { bubbles: true }));
      await settle();
      expect(syncBox()!.disabled).toBe(true);
      expect(target.textContent).toContain('Un projet confidentiel ne peut pas être synchronisé.');
      select.value = 'p:none';
      select.dispatchEvent(new Event('change', { bubbles: true }));
      await settle();
      expect(syncBox()!.disabled).toBe(false);
    });
  });
});
