// The text typed in the home's capture field and not yet saved. Kept here,
// outside the page, so that leaving « Aujourd’hui » (« Démarrer l’écoute » moves to « En direct »)
// does not lose it: it is back when the user returns. It is also kept in `localStorage` (#1155):
// the main window is destroyed after a while hidden (`app/src-tauri/src/windows.rs`) and quitting
// ends it, and the draft is back when the window or the app opens again. It becomes a note, or a
// line of the note of the day (#1178), only when the user presses Enter; Escape clears it, with a toast that brings it back.
//
// A draft is not a note yet: it has no confidential flag, and it stays on this computer only, in
// the webview's own storage (as the language and the theme), until it is sent or cleared.
import { t } from './i18n.svelte';
import { dismissToast, toast } from './ui.svelte';

const KEY = 'steno.home-draft';
/** The longest draft kept across a restart: 64 KiB as `localStorage` stores it (UTF-16). */
export const HOME_DRAFT_MAX_CHARS = 32_768;
/** Wait after the last key before the draft is written: never once per key. */
export const HOME_DRAFT_SAVE_AFTER_MS = 500;
/** How long « Rétablir le brouillon » is offered after Escape. */
const UNDO_MS = 8000;

function stored(): string {
  try {
    return localStorage.getItem(KEY) ?? '';
  } catch {
    return ''; // Storage unavailable: the draft lives as long as the window.
  }
}

export const homeDraft = $state({ text: stored() });

/** At most [`HOME_DRAFT_MAX_CHARS`], never ending on half a surrogate pair. */
function capped(text: string): string {
  if (text.length <= HOME_DRAFT_MAX_CHARS) return text;
  const cut = text.slice(0, HOME_DRAFT_MAX_CHARS);
  return /[\uD800-\uDBFF]$/.test(cut) ? cut.slice(0, -1) : cut;
}

let timer: ReturnType<typeof setTimeout> | undefined;
let listening = false;

/** Writes the draft now (removed when it holds nothing but white space). */
function write(): void {
  clearTimeout(timer);
  timer = undefined;
  try {
    const text = homeDraft.text;
    if (text.trim()) localStorage.setItem(KEY, capped(text));
    else localStorage.removeItem(KEY);
  } catch {
    // Storage unavailable or full: the draft lives as long as the window.
  }
}

/** Writes now a draft still waiting for its delay (the window is hidden or goes away, the app quits). */
export function flushHomeDraft(): void {
  if (timer !== undefined) write();
}

/** The user typed in the capture field: the draft is written [`HOME_DRAFT_SAVE_AFTER_MS`] after the last key. */
export function homeDraftTyped(): void {
  clearTimeout(timer);
  timer = setTimeout(write, HOME_DRAFT_SAVE_AFTER_MS);
  if (listening || typeof window === 'undefined') return;
  listening = true;
  // A window is hidden for minutes before it is destroyed: the draft is written when it hides.
  window.addEventListener('pagehide', flushHomeDraft);
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') flushHomeDraft();
  });
}

/** The draft became a note: nothing is kept. */
export function clearHomeDraft(): void {
  homeDraft.text = '';
  write();
}

/** `was` is the draft again, put before what was typed since, if anything. */
export function restoreHomeDraft(was: string): void {
  const now = homeDraft.text;
  homeDraft.text = now.trim() ? `${was} ${now}` : was;
  write();
}

let undoToast: number | undefined;

/**
 * Escape in the capture field: clears the draft, and a toast offers to bring it back (put before
 * what was typed since, if anything). A draft of white space only goes without a toast.
 */
export function discardHomeDraft(): void {
  const was = homeDraft.text;
  clearHomeDraft();
  if (undoToast !== undefined) dismissToast(undoToast);
  undoToast = undefined;
  if (!was.trim()) return;
  const id = toast(t('Brouillon effacé.'), 'info', {
    duration: UNDO_MS,
    action: {
      label: t('Rétablir le brouillon'),
      run: () => {
        restoreHomeDraft(was);
        document.querySelector<HTMLInputElement>('input.capture')?.focus();
      },
    },
    onClose: () => {
      if (undoToast === id) undoToast = undefined;
    },
  });
  undoToast = id;
}
