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
