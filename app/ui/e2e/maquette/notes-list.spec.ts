// The header and the rows of the « Notes » list against the fake backend (mock.ts): one labelled
// « Nouvelle note » (the sidebar's, the header's being an icon, #1265), the import as a button of
// its own, and the notes taken in meetings (#1297).
import { expect, test, type Page } from '@playwright/test';

const notesList = (page: Page) => page.locator('main').getByRole('region', { name: 'Liste des notes' });

test('the header gives « Nouvelle note » as an icon and the import as its own button', async ({ page }) => {
  await page.goto('/#/notes');
  const list = notesList(page);
  const fresh = list.getByRole('link', { name: 'Nouvelle note', exact: true });
  await expect(fresh).toHaveAttribute('title', 'Nouvelle note');
  await expect(fresh).toHaveText('');
  // The sidebar's « + », not the pencil of « Notes »: both read as the same action.
  expect(await fresh.locator('svg').innerHTML()).toBe(await page.locator('a.new-note svg').innerHTML());
  // No « … » here: that menu is the open note's.
  await expect(list.getByRole('button', { name: 'Actions sur les notes' })).toHaveCount(0);
  const importer = list.getByRole('button', { name: 'Importer des notes…', exact: true });
  await expect(importer).toHaveAttribute('title', 'Importer des notes…');
  await importer.click();
  await expect(page.getByRole('dialog', { name: 'Importer des notes' })).toBeVisible();
});
