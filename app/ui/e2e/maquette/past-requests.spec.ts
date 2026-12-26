// The past questions to the AI and their answers on « Recherche » (#1298).
import { expect, test, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main.content');
const past = (page: Page) => main(page).getByRole('region', { name: 'Demandes passées' });
const older = (page: Page) => main(page).getByRole('button', { name: 'Afficher les demandes plus anciennes', exact: true });
const EXPORT = 'Qu\'a-t-on décidé sur l\'export Brindille ?';

test('the empty search screen lists the past questions, latest first, with where they were asked', async ({ page }) => {
  await page.goto('/#/search');
  const items = past(page).getByRole('listitem').filter({ has: page.locator('article.req') });
  await expect(items.first()).toBeVisible();
  const times = await items.locator('time').evaluateAll((all) => all.map((t) => t.getAttribute('datetime')!));
  expect(times.length).toBeGreaterThan(1);
  expect(times).toEqual([...times].sort((a, b) => Date.parse(b) - Date.parse(a)));
  // Asked about every meeting: nothing says where, so no link.
  const everywhere = items.filter({ hasText: EXPORT });
  await expect(everywhere.getByRole('link')).toHaveCount(0);
  // Asked in a meeting: a link to it.
  const inMeeting = items.filter({ has: page.getByRole('link', { name: 'Ouvrir la réunion' }) }).first();
  await inMeeting.getByRole('link', { name: 'Ouvrir la réunion' }).click();
  await expect(page).toHaveURL(/#\/meetings\/[^?]+\?tab=requests&request=/);
});

test('an answer opens from the keyboard, with its sources and tools', async ({ page }) => {
  await page.goto('/#/search');
  const item = past(page).getByRole('listitem').filter({ hasText: EXPORT });
  const toggle = item.getByRole('button', { name: /Afficher la réponse/ });
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await expect(item.getByText(/ADR à rédiger/)).toHaveCount(0);
  await toggle.focus();
  await page.keyboard.press('Enter');
  await expect(item.getByText(/ADR à rédiger/)).toBeVisible();
  await expect(item.getByText('Outils', { exact: true })).toBeVisible();
});

test('typing hides the list; a question asked here is in it once the field is empty', async ({ page }) => {
  await page.goto('/#/search');
  await expect(past(page)).toBeVisible();
  const field = main(page).getByRole('searchbox');
  await field.fill('Quelle suite pour la pagination ?');
  await expect(past(page)).toHaveCount(0);
  await main(page).getByRole('button', { name: 'Demander à l’IA' }).click();
  await expect(main(page).getByRole('heading', { name: 'Réponse de l’IA' })).toBeVisible();
  await field.fill('');
  // Still shown above as « Réponse de l’IA »: not a second time in the list.
  const asked = main(page).getByText('Quelle suite pour la pagination ?', { exact: true });
  await expect(past(page)).toBeVisible();
  await expect(asked).toHaveCount(1);
  await main(page).getByRole('button', { name: 'Fermer la réponse', exact: true }).click();
  await expect(past(page).getByText('Quelle suite pour la pagination ?', { exact: true })).toBeVisible();
});

test('the only question, shown as the answer, leaves neither an empty list nor the introduction', async ({ page }) => {
  await page.goto('/#/search');
  // A project with no past question yet.
  await main(page).getByRole('combobox', { name: 'Projet', exact: true }).selectOption('2');
  const none = main(page).getByText('Aucune demande pour ce projet.', { exact: true });
  const intro = main(page).getByText(/^Recherche plein texte/);
  await expect(none).toBeVisible();
  const field = main(page).getByRole('searchbox');
  await field.fill('Quelle suite pour la pagination ?');
  await main(page).getByRole('button', { name: 'Demander à l’IA' }).click();
  await expect(main(page).getByRole('heading', { name: 'Réponse de l’IA' })).toBeVisible();
  await field.fill('');
  // The list takes over once the debounced search has seen the empty field; nothing of it shows
  // to wait for, so give it time to answer.
  await expect(main(page).getByText(/^Essayez «\sDemander à l’IA\s»/)).toHaveCount(0);
  await expect(intro).toHaveCount(0);
  await page.waitForTimeout(300);
  await expect(main(page).locator('article.req')).toHaveCount(1);
  await expect(past(page)).toHaveCount(0);
  await expect(none).toHaveCount(0);
  await expect(intro).toHaveCount(0);
  await main(page).getByRole('button', { name: 'Fermer la réponse', exact: true }).click();
  await expect(past(page).locator('article.req')).toHaveCount(1);
});

test('the project filter keeps the questions of that project', async ({ page }) => {
  await page.goto('/?pastRequests=4#/search');
  await expect(past(page).getByText(EXPORT, { exact: true })).toBeVisible();
  await main(page).getByRole('combobox', { name: 'Projet', exact: true }).selectOption('1');
  await expect(past(page).getByText(EXPORT, { exact: true })).toHaveCount(0);
  // Seeded by `?pastRequests`: every other one was asked from project 1.
  await expect(past(page).getByText('Question de suivi 1', { exact: true })).toBeVisible();
  await expect(past(page).getByText('Question de suivi 2', { exact: true })).toHaveCount(0);
  await past(page).getByRole('link', { name: /^Projet / }).first().click();
  await expect(page).toHaveURL(/#\/projects\/1$/);
});

test('older questions come with a button, one page at a time', async ({ page }) => {
  await page.goto('/?pastRequests=30#/search');
  const cards = past(page).locator('article.req');
  await expect(cards).toHaveCount(20);
  await older(page).click();
  await expect(older(page)).toHaveCount(0);
  expect(await cards.count()).toBeGreaterThan(30);
  const queries = await past(page).locator('article.req .query').allTextContents();
  expect(queries.filter((q) => q.startsWith('Question de suivi'))).toHaveLength(30);
  expect(new Set(queries).size).toBe(queries.length);
});

test('« Tout voir » in the menu bar panel opens the list', async ({ page }) => {
  await page.goto('/#/tray');
  await page.getByRole('button', { name: 'Tout voir', exact: true }).click();
  await expect(page).toHaveURL(/#\/search$/);
  await expect(past(page)).toBeVisible();
});
