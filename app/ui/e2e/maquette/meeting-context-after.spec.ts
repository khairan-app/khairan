// What is about the making of the summary comes after it (#1252): a change of context made down
// there must still be seen to make the summary out of date.
import { expect, test, type Page } from '@playwright/test';

const detail = (page: Page) => page.getByRole('region', { name: 'Détail de la réunion' });
const box = (page: Page) => detail(page).locator('details.ctxbox');
const redo = (page: Page) => box(page).getByText('Régénérez le compte rendu pour tenir compte de ces changements');

for (const [width, height] of [[1200, 780], [860, 560]] as const) {
  test.describe(`meeting page at ${width}×${height}: the context after the summary (#1252)`, () => {
    test.use({ viewport: { width, height } });

    test.beforeEach(async ({ page }) => {
      await page.goto('/#/meetings/daily-cygne');
      await expect(detail(page).getByRole('region', { name: 'En bref' })).toBeVisible();
      await box(page).locator('summary').click();
    });

    test('a change of context says in sight that the summary no longer matches', async ({ page }) => {
      const text = box(page).getByRole('textbox', { name: /^Contexte/ });
      // Typed with the field at the bottom of the screen; saved after a pause, the focus kept.
      await text.evaluate((el) => el.scrollIntoView({ block: 'end' }));
      await text.fill('Bascule prévue le 12 mars.');
      await expect(redo(page)).toBeInViewport({ ratio: 1 });
      await expect(box(page).getByRole('button', { name: 'Régénérer' })).toBeInViewport({ ratio: 1 });
      // Nor does the line cover the field being typed in.
      await expect.poll(async () => {
        const field = (await text.boundingBox())!;
        const line = (await box(page).locator('.redo').boundingBox())!;
        return Math.round(field.y + field.height - line.y);
      }).toBeLessThanOrEqual(0);
    });
  });
}
