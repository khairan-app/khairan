import type { Action } from 'svelte/action';

/** A text field as high as its text. Give it the value, so that a text set from outside counts too. */
export const fit: Action<HTMLTextAreaElement, string> = (node) => {
  const size = () => {
    node.style.height = 'auto';
    node.style.height = `${node.scrollHeight}px`;
  };
  // The size of the text changes with the system's setting, and the width with the screen.
  const seen = new ResizeObserver(size);
  seen.observe(node);
  node.addEventListener('input', size);
  size();
  return {
    update: () => queueMicrotask(size),
    destroy() {
      seen.disconnect();
      node.removeEventListener('input', size);
    },
  };
};
