// Correcting and removing actions and decisions where they are shown (#1290). Daily CYGNE (mock
// data): a decision and several actions.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

const DECISION = 'Le batch de stations (APP-1251) passe en pagination par 500, avec reprise sur erreur.';
const ACTION = 'Ajouter la reprise sur erreur dans ms-booking';
const CORRECTED = 'Ajouter la reprise sur erreur dans ms-stations';

const detail = (page: Page) => page.getByRole('region', { name: 'Détail de la réunion' });
const editor = (page: Page) => page.getByRole('form', { name: /^Corriger/ });
const pencil = (page: Page, text: string) => page.getByRole('button', { name: `Corriger « ${text} »`, exact: true });

async function openReport(page: Page) {
  await page.goto('/#/meetings/daily-cygne?tab=report');
  await expect(detail(page).locator('#report-title')).toBeInViewport();
}

test.describe('corrections', () => {
  test('an action is corrected from the keyboard on the Summary tab, and the focus comes back', async ({ page }) => {
    await openReport(page);
    await pencil(page, ACTION).press('Enter');
    const text = editor(page).getByRole('textbox', { name: 'Action', exact: true });
    await expect(text).toBeFocused();
    await text.fill(CORRECTED);
    await editor(page).getByRole('combobox', { name: 'Responsable' }).fill('Léa');
    await editor(page).getByLabel('Échéance', { exact: true }).fill('2026-12-15');
    await text.press('Enter');
    await expect(editor(page)).toHaveCount(0);
    await expect(pencil(page, CORRECTED)).toBeFocused();
    const row = detail(page).locator('ul.actions li', { hasText: CORRECTED });
    await expect(row).toContainText('Léa');

    // Escape leaves it as it is.
    await pencil(page, CORRECTED).press('Enter');
    await editor(page).getByRole('textbox', { name: 'Action', exact: true }).fill('Autre chose');
    await page.keyboard.press('Escape');
    await expect(pencil(page, CORRECTED)).toBeFocused();
    await expect(detail(page).getByText('Autre chose')).toHaveCount(0);
  });

  test('a removed action comes back with « Annuler la suppression »', async ({ page }) => {
    await openReport(page);
    const rows = detail(page).locator('ul.actions li');
    const before = await rows.count();
    await pencil(page, ACTION).click();
    await editor(page).getByRole('button', { name: 'Supprimer l’action' }).click();
    await expect(rows).toHaveCount(before - 1);
    // The focus goes on to another action's pencil.
    await expect(page.locator('[data-edit^="action-"]:focus')).toHaveCount(1);
    await page.getByRole('button', { name: 'Annuler la suppression' }).click();
    await expect(rows).toHaveCount(before);
    await expect(pencil(page, ACTION)).toBeFocused();
  });

  test('a decision corrected on the Summary tab shows corrected everywhere', async ({ page }) => {
    await openReport(page);
    await pencil(page, DECISION).click();
    await editor(page).getByRole('textbox', { name: 'Décision' }).fill('La pagination passe à 200.');
    await editor(page).getByRole('button', { name: 'Enregistrer' }).click();
    await expect(pencil(page, 'La pagination passe à 200.')).toBeFocused();
    await page.goto('/#/actions');
    await page.getByRole('tab', { name: 'Décisions', exact: true }).click();
    await expect(page.getByText('La pagination passe à 200.', { exact: true })).toBeVisible();
    await expect(page.getByText(DECISION, { exact: true })).toHaveCount(0);
  });

  test('Décisions & actions corrects and removes; the summary editor points to the pencils', async ({ page }) => {
    await page.goto('/#/actions');
    await pencil(page, ACTION).click();
    await editor(page).getByRole('textbox', { name: 'Action', exact: true }).fill(CORRECTED);
    await editor(page).getByRole('button', { name: 'Enregistrer' }).click();
    await expect(page.getByText(CORRECTED, { exact: true })).toBeVisible();
    await openReport(page);
    await detail(page).getByRole('button', { name: 'Modifier', exact: true }).click();
    await expect(detail(page).getByText('Les actions et les décisions se corrigent avec le crayon à côté de chacune')).toBeVisible();
  });

  for (const [width, height] of [[1200, 780], [860, 560]] as const) {
    for (const scheme of ['light', 'dark'] as const) {
      test(`the editor is readable and passes axe (${scheme}, ${width}x${height})`, async ({ page }) => {
        await page.setViewportSize({ width, height });
        await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
        const shots = process.env.SHOTS_DIR;
        const shot = async (name: string) => shots && page.screenshot({ path: `${shots}/${name}-${scheme}-${width}.png` });

        await openReport(page);
        await pencil(page, ACTION).scrollIntoViewIfNeeded();
        await shot('summary');
        await pencil(page, ACTION).click();
        await editor(page).scrollIntoViewIfNeeded();
        await shot('summary-action-editor');
        await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
        const { violations } = await new AxeBuilder({ page }).include('.item-editor').withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
        expect(violations).toEqual([]);

        await page.goto('/#/actions');
        await shot('actions');
        await pencil(page, ACTION).click();
        await shot('actions-editor');
        await editor(page).getByRole('button', { name: 'Supprimer l’action' }).click();
        await expect(page.getByRole('button', { name: 'Annuler la suppression' })).toBeVisible();
        await shot('actions-removed');
      });
    }
  }
});
