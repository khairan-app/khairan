// A text being typed and not yet saved, kept in `localStorage`: written after a pause in typing
// (never once per key), at once when the window hides or goes away, and capped. Used by the home
// screen's capture field (`homeDraft.svelte.ts`) and the quick capture window
// (`capture.svelte.ts`), each with its own key.

/** The longest draft kept across a restart: 64 KiB as `localStorage` stores it (UTF-16). */
export const DRAFT_MAX_CHARS = 32_768;

/** At most [`DRAFT_MAX_CHARS`], never ending on half a surrogate pair. */
export function capped(text: string): string {
  if (text.length <= DRAFT_MAX_CHARS) return text;
  const cut = text.slice(0, DRAFT_MAX_CHARS);
  return /[\uD800-\uDBFF]$/.test(cut) ? cut.slice(0, -1) : cut;
}

export function readDraft(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null; // Storage unavailable: the draft lives as long as the window.
  }
}

/** The quick capture window's draft (`capture.svelte.ts`). */
export const CAPTURE_DRAFT_KEY = 'khairan.capture.draft';

/** « Tout supprimer »: removes it from here too, as the capture window may not exist. */
export function forgetCaptureDraft(): void {
  try {
    localStorage.removeItem(CAPTURE_DRAFT_KEY);
  } catch {
    // Storage unavailable: nothing was stored.
  }
}

/** Stores what `value` gives under `key` (`null`: nothing to keep), `delay` ms after the last key. */
export function keptDraft(key: string, delay: number, value: () => string | null) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let listening = false;

  /** Writes now. */
  function write(): void {
    clearTimeout(timer);
    timer = undefined;
    try {
      const v = value();
      if (v === null) localStorage.removeItem(key);
      else localStorage.setItem(key, v);
    } catch {
      // Storage unavailable or full: the draft lives as long as the window.
    }
  }

  /** Writes now a draft still waiting for its delay (the window is hidden or goes away). */
  function flush(): void {
    if (timer !== undefined) write();
  }

  function typed(): void {
    clearTimeout(timer);
    timer = setTimeout(write, delay);
    if (listening || typeof window === 'undefined') return;
    listening = true;
    // A window is hidden for minutes before it is destroyed: the draft is written when it hides.
    window.addEventListener('pagehide', flush);
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'hidden') flush();
    });
  }

  return { write, flush, typed };
}
