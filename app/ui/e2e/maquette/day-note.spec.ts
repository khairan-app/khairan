// The note of the day on « Aujourd’hui » (#1178), against the fake backend: the field adds lines
// to it, its card shows the last ones once, and the choice beside the field is kept.
import { expect, test, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main');
const field = (page: Page) => main(page).getByRole('textbox', { name: 'Ajouter à la note du jour…' });
const card = (page: Page) => main(page).locator('a[data-day-note]');

async function openToday(page: Page, at = '2026-12-15T09:10:00+01:00') {
  await page.clock.install({ time: new Date(at) });
  await page.goto('/#/today');
  await expect(main(page).getByRole('heading', { name: 'Aujourd’hui', level: 1 })).toBeVisible();
}

async function add(page: Page, text: string) {
  await field(page).fill(text);
  await field(page).press('Enter');
  await expect(card(page)).toContainText(text);
}

test('Enter adds a line and stays; the card shows the last three, and the note shows once', async ({ page }) => {
  await openToday(page);
  await expect(main(page).getByText(/ajoute une ligne, avec l’heure, à la note du mardi 15 décembre\./)).toBeVisible();
  await expect(card(page)).toHaveCount(0);
  for (const text of ['Premier point Hublot', 'Deuxième point', 'Troisième point', 'Quatrième point']) await add(page, text);
  await expect(page).toHaveURL(/#\/today$/);
  await expect(field(page)).toHaveValue('');
  await expect(field(page)).toBeFocused();
  await expect(main(page).getByRole('status').filter({ hasText: 'Ligne ajoutée à la note du jour.' })).toHaveCount(1);
  await expect(card(page)).toContainText('4 lignes');
  await expect(card(page)).not.toContainText('Premier point Hublot');
  await expect(card(page)).toContainText('09:10');
  // Neither among the day's notes nor in « Notes récentes ».
  await expect(main(page).getByRole('list', { name: 'La journée' })).not.toContainText('Mardi 15 décembre 2026');
  await expect(main(page).getByRole('region', { name: 'Notes récentes' })).not.toContainText('Mardi 15 décembre 2026');

  await card(page).click();
  const editor = main(page).getByRole('region', { name: 'Détail de la note' });
  await expect(editor.getByRole('textbox', { name: 'Titre de la note' })).toHaveValue('Mardi 15 décembre 2026');
  await expect(editor.getByRole('textbox', { name: 'Texte de la note' })).toContainText('Premier point Hublot');
});

test('a confidential note of the day shows no text', async ({ page }) => {
  await openToday(page);
  await add(page, 'Budget secret du trimestre');
  await card(page).click();
  const editor = main(page).getByRole('region', { name: 'Détail de la note' });
  await editor.getByRole('switch', { name: 'Confidentielle' }).click();
  await expect(editor.getByRole('switch', { name: 'Confidentielle' })).toBeChecked();
  await page.goto('/#/today');
  await expect(card(page)).toContainText('Confidentielle');
  await expect(page.locator('body')).not.toContainText('Budget secret');
  // A line can still be added: it does not show either.
  await field(page).fill('Encore un chiffre');
  await field(page).press('Enter');
  await expect(main(page).getByRole('status').filter({ hasText: 'Ligne ajoutée' })).toHaveCount(1);
  await expect(main(page)).not.toContainText('Encore un chiffre');
});

test('the keyboard alone: choose, type, send; the choice is kept', async ({ page }) => {
  await openToday(page);
  const day = main(page).getByRole('radio', { name: 'Note du jour' });
  const fresh = main(page).getByRole('radio', { name: 'Nouvelle note' });
  await field(page).focus();
  await page.keyboard.press('Tab');
  await expect(day).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(fresh).toBeFocused();
  await expect(fresh).toBeChecked();
  await expect(main(page).getByText('crée une note séparée et l’ouvre.')).toBeVisible();
  await page.reload();
  await expect(fresh).toBeChecked();
  await fresh.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(day).toBeChecked();
  await page.keyboard.press('Shift+Tab');
  await expect(field(page)).toBeFocused();
  await page.keyboard.type('Sans la souris');
  await page.keyboard.press('Enter');
  await expect(card(page)).toContainText('Sans la souris');
});

test('two lines sent quickly are both there, in order', async ({ page }) => {
  await openToday(page);
  await field(page).fill('Un');
  await field(page).press('Enter');
  await field(page).fill('Deux');
  await field(page).press('Enter');
  await expect(card(page).locator('.line')).toHaveText([/Un/, /Deux/]);
});

test('after midnight the card and the text under the field follow the new day', async ({ page }) => {
  await openToday(page, '2026-12-15T23:59:00+01:00');
  await add(page, 'Juste avant minuit');
  await page.clock.fastForward('02:00');
  await expect(card(page)).toHaveCount(0);
  await expect(main(page).getByText(/à la note du mercredi 16 décembre\./)).toBeVisible();
});
