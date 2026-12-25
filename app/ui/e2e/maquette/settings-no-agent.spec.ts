// Settings › « Agent IA » on a computer with no AI agent (#1424): the explanation of the first launch
// (#1309) at the top of the section, and one line when only the default agent is missing.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

type Mock = { installAgent: (id: string, installed?: boolean) => void };

const main = (page: Page) => page.locator('main.content');
const testAgent = (page: Page) => main(page).getByRole('button', { name: 'Tester l’agent', exact: true });
const redetect = (page: Page) => main(page).getByRole('button', { name: 'Détecter à nouveau', exact: true });
const help = (page: Page) => main(page).getByRole('heading', { level: 3, name: 'Installer un agent', exact: true });
async function install(page: Page, id: string, installed = true) {
  // Right after a page load, the fake backend may not be there yet.
  await page.waitForFunction(() => '__stenoMock' in window);
  await page.evaluate(([i, on]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.installAgent(i as string, on as boolean), [id, installed] as const);
}

async function openNone(page: Page) {
  await page.goto('/?noAgent#/settings?section=agent');
  await expect(help(page)).toBeVisible();
}

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`no agent at ${size.width}×${size.height}: the explanation is above the list, without « continue without AI »`, async ({ page }) => {
    await page.setViewportSize(size);
    await openNone(page);
    await expect(main(page).getByText('Khairan n’a trouvé aucun agent IA sur cet ordinateur.')).toBeInViewport({ ratio: 1 });
    await expect(main(page).getByRole('heading', { level: 3, name: 'Utiliser l’IA locale', exact: true })).toHaveCount(1);
    await expect(main(page).getByRole('link', { name: 'Ouvrir le guide' })).toHaveCount(1);
    await expect(main(page).getByRole('button', { name: 'Continuer sans IA' })).toHaveCount(0);
    await expect(testAgent(page)).toHaveCount(0);
    await expect(redetect(page)).toHaveCount(1);
    const radios = main(page).getByRole('radiogroup', { name: 'Agent par défaut' });
    // The explanation's cards have the edges of the list's card.
    const edges = (selector: string) => main(page).locator(selector).evaluateAll((els) => els.map((el) => [el.getBoundingClientRect().left, el.getBoundingClientRect().right]));
    const [list] = await edges('.card-group:has([role="radiogroup"][aria-label="Agent par défaut"])');
    expect(await edges('.noagent .way')).toEqual([list, list]);
    const top = (await help(page).boundingBox())!.y;
    expect(top).toBeLessThan((await radios.boundingBox())!.y);
    await expect(main(page).getByText(/dans le PATH/)).toHaveCount(0);
    await expect(radios.locator('[data-agent="claude-code"]').getByText('Non installé')).toHaveCount(1);
    expect(await main(page).evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    const { violations } = await new AxeBuilder({ page }).include('main').withRules(['heading-order']).analyze();
    expect(violations).toEqual([]);
  });

  test(`no agent at ${size.width}×${size.height}, in English`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?noAgent#/settings?section=profile');
    await page.getByLabel('Langue').selectOption('en');
    await expect(page.locator('[data-save-status]')).toHaveText('Saved');
    await page.goto('/?noAgent#/settings?section=agent');
    await expect(main(page).getByRole('heading', { level: 3, name: 'Install an agent', exact: true })).toBeVisible();
    await expect(main(page).getByText('Khairan found no AI agent on this computer.')).toBeInViewport({ ratio: 1 });
    await expect(main(page).getByRole('button', { name: 'Test agent' })).toHaveCount(0);
    await expect(main(page).locator('[data-agent="claude-code"]').getByText('Not installed')).toHaveCount(1);
    await expect(main(page).getByText(/in PATH/)).toHaveCount(0);
    expect(await main(page).evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  });
}

test('no agent, with the keyboard: nothing found, then one found by « Détecter à nouveau »', async ({ page }) => {
  await openNone(page);
  await redetect(page).focus();
  await page.keyboard.press('Enter');
  await expect(main(page).getByText('Toujours aucun agent.')).toBeVisible();

  await install(page, 'claude-code');
  await redetect(page).focus();
  await page.keyboard.press('Enter');
  await expect(help(page)).toHaveCount(0);
  await expect(testAgent(page)).toBeVisible();
  await expect(redetect(page)).toBeFocused();
});

test('the default agent is missing while another is installed: one line says so, nothing to test', async ({ page }) => {
  await page.goto('/#/today');
  await install(page, 'claude-code', false);
  await page.goto('/#/settings?section=agent');
  const line = main(page).getByText('Claude Code n’est pas installé sur cet ordinateur. Choisissez un agent installé, ou installez-le puis cliquez sur « Détecter à nouveau ».');
  await expect(line).toBeVisible();
  await expect(help(page)).toHaveCount(0);
  await expect(testAgent(page)).toHaveCount(0);
  await expect(redetect(page)).toBeVisible();

  await main(page).getByRole('radio', { name: /^Codex/ }).check();
  await expect(line).toHaveCount(0);
  await expect(testAgent(page)).toBeVisible();
});

test('no agent: « Utiliser l’IA locale » is followed by the « IA locale » section, one download', async ({ page }) => {
  await openNone(page);
  await main(page).getByRole('button', { name: 'Télécharger et utiliser pour les comptes rendus' }).click();
  // The explanation's progress and the section's: the same download.
  await expect(main(page).getByRole('progressbar', { name: 'Téléchargement de Petit modèle 3B' })).toHaveCount(2);
  await expect(main(page).locator('[data-model="petit-3b"]').getByRole('button', { name: /^Télécharger/ })).toHaveCount(0);
  await expect(main(page).locator('[data-model="petit-3b"] input[type="radio"]')).toBeChecked();
  await expect(main(page).getByText('L’IA locale rédigera vos comptes rendus.')).toBeVisible();
  await expect(main(page).locator('[data-model="petit-3b"]').getByText('Téléchargé', { exact: true })).toBeVisible();
  await expect(page.locator('[data-save-status]')).toHaveText('Enregistré');
});

test('the local AI as default agent: no explanation', async ({ page }) => {
  await openNone(page);
  await main(page).locator('details.others summary').click();
  await main(page).locator('[data-agent="local"] input').check();
  await expect(help(page)).toHaveCount(0);
});

test('a custom command that is filled in: no explanation', async ({ page }) => {
  await openNone(page);
  await main(page).locator('details.others summary').click();
  await main(page).getByRole('radio', { name: /^Commande personnalisée/ }).check();
  await expect(help(page)).toBeVisible();
  await main(page).getByRole('textbox', { name: 'Commande' }).fill('mon-agent --print');
  await expect(help(page)).toHaveCount(0);
});
