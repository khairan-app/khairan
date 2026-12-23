// The user's name (#1319), at the window's default (1200×780) and minimum (860×560) sizes: asked
// in the first-launch assistant, and first in Settings → Profil with « Rôle » and « Équipe ».
import { expect, test, type Page } from '@playwright/test';

const forward = (page: Page) => page.getByRole('button', { name: /^(Suivant|Terminer)$/ });
const name = (page: Page) => page.getByRole('textbox', { name: 'Votre nom', exact: true });

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  const at = `${size.width}×${size.height}`;

  test(`first launch at ${at}: the name is asked, fits above the buttons and is saved`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/onboarding');
    await forward(page).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Agent IA' })).toBeFocused();
    await expect(page.getByRole('radio', { name: /Claude Code/ })).toBeVisible();
    await name(page).scrollIntoViewIfNeeded();
    // The fake backend already has a saved name: it is shown, and can be emptied.
    await expect(name(page)).toHaveValue('Camille');
    await name(page).fill('');
    await expect(name(page)).toBeInViewport({ ratio: 1 });
    const hint = page.getByText('Facultatif. Votre agent IA le reçoit', { exact: false });
    await hint.scrollIntoViewIfNeeded();
    const row = (await page.locator('main.pane .nav-bar').boundingBox())!;
    const box = (await hint.boundingBox())!;
    expect(box.y + box.height).toBeLessThanOrEqual(row.y);
    for (const label of ['Passer l’assistant', 'Précédent', 'Suivant']) {
      await expect(page.getByRole('button', { name: label, exact: true })).toBeInViewport({ ratio: 1 });
    }

    await name(page).fill('Camille Durand');
    await forward(page).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Dépôts lisibles' })).toBeFocused();
    await page.getByRole('button', { name: 'Passer l’assistant', exact: true }).click();
    await expect(page).toHaveURL(/#\/today/);
    await page.evaluate(() => (location.hash = '#/settings?section=profile'));
    await expect(page.getByRole('textbox', { name: 'Nom', exact: true })).toHaveValue('Camille Durand');
  });

  test(`Settings → Profil at ${at}: « Nom », « Rôle » and « Équipe » are in view, before the language`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/settings?section=profile');
    const language = page.getByRole('combobox', { name: 'Langue', exact: true });
    await expect(language).toBeAttached();
    const top = (await language.boundingBox())!.y;
    for (const label of ['Nom', 'Rôle', 'Équipe']) {
      const input = page.getByRole('textbox', { name: label, exact: true });
      await expect(input).toBeInViewport({ ratio: 1 });
      expect((await input.boundingBox())!.y).toBeLessThan(top);
    }
  });
}
