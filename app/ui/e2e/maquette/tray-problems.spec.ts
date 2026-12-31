// The quick panel at its usual height, with something wrong to tell (#1720): the messages, the hint and the buttons. With the
// scrollbars that a browser under test hides: they take their width in the app, and would move what is beside them.
import { expect, test, type Page } from '@playwright/test';
import { LONGEST, tellProblems } from './listening-problems';

test.use({
  viewport: { width: 360, height: 540 },
  launchOptions: async ({ launchOptions }, use) => use({ ...launchOptions, ignoreDefaultArgs: ['--hide-scrollbars'] }),
});

const whole = { ratio: 1 };
const messages = (page: Page) => page.locator('.now p.told, .now p.err');
const buttons = (page: Page) => page.locator('.now .ctl > *').evaluateAll((all) => all.map((el) => JSON.stringify(el.getBoundingClientRect())));

/** A meeting is listened to, with the reminder of consent above the buttons. */
async function listen(page: Page, lang: 'fr' | 'en') {
  if (lang === 'en') {
    await page.goto('/#/settings?section=profile');
    await page.getByLabel('Langue').selectOption('en');
    // Reloading before the save has landed would lose it.
    await expect(page.locator('[data-save-status]')).toHaveText('Saved');
    await page.goto('/#/tray');
    await page.reload();
  } else await page.goto('/#/tray');
  await page.getByRole('button', { name: /^(Démarrer l’écoute|Start listening)$/ }).click();
  await expect(page.getByRole('button', { name: /^(Copier le message|Copy message)$/ })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', lang);
}

for (const lang of ['fr', 'en'] as const) {
  // Nothing has to be scrolled to read them, and the buttons stay where they were: a click must not land beside.
  for (const which of ['both', 'alone'] as const) {
    test(`in ${lang}, longest messages (${which}): read whole without scrolling, and no button moves`, async ({ page }) => {
      await listen(page, lang);
      const before = await buttons(page);
      expect(before).toHaveLength(4);
      await tellProblems(page, LONGEST[lang][which]);
      await expect(page.locator('.now p.err')).toBeVisible();
      for (const message of await messages(page).all()) await expect(message).toBeInViewport(whole);
      await expect(page.locator('.now .stophint')).toHaveCount(1);
      expect(await buttons(page)).toEqual(before);
    });
  }

  test(`in ${lang}, one short message: how to stop is still read without scrolling`, async ({ page }) => {
    await listen(page, lang);
    await tellProblems(page, LONGEST[lang].short);
    await expect(page.locator('.now p.err')).toBeVisible();
    await expect(page.locator('.now .stophint')).toBeInViewport(whole);
  });
}

// A mouse without a wheel has a bar to hold, whose room is taken from the margin.
test('a thin scrollbar says that there is more below, without narrowing what is above', async ({ page }) => {
  await listen(page, 'fr');
  const card = () => page.locator('.now').boundingBox();
  const before = await card();
  await tellProblems(page, LONGEST.fr.both);
  await expect(page.locator('.now p.err')).toBeVisible();
  expect(await page.locator('.middle').evaluate((el: HTMLElement) => el.offsetWidth - el.clientWidth)).toBe(10);
  expect((await card())!.width).toBe(before!.width);
});
