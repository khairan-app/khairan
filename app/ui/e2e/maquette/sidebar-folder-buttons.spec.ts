import { expect, test, type Locator } from '@playwright/test';

// The sidebar is dark in every theme: its buttons take its own colours, not the page's text (#1264).
// Both are icons only, so 3:1 (WCAG 1.4.11).

/** Contrast of a button's icon on what it is painted on, and its focus ring if it shows one. */
const contrasts = (button: Locator) => button.evaluate((el) => {
  type Rgba = number[];
  const parse = (v: string): Rgba => {
    const n = v.match(/[\d.]+/g)!.map(Number);
    // `color-mix` is computed as `color(srgb r g b)`, channels from 0 to 1.
    const rgb = v.startsWith('color(') ? n.slice(0, 3).map((c) => c * 255) : n.slice(0, 3);
    return [...rgb, n[3] ?? 1];
  };
  const over = (top: Rgba, bg: Rgba) => [0, 1, 2].map((i) => top[i] * top[3] + bg[i] * (1 - top[3]));
  const lum = (c: number[]) => {
    const [r, g, b] = c.slice(0, 3).map((x) => (x / 255 <= 0.04045 ? x / 255 / 12.92 : ((x / 255 + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const ratio = (a: number[], b: number[]) => {
    const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
    return (hi + 0.05) / (lo + 0.05);
  };
  // The lightest stop of the sidebar's gradient is the worst case for a light icon.
  const side = getComputedStyle(el.closest('.side')!);
  const bg = over(parse(getComputedStyle(el).backgroundColor), parse(side.getPropertyValue('--side-1').trim().replace(/^#(..)(..)(..)$/, (_, r, g, b) => `rgb(${[r, g, b].map((h) => parseInt(h, 16)).join(',')})`)));
  const style = getComputedStyle(el);
  const icon = parse(style.color);
  icon[3] *= Number(getComputedStyle(el.querySelector('svg')!).opacity);
  return {
    icon: ratio(over(icon, [...bg, 1]), bg),
    ring: el.matches(':focus-visible') ? ratio(over(parse(style.outlineColor), [...bg, 1]), bg) : null,
  };
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`the buttons of « Dossiers » show on the sidebar, ${colorScheme} theme`, async ({ page }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
    await page.goto('/#/notes');
    const head = page.locator('[data-folder-tree] .head');
    const plus = head.getByRole('button', { name: 'Nouveau dossier' });
    const more = head.getByRole('button', { name: /^Actions sur/ });
    for (const [name, button] of [['+', plus], ['…', more]] as const) {
      await page.mouse.move(600, 10);
      await expect.poll(async () => (await contrasts(button)).icon, `${name} at rest`).toBeGreaterThanOrEqual(3);
      await button.hover();
      await expect.poll(async () => (await contrasts(button)).icon, `${name} hovered`).toBeGreaterThanOrEqual(3);
    }
    // Keyboard focus, from the « + » to the « … ».
    await page.mouse.move(600, 10);
    await plus.focus();
    await page.keyboard.press('Tab');
    await expect(more).toBeFocused();
    await expect.poll(async () => (await contrasts(more)).ring ?? 0, 'focus ring of …').toBeGreaterThanOrEqual(3);
    expect((await contrasts(more)).icon).toBeGreaterThanOrEqual(3);
    await page.keyboard.press('Shift+Tab');
    await expect.poll(async () => (await contrasts(plus)).ring ?? 0, 'focus ring of +').toBeGreaterThanOrEqual(3);
    // Open: the button keeps its colour.
    await more.click();
    await page.mouse.move(600, 10);
    await expect(more).toHaveAttribute('aria-expanded', 'true');
    await expect.poll(async () => (await contrasts(more)).icon, '… open').toBeGreaterThanOrEqual(3);
  });
}
