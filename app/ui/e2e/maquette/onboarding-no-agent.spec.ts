// First launch on a computer with no AI agent (#1309), at the window's default (1200×780) and
// minimum (860×560) sizes: the « Agent IA » step offers three ways forward, its buttons stay in
// view, and it passes the same accessibility check as the other screens (`a11y.spec.ts`).
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

const forward = (page: Page) => page.getByRole('button', { name: /^(Suivant|Terminer)$/ });

async function openStep(page: Page) {
  await page.goto('/?noAgent#/onboarding');
  await forward(page).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Agent IA' })).toBeFocused();
  await expect(page.getByRole('heading', { level: 2, name: 'Installer un agent' })).toBeVisible();
  // The suggested model arrives with the status of the local AI.
  await expect(page.getByRole('button', { name: 'Télécharger et utiliser pour les comptes rendus' })).toBeVisible();
}

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`first launch without an agent at ${size.width}×${size.height}: three ways forward, buttons in view`, async ({ page }) => {
    await page.setViewportSize(size);
    await openStep(page);
    for (const name of ['Installer un agent', 'Utiliser l’IA locale', 'Continuer sans IA']) {
      await expect(page.getByRole('heading', { level: 2, name, exact: true })).toHaveCount(1);
    }
    await expect(page.getByRole('button', { name: 'Tester l’agent' })).toHaveCount(0);
    for (const name of ['Passer l’assistant', 'Précédent', 'Suivant']) {
      await expect(page.getByRole('button', { name, exact: true })).toBeInViewport({ ratio: 1 });
    }
    // The last way forward scrolls fully above the buttons.
    const last = page.getByRole('button', { name: 'Continuer sans IA', exact: true });
    await last.scrollIntoViewIfNeeded();
    await expect(last).toBeInViewport({ ratio: 1 });
    const row = (await page.locator('main.pane .nav-bar').boundingBox())!;
    const box = (await last.boundingBox())!;
    expect(box.y + box.height).toBeLessThanOrEqual(row.y);
  });
}

test('first launch without an agent: the local model downloads and the assistant ends', async ({ page }) => {
  await openStep(page);
  await page.getByRole('button', { name: 'Télécharger et utiliser pour les comptes rendus' }).click();
  await expect(page.getByRole('progressbar', { name: 'Téléchargement de Petit modèle 3B' })).toBeVisible();
  await expect(page.getByText('L’IA locale rédigera vos comptes rendus.')).toBeVisible();
  await forward(page).click();
  await forward(page).click();
  await expect(page).toHaveURL(/#\/today/);
  await expect(page.getByText('Khairan est prêt.', { exact: true })).toBeVisible();
});

test('first launch without an agent: the end says what summaries still need', async ({ page }) => {
  await openStep(page);
  await forward(page).click();
  await forward(page).click();
  await expect(page.getByText('Pour les comptes rendus, il faut encore un agent IA ou l’IA locale.')).toBeVisible();
  await page.getByRole('button', { name: 'Ouvrir les Réglages', exact: true }).click();
  await expect(page).toHaveURL(/#\/settings\?section=agent/);
});

// An agent that is missing while others are installed says so once: not the core's « not found in
// PATH » too, which the fake backend sends in the language of the settings (#1424).
for (const [locale, next, absent] of [
  ['fr-FR', /^(Suivant|Terminer)$/, 'non installé'],
  ['en-US', /^(Next|Finish)$/, 'not installed'],
] as const) {
  test(`first launch (${locale}): an agent that is missing says it once`, async ({ page }) => {
    await page.goto('/#/settings?section=profile');
    if (locale === 'en-US') {
      await page.getByLabel('Langue').selectOption('en');
      await expect(page.locator('[data-save-status]')).toHaveText('Saved');
    }
    await page.waitForFunction(() => '__stenoMock' in window);
    await page.evaluate(() => (window as unknown as { __stenoMock: { installAgent: (id: string, installed: boolean) => void } }).__stenoMock.installAgent('claude-code', false));
    await page.goto('/#/onboarding');
    await page.getByRole('button', { name: next }).click();
    const row = page.locator('main.pane label.choice').filter({ hasText: 'Claude Code' });
    await expect(row.getByText(absent, { exact: true })).toBeVisible();
    await expect(page.locator('main.pane').getByText(/dans le PATH|in PATH/)).toHaveCount(0);
  });
}

for (const scheme of ['light', 'dark'] as const) {
  test.describe(`accessibility (${scheme} theme)`, () => {
    test.use({ colorScheme: scheme });
    test('first launch without an agent: no WCAG A/AA violation', async ({ page }) => {
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await openStep(page);
      await page.waitForTimeout(400);
      const { violations } = await new AxeBuilder({ page }).include('main').withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
      expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
    });
  });
}
