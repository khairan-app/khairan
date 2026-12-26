// What the fingers do on the phone beyond a tap: a line slid aside, a long press, the swipe back
// from the left edge. Each is only a shorter way to something a button does too.
import type { Action } from 'svelte/action';
import { layerOpen, nav, pop, ROOT, viewOf } from './nav.svelte';
import { isAndroid } from './system.svelte';

/** Left to the swipe back: a line never takes a touch that starts there. */
export const EDGE_PX = 24;
const HOLD_MS = 450;
/** A finger that moves less than this is still pressing. */
const SLOP_PX = 10;
/** A line slid this far does what it says. */
export const SLIDE_PX = 88;
/** px per ms: a quick flick counts before `SLIDE_PX`. */
const FLICK = 0.6;

const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

export type LineGestures = {
  /** Slid from right to left, and from left to right. */
  onLeft?: () => void;
  onRight?: () => void;
  onHold?: () => void;
};

/**
 * A line of a list. Its first `[data-slide]` moves with the finger; `data-to` on the line says which
 * side shows (`left`, `right`), and `data-ready` that letting go will do it.
 */
export const line: Action<HTMLElement, LineGestures> = (node, given) => {
  let g: LineGestures = given ?? {};
  let start: { x: number; y: number; at: number } | null = null;
  let sliding = false;
  let dx = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let held = false;
  const sheet = () => node.querySelector<HTMLElement>('[data-slide]') ?? node;

  const move = (x: number) => {
    sheet().style.transform = x ? `translateX(${x}px)` : '';
    if (x) node.dataset.to = x < 0 ? 'left' : 'right';
    else delete node.dataset.to;
    node.toggleAttribute('data-ready', Math.abs(x) >= SLIDE_PX);
  };
  const settle = () => {
    clearTimeout(timer);
    removeEventListener('resize', settle);
    start = null;
    if (!sliding) return;
    sliding = false;
    const el = sheet();
    if (!reduced()) {
      el.style.transition = 'transform 200ms cubic-bezier(0.22, 1, 0.36, 1)';
      setTimeout(() => (el.style.transition = ''), 220);
    }
    move(0);
  };
  const hold = () => {
    clearTimeout(timer);
    if (!g.onHold || held || sliding) return;
    held = true;
    start = null;
    g.onHold();
  };

  function down(e: TouchEvent) {
    held = false;
    clearTimeout(timer);
    if (e.touches.length > 1) return settle();
    const t = e.touches[0];
    if (t.clientX < EDGE_PX) return;
    start = { x: t.clientX, y: t.clientY, at: e.timeStamp };
    dx = 0;
    // The phone is folded under the finger: the line goes back to its place, and nothing is done.
    addEventListener('resize', settle);
    timer = setTimeout(hold, HOLD_MS);
  }
  function drag(e: TouchEvent) {
    if (!start) return;
    const t = e.touches[0];
    const x = t.clientX - start.x;
    const y = t.clientY - start.y;
    if (!sliding) {
      if (Math.hypot(x, y) < SLOP_PX) return;
      clearTimeout(timer);
      // Up or down: the list scrolls.
      if (Math.abs(x) < Math.abs(y) * 1.4 || !(x < 0 ? g.onLeft : g.onRight)) {
        start = null;
        return;
      }
      sliding = true;
    }
    if (e.cancelable) e.preventDefault();
    dx = (x < 0 ? g.onLeft : g.onRight) ? x : 0;
    move(dx);
  }
  function up(e: TouchEvent) {
    const from = start;
    const slid = sliding ? dx : 0;
    settle();
    // The tap that ends a long press or a slide opens nothing.
    if ((held || slid) && e.cancelable) e.preventDefault();
    if (!from || !slid) return;
    const flick = Math.abs(slid) > SLIDE_PX / 2 && Math.abs(slid) / Math.max(1, e.timeStamp - from.at) > FLICK;
    if (Math.abs(slid) < SLIDE_PX && !flick) return;
    (slid < 0 ? g.onLeft : g.onRight)?.();
  }
  /** Android's long press comes as this event, and so does a right click in a browser. */
  function menu(e: Event) {
    e.preventDefault();
    if (start || held) hold();
    else g.onHold?.();
  }

  node.addEventListener('touchstart', down, { passive: true });
  node.addEventListener('touchmove', drag, { passive: false });
  node.addEventListener('touchend', up);
  node.addEventListener('touchcancel', settle);
  node.addEventListener('contextmenu', menu);
  return {
    update: (next) => (g = next ?? {}),
    destroy() {
      clearTimeout(timer);
      removeEventListener('resize', settle);
      node.removeEventListener('touchstart', down);
      node.removeEventListener('touchmove', drag);
      node.removeEventListener('touchend', up);
      node.removeEventListener('touchcancel', settle);
      node.removeEventListener('contextmenu', menu);
    },
  };
};

