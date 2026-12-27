// What the eye misses on a screen: a text too pale, a control too small for a finger, words cut by
// a large text. Measured on what is shown, not on the style sheet.
import type { Page } from '@playwright/test';
import { sharpEnough, type Ink } from './contrast';

/** Where a screen reader stops with nothing to say, or says too much: an empty element that has a role of its own (one that only has
 * `aria-live` is no stop), a field without a name (a label with no words in it takes away the one that its placeholder gives), or whose
 * placeholder is said after the same name, a button that is said as a part of a heading. */
export const wrongStops = (page: Page) =>
  page.evaluate(() => {
    const said = (e: Element) => !e.closest('[inert], [hidden]') && e.checkVisibility();
    const empty = [...document.querySelectorAll('[role=status], [role=alert], [role=timer], [role=log]')].filter((e) => !e.textContent?.trim());
    const twice = [...document.querySelectorAll('[placeholder][aria-label]')].filter((e) => e.getAttribute('placeholder') === e.getAttribute('aria-label'));
    const nameless = [...document.querySelectorAll<HTMLInputElement>('input:not([type=file]), textarea')].filter(
      (e) => !e.closest('[aria-hidden=true]') && !e.hasAttribute('aria-label') && (e.labels?.length ? ![...e.labels].some((l) => l.textContent?.trim()) : !e.placeholder),
    );
    return [...empty, ...twice, ...nameless, ...document.querySelectorAll(':is(h1, h2, h3):has(button, a, input)')].filter(said).map((e) => e.outerHTML.replace(/<!--.*?-->/g, '').slice(0, 120));
  });

/** Lines whose tick, switch or light is not at their end, where it is looked for: a large text puts it under their icon, or beside their
 * words but too high or too low. Only a switch may be under the words. */
export const strayEnds = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll('.rw')].flatMap((line) => {
      const [words, end] = [line.querySelector('b'), line.lastElementChild!];
      if (!words || end.textContent?.trim() || line.closest('[inert]') || !line.checkVisibility()) return [];
      const [l, w, e] = [line, words, end.querySelector('svg') ?? end].map((x) => x.getBoundingClientRect());
      const off = Math.round(e.y + e.height / 2 - (l.y + l.height / 2));
      const why = e.left <= w.left ? 'under the icon' : Math.abs(off) > 2 && !end.matches('.sw') ? `${Math.abs(off)} points too ${off > 0 ? 'low' : 'high'}` : null;
      return why ? [`« ${words.textContent} » ${end.tagName.toLowerCase()}.${end.getAttribute('class')}: ${why}`] : [];
    }),
  );

/** Controls whose own touched area is under `size` points: what is drawn, what is added around it, less what a neighbour takes. */
export const smallTargets = (page: Page, size: number) =>
  page.evaluate((size) => {
    const BARS = 'nav, .pg-top, #strip, .sh, .ends, .toast, section.on-air';
    const found: string[] = [];
    for (const el of document.querySelectorAll<HTMLElement>('button, input, textarea, [role="switch"]')) {
      if (el.matches('.sr-only, [hidden], [tabindex="-1"]') || el.closest('[inert]')) continue;
      const r = el.getBoundingClientRect();
      const cx = r.x + r.width / 2;
      const cy = r.y + r.height / 2;
      // A field is touched through its box.
      const own = (e: Element | null) => !!e && (el.contains(e) || (el.matches('input, textarea') && !!e.closest('label, .boxed, .srch, .ask')?.contains(el)));
      if (cx < 0 || cx > innerWidth || !own(document.elementFromPoint(cx, cy))) continue;
      // Half out of what scrolls: a finger brings the rest.
      const scroller = el.closest('.strip, .pg, .in-sheet, [data-scroll], .open')?.getBoundingClientRect() ?? new DOMRect(0, 0, innerWidth, innerHeight);
      /** How far the control goes on that side, or all that is needed when it is the screen or a bar over the list that cuts it. */
      const reach = (dx: number, dy: number) => {
        for (let n = 1; n < size; n++) {
          const [x, y] = [cx + dx * n, cy + dy * n];
          if (x < Math.max(0, scroller.left) || x >= Math.min(innerWidth, scroller.right) || y < Math.max(0, scroller.top) || y >= Math.min(innerHeight, scroller.bottom)) return size;
          const e = document.elementFromPoint(x, y);
          if (!e) return size;
          if (!own(e)) return (e.closest(BARS) && !el.closest(BARS)) || e.closest('.hide') ? size : n - 1;
        }
        return size;
      };
      const wide = reach(-1, 0) + reach(1, 0) + 1;
      const high = reach(0, -1) + reach(0, 1) + 1;
      if (wide < size - 1 || high < size - 1) found.push(`${wide}×${high} « ${(el.getAttribute('aria-label') ?? el.textContent ?? '').trim().slice(0, 40)} » ${el.className}`);
    }
    return found;
  }, size);

