// « Marquer ce moment » on the Live screen (#1313), against the fake backend: what is typed next is
// the label of the mark, whether the button was clicked or activated from the keyboard.
import { expect, test, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main');
const pad = (page: Page) => main(page).getByRole('textbox', { name: 'Notes de la réunion' });
const button = (page: Page) => main(page).getByRole('button', { name: 'Marquer ce moment' });
const marks = (page: Page) => main(page).locator('.cm-line.cm-np-mark');

test.beforeEach(async ({ page }) => {
  await page.goto('/#/live');
  await page.getByRole('navigation').getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await expect(pad(page)).toBeVisible();
});

test('click, type, Enter gives one labelled mark and a new line', async ({ page }) => {
  await button(page).click();
  await expect(pad(page)).toBeFocused();
  await page.keyboard.type('Demander le budget');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Relancer Malo');
  await expect(marks(page)).toHaveText(['Demander le budget']);
  await expect(main(page).locator('.cm-line', { hasText: 'Relancer Malo' })).not.toHaveClass(/cm-np-mark/);
});

for (const key of ['Enter', 'Space']) {
  test(`${key} on the button reached with Tab does the same`, async ({ page }) => {
    // Reached with Tab itself: the button keeps the focus ring and the key activates it.
    await button(page).focus();
    await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('Tab');
    await expect(button(page)).toBeFocused();
    await page.keyboard.press(key);
    await expect(pad(page)).toBeFocused();
    await page.keyboard.type('Demander le budget');
    await page.keyboard.press('Enter');
    await expect(marks(page)).toHaveText(['Demander le budget']);
  });
}

test('⌘⇧M goes to the mark from the notepad, not from the question field', async ({ page }) => {
  await pad(page).click();
  await page.keyboard.type('Devis promis vendredi');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ControlOrMeta+Shift+M');
  await expect(marks(page)).toHaveCount(1);
  await page.keyboard.type('Budget');
  await expect(marks(page)).toHaveText(['Budget']);
  await expect(main(page).locator('.cm-line', { hasText: 'Devis promis vendredi' })).toHaveCount(1);

  const question = main(page).getByLabel('Demander à Khairan');
  await question.fill('Qui ');
  await page.keyboard.press('ControlOrMeta+Shift+M');
  await expect(marks(page)).toHaveCount(2);
  await expect(question).toBeFocused();
  await page.keyboard.type('parle ?');
  await expect(question).toHaveValue('Qui parle ?');
});
