// Room for the transcript on the Live screen at the window's default size, 1200×780 (#1283), against
// the fake backend. Listening, with the reminder to tell the participants shown.
import { expect, test, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main.content');
const DEFAULT = { width: 1200, height: 780 };
const MINIMUM = { width: 860, height: 560 };
const HINT = 'Pour arrêter : bouton, ⌃⌥S, ou dites « Khairan, arrête l’écoute »';

async function listen(page: Page, size = DEFAULT) {
  await page.setViewportSize(size);
  await page.goto('/#/live');
  await main(page).getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await expect(main(page).getByText('Prévenez les participants que la réunion est transcrite.')).toBeVisible();
  await expect(main(page).locator('li.seg').first()).toBeVisible({ timeout: 20_000 });
}

/** Top of the first sentence's text, in the window, whatever the transcript has scrolled. */
const firstSentenceTop = (page: Page) =>
  main(page).locator('li.seg .text').first().evaluate((el) => el.getBoundingClientRect().top + el.closest('.scroll')!.scrollTop);

test('default window: the first sentence starts in the upper part', async ({ page }) => {
  await listen(page);
  expect(await firstSentenceTop(page)).toBeLessThanOrEqual(300);
});

test('« Conserver l’audio » is one line; turned on, it says to tell the participants', async ({ page }) => {
  await listen(page);
  const live = main(page);
  const explanation = live.getByText(/Informez les participants que la réunion est enregistrée/);
  await expect(explanation).toBeHidden();
  await live.getByRole('switch', { name: /Conserver l’audio de la réunion/ }).check();
  await expect(explanation).toBeInViewport({ ratio: 1 });
});

test('turning « Conserver l’audio » on does not move the title, and says it once', async ({ page }) => {
  await listen(page);
  const live = main(page);
  const title = live.getByRole('heading', { level: 1 });
  const before = (await title.boundingBox())!;
  await live.getByRole('switch', { name: /Conserver l’audio de la réunion/ }).check();
  const kept = live.getByText('Audio conservé', { exact: true });
  await expect(kept).toBeVisible();
  await expect(kept).toHaveCount(1);
  await expect(kept).toHaveAttribute('title', 'L’audio de cette réunion est conservé sur cet ordinateur à la fin de l’écoute.');
  expect(await title.boundingBox()).toEqual(before);
});

test('how to stop is the stop button’s description, shown when the keyboard reaches it', async ({ page }) => {
  await listen(page);
  const stop = main(page).getByRole('button', { name: 'Arrêter l’écoute' });
  await expect(stop).toHaveAccessibleDescription(HINT);
  const hint = main(page).getByText(HINT, { exact: true });
  await expect(hint).toBeHidden();
  // Reached with Tab itself, from the button before it.
  await main(page).getByRole('button', { name: 'Contexte', exact: true }).focus();
  await page.keyboard.press('Tab');
  await expect(stop).toBeFocused();
  await expect(hint).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(hint).toBeHidden();
  await expect(stop).toBeFocused();
});

test('minimum window: the controls of the meeting are in the window', async ({ page }) => {
  await listen(page, MINIMUM);
  const live = main(page);
  for (const control of [
    live.getByRole('button', { name: 'Arrêter l’écoute' }),
    live.getByRole('button', { name: 'Pause', exact: true }),
    live.getByRole('button', { name: 'Couper mon micro' }),
    live.getByRole('button', { name: 'Maintenir pour un aparté' }),
    live.getByRole('switch', { name: 'Confidentielle' }),
  ]) await expect(control).toBeInViewport({ ratio: 0.99 });
});

const notes = (page: Page) => main(page).getByRole('region', { name: 'Notes de la réunion' });
const editor = (page: Page) => main(page).getByRole('textbox', { name: 'Notes de la réunion' });
const question = (page: Page) => main(page).getByLabel('Demander à Khairan');

/** Types six lines and checks that they are all on screen at once, inside the text area. */
async function expectSixLines(page: Page) {
  await editor(page).click();
  await page.keyboard.press('ControlOrMeta+a');
  for (let i = 1; i <= 6; i++) {
    if (i > 1) await page.keyboard.press('Enter');
    await page.keyboard.type(`Point ${i}`);
  }
  for (let i = 1; i <= 6; i++) await expect(notes(page).locator('.cm-line', { hasText: `Point ${i}` })).toBeInViewport({ ratio: 1 });
  // Without scrolling the text area at all.
  expect(await notes(page).locator('.cm-scroller').evaluate((el) => el.scrollTop)).toBe(0);
}

async function askOne(page: Page, text: string) {
  await question(page).fill(text);
  await question(page).press('Enter');
  const card = main(page).locator('article.req', { hasText: text });
  await expect(card.getByText('Terminée', { exact: true })).toBeVisible({ timeout: 30_000 });
  return card;
}

test('default window: the notes show six lines, and the question field is at the bottom', async ({ page }) => {
  await listen(page);
  await expectSixLines(page);
  const column = (await main(page).getByRole('complementary', { name: 'Demandes à Khairan' }).boundingBox())!;
  const form = (await main(page).locator('form.ask').boundingBox())!;
  expect(column.y + column.height - (form.y + form.height)).toBeLessThanOrEqual(2);
});

test('default window: an empty list of requests takes one line', async ({ page }) => {
  await listen(page);
  const empty = main(page).getByText('Aucune demande pour l’instant.').locator('xpath=ancestor::div[contains(@class,"feed")]');
  expect((await empty.boundingBox())!.height).toBeLessThanOrEqual(34);
});

test('default window: with requests, the notes keep six lines and the last answer is in view', async ({ page }) => {
  await listen(page);
  await askOne(page, 'cherche le runbook de ms-pricing');
  const last = await askOne(page, 'cherche le ticket APP-1260');
  await expect(last.getByRole('button', { name: /Afficher la réponse/ })).toBeInViewport({ ratio: 1 });
  await expect(question(page)).toBeInViewport({ ratio: 1 });
  await expectSixLines(page);
  // With the message of the ended call on top of the reminder, too.
  await page.evaluate(() => (window as unknown as { __stenoMock: { call(app: string | null): boolean } }).__stenoMock.call(null));
  await expect(main(page).getByText('L’appel est terminé. Khairan écoute toujours.')).toBeVisible();
  await expect(last.getByRole('button', { name: /Afficher la réponse/ })).toBeInViewport({ ratio: 1 });
  await expect(question(page)).toBeInViewport({ ratio: 1 });
  await expectSixLines(page);
});

test('the notes’ toolbar stays in place with the focus and new requests, and the text is kept', async ({ page }) => {
  await listen(page);
  const bar = notes(page).getByRole('toolbar', { name: 'Mise en forme' });
  const before = (await bar.boundingBox())!;
  const same = async () => expect(await bar.boundingBox()).toEqual(before);
  await editor(page).click();
  await page.keyboard.type('Devis promis vendredi');
  await same();
  await editor(page).blur();
  await same();
  await askOne(page, 'cherche le runbook de ms-pricing');
  await same();
  // Kept across the narrow layout and back: the editor is not unmounted.
  await editor(page).evaluate((el) => (el.dataset.kept = '1'));
  await page.setViewportSize(MINIMUM);
  await page.setViewportSize(DEFAULT);
  await expect(editor(page)).toHaveAttribute('data-kept', '1');
  await expect(editor(page)).toContainText('Devis promis vendredi');
});
