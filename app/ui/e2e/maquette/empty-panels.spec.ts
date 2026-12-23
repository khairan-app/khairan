// The panel shown when nothing is selected, on the three list screens (#1266): the same verb, and
// on the notes one the shortcuts that work there, against the fake backend (mock.ts).
import { expect, test, type Page } from '@playwright/test';

const panel = (page: Page) => page.locator('main.content .empty.full');

for (const [route, title] of [
  ['notes', 'Choisissez une note'],
  ['meetings', 'Choisissez une réunion'],
  ['projects', 'Choisissez un projet'],
]) {
  test(`empty panel of ${route}: « ${title} »`, async ({ page }) => {
    await page.goto(`/#/${route}`);
    await expect(panel(page).getByRole('heading', { level: 2 })).toHaveText(title);
  });
}

test('empty notes panel: the shortcuts for a new note and the search, both working there', async ({ page }) => {
  await page.goto('/#/notes');
  await expect(panel(page).locator('p')).toHaveText(/^Utilisez (⌘|Ctrl\+)N pour une nouvelle note, \/ pour chercher\.$/);
  await expect(panel(page).locator('kbd')).toHaveCount(2);

  await page.keyboard.press('/');
  await expect(page.locator('main.content input[data-search]')).toBeFocused();
  await page.keyboard.press('Escape');
  await page.keyboard.press('ControlOrMeta+n');
  await expect(page).toHaveURL(/#\/notes\/new$/);
});

for (const platform of ['linux', 'windows']) {
  test(`empty notes panel on ${platform}: Ctrl+N`, async ({ page }) => {
    await page.goto(`/?platform=${platform}#/notes`);
    await expect(panel(page).locator('kbd').first()).toHaveText('Ctrl+N');
  });
}

test('empty notes panel without the « / » key: only the new note', async ({ page }) => {
  await page.goto('/#/settings?section=profile');
  await page.getByRole('switch', { name: 'Touche « / » pour chercher' }).uncheck();
  await page.getByRole('button', { name: 'Enregistrer', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Enregistrer', exact: true })).toHaveCount(0);
  // In-app navigation: a reload would lose the fake backend's settings.
  await page.evaluate(() => (location.hash = '#/notes'));
  await expect(panel(page).locator('p')).toHaveText(/^Utilisez (⌘|Ctrl\+)N pour une nouvelle note\.$/);
  await expect(panel(page).locator('kbd')).toHaveCount(1);
});
