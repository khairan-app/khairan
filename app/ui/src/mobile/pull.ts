// A list pulled down from its top: « Synchroniser maintenant », when this phone is linked.
import type { Action } from 'svelte/action';

export const PULL_PX = 72;
/** Before it is told from a tap or a slide. */
const SLOP_PX = 10;

type Pull = { enabled: () => boolean; pulled: (px: number, ready: boolean) => void; go: () => void };

export const pullDown: Action<HTMLElement, Pull> = (node, given) => {
  let g = given;
  let from: { x: number; y: number } | null = null;
  let px = 0;
  const end = () => {
    from = null;
    if (px) g.pulled((px = 0), false);
  };
  const down = (e: TouchEvent) => {
    end();
    if (e.touches.length === 1 && node.scrollTop <= 0 && g.enabled()) from = { x: e.touches[0].clientX, y: e.touches[0].clientY };
  };
  const move = (e: TouchEvent) => {
    if (!from) return;
    const [x, y] = [e.touches[0].clientX - from.x, e.touches[0].clientY - from.y];
    if (!px) {
      if (Math.hypot(x, y) < SLOP_PX) return;
      // Up, or to a side: the list scrolls, or a line slides.
      if (y < Math.abs(x) * 1.4 || node.scrollTop > 0) return void (from = null);
    }
    if (e.cancelable) e.preventDefault();
    // Harder and harder, and never further than twice the way.
    px = Math.max(1, Math.min(PULL_PX * 1.4, (y - SLOP_PX) * 0.6));
    g.pulled(px, px >= PULL_PX);
  };
  const up = () => {
    const ready = px >= PULL_PX;
    end();
    if (ready) g.go();
  };
  node.addEventListener('touchstart', down, { passive: true });
  node.addEventListener('touchmove', move, { passive: false });
  node.addEventListener('touchend', up);
  node.addEventListener('touchcancel', end);
  addEventListener('resize', end);
  return {
    update: (next) => (g = next),
    destroy() {
      node.removeEventListener('touchstart', down);
      node.removeEventListener('touchmove', move);
      node.removeEventListener('touchend', up);
      node.removeEventListener('touchcancel', end);
      removeEventListener('resize', end);
    },
  };
};
