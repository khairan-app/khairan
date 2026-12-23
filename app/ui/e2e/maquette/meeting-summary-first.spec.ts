// A meeting with a summary shows it first, with « Mes notes » folded right below (#1252).
import { expect, test, type Page } from '@playwright/test';

const detail = (page: Page) => page.getByRole('region', { name: 'Détail de la réunion' });
const doc = (page: Page) => detail(page).locator('.detail > .doc');
const fold = (page: Page) => detail(page).locator('#notes-title').getByRole('button', { name: /^Mes notes/ });
const editor = (page: Page) => detail(page).getByRole('textbox', { name: 'Notes de la réunion' });

async function open(page: Page, route = '/meetings/daily-cygne') {
  await page.goto(`/#${route}`);
  await expect(detail(page).getByRole('heading', { level: 1, name: 'Daily CYGNE' })).toBeVisible();
}

test.describe('meeting page: the summary comes first', () => {
  test('« En bref » is on screen without scrolling at the tested window size', async ({ page }) => {
    await page.setViewportSize({ width: 1200, height: 780 });
    await open(page);
    const brief = detail(page).getByRole('region', { name: 'En bref' });
    await expect(brief).toContainText('APP-1251 bloqué');
    // What sits above it loads late and pushes it down: wait for it before looking.
    await expect(detail(page).getByText('Contexte, documents et format')).toBeVisible();
    await expect(detail(page).getByRole('button', { name: 'Supprimer l’audio' })).toBeVisible();
    await expect(detail(page).getByRole('button', { name: 'Rattacher toute la série' })).toBeVisible();
    await expect(brief.getByRole('heading', { name: 'En bref' })).toBeInViewport({ ratio: 1 });
    expect(await doc(page).evaluate((el) => el.scrollTop)).toBe(0);
  });

  test('« Mes notes » is folded, and opens with a click, Enter or Space', async ({ page }) => {
    await open(page);
    await expect(detail(page).locator('section h2[id$="-title"]')).toHaveText(['Compte rendu', /Mes notes\s*\d+ notes/, 'Extraits', 'Demandes']);
    await expect(fold(page)).toHaveAttribute('aria-expanded', 'false');
    await expect(editor(page)).toBeHidden();

    await fold(page).click();
    await expect(fold(page)).toHaveAttribute('aria-expanded', 'true');
    await expect(editor(page)).toBeVisible();
    for (const key of ['Enter', 'Space']) {
      await fold(page).press(key);
      await expect(fold(page)).toHaveAttribute('aria-expanded', key === 'Enter' ? 'false' : 'true');
    }
    // Tab goes on to the notes: the document is in the order shown.
    await page.keyboard.press('Tab');
    expect(await detail(page).locator('#notes-body').evaluate((el) => el.contains(document.activeElement))).toBe(true);

    // Not kept from one opening to the next.
    await page.goto('/#/meetings/revue-archi-brindille');
    await expect(detail(page).getByRole('heading', { level: 1, name: /Revue d'architecture/ })).toBeVisible();
    await open(page);
    await expect(fold(page)).toHaveAttribute('aria-expanded', 'false');
  });

  test('a route to the notes opens them and shows them', async ({ page }) => {
    await page.setViewportSize({ width: 860, height: 560 });
    for (const query of ['tab=notes', 'focus=notes']) {
      await page.goto('/#/meetings/revue-archi-brindille');
      await expect(detail(page).getByRole('heading', { level: 1, name: /Revue d'architecture/ })).toBeVisible();
      await open(page, `/meetings/daily-cygne?${query}`);
      await expect(fold(page)).toHaveAttribute('aria-expanded', 'true');
      await expect(editor(page)).toBeVisible();
      await expect(detail(page).locator('#notes-title')).toBeInViewport();
    }
  });
});
