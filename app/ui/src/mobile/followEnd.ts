import type { Action } from 'svelte/action';

type Follow = {
  /** The last child is read from its first line, when it is higher than the part. */
  whole?: boolean;
  /** How many children the user has put there: one more, and the end is what they look at. */
  added?: number;
  /** Told when the user leaves the end, and when they are back. */
  moved?: (atEnd: boolean) => void;
};
/** This near the end, the user is at it. */
const NEAR = 60;
/** Little enough for the child above to be out of sight. */
const ABOVE = 8;

/** The part of the page that scrolls around this node stays at its end, whatever comes and whatever the screen becomes, until the user
 * goes up in it. */
export const followEnd: Action<HTMLElement, Follow> = (node, now) => {
  let o = now;
  let atEnd = true;
  const part = node.closest<HTMLElement>('[data-scroll]')!;
  const sizes = () => `${part.clientWidth} ${part.clientHeight} ${part.scrollHeight}`;
  const end = () => {
    const bottom = part.scrollHeight - part.clientHeight;
    const last = o.whole ? node.lastElementChild : null;
    return last ? Math.min(bottom, part.scrollTop + last.getBoundingClientRect().top - part.getBoundingClientRect().top - ABOVE) : bottom;
  };
  let size = '';
  const seen = new ResizeObserver(() => {
    size = sizes();
    if (atEnd) part.scrollTo({ top: end() });
  });
  // Another size moves it too: only what the user does in it counts.
  const scrolled = () => {
    if (size !== sizes() || part.scrollHeight - part.clientHeight <= NEAR) return;
    const is = part.scrollTop > end() - NEAR;
    if (is !== atEnd) o.moved?.(is);
    atEnd = is;
  };
  part.addEventListener('scroll', scrolled, { passive: true });
  seen.observe(part);
  seen.observe(node);
  return {
    update(next) {
      if ((next.added ?? 0) > (o.added ?? 0)) atEnd = true;
      o = next;
    },
    destroy() {
      seen.disconnect();
      part.removeEventListener('scroll', scrolled);
    },
  };
};
