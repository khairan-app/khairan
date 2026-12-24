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
