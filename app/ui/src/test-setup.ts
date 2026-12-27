// Vitest: the tests are written against the French interface (the source language), whereas
// jsdom reports an English system (`navigator.language = 'en-US'`), which the interface now
// follows until the settings arrive. Tests about another language set it themselves.
import { afterAll, vi } from 'vitest';
import { setLang } from './lib/i18n.svelte';

setLang('fr');

// `lib/api.ts` starts to load the fake backend as it is imported, and a file whose tests need none of it may be over before:
// jsdom would be gone when those modules run (« addHook is not a function », DOMPurify), which ends the whole run in an error.
afterAll(() => vi.dynamicImportSettled());

// CodeMirror measures text with APIs jsdom does not implement: add them only when missing.
const emptyRect = {
  x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}),
};
if (typeof Range !== 'undefined') {
  Range.prototype.getBoundingClientRect ??= () => emptyRect as DOMRect;
  Range.prototype.getClientRects ??= () =>
    ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
}
if (typeof document !== 'undefined') {
  document.elementFromPoint ??= () => null;
}

// Svelte's size bindings (`bind:clientWidth`) observe the element with ResizeObserver, which jsdom
// lacks: a stub that never reports, so a bound size keeps its initial value.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
