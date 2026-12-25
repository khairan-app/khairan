// A confidential project says so (#1424): in its header and in its row of « Projets ».
import { expect, test, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main.content');
const header = (page: Page) => main(page).locator('header.dhead');
const row = (page: Page, name: string) => main(page).getByRole('link', { name: new RegExp(`^${name}`) });
const lock = (page: Page, name: string) => row(page, name).getByTitle('Confidentiel', { exact: true });

async function makeConfidential(page: Page) {
  await main(page).getByRole('tab', { name: 'Contexte et réglages', exact: true }).click();
  await main(page).getByRole('checkbox', { name: 'Projet confidentiel' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Rendre confidentiel' }).click();
}

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`confidential project at ${size.width}×${size.height}: header and list say it at once`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/projects/1');
    await expect(header(page).getByRole('heading', { level: 1, name: 'CYGNE', exact: true })).toBeVisible();
    await expect(header(page).getByText('Confidentiel', { exact: true })).toHaveCount(0);
    await expect(lock(page, 'CYGNE')).toHaveCount(0);

    await makeConfidential(page);

    const badge = header(page).getByText('Confidentiel', { exact: true });
    await expect(badge).toBeVisible();
    // First of the line of details, and only text.
    expect(await header(page).locator('.meta > :first-child').innerText()).toBe('Confidentiel');
    await expect(header(page).locator('.meta :is(a, button)')).toHaveCount(0);
    await expect(lock(page, 'CYGNE')).toBeVisible();
    await expect(row(page, 'CYGNE')).toHaveAccessibleName(/^CYGNE\s*Confidentiel/);

    await main(page).getByRole('checkbox', { name: 'Projet confidentiel' }).click();
    await expect(badge).toHaveCount(0);
    await expect(lock(page, 'CYGNE')).toHaveCount(0);
  });
}

test('a long name is shortened, not the lock', async ({ page }) => {
  const name = 'Refonte du moteur de réservation et des créneaux partagés';
  await page.setViewportSize({ width: 860, height: 560 });
  await page.goto('/#/projects');
  await main(page).getByRole('button', { name: 'Nouveau projet' }).first().click();
  await page.getByRole('dialog').getByLabel('Nom du projet').fill(name);
  await page.getByRole('dialog').getByRole('button', { name: 'Créer' }).click();
  await expect(header(page).getByRole('heading', { level: 1, name, exact: true })).toBeVisible();
  await makeConfidential(page);
  await expect(lock(page, name)).toBeInViewport({ ratio: 1 });
  expect((await lock(page, name).boundingBox())!.width).toBeGreaterThanOrEqual(12);
  expect(await row(page, name).locator('.title').evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
});
