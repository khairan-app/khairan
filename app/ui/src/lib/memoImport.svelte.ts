// Import of external notes from Markdown/text files, folders (Obsidian vaults, Apple Notes
// Markdown exports…) and `.zip` archives (#1096): opens `MemoImportDialog`, previews items, links
// and attachments before writing anything, then imports the selected ones.
import { api } from './api';
import { memoFolders, notesPlace } from './memoFolders.svelte';
import type { Place } from './memoFolders';
import { toastError } from './ui.svelte';
import type { MemoImportPreview } from './types';

export const memoImport = $state<{
  /** The dialog is open. */
  open: boolean;
  /** The source read by the core, once inspected. */
  preview: MemoImportPreview | null;
  /** The core is reading the source. */
  reading: boolean;
  /** Where the notes go, preselected in the dialog (#1243): a folder, or a project's root. */
  dest: Place;
}>({ open: false, preview: null, reading: false, dest: { projectId: null, folderId: null } });

/** The place the Notes list shows: its folder, its project's root, or « Sans projet ». */
export function shownPlace(): Place {
  if (notesPlace.folder !== null) {
    const f = memoFolders.tree.folders.find((x) => x.id === notesPlace.folder);
    if (f) return { projectId: f.project_id, folderId: f.id };
  }
  if (/^\d+$/.test(notesPlace.project)) return { projectId: Number(notesPlace.project), folderId: null };
  return { projectId: null, folderId: null };
}

/** Opens the note import dialog on the source picker, the notes going to `dest` (the place the Notes list shows by default). */
export function openMemoImport(dest: Place = shownPlace()): void {
  memoImport.dest = dest;
  memoImport.preview = null;
  memoImport.open = true;
}

/** Reads `path` with the core and shows its preview in the dialog. */
export async function openMemoImportPath(path: string): Promise<void> {
  memoImport.reading = true;
  try {
    memoImport.preview = await api.inspectMemoImport(path);
    memoImport.open = true;
  } catch (e) {
    toastError(e);
  } finally {
    memoImport.reading = false;
  }
}

/** Opens the system picker (app only) for a folder or note file/archive, then previews it. */
export async function pickMemoImport(folder: boolean): Promise<void> {
  const path = await api.pickMemoImport(folder).catch((e) => (toastError(e), null));
  if (path) await openMemoImportPath(path);
}

export function closeMemoImport(): void {
  memoImport.open = false;
  memoImport.preview = null;
}
