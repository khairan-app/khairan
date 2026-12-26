// Links between the notes tree and folders on disk (#1245): the links as the core last gave them,
// kept up to date by `steno://memo-sync` (one link after each pass) and read again when many notes
// change at once (a linked folder deleted drops its link). Also the link dialog's state and the
// actions shared by the tree, the Notes list and Settings (unlink, resume).
import { api, onEvent } from './api';
import { upsertById } from './group';
import { t } from './i18n.svelte';
import { confirmDialog, toast, toastError } from './ui.svelte';
import type { MemoSyncDeletions, MemoSyncLink } from './types';

export const memoSync = $state<{ links: MemoSyncLink[]; loaded: boolean }>({ links: [], loaded: false });

let seq = 0;
export async function loadMemoSync(): Promise<void> {
  const my = ++seq;
  try {
    const links = await api.listMemoSyncLinks();
    // A backend without links (an older `khairan serve`, a test double) answers nothing usable.
    if (my !== seq || !Array.isArray(links)) return;
    memoSync.links = links;
  } catch {
    // Unavailable (backend stopped): the links stay as they were.
  } finally {
    if (my === seq) memoSync.loaded = true;
  }
}

/** Puts a link the core sent back (a command's answer, `steno://memo-sync`) in place of the one shown. */
export function putLink(link: MemoSyncLink): void {
  // A read under way would bring back an older state.
  seq++;
  const links = [...memoSync.links];
  upsertById(links, link);
  memoSync.links = links;
}

const RELOAD_DELAY_MS = 300;
let users = 0;
let offs: (() => void)[] = [];
let timer: ReturnType<typeof setTimeout> | undefined;
/** Keeps the links read while a screen shows them; the returned function lets go of them. */
export function useMemoSync(): () => void {
  if (users++ === 0) {
    void loadMemoSync();
    offs = [
      onEvent('steno://memo-sync', (l) => putLink(l)),
      // Many notes at once (a folder deleted, a project made confidential): read again, once per burst.
      onEvent('steno://memos', (c) => {
        if (c?.id !== null) return;
        clearTimeout(timer);
        timer = setTimeout(() => void loadMemoSync(), RELOAD_DELAY_MS);
      }),
    ];
  }
  return () => {
    if (--users > 0) return;
    for (const off of offs) off();
    offs = [];
    clearTimeout(timer);
  };
}

/** What the link dialog links: the root of `projectId` or the note folder `folderId`, named `name`. */
export type SyncTarget = { projectId: number | null; folderId: number | null; name: string };

export const memoSyncDialog = $state<{ target: SyncTarget | null }>({ target: null });

/** Opens the dialog that links `target` to a folder on disk. */
export function openMemoSync(target: SyncTarget): void {
  memoSyncDialog.target = target;
}

export function closeMemoSync(): void {
  memoSyncDialog.target = null;
}

/** Asks, then drops a link: its notes stay in Khairan and its files on disk. True once unlinked. */
export async function unlinkMemoSync(link: MemoSyncLink): Promise<boolean> {
  const ok = await confirmDialog({
    title: t('Délier « {dir} » ?', { dir: link.dir }),
    message: t('Les notes restent dans Khairan et les fichiers restent dans le dossier.'),
    confirm: t('Délier'),
  });
  if (!ok) return false;
  try {
    await api.unlinkMemoFolder(link.id);
    seq++;
    memoSync.links = memoSync.links.filter((l) => l.id !== link.id);
    toast(t('Dossier délié.'));
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

/** Writes the new name of renamed notes in the wikilinks that still hold the old one (`update`), or leaves them. */
export async function updateRenamedWikilinks(link: MemoSyncLink, update: boolean): Promise<void> {
  try {
    const now = await api.updateRenamedWikilinks(link.id, update);
    putLink(now);
    // The notes that could not be written still wait.
    if (now.pending_wikilinks) toast(t('Certaines notes n’ont pas pu être modifiées. Réessayez dans un instant.'), 'err');
    else toast(update ? t('Liens mis à jour.') : t('Liens laissés tels quels.'));
  } catch (e) {
    toastError(e);
  }
}

/** This computer keeps the folder of `link` from now on, instead of the one that does; `apart`: these are two folders, each keeps its own. */
export async function keepFolderHere(link: MemoSyncLink, apart = false): Promise<void> {
  try {
    putLink(await api.resumeMemoSync(link.id, undefined, apart));
    toast(apart ? t('Chaque ordinateur tient maintenant son dossier à jour.') : t('Cet ordinateur tient maintenant ce dossier à jour.'));
  } catch (e) {
    toastError(e);
  }
}

/** Resumes a paused link; after many files disappeared, `deletions` says what becomes of their notes. */
export async function resumeLink(link: MemoSyncLink, deletions?: MemoSyncDeletions): Promise<void> {
  try {
    putLink(await api.resumeMemoSync(link.id, deletions));
    if (deletions === 'trash') toast(t('Les notes des fichiers disparus sont dans la corbeille.'));
    else if (deletions === 'restore') toast(t('Les fichiers disparus sont réécrits à partir des notes.'));
  } catch (e) {
    toastError(e);
  }
}
