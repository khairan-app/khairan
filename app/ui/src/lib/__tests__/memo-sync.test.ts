// Notes synced with a folder on disk (#1245): which tree rows a link covers and which can be linked,
// how a link's state reads, the store fed by `steno://memo-sync`, and the link dialog (git warning,
// refusal for a confidential project).
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MemoFolder, MemoFolderTree, MemoSyncLink, MemoSyncPreview, ProjectSummary } from '../types';

const env = vi.hoisted(() => ({ tauri: true, listeners: new Map<string, ((p: unknown) => void)[]>() }));
const mocks = vi.hoisted(() => ({
  listMemoSyncLinks: vi.fn(),
  pickMemoSyncFolder: vi.fn(),
  inspectMemoSyncFolder: vi.fn(),
  linkMemoFolder: vi.fn(),
  unlinkMemoFolder: vi.fn(),
  resumeMemoSync: vi.fn(),
  updateRenamedWikilinks: vi.fn(),
}));
vi.mock('../api', () => ({
  get isTauri() {
    return env.tauri;
  },
  api: new Proxy({}, { get: (_, k: string) => (mocks as Record<string, unknown>)[k] ?? (async () => null) }),
  onEvent: (name: string, cb: (p: unknown) => void) => {
    env.listeners.set(name, [...(env.listeners.get(name) ?? []), cb]);
    return () => env.listeners.set(name, (env.listeners.get(name) ?? []).filter((x) => x !== cb));
  },
}));

import { canLink, coveringLink, freeFolderName, insideLink, linkBlocker, linkForRow, linkTargetLabel, syncStatus, syncWord } from '../memoSync';
import { closeMemoSync, keepFolderHere, memoSync, openMemoSync, resumeLink, unlinkMemoSync, updateRenamedWikilinks, useMemoSync } from '../memoSync.svelte';
import { treeRows } from '../memoFolders';
import { memoFolders } from '../memoFolders.svelte';
import { projects } from '../projects.svelte';
import { dialogs, toasts } from '../ui.svelte';
import MemoSyncDialog from '../components/MemoSyncDialog.svelte';

const folder = (id: number, name: string, parent: number | null, project: number | null): MemoFolder => ({
  id, parent_id: parent, project_id: project, name, position: id, created_at: '2026-12-01T09:00:00+01:00', notes: 0, total: 0,
});
const project = (id: number, name: string, confidential = false): ProjectSummary => ({
  id, name, context: '', template: null, archived: false, confidential, created_at: '2026-12-01T09:00:00+01:00', updated_at: null,
  meeting_count: 0, open_actions: 0, last_meeting_at: null, next_meeting_at: null,
});
const link = (id: number, at: { project?: number; folder?: number }, patch: Partial<MemoSyncLink> = {}): MemoSyncLink => ({
  id, project_id: at.project ?? null, folder_id: at.folder ?? null, dir: `/home/demo/Coffre${id}`, state: 'active',
  last_sync_at: null, last_error: null, files: 3, conflicts: 0, withheld: 0, pending_deletions: 0, kept_by: null, waiting: false, file_errors: [], git: false,
  pending_wikilinks: null, ...patch,
});

// « Cygne » (1) holds « Plans › 2027 »; « Hublot » (2) holds « Idées »; « Phare » (3) is confidential; « Vrac » is in no project.
const tree: MemoFolderTree = {
  folders: [folder(10, 'Plans', null, 1), folder(11, '2027', 10, 1), folder(20, 'Idées', null, 2), folder(30, 'Vrac', null, null)],
  roots: [],
};
const list = [project(1, 'Cygne'), project(2, 'Hublot'), project(3, 'Phare', true)];
const rows = () => treeRows(tree, list, new Set(['p:1', 'f:10', 'p:2', 'p:none']));
const row = (key: string) => rows().find((r) => r.key === key)!;

