// macOS: Sténo 1.x's app still installed next to Khairan, offered to the Trash on the home screen.
// The fake backend (mock.ts) simulates it with `?oldApp` (`?oldApp=running`: open, then quit by the
// time it is checked again); a reload is a new run of the app.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

async function openToday(page: Page, query = '?oldApp') {
  await page.goto(`/${query}#/today`);
  await expect(page.locator('main').getByRole('heading', { name: 'Aujourd’hui', level: 1 })).toBeVisible();
}
const notice = (page: Page) => page.locator('main').getByRole('region', { name: 'Sténo est encore installé' });

test('not shown when Sténo 1.x is not installed', async ({ page }) => {
  await openToday(page, '');
  await expect(page.locator('main').getByRole('textbox', { name: 'Ajouter à la note du jour…' })).toBeVisible();
  await expect(notice(page)).toHaveCount(0);
});

test('moves Sténo to the Trash on a click, keeping the data', async ({ page }) => {
  await openToday(page);
  await expect(notice(page)).toContainText('Vos réunions, vos notes et vos réglages sont déjà dans Khairan : rien n’est supprimé');
  await expect(notice(page)).toContainText('/Applications/Steno.app');
  await notice(page).getByRole('button', { name: 'Mettre Sténo à la corbeille', exact: true }).click();
  await expect(page.getByText('Sténo est dans la corbeille : vous pouvez l’y récupérer si besoin.', { exact: true })).toBeVisible();
  await expect(notice(page)).toHaveCount(0);
  await expect(page.locator('main').getByRole('textbox', { name: 'Ajouter à la note du jour…' })).toBeFocused();
});

test('« Plus tard » hides it until the next run', async ({ page }) => {
  await openToday(page);
  await notice(page).getByRole('button', { name: 'Plus tard', exact: true }).click();
  await expect(notice(page)).toHaveCount(0);
  // Another screen and back: still hidden during this run.
  const nav = page.getByRole('navigation', { name: 'Navigation principale' });
  await nav.getByRole('link', { name: 'Réunions', exact: true }).click();
  await expect(page).toHaveURL(/#\/meetings/);
  await nav.getByRole('link', { name: 'Aujourd’hui', exact: true }).click();
  await expect(page.locator('main').getByRole('heading', { name: 'Aujourd’hui', level: 1 })).toBeVisible();
  await expect(page.locator('main').getByRole('list', { name: 'La journée' })).toBeVisible();
  await expect(notice(page)).toHaveCount(0);
  // Next run of the app.
  await page.reload();
  await expect(notice(page)).toBeVisible();
});

test('« Ne plus demander » hides it for good', async ({ page }) => {
  await openToday(page);
  await notice(page).getByRole('button', { name: 'Ne plus demander', exact: true }).click();
  await expect(notice(page)).toHaveCount(0);
  await page.reload();
  await expect(page.locator('main').getByRole('heading', { name: 'Aujourd’hui', level: 1 })).toBeVisible();
  await expect(notice(page)).toHaveCount(0);
});

test('a running Sténo is never moved: quit it first, then check again', async ({ page }) => {
  await openToday(page, '?oldApp=running');
  await expect(notice(page)).toContainText('Sténo est ouvert : quittez-le d’abord');
  await expect(notice(page).getByRole('button', { name: 'Mettre Sténo à la corbeille', exact: true })).toHaveCount(0);
  await notice(page).getByRole('button', { name: 'Vérifier à nouveau', exact: true }).click();
  await notice(page).getByRole('button', { name: 'Mettre Sténo à la corbeille', exact: true }).click();
  await expect(notice(page)).toHaveCount(0);
});

for (const scheme of ['light', 'dark'] as const) {
  test.describe(`${scheme} theme`, () => {
    test.use({ colorScheme: scheme });
    for (const query of ['?oldApp', '?oldApp=running']) {
      test(`${query}: no WCAG A/AA violation in the notice`, async ({ page }) => {
        await page.emulateMedia({ reducedMotion: 'reduce' });
        await openToday(page, query);
        await expect(notice(page)).toBeVisible();
        // The noise texture over the window hides the contrast from axe (see a11y.spec.ts).
        await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
        const { violations } = await new AxeBuilder({ page })
          .include('[data-old-app]')
          .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
          .analyze();
        expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
      });
    }
  });
}
