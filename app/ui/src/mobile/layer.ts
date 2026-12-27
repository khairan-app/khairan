// How a sheet, or a screen above the whole app, comes and goes.
import { cubicOut } from 'svelte/easing';

/** Above the pages, whatever opened it. */
export function layer(node: HTMLElement) {
  document.getElementById('layers')?.append(node);
  return { destroy: () => node.remove() };
}

/** From the bottom of the screen; at once when the user wants less movement. */
export const rise = (node: HTMLElement, { duration = 280 } = {}) => ({
  duration: matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : duration,
  easing: cubicOut,
  css: (_: number, u: number) => `transform: translateY(${u * node.offsetHeight}px)`,
});
