// Several notes at once (#1242) against the fake backend (mock.ts): ⌘/Ctrl-click toggles a note,
// ⇧-click selects a range, ⌘/Ctrl+A every note shown, Escape clears; a plain click still opens the
// note. « Sélectionner » shows the checkboxes without the keyboard. The notes go to the trash, or
// into a project, in one call.
import { expect, test, type Page } from '@playwright/test';

type Mock = { resetCounts(): void; callCount(cmd: string): number };
const calls = (page: Page, cmd: string) => page.evaluate((c) => (window as unknown as { __stenoMock: Mock }).__stenoMock.callCount(c), cmd);

test('select notes with the keyboard and the mouse, then move them all to the trash in one call', async ({ page }) => {
  await page.goto('/#/notes');
  const main = page.locator('main');
  const list = main.getByRole('region', { name: 'Liste des notes' });
  const row = (name: RegExp) => list.getByRole('link', { name });
  await expect(row(/Atelier du jeudi/)).toBeVisible();
  const bar = list.getByRole('toolbar', { name: 'Actions sur la sélection' });
  await expect(bar).toBeHidden();

  // ⌘/Ctrl-click toggles a note without opening it.
  await row(/Atelier du jeudi/).click({ modifiers: ['ControlOrMeta'] });
  await expect(bar).toContainText('1 note sélectionnée');
  await row(/Idées pour la reprise/).click({ modifiers: ['ControlOrMeta'] });
  await expect(bar).toContainText('2 notes sélectionnées');
  await expect(page).toHaveURL(/#\/notes$/);
  await expect(list.getByRole('checkbox', { name: 'Sélectionner « Atelier du jeudi »' })).toBeChecked();
  await row(/Atelier du jeudi/).click({ modifiers: ['ControlOrMeta'] });
  await expect(bar).toContainText('1 note sélectionnée');

  // A plain click still opens the note, and keeps the selection.
  await row(/Préparer mon point/).click();
  await expect(page).toHaveURL(/#\/notes\/3$/);
  await expect(bar).toContainText('1 note sélectionnée');

  // Escape clears the selection.
  await list.locator('[data-notes-list]').focus();
  await page.keyboard.press('Escape');
  await expect(bar).toBeHidden();

  // ⇧-click: from the note clicked last to this one, both included.
  const links = list.locator('a.mitem:not([data-meeting-row])');
  await expect(links).toHaveCount(4);
  await links.nth(0).click();
  await links.nth(2).click({ modifiers: ['Shift'] });
  await expect(bar).toContainText('3 notes sélectionnées');
  const picks = list.locator('[data-notes-list]').getByRole('checkbox');
  for (const i of [0, 1, 2]) await expect(picks.nth(i)).toBeChecked();
  await expect(picks.nth(3)).not.toBeChecked();

  // ⌘/Ctrl+A in the list: every note shown.
  await list.locator('[data-notes-list]').focus();
  await page.keyboard.press('ControlOrMeta+a');
  await expect(bar).toContainText('4 notes sélectionnées');

  // To the trash, after a confirmation that says how many: one call for all of them.
  await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.resetCounts());
  await bar.getByRole('button', { name: 'Mettre à la corbeille', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Mettre 4 notes à la corbeille ?' });
  await expect(dialog).toContainText('Elles restent 30 jours dans la corbeille');
  await dialog.getByRole('button', { name: 'Mettre 4 notes à la corbeille', exact: true }).click();
  await expect(page.getByText('4 notes déplacées dans la corbeille.', { exact: true })).toBeVisible();
  await expect(links).toHaveCount(0);
  await expect(bar).toBeHidden();
  await expect(page).toHaveURL(/#\/notes$/);
  await expect(list.locator('[data-notes-trash-count]')).toHaveText('4');
  expect(await calls(page, 'delete_memos')).toBe(1);
  expect(await calls(page, 'delete_memo')).toBe(0);
});

test('« Sélectionner » shows the checkboxes, and the notes checked move into a project in one call', async ({ page }) => {
  await page.goto('/#/notes');
  const main = page.locator('main');
  const list = main.getByRole('region', { name: 'Liste des notes' });
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();
  await expect(list.getByRole('checkbox')).toHaveCount(0);

  await list.getByRole('button', { name: 'Sélectionner des notes', exact: true }).click();
  const bar = list.getByRole('toolbar', { name: 'Actions sur la sélection' });
  await expect(bar).toContainText('Aucune note sélectionnée');
  await expect(bar.getByRole('button', { name: 'Déplacer…', exact: true })).toBeDisabled();
  await expect(list.getByRole('checkbox', { name: /^Sélectionner «\s/ })).toHaveCount(4);

  await list.getByRole('checkbox', { name: 'Sélectionner « Atelier du jeudi »' }).check();
  await list.getByRole('checkbox', { name: 'Sélectionner « Idées pour la reprise sur erreur »' }).check();
  await expect(bar).toContainText('2 notes sélectionnées');

  await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.resetCounts());
  await bar.getByRole('button', { name: 'Déplacer…', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Déplacer 2 notes' });
  await dialog.getByRole('combobox', { name: 'Destination' }).selectOption({ label: 'CYGNE' });
  await dialog.getByRole('button', { name: 'Déplacer', exact: true }).click();
  await expect(page.getByText('2 notes déplacées.', { exact: true })).toBeVisible();
  await expect(bar).toBeHidden();
  await expect(list.getByRole('checkbox')).toHaveCount(0);
  for (const name of [/Atelier du jeudi/, /Idées pour la reprise/]) {
    await expect(list.getByRole('link', { name }).locator('.pill.proj')).toHaveText('CYGNE');
  }
  expect(await calls(page, 'move_memos')).toBe(1);
  expect(await calls(page, 'move_memo')).toBe(0);

  // The button again, then Escape: out of selection mode.
  await list.getByRole('button', { name: 'Sélectionner des notes', exact: true }).click();
  await expect(bar).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(bar).toBeHidden();
});

test('right-click: select, then act on every note selected; Escape closes the menu only', async ({ page }) => {
  await page.goto('/#/notes');
  const list = page.locator('main').getByRole('region', { name: 'Liste des notes' });
  const row = (name: RegExp) => list.getByRole('link', { name });
  const bar = list.getByRole('toolbar', { name: 'Actions sur la sélection' });
  const menu = page.locator('[data-context-menu]');
  await row(/Atelier du jeudi/).click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Sélectionner', exact: true }).click();
  await expect(bar).toContainText('1 note sélectionnée');
  await expect(page).toHaveURL(/#\/notes$/);

  await row(/Idées pour la reprise/).click({ modifiers: ['ControlOrMeta'] });
  await row(/Idées pour la reprise/).click({ button: 'right' });
  await expect(menu.getByRole('menuitem', { name: 'Mettre 2 notes à la corbeille', exact: true })).toBeVisible();
  await expect(menu.getByRole('menuitem', { name: 'Renommer…' })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(bar).toContainText('2 notes sélectionnées');

  // A note that is not selected: the menu acts on it alone.
  await row(/Préparer mon point/).click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Supprimer', exact: true }).click();
  await expect(row(/Préparer mon point/)).toBeHidden();
  await expect(row(/Atelier du jeudi/)).toBeVisible();
  await expect(bar).toContainText('2 notes sélectionnées');
});

test('right-click: rename a note without opening it, with the keyboard', async ({ page }) => {
  await page.goto('/#/notes');
  const list = page.locator('main').getByRole('region', { name: 'Liste des notes' });
  await list.getByRole('link', { name: /Atelier du jeudi/ }).click({ button: 'right' });
  // Ouvrir, Sélectionner, Renommer….
  for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Renommer la note' });
  await dialog.getByLabel('Titre de la note').fill('Atelier Nova');
  await dialog.getByRole('button', { name: 'Renommer', exact: true }).click();
  await expect(list.getByRole('link', { name: /Atelier Nova/ })).toBeVisible();
  await expect(page).toHaveURL(/#\/notes$/);
});
