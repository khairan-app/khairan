// No text under 12 px (#1264): every visible piece of text under `root`, as the browser draws it.
// `sup` and `sub` are smaller by nature; pictures hold no text node.
import type { Page } from '@playwright/test';

export function smallText(page: Page, root = 'body'): Promise<string[]> {
  return page.evaluate((rootSelector) => {
    const found = document.querySelector(rootSelector);
    if (!found) return [`nothing matches ${rootSelector}`];
    const problems = new Set<string>();

    /** Not hidden, transparent, or clipped to a pixel for screen readers. */
    const shown = (el: Element) => {
      if (!el.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
      for (let a: Element | null = el; a; a = a.parentElement) {
        const r = a.getBoundingClientRect();
        if (getComputedStyle(a).overflow !== 'visible' && (r.width <= 1 || r.height <= 1)) return false;
      }
      return true;
    };
    const check = (el: Element, text: string, pseudo?: string) => {
      const size = parseFloat(getComputedStyle(el, pseudo).fontSize);
      if (size >= 11.99) return;
      const cls = (el.getAttribute('class') ?? '').split(' ').filter((c) => c && !c.startsWith('svelte-'))[0];
      problems.add(`${size}px ${el.tagName.toLowerCase()}${cls ? `.${cls}` : ''}${pseudo ?? ''} « ${text.trim().replace(/\s+/g, ' ').slice(0, 40)} »`);
    };

    for (const el of [found, ...found.querySelectorAll('*')]) {
      if (el.closest('sup, sub, style, script') || el.matches('option') || !shown(el)) continue;
      for (const node of el.childNodes) if (node.nodeType === Node.TEXT_NODE && node.textContent!.trim()) check(el, node.textContent!);
      // What a field shows is not a text node.
      if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
        const text = ['checkbox', 'radio', 'range', 'color'].includes(el.type) ? '' : el.value || el.placeholder;
        if (text) check(el, text);
      } else if (el instanceof HTMLSelectElement) check(el, el.selectedOptions[0]?.textContent ?? '');
      for (const pseudo of ['::before', '::after']) {
        const content = getComputedStyle(el, pseudo).content;
        if (/^".*\S.*"$/.test(content)) check(el, content.slice(1, -1), pseudo);
      }
    }
    return [...problems].sort();
  }, root);
}
