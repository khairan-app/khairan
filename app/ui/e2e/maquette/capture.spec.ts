// The quick capture window (#1179, `capture.html`, 440×320) against the fake backend: written and
// saved with the keyboard alone, the draft kept by Escape, in French and English, light and dark,
// with nothing cut.
import { expect, test, type Page } from '@playwright/test';

test.use({ viewport: { width: 440, height: 320 } });

/** What the page asked of the window (`capture_window`), as the fake backend tells it. */
async function open(page: Page, query = '') {
  await page.addInitScript(() => {
    const asked: string[] = [];
    (window as unknown as { asked: string[] }).asked = asked;
    window.addEventListener('khairan:capture-window', (e) => asked.push((e as CustomEvent<string>).detail));
  });
  // The fake backend's settings say French, whatever the browser's language: English is chosen in
  // the settings, as a user would.
  if (await page.evaluate(() => navigator.language === 'en-US')) {
    await page.goto('/#/settings?section=profile');
    await page.getByLabel('Langue').selectOption('en');
    await page.getByRole('button', { name: 'Enregistrer' }).click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  }
  await page.goto(`/capture.html${query}`);
  await page.reload();
  // The app shows the window only once it says so.
  await expect.poll(() => asked(page)).toEqual(['ready']);
  await expect(page.getByRole('textbox')).toBeFocused();
}
const asked = (page: Page) => page.evaluate(() => (window as unknown as { asked: string[] }).asked);

/** Every control shows whole, and the window has nothing to scroll. */
async function nothingCut(page: Page) {
  for (const control of await page.locator('main button, main textarea, main input, main kbd').all()) {
    await expect(control).toBeInViewport({ ratio: 0.99 });
    expect(await control.evaluate((el) => el.tagName === 'TEXTAREA' || el.scrollWidth <= el.clientWidth + 1), await control.innerText()).toBe(true);
  }
  expect(await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)).toBeLessThanOrEqual(0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
}

const LANGUAGES = [
  { locale: 'fr-FR', day: 'Note du jour', fresh: 'Nouvelle note', dayField: 'Ajouter à la note du jour…', newField: 'Écrire une nouvelle note…', noProject: 'Sans projet', confidential: 'Confidentielle', save: 'Enregistrer', erase: 'Effacer', undo: 'Rétablir', meeting: 'Réunion confidentielle en cours', meetingProject: 'Projet de la réunion' },
  { locale: 'en-US', day: 'Today’s note', fresh: 'New note', dayField: 'Add to today’s note…', newField: 'Write a new note…', noProject: 'No project', confidential: 'Confidential', save: 'Save', erase: 'Clear', undo: 'Undo', meeting: 'Confidential meeting in progress', meetingProject: 'Meeting’s project' },
] as const;

