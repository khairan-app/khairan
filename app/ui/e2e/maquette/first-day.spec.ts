// The first day on the home screen (#1317): the start card, against the fake backend emptied of its
// demo meetings and notes through its own test helpers.
import { expect, test, type Page } from '@playwright/test';

type Mock = {
  invokeNow: (cmd: string, args?: Record<string, unknown>) => unknown;
  permission: (kind: 'calendar', value: 'unknown') => void;
  callCount: (cmd: string) => number;
};

const main = (page: Page) => page.locator('main');
const card = (page: Page) => main(page).getByRole('region', { name: 'Pour commencer' });
const capture = (page: Page) => main(page).getByRole('textbox', { name: 'Ajouter à la note du jour…' });

/** Leaves the screen and comes back, as a new visit (the fake backend keeps its state). */
async function visitAgain(page: Page) {
  await page.goto('/#/meetings');
  await expect(main(page).getByRole('heading', { name: 'Réunions', level: 1 })).toBeVisible();
  await page.goto('/#/today');
}

async function openEmpty(page: Page) {
  await page.clock.install({ time: new Date('2026-11-26T11:40:00+01:00') });
  await page.goto('/#/today');
  await expect(main(page).getByRole('list', { name: 'La journée' }).locator('> li').first()).toBeVisible();
  await expect(card(page)).toHaveCount(0);
  await page.evaluate(() => {
    const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
    const meetings = mock.invokeNow('list_meetings', { filter: { limit: 5000 } }) as { id: string; status: string }[];
    mock.invokeNow('delete_meetings', { ids: meetings.map((m) => m.id) });
    const notes = mock.invokeNow('list_memo_summaries', { filter: { limit: 200 } }) as { memos: { id: number }[] };
    mock.invokeNow('delete_memos', { ids: notes.memos.map((m) => m.id) });
    mock.permission('calendar', 'unknown');
  });
  await expect(card(page)).toBeVisible(); // without a reload
  await visitAgain(page);
  await expect(card(page)).toBeVisible();
}

/** Focuses a button of the card and presses Enter, as a keyboard user does. */
async function press(page: Page, name: string) {
  const button = card(page).getByRole('button', { name, exact: true });
  await button.focus();
  await expect(button).toBeFocused();
  await page.keyboard.press('Enter');
}

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test.describe(`${size.width}×${size.height}`, () => {
    test.use({ viewport: size });
    test.beforeEach(async ({ page }) => openEmpty(page));

    test('the card takes the width of the screen, without the empty rail', async ({ page }) => {
      await expect(main(page).getByRole('heading', { level: 2 })).toHaveText(['Pour commencer', 'La journée']);
      const width = async (l: ReturnType<typeof card>) => (await l.boundingBox())!.width;
      expect(await width(main(page).getByRole('region', { name: 'La journée' }))).toBeCloseTo(await width(capture(page).locator('..')), 0);
      const overflow = await main(page).locator('.page').evaluate((e) => e.scrollWidth - e.clientWidth);
      expect(overflow).toBe(0);
    });

    test('the keyboard goes through the entries in order', async ({ page }) => {
      await capture(page).focus();
      // The choice beside the field (#1178) comes first: one stop for its two options.
      await page.keyboard.press('Tab');
      await expect(main(page).getByRole('radio', { name: 'Note du jour' })).toBeFocused();
      for (const name of ['Masquer', 'Voir un exemple de réunion', 'Écrire une note', 'Écouter une réunion', 'Importer un enregistrement…', 'Importer une transcription…', 'Afficher les réunions de mon calendrier']) {
        await page.keyboard.press('Tab');
        await expect(card(page).getByRole('button', { name, exact: true })).toBeFocused();
      }
    });

    test('a first note: the cursor goes to the field, and the card leaves once it exists', async ({ page }) => {
      await press(page, 'Écrire une note');
      await expect(capture(page)).toBeFocused();
      await page.keyboard.type('Penser au budget');
      await page.keyboard.press('Enter');
      // A line of the note of the day (#1178): on this screen, in its card.
      const dayNote = main(page).locator('a[data-day-note]');
      await expect(dayNote).toContainText('Penser au budget');
      await expect(card(page)).toHaveCount(0);
      await visitAgain(page);
      await expect(dayNote).toContainText('Penser au budget');
      await expect(card(page)).toHaveCount(0);
    });

    test('listening: opens « En direct » without starting', async ({ page }) => {
      await press(page, 'Écouter une réunion');
      await expect(page).toHaveURL(/#\/live$/);
      await expect(main(page).getByRole('button', { name: 'Démarrer l’écoute' })).toBeVisible();
      expect(await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.callCount('start_meeting'))).toBe(0);
    });

    for (const [name, title] of [
      ['Importer un enregistrement…', /enregistrement/i],
      ['Importer une transcription…', /transcription/i],
    ] as const) {
      test(`« ${name} » opens the existing import`, async ({ page }) => {
        await press(page, name);
        await expect(page.getByRole('dialog', { name: title })).toBeVisible();
      });
    }

    test('the calendar is asked for on the click, then its entry leaves', async ({ page }) => {
      const asked = () => page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.callCount('request_permission'));
      expect(await asked()).toBe(0);
      await press(page, 'Afficher les réunions de mon calendrier');
      expect(await asked()).toBe(1);
      await page.clock.runFor(2500);
      await expect(card(page).getByRole('button', { name: 'Afficher les réunions de mon calendrier' })).toHaveCount(0);
      await expect(card(page).getByRole('button', { name: 'Écrire une note' })).toBeFocused();
    });

    test('« Masquer » hides it for good and leaves the focus on the capture field', async ({ page }) => {
      await press(page, 'Masquer');
      await expect(card(page)).toHaveCount(0);
      await expect(capture(page)).toBeFocused();
      await visitAgain(page);
      await expect(capture(page)).toBeVisible();
      await expect(main(page).getByRole('region', { name: 'La journée' })).toBeVisible();
      await expect(card(page)).toHaveCount(0);
    });
  });
}
