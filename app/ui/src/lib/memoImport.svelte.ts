// Import of external notes from Markdown/text files, folders (Obsidian vaults, Apple Notes
// Markdown exports…) and `.zip` archives (#1096): opens `MemoImportDialog`, previews items, links
// and attachments before writing anything, then imports the selected ones.
import { api } from './api';
import { toastError } from './ui.svelte';
import type { MemoImportPreview } from './types';

export const memoImport = $state<{
  /** The dialog is open. */
  open: boolean;
  /** The source read by the core, once inspected. */
  preview: MemoImportPreview | null;
  /** The core is reading the source. */
  reading: boolean;
}>({ open: false, preview: null, reading: false });

/** Opens the note import dialog on the source picker. */
export function openMemoImport(): void {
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
