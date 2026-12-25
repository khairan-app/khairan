// The note editor's menus in a narrow window (#1344): they stay inside the content area, never
// under the sidebar, every part of a row picks it, and a long title is cut before the date and
// the lock.
import { expect, test, type Page } from '@playwright/test';

type Mock = { createMemo(title: string, body: string): number };

const LONG = 'Atelier des lanternes du quai nord, préparation de la grande parade de printemps avec les bénévoles';
const NARROW = { width: 860, height: 560 };
const WIDE = { width: 1200, height: 780 };

const main = (page: Page) => page.locator('main');
const tips = (page: Page) => page.locator('.cm-tooltip');
// The menu's own options: the screens have native `<select>` options too.
const options = (page: Page) => page.locator('.cm-tooltip-autocomplete').getByRole('option');

async function createNote(page: Page, title: string, body = '') {
  await page.goto('/#/notes');
  await expect(main(page).getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  await page.evaluate(([t, b]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo(t, b), [title, body]);
}

async function newNote(page: Page) {
  await page.evaluate(() => (window.location.hash = '#/notes/new'));
  const body = main(page).getByRole('textbox', { name: 'Texte de la note' });
  await expect(body).toBeFocused();
  return body;
}

/** Every open tooltip (menu and filter bar) lies inside the content area. */
async function expectInsideContent(page: Page) {
  await expect
    .poll(() =>
      page.evaluate(() => {
        const room = document.querySelector('main')!.getBoundingClientRect();
        const found = [...document.querySelectorAll('.cm-tooltip')].map((el) => el.getBoundingClientRect());
        if (!found.length) return ['no tooltip'];
        return found
          .filter((r) => r.left < room.left || r.right > room.right || r.top < room.top || r.bottom > room.bottom)
          .map((r) => `${r.left},${r.top} → ${r.right},${r.bottom} outside ${room.left},${room.top} → ${room.right},${room.bottom}`);
      }),
    )
    .toEqual([]);
}

test.describe('at the minimum window size', () => {
  test.use({ viewport: NARROW });

  test('a click on the left of a suggestion cites the note, not the sidebar underneath', async ({ page }) => {
    await createNote(page, LONG);
    const body = await newNote(page);
    await page.keyboard.type('[[lanternes');
    const option = page.getByRole('option', { name: /Atelier des lanternes/ });
    await expect(option).toBeVisible();
    await expectInsideContent(page);
    const url = page.url();
    const box = (await option.boundingBox())!;
    await page.mouse.click(box.x + 8, box.y + box.height / 2);
    await expect(body.locator('.cm-ref-title')).toHaveText(LONG);
    // The note created by the typing is still the one on screen.
    await expect(page).toHaveURL(/#\/notes\/\d+$/);
    expect(url).toMatch(/#\/notes\//);
  });

  test('a long title is cut, the date and the lock of a confidential note stay visible', async ({ page }) => {
    await createNote(page, LONG, 'Voir [Point individuel](steno:meeting/one-on-one-thomas).');
    await newNote(page);
    await page.keyboard.type('[[lanternes');
    const option = page.getByRole('option', { name: /Atelier des lanternes/ });
    await expect(option).toBeVisible();
    await expectInsideContent(page);
    const row = (await option.boundingBox())!;
    const list = (await page.locator('.cm-tooltip-autocomplete > ul').boundingBox())!;
    for (const part of [option.locator('.cm-completionDetail'), option.getByRole('img', { name: 'Confidentiel' })]) {
      const box = (await part.boundingBox())!;
      expect(box.width).toBeGreaterThan(0);
      expect(box.x + box.width).toBeLessThanOrEqual(Math.min(row.x + row.width, list.x + list.width));
    }
    const cut = await option.locator('.cm-completionLabel').evaluate((el) => ({
      cut: el.scrollWidth > el.clientWidth,
      ellipsis: getComputedStyle(el).textOverflow,
    }));
    expect(cut).toEqual({ cut: true, ellipsis: 'ellipsis' });
    // The date is whole.
    expect(await option.locator('.cm-completionDetail').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  });
});

for (const size of [WIDE, NARROW]) {
  test.describe(`menus at ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });

    for (const collapsed of [false, true]) {
      test(`/, @ and [[ stay inside the content, sidebar ${collapsed ? 'collapsed' : 'open'}`, async ({ page }) => {
        await createNote(page, LONG);
        if (collapsed) {
          await page.getByRole('button', { name: 'Replier la barre latérale' }).click();
          await expect(page.getByRole('button', { name: 'Afficher la barre latérale' })).toBeVisible();
        }
        const body = await newNote(page);
        for (const typed of ['/', '@', '[[']) {
          await page.keyboard.press('ControlOrMeta+a');
          await page.keyboard.type(typed);
          await expect(options(page).first()).toBeVisible();
          await expectInsideContent(page);
          await page.keyboard.press('Escape');
          await expect(tips(page)).toHaveCount(0);
        }
        // Near the bottom of the window, the menu opens above the line.
        await page.keyboard.press('ControlOrMeta+a');
        for (let i = 0; i < 40; i++) await page.keyboard.press('Enter');
        await page.keyboard.type('[[');
        await expect(options(page).first()).toBeVisible();
        await expectInsideContent(page);
        const menu = (await page.locator('.cm-tooltip-autocomplete').boundingBox())!;
        const line = (await body.locator('.cm-line').last().boundingBox())!;
        expect(menu.y + menu.height).toBeLessThanOrEqual(line.y + 1);
      });
    }

    test('the meeting notepad and the live notes keep their menu inside the content', async ({ page }) => {
      await page.goto('/#/meetings/daily-cygne');
      await main(page).locator('#notes-title, section:has(h2#notes-title)').first().scrollIntoViewIfNeeded();
      const fold = main(page).getByRole('heading', { name: /Mes notes/ }).getByRole('button');
      if ((await fold.getAttribute('aria-expanded')) === 'false') await fold.click();
      const notepad = main(page).getByRole('textbox', { name: 'Notes de la réunion' });
      await notepad.click();
      await page.keyboard.press('ControlOrMeta+End');
      await page.keyboard.press('Enter');
      await page.keyboard.type('@');
      await expect(options(page).first()).toBeVisible();
      await expectInsideContent(page);

      await page.goto('/#/live');
      await page.getByRole('navigation').getByRole('button', { name: 'Démarrer l’écoute' }).click();
      const live = main(page).getByRole('textbox', { name: 'Notes de la réunion' });
      await live.click();
      await page.keyboard.type('@');
      await expect(options(page).first()).toBeVisible();
      await expectInsideContent(page);
    });
  });
}
