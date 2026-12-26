// The language a meeting is written in, chosen for that meeting.
import { expect, test } from '@playwright/test';
import { call, openPhone, sheet, shown, startsRecording } from './phone';

type Project = { id: number };
const chosen = async (page: import('@playwright/test').Page) => {
  const { meeting } = await call<{ meeting: { id: string } }>(page, 'live_state');
  return (await call<{ language: string | null }>(page, 'get_meeting_context', { id: meeting.id })).language;
};
const row = (page: import('@playwright/test').Page) => sheet(page).getByRole('button', { name: /^Langue/ });
// The phone's picker: a line per choice, taken as soon as it is touched.
const pick = async (page: import('@playwright/test').Page, name: string) => {
  await row(page).tap();
  await sheet(page).getByRole('radio', { name, exact: true }).tap();
};

test('the language of a meeting is chosen before it starts, for that meeting only', async ({ page }) => {
  await openPhone(page);
  await page.locator('nav .rec').tap();
  await expect(row(page)).toContainText('Français');
  await pick(page, 'Anglais');
  await expect(row(page)).toContainText('Anglais');
  await sheet(page).locator('[data-start]').tap();
  await page.locator('[data-recording]').waitFor();
  expect(await chosen(page)).toBe('en');

  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Enregistrée sur ce téléphone');
  await page.clock.runFor(8000);
  await page.locator('nav .rec').tap();
  await expect(row(page)).toContainText('Français');
});

test('the row starts at the language of the project, and the choice leaves the project as it is', async ({ page }) => {
  await openPhone(page);
  const made = await call<Project>(page, 'create_project', { name: 'Sarcelle' });
  await call(page, 'update_project', { id: made.id, name: 'Sarcelle', context: '', template: null, language: 'en' });
  await page.locator('nav .rec').tap();
  await sheet(page).getByRole('button', { name: /^Projet/ }).tap();
  await sheet(page).getByRole('radio', { name: 'Sarcelle' }).tap();
  await expect(row(page)).toContainText('Anglais');
  await pick(page, 'Français');
  await sheet(page).locator('[data-start]').tap();
  await page.locator('[data-recording]').waitFor();
  expect(await chosen(page)).toBe('fr');
  expect((await call<{ language: string }>(page, 'get_project', { id: made.id })).language).toBe('en');
});

test('a language the phone does not have yet says so before the meeting, and is fetched on a tap only', async ({ page }) => {
  await openPhone(page);
  await page.locator('nav .rec').tap();
  await pick(page, 'Espagnol');
  await expect(sheet(page)).toContainText('Ce téléphone n’a pas encore cette langue. La télécharger demande une connexion.');
  await page.clock.runFor(60_000);
  await sheet(page).getByRole('button', { name: 'Télécharger la langue' }).tap();
  await page.clock.runFor(2000);
  await expect(sheet(page)).not.toContainText('n’a pas encore cette langue');
  await expect(sheet(page).getByRole('button', { name: 'Télécharger la langue' })).toHaveCount(0);
});

test('a language that could not be fetched says so, and can be tried again', async ({ page }) => {
  await openPhone(page, { plays: { download: 'fail' } });
  await page.locator('nav .rec').tap();
  await pick(page, 'Espagnol');
  await sheet(page).getByRole('button', { name: 'Télécharger la langue' }).tap();
  await page.clock.runFor(2000);
  await expect(page.getByText('La langue n’est pas arrivée. Vérifiez la connexion.')).toBeVisible();
  await expect(sheet(page).getByRole('button', { name: 'Télécharger la langue' })).toBeEnabled();
});

test('the language is changed during the meeting, which says what becomes of the text', async ({ page }) => {
  await openPhone(page);
  await startsRecording(page);
  await page.locator('[data-recording] .of').tap();
  await expect(sheet(page)).toContainText('Après un changement, tout le texte est réécrit à la fin de la réunion.');
  await pick(page, 'Anglais');
  await expect(row(page)).toContainText('Anglais');
  expect(await chosen(page)).toBe('en');
});

test('a phone that offers no choice shows no row', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  await page.locator('nav .rec').tap();
  await expect(sheet(page).locator('[data-start]')).toBeEnabled();
  await expect(row(page)).toHaveCount(0);
  await sheet(page).locator('[data-start]').tap();
  await page.locator('[data-recording]').waitFor();
  await page.locator('[data-recording] .of').tap();
  await expect(sheet(page)).toContainText('Confidentielle');
  await expect(row(page)).toHaveCount(0);
});

test('the text of the meeting is marked with the language chosen for it, live and once stopped', async ({ page }) => {
  await openPhone(page);
  await page.locator('nav .rec').tap();
  await pick(page, 'Anglais');
  await sheet(page).locator('[data-start]').tap();
  await page.locator('[data-recording]').waitFor();
  await page.locator('[data-recording]').getByRole('tab', { name: 'En direct' }).tap();
  await page.clock.runFor(30_000);
  await expect(page.locator('[data-recording] .said li p > span').first()).toHaveAttribute('lang', 'en');
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await shown(page).getByRole('button', { name: 'Lire la transcription' }).tap();
  await expect(sheet(page).locator('.said p').first()).toHaveAttribute('lang', 'en');
});
