import { expect, test } from '@playwright/test';
import { call, openPhone, sheet, shown } from './phone';

test('the appearance, the colours and the language are kept', async ({ page }) => {
  await openPhone(page);
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await shown(page).getByRole('button', { name: /Apparence/ }).tap();
  await sheet(page).getByRole('radio', { name: 'Sombre' }).tap();
  await expect(shown(page).getByRole('button', { name: /Apparence/ })).toContainText('Sombre');
  await shown(page).getByRole('button', { name: /Couleurs/ }).tap();
  await shown(page).getByRole('radio', { name: 'Lagon' }).tap();
  await expect(shown(page).getByRole('radio', { name: 'Lagon' })).toHaveAttribute('aria-checked', 'true');
  await shown(page).getByRole('button', { name: 'Retour : Réglages' }).tap();
  await shown(page).getByRole('button', { name: /Langue/ }).tap();
  await sheet(page).getByRole('radio', { name: 'English' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Settings' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  const { profile } = await call<{ profile: Record<string, unknown> }>(page, 'get_settings');
  expect(profile).toMatchObject({ theme: 'dark', language: 'en' });
});

test('the calendar is asked for on a tap only', async ({ page }) => {
  await openPhone(page);
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  const row = shown(page).getByRole('button', { name: /Agenda de ce téléphone/ });
  await expect(row).toContainText('Masqué');
  await row.tap();
  await expect(row).toContainText('Visible');
});

test('what a phone does not do yet says so', async ({ page }) => {
  await openPhone(page);
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  for (const name of [/Synchronisation/, /^Micro/, /^Transcription/]) {
    await shown(page).getByRole('button', { name }).tap();
    await sheet(page).getByRole('button', { name: 'Compris' }).tap();
    await expect(page.getByRole('dialog')).toHaveCount(0);
  }
});

test('the language of the phone, changed while the app is open, is followed at once', async ({ page }) => {
  await openPhone(page, { lang: 'auto' });
  // The settings just saved are applied: what follows can only come from the event.
  await expect.poll(() => page.evaluate(() => localStorage.getItem('steno.language'))).toBe('auto');
  await expect(page.getByRole('navigation')).toContainText('Réunions');
  await page.evaluate(() => {
    Object.defineProperty(navigator, 'languages', { value: ['en-GB'], configurable: true });
    window.dispatchEvent(new Event('languagechange'));
  });
  await expect(page.getByRole('navigation')).toContainText('Meetings');
});
