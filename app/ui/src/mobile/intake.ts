// The files given to « Importer des notes » (`app/mobile/src/intake.rs`): they go to the app in slices, and the
// core imports them from there. In a browser (tests, development), a made-up reading of them.
import { api, fileBase64, isTauri } from '../lib/api';
import { t } from '../lib/i18n.svelte';
import type { MemoImportItem, MemoImportOutcome, MemoImportPreview } from '../lib/types';
import { playedImport } from './shared';

/** The computer's preview, of several files at once. */
export type FilesPreview = Omit<MemoImportPreview, 'source'> & { source: string };

/** What a slice holds: the page and the app have one in memory at a time. */
const SLICE = 1024 * 1024;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === 'object' && e !== null && 'message' in e ? String(e.message) : String(e));
  }
}

export type Destination = { projectId: number | null; folderId: number | null; confidential: boolean };

let last: Promise<unknown> = Promise.resolve();
/** The app's folder of files has one user at a time: a late discard never takes the files of the next choice. */
function inTurn<T>(what: () => Promise<T>): Promise<T> {
  const next = last.then(what);
  last = next.catch(() => {});
  return next;
}

/** Copies the files into the app and says what they hold. `read`: bytes copied so far. `null`: given up (`goOn`). */
export function giveFiles(files: File[], read: (bytes: number) => void, goOn: () => boolean): Promise<FilesPreview | null> {
  return isTauri ? inTurn(() => copyFiles(files, read, goOn)) : playPreview(files, goOn);
}

async function copyFiles(files: File[], read: (bytes: number) => void, goOn: () => boolean): Promise<FilesPreview | null> {
  if (!goOn()) return null;
  await call('import_begin');
  let done = 0;
  for (const file of files) {
    if (!goOn()) return null;
    const number = await call<number>('import_add', { name: file.name, modified: Math.max(0, file.lastModified) });
    for (let at = 0; at < file.size; at += SLICE) {
      if (!goOn()) return null;
      const slice = file.slice(at, at + SLICE);
      await call('import_slice', { file: number, data: await fileBase64(slice) });
      read((done += slice.size));
    }
  }
  return goOn() ? call<FilesPreview>('import_preview') : null;
}

/** The preview of files another app shared, which the app has already. */
export const sharedPreview = () => (isTauri ? inTurn(() => call<FilesPreview>('import_preview')) : playPreview(playedImport.files, () => true));

/** `null`: one was already going on. */
export const runImport = (to: Destination, total: number) => (isTauri ? call<MemoImportOutcome | null>('import_run', to) : playRun(to, total));
export const cancelImport = () => (isTauri ? call<void>('import_cancel') : Promise.resolve(void (played.cancelled = true)));
export const discardFiles = () => (isTauri ? inTurn(() => call<void>('import_discard')).catch(() => {}) : Promise.resolve(void (played.notes = playedImport.files = [])));

/** Follows the number of notes dealt with. */
export function onImportProgress(then: (done: number) => void): () => void {
  if (!isTauri) {
    played.tell = then;
    return () => (played.tell = undefined);
  }
  let off: (() => void) | null = null;
  let over = false;
  void import('@tauri-apps/api/event').then(async ({ listen }) => {
    off = await listen<number>('phone://import', (e) => then(e.payload));
    if (over) off();
  });
  return () => {
    over = true;
    off?.();
  };
}

// In a browser: a text file is one note, a .zip two, anything else cannot be read. `?import=slow` stays after the
// first note, until given up.
type Found = { title: string; body: string; id: string };
const played: { notes: Found[]; cancelled: boolean; tell?: (done: number) => void } = { notes: [], cancelled: false };
const imported = new Set<string>();

async function playPreview(files: File[], goOn: () => boolean): Promise<FilesPreview | null> {
  const items: MemoImportItem[] = [];
  const found: Found[] = [];
  let existing = 0;
  let errors = 0;
  const item = (key: string, title: string, error: string | null): MemoImportItem => ({ key, title, created_at: null, updated_at: null, tags: [], links: 0, unresolved_links: 0, attachments: 0, existing: null, error });
  const take = (key: string, title: string, body: string) => {
    const id = `${key}\0${body}`;
    if (imported.has(id) || found.some((f) => f.id === id)) existing++;
    else found.push({ title, body, id });
    items.push(item(key, title, null));
  };
  const refuse = (name: string, why: string) => {
    errors++;
    items.push(item(name, name, why));
  };
  for (const file of files) {
    const stem = file.name.replace(/\.[^.]*$/, '');
    if (/\.(txt|md|markdown)$/i.test(file.name)) {
      const text = await file.text();
      if (text.trim()) take(file.name, /^# (.+)/.exec(text)?.[1] ?? stem, text.replace(/^# .+\n+/, ''));
      else refuse(file.name, t('La note est vide.'));
    } else if (/\.zip$/i.test(file.name)) {
      for (const n of [1, 2]) take(`${stem}/${n}.md`, `${stem} ${n}`, t('Tirée de {name}', { name: file.name }));
    } else refuse(file.name, t('Seuls les fichiers .txt, .md et .zip sont lus.'));
  }
  if (!goOn()) return null;
  played.notes = found;
  return { path: '', name: '', source: 'files', items, truncated: false, new_count: found.length, existing_count: existing, error_count: errors, links_converted: 0, unresolved_links: 0, attachments: 0 };
}

async function playRun(to: Destination, total: number): Promise<MemoImportOutcome> {
  played.cancelled = false;
  playedImport.going = true;
  const slow = new URLSearchParams(location.search).get('import') === 'slow';
  const created: number[] = [];
  for (const note of played.notes) {
    if (played.cancelled) break;
    const place = to.folderId !== null ? { folderId: to.folderId } : { projectId: to.projectId };
    created.push((await api.createMemo({ title: note.title, body: note.body, confidential: to.confidential, ...place })).id);
    imported.add(note.id);
    played.tell?.(created.length);
    while (slow && !played.cancelled) await new Promise((r) => setTimeout(r, 50));
  }
  playedImport.going = false;
  playedImport.files = [];
  return { created, existing: total - played.notes.length, attachments: 0, links_converted: 0, failed: [] };
}
