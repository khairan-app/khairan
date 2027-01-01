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
import { DRAFT_MAX_CHARS, capped, keptDraft, readDraft } from './draft';

export const HOME_DRAFT_KEY = 'steno.home-draft';
/** The longest draft kept across a restart (`draft.ts`). */
export const HOME_DRAFT_MAX_CHARS = DRAFT_MAX_CHARS;
/** Wait after the last key before the draft is written: never once per key. */
export const HOME_DRAFT_SAVE_AFTER_MS = 500;
/** How long « Rétablir le brouillon » is offered after Escape. */
const UNDO_MS = 8000;

export const homeDraft = $state({ text: readDraft(HOME_DRAFT_KEY) ?? '' });

/** Removed when it holds nothing but white space. */
const kept = keptDraft(HOME_DRAFT_KEY, HOME_DRAFT_SAVE_AFTER_MS, () => (homeDraft.text.trim() ? capped(homeDraft.text) : null));

/** Writes now a draft still waiting for its delay (the window is hidden or goes away, the app quits). */
export const flushHomeDraft = kept.flush;

/** The user typed in the capture field: the draft is written [`HOME_DRAFT_SAVE_AFTER_MS`] after the last key. */
export const homeDraftTyped = kept.typed;

/** The draft became a note: nothing is kept. */
export function clearHomeDraft(): void {
  homeDraft.text = '';
  kept.write();
}

/** `was` is the draft again, put before what was typed since, if anything. */
export function restoreHomeDraft(was: string): void {
  const now = homeDraft.text;
  homeDraft.text = now.trim() ? `${was} ${now}` : was;
  kept.write();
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
