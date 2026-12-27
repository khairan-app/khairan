// What another app shared with Khairan (#1459, `app/mobile/src/shared.rs`): the app makes the notes, the page says
// so. In a browser (tests, development), a made-up share.
import { api, fileBase64, isTauri } from '../lib/api';
import { t } from '../lib/i18n.svelte';

export type Taken = {
  /** The notes made, in the order they were shared. */
  notes: number[];
  /** The one to show (Android). */
  show: number | null;
  /** « Importer des notes » has files to show. */
  import: boolean;
  /** What was not kept, said as it is. */
  failed: string[];
};

/** Takes what waits: nothing while the phone is locked. */
export async function takeShared(): Promise<Taken> {
  if (!isTauri) return play();
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<Taken>('take_shared');
}

let looks: (() => void) | undefined;
/** An import is over: what was shared during it waits. */
export const lookAgain = (): void => looks?.();

/** `look` once now, and again each time something may wait: shared, unlocked, or the app back in front. */
export function onShared(look: () => void): () => void {
  looks = look;
  let off: (() => void) | null = null;
  let over = false;
  const front = () => document.visibilityState === 'visible' && look();
  document.addEventListener('visibilitychange', front);
  if (isTauri)
    void import('@tauri-apps/api/event').then(async ({ listen }) => {
      // Listening before the first look: what comes in between is told.
      off = await listen('phone://shared', look);
      if (over) off();
      else look();
    });
  else look();
  return () => {
    over = true;
    off?.();
    looks = undefined;
    document.removeEventListener('visibilitychange', front);
  };
}

// In a browser: what `playedshare` gives (`?share=…` for one that waits when the app opens), taken unless
// `window.playedLocked`; `playedunlock` says that the lock is gone. A `.md`, `.txt` or `.zip` alone goes to the import.
type Thing = { name: string; type?: string; content?: string; tooBig?: boolean };
type Play = { title?: string; text?: string; url?: string; files?: Thing[]; show?: boolean };
const played: { waiting: Play[] } = { waiting: [] };
if (!isTauri && typeof window !== 'undefined') {
  const text = new URLSearchParams(location.search).get('share');
  if (text) played.waiting.push({ text, show: new URLSearchParams(location.search).get('os') === 'android' });
  window.addEventListener('playedshare', (e) => {
    played.waiting.push((e as CustomEvent<Play>).detail);
    lookAgain();
  });
  window.addEventListener('playedunlock', lookAgain);
}

/** The files that made-up shares gave to the import, and whether one is going on: what is shared then waits. */
export const playedImport: { files: File[]; going: boolean } = { files: [], going: false };

async function play(): Promise<Taken> {
  const taken: Taken = { notes: [], show: null, import: false, failed: [] };
  if ((window as { playedLocked?: boolean }).playedLocked) return taken;
  for (const share of played.waiting.splice(0)) {
    const files = share.files ?? [];
    if (files.length && !share.text && !share.url && files.every((f) => /\.(md|markdown|txt|zip)$/i.test(f.name))) {
      if (playedImport.going) played.waiting.push(share);
      else {
        playedImport.files.push(...files.map((f) => new File([f.content ?? ''], f.name)));
        taken.import = true;
      }
      continue;
    }
    const kept = files.filter((f) => !f.tooBig);
    taken.failed.push(...files.filter((f) => f.tooBig).map((f) => t('« {name} » dépasse {n} Mo', { name: f.name, n: 20 })));
    const link = share.url ? `[${new URL(share.url).host}](${share.url})` : '';
    const body = [link, share.text ?? ''].filter(Boolean).join('\n\n');
    const title = share.title ?? (body ? '' : (kept[0]?.name.replace(/\.[^.]+$/, '') ?? ''));
    if (!title && !body) continue;
    const { id } = await api.createMemo({ title, body });
    for (const f of kept) await api.addMemoFile(id, f.name, await fileBase64(new Blob([f.content ?? ''], { type: f.type })));
    taken.notes.push(id);
    if (share.show) taken.show = id;
  }
  return taken;
}
