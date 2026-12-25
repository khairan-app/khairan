// What a user would suffer from on a screen, whatever its height or its layout (#1269): a page or
// pane that scrolls sideways, a control or a text cut by its container, a control or a text drawn
// under something else. Everything is measured after scrolling the element into view, as a user
// would, so nothing depends on where the fold is. No pixel value but a rounding tolerance.
import type { Page } from '@playwright/test';

export type Measure = {
  defects: string[];
  /** The controls audited, by name. */
  controls: string[];
  /** Elements drawn under the root: two measures of a settled screen see as many. */
  elements: number;
  /** Loading skeletons and busy blocks still on the screen. */
  loading: number;
};

/**
 * Lists the defects found under `root` (a CSS selector): the whole page, or an opened menu or
 * dialog, which covers the rest. Says what it looked at, so that the caller can refuse a measure of
 * a screen that is not there yet.
 */
export function measureLayout(page: Page, root = 'body'): Promise<Measure> {
  return page.evaluate(async (rootSelector) => {
    const found = document.querySelector(rootSelector);
    if (!found) return { defects: [`nothing matches ${rootSelector}`], controls: [], elements: 0, loading: 0 };
    const problems = new Set<string>();
    const scrolls = (overflow: string) => overflow === 'auto' || overflow === 'scroll';

    const name = (el: Element) => {
      const label = el.getAttribute('aria-label') || el.getAttribute('title') || el.textContent || el.getAttribute('placeholder') || '';
      const cls = typeof el.className === 'string' ? el.className.split(' ').filter((c) => c && !c.startsWith('svelte-'))[0] : '';
      return `${el.tagName.toLowerCase()}${cls ? `.${cls}` : ''} « ${label.trim().replace(/\s+/g, ' ').slice(0, 50)} »`;
    };

    /** Drawn, and meant to be seen: not hidden, transparent, inert, or clipped to a pixel for screen readers. */
    const shown = (el: Element) => {
      if (!el.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
      if (el.closest('[inert], [aria-hidden="true"]')) return false;
      for (let a: Element | null = el; a; a = a.parentElement) {
        const s = getComputedStyle(a);
        const r = a.getBoundingClientRect();
        if (s.overflow !== 'visible' && (r.width <= 1 || r.height <= 1)) return false;
      }
      return true;
    };

    /** The ancestors whose overflow applies to `el`: an absolute or fixed box escapes some of them. */
    const clippers = (el: Element) => {
      const out: { el: HTMLElement; style: CSSStyleDeclaration }[] = [];
      let position = getComputedStyle(el).position;
      for (let a = el.parentElement; a && a !== document.documentElement; a = a.parentElement) {
        const style = getComputedStyle(a);
        const contains = style.transform !== 'none' || style.filter !== 'none';
        if ((position === 'fixed' && !contains) || (position === 'absolute' && style.position === 'static' && !contains)) continue;
        position = style.position;
        if (style.overflowX !== 'visible' || style.overflowY !== 'visible') out.push({ el: a, style });
        // A modal dialog is drawn above the page: nothing outside it clips it.
        if (a.matches('dialog:modal')) break;
      }
      return out;
    };

    /** A screen redraws what depends on its scroll (arrows of a strip of tabs) on the next frames. */
    const redrawn = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));

    /** Runs `check` with `el` brought to the middle of its scrolling containers, then puts them back. */
    const scrolledTo = async (el: Element, check: () => void) => {
      const saved: [HTMLElement, number, number][] = [];
      let sideways = false;
      for (const { el: box, style } of clippers(el)) {
        const e = el.getBoundingClientRect();
        const b = box.getBoundingClientRect();
        saved.push([box, box.scrollLeft, box.scrollTop]);
        if (scrolls(style.overflowY)) box.scrollTop += e.top + e.height / 2 - (b.top + b.height / 2);
        // A strip that scrolls sideways; a whole pane that does is reported above.
        if (scrolls(style.overflowX) && box.clientHeight <= innerHeight / 2) {
          const before = box.scrollLeft;
          box.scrollLeft += e.left + e.width / 2 - (b.left + b.width / 2);
          sideways ||= box.scrollLeft !== before;
        }
      }
      if (sideways) await redrawn();
      check();
      for (const [box, left, top] of saved.reverse()) {
        box.scrollLeft = left;
        box.scrollTop = top;
      }
      if (sideways) await redrawn();
    };

    /** What of the window `el` can be drawn in. */
    const visibleArea = (el: Element) => {
      const area = { left: 0, top: 0, right: innerWidth, bottom: innerHeight, ellipsis: false };
      for (const { el: box, style } of [{ el: el as HTMLElement, style: getComputedStyle(el) }, ...clippers(el)]) {
        if (style.textOverflow === 'ellipsis' || style.webkitLineClamp !== 'none') area.ellipsis = true;
        const b = box.getBoundingClientRect();
        if (box !== el || style.overflow !== 'visible') {
          if (style.overflowX !== 'visible') {
            area.left = Math.max(area.left, b.left);
            area.right = Math.min(area.right, b.right);
          }
          if (style.overflowY !== 'visible') {
            area.top = Math.max(area.top, b.top);
            area.bottom = Math.min(area.bottom, b.bottom);
          }
        }
      }
      return area;
    };

    const at = (x: number, y: number) => document.elementFromPoint(x, y);
    const all = [found, ...found.querySelectorAll('*')];

    // Sideways scrolling: of the page, or of a whole pane (a strip of tabs or a code block may).
    if (document.documentElement.scrollWidth > innerWidth) problems.add('the page scrolls sideways');
    for (const el of all) {
      if (!(el instanceof HTMLElement) || !shown(el)) continue;
      const s = getComputedStyle(el);
      if (scrolls(s.overflowY) && el.clientHeight > innerHeight / 2 && el.scrollWidth > el.clientWidth + 1) problems.add(`${name(el)} scrolls sideways`);
    }

    // A request that is running stays busy: it is content, not a screen that loads.
    const loading = [...document.querySelectorAll('.skeleton, [aria-busy="true"]:not(.req)')].filter((el) => el.checkVisibility() && !el.closest('.req')).length;
    const audited: string[] = [];

    // Controls: whole, and on top at their centre.
    const controls = 'button, a[href], input:not([type="hidden"]), select, textarea, summary, [role="tab"], [role="menuitem"], [role="switch"], [contenteditable="true"]';
    for (const el of all) {
      if (!el.matches(controls) || !shown(el)) continue;
      audited.push(name(el));
      await scrolledTo(el, () => {
        // A link over two lines has a box per line: the first one is where it is clicked.
        const r = el.getClientRects()[0];
        if (!r || r.width <= 1 || r.height <= 1) return;
        const area = visibleArea(el.parentElement!);
        // A field or an editor taller than its container scrolls with it: its width is what counts.
        const tall = r.height > area.bottom - area.top;
        const cut = r.left < area.left - 1.5 || r.right > area.right + 1.5 || (!tall && (r.top < area.top - 1.5 || r.bottom > area.bottom + 1.5));
        if (cut) return void problems.add(`${name(el)} is cut or out of the window`);
        const x = r.left + r.width / 2;
        const y = tall ? (Math.max(r.top, area.top) + Math.min(r.bottom, area.bottom)) / 2 : r.top + r.height / 2;
        const hit = at(x, y);
        if (hit && (el.contains(hit) || (hit.closest('label') as HTMLLabelElement | null)?.control === el)) return;
        problems.add(`${name(el)} is covered by ${hit ? name(hit) : 'nothing'}`);
      });
    }

    // Texts: each line whole (an ellipsis says that there is more), and not drawn under something.
    for (const el of all) {
      const texts = Array.from(el.childNodes).filter((n) => n.nodeType === Node.TEXT_NODE && n.textContent!.trim());
      if (!texts.length || el.matches('option, style, script') || !shown(el)) continue;
      await scrolledTo(el, () => {
        const area = visibleArea(el);
        for (const text of texts) {
          const range = document.createRange();
          range.selectNodeContents(text);
          for (const r of range.getClientRects()) {
            if (r.width <= 1 || r.height <= 1) continue;
            const left = Math.max(r.left, area.left);
            const right = Math.min(r.right, area.right);
            const y = r.top + r.height / 2;
            // Lines above or below are scrolled to, or are the end of a block that says so elsewhere.
            if (y < area.top || y > area.bottom) continue;
            if (!area.ellipsis && (r.left < area.left - 2 || r.right > area.right + 2)) problems.add(`the text of ${name(el)} is cut`);
            if (right - left <= 3) continue;
            // Both ends too: a button often covers only the end of a title.
            for (const x of [left + 1.5, (left + right) / 2, right - 1.5]) {
              const hit = at(x, y);
              // `hit.contains(el)`: a text that lets clicks through.
              if (hit && (el.contains(hit) || hit.contains(el) || (hit.closest('label') as HTMLLabelElement | null)?.contains(el))) continue;
              problems.add(`the text of ${name(el)} is under ${hit ? name(hit) : 'nothing'}`);
            }
          }
        }
      });
    }

    return { defects: [...problems].sort(), controls: audited, elements: all.filter((el) => el.checkVisibility()).length, loading };
  }, root);
}
