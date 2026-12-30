// Settings → Audio, « Dicter ici » (#1085): the shortcut that writes the dictation where the
// cursor is, and what comes with it once chosen. Offered on macOS and Windows, against the fake backend.
import { expect, test, type Page } from '@playwright/test';

const LABEL = 'Dicter ici (maintenir)';
const row = (page: Page) => page.locator('[data-setting="shortcut-dictate_here"]');
const insertion = (page: Page) => page.getByRole('radiogroup', { name: 'Insertion du texte' });
const copy = (page: Page) => page.getByRole('checkbox', { name: 'Garder aussi une copie dans les notes' });
const status = (page: Page) => page.locator('[data-save-status]');

async function open(page: Page, platform = 'macos') {
  await page.goto(`/?platform=${platform}#/settings?section=audio`);
  await expect(page.locator('[data-setting="shortcut-dictate"]')).toBeVisible();
}

async function choose(page: Page, shown = '⌃⌥V') {
  await page.getByRole('button', { name: `Modifier : ${LABEL}` }).click();
  await page.keyboard.press('Control+Alt+KeyV');
  await expect(row(page)).toContainText(shown);
}

/** Leaves the screen and comes back: it is read again from the backend. */
async function leaveAndComeBack(page: Page) {
  await page.evaluate(() => (location.hash = '#/meetings'));
  await expect(page.getByRole('region', { name: 'Liste des réunions' })).toBeVisible();
  await page.evaluate(() => (location.hash = '#/settings?section=audio'));
}

test('off by default, with nothing else until a shortcut is chosen', async ({ page }) => {
  await open(page);
  await expect(row(page)).toContainText('Désactivé');
  await expect(page.getByText(/appuyez deux fois sur ⌥ et gardez la touche enfoncée/)).toBeVisible();
  await expect(insertion(page)).toHaveCount(0);
  await expect(copy(page)).toHaveCount(0);
});

test('a chosen shortcut offers the insertion and the copy, saved', async ({ page }) => {
  await open(page);
  await choose(page);
  await expect(page.getByRole('radio', { name: 'Taper le texte' })).toBeChecked();
  await expect(copy(page)).not.toBeChecked();
  await expect(page.getByText(/Jamais pendant une réunion confidentielle/)).toBeVisible();

  await page.getByRole('radio', { name: 'Coller le texte' }).check();
  await copy(page).check();
  await expect(status(page)).toHaveText('Enregistré');
  await leaveAndComeBack(page);
  await expect(page.getByRole('radio', { name: 'Coller le texte' })).toBeChecked();
  await expect(copy(page)).toBeChecked();

  await page.getByRole('button', { name: `Effacer : ${LABEL}` }).click();
  await expect(insertion(page)).toHaveCount(0);
});

test('without the Accessibility permission, it is asked for under the shortcut', async ({ page }) => {
  await open(page);
  await choose(page);
  // Any shortcut needs it here, not only a double press: the sidecar types.
  const asked = page.getByRole('button', { name: 'Ouvrir les Réglages Système' });
  await expect(asked).toBeVisible();
  await page.evaluate(() => (window as unknown as { __stenoMock: { permission(k: string, v: string): void } }).__stenoMock.permission('accessibility', 'granted'));
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(asked).toHaveCount(0);
});

test('on Windows the text is always typed: no insertion to choose, no permission to give', async ({ page }) => {
  await open(page, 'windows');
  await expect(page.getByText(/appuyez deux fois sur Ctrl et gardez la touche enfoncée/)).toBeVisible();
  await expect(copy(page)).toHaveCount(0);

  await choose(page, 'Ctrl+Alt+V');
  await expect(insertion(page)).toHaveCount(0);
  await expect(page.getByText(/Collez quand une app refuse la frappe/)).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Ouvrir les Réglages Système' })).toHaveCount(0);

  await copy(page).check();
  await expect(status(page)).toHaveText('Enregistré');
  await leaveAndComeBack(page);
  await expect(row(page)).toContainText('Ctrl+Alt+V');
  await expect(copy(page)).toBeChecked();
});

test('on Windows, Alt twice and Win twice are refused, which would open a menu; Ctrl twice is not', async ({ page }) => {
  await open(page, 'windows');
  await page.getByRole('button', { name: `Modifier : ${LABEL}` }).click();
  for (const [key, why] of [['Alt', 'menu de l’app'], ['Meta', 'menu Démarrer']] as const) {
    await page.keyboard.press(key);
    await page.keyboard.press(key);
    await expect(row(page).getByRole('alert')).toContainText(why);
    await expect(row(page).getByRole('alert')).toContainText('Choisissez par exemple Ctrl deux fois');
  }
  // It still listens: the next keys are taken.
  await page.keyboard.press('Control');
  await page.keyboard.press('Control');
  await expect(row(page)).toContainText('Ctrl Ctrl');
  await expect(row(page).getByRole('alert')).toHaveCount(0);

  // For the aside, which writes nothing, Alt twice stays.
  await page.getByRole('button', { name: 'Modifier : Aparté (maintenir)' }).click();
  await page.keyboard.press('Alt');
  await page.keyboard.press('Alt');
  await expect(page.locator('[data-setting="shortcut-aside"]')).toContainText('Alt Alt');
});

test('not offered on Linux', async ({ page }) => {
  await open(page, 'linux');
  await expect(row(page)).toHaveCount(0);
  await expect(page.getByText(LABEL)).toHaveCount(0);
});

for (const colorScheme of ['light', 'dark'] as const) {
  // A 1200 px window at 200 %: 600 CSS px.
  test(`fits a window at 200 % in the ${colorScheme} theme`, async ({ page }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
    await page.setViewportSize({ width: 600, height: 780 });
    await open(page);
    await choose(page);
    for (const control of [page.getByRole('radio', { name: 'Coller le texte' }), copy(page)]) {
      await control.scrollIntoViewIfNeeded();
      await expect(control).toBeInViewport({ ratio: 1 });
    }
    expect(await page.locator('main.content').evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  });
}
