// #1320: the rare settings are folded under « Avancé » at the end of their section, and there is a
// search over all of them, in Settings and in ⌘K.
import { expect, test, type Page } from '@playwright/test';

const content = (page: Page) => page.locator('main.content');
const status = (page: Page) => page.locator('[data-save-status]');
const advanced = (page: Page) => content(page).locator('[data-advanced]');
const summary = (page: Page) => advanced(page).locator('summary');
const search = (page: Page) => page.getByRole('combobox', { name: 'Chercher un réglage' });
const results = (page: Page) => page.getByRole('listbox', { name: 'Réglages trouvés' });
const found = (page: Page) => results(page).getByRole('option');

async function open(page: Page, section: string) {
  await page.goto(`/#/settings?section=${section}`);
  await expect(page.locator('.credit')).toBeVisible();
  await expect(page.locator('.skel')).toHaveCount(0);
}


test('« Avancé » is closed when a section opens, and holds its rare settings', async ({ page }) => {
  for (const [section, hidden] of [
    ['agent', 'Tâches IA en parallèle'],
    ['voice', 'Variantes : ajouter'],
    ['audio', 'Fin de phrase'],
    ['profile', 'Motif des clés Jira'],
  ] as const) {
    await open(page, section);
    await expect(advanced(page)).toHaveCount(1);
    await expect(summary(page)).toHaveText('Avancé');
    await expect(content(page).getByLabel(hidden, { exact: true })).toBeHidden();
    await summary(page).click();
    await expect(content(page).getByLabel(hidden, { exact: true })).toBeVisible();
  }
  // Nothing rare: no fold.
  await open(page, 'privacy');
  await expect(advanced(page)).toHaveCount(0);
});

test('a refused value keeps « Avancé » open and its field in sight', async ({ page }) => {
  await open(page, 'agent');
  await summary(page).click();
  const field = content(page).getByLabel('Tâches IA en parallèle');
  await field.fill('9');
  await field.press('Enter');
  await expect(content(page).locator('[data-field-error="agent.max_parallel"]')).toBeVisible();
  await summary(page).click();
  await expect(field).toBeVisible();
});

test('a warning about old wake word variants opens « Avancé »', async ({ page }) => {
  await open(page, 'voice');
  await page.locator('#wake').fill('Ada');
  await expect(content(page).getByText(/Ces variantes de «\sKhairan\s» déclenchent toujours/)).toBeVisible();
  await summary(page).click();
  await expect(content(page).getByText(/Ces variantes de «\sKhairan\s» déclenchent toujours/)).toBeVisible();
});

test('search: found by another word, chosen with Enter, marked and focused', async ({ page }) => {
  await open(page, 'agent');
  await search(page).fill('s');
  await expect(results(page)).toHaveCount(0);
  await search(page).fill('sombre');
  await expect(found(page).first()).toContainText('Apparence');
  await expect(found(page).first()).toContainText('Profil');
  await expect(content(page).getByRole('radiogroup', { name: 'Agent par défaut' })).toBeHidden();
  await search(page).press('Enter');
  await expect(page).toHaveURL(/section=profile/);
  await expect(search(page)).toHaveValue('');
  const row = content(page).locator('[data-found]');
  await expect(row).toContainText('Apparence');
  await expect(row).toBeInViewport();
  await expect(content(page).getByRole('radio', { name: 'Auto' })).toBeFocused();
  // Marked for a moment only.
  await expect(row).toHaveCount(0);
});

test('search: a folded setting says « Avancé » and is opened', async ({ page }) => {
  await open(page, 'agent');
  await search(page).fill('silence');
  await expect(found(page).first()).toContainText('Fin de phrase');
  await expect(found(page).first()).toContainText('Avancé');
  await found(page).first().click();
  const slider = content(page).getByRole('slider', { name: 'Fin de phrase' });
  await expect(slider).toBeVisible();
  await expect(slider).toBeFocused();
  await expect(slider).toBeInViewport();
});

