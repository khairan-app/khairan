// The last step of the first launch in the smallest window (#1424): the optional page's sentence and
// button are read without scrolling.
import { expect, test, type Page } from '@playwright/test';

for (const [locale, next, offer, sentence] of [
  ['fr-FR', /^(Suivant|Terminer)$/, 'Relier Khairan à votre code et à vos outils', /^Facultatif, et possible plus tard/],
  ['en-US', /^(Next|Finish)$/, 'Connect Khairan to your code and your tools', /^Optional, and you can do it later/],
] as const) {
  for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
    test(`first launch, last step at ${size.width}×${size.height} (${locale}): the optional button is above the bottom bar`, async ({ page }) => {
      await page.setViewportSize(size);
      if (locale === 'en-US') {
        await page.goto('/#/settings?section=profile');
        await page.getByLabel('Langue').selectOption('en');
        await expect(page.locator('[data-save-status]')).toHaveText('Saved');
      }
      await page.goto('/#/onboarding');
      const forward = page.getByRole('button', { name: next });
      await forward.click();
      await expect(page.getByRole('heading', { level: 1, name: locale === 'en-US' ? 'AI agent' : 'Agent IA' })).toBeFocused();
      await forward.click();
      // The fake backend's warning under the wake word.
      await expect(page.locator('#ob-wake-checks p')).toBeVisible();
      const button = page.locator('main.pane .offer').getByRole('button', { name: offer, exact: true });
      await expect(page.getByText(sentence)).toBeVisible();
      const bar = (await page.locator('main.pane .nav-bar').boundingBox())!;
      const box = (await button.boundingBox())!;
      expect(box.y + box.height).toBeLessThanOrEqual(bar.y);
      expect(await page.locator('main.pane .scroll-area').evaluate((el) => el.scrollTop)).toBe(0);
      // The room is taken from the top only in short windows.
      const padding = await page.locator('main.pane .inner').evaluate((el) => getComputedStyle(el).paddingTop);
      if (size.height > 700) expect(padding).toBe('64px');
    });
  }
}
