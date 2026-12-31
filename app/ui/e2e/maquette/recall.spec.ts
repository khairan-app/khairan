// The recall before a meeting without a project (#1722), on the fake backend's demo day: the next
// meeting is the calendar event « Point d’équipe », whose only guest met nobody yet. « Daily CYGNE »
// (this morning) and « Revue d’architecture » (yesterday) get the same guest from their own page.
import { expect, test, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main');
/** Within the app: a reload would start the fake backend again. */
async function go(page: Page, hash: string) {
  await page.evaluate((h) => (location.hash = h), hash);
}
async function invite(page: Page, name: string) {
  await main(page).getByRole('textbox', { name: 'Nom du participant' }).fill(name);
  await main(page).getByRole('button', { name: 'Ajouter', exact: true }).click();
  await expect(main(page).getByRole('button', { name: `Retirer ${name}` })).toBeVisible();
}
async function uninvite(page: Page, name: string) {
  const remove = main(page).getByRole('button', { name: `Retirer ${name}` });
  await remove.click();
  await expect(remove).toHaveCount(0);
}

test('a meeting without a project recalls the last one with the same guests', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-11-26T11:40:00+01:00') });
  await page.goto('/#/today');
  const day = main(page).getByRole('list', { name: 'La journée' });
  await expect(day).toContainText('Point d’équipe');
  await expect(day.locator('.recall'), 'nothing to recall, no line').toHaveCount(0);

  // Yesterday's review was with « Marie » and « Sophie Bernard »: with « Marie » alone, as this morning's daily.
  await go(page, '#/meetings/revue-archi-brindille');
  await main(page).getByText('Contexte, documents et format').click();
  await uninvite(page, 'Sophie Bernard');
  await go(page, '#/today');
  await day.getByRole('button', { name: 'Préparer' }).click();
  await uninvite(page, 'Inès Martin');
  await invite(page, 'Marie');

  await go(page, '#/today');
  const line = day.locator('.recall');
  await expect(line).toHaveText(/\d+ actions ouvertes, \d+ décisions? la dernière fois/);
  await line.click();

  const brief = main(page).getByRole('region', { name: 'Brief avant la réunion' });
  await expect(brief).toContainText('Dernière réunion avec les mêmes invités : Daily CYGNE');
  const older = brief.getByRole('listitem').filter({ hasText: 'Rédiger l\'ADR export Brindille' });
  await expect(older).toContainText('Vient de : Revue d\'architecture — export Brindille · Hier');
  const recent = brief.getByRole('listitem').filter({ hasText: 'Ajouter la reprise sur erreur dans ms-booking' });
  await expect(recent).not.toContainText('Vient de');
});
