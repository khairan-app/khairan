// Settings → AI agent → Local AI (#1321), at the window's default (1200×780) and minimum
// (860×560) sizes: the model recommended for this computer comes first, with why.
import { expect, test } from '@playwright/test';

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`local AI at ${size.width}×${size.height}: the recommended model comes first, then the others`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/settings?section=agent');
    const local = page.locator('[data-section="local-models"]');
    const first = local.locator('[data-model]').first();
    await expect(first).toHaveAttribute('data-model', 'petit-3b');
    await expect(first.getByText('Conseillé pour cet ordinateur', { exact: true })).toBeVisible();
    await expect(first).toContainText('Testé par Khairan, et la mémoire suffit : il lui faut 8 Go, cet ordinateur en a 16.');
    await expect(local.getByRole('heading', { name: 'Autres modèles', exact: true })).toBeVisible();
    await expect(local.locator('[data-model="moyen-8b"]')).toContainText('Khairan n’a pas encore testé ce modèle.');
    await first.scrollIntoViewIfNeeded();
    await expect(first).toBeInViewport({ ratio: 1 });
    // Nothing sticks out of the section.
    expect(await local.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  });
}
