// « Enregistrer en Word… » (#1033) against the fake backend (mock.ts, whose file is not a real
// document; the real one is downloaded in the reel scenario).
import { expect, test } from '@playwright/test';

test('a summary is saved as a Word file', async ({ page }) => {
  await page.goto('/#/meetings/daily-cygne');
  const detail = page.getByRole('region', { name: 'Détail de la réunion' });
  await detail.getByRole('button', { name: 'Exporter', exact: true }).click();
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByRole('menuitem', { name: /Enregistrer en Word…/ }).click()]);
  expect(download.suggestedFilename()).toMatch(/daily-cygne\.docx$/);
});
