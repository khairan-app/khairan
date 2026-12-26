import { expect, test } from '@playwright/test';
import { call, openPhone, setWatch, sheet, shown } from './phone';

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

test('the reminder before a meeting is off until it is asked for, and the system may refuse it', async ({ page }) => {
  for (const [notifications, kept] of [['granted', 'true'], ['denied', 'false']]) {
    await openPhone(page, { plays: { notifications } });
    await shown(page).getByRole('button', { name: 'Réglages' }).tap();
    const row = shown(page).getByRole('switch', { name: /Rappel avant une réunion/ });
    await expect(row).toHaveAttribute('aria-checked', 'false');
    await row.tap();
    if (kept === 'false') await expect(page.getByText('Khairan ne peut pas envoyer de notification.')).toBeVisible();
    await expect(row).toHaveAttribute('aria-checked', kept);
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

test('a watch: what it shows and its microphone, as the user wants', async ({ page }) => {
  await openPhone(page);
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  // No page for a watch that is not there.
  await expect(shown(page).getByRole('button', { name: /^Montre/ })).toHaveCount(0);
  await setWatch(page, { watch: { name: null, app: true, near: true } });
  await shown(page).getByRole('button', { name: /^Montre/ }).tap();
  await expect(shown(page)).toContainText('À portée');
  await expect(shown(page)).toContainText('Jamais rien de confidentiel');
  const mic = shown(page).getByRole('switch', { name: /Micro de la montre/ });
  await expect(mic).toHaveAttribute('aria-checked', 'true');
  await mic.tap();
  await expect(mic).toHaveAttribute('aria-checked', 'false');
  await expect(shown(page).getByRole('switch', { name: /Réunions et comptes rendus/ })).toHaveAttribute('aria-checked', 'true');
  await setWatch(page, { watch: { name: 'Montre de Camille', app: false, near: false } });
  await page.clock.runFor(5100);
  await expect(shown(page)).toContainText('Khairan n’y est pas installé');
});

for (const os of ['ios', 'android'] as const)
  test(`« Confidentialité » says what stays, what leaves, for whom, and what is downloaded: ${os}`, async ({ page }) => {
    await openPhone(page, { os });
    await shown(page).getByRole('button', { name: 'Réglages' }).tap();
    await shown(page).getByRole('button', { name: /^Confidentialité/ }).tap();
    for (const words of [
      'Le son de vos réunions ne quitte jamais ce téléphone, qui en écrit lui-même le texte.',
      'Si vous enregistrez avec votre montre, il passe directement ici, puis s’efface de la montre.',
      'Si vous reliez un ordinateur : vos notes, vos projets et vos réunions terminées.',
      'Si vous demandez un compte rendu : l’IA choisie sur l’ordinateur lit le texte de la réunion et les notes que vous y avez prises.',
      os === 'ios' ? 'le modèle de votre langue, fourni par Apple, et le fichier qui distingue les voix, depuis GitHub.' : 'un modèle et le fichier qui distingue les voix, depuis GitHub.',
      'Rien de vos notes ni de vos réunions n’est envoyé pour ce téléchargement.',
    ])
      await expect(shown(page)).toContainText(words);
  });
