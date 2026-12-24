// Every Settings section saves at once (#1268), against the fake backend.
import { expect, test, type Page } from '@playwright/test';

const status = (page: Page) => page.locator('[data-save-status]');
const go = (page: Page, hash: string) => page.evaluate((h) => (location.hash = h), hash);
const nav = (page: Page) => page.locator('nav#sidebar');
const dialog = (page: Page, name: string | RegExp) => page.getByRole('dialog', { name });

async function open(page: Page, section: string) {
  await page.goto(`/#/settings?section=${section}`);
}

/** Leaves the screen for the meetings and comes back: the screen is read again from the backend. */
async function leaveAndComeBack(page: Page, section: string) {
  await go(page, '#/meetings');
  await expect(page.getByRole('region', { name: 'Liste des réunions' })).toBeVisible();
  await go(page, `#/settings?section=${section}`);
}

test('profile: a text left at once is saved', async ({ page }) => {
  await open(page, 'profile');
  await expect(page.getByRole('button', { name: 'Enregistrer' })).toHaveCount(0);
  await page.getByLabel('Rôle', { exact: true }).fill('Architecte des nuages');
  await leaveAndComeBack(page, 'profile');
  await expect(page.getByLabel('Rôle', { exact: true })).toHaveValue('Architecte des nuages');
});

test('audio: a word added to the vocabulary is saved', async ({ page }) => {
  await open(page, 'audio');
  const field = page.getByLabel('Vocabulaire : ajouter');
  await field.fill('Pléiade');
  await field.press('Enter');
  await expect(status(page)).toHaveText('Enregistré');
  await leaveAndComeBack(page, 'audio');
  await expect(page.getByRole('group', { name: 'Vocabulaire' }).getByText('Pléiade')).toBeVisible();
});

test('voice: a variant and the strict mode are saved', async ({ page }) => {
  await open(page, 'voice');
  const strict = page.getByRole('switch', { name: /Exiger un préfixe/ });
  const was = await strict.isChecked();
  await strict.click();
  await leaveAndComeBack(page, 'voice');
  await expect(strict).toBeChecked({ checked: !was });
});

test('correlation: the mode and the budget are saved', async ({ page }) => {
  await open(page, 'correlation');
  await page.getByRole('radio', { name: /Automatique/ }).check();
  await page.getByLabel('Nombre maximal de recherches').fill('42');
  await leaveAndComeBack(page, 'correlation');
  await expect(page.getByRole('radio', { name: /Automatique/ })).toBeChecked();
  await expect(page.getByLabel('Nombre maximal de recherches')).toHaveValue('42');
});

test('reports: a format deleted, then given back by « Annuler »', async ({ page }) => {
  await open(page, 'reports');
  await page.getByRole('button', { name: 'Supprimer le format Note COMEX' }).click();
  await expect(page.getByLabel('Nom du format')).toHaveCount(0);
  await expect(status(page)).toHaveText('Enregistré');
  await go(page, '#/meetings');
  await page.locator('.toast', { hasText: 'Format supprimé.' }).getByRole('button', { name: 'Annuler' }).click();
  await go(page, '#/settings?section=reports');
  await expect(page.getByLabel('Nom du format')).toHaveValue('Note COMEX');
});

test('updates: a switch is saved', async ({ page }) => {
  await open(page, 'updates');
  const check = page.getByRole('switch', { name: 'Vérifier les nouvelles versions' });
  await check.uncheck();
  await leaveAndComeBack(page, 'updates');
  await expect(check).not.toBeChecked();
});

test('privacy: keeping transcripts less long asks first, refused then accepted', async ({ page }) => {
  await open(page, 'privacy');
  const forever = page.getByRole('switch', { name: 'Conserver indéfiniment' });
  const days = page.locator('#transcript-ret');
  const ask = dialog(page, 'Conserver moins longtemps ?');

  await forever.uncheck();
  await expect(days).toBeFocused();
  await expect(ask).toHaveCount(0);
  await days.press('Enter');
  await expect(ask).toContainText('irréversible');
  await ask.getByRole('button', { name: 'Annuler' }).click();
  await expect(forever).toBeChecked();

  await forever.uncheck();
  await days.fill('365');
  await days.press('Enter');
  await ask.getByRole('button', { name: 'Raccourcir' }).click();
  await expect(status(page)).toHaveText('Enregistré');
  await leaveAndComeBack(page, 'privacy');
  await expect(days).toHaveValue('365');
});

