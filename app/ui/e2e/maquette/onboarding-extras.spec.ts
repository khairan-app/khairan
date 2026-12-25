// First launch in three steps (#1318), at the window's default (1200×780) and minimum (860×560)
// sizes: what only speaks to developers is one optional page behind the last step.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Locator, type Page } from '@playwright/test';

const ENTRY = 'Relier Khairan à votre code et à vos outils';
const button = (page: Page, name: string) => page.locator('main.pane').getByRole('button', { name, exact: true });
const heading = (page: Page, name: string) => page.getByRole('heading', { level: 1, name, exact: true });
const rail = (page: Page) => page.locator('.rail .steps li');

async function toLastStep(page: Page) {
  await page.goto('/#/onboarding');
  await button(page, 'Suivant').click();
  await expect(heading(page, 'Agent IA')).toBeFocused();
  await button(page, 'Suivant').click();
  await expect(heading(page, 'Mot d’appel')).toBeFocused();
}

/** Tab until `target` has the focus, as a keyboard user does, then presses it. */
async function pressByKeyboard(page: Page, target: Locator) {
  await expect(target).toBeEnabled();
  for (let i = 0; i < 60; i++) {
    if (await target.evaluate((el) => el === document.activeElement)) break;
    await page.keyboard.press('Tab');
  }
  await expect(target).toBeFocused();
  await page.keyboard.press('Enter');
}

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  const at = `${size.width}×${size.height}`;

  test(`first launch at ${at}: three steps, then « Terminer »`, async ({ page }) => {
    await page.setViewportSize(size);
    await toLastStep(page);
    await expect(page.getByText('Étape 3 sur 3', { exact: true })).toBeVisible();
    await expect(rail(page)).toHaveCount(4);
    await expect(rail(page).last()).toContainText('Facultatif');
    await expect(button(page, 'Terminer')).toHaveClass(/primary/);
    // The wake word's check comes a moment after the step, and pushes the block down.
    await expect(page.locator('#ob-wake-checks p')).toBeVisible();
    // The optional block scrolls fully above the buttons.
    const entry = button(page, ENTRY);
    await entry.scrollIntoViewIfNeeded();
    await expect(entry).toBeInViewport({ ratio: 1 });
    const bar = (await page.locator('main.pane .nav-bar').boundingBox())!;
    const box = (await entry.boundingBox())!;
    expect(box.y + box.height).toBeLessThanOrEqual(bar.y);
    await button(page, 'Terminer').click();
    await expect(page).toHaveURL(/#\/today/);
    await expect(page.getByText('Khairan est prêt.', { exact: true })).toBeVisible();
  });

  test(`first launch at ${at}: the entry opened, a folder added, back and forth, then « Terminer »`, async ({ page }) => {
    await page.setViewportSize(size);
    await toLastStep(page);
    await button(page, ENTRY).click();
    await expect(heading(page, ENTRY)).toBeFocused();
    for (const name of ['Dépôts lisibles', 'Connecteurs', 'Vérification avec le code et les outils']) {
      await expect(page.getByRole('heading', { level: 2, name, exact: true })).toHaveCount(1);
    }
    for (const name of ['Passer l’assistant', 'Précédent', 'Terminer']) await expect(button(page, name)).toBeInViewport({ ratio: 1 });
    const folders = page.locator('main.pane .repos').first().locator('li');
    const before = await folders.count();
    await button(page, 'Ajouter un dossier…').click();
    await expect(folders).toHaveCount(before + 1);
    await button(page, 'Précédent').click();
    await expect(heading(page, 'Mot d’appel')).toBeFocused();
    await button(page, ENTRY).click();
    await expect(folders).toHaveCount(before + 1);
    await button(page, 'Terminer').click();
    await expect(page).toHaveURL(/#\/today/);
  });
}

test('first launch with the keyboard only: the entry opens and the assistant ends', async ({ page }) => {
  await page.goto('/#/onboarding');
  await pressByKeyboard(page, button(page, 'Suivant'));
  await expect(heading(page, 'Agent IA')).toBeFocused();
  await pressByKeyboard(page, button(page, 'Suivant'));
  await expect(heading(page, 'Mot d’appel')).toBeFocused();
  await pressByKeyboard(page, button(page, ENTRY));
  await expect(heading(page, ENTRY)).toBeFocused();
  await pressByKeyboard(page, button(page, 'Ajouter un dossier…'));
  await pressByKeyboard(page, button(page, 'Terminer'));
  await expect(page).toHaveURL(/#\/today/);
});

test('first launch without an agent: no optional entry', async ({ page }) => {
  await page.goto('/?noAgent#/onboarding');
  await button(page, 'Suivant').click();
  await button(page, 'Continuer sans IA').click();
  await expect(heading(page, 'Mot d’appel')).toBeFocused();
  await expect(rail(page)).toHaveCount(3);
  await expect(button(page, ENTRY)).toHaveCount(0);
  await expect(button(page, 'Terminer')).toBeVisible();
});

for (const scheme of ['light', 'dark'] as const) {
  test.describe(`accessibility (${scheme} theme)`, () => {
    test.use({ colorScheme: scheme });
    test('first launch, last step and optional page: no WCAG A/AA violation', async ({ page }) => {
      await page.emulateMedia({ reducedMotion: 'reduce' });
      const check = async () => {
        await page.waitForTimeout(400);
        const { violations } = await new AxeBuilder({ page }).include('.ob').withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
        expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
      };
      await toLastStep(page);
      await check();
      await button(page, ENTRY).click();
      await expect(page.getByText('atlassian')).toBeVisible();
      await check();
    });
  });
}
