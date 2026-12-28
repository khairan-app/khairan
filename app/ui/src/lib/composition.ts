// Input methods (Japanese, Chinese Pinyin, accents typed in two keys…): the key that confirms or
// cancels a composition must not also act as Enter or Escape. `KeyboardEvent.isComposing` alone
// misses it in WebKit (the macOS and Linux webviews), which sends that key's `keydown` after
// `compositionend`, with `isComposing` false and `keyCode` 229.

/** Set by a `compositionend`, until the task that dispatched it is over. */
let justEnded = false;

function ended(): void {
  justEnded = true;
  setTimeout(() => {
    justEnded = false;
  }, 0);
}

if (typeof window !== 'undefined') window.addEventListener('compositionend', ended, true);

/** Android's keyboards write every word as a composition, and may still correct it: it is text all the same. */
const everyWord = typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent);

/** Whether an editor holds letters of an input method that are not yet those of the text (Japanese, Pinyin…): a menu would search them. */
export const provisional = (view?: { composing: boolean }): boolean => !!view?.composing && !everyWord;

/**
 * Whether the key belongs to an input method's composition rather than to the page: during one,
 * a key the input method handles (`keyCode` 229), or a key in the same task right after one ended.
 */
export function composing(e: KeyboardEvent): boolean {
  return e.isComposing || e.keyCode === 229 || justEnded;
}