for (const l of LANGUAGES) {
  for (const colorScheme of ['light', 'dark'] as const) {
    test.describe(`${l.locale}, ${colorScheme}`, () => {
      test.use({ locale: l.locale, colorScheme });

      test('a line for the note of the day, with the keyboard alone', async ({ page }) => {
        await open(page);
        await expect(page.getByRole('radio', { name: l.day, exact: true })).toBeChecked();
        const field = page.getByRole('textbox', { name: l.dayField });
        await page.keyboard.type('Rappeler le fournisseur');
        await page.keyboard.press('Enter');
        await page.keyboard.type('avant jeudi');
        await expect(field).toHaveValue('Rappeler le fournisseur\navant jeudi');
        await nothingCut(page);
        await page.keyboard.press('ControlOrMeta+Enter');
        await expect(field).toHaveValue('');
        await expect.poll(() => asked(page)).toEqual(['ready', 'close']);
      });

      test('a new note with its project and « Confidentielle », with the keyboard alone', async ({ page }) => {
        await open(page);
        await page.keyboard.press('Shift+Tab');
        await expect(page.getByRole('radio', { name: l.day, exact: true })).toBeFocused();
        await page.keyboard.press('ArrowRight');
        await expect(page.getByRole('radio', { name: l.fresh, exact: true })).toBeChecked();
        await page.keyboard.press('Tab');
        await expect(page.getByRole('textbox', { name: l.newField })).toBeFocused();
        await page.keyboard.type('Plan de la semaine');
        await page.keyboard.press('Tab');
        await page.keyboard.press('Enter');
        const list = page.getByRole('radiogroup').nth(1);
        await expect(list.getByRole('radio', { name: l.noProject })).toBeFocused();
        for (const box of [list]) await expect(box).toBeInViewport({ ratio: 0.99 });
        await page.keyboard.press('ArrowDown');
        await page.keyboard.press('Enter');
        await expect(list).toHaveCount(0);
        await page.keyboard.press('Tab');
        const confidential = page.getByRole('switch', { name: l.confidential });
        await expect(confidential).toBeFocused();
        await page.keyboard.press('Space');
        await expect(confidential).toBeChecked();
        await nothingCut(page);
        await page.keyboard.press('ControlOrMeta+Enter');
        await expect.poll(() => asked(page)).toEqual(['ready', 'close']);
      });

      test('Escape keeps the text; the next opening shows it, erasable and recoverable', async ({ page }) => {
        await open(page);
        await page.keyboard.type('Une idée à garder');
        await page.keyboard.press('Escape');
        await expect.poll(() => asked(page)).toEqual(['ready', 'close']);
        await page.reload();
        const field = page.getByRole('textbox');
        await expect(field).toHaveValue('Une idée à garder');
        await nothingCut(page);
        await page.getByRole('button', { name: l.erase, exact: true }).press('Enter');
        await expect(field).toHaveValue('');
        await expect(field).toBeFocused();
        await nothingCut(page);
        await page.getByRole('button', { name: l.undo, exact: true }).press('Enter');
        await expect(field).toHaveValue('Une idée à garder');
      });

      test('during a confidential meeting: a confidential new note, and why', async ({ page }) => {
        await open(page, '?liveMeeting=confidential');
        await expect(page.getByRole('radio', { name: l.fresh, exact: true })).toBeChecked();
        await expect(page.getByRole('switch', { name: l.confidential })).toBeChecked();
        await expect(page.getByRole('status').filter({ hasText: l.meeting })).toBeVisible();
        await expect(page.getByRole('button', { name: l.meetingProject })).toBeVisible();
        // The longest content: the reason, the options, a kept draft and « Effacer ».
        await page.keyboard.type('Chiffre à ne pas répéter');
        await nothingCut(page);
        await page.reload();
        await expect(page.getByRole('button', { name: l.erase, exact: true })).toBeVisible();
        await nothingCut(page);
      });
    });
  }
}

test('a failure keeps the text and says why', async ({ page }) => {
  await open(page);
  await page.getByRole('radio', { name: 'Nouvelle note' }).click();
  // Larger than a note may be.
  await page.getByRole('textbox').fill('a'.repeat(1_100_000));
  await page.keyboard.press('ControlOrMeta+Enter');
  await expect(page.getByRole('alert')).toBeVisible();
  await expect(page.getByRole('textbox')).toHaveValue(/^aaa/);
  expect(await asked(page)).toEqual(['ready']);
});

test('the menu bar panel opens it', async ({ page }) => {
  await page.addInitScript(() => {
    window.addEventListener('khairan:capture-window', (e) => (document.title = (e as CustomEvent<string>).detail));
  });
  // The panel's real size: the link pushes nothing out of it.
  await page.setViewportSize({ width: 360, height: 540 });
  await page.goto('/#/tray');
  for (const name of ['Écrire une note', 'Réglages', 'Ouvrir Khairan']) {
    await expect(page.getByRole('button', { name })).toBeInViewport({ ratio: 0.99 });
  }
  await page.getByRole('button', { name: 'Écrire une note' }).click();
  await expect(page).toHaveTitle('open');
});