test('search: ↑ ↓ choose, Escape brings the section back as it was', async ({ page }) => {
  await open(page, 'audio');
  await summary(page).click();
  await search(page).fill('raccourci');
  await expect(found(page).nth(1)).toBeVisible();
  await expect(found(page).first()).toHaveAttribute('aria-selected', 'true');
  await search(page).press('ArrowDown');
  await expect(found(page).nth(1)).toHaveAttribute('aria-selected', 'true');
  await search(page).press('ArrowUp');
  await expect(found(page).first()).toHaveAttribute('aria-selected', 'true');
  await search(page).press('Escape');
  await expect(search(page)).toHaveValue('');
  await expect(results(page)).toHaveCount(0);
  // Still open: the section was only out of sight.
  await expect(content(page).getByRole('slider', { name: 'Fin de phrase' })).toBeVisible();
});

test('search: without accents or capitals, in the language of the interface, and nothing found', async ({ page }) => {
  await open(page, 'agent');
  await search(page).fill('DEPOT');
  await expect(found(page).filter({ hasText: 'Dépôts' }).first()).toBeVisible();
  await search(page).fill('zzzz');
  await expect(found(page)).toHaveCount(0);
  await expect(content(page).getByText('Aucun réglage trouvé.')).toBeVisible();
});

test('search: in English', async ({ page }) => {
  await open(page, 'profile');
  await content(page).locator('#p-lang').selectOption('en');
  await expect(page.getByRole('heading', { name: 'Profile' })).toBeVisible();
  await page.getByRole('combobox', { name: 'Search settings' }).fill('dark');
  await expect(page.getByRole('listbox', { name: 'Settings found' }).getByRole('option').first()).toContainText('Appearance');
});

test('search: a value being typed is saved, and searching saves nothing', async ({ page }) => {
  await open(page, 'profile');
  await search(page).fill('raccourci');
  await expect(found(page).first()).toBeVisible();
  await search(page).fill('');
  await expect(status(page)).toBeEmpty();

  await content(page).locator('#p-role').fill('Architecte');
  await search(page).fill('sombre');
  await search(page).press('Enter');
  await expect(status(page)).toHaveText('Enregistré');
  await page.evaluate(() => (location.hash = '#/meetings'));
  await page.evaluate(() => (location.hash = '#/settings?section=profile'));
  await expect(content(page).locator('#p-role')).toHaveValue('Architecte');
});

test('⌘K: the same settings, after the sections, with the same behaviour', async ({ page }) => {
  await page.goto('/#/meetings');
  await expect(page.getByRole('region', { name: 'Liste des réunions' })).toBeVisible();
  await page.keyboard.press('Meta+k');
  const palette = page.getByRole('dialog', { name: 'Palette de commandes' });
  await palette.getByRole('combobox').fill('silence');
  const option = palette.getByRole('option', { name: /^Fin de phrase/ });
  await expect(option).toContainText('Réglage · Audio & transcription › Avancé');
  await option.click();
  await expect(content(page).getByRole('slider', { name: 'Fin de phrase' })).toBeFocused();
  await expect(content(page).locator('[data-found]')).toContainText('Fin de phrase');

  // Again, from the section itself.
  await summary(page).click();
  await page.keyboard.press('Meta+k');
  await palette.getByRole('combobox').fill('silence');
  await palette.getByRole('option', { name: /^Fin de phrase/ }).click();
  await expect(content(page).getByRole('slider', { name: 'Fin de phrase' })).toBeFocused();

  // Sections stay first.
  await page.keyboard.press('Meta+k');
  await palette.getByRole('combobox').fill('voix');
  await expect(palette.getByRole('option').first()).toContainText('Réglages › Voix');
});

/** Opens a setting from the search of the screen, by the name of the setting. */
async function choose(page: Page, query: string, name: string) {
  await search(page).fill(query);
  await found(page).filter({ hasText: name }).first().click();
}

/** Where the top of an element is, below the top of the view that scrolls. */
const below = (page: Page, selector: string) =>
  page.evaluate((s) => document.querySelector(s)!.getBoundingClientRect().top - document.querySelector('.sbody')!.getBoundingClientRect().top, selector);

