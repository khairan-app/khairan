// Notes written before a planned meeting (#1173), against the fake backend: from « Préparer » to the
// notepad of the meeting being listened to, and a note attached to a coming meeting.
import { expect, test, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main');
const detail = (page: Page) => page.getByRole('region', { name: 'Détail de la réunion' });
const pad = (page: Page) => detail(page).getByRole('textbox', { name: 'Notes de la réunion' });
const event = (page: Page) => main(page).getByRole('list', { name: 'La journée' }).locator('li', { hasText: 'Point d’équipe' });

async function openToday(page: Page) {
  await page.clock.install({ time: new Date('2026-11-26T11:40:00+01:00') });
  await page.goto('/#/today');
  await expect(main(page).getByRole('heading', { name: 'Aujourd’hui', level: 1 })).toBeVisible();
}

test('« Préparer » opens on the notes; they are the first ones once listening starts', async ({ page }) => {
  await openToday(page);
  await event(page).getByRole('button', { name: 'Préparer' }).click();
  await expect(pad(page)).toBeFocused();
  await page.keyboard.type('# Budget');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Demander le devis à Malo');
  await page.clock.runFor(2000);
  // Nothing was said: no time beside the lines, and nothing listens.
  await expect(detail(page).locator('.cm-np-gutter')).toHaveCount(0);
  await expect(page.getByRole('navigation').getByRole('button', { name: 'Démarrer l’écoute' })).toBeVisible();

  // Today says so, and the meeting opens on its notes again.
  await page.goto('/#/today');
  await expect(event(page).locator('.pill', { hasText: 'Notes' })).toBeVisible();
  await event(page).getByRole('link').click();
  await expect(pad(page)).toBeFocused();
  await expect(pad(page)).toContainText('Demander le devis à Malo');

  await page.clock.runFor(2000);
  await detail(page).getByRole('button', { name: 'Démarrer l’écoute' }).click();
  const live = main(page).getByRole('textbox', { name: 'Notes de la réunion' });
  await expect(live).toContainText('Demander le devis à Malo');
  const gutter = main(page).locator('.cm-np-gutter');
  await expect(gutter).toHaveText(['avant', 'avant']);
  await page.clock.runFor(2000);
  await live.click();
  await page.keyboard.press('ControlOrMeta+End');
  await page.keyboard.type('Devis promis vendredi');
  await page.clock.runFor(1000);
  await expect(gutter).toHaveText(['avant', 'avant', /^\d\d:\d\d/]);
  await main(page).getByRole('button', { name: 'Arrêter l’écoute' }).click();
});

test('a line typed between two others stays there', async ({ page }) => {
  await openToday(page);
  await event(page).getByRole('button', { name: 'Préparer' }).click();
  await expect(pad(page)).toBeFocused();
  for (const line of ['Budget', 'Équipe']) {
    await page.keyboard.type(line);
    await page.clock.runFor(1000);
    await page.keyboard.press('Enter');
  }
  await pad(page).getByText('Budget').click();
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Devis');
  await page.clock.runFor(1000);
  await page.goto('/#/today');
  await event(page).getByRole('link').click();
  await expect(pad(page)).toHaveText(/Budget\s*Devis\s*Équipe/);
});

test('a note is attached to a coming meeting from its menu', async ({ page }) => {
  await openToday(page);
  await main(page).getByRole('link', { name: /Idées pour la reprise sur erreur/ }).first().click();
  const note = page.getByRole('region', { name: 'Détail de la note' });
  await note.getByRole('button', { name: 'Actions sur la note' }).click();
  await page.getByRole('menuitem', { name: 'Associer à une réunion prévue…' }).click();
  const dlg = page.getByRole('dialog', { name: 'Associer à une réunion prévue' });
  const options = await dlg.getByLabel('Réunion', { exact: true }).locator('option').allTextContents();
  const target = options.find((o) => o.includes('Point d’équipe'))!;
  await dlg.getByLabel('Réunion', { exact: true }).selectOption({ label: target });
  await dlg.getByRole('button', { name: 'Associer' }).click();
  await page.getByRole('button', { name: 'Voir', exact: true }).click();
  await expect(detail(page).getByRole('heading', { name: 'Point d’équipe' })).toBeVisible();
  await expect(pad(page)).toContainText('Idées pour la reprise sur erreur');
  await expect(pad(page)).not.toContainText('steno:note');
});