/** The swipe back from the left edge, on the pages piled above a tab. Android has its own. With a list and a page there is
 * nothing under the page to go back to. */
export const edgeBack: Action<HTMLElement> = (node) => {
  if (isAndroid) return;
  let from: { x: number; y: number; at: number } | null = null;
  let page: HTMLElement | null = null;
  let under: HTMLElement | null = null;
  let x = 0;

  const piled = () => {
    const v = viewOf(nav.tab);
    return v.list === null && v.page !== ROOT;
  };
  const place = (dx: number) => {
    if (page) page.style.transform = dx ? `translateX(${dx}px)` : '';
    if (under) under.style.transform = dx ? `translateX(${(dx - innerWidth) * 0.28}px)` : '';
  };
  const release = () => {
    under?.classList.remove('peek');
    for (const el of [page, under]) if (el) el.style.transition = el.style.transform = '';
    page = under = null;
  };

  function down(e: TouchEvent) {
    from = null;
    const t = e.touches[0];
    if (e.touches.length > 1 || t.clientX >= EDGE_PX || layerOpen() || !piled()) return;
    from = { x: t.clientX, y: t.clientY, at: e.timeStamp };
    x = 0;
  }
  function drag(e: TouchEvent) {
    if (!from) return;
    const t = e.touches[0];
    x = Math.max(0, t.clientX - from.x);
    if (!page) {
      const y = Math.abs(t.clientY - from.y);
      if (x < SLOP_PX && y < SLOP_PX) return;
      if (y > x) {
        from = null;
        return;
      }
      const pages = [...node.querySelectorAll<HTMLElement>('[data-page]:not([data-left])')].filter((el) => el.dataset.tab === nav.tab);
      const i = pages.findIndex((el) => el.dataset.place === 'alone');
      page = pages[i] ?? null;
      under = pages[i - 1] ?? null;
      under?.classList.add('peek');
    }
    if (e.cancelable) e.preventDefault();
    place(x);
  }
  /** The system took the touch: nothing was asked. */
  function cancel() {
    from = null;
    release();
  }
  async function up(e: TouchEvent) {
    if (!from || !page) {
      from = null;
      return;
    }
    const goes = x > innerWidth * 0.36 || (x > 40 && x / Math.max(1, e.timeStamp - from.at) > FLICK);
    from = null;
    if (!reduced()) {
      const glide = 'transform 220ms cubic-bezier(0.22, 1, 0.36, 1)';
      for (const el of [page, under]) if (el) el.style.transition = glide;
      place(goes ? innerWidth : 0.01);
      await new Promise((r) => setTimeout(r, 220));
    }
    // The page may refuse to go (a text that could not be saved): it comes back in place.
    if (goes) await pop({ instant: true });
    release();
  }

  node.addEventListener('touchstart', down, { passive: true });
  node.addEventListener('touchmove', drag, { passive: false });
  node.addEventListener('touchend', up);
  node.addEventListener('touchcancel', cancel);
  addEventListener('resize', cancel);
  return {
    destroy() {
      node.removeEventListener('touchstart', down);
      node.removeEventListener('touchmove', drag);
      node.removeEventListener('touchend', up);
      node.removeEventListener('touchcancel', cancel);
      removeEventListener('resize', cancel);
    },
  };
};
