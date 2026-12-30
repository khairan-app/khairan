// A contrast theme of Windows draws every background in one colour and takes the shadows away: what only they tell is drawn again,
// against the fake backend (mock.ts).
import { expect, test, type Locator, type Page } from '@playwright/test';

test.beforeEach(({ page }) => page.emulateMedia({ forcedColors: 'active' }));

const picture = (of: Locator) => of.screenshot({ animations: 'disabled' });

/** Whether anything of it is on the screen: its place looks otherwise without it. */
async function isDrawn(what: Locator): Promise<boolean> {
  const drawn = await picture(what);
  await what.evaluate((el: HTMLElement) => (el.style.opacity = '0'));
  const without = await picture(what);
  await what.evaluate((el: HTMLElement) => (el.style.opacity = ''));
  return !drawn.equals(without);
}

const outline = (of: Locator) => of.evaluate((el) => getComputedStyle(el).outlineStyle);

/** The first of the two is chosen, and is the one that is marked. */
async function isMarked(chosen: Locator, other: Locator) {
  await expect(chosen).toBeVisible();
  await expect(other).toBeVisible();
  expect([await outline(chosen), await outline(other)]).toEqual(['solid', 'none']);
}

const settings = (page: Page, section: string) => page.goto(`/#/settings?section=${section}`);

test('a switch is seen, and whether it is on', async ({ page }) => {
  await settings(page, 'updates');
  const one = page.getByRole('switch').first();
  expect(await isDrawn(one)).toBe(true);
  const before = await picture(one);
  await one.click();
  await one.blur();
  expect(before.equals(await picture(one)), 'on and off look the same').toBe(false);
});

test('the page, the section and the choice of a setting are marked', async ({ page }) => {
  await settings(page, 'profile');
  const link = (name: string) => page.getByRole('navigation', { name: 'Navigation principale' }).getByRole('link', { name, exact: true });
  await isMarked(link('Réglages'), link('Notes'));
  await isMarked(link('Profil'), link('Confidentialité'));
  const choice = (name: string) => page.getByRole('radio', { name, exact: true });
  await isMarked(choice('Auto'), choice('Sombre'));
});

test('the line that Enter opens is marked in the palette', async ({ page }) => {
  await page.goto('/#/today');
  // A key pressed before the page is drawn goes to nobody.
  await expect(page.getByRole('heading', { name: 'Aujourd’hui', exact: true })).toBeVisible();
  await page.keyboard.press('ControlOrMeta+k');
  const lines = page.getByRole('option');
  await isMarked(lines.nth(0), lines.nth(1));
  await page.keyboard.press('ArrowDown');
  await isMarked(lines.nth(1), lines.nth(0));
});

test('the levels of the sound and the dot of the listening are seen', async ({ page }) => {
  await page.goto('/#/live');
  await page.locator('main.content').getByRole('button', { name: 'Démarrer l’écoute' }).click();
  const microphone = page.getByRole('meter', { name: 'Micro', exact: true });
  await expect(microphone).toBeVisible();
  expect(await isDrawn(microphone.locator('.bars'))).toBe(true);
  expect(await isDrawn(page.locator('main.content .recdot'))).toBe(true);
});

test('the voices keep their colours in the speaking times', async ({ page }) => {
  await page.goto('/#/meetings/daily-cygne?tab=transcript');
  const times = page.getByRole('region', { name: /Temps de parole/ });
  await expect(times).toBeVisible();
  expect(await isDrawn(times.locator('.bar'))).toBe(true);
  expect(await isDrawn(times.locator('.dot').first())).toBe(true);
});

test('folded, the sidebar shows what stops the listening', async ({ page }) => {
  await page.goto('/#/live');
  await page.locator('main.content').getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await page.getByRole('button', { name: 'Replier la barre latérale' }).click();
  const stop = page.getByRole('navigation', { name: 'Navigation principale' }).getByRole('button', { name: 'Arrêter l’écoute' });
  expect(await isDrawn(stop.locator('.stopsq'))).toBe(true);
});

test('the quick panel and quick capture have an edge', async ({ page }) => {
  await page.goto('/#/tray');
  await expect(page.getByRole('button', { name: 'Démarrer l’écoute' })).toBeVisible();
  expect(await outline(page.locator('div.tray'))).toBe('solid');
  await page.goto('/capture.html');
  await expect(page.getByRole('textbox')).toBeVisible();
  expect(await outline(page.getByRole('main'))).toBe('solid');
});
