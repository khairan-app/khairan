// Points to raise at a planned meeting (#1098), against the fake backend: the check boxes prepared
// in its notes, counted while listening, listed with their state on the summary, corrected by hand
// and carried over to a coming meeting.
import { expect, test, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main');
const detail = (page: Page) => page.getByRole('region', { name: /Détail de la réunion|Meeting details/ });
const pad = (page: Page) => detail(page).getByRole('textbox', { name: /Notes de la réunion|Meeting notes/ });
const event = (page: Page) => main(page).getByRole('list', { name: 'La journée' }).locator('li', { hasText: 'Point d’équipe' });
const card = (page: Page) => detail(page).getByRole('region', { name: 'Points prévus' });
const row = (page: Page, point: string) => card(page).getByRole('listitem').filter({ hasText: point });
const state = (page: Page, point: string) => card(page).getByRole('combobox', { name: `État du point « ${point} »` });

/** « Préparer » on today's event, with three points typed in its notes. */
async function prepare(page: Page) {
  await page.clock.install({ time: new Date('2026-11-26T11:40:00+01:00') });
  await page.goto('/#/today');
  await event(page).getByRole('button', { name: 'Préparer' }).click();
  await expect(pad(page)).toBeFocused();
  await page.keyboard.type('- [ ] Devis');
  for (const point of ['Livraison', 'Budget']) {
    await page.keyboard.press('Enter');
    await page.keyboard.type(point);
  }
  await page.clock.runFor(2000);
}

/** Listens, ticks « Devis », stops and opens the meeting once its summary is written. */
async function hold(page: Page) {
  await detail(page).getByRole('button', { name: 'Démarrer l’écoute' }).click();
  const live = main(page).getByRole('textbox', { name: 'Notes de la réunion' });
  await expect(live).toContainText('Livraison');
  await expect(main(page).getByText('0 point sur 3 abordé')).toBeVisible();
  await live.getByRole('checkbox').first().click();
  await expect(main(page).getByText('1 point sur 3 abordé')).toBeVisible();
  await page.clock.runFor(2000);
  await main(page).getByRole('button', { name: 'Arrêter l’écoute' }).click();
  // The window shown after a stop.
  await page.getByRole('dialog').getByRole('button', { name: /Fermer|Passer|Rédiger/ }).first().click();
  await page.clock.runFor(700_000);
  await page.goto('/#/meetings');
  await main(page).getByRole('link', { name: /Point d’équipe/ }).first().click();
  await expect(card(page)).toBeVisible();
}

test('points are counted while listening, then listed, corrected and carried over', async ({ page }) => {
  await prepare(page);
  await expect(detail(page).getByText('Une case à cocher (- [ ]) marque un point à aborder.')).toBeVisible();
  await hold(page);

  await expect(state(page, 'Devis')).toHaveValue('covered');
  await expect(row(page, 'Devis').getByRole('button', { name: /Voir la transcription/ })).toBeVisible();
  await expect(state(page, 'Livraison')).toHaveValue('not_covered');
  await expect(state(page, 'Budget')).toHaveValue('unverified');
  // The same next to the point, in the notes.
  await detail(page).getByRole('button', { name: 'Mes notes' }).click();
  await expect(pad(page).locator('.cm-np-point')).toHaveText([/^Abordé/, 'Pas abordé', 'Non vérifié']);

  await state(page, 'Budget').selectOption('covered');
  await expect(pad(page).locator('.cm-np-point').last()).toHaveText('Abordé');

  // The same card on a translation of the summary, which a correction does not put out of date.
  await detail(page).getByRole('button', { name: 'Traduire…' }).click();
  await page.getByRole('menuitem', { name: 'Anglais' }).click();
  await page.clock.runFor(60_000);
  const english = detail(page).getByRole('group', { name: 'Langue du compte rendu' }).getByRole('button', { name: 'Anglais' });
  await english.click();
  await expect(english).toHaveAttribute('aria-pressed', 'true');
  await state(page, 'Budget').selectOption('unverified');
  // Waited for in the notes: the fake backend may apply two quick corrections in either order.
  await expect(pad(page).locator('.cm-np-point').last()).toHaveText('Non vérifié');
  await expect(detail(page).getByText('Traduction d’une version précédente')).toHaveCount(0);
  await state(page, 'Budget').selectOption('covered');
  await expect(pad(page).locator('.cm-np-point').last()).toHaveText('Abordé');

  await card(page).getByRole('button', { name: 'Reporter' }).click();
  await page.getByRole('menuitem', { name: /Revue Nova/ }).click();
  await expect(page.getByText('1 point reporté sur « Revue Nova — v2 »')).toBeVisible();
  await expect(row(page, 'Livraison').getByRole('button', { name: /^Reporté · Revue Nova/ })).toBeVisible();
  await expect(card(page).getByRole('button', { name: 'Reporter' })).toBeHidden();

  await page.getByRole('button', { name: 'Annuler', exact: true }).click();
  await expect(card(page).getByRole('button', { name: /^Reporté ·/ })).toHaveCount(0);

  await card(page).getByRole('button', { name: 'Reporter' }).click();
  await page.getByRole('menuitem', { name: /Revue Nova/ }).click();
  await row(page, 'Livraison').getByRole('button', { name: /^Reporté ·/ }).click();
  await expect(detail(page).getByRole('heading', { name: 'Revue Nova — v2' })).toBeVisible();
  await expect(pad(page)).toContainText('Livraison');
  await expect(pad(page)).not.toContainText('Devis');
});

test('a meeting never listened to carries its points over, by keyboard', async ({ page }) => {
  await prepare(page);
  const button = detail(page).getByRole('button', { name: 'Reporter' });
  await button.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menuitem').first()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByText(/3 points reportés sur/)).toBeVisible();
  await expect(detail(page).getByRole('button', { name: /^Reporté ·/ })).toHaveCount(3);
  // Nothing was listened to.
  await expect(page.getByRole('navigation').getByRole('button', { name: 'Démarrer l’écoute' })).toBeVisible();
});

test('the card is in English and fits a small window', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await prepare(page);
  await hold(page);
  const url = page.url();
  await page.goto('/#/settings?section=profile');
  await page.getByLabel('Langue').selectOption('en');
  await page.goto(url);
  const english = detail(page).getByRole('region', { name: 'Points to raise' });
  await expect(english.getByRole('combobox', { name: 'State of the point “Livraison”' })).toHaveValue('not_covered');
  const reporter = english.getByRole('button', { name: 'Carry over' });
  await expect(reporter).toBeInViewport();
  expect(await english.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  await reporter.click();
  await expect(page.getByRole('menu')).toBeInViewport({ ratio: 0.99 });
});

/** « Préparer » on today's event, with these lines typed in its notes (Enter continues the list). */
async function write(page: Page, lines: string[]) {
  await page.clock.install({ time: new Date('2026-11-26T11:40:00+01:00') });
  await page.goto('/#/today');
  await event(page).getByRole('button', { name: 'Préparer' }).click();
  await expect(pad(page)).toBeFocused();
  for (const [i, line] of lines.entries()) {
    if (i) await page.keyboard.press('Enter');
    await page.keyboard.insertText(line);
  }
  await page.clock.runFor(2000);
}

test('the details of a point are carried over with it', async ({ page }) => {
  // Pasted as one block: typing it would continue the list with a box.
  await write(page, ['- [ ] Devis\n  - rappeler le plafond']);
  await detail(page).getByRole('button', { name: 'Reporter' }).click();
  await page.getByRole('menuitem', { name: /Revue Nova/ }).click();
  await detail(page).getByRole('button', { name: /^Reporté ·/ }).click();
  await expect(detail(page).getByRole('heading', { name: 'Revue Nova — v2' })).toBeVisible();
  await expect(pad(page)).toContainText('rappeler le plafond');
});

/** Listens for a moment, stops and opens the meeting once its summary is written. */
async function listen(page: Page) {
  await detail(page).getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await page.clock.runFor(2000);
  await main(page).getByRole('button', { name: 'Arrêter l’écoute' }).click();
  await page.getByRole('dialog').getByRole('button', { name: /Fermer|Passer|Rédiger/ }).first().click();
  await page.clock.runFor(700_000);
  await page.goto('/#/meetings');
  await main(page).getByRole('link', { name: /Point d’équipe/ }).first().click();
  await expect(card(page)).toBeVisible();
}

test('the card shows the text of a point, not its Markdown', async ({ page }) => {
  await write(page, ['- [ ] Relire [Budget](steno:note/2) en **entier**']);
  await listen(page);
  await expect(card(page).getByRole('listitem').locator('.text')).toHaveText('Relire Budget en entier');
  await expect(state(page, 'Relire Budget en entier')).toBeVisible();
});

test('a refused correction goes back to what is kept', async ({ page }) => {
  await write(page, ['- [ ] Devis']);
  await listen(page);
  const kept = await state(page, 'Devis').inputValue();
  await page.evaluate(() => (window as unknown as { __stenoMock: { fail(c: string): void } }).__stenoMock.fail('set_point_state'));
  const other = kept === 'covered' ? 'not_covered' : 'covered';
  await state(page, 'Devis').selectOption(other);
  await expect(page.getByText('Échec simulé : set_point_state')).toBeVisible();
  await expect(state(page, 'Devis')).toHaveValue(kept);
});

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`at ${size.width}×${size.height}, a refused meeting keeps its name`, async ({ page }) => {
    await page.setViewportSize(size);
    await write(page, ['- [ ] Devis']);
    await page.getByRole('button', { name: 'Réunion confidentielle' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Marquer confidentielle' }).click();
    const reporter = detail(page).getByRole('button', { name: 'Reporter' });
    // Its arrow points down, where the list opens.
    await expect(reporter.locator('svg').last()).toHaveCSS('transform', 'matrix(0, 1, -1, 0, 0, 0)');
    await reporter.click();
    const item = page.getByRole('menuitem', { name: /Revue Nova/ });
    await expect(item).toBeDisabled();
    for (const part of [item.getByText(/^Revue Nova — v2 · /), item.getByText(/Pas confidentielle/)]) {
      await expect(part).toBeVisible();
      expect(await part.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
    }
    const [name, hint] = [await item.getByText(/^Revue Nova — v2 · /).boundingBox(), await item.getByText(/Pas confidentielle/).boundingBox()];
    expect(hint!.y).toBeGreaterThanOrEqual(name!.y + name!.height - 1);
    // The whole list, not cut by the panel it opens in.
    await expect(page.getByRole('menu')).toBeInViewport({ ratio: 0.99 });
  });
}
