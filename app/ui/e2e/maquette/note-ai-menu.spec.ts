// The « IA » menu of a note's toolbar (#1323): one button, whole inside the window at both sizes,
// greyed entries reached with the keyboard.
import { expect, test } from '@playwright/test';

const SIZES = [
  { width: 1200, height: 780 },
  { width: 860, height: 560 },
];

for (const size of SIZES) {
  for (const lang of ['fr', 'en'] as const) {
    test(`AI menu at ${size.width}×${size.height} in ${lang}: inside the window, usable with the keyboard`, async ({ page }) => {
      await page.setViewportSize(size);
      // The fake backend's settings say French: English is chosen there, as a user would.
      if (lang === 'en') {
        await page.goto('/#/settings?section=profile');
        await page.getByLabel('Langue').selectOption('en');
        await expect(page.locator('html')).toHaveAttribute('lang', 'en');
      }
      await page.goto('/#/notes/1');
      const bar = page.locator('main').getByRole('toolbar');
      const button = bar.getByRole('button', { name: lang === 'fr' ? 'IA' : 'AI', exact: true });
      await expect(button).toBeVisible();
      if (size.width === 1200) expect((await bar.boundingBox())!.height, 'the toolbar on one line').toBeLessThan(45);

      await button.press('Enter');
      const menu = page.locator('[data-memo-ai-menu]');
      await expect(page.locator('[data-memo-rewrite]')).toBeFocused();
      await expect(menu.locator('[data-ai-line]')).toContainText('Claude Code');
      const box = (await menu.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(size.width);
      expect(box.y + box.height).toBeLessThanOrEqual(size.height);
      // The last entry is reached, scrolled into view inside the menu.
      await page.keyboard.press('End');
      const last = page.locator('[data-memo-assist-action="extract_actions"]');
      await expect(last).toBeFocused();
      await expect(last).toBeInViewport({ ratio: 1 });
      await page.keyboard.press('Escape');
      await expect(menu).toBeHidden();
      await expect(button).toBeFocused();
    });
  }
}

// A note with headings adds « Plan » to the bar: it still holds on one line, its label hidden where
// the panel is short of room, and shown where there is room.
for (const lang of ['fr', 'en'] as const) {
  test(`toolbar of a note with headings in ${lang}: one line, « Plan » named even without its label`, async ({ page }) => {
    await page.setViewportSize(SIZES[0]);
    if (lang === 'en') {
      await page.goto('/#/settings?section=profile');
      await page.getByLabel('Langue').selectOption('en');
      await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    }
    await page.goto('/#/notes');
    await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
    const id = await page.evaluate(() =>
      (window as unknown as { __stenoMock: { createMemo(t: string, b: string): number } }).__stenoMock.createMemo('Plan', '# Un titre\n\nDu texte.'),
    );
    await page.evaluate((i) => (window.location.hash = `#/notes/${i}`), id);
    const bar = page.locator('main').getByRole('toolbar');
    const outline = bar.getByRole('button', { name: lang === 'fr' ? 'Plan de la note' : 'Note outline', exact: true });
    await expect(outline).toBeVisible();
    for (const width of [1200, 1230, 1260, 1300, 1400]) {
      await page.setViewportSize({ width, height: 780 });
      await expect.poll(async () => (await bar.boundingBox())!.height, { message: `one line at ${width}` }).toBeLessThan(45);
    }
    await expect(outline.locator('.flabel')).toBeVisible();
    await page.setViewportSize(SIZES[0]);
    await expect(outline.locator('.flabel')).toBeHidden();
  });
}

test('AI menu on an empty note: every entry greyed, reached and without effect', async ({ page }) => {
  await page.goto('/#/notes/new');
  const button = page.locator('[data-memo-ai-trigger]');
  await button.click();
  const rewrite = page.locator('[data-memo-rewrite]');
  await expect(rewrite).toBeFocused();
  await expect(rewrite).toHaveAttribute('aria-disabled', 'true');
  await expect(rewrite).toHaveAccessibleDescription('Écrivez du texte pour utiliser ces actions.');
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('[data-memo-assist-action="fix"]')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-memo-ai-menu]')).toBeVisible();
});
