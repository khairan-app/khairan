import { expect, test, type Page } from '@playwright/test';
import { call, openPhone, setSync, setWatch, sheet, shown, tab } from './phone';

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

// In French, one word says the text of a meeting and what writes it.
test('in English, the settings name what writes the text of the meetings, as on the computer', async ({ page }) => {
  await openPhone(page, { lang: 'en' });
  await shown(page).getByRole('button', { name: 'Settings' }).tap();
  await shown(page).getByRole('button', { name: /^Transcription/ }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Transcription', exact: true })).toBeVisible();
});

test('the calendar is asked for on a tap only', async ({ page }) => {
  await openPhone(page);
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  const row = shown(page).getByRole('button', { name: /Agenda de ce téléphone/ });
  await expect(row).toContainText('Masqué');
  await row.tap();
  await expect(row).toContainText('Visible');
});

for (const [notifications, kept] of [['granted', 'true'], ['denied', 'false']])
  test(`the reminder before a meeting is off until it is asked for, and stays so when the system refuses it (${notifications})`, async ({ page }) => {
    await openPhone(page, { plays: { notifications } });
    await shown(page).getByRole('button', { name: 'Réglages' }).tap();
    const row = shown(page).getByRole('switch', { name: /Rappel avant une réunion/ });
    await expect(row).toHaveAttribute('aria-checked', 'false');
    await row.tap();
    if (kept === 'false') await expect(page.getByText('Khairan ne peut pas envoyer de notification.')).toBeVisible();
    await expect(row).toHaveAttribute('aria-checked', kept);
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

test('Android: the lock is a switch, off until asked, and switched by the system’s own question', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await shown(page).getByRole('button', { name: /^Confidentialité/ }).tap();
  const lock = shown(page).getByRole('switch', { name: /Verrouiller Khairan/ });
  await expect(lock).toHaveAttribute('aria-checked', 'false');
  await expect(lock).toContainText('Demandé à l’ouverture. Le code du téléphone marche aussi.');
  await lock.tap();
  await expect(lock).toHaveAttribute('aria-checked', 'true');
  await lock.tap();
  await expect(lock).toHaveAttribute('aria-checked', 'false');
});

test('Android: a phone with no code cannot have the lock, and one sentence says why', async ({ page }) => {
  await openPhone(page, { os: 'android', plays: { lock: 'no_code' } });
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await shown(page).getByRole('button', { name: /^Confidentialité/ }).tap();
  const lock = shown(page).getByRole('switch', { name: /Verrouiller Khairan/ });
  await lock.tap();
  await expect(page.getByText('Ce téléphone n’a pas de code : ajoutez-en un dans ses réglages pour verrouiller Khairan.')).toBeVisible();
  await expect(lock).toHaveAttribute('aria-checked', 'false');
});

test('iPhone: no lock of its own, one line says how iOS does it', async ({ page }) => {
  await openPhone(page);
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await shown(page).getByRole('button', { name: /^Confidentialité/ }).tap();
  await expect(shown(page)).toContainText('maintenez le doigt sur l’icône de Khairan, puis touchez « Exiger Face ID » (ou « Exiger Touch ID » ou « Exiger le code », selon l’iPhone)');
  await expect(shown(page).getByRole('switch')).toHaveCount(0);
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
      'Si vous demandez un compte rendu ou posez une question : l’IA choisie sur l’ordinateur lit vos questions, le texte de la réunion, vos notes et, si besoin, vos autres réunions et ce que vous lui laissez lire sur l’ordinateur.',
      os === 'ios' ? 'le modèle de votre langue, fourni par Apple, et le fichier qui distingue les voix, depuis GitHub.' : 'un modèle et le fichier qui distingue les voix, depuis GitHub.',
      'Rien de vos notes ni de vos réunions n’est envoyé pour ce téléchargement.',
    ])
      await expect(shown(page)).toContainText(words);
  });

