import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MemoImportPreview } from '../types';
import { closeMemoImport, memoImport, openMemoImport, openMemoImportPath } from '../memoImport.svelte';
import { toasts } from '../ui.svelte';
import MemoImportDialog from '../components/MemoImportDialog.svelte';

const env = vi.hoisted(() => ({ tauri: true }));
const mocks = vi.hoisted(() => ({
  pickMemoImport: vi.fn(),
  inspectMemoImport: vi.fn(),
  importMemos: vi.fn(),
  listProjects: vi.fn(),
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
});