describe('which rows a link covers', () => {
  const links = [link(1, { project: 1 }), link(2, { folder: 20 })];

  it('finds the link of a project root and of a folder, and the one a row is under', () => {
    expect(linkForRow(links, row('p:1'))?.id).toBe(1);
    expect(linkForRow(links, row('f:20'))?.id).toBe(2);
    expect(linkForRow(links, row('f:10'))).toBeNull();
    expect(insideLink(links, row('f:11'), tree.folders)?.id).toBe(1);
    expect(insideLink(links, row('p:1'), tree.folders)).toBeNull();
    expect(coveringLink(links, { projectId: 1, folderId: 11 }, tree.folders)?.id).toBe(1);
    expect(coveringLink(links, { projectId: 2, folderId: null }, tree.folders)).toBeNull();
  });

  it('refuses « Sans projet », a confidential project, a row under a link and a row holding one', () => {
    expect(canLink(row('p:none'), [], tree.folders, list)).toBe(false);
    expect(linkBlocker({ projectId: null, folderId: null }, [], tree.folders, list)).toContain('synchronisez plutôt un de ses dossiers');
    expect(canLink(row('f:30'), [], tree.folders, list)).toBe(true);
    expect(canLink(row('p:3'), [], tree.folders, list)).toBe(false);
    expect(linkBlocker({ projectId: 3, folderId: null }, [], tree.folders, list)).toBe('Un projet confidentiel ne peut pas être synchronisé.');
    // Under the linked « Cygne », and « Hublot » holding the linked « Idées ».
    expect(canLink(row('f:10'), links, tree.folders, list)).toBe(false);
    expect(canLink(row('p:2'), links, tree.folders, list)).toBe(false);
    expect(canLink(row('p:2'), [], tree.folders, list)).toBe(true);
    // A folder holding a linked sub-folder.
    expect(canLink(row('f:10'), [link(3, { folder: 11 })], tree.folders, list)).toBe(false);
  });

  it('names what a link keeps in step', () => {
    expect(linkTargetLabel(link(1, { project: 1 }), tree, list)).toBe('Cygne');
    expect(linkTargetLabel(link(2, { folder: 11 }), tree, list)).toBe('Cygne › Plans › 2027');
    expect(linkTargetLabel(link(3, { folder: 30 }), tree, list)).toBe('Sans projet › Vrac');
  });

  it('finds a free folder name at a place, case aside', () => {
    expect(freeFolderName('Coffre', { projectId: 1, folderId: null }, tree.folders)).toBe('Coffre');
    expect(freeFolderName('plans', { projectId: 1, folderId: null }, tree.folders)).toBe('plans 2');
    expect(freeFolderName('Plans', { projectId: 2, folderId: null }, tree.folders)).toBe('Plans');
  });
});

describe('a link’s state', () => {
  it('reads ok, warn or error', () => {
    expect(syncStatus(link(1, { project: 1 }))).toEqual({ tone: 'ok', text: 'Synchronisé avec /home/demo/Coffre1' });
    expect(syncStatus(link(1, { project: 1 }, { conflicts: 2 }))).toEqual({ tone: 'warn', text: 'Synchronisé avec /home/demo/Coffre1 · 2 conflits' });
    expect(syncStatus(link(1, { project: 1 }, { state: 'missing' }))).toEqual({ tone: 'error', text: 'Dossier introuvable : /home/demo/Coffre1' });
    expect(syncStatus(link(1, { project: 1 }, { state: 'paused_deletions', pending_deletions: 24 })).text).toBe('En pause : 24 fichiers ont disparu');
    expect(syncStatus(link(1, { project: 1 }, { state: 'paused_confidential' })).tone).toBe('warn');
    const errors = syncStatus(link(1, { project: 1 }, { file_errors: [{ path: 'Plans/Trop.md', error: 'Fichier trop gros.' }], withheld: 1 }));
    expect(errors).toEqual({ tone: 'warn', text: 'Synchronisé avec /home/demo/Coffre1 · 1 fichier en erreur · 1 note confidentielle non écrite' });
    expect(syncStatus(link(1, { project: 1 }, { last_error: 'Accès refusé.' })).tone).toBe('error');
  });

  it('says which computer keeps the folder, or that none does any more', () => {
    const at = (patch: Partial<MemoSyncLink>) => link(1, { project: 1 }, patch);
    const elsewhere = at({ state: 'paused_elsewhere', kept_by: 'Ordinateur du bureau' });
    expect(syncStatus(elsewhere)).toEqual({ tone: 'ok', text: 'Tenu à jour par « Ordinateur du bureau » : /home/demo/Coffre1' });
    const nobody = at({ state: 'paused_elsewhere' });
    expect(syncStatus(nobody)).toEqual({ tone: 'warn', text: 'En pause : plus aucun ordinateur ne tient ce dossier à jour' });
    // Whatever its state is until then.
    const waiting = [at({ state: 'active', waiting: true }), at({ state: 'syncing', waiting: true }), at({ state: 'paused_elsewhere', waiting: true })];
    for (const l of waiting) expect(syncStatus(l)).toEqual({ tone: 'ok', text: 'En attente : vos appareils se synchronisent pour la première fois.' });
    const words = [at({}), at({ state: 'syncing' }), elsewhere, nobody, waiting[0], at({ state: 'missing' })].map(syncWord);
    expect(words).toEqual(['À jour', 'Première synchronisation…', 'Sur un autre ordinateur', 'À vérifier', 'En pause', 'Erreur']);
  });
});

