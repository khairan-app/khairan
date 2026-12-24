// Note folders (#1221): the tree as the core last gave it, and the place the Notes list shows.
// Read again on `steno://memos` (a move, a deletion, a note created: the counts change).
import { api, onEvent } from './api';
import { placeOptions, subtreeIds, type PlaceOption } from './memoFolders';
import { projectsReady } from './projects.svelte';
import type { MemoFolderTree } from './types';

export const memoFolders = $state<{ tree: MemoFolderTree; loaded: boolean }>({ tree: { folders: [], roots: [] }, loaded: false });

/**
 * What the Notes list shows: `project` is `all`, `none` (no project) or a project id, as the
 * list's project filter; `folder`, when set, narrows it to that folder and its sub-folders.
 */
export const notesPlace = $state<{ project: string; folder: number | null }>({ project: 'all', folder: null });

let seq = 0;
export async function loadFolders(): Promise<void> {
  const my = ++seq;
  try {
    const tree = await api.listMemoFolders();
    // A backend without folders (an older `steno serve`, a test double) answers nothing usable.
    if (my !== seq || !Array.isArray(tree?.folders) || !Array.isArray(tree?.roots)) return;
    memoFolders.tree = tree;
    // A folder deleted (here or elsewhere) is no longer shown.
    if (notesPlace.folder !== null && !tree.folders.some((f) => f.id === notesPlace.folder)) notesPlace.folder = null;
  } catch {
    // Unavailable (backend stopped): the tree stays as it was.
  } finally {
    if (my === seq) memoFolders.loaded = true;
  }
}

const RELOAD_DELAY_MS = 300;
let users = 0;
let off: (() => void) | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
/** Keeps the tree read while a screen shows it; the returned function lets go of it. */
export function useFolders(): () => void {
  if (users++ === 0) {
    void loadFolders();
    // Events come in bursts (an import, a folder of notes moved): one read for the burst.
    off = onEvent('steno://memos', () => {
      clearTimeout(timer);
      timer = setTimeout(() => void loadFolders(), RELOAD_DELAY_MS);
    });
  }
  return () => {
    if (--users > 0) return;
    off?.();
    off = null;
    clearTimeout(timer);
  };
}

/**
 * `placeOptions` for a window that copies the places when it opens. The folders are read now where
 * no screen keeps them (« Récents » moves a note from any screen), or when they are not read yet.
 */
export async function readPlaceOptions(exclude: number | null = null, keep: number | null = null): Promise<PlaceOption[]> {
  const [list] = await Promise.all([projectsReady(), users === 0 || !memoFolders.loaded ? loadFolders() : undefined]);
  return placeOptions(memoFolders.tree, list, exclude, keep);
}

/** Shows the notes of a folder (and its sub-folders) in the Notes list. */
export function showFolder(id: number): void {
  notesPlace.folder = id;
  notesPlace.project = 'all';
}

/** Shows the notes of a project root (`null`: the notes without a project). */
export function showRoot(projectId: number | null): void {
  notesPlace.folder = null;
  notesPlace.project = projectId === null ? 'none' : String(projectId);
}

/** The folders the list's folder filter keeps (`null`: no folder filter). */
export function shownFolders(folder: number | null = notesPlace.folder): Set<number> | null {
  return folder === null ? null : subtreeIds(memoFolders.tree.folders, folder);
}

const EXPANDED_KEY = 'khairan.notes.folders.expanded';
function readExpanded(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(EXPANDED_KEY) ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}
/** The tree nodes opened, kept on this computer. */
export const expandedNodes = $state<{ keys: string[] }>({ keys: readExpanded() });
export function setExpanded(key: string, open: boolean): void {
  const has = expandedNodes.keys.includes(key);
  if (open === has) return;
  expandedNodes.keys = open ? [...expandedNodes.keys, key] : expandedNodes.keys.filter((k) => k !== key);
  try {
    localStorage.setItem(EXPANDED_KEY, JSON.stringify(expandedNodes.keys));
  } catch {
    // Storage unavailable (tests, private mode).
  }
}
