import type { Action } from 'svelte/action';

/** Runs `more` each time the end of a list comes near the screen. */
export const nearEnd: Action<HTMLElement, () => unknown> = (node, more) => {
  let run = more;
  const io = new IntersectionObserver((seen) => seen.some((x) => x.isIntersecting) && void run?.(), { root: node.closest('.pg'), rootMargin: '0px 0px 600px 0px' });
  io.observe(node);
  return { update: (next) => (run = next), destroy: () => io.disconnect() };
};
