// Import of a transcript made by another tool (WebVTT, SubRip, text, Markdown) as a meeting: the
// file is picked (system dialog in the app, a path typed elsewhere) or dropped on the window, read
// and parsed by the core, then the import window (`TranscriptImportDialog`) shows what it holds and
// asks for its title, date, project, confidentiality and context. The import itself is immediate.
// Many at once (issue #1050): a folder of transcripts, or the CSV file Granola exports, read by the
// core and listed in the batch window (`TranscriptBatchDialog`), each chosen item becoming a meeting.
import { api, isTauri } from './api';
import { toastError } from './ui.svelte';
import type { TranscriptBatchPreview, TranscriptPreview } from './types';

/** Extensions offered for import (as `inbound::transcript::EXTENSIONS` in the core). */
export const TRANSCRIPT_EXTENSIONS = ['vtt', 'srt', 'txt', 'md', 'markdown'];

/** Whether `path` names a transcript Khairan imports (by its extension). */
export function isTranscriptPath(path: string): boolean {
  const name = path.split(/[\\/]/).pop() ?? '';
  const dot = name.lastIndexOf('.');
  return dot > 0 && TRANSCRIPT_EXTENSIONS.includes(name.slice(dot + 1).toLowerCase());
}

export const transcripts = $state<{
  /** The window is open. */
  open: boolean;
  /** The file chosen, once the core has read it. */
  preview: TranscriptPreview | null;
  /** Outside the app: no file dialog, the window asks for the path. */
  askPath: boolean;
}>({ open: false, preview: null, askPath: false });

/** Opens the import window on the file at `path` once the core has read it. */
export async function openTranscriptPath(path: string): Promise<void> {
  try {
    transcripts.preview = await api.inspectTranscript(path);
    transcripts.askPath = false;
    transcripts.open = true;
  } catch (e) {
    toastError(e);
  }
}

/** « Import a transcript… »: the system's file dialog in the app; elsewhere, the window asks for a path. */
export async function pickTranscript(): Promise<void> {
  const path = isTauri ? await api.pickTranscript().catch((e) => (toastError(e), null)) : null;
  if (path) return openTranscriptPath(path);
  if (!isTauri) {
    transcripts.preview = null;
    transcripts.askPath = true;
    transcripts.open = true;
  }
}

export function closeTranscriptImport(): void {
  transcripts.open = false;
  transcripts.preview = null;
  transcripts.askPath = false;
}

/** Whether `path` names a Granola export (a `.csv` file). */
export function isGranolaExportPath(path: string): boolean {
  return /\.csv$/i.test(path.trim());
}

export const batch = $state<{
  /** The window is open. */
  open: boolean;
  /** The folder or export chosen, once the core has read it. */
  preview: TranscriptBatchPreview | null;
  /** The core is reading it. */
  reading: boolean;
}>({ open: false, preview: null, reading: false });

/** « Import a folder or a Granola export… »: the window opens on how to choose one. */
export function openTranscriptBatch(): void {
  batch.preview = null;
  batch.open = true;
}

/** Opens the batch window on the folder or export at `path` once the core has read it. */
export async function openBatchPath(path: string): Promise<void> {
  batch.reading = true;
  try {
    batch.preview = await api.inspectTranscriptBatch(path);
    batch.open = true;
  } catch (e) {
    toastError(e);
  } finally {
    batch.reading = false;
  }
}

/** The system's dialog (in the app): a folder, or a Granola export. */
export async function pickTranscriptBatch(folder: boolean): Promise<void> {
  const path = await api.pickTranscriptBatch(folder).catch((e) => (toastError(e), null));
  if (path) await openBatchPath(path);
}

export function closeTranscriptBatch(): void {
  batch.open = false;
  batch.preview = null;
}
