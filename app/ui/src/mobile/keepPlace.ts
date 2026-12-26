// The line at the top of what scrolls stays there when the screen changes size: its lines are cut otherwise, and the same
// number of points down is another place. The place is noted while the finger scrolls, before the size changes.
const SCROLLS = '.pg, .in-sheet, [data-scroll]';
const LINES = '.ln, .ev, .act, .cm-line, .rw, .said, li, p, h1, h2, h3, button, section';

/** `above`: the part of the line already gone over the top, for a long one has another height once it is cut elsewhere.
 *  `under`: the points from the top to a line that starts below it. */
type Place = { line: Element; above: number; under: number } | 'end';

/** Where the lines are first seen: under the head that stays while the page scrolls, whose height follows the margins of the screen. */
function topOf(node: Element): number {
  const top = node.getBoundingClientRect().top;
  const head = node.querySelector('.pg-top')?.getBoundingClientRect();
  return head && head.top <= top + 1 ? Math.max(top, head.bottom) : top;
}

export function keepPlaces(): { back: (inSight?: string) => void; stop: () => void } {
  const places = new WeakMap<Element, Place>();
  /** What has moved, and its width then. */
  const waiting = new Map<HTMLElement, number>();
  let timer: ReturnType<typeof setTimeout> | undefined;

  function note(node: HTMLElement) {
    if (node.scrollTop <= 0) return void places.delete(node);
    if (node.scrollHeight - node.scrollTop - node.clientHeight < 2) return void places.set(node, 'end');
    const box = node.getBoundingClientRect();
    const y = topOf(node) + 2;
    const at = document.elementsFromPoint(box.left + box.width / 2, y).find((e) => e !== node && node.contains(e) && !e.closest('.pg-top'));
    const line = at?.closest(LINES);
    if (!line || !node.contains(line)) return;
    const { top, height } = line.getBoundingClientRect();
    const from = top - topOf(node);
    places.set(node, { line, above: height ? Math.max(0, -from / height) : 0, under: Math.max(0, from) });
  }
  const scrolled = (e: Event) => {
    if (!(e.target instanceof HTMLElement) || !e.target.matches(SCROLLS)) return;
    waiting.set(e.target, e.target.clientWidth);
    timer ??= setTimeout(() => {
      timer = undefined;
      // Of another width since, before the page is told: what is at the top now is not what was read.
      for (const [node, width] of waiting) if (node.isConnected && node.clientWidth === width) note(node);
      waiting.clear();
    }, 100);
  };
  function put() {
    for (const node of document.querySelectorAll<HTMLElement>(SCROLLS)) {
      const place = places.get(node);
      if (place === 'end') node.scrollTop = node.scrollHeight;
      else if (place?.line.isConnected) {
        const { top, height } = place.line.getBoundingClientRect();
        const off = top + place.above * height - topOf(node) - place.under;
        if (Math.abs(off) >= 1) node.scrollTop += off;
      }
    }
  }
  document.addEventListener('scroll', scrolled, { capture: true, passive: true });
  return {
    /** `inSight`: a line to be seen whatever the place was, once it is there. */
    back(inSight) {
      put();
      // The lines that had never been on screen have their own height once drawn.
      requestAnimationFrame(() => {
        put();
        requestAnimationFrame(() => {
          put();
          if (inSight) document.querySelector(inSight)?.scrollIntoView({ block: 'nearest' });
        });
      });
    },
    stop() {
      clearTimeout(timer);
      document.removeEventListener('scroll', scrolled, { capture: true });
    },
  };
}
