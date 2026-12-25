// The search field has its own row, as wide as the page (#1286), against the fake backend (mock.ts).
import { expect, test, type Page } from '@playwright/test';

/** The fake backend's settings say French: English is chosen in the settings, as a user would. */
async function open(page: Page, lang: 'fr' | 'en') {
  if (lang === 'en') {
    await page.goto('/#/settings?section=profile');
    await page.getByLabel('Langue').selectOption('en');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    // Reloading before the save has landed would lose it.
    await expect(page.locator('[data-save-status]')).toHaveText('Saved');
    await page.goto('/#/search');
    await page.reload();
  } else await page.goto('/#/search');
  await expect(page.locator('html')).toHaveAttribute('lang', lang);
}

for (const lang of ['fr', 'en'] as const) {
  for (const viewport of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
    test(`search field: alone on its row, placeholder whole (${lang}, ${viewport.width}×${viewport.height})`, async ({ page }) => {
      await page.setViewportSize(viewport);
      await open(page, lang);
      const form = page.locator('main.content form');
      const input = form.locator('input[data-search]');
      const filters = form.locator('select');
      const ask = form.getByRole('button', { name: lang === 'en' ? 'Ask AI' : 'Demander à l’IA', exact: true });
      // Both filters are there once the projects and the tags are loaded.
      await expect(filters).toHaveCount(2);

      const room = await input.evaluate(async (el: HTMLInputElement) => {
        await document.fonts.ready;
        const own = getComputedStyle(el);
        const hint = getComputedStyle(el, '::placeholder');
        const pen = document.createElement('canvas').getContext('2d')!;
        pen.font = `${hint.fontStyle} ${hint.fontWeight} ${hint.fontSize} ${hint.fontFamily}`;
        return {
          needs: pen.measureText(el.placeholder).width,
          has: el.clientWidth - parseFloat(own.paddingLeft) - parseFloat(own.paddingRight),
        };
      });
      expect(room.has, 'room for the placeholder').toBeGreaterThanOrEqual(room.needs);

      const row = (await form.boundingBox())!;
      const field = (await form.locator('label').boundingBox())!;
      expect(Math.abs(field.width - row.width), 'the field is as wide as its row').toBeLessThanOrEqual(1);
      for (const other of [filters.nth(0), filters.nth(1), ask]) {
        expect((await other.boundingBox())!.y, 'below the field').toBeGreaterThanOrEqual(field.y + field.height);
      }

      // Reading and Tab order: field, filters, button.
      await input.fill('pagination');
      // The browser's own clear button of a search field takes a Tab stop in some engines.
      for (const next of [filters.nth(0), filters.nth(1), ask]) {
        await page.keyboard.press('Tab');
        await expect(next).toBeFocused();
      }
    });
  }
}