/** Words that leave the screen on the side, that their box cuts, that are in two pieces, or that are over others or a button; and a button out of its card. */
export const cutText = (page: Page) =>
  page.evaluate(() => {
    const found: string[] = [];
    /** Each line of words that shows, and what it goes over the page with: a bar or a sheet covers what is under it. */
    const lines: { e: Element; r: DOMRect; layer: Element | null }[] = [];
    const seen = (e: Element) => !e.closest('[inert], .sr-only, .under, [hidden]') && getComputedStyle(e).visibility !== 'hidden' && getComputedStyle(e).clipPath === 'none' && e.checkVisibility({ contentVisibilityAuto: true });
    /** What the screen, and each box around `e` that scrolls or cuts, leave of `r` in height. */
    const inSight = (e: Element, r: DOMRect) => {
      let [top, bottom] = [Math.max(r.top, 0), Math.min(r.bottom, innerHeight)];
      for (let box: Element | null = e; box; box = box.parentElement) {
        if (getComputedStyle(box).overflowY === 'visible') continue;
        const b = box.getBoundingClientRect();
        [top, bottom] = [Math.max(top, b.top), Math.min(bottom, b.bottom)];
      }
      return { top, bottom };
    };
    /** Whether the middle of the line `r` is on the screen: a passage of two lines hides the next ones. */
    const shows = (e: Element, r: DOMRect) => {
      const y = r.y + r.height / 2;
      const { top, bottom } = inSight(e, r);
      return y > top && y < bottom;
    };
    /** What the words go over the page with: a bar, a sheet, or a button that stays in sight while the page goes under it. */
    const layerOf = (e: Element) => {
      for (let box: Element | null = e; box; box = box.parentElement) if (box.matches('nav, .pg-top, #strip, .sh, .toast, .sheet, .cover > .page, .pg') || getComputedStyle(box).position === 'sticky') return box;
      return null;
    };
    const say = (e: Element, why: string) => found.push(`${why}: « ${(e.textContent ?? '').trim().slice(0, 40)} » ${e.tagName.toLowerCase()}.${e.className}`);
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      const e = n.parentElement!;
      if (!n.textContent?.trim() || e.closest('script, style') || !seen(e)) continue;
      // What slides sideways on purpose, and a table wider than the page.
      if (e.closest('.cps:not(.wrapped), .strip, .cm-table')) continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      const r = range.getBoundingClientRect();
      for (const r of range.getClientRects()) if (r.width > 2 && shows(e, r)) lines.push({ e, r, layer: layerOf(e) });
      // A word in two pieces is not read at once. A path, a name of a program or an address is longer than any line.
      for (const word of e.closest('code') ? [] : n.textContent.matchAll(/https?:\S+|[\p{L}\p{N}]+/gu)) {
        if (/^https?:/.test(word[0])) continue;
        range.setStart(n, word.index);
        range.setEnd(n, word.index + word[0].length);
        if (new Set([...range.getClientRects()].filter((q) => q.width > 2).map((q) => Math.round(q.y))).size > 1) say(e, `« ${word[0]} » is in two pieces`);
      }
      if (r.width && (r.left < -1 || r.right > innerWidth + 1)) say(e, 'off the screen');
      for (let box: Element | null = e; box && !box.matches('.pg, .in-sheet, [data-scroll]'); box = box.parentElement) {
        const s = getComputedStyle(box);
        if (s.overflowX === 'visible' && s.overflowY === 'visible') continue;
        const b = box.getBoundingClientRect();
        if (r.right > b.right + 1.5 || r.left < b.left - 1.5) say(e, `cut on the side by ${box.className}`);
        // Two lines and an ellipsis are a choice, for a passage; half a line is not.
        else if (s.webkitLineClamp === 'none' && (r.bottom > b.bottom + 3 || r.top < b.top - 3)) say(e, `cut in height by ${box.className}`);
        break;
      }
    }
    for (const [i, a] of lines.entries()) {
      for (const b of lines.slice(i + 1)) {
        if (a.layer !== b.layer || a.e === b.e) continue;
        const wide = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
        const high = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
        // The box of a line is higher than its letters: two lines close to each other share a few points.
        if (wide > 1 && high > Math.min(a.r.height, b.r.height) / 3) say(b.e, `over « ${(a.e.textContent ?? '').trim().slice(0, 30)} »`);
      }
    }
    /** What `e` is drawn on: the first box around it with a line or a colour of its own. */
    const cardOf = (e: Element) => {
      for (let box = e.parentElement; box; box = box.parentElement) {
        const s = getComputedStyle(box);
        if (parseFloat(s.borderRightWidth) || s.backgroundImage !== 'none' || !/^rgba\(.*, 0\)$/.test(s.backgroundColor)) return box.getBoundingClientRect();
      }
      return new DOMRect(0, 0, innerWidth, innerHeight);
    };
    // A control wider than its card, and words that go under the control next to them.
    for (const c of document.querySelectorAll('button')) {
      if (!seen(c)) continue;
      const [b, layer] = [c.getBoundingClientRect(), layerOf(c)];
      const card = cardOf(c);
      if (!c.closest('.cps:not(.wrapped), .strip, .cm-table') && (b.right > card.right + 1 || b.left < card.left - 1)) say(c, 'wider than its card');
      const { top, bottom } = inSight(c, b);
      for (const { e, r, layer: own } of lines) {
        if (own !== layer || c.contains(e) || e.contains(c)) continue;
        const wide = Math.min(r.right, b.right) - Math.max(r.left, b.left);
        const high = Math.min(r.bottom, bottom) - Math.max(r.top, top);
        if (wide > 1 && high > r.height / 3) say(e, `under the button « ${(c.getAttribute('aria-label') ?? c.textContent ?? '').trim().slice(0, 30)} »`);
      }
    }
    return [...new Set(found)];
  });

