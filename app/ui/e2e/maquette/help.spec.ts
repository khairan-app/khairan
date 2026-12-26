// Settings → Help (#1326), against the fake backend (mock.ts).
import { expect, test } from '@playwright/test';

for (const viewport of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`help: found by ⌘K, check run on demand, problem form opened (${viewport.width}×${viewport.height})`, async ({ page }) => {
    await page.setViewportSize(viewport);
    // The fake backend opens no link: it logs the address.
    const opened: string[] = [];
    page.on('console', (m) => {
      if (m.text().startsWith('[mock] lien externe ignoré')) opened.push(m.text().split(' : ')[1]);
    });
    await page.goto('/#/today');
    // No key is heard before the page is drawn.
    await page.waitForFunction(() => '__stenoMock' in window);
    await page.keyboard.press('Meta+k');
    await page.getByRole('combobox', { name: 'Rechercher une réunion, une note ou une commande' }).fill('raccourcis clavier');
    await page.getByRole('option', { name: /Réglages › Aide/ }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Aide', exact: true })).toBeVisible();

    // Someone who is stuck needs these two first: at the default size they are there on opening (at the minimum size too).
    const run = page.getByRole('button', { name: 'Vérifier l’installation', exact: true });
    const problem = page.getByRole('button', { name: 'Signaler un problème', exact: true });
    await expect(run).toBeInViewport({ ratio: 1 });
    await expect(problem).toBeInViewport({ ratio: 1 });

    const results = page.locator('[data-check]');
    await expect(results).toHaveCount(0);
    await run.click();
    await expect(page.getByRole('status').filter({ hasText: 'Vérification terminée' })).toHaveText('Vérification terminée : 1 erreur, 1 point à vérifier.');
    await expect(results.filter({ hasText: 'Accessibilité' })).toContainText('Erreur');

    await problem.click();
    await expect
      .poll(() => opened)
      .toEqual([expect.stringMatching(/^https:\/\/github\.com\/khairan-app\/khairan\/issues\/new\?template=bug_report\.yml&version=\d+\.\d+\.\d+&platform=macOS\+%28Apple\+Silicon%29$/)]);

    // Nothing is cut off sideways, and the last button can be reached.
    expect(await page.locator('.sbody').evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  });
}