test('the consent for AI is taken back where what leaves is said, and asked again the next time', async ({ page }) => {
  await openPhone(page, { sync: 'linked', agreed: [] });
  for (const title of ['Atelier Brindille', 'Atelier Potager'])
    await call(page, 'import_transcript', { path: '/tmp/atelier.vtt', title, startedAt: '2026-11-26T11:00:00+01:00' });
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await shown(page).getByRole('button', { name: /^Confidentialité/ }).tap();
  await expect(shown(page)).toContainText('Khairan vous la nomme et demande votre accord avant la première fois, puis si elle change.');
  const withdraw = shown(page).getByRole('button', { name: /^Retirer mon accord pour l’IA/ });
  await expect(withdraw).toHaveCount(0);

  // Given under another tab, while this page stays open under its own.
  await tab(page, 'meetings').tap();
  await shown(page).getByText('Atelier Brindille').tap();
  const ask = shown(page).getByRole('button', { name: 'Générer dès que possible' });
  const said = page.getByRole('dialog', { name: 'Faire lire cette réunion par une IA ?' });
  await ask.tap();
  await said.getByRole('button', { name: 'Demander le compte rendu' }).tap();
  await expect(shown(page)).toContainText('Compte rendu demandé');

  await tab(page, 'today').tap();
  await expect(withdraw).toContainText('Donné pour Claude Code (Anthropic). Khairan vous le redemandera.');
  await withdraw.tap();
  await expect(page.getByText('Accord retiré. Khairan vous le redemandera.', { exact: true })).toBeVisible();
  await expect(withdraw).toHaveCount(0);

  await tab(page, 'meetings').tap();
  await shown(page).getByRole('button', { name: 'Retour : Réunions' }).tap();
  await shown(page).getByText('Atelier Potager').tap();
  await ask.tap();
  await expect(said).toBeVisible();
});

for (const [lang, privacy, policy, file] of [
  ['fr', /^Confidentialité/, 'Politique de confidentialité', 'privacy-policy.fr.md'],
  ['en', /^Privacy/, 'Privacy policy', 'privacy-policy.md'],
] as const)
  test(`the privacy policy is one touch away, in the language of the app: ${lang}`, async ({ page }) => {
    const opened: string[] = [];
    page.on('console', (m) => m.text().startsWith('[mock] lien externe ignoré') && opened.push(m.text().split(' : ')[1]));
    await openPhone(page, { lang });
    await shown(page).getByRole('button', { name: lang === 'fr' ? 'Réglages' : 'Settings' }).tap();
    await shown(page).getByRole('button', { name: privacy }).tap();
    await shown(page).getByRole('button', { name: policy }).tap();
    await expect.poll(() => opened).toEqual([`https://github.com/khairan-app/khairan/blob/main/docs/${file}`]);
  });

for (const [os, held, not] of [
  ['android', ['Android Jetpack', 'NVIDIA Parakeet TDT 0.6B v3'], []],
  ['ios', [], ['Android Jetpack', 'NVIDIA Parakeet TDT 0.6B v3', 'Silero VAD']],
] as const)
  test(`each free project in the app is there with the text of its licence: ${os}`, async ({ page }) => {
    const opened: string[] = [];
    page.on('console', (m) => m.text().startsWith('[mock] lien externe ignoré') && opened.push(m.text().split(' : ')[1]));
    await openPhone(page, { os });
    await shown(page).getByRole('button', { name: 'Réglages' }).tap();
    await shown(page).getByRole('button', { name: /^À propos/ }).tap();
    await shown(page).getByRole('button', { name: /^Licences/ }).tap();
    const line = (name: string) => shown(page).getByRole('button', { name: new RegExp(`^${name}`) });
    for (const name of ['Khairan MIT', '3D-Speaker', 'ONNX Runtime', 'svelte', ...held]) await expect(line(name)).toBeVisible();
    for (const name of not) await expect(line(name)).toHaveCount(0);

    await line('KISS FFT').tap();
    await expect(sheet(page)).toContainText('Mark Borgerding');
    await expect(sheet(page).locator('[lang="en"]')).toContainText('Redistributions in binary form must reproduce the above copyright notice');
    await sheet(page).getByRole('button', { name: /^Page du projet/ }).tap();
    await expect.poll(() => opened).toEqual(['https://github.com/mborgerding/kissfft']);
    await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await shown(page).getByRole('button', { name: 'Retour : À propos' }).tap();
    await shown(page).getByRole('button', { name: 'Retour : Réglages' }).tap();
  });

