// The translation of a summary (#1028) on the fake backend, at the window's default and minimum
// sizes, by keyboard.
import { expect, test, type Page } from '@playwright/test';
import { measureLayout } from './layout-audit';
import { measureTargets } from './target-audit';

const main = (page: Page) => page.locator('main.content');

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`translation at ${size.width}×${size.height}: asked and read by keyboard, nothing cut`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/meetings/daily-cygne');
    const translate = main(page).getByRole('button', { name: 'Traduire…' });
    await translate.focus();
    await page.keyboard.press('ArrowDown');
    const menu = page.getByRole('menu');
    await expect(menu).toBeInViewport({ ratio: 0.99 });
    await expect(menu.getByRole('menuitem', { name: 'Anglais' })).toBeFocused();
    await page.keyboard.press('Enter');

    const choice = main(page).getByRole('group', { name: 'Langue du compte rendu' });
    const english = choice.getByRole('button', { name: 'Anglais' });
    await english.focus();
    await page.keyboard.press('Enter');
    await expect(english).toHaveAttribute('aria-pressed', 'true');
    await expect(main(page).locator('article.report')).toHaveAttribute('lang', 'en');
    await expect(main(page).locator('article.report')).not.toContainText('<!--');
    await expect(main(page).getByRole('button', { name: 'Supprimer la traduction' })).toBeVisible();
    expect(await main(page).evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
    expect((await measureLayout(page, 'main.content')).defects).toEqual([]);
    expect(await measureTargets(page, 'main.content')).toEqual([]);

    await main(page).getByRole('button', { name: /^Exporter/ }).last().click();
    await expect(page.getByRole('menu')).toBeInViewport({ ratio: 0.99 });
    await expect(page.getByRole('menuitem', { name: /Imprimer ou enregistrer en PDF.*Anglais/ })).toBeVisible();
  });
}

test('a translation being written can be cancelled; a failed one says why', async ({ page }) => {
  await page.goto('/?translationSlow#/meetings/daily-cygne');
  await main(page).getByRole('button', { name: 'Traduire…' }).click();
  await page.getByRole('menuitem', { name: 'Allemand' }).click();
  const status = main(page).getByRole('status').filter({ hasText: 'Traduction en cours : Allemand.' });
  await expect(status).toBeVisible();
  await status.getByRole('button', { name: 'Annuler' }).click();
  await expect(status).toHaveCount(0);

  await page.goto('/?translationError#/meetings/daily-cygne');
  await main(page).getByRole('button', { name: 'Traduire…' }).click();
  await page.getByRole('menuitem', { name: 'Allemand' }).click();
  const alert = main(page).getByRole('alert');
  await expect(alert).toContainText('La traduction a échoué : Allemand.');
  await alert.getByRole('button', { name: 'Réessayer' }).click();
  await expect(alert).toContainText('La traduction a échoué : Allemand.');
  await alert.getByRole('button', { name: 'Fermer' }).click();
  await expect(alert).toHaveCount(0);
});

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`a failed translation at ${size.width}×${size.height}: its buttons are reachable, nothing cut`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?translationError#/meetings/daily-cygne');
    await main(page).getByRole('button', { name: 'Traduire…' }).click();
    await page.getByRole('menuitem', { name: 'Allemand' }).click();
    await expect(main(page).getByRole('alert').getByRole('button', { name: 'Fermer' })).toBeVisible();
    expect((await measureLayout(page, 'main.content')).defects).toEqual([]);
    expect(await measureTargets(page, 'main.content')).toEqual([]);
  });
}