/** Texts and icons under 4.5:1 (3:1 for the large ones and the icons), against the pixels behind them. */
export async function paleText(page: Page): Promise<string[]> {
  // The control just touched is paler while the finger is on it.
  await page.waitForFunction(() => !document.querySelector('button:active'));
  const inks = await page.evaluate(() => {
    const items: Ink[] = [];
    const tabs = document.querySelector('nav.tabs')?.getBoundingClientRect().top ?? Infinity;
    const add = (e: Element, rects: Iterable<DOMRect>, text: string) => {
      const s = getComputedStyle(e);
      // Nothing to read: a control that cannot be used, and what is under a sheet.
      if (e.closest('[inert], :disabled, .sr-only, .under, .av') || s.visibility === 'hidden' || s.clipPath !== 'none') return;
      let opacity = 1;
      for (let x: Element | null = e; x; x = x.parentElement) opacity *= +getComputedStyle(x).opacity;
      const px = parseFloat(s.fontSize);
      const large = !text || px >= 24 || (px >= 18.66 && +s.fontWeight >= 700);
      for (const q of rects) {
        if (q.width < 2 || q.height < 2) continue;
        const top = document.elementFromPoint(q.x + q.width / 2, q.y + q.height / 2);
        if (!top || !(top === e || e.contains(top) || top.contains(e)) || top.matches('.pg, .sheet, .in-sheet')) continue;
        // Out of what scrolls, where nothing is over it: a phone on a table shows the page on its upper half only.
        const home = e.closest('.pg, .in-sheet, [data-scroll], .open') ?? document.body;
        if (!home.contains(top)) continue;
        // Beside the tabs that float, or between them and the edge of the screen: on its way out.
        if (e.closest('.pg') && q.bottom > tabs) continue;
        // Half out of what scrolls, or under a bar and its shadow: a finger brings the rest.
        const covered = (y: number, by: Element | null = document.elementFromPoint(q.x + q.width / 2, y)) => !!by && (!home.contains(by) || (!!by.closest('nav, section.on-air') && !e.closest('nav, section.on-air')));
        // The same for a line of choices that slides sideways.
        const row = e.closest('.cps, .strip')?.getBoundingClientRect();
        if (row && (q.right > Math.min(innerWidth, row.right) + 1 || q.left < Math.max(0, row.left) - 1)) continue;
        // Cut by the edge of the part that scrolls: the line that ends this part is not behind the text.
        const part = e.closest('[data-scroll]');
        const edge = part ? part.getBoundingClientRect().top + part.clientTop : -Infinity;
        if (part && (q.y < edge - 1 || q.bottom > edge + part.clientHeight + 1)) continue;
        if (!e.closest('nav, section.on-air') && (covered(q.y + 1) || covered(q.bottom - 1) || document.elementFromPoint(q.x + q.width / 2, q.bottom + 14)?.closest('section.on-air') || document.elementFromPoint(q.x + q.width / 2, q.y - 14)?.closest('section.on-air'))) continue;
        items.push({ x: q.x, y: q.y, w: q.width, h: q.height, color: s.color, opacity, large, what: `« ${text || 'icon'} » ${e.parentElement?.className} > ${e.tagName.toLowerCase()}.${e.getAttribute('class') ?? ''}` });
      }
    };
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if (!n.textContent?.trim() || n.parentElement!.closest('script, style')) continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      add(n.parentElement!, range.getClientRects(), n.textContent.trim().slice(0, 40));
    }
    for (const svg of document.querySelectorAll('svg')) add(svg, [svg.getBoundingClientRect()], '');
    return items;
  });
  const bare = await page.addStyleTag({ content: '* { color: transparent !important; -webkit-text-fill-color: transparent !important; text-decoration-color: transparent !important; caret-color: transparent !important; transition: none !important; }' });
  const png = await page.screenshot({ scale: 'css' });
  await bare.evaluate((e) => (e as Element).remove());
  return page.evaluate(sharpEnough, [png.toString('base64'), inks] as const);
}
