// The « Réunion terminée » dialog: its three buttons stay on one row (#1261), in both languages.
import { expect, test } from '@playwright/test';

for (const lang of [
  { locale: 'fr-FR', dialog: 'Réunion terminée', start: 'Démarrer l’écoute', stop: 'Arrêter l’écoute', buttons: ['Reprendre l’écoute', 'Plus tard', 'Rédiger maintenant'] },
  { locale: 'en-US', dialog: 'Meeting ended', start: 'Start listening', stop: 'Stop listening', buttons: ['Resume listening', 'Later', 'Write now'] },
]) {
  test.describe(lang.locale, () => {
    for (const viewport of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
      test(`${viewport.width}×${viewport.height}: one row of buttons, the main one last and on the right`, async ({ page }) => {
        await page.setViewportSize(viewport);
        if (lang.locale === 'en-US') {
          await page.goto('/#/settings?section=profile');
          await page.getByLabel('Langue').selectOption('en');
          await expect(page.locator('html')).toHaveAttribute('lang', 'en');
          await page.getByRole('link', { name: 'Live', exact: true }).click();
        } else await page.goto('/#/live');
        await page.locator('main.content').getByRole('button', { name: lang.start }).click();
        await page.locator('main.content').getByRole('button', { name: lang.stop }).click();
        const dialog = page.getByRole('dialog', { name: lang.dialog });
        // Measured once the opening animation is over: the dialog grows while it runs.
        await dialog.evaluate((d) => Promise.all(d.getAnimations().map((a) => a.finished)));
        const boxes = [];
        for (const name of lang.buttons) boxes.push((await dialog.getByRole('button', { name, exact: true }).boundingBox())!);
        expect(new Set(boxes.map((b) => Math.round(b.y))).size).toBe(1);
        expect(boxes[0].x).toBeLessThan(boxes[1].x);
        expect(boxes[1].x).toBeLessThan(boxes[2].x);
        const title = (await dialog.getByRole('heading', { name: lang.dialog }).boundingBox())!;
        expect(Math.abs(boxes[2].x + boxes[2].width - (title.x + title.width))).toBeLessThan(2);
      });
    }
  });
}
