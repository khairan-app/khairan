// A new project opens on its overview, and a project with no meeting offers the next steps
// (#1322), against the fake backend (mock.ts).
import { expect, test, type Page } from '@playwright/test';

const detail = (page: Page) => page.getByRole('region', { name: 'Détail du projet' });
const start = (page: Page) => detail(page).locator('[data-project-start]');

async function create(page: Page) {
  await page.goto('/#/projects');
  await page.getByRole('button', { name: 'Nouveau projet' }).first().click();
  await page.getByRole('dialog').getByLabel('Nom du projet').fill('Atlas');
  await page.getByRole('dialog').getByRole('button', { name: 'Créer' }).click();
  await expect(detail(page).getByRole('heading', { level: 1, name: 'Atlas', exact: true })).toBeVisible();
}

const steps = (page: Page) => ({
  listen: start(page).getByRole('button', { name: 'Démarrer l’écoute' }),
  attach: start(page).getByRole('button', { name: 'Rattacher des réunions…' }),
  note: start(page).getByRole('link', { name: 'Nouvelle note' }),
  context: start(page).getByRole('button', { name: 'Préparer le contexte de base' }),
});

test('a new project opens on its overview, with the next steps', async ({ page }) => {
  await create(page);
  await expect(page).toHaveURL(/#\/projects\/3$/);
  await expect(detail(page).getByRole('tab', { name: 'Vue d’ensemble' })).toHaveAttribute('aria-selected', 'true');
  for (const step of Object.values(steps(page))) await expect(step).toBeVisible();
  await expect(start(page).getByText('Cinq questions, facultatives : les comptes rendus du projet s’en servent.')).toBeVisible();
  // One way to add meetings, not two.
  await expect(detail(page).getByRole('button', { name: 'Rattacher des réunions…' })).toHaveCount(1);
});

test('the steps do what the header and the tabs do', async ({ page }) => {
  await create(page);
  await steps(page).context.focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\?tab=context/);
  await expect(detail(page).getByRole('region', { name: 'Questions pour démarrer' }).getByLabel('Objectif', { exact: true })).toBeFocused();

  await detail(page).getByRole('tab', { name: 'Vue d’ensemble' }).click();
  await steps(page).note.click();
  await expect(page).toHaveURL(/#\/notes\/new\?project=3$/);
});

test('listening starts only on a click, in the project', async ({ page }) => {
  await create(page);
  await expect(page.locator('nav#sidebar a.live-card.rec')).toHaveCount(0);
  await steps(page).listen.click();
  await expect(page).toHaveURL(/#\/live$/);
  await expect(page.locator('nav#sidebar a.live-card.rec')).toBeVisible();
});

test('the first meeting of the project takes the place of the steps', async ({ page }) => {
  await create(page);
  await steps(page).attach.click();
  const dialog = page.getByRole('dialog', { name: 'Rattacher des réunions sans projet' });
  await dialog.getByRole('checkbox').first().check();
  await dialog.getByRole('button', { name: 'Rattacher 1 réunion' }).click();
  await expect(start(page)).toHaveCount(0);
  await detail(page).getByRole('tab', { name: /^Réunions/ }).click();
  await expect(detail(page).locator('a.mlink')).toHaveCount(1);
});

test('a project with a note and no meeting no longer offers to write one', async ({ page }) => {
  await create(page);
  await steps(page).note.click();
  await page.getByRole('textbox', { name: 'Titre de la note' }).fill('Cadrage');
  await expect(page).toHaveURL(/#\/notes\/\d+/);
  await page.evaluate(() => (location.hash = '#/projects/3'));
  await detail(page).getByRole('tab', { name: /Notes/ }).click();
  await expect(detail(page).getByRole('heading', { name: 'Notes 1', exact: true })).toBeVisible();
  await detail(page).getByRole('tab', { name: 'Vue d’ensemble' }).click();
  await expect(steps(page).listen).toBeVisible();
  await expect(steps(page).context).toBeVisible();
  await expect(steps(page).note).toHaveCount(0);
});

test('an archived project with no meeting offers nothing', async ({ page }) => {
  await create(page);
  await detail(page).getByRole('button', { name: 'Actions du projet' }).click();
  await page.getByRole('menuitem', { name: 'Archiver' }).click();
  await expect(detail(page).getByText('Archivé', { exact: true })).toBeVisible();
  await expect(start(page)).toContainText('Aucune réunion dans ce projet.');
  await expect(start(page).getByRole('button')).toHaveCount(0);
  await expect(start(page).getByRole('link')).toHaveCount(0);
});

const importTemplate = (page: Page, toml: string) =>
  page.locator('input[type=file][accept=".toml,text/plain"]').setInputFiles({ name: 'atlas.toml', mimeType: 'application/toml', buffer: Buffer.from(toml) });

test('a template that brings a base context opens on it', async ({ page }) => {
  await page.goto('/#/projects');
  await importTemplate(page, 'name = "Atlas"\ncontext = "Refondre l’export de Brindille."\n');
  await expect(page).toHaveURL(/#\/projects\/3\?tab=context/);
  await expect(detail(page).getByLabel('Contexte de base', { exact: true })).toHaveValue('Refondre l’export de Brindille.');
});

test('a template with nothing to read opens on the overview', async ({ page }) => {
  await page.goto('/#/projects');
  await importTemplate(page, 'name = "Atlas"\ncontext = ""\nlanguage = "en"\n');
  await expect(page).toHaveURL(/#\/projects\/3$/);
  await expect(steps(page).context).toBeVisible();
});
