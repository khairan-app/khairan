// Right-click on the rows of the lists, against the fake backend (mock.ts): act on a meeting, a
// project or a recent item without opening it, and on every row checked.
import { expect, test } from '@playwright/test';

test('meetings: rename from the list, seen in the row and in the meeting’s open page', async ({ page }) => {
  await page.goto('/#/meetings');
  const list = page.getByRole('region', { name: 'Liste des réunions' });
  const menu = page.locator('[data-context-menu]');
  await list.getByRole('link', { name: /Huddle #equipe-flotte/ }).click();
  const detail = page.getByRole('region', { name: 'Détail de la réunion' });
  await expect(detail.getByRole('heading', { level: 1 })).toHaveText('Huddle #equipe-flotte');

  await list.getByRole('link', { name: /Huddle #equipe-flotte/ }).click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Renommer…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Renommer la réunion' });
  await dialog.getByRole('textbox').fill('Point flotte Nova');
  await dialog.getByRole('button', { name: 'Enregistrer' }).click();
  await expect(list.getByRole('link', { name: /Point flotte Nova/ })).toBeVisible();
  await expect(detail.getByRole('heading', { level: 1 })).toHaveText('Point flotte Nova');
});

test('meetings: the menu of a checked row acts on every row checked', async ({ page }) => {
  await page.goto('/#/meetings');
  const list = page.getByRole('region', { name: 'Liste des réunions' });
  const menu = page.locator('[data-context-menu]');
  const huddle = list.getByRole('link', { name: /Huddle #equipe-flotte/ });
  const incident = list.getByRole('link', { name: /Point incident ms-pricing/ });
  await huddle.click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Sélectionner', exact: true }).click();
  await list.getByRole('checkbox', { name: 'Sélectionner « Point incident ms-pricing »', exact: true }).check();
  await expect(page).toHaveURL(/#\/meetings$/);

  await incident.click({ button: 'right' });
  await expect(menu.getByRole('menu')).toHaveAttribute('aria-label', '2 réunions sélectionnées');
  await expect(menu.getByRole('menuitem', { name: 'Supprimer 2 réunions…', exact: true })).toBeVisible();
  await menu.getByRole('menuitem', { name: 'Changer de projet…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Changer le projet de 2 réunions' });
  const select = dialog.getByLabel('Projet', { exact: true });
  const name = (await select.locator('option:not([disabled]):not([value=""])').first().textContent())!.trim();
  await select.selectOption({ label: name });
  await dialog.getByRole('button', { name: 'Changer de projet' }).click();
  await expect(huddle.locator('.pill.proj')).toContainText(name);
  await expect(incident.locator('.pill.proj')).toContainText(name);
});

test('meetings: with checked meetings of different projects, Enter takes none out of its project', async ({ page }) => {
  await page.goto('/#/meetings');
  const list = page.getByRole('region', { name: 'Liste des réunions' });
  const menu = page.locator('[data-context-menu]');
  const huddle = list.getByRole('link', { name: /Huddle #equipe-flotte/ });
  const incident = list.getByRole('link', { name: /Point incident ms-pricing/ });
  // Two different projects first, whatever the sample data says.
  const names: string[] = [];
  for (const [i, row] of [huddle, incident].entries()) {
    await row.click({ button: 'right' });
    await menu.getByRole('menuitem', { name: 'Changer de projet…' }).click();
    const dialog = page.getByRole('dialog', { name: 'Changer le projet de 1 réunion' });
    const select = dialog.getByLabel('Projet', { exact: true });
    names.push((await select.locator('option:not([value=""])').nth(i).textContent())!.trim());
    await select.selectOption({ label: names[i] });
    await dialog.getByRole('button', { name: 'Changer de projet' }).click();
    await expect(row.locator('.pill.proj')).toContainText(names[i]);
  }
  await list.getByRole('checkbox', { name: 'Sélectionner « Huddle #equipe-flotte »', exact: true }).check();
  await list.getByRole('checkbox', { name: 'Sélectionner « Point incident ms-pricing »', exact: true }).check();
  await incident.click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Changer de projet…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Changer le projet de 2 réunions' });
  await expect(dialog.getByLabel('Projet', { exact: true }).locator('option:checked')).toHaveText('Projets différents');
  await dialog.getByRole('button', { name: 'Changer de projet' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(huddle.locator('.pill.proj')).toContainText(names[0]);
  await expect(incident.locator('.pill.proj')).toContainText(names[1]);
});

test('meetings: tag one meeting, and delete it after a confirmation', async ({ page }) => {
  await page.goto('/#/meetings');
  const list = page.getByRole('region', { name: 'Liste des réunions' });
  const menu = page.locator('[data-context-menu]');
  const huddle = list.getByRole('link', { name: /Huddle #equipe-flotte/ });
  await huddle.click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Étiquettes…' }).click();
  const tags = page.getByRole('dialog', { name: 'Étiquettes de 1 réunion' });
  await tags.getByRole('combobox').or(tags.getByRole('textbox')).first().fill('atelier');
  await page.keyboard.press('Enter');
  await tags.getByRole('button', { name: 'Fermer' }).click();
  await expect(huddle.locator('.pill.tag', { hasText: 'atelier' })).toBeVisible();

  await huddle.click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Supprimer…' }).click();
  await page.getByRole('dialog', { name: 'Supprimer cette réunion ?' }).getByRole('button', { name: 'Supprimer', exact: true }).click();
  await expect(huddle).toHaveCount(0);
});

test('the menu stays whole in the smallest window', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await page.goto('/#/meetings');
  const rows = page.getByRole('region', { name: 'Liste des réunions' }).locator('.mrow a.mitem');
  await expect(rows.first()).toBeVisible();
  const row = rows.nth(2);
  await row.scrollIntoViewIfNeeded();
  await row.click({ button: 'right' });
  const box = (await page.locator('[data-context-menu]').boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(8);
  expect(box.y).toBeGreaterThanOrEqual(8);
  expect(box.x + box.width).toBeLessThanOrEqual(852);
  expect(box.y + box.height).toBeLessThanOrEqual(552);
});

test('projects: renaming from the list keeps the base context being typed', async ({ page }) => {
  await page.goto('/#/projects/1?tab=context');
  const list = page.getByRole('region', { name: 'Liste des projets' });
  const field = page.getByRole('region', { name: 'Détail du projet' }).getByLabel('Contexte de base', { exact: true });
  await field.fill('Bascule Nova le 12 mars.');
  await list.getByRole('link', { name: /CYGNE/ }).click({ button: 'right' });
  await page.locator('[data-context-menu]').getByRole('menuitem', { name: 'Renommer…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Renommer le projet' });
  await dialog.getByRole('textbox').fill('Phare');
  await dialog.getByRole('button', { name: 'Enregistrer' }).click();
  await expect(list.getByRole('link', { name: /Phare/ })).toBeVisible();
  await expect(field).toHaveValue('Bascule Nova le 12 mars.');
  // Both were saved: another screen, then back.
  await page.goto('/#/meetings');
  await page.goto('/#/projects/1?tab=context');
  await expect(field).toHaveValue('Bascule Nova le 12 mars.');
  await expect(list.getByRole('link', { name: /Phare/ })).toBeVisible();
});

test('projects: deleting one that is not checked leaves the others checked', async ({ page }) => {
  await page.goto('/#/projects');
  const list = page.getByRole('region', { name: 'Liste des projets' });
  const menu = page.locator('[data-context-menu]');
  for (const name of ['Atelier Nova', 'Atelier Phare']) {
    await list.getByRole('button', { name: 'Nouveau projet' }).click();
    const dialog = page.getByRole('dialog', { name: 'Nouveau projet' });
    await dialog.getByRole('textbox').fill(name);
    await dialog.getByRole('button', { name: 'Créer', exact: true }).click();
    await expect(list.getByRole('link', { name: new RegExp(name) })).toBeVisible();
  }
  await list.getByRole('link', { name: /CYGNE/ }).click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Sélectionner', exact: true }).click();
  await list.getByRole('checkbox', { name: 'Sélectionner « Atelier Nova »', exact: true }).check();
  const bar = list.getByRole('toolbar', { name: 'Actions sur la sélection' });
  await expect(bar).toContainText('2 projets sélectionnés');

  await list.getByRole('link', { name: /Atelier Phare/ }).click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Supprimer…' }).click();
  await page.getByRole('dialog', { name: 'Supprimer 1 projet ?' }).getByRole('button', { name: 'Supprimer 1 projet' }).click();
  await expect(list.getByRole('link', { name: /Atelier Phare/ })).toHaveCount(0);
  await expect(bar).toContainText('2 projets sélectionnés');
});

test.describe('« Récents »', () => {
  const kind = (page: import('@playwright/test').Page, name: 'Réunion' | 'Note') =>
    page.getByRole('list', { name: 'Récents' }).getByRole('listitem').filter({ has: page.getByRole('img', { name, exact: true }) }).first().getByRole('link');

  test('right-click acts on a recent meeting or note, without opening it', async ({ page }) => {
    await page.goto('/#/today');
    const menu = page.locator('[data-context-menu]');
    await kind(page, 'Réunion').click({ button: 'right' });
    await expect(menu.getByRole('menuitem', { name: 'Sélectionner' })).toHaveCount(0);
    await menu.getByRole('menuitem', { name: 'Renommer…' }).click();
    const dialog = page.getByRole('dialog', { name: 'Renommer la réunion' });
    await dialog.getByRole('textbox').fill('Point Phare');
    await dialog.getByRole('button', { name: 'Enregistrer' }).click();
    await expect(page.getByRole('list', { name: 'Récents' }).getByRole('link', { name: /Point Phare/ })).toBeVisible();

    await kind(page, 'Note').click({ button: 'right' });
    await menu.getByRole('menuitem', { name: 'Supprimer', exact: true }).click();
    await expect(page.getByText('Note déplacée dans la corbeille.', { exact: true })).toBeVisible();
    await expect(page).toHaveURL(/#\/today$/);
  });

  test('in a narrow window, the sidebar stays open under the menu, and the tags window opens', async ({ page }) => {
    await page.setViewportSize({ width: 700, height: 700 });
    await page.goto('/#/today');
    await page.getByRole('button', { name: 'Afficher la barre latérale' }).click();
    await kind(page, 'Réunion').click({ button: 'right' });
    await expect(page.getByRole('list', { name: 'Récents' })).toBeVisible();
    await page.locator('[data-context-menu]').getByRole('menuitem', { name: 'Étiquettes…' }).click();
    await expect(page.getByRole('dialog', { name: 'Étiquettes de 1 réunion' })).toBeVisible();
  });
});
