// Reaching one setting of the open section (#1320): its fold opened, brought into view, marked for
// a moment (`[data-found]`, drawn by the screen) and given the focus.

import { tick } from 'svelte';
import { locate, settingsHere } from '../../lib/settingsIndex';

/** How often the section is looked at again. */
const STEP = 50;
/** A reading that never answers is not waited for for good. */
const GIVE_UP = 10_000;
const MARKED = 2000;
const CONTROL = 'input:not([type="hidden"]), select, textarea, button, a[href]';

let clear: (() => void) | null = null;
let turns = 0;

export async function reveal(root: () => HTMLElement | undefined, id: string): Promise<void> {
  const setting = settingsHere().find((s) => s.id === id);
  if (!setting) return;
  const fallback = settingsHere().find((s) => s.id === setting.or);
  const find = (s: typeof setting | undefined) => {
    const at = root();
    return s && at ? locate(at, s)[0] : undefined;
  };
  const turn = ++turns;
  await tick();

  // Not on screen: the lists still being read may bring it (`data-reading`), a switch cannot.
  let waiting = true;
  const leave = () => (waiting = false);
  window.addEventListener('keydown', leave, { capture: true });
  window.addEventListener('pointerdown', leave, { capture: true });
  let shown = setting;
  let el = find(setting);
  for (let waited = 0; !el && waiting && turn === turns; waited += STEP) {
    const other = find(fallback);
    if (other && (waited >= GIVE_UP || !root()!.querySelector('[data-reading]'))) {
      shown = fallback!;
      el = other;
    } else if (waited >= GIVE_UP) {
      break;
    } else {
      await new Promise((r) => setTimeout(r, STEP));
      el = find(setting);
    }
  }
  window.removeEventListener('keydown', leave, { capture: true });
  window.removeEventListener('pointerdown', leave, { capture: true });
  if (el && turn === turns) show(() => find(shown), root()!);
}

/** The marked block gets the focus itself when its control cannot take it. */
function focusOn(el: HTMLElement, mark: HTMLElement) {
  const control = el.matches(CONTROL) ? el : (el.querySelector<HTMLElement>('[aria-checked="true"], input:checked') ?? el.querySelector<HTMLElement>(CONTROL));
  const target = control && !control.matches(':disabled') ? control : mark;
  if (document.activeElement === target) return;
  if (target === mark && !mark.matches(CONTROL) && !mark.hasAttribute('tabindex')) {
    mark.tabIndex = -1;
    // Not when the window only lost the focus.
    const off = () => {
      if (document.activeElement === mark) return;
      mark.removeAttribute('tabindex');
      mark.removeEventListener('blur', off);
    };
    mark.addEventListener('blur', off);
  }
  target.focus({ preventScroll: true });
}

/** A block taller than the view shows its top, with the heading above it. */
function bringIntoView(mark: HTMLElement) {
  const view = mark.closest('.sbody');
  const above = mark.previousElementSibling;
  const head = above?.matches('h2, h3') ? above : mark;
  const tall = !!view && mark.getBoundingClientRect().bottom - head.getBoundingClientRect().top > view.clientHeight;
  (tall ? head : mark).scrollIntoView({ block: tall ? 'start' : 'center' });
}

/**
 * Marks and focuses the setting for a moment. The section may still draw its rows again, or enable
 * a control: it is looked for again and again, until the user takes over.
 */
function show(find: () => HTMLElement | undefined, root: HTMLElement) {
  clear?.();
  let el: HTMLElement | undefined;
  let mark: HTMLElement | undefined;
  let scrolling = true;
  const scroll = () => {
    if (scrolling && mark?.isConnected) bringIntoView(mark);
  };
  const follow = () => {
    const next = find();
    if (!next) return;
    if (next !== el) {
      el = next;
      for (let d = el.closest('details'); d; d = d.parentElement?.closest('details') ?? null) d.open = true;
      const block = el.closest<HTMLElement>('.field, label, .sc, [data-tier], li') ?? (el.matches(':disabled') ? el.parentElement! : el);
      if (block !== mark) {
        mark?.removeAttribute('data-found');
        mark = block;
        mark.setAttribute('data-found', '');
        scroll();
      }
    }
    focusOn(el, mark!);
  };
  follow();

  // What loads above it moves it: brought back into view, unless the user has taken over.
  const moved = new ResizeObserver(scroll);
  moved.observe(root);
  const again = setInterval(follow, STEP);
  const stopScrolling = () => {
    scrolling = false;
    moved.disconnect();
  };
  const hands = () => {
    stopScrolling();
    clearInterval(again);
  };
  window.addEventListener('wheel', stopScrolling, { capture: true });
  window.addEventListener('keydown', hands, { capture: true });
  window.addEventListener('pointerdown', hands, { capture: true });
  const timer = setTimeout(() => clear?.(), MARKED);
  clear = () => {
    clearTimeout(timer);
    hands();
    window.removeEventListener('wheel', stopScrolling, { capture: true });
    window.removeEventListener('keydown', hands, { capture: true });
    window.removeEventListener('pointerdown', hands, { capture: true });
    mark?.removeAttribute('data-found');
    clear = null;
  };
}