test('agent: another agent asks first, refused then accepted, with the keyboard alone', async ({ page }) => {
  await open(page, 'agent');
  const agents = page.getByRole('radiogroup', { name: 'Agent par défaut' });
  const claude = agents.locator('input[value="claude-code"]');
  const codex = agents.locator('input[value="codex"]');
  const ask = dialog(page, /Envoyer le texte à Codex/);
  await expect(claude).toBeChecked();

  await claude.focus();
  await page.keyboard.press('ArrowDown');
  await expect(ask).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(ask).toHaveCount(0);
  await expect(claude).toBeChecked();

  await codex.focus();
  await page.keyboard.press('Space');
  await ask.getByRole('button', { name: 'Envoyer à cet agent' }).press('Enter');
  await expect(status(page)).toHaveText('Enregistré');
  await leaveAndComeBack(page, 'agent');
  await expect(codex).toBeChecked();
});

test('a shortcut already taken is refused beside its field, and nothing else is blocked', async ({ page }) => {
  await open(page, 'audio');
  const rows = page.locator('.sc');
  const second = rows.nth(1);
  const before = await second.innerText();
  await second.getByRole('button', { name: /Modifier/ }).click();
  await page.keyboard.press('Control+Alt+s');
  await expect(page.getByText(/déjà utilisé par/)).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByRole('switch', { name: 'Signaler la fin d’un appel pendant l’écoute' }).click();
  await expect(status(page)).toHaveText('Enregistré');
  await expect(second).toContainText(before.split('\n')[0]);
});

test('a refused value: leaving asks once, to go back to it or to drop it', async ({ page }) => {
  await open(page, 'voice');
  const wake = page.locator('#wake');
  await wake.fill('');
  await expect(page.locator('[data-field-error="voice.wake_word"]')).toBeVisible();
  const ask = dialog(page, 'Cette valeur n’est pas enregistrée');
  await nav(page).getByRole('link', { name: 'Réunions', exact: true }).click();
  await ask.getByRole('button', { name: 'Annuler' }).click();
  await expect(page).toHaveURL(/section=voice/);
  await expect(wake).toHaveValue('');
  await nav(page).getByRole('link', { name: 'Réunions', exact: true }).click();
  await ask.getByRole('button', { name: 'Abandonner la valeur' }).click();
  await expect(page).toHaveURL(/#\/meetings$/);
  await go(page, '#/settings?section=voice');
  await expect(wake).toHaveValue('Khairan');
});

test('the interface language changes at once, and the field keeps the focus', async ({ page }) => {
  await open(page, 'profile');
  const language = page.locator('#p-lang');
  await language.focus();
  await language.selectOption('en');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page.getByRole('heading', { name: 'Profile' })).toBeVisible();
  await expect(language).toBeFocused();
});

test('privacy: a number emptied then left keeps the value saved meanwhile, and asks nothing', async ({ page }) => {
  await page.clock.install();
  await open(page, 'privacy');
  await page.getByRole('switch', { name: 'Conserver indéfiniment' }).uncheck();
  const days = page.locator('#transcript-ret');
  const audio = page.locator('#audio-ret');
  const ask = dialog(page, 'Conserver moins longtemps ?');
  await days.fill('90');
  await days.press('Enter');
  await ask.getByRole('button', { name: 'Raccourcir' }).click();
  await expect(status(page)).toHaveText('Enregistré');

  for (const [field, value] of [[days, '365'], [audio, '20']] as const) {
    await field.fill(value);
    // Saved by the pause, the field still focused.
    await expect.poll(() => page.evaluate(() => Object.values(JSON.parse(sessionStorage.getItem('steno-mock-settings') ?? '{}').privacy ?? {}))).toContain(Number(value));
    await field.press('ControlOrMeta+a');
    await field.press('Backspace');
    await field.press('Escape');
    await field.press('Tab');
    await expect(field).toHaveValue(value);
    await expect(ask).toHaveCount(0);
  }

  // Emptied before any pause: nothing saved changes. The clock is stopped, so that no pause
  // can slip between the two on a busy machine.
  await page.clock.pauseAt(new Date(Date.now() + 60_000));
  await days.fill('500');
  await days.fill('');
  await days.press('Tab');
  await page.clock.resume();
  await expect(days).toHaveValue('365');
  await expect(ask).toHaveCount(0);
  await leaveAndComeBack(page, 'privacy');
  await expect(days).toHaveValue('365');
  await expect(audio).toHaveValue('20');
});
