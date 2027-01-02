// « Toujours d'actualité ? » (#1664): an undated action nobody spoke of for a month is asked about,
// apart from the others. Made-up action of the fake backend (mock-data.ts).
import { expect, test } from '@playwright/test';
import { measureLayout } from './layout-audit';
import { measureTargets } from './target-audit';

const TEXT = "Vérifier le quota de l'API des stations avec l'équipe plateforme";

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`an old undated action is asked about, and can be kept, at ${size.width}×${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.clock.install({ time: new Date('2026-11-26T10:00:00+01:00') });
    await page.goto('/#/actions');
    const group = page.getByRole('region', { name: 'Toujours d’actualité ?' });
    await expect(page.getByText(TEXT)).toBeVisible();
    await expect(group).toHaveCount(0);

    // The same data, forty days later.
    await page.clock.setSystemTime(new Date('2027-01-05T10:00:00+01:00'));
    await page.evaluate(() => { location.hash = '#/settings'; });
    await expect(page.getByText(TEXT)).toHaveCount(0);
    await page.evaluate(() => { location.hash = '#/actions'; });
    await expect(group).toContainText(TEXT);
    for (const name of ['Garder', 'Donner une date à', 'Abandonner']) {
      await expect(group.getByRole('button', { name: `${name} « ${TEXT} »` })).toBeVisible();
    }
    // The transition between two pages covers the screen for a moment.
    await expect.poll(async () => (await measureLayout(page, 'main.content')).defects).toEqual([]);
    expect(await measureTargets(page, 'main.content')).toEqual([]);

    await group.getByRole('button', { name: `Garder « ${TEXT} »` }).click();
    await expect(group).toHaveCount(0);
    await expect(page.getByText(TEXT)).toBeVisible();
  });
}
