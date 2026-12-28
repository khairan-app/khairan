// The line at the top of what scrolls stays there when the screen changes size: its lines are cut otherwise, and the same
// number of points down is another place. The place is noted while the finger scrolls, before the size changes.
const SCROLLS = '.pg, .in-sheet, [data-scroll]';
const LINES = '.ln, .ev, .act, .cm-line, .rw, .said, li, p, h1, h2, h3, button, section';
/** Points: more than there are between two lines, with the edge of a card. */
const BETWEEN = 80;
/** Milliseconds a new screen takes to settle: a line that was not in sight has its own height once drawn, and moves those below it. */
const SETTLES = 500;

/** `above`: the part of the line already gone over the top, for a long one has another height once it is cut elsewhere.
 *  `under`: the points from the top to a line that starts below it. */
type Place = { line: Element; above: number; under: number } | 'end';

/** Where the lines are first seen: under the head that stays while the page scrolls, whose height follows the margins of the screen. */
function topOf(node: Element): number {
  const top = node.getBoundingClientRect().top;
  const head = node.querySelector('.pg-top')?.getBoundingClientRect();
  return head && head.top <= top + 1 ? Math.max(top, head.bottom) : top;
}

/** The line at the top, or else the next one: the top may be between two of them. What holds several lines says too little of
 *  where one was in it, and is taken only when none of them is near. */
function lineOf(node: Element): Element | undefined {
  const box = node.getBoundingClientRect();
  const top = topOf(node) + 2;
  let around: Element | undefined;
  for (let y = top; y <= top + BETWEEN; y += 8) {
    const at = document.elementsFromPoint(box.left + box.width / 2, y).find((e) => e !== node && node.contains(e) && !e.closest('.pg-top'));
    const line = at?.closest(LINES);
    if (!line || !node.contains(line)) continue;
    if (!line.querySelector(LINES)) return line;
    around ??= line;
  }
  return around;
}

export function keepPlaces(): { back: (inSight?: string) => void; stop: () => void } {
  const places = new WeakMap<Element, Place>();
  /** What has moved, and its width then. */
  const waiting = new Map<HTMLElement, number>();
  /** Where each part was put back, while the new screen settles. */
  const held = new Map<HTMLElement, number>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let frame = 0;
  let toShow: string | undefined;

  /** Nobody has moved it since: neither a finger, nor the page. What has become too short is moved by the browser. */
  function isWherePut(node: HTMLElement): boolean {
    const at = held.get(node) ?? NaN;
    return Math.abs(node.scrollTop - at) < 1 || (node.scrollTop < at && node.scrollHeight - node.scrollTop - node.clientHeight < 1);
  }

  function note(node: HTMLElement) {
    if (node.scrollTop <= 0) return void places.delete(node);
    if (node.scrollHeight - node.scrollTop - node.clientHeight < 2) return void places.set(node, 'end');
    const line = lineOf(node);
    // The place noted before is another one by now.
    if (!line) return void places.delete(node);
    const { top, height } = line.getBoundingClientRect();
    const from = top - topOf(node);
    places.set(node, { line, above: height ? Math.max(0, -from / height) : 0, under: Math.max(0, from) });
  }
  const scrolled = (e: Event) => {
    if (!(e.target instanceof HTMLElement) || !e.target.matches(SCROLLS)) return;
    waiting.set(e.target, e.target.clientWidth);
    timer ??= setTimeout(() => {
      timer = undefined;
      // Of another width since, before the page is told: what is at the top now is not what was read. Put back, it is still the same place.
      for (const [node, width] of waiting) if (node.isConnected && node.clientWidth === width && !isWherePut(node)) note(node);
      waiting.clear();
    }, 100);
  };
  function put(node: HTMLElement) {
    const place = places.get(node);
    if (!place) return;
    if (place === 'end') node.scrollTop = node.scrollHeight;
    else if (place.line.isConnected) {
      const { top, height } = place.line.getBoundingClientRect();
      const off = top + place.above * height - topOf(node) - place.under;
      if (Math.abs(off) >= 1) node.scrollTop += off;
    }
    held.set(node, node.scrollTop);
  }
  /** Brings a line in sight: where it is then is the place. */
  function show(css: string) {
    const line = document.querySelector(css);
    const node = line?.closest<HTMLElement>(SCROLLS);
    if (!line || !node) return;
    line.scrollIntoView({ block: 'nearest' });
    places.set(node, { line, above: 0, under: line.getBoundingClientRect().top - topOf(node) });
    held.set(node, node.scrollTop);
  }
  document.addEventListener('scroll', scrolled, { capture: true, passive: true });
  return {
    /** `inSight`: a line to be seen whatever the place was, once it is there. */
    back(inSight) {
      toShow = inSight ?? toShow;
      const end = performance.now() + SETTLES;
      let frames = 0;
      const again = () => {
        frames++;
        // In the first ones, the browser and the text of a note move it too, each to where it takes the place to be.
        for (const node of document.querySelectorAll<HTMLElement>(SCROLLS)) if (frames <= 3 || isWherePut(node)) put(node);
        if (frames === 3 && toShow) show(toShow);
        if (frames === 3) toShow = undefined;
        if (performance.now() < end) frame = requestAnimationFrame(again);
        else held.clear();
      };
      cancelAnimationFrame(frame);
      again();
    },
    stop() {
      clearTimeout(timer);
      cancelAnimationFrame(frame);
      document.removeEventListener('scroll', scrolled, { capture: true });
    },
  };
}

/** Milliseconds. What a page shows comes little by little, and has its height only once it is drawn: it is in its place once it has
 *  kept it this long. */
const HOLDS = 400;
const AT_MOST = 5000;
/** Calls `put` until it has had nothing to move for a while, or the user moves the page: it answers whether it moved something.
 *  The returned function leaves it there. */
export function holdPlace(put: () => boolean): () => void {
  let frame = 0;
  const start = performance.now();
  let moved = start;
  const again = () => {
    const now = performance.now();
    if (put()) moved = now;
    if (now - moved < HOLDS && now - start < AT_MOST) frame = requestAnimationFrame(again);
    else stop();
  };
  const moves = ['pointerdown', 'wheel', 'keydown'] as const;
  const stop = () => {
    cancelAnimationFrame(frame);
    for (const move of moves) window.removeEventListener(move, stop, true);
  };
  for (const move of moves) window.addEventListener(move, stop, true);
  again();
  return stop;
}
/** Brings a line in sight, and holds it there. */
export function holdLine(line: Element, block: ScrollLogicalPosition): () => void {
  return holdPlace(() => {
    const { top } = line.getBoundingClientRect();
    line.scrollIntoView({ block });
    return Math.abs(line.getBoundingClientRect().top - top) >= 1;
  });
}
