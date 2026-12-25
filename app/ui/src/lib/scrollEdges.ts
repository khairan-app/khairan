// Tells CSS where a scrolling box has more to show above or below, so that the edge fades (issue
// #1255: the sidebar's list of sections runs under its foot, and nothing said that it went on).
// `use:scrollEdges` on the scrolling element sets `data-more-above` and `data-more-below`. They are
// read on scroll, on resize and when the content changes, never per keystroke.

export function scrollEdges(node: HTMLElement) {
  function update() {
    const room = node.scrollHeight - node.clientHeight;
    node.toggleAttribute('data-more-above', node.scrollTop > 1);
    node.toggleAttribute('data-more-below', node.scrollTop < room - 1);
  }

  node.addEventListener('scroll', update, { passive: true });
  const resize = new ResizeObserver(update);
  resize.observe(node);
  const content = new MutationObserver(update);
  content.observe(node, { subtree: true, childList: true, characterData: true });
  update();
  return {
    destroy() {
      node.removeEventListener('scroll', update);
      resize.disconnect();
      content.disconnect();
    },
  };
}