async function settle() {
  for (let i = 0; i < 4; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
const emit = (name: string, payload: unknown) => {
  for (const cb of env.listeners.get(name) ?? []) cb(payload);
};

let target: HTMLElement;
const components: ReturnType<typeof mount>[] = [];
const stops: (() => void)[] = [];

beforeEach(() => {
  env.tauri = true;
  for (const m of Object.values(mocks)) m.mockReset();
  memoSync.links = [];
  memoFolders.tree = tree;
  projects.list = list;
  toasts.list = [];
  dialogs.current = null;
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  target = document.createElement('div');
  document.body.appendChild(target);
});

afterEach(() => {
  for (const c of components.splice(0)) unmount(c);
  for (const s of stops.splice(0)) s();
  closeMemoSync();
  target.remove();
});

describe('the links store', () => {
  it('reads the links, takes each pass from `steno://memo-sync` and reads again after many notes changed', async () => {
    mocks.listMemoSyncLinks.mockResolvedValue([link(1, { project: 1 })]);
    stops.push(useMemoSync());
    await settle();
    expect(memoSync.links.map((l) => l.id)).toEqual([1]);
    emit('steno://memo-sync', link(1, { project: 1 }, { conflicts: 1 }));
    emit('steno://memo-sync', link(2, { folder: 20 }));
    expect(memoSync.links.map((l) => [l.id, l.conflicts])).toEqual([[1, 1], [2, 0]]);
    // A linked folder deleted with its link: many notes changed, the links are read again.
    mocks.listMemoSyncLinks.mockResolvedValue([link(1, { project: 1 })]);
    emit('steno://memos', { id: 5, change: 'meta', memo: null, write_id: null, links_changed: false });
    await new Promise((r) => setTimeout(r, 350));
    expect(mocks.listMemoSyncLinks).toHaveBeenCalledTimes(1);
    emit('steno://memos', { id: null, change: 'meta', memo: null, write_id: null, links_changed: false });
    await new Promise((r) => setTimeout(r, 350));
    await settle();
    expect(memoSync.links.map((l) => l.id)).toEqual([1]);
  });

  it('unlinks after a confirmation, and resumes a paused link with the user’s choice', async () => {
    memoSync.links = [link(1, { project: 1 }), link(2, { folder: 20 }, { state: 'paused_deletions', pending_deletions: 24 })];
    const done = unlinkMemoSync(memoSync.links[0]);
    await settle();
    expect(dialogs.current?.title).toBe('Délier « /home/demo/Coffre1 » ?');
    dialogs.current!.resolve(true);
    expect(await done).toBe(true);
    expect(mocks.unlinkMemoFolder).toHaveBeenCalledWith(1);
    expect(memoSync.links.map((l) => l.id)).toEqual([2]);
    mocks.resumeMemoSync.mockResolvedValue(link(2, { folder: 20 }));
    await resumeLink(memoSync.links[0], 'trash');
    expect(mocks.resumeMemoSync).toHaveBeenCalledWith(2, 'trash');
    expect(memoSync.links[0].state).toBe('active');
    expect(toasts.list.map((x) => x.text)).toContain('Les notes des fichiers disparus sont dans la corbeille.');
  });

  it('has this computer keep a folder that another one does, or its own beside it', async () => {
    const elsewhere = link(1, { project: 1 }, { state: 'paused_elsewhere', kept_by: 'Ordinateur du bureau' });
    for (const [apart, says] of [[false, 'Cet ordinateur tient maintenant ce dossier à jour.'], [true, 'Chaque ordinateur tient maintenant son dossier à jour.']] as const) {
      memoSync.links = [elsewhere];
      mocks.resumeMemoSync.mockResolvedValue(link(1, { project: 1 }));
      await keepFolderHere(elsewhere, apart);
      expect(mocks.resumeMemoSync).toHaveBeenLastCalledWith(1, undefined, apart);
      expect(memoSync.links[0].state).toBe('active');
      expect(toasts.list.at(-1)?.text).toBe(says);
    }
    // Refused: the folder stays as it was.
    memoSync.links = [elsewhere];
    mocks.resumeMemoSync.mockRejectedValue(new Error('Vos appareils se synchronisent pour la première fois : réessayez ensuite.'));
    await keepFolderHere(elsewhere);
    expect(memoSync.links[0].kept_by).toBe('Ordinateur du bureau');
    expect(toasts.list.at(-1)).toMatchObject({ kind: 'err', text: 'Vos appareils se synchronisent pour la première fois : réessayez ensuite.' });
  });

  it('sends the user’s choice about the links to renamed notes, and says what waits', async () => {
    const waiting = link(1, { project: 1 }, { pending_wikilinks: { notes: 34, renamed: 1, title: 'Budget 2027' } });
    expect(syncStatus(waiting)).toMatchObject({ tone: 'warn', text: expect.stringContaining('34 notes citent un ancien nom') });
    memoSync.links = [waiting];
    mocks.updateRenamedWikilinks.mockResolvedValue(link(1, { project: 1 }));
    await updateRenamedWikilinks(waiting, false);
    expect(mocks.updateRenamedWikilinks).toHaveBeenCalledWith(1, false);
    expect(memoSync.links[0].pending_wikilinks).toBeNull();
    expect(toasts.list.map((x) => x.text)).toContain('Liens laissés tels quels.');

    // Some notes could not be written: they still wait, and nothing says it is done.
    mocks.updateRenamedWikilinks.mockResolvedValue(link(1, { project: 1 }, { pending_wikilinks: { notes: 2, renamed: 1, title: 'Budget 2027' } }));
    await updateRenamedWikilinks(waiting, true);
    expect(memoSync.links[0].pending_wikilinks?.notes).toBe(2);
    expect(toasts.list.at(-1)).toMatchObject({ kind: 'err', text: 'Certaines notes n’ont pas pu être modifiées. Réessayez dans un instant.' });
    expect(toasts.list.map((x) => x.text)).not.toContain('Liens mis à jour.');
  });
});

describe('the link dialog', () => {
  const preview = (patch: Partial<MemoSyncPreview> = {}): MemoSyncPreview => ({ dir: '/home/demo/Depots/Hublot', name: 'Hublot', git: true, notes: 12, truncated: false, ...patch });
  const button = (name: string) => {
    const b = [...target.querySelectorAll('button')].find((x) => x.textContent?.trim() === name);
    if (!b) throw new Error(`no button ${name}`);
    return b;
  };

  it('picks a folder, warns about git and links the project', async () => {
    components.push(mount(MemoSyncDialog, { target }));
    openMemoSync({ projectId: 2, folderId: null, name: 'Hublot' });
    await settle();
    expect(target.textContent).toContain('Synchroniser « Hublot » avec un dossier');
    mocks.pickMemoSyncFolder.mockResolvedValue('/home/demo/Depots/Hublot');
    mocks.inspectMemoSyncFolder.mockResolvedValue(preview());
    button('Choisir un dossier…').click();
    await settle();
    expect(mocks.inspectMemoSyncFolder).toHaveBeenCalledWith('/home/demo/Depots/Hublot');
    expect(target.querySelector('[data-memo-sync-git]')?.textContent).toContain('Ce dossier est suivi par git');
    expect(target.textContent).toContain('12 fichiers Markdown');
    mocks.linkMemoFolder.mockResolvedValue(link(7, { project: 2 }, { dir: '/home/demo/Depots/Hublot', state: 'syncing' }));
    button('Synchroniser').click();
    await settle();
    expect(mocks.linkMemoFolder).toHaveBeenCalledWith('/home/demo/Depots/Hublot', { projectId: 2 });
    expect(memoSync.links.map((l) => l.id)).toEqual([7]);
    expect(toasts.list.map((x) => x.text)).toContain('« Hublot » est synchronisé avec /home/demo/Depots/Hublot.');
    expect(target.querySelector('dialog')?.open).toBe(false);
  });

  it('says nothing of git for a plain folder, links a note folder, and shows the core’s refusal', async () => {
    env.tauri = false;
    components.push(mount(MemoSyncDialog, { target }));
    openMemoSync({ projectId: 1, folderId: 11, name: '2027' });
    await settle();
    const input = target.querySelector<HTMLInputElement>('input[aria-label="Chemin du dossier"]')!;
    input.value = '/home/demo/Brouillons';
    input.dispatchEvent(new Event('input'));
    mocks.inspectMemoSyncFolder.mockResolvedValue(preview({ dir: '/home/demo/Brouillons', name: 'Brouillons', git: false }));
    target.querySelector('form')!.requestSubmit();
    await settle();
    expect(target.querySelector('[data-memo-sync-git]')).toBeNull();
    mocks.linkMemoFolder.mockRejectedValue(new Error('Ce dossier est déjà synchronisé.'));
    button('Synchroniser').click();
    await settle();
    expect(mocks.linkMemoFolder).toHaveBeenCalledWith('/home/demo/Brouillons', { folderId: 11 });
    expect(target.querySelector('[role="alert"]')?.textContent).toBe('Ce dossier est déjà synchronisé.');
  });

  it('refuses a confidential project without asking for a folder', async () => {
    components.push(mount(MemoSyncDialog, { target }));
    openMemoSync({ projectId: 3, folderId: null, name: 'Phare' });
    await settle();
    expect(target.querySelector('[role="alert"]')?.textContent).toBe('Un projet confidentiel ne peut pas être synchronisé.');
    expect(() => button('Choisir un dossier…')).toThrow();
    expect(mocks.pickMemoSyncFolder).not.toHaveBeenCalled();
  });
});
