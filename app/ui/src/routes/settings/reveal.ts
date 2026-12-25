// Reaching one setting of the open section (#1320): its fold opened, brought into view, marked for
// a moment (`[data-found]`, drawn by the screen) and given the focus.

import { tick } from 'svelte';
import { locate, settingsHere } from '../../lib/settingsIndex';

/** How long a section is waited for: its lists and detections load after it opens. */
const TRIES = 20;
const WAIT = 50;
const MARKED = 2000;
const FOCUSABLE = 'input:not([type="hidden"]):not(:disabled), select:not(:disabled), textarea, button:not(:disabled), a[href]';

let clear: (() => void) | null = null;

export async function reveal(root: () => HTMLElement | undefined, id: string): Promise<void> {
  const setting = settingsHere().find((s) => s.id === id);
  if (!setting) return;
  const fallback = settingsHere().find((s) => s.id === setting.or);
  const find = (s: typeof setting) => {
    const at = root();
    return at ? locate(at, s)[0] : undefined;
  };
  let el = find(setting);
  for (let i = 0; !el && i < TRIES; i++) {
    await new Promise((r) => setTimeout(r, WAIT));
    el = find(setting);
  }
  if (!el && fallback) el = find(fallback);
  if (el) show(el, root()!);
}

async function show(el: HTMLElement, root: HTMLElement) {
  clear?.();
  for (let d = el.closest('details'); d; d = d.parentElement?.closest('details') ?? null) d.open = true;
  await tick();
  const mark = el.closest<HTMLElement>('.field, label, .sc, [data-tier], li') ?? el;
  const target = el.matches(FOCUSABLE) ? el : (el.querySelector<HTMLElement>('[aria-checked="true"], input:checked') ?? el.querySelector<HTMLElement>(FOCUSABLE));
  if (!target) mark.tabIndex = -1;
  (target ?? mark).focus({ preventScroll: true });
  mark.setAttribute('data-found', '');
  const scroll = () => mark.scrollIntoView({ block: 'center' });
  scroll();

  // What loads above it moves it: brought back into view, unless the user has taken over.
  const moved = new ResizeObserver(scroll);
  moved.observe(root);
  const stop = () => moved.disconnect();
  window.addEventListener('wheel', stop, { once: true });
  window.addEventListener('pointerdown', stop, { once: true });
  const timer = setTimeout(() => clear?.(), MARKED);
  clear = () => {
    clearTimeout(timer);
    stop();
    window.removeEventListener('wheel', stop);
    window.removeEventListener('pointerdown', stop);
    mark.removeAttribute('data-found');
    clear = null;
  };
}
