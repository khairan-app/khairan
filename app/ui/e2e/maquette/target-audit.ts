// Target size (WCAG 2.5.8, #1263): every control can be hit on a 24×24 px area. The area is measured
// by hit testing, so that a transparent `::after` or a `<label>` counts, and a neighbour that covers
// a control does not. Exceptions of the criterion: a link inside a sentence, a small control with
// enough space around it (not for the controls of `STRICT`, which the issue asks to enlarge), and
// an equivalent control (`EQUIVALENT`).
import type { Page } from '@playwright/test';

const CONTROLS = 'button, a[href], input:not([type="hidden"]), select, summary, [role="tab"], [role="menuitem"], [role="switch"]';
/** No spacing exception: they delete or change something. */
const STRICT = 'input[type="checkbox"], input[type="radio"], .tag button, button.refresh, a.projlink';
/** `selector`: why another control does the same thing with a large enough target. */
const EQUIVALENT: Record<string, string> = {};

export function measureTargets(page: Page, root = 'body'): Promise<string[]> {
  return page.evaluate(
    ({ root, CONTROLS, STRICT, EQUIVALENT }) => {
      const found = document.querySelector(root);
      if (!found) return [`nothing matches ${root}`];
      const SIZE = 24;
      const name = (el: Element) => {
        const input = el as HTMLInputElement;
        const label = el.getAttribute('aria-label') || input.labels?.[0]?.textContent || el.getAttribute('title') || el.textContent || '';
        const cls = typeof el.className === 'string' ? el.className.split(' ').filter((c) => c && !c.startsWith('svelte-'))[0] : '';
        const type = el.tagName === 'INPUT' ? `[${input.type}]` : '';
        return `${el.tagName.toLowerCase()}${type}${cls ? `.${cls}` : ''} « ${label.trim().replace(/\s+/g, ' ').slice(0, 50)} »`;
      };
      const shown = (el: Element) => {
        if (!el.checkVisibility({ visibilityProperty: true })) return false;
        if (el.closest('[inert], [aria-hidden="true"]') || getComputedStyle(el).pointerEvents === 'none') return false;
        const r = el.getBoundingClientRect();
        return r.width > 1 && r.height > 1;
      };
      /** A click at this point goes to `el`: on itself, its content or its label (not another control of it). */
      const hits = (el: Element, x: number, y: number) => {
        const at = document.elementFromPoint(x, y);
        if (!at) return false;
        if (el.contains(at)) return true;
        const label = at.closest('label');
        return !!label && label.control === el && !at.closest(CONTROLS);
      };
      /** How far from (x, y) the clicks still go to `el`, towards (dx, dy), up to 24 px. */
      const reach = (el: Element, x: number, y: number, dx: number, dy: number) => {
        let d = 0;
        while (d < SIZE && hits(el, x + dx * (d + 0.5), y + dy * (d + 0.5))) d += 0.5;
        return d;
      };
      /** A 24×24 square around the control where every click goes to it. */
      const largeEnough = (el: Element, x: number, y: number) => {
        const left = reach(el, x, y, -1, 0);
        const right = reach(el, x, y, 1, 0);
        const up = reach(el, x, y, 0, -1);
        const down = reach(el, x, y, 0, 1);
        if (left + right < SIZE - 0.5 || up + down < SIZE - 0.5) return false;
        const x0 = Math.min(Math.max(x - SIZE / 2, x - left), x + right - SIZE);
        const y0 = Math.min(Math.max(y - SIZE / 2, y - up), y + down - SIZE);
        const points = [1, SIZE / 2, SIZE - 1];
        return points.every((i) => points.every((j) => hits(el, x0 + i, y0 + j)));
      };

      const all = [...found.querySelectorAll(CONTROLS)].filter(shown);
      const defects = new Set<string>();
      for (const el of all) {
        el.scrollIntoView({ block: 'center', inline: 'center' });
        const r = el.getClientRects()[0];
        if (!r) continue;
        const x = r.left + r.width / 2;
        const y = r.top + r.height / 2;
        // Not reachable where it is (covered, cut): the layout audit reports it.
        if (!hits(el, x, y)) continue;

        // The enlarged area of a neighbour must not take the clicks near the edges of this one
        // (two « × » side by side each delete something). Rounded corners are not probed.
        // An enlarged area never takes the clicks near the edges of its neighbour.
        for (const [px, py] of [[r.left + 1, y], [r.right - 1, y], [x, r.top + 1], [x, r.bottom - 1]]) {
          const other = document.elementFromPoint(px, py)?.closest(CONTROLS);
          if (other?.matches(STRICT) && other !== el && !hits(el, px, py)) defects.add(`${name(el)}: a click near its edge goes to ${name(other)}`);
        }

        if (largeEnough(el, x, y)) continue;
        if (Object.keys(EQUIVALENT).some((s) => el.matches(s))) continue;
        // A link inside a sentence or a line of text: its height is the line's.
        const inText = el.matches('a') && [...el.parentElement!.childNodes].some((n) => n.nodeType === Node.TEXT_NODE && n.textContent!.trim().length > 1);
        if (inText) continue;
        if (!el.matches(STRICT)) {
          // Spacing: a 24 px circle on it touches no other target, nor the circle of another small one.
          const clear = all.every((other) => {
            if (other === el || other.contains(el) || el.contains(other)) return true;
            const o = other.getBoundingClientRect();
            const near = Math.hypot(x - Math.max(o.left, Math.min(x, o.right)), y - Math.max(o.top, Math.min(y, o.bottom)));
            if (near < SIZE / 2) return false;
            const small = o.width < SIZE || o.height < SIZE;
            return !small || Math.hypot(x - (o.left + o.width / 2), y - (o.top + o.height / 2)) >= SIZE;
          });
          if (clear) continue;
        }
        defects.add(`${name(el)}: ${Math.round(r.width)}×${Math.round(r.height)}, the clickable area is under 24×24 px (WCAG 2.5.8): enlarge it with padding or a transparent ::after`);
      }
      return [...defects].sort();
    },
    { root, CONTROLS, STRICT, EQUIVALENT },
  );
}