test('search: a block taller than the view shows its top, with its heading', async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 780 });
  await open(page, 'agent');
  await choose(page, 'IA locale', 'IA locale');
  await expect(content(page).locator('[data-found]')).toBeVisible();
  // At the top once the block has loaded and is taller than the view.
  await expect
    .poll(async () => {
      const top = await below(page, '#local-ai');
      return top > -1 && top < 40;
    })
    .toBe(true);

  await choose(page, 'raccourcis clavier', 'Raccourcis clavier');
  await expect(page).toHaveURL(/section=help/);
  const card = content(page).locator('[data-found]');
  await expect(card).toBeVisible();
  const top = async (of: ReturnType<Page['locator']>) => (await of.boundingBox())!.y - (await page.locator('.sbody').boundingBox())!.y;
  const heading = content(page).getByRole('heading', { name: 'Raccourcis clavier' });
  await expect.poll(() => top(heading)).toBeGreaterThanOrEqual(-1);
  expect(await top(card)).toBeGreaterThan(0);
});

type Mock = { slow(cmd: string, ms: number): void; unplug(id: string): void };
const slow = (page: Page, cmd: string, ms: number) => page.evaluate(([c, n]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.slow(c as string, n as number), [cmd, ms]);

/** Whether the focus is on the marked block or on a control inside it. */
const onBlock = (page: Page, block: string) => page.evaluate((s) => !!document.querySelector(s)?.contains(document.activeElement), block);

test('search: the focus stays on the block when its controls turn out disabled', async ({ page }) => {
  await open(page, 'agent');
  // No microphone to list: the choices are disabled once the list has been read.
  await page.evaluate(async () => {
    const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
    for (const id of ['BuiltInMicrophoneDevice', 'AirPodsPro-UID:input', 'ScarlettSolo-UID']) mock.unplug(id);
    mock.slow('list_audio_devices', 400);
  });
  await choose(page, 'micro', 'Micro');
  await expect(content(page).getByRole('radio').first()).toBeDisabled();
  await page.waitForTimeout(1000);
  expect(await onBlock(page, 'main.content [role="radiogroup"]')).toBe(true);
});

test('search: the focus is still there when the section draws its rows again', async ({ page }) => {
  await open(page, 'agent');
  await slow(page, 'get_permissions', 500);
  await choose(page, 'audio du système', 'Audio du système');
  const row = content(page).locator('.perms li').nth(1);
  // The buttons of the row change once the permissions are read.
  await expect(row.getByRole('button', { name: 'Réglages Système' })).toBeVisible();
  await page.waitForTimeout(1000);
  await expect(row.getByRole('button').first()).toBeFocused();
});

test('search: a disabled control gets the focus once it is enabled, unless the user moved it', async ({ page }) => {
  await open(page, 'profile');
  await slow(page, 'detect_agents', 600);
  const button = content(page).getByRole('button', { name: 'Détecter à nouveau' });
  await choose(page, 'détecter', 'Détecter à nouveau');
  await expect(button).toBeDisabled();
  expect(await onBlock(page, 'main.content [data-found]')).toBe(true);
  await expect(button).toBeEnabled();
  await expect(button).toBeFocused();

  // Moved by the user while it is still disabled: left where they put it.
  await open(page, 'profile');
  await choose(page, 'détecter', 'Détecter à nouveau');
  await expect(button).toBeDisabled();
  await search(page).click();
  await expect(button).toBeEnabled();
  await page.waitForTimeout(300);
  await expect(search(page)).toBeFocused();
});

test('search: Escape, or emptying the field, gives the section back its place', async ({ page }) => {
  await open(page, 'privacy');
  const view = page.locator('.sbody');
  const at = () => view.evaluate((v) => v.scrollTop);
  await view.evaluate((v) => (v.scrollTop = 500));
  expect(await at()).toBe(500);
  await search(page).fill('micro');
  await expect(found(page).first()).toBeInViewport();
  await search(page).press('Escape');
  await expect.poll(at).toBe(500);

  await search(page).fill('micro');
  await expect(found(page).first()).toBeInViewport();
  await search(page).fill('');
  await expect.poll(at).toBe(500);
});