test('licences that could not be read are said to be so', async ({ page }) => {
  await openPhone(page);
  await page.route('**/licences.json', (r) => r.fulfill({ status: 404 }));
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await shown(page).getByRole('button', { name: /^À propos/ }).tap();
  await shown(page).getByRole('button', { name: /^Licences/ }).tap();
  await expect(shown(page).getByRole('alert')).toHaveText('Les licences n’ont pas pu être lues.');
});

const exportPage = async (page: Page, plays?: Record<string, string>) => {
  await openPhone(page, plays ? { plays } : {});
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await shown(page).getByRole('button', { name: /^Exporter mes notes/ }).tap();
};

test('the export leaves out what is confidential unless it is ticked', async ({ page }) => {
  await exportPage(page);
  await expect(shown(page).getByText('12 notes, 8 réunions', { exact: true })).toBeVisible();
  await expect(shown(page).getByText('3 notes confidentielles laissées de côté')).toBeVisible();
  await expect(shown(page).getByText('1 réunion confidentielle laissée de côté')).toBeVisible();
  const include = shown(page).getByRole('switch', { name: /Inclure ce qui est confidentiel/ });
  await expect(include).toHaveAttribute('aria-checked', 'false');
  await include.tap();
  await expect(shown(page).getByText('15 notes, 9 réunions', { exact: true })).toBeVisible();
  await expect(shown(page).getByText(/laissées? de côté/)).toHaveCount(0);
  await shown(page).getByRole('button', { name: 'Exporter', exact: true }).tap();
  // Never kept: the next visit starts unticked.
  await shown(page).getByRole('button', { name: 'Retour : Réglages' }).tap();
  await shown(page).getByRole('button', { name: /^Exporter mes notes/ }).tap();
  await expect(include).toHaveAttribute('aria-checked', 'false');
});

test('an iPhone shares the file at once, an export can be cancelled', async ({ page }) => {
  await exportPage(page, { export: 'slow' });
  await shown(page).getByRole('button', { name: 'Exporter', exact: true }).tap();
  await expect(shown(page).getByRole('progressbar', { name: 'Préparation du fichier' })).toHaveAttribute('aria-valuenow', '50');
  await shown(page).getByRole('button', { name: 'Annuler' }).tap();
  await expect(shown(page).getByRole('button', { name: 'Exporter', exact: true })).toBeVisible();
  await expect(page.locator('html')).not.toHaveAttribute('data-shared');
});

test('a second tap while the system asks where to save asks only once', async ({ page }) => {
  await openPhone(page, { os: 'android', plays: { export: 'save-slow' } });
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await shown(page).getByRole('button', { name: /^Exporter mes notes/ }).tap();
  await shown(page).getByRole('button', { name: 'Exporter', exact: true }).tap();
  const save = shown(page).getByRole('button', { name: 'Enregistrer dans Fichiers' });
  await expect(save).toBeVisible();
  // Two taps before the page had a chance to change.
  await save.evaluate((button: HTMLButtonElement) => (button.click(), button.click()));
  await expect(save).toBeDisabled();
  await expect(shown(page).getByRole('button', { name: 'Envoyer…' })).toBeDisabled();
  await expect(page.locator('html')).toHaveAttribute('data-saves', '1');
  await page.evaluate(() => (document.documentElement.dataset.saved = '1'));
  await expect(page.getByText('Fichier enregistré.')).toBeVisible();
});

test('the settings say when the notes are only on this phone', async ({ page }) => {
  await openPhone(page);
  await setSync(page, { devices: [] });
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  const row = shown(page).getByRole('button', { name: /^Exporter mes notes/ });
  await expect(row).toContainText('Vos notes ne sont que sur ce téléphone');
  await row.tap();
  await expect(shown(page).getByText('Vos notes ne sont que sur ce téléphone.', { exact: true })).toBeVisible();
});
