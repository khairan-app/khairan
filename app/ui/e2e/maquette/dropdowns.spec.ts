// The drop-down lists of the tight rows look like the other ones: the app's chevron, not the
// browser's arrow (#1288), against the fake backend (mock.ts).
import { expect, test, type Locator, type Page } from '@playwright/test';

const nav = (page: Page) => page.getByRole('navigation', { name: 'Navigation principale' });

/** Each list, how to reach it, and the room its arrow and padding took next to the name before. */
const LISTS: { name: string; before: number; open: (page: Page) => Promise<Locator> }[] = [
  {
    name: 'project of a note',
    before: 20.2,
    open: async (page) => {
      await page.goto('/#/notes/1');
      return page.getByRole('combobox', { name: 'Projet de la note' });
    },
  },
  {
    name: 'folder of a note',
    before: 20.2,
    open: async (page) => {
      await page.goto('/#/notes');
      await nav(page).getByRole('treeitem', { name: /^Sans projet/ }).click();
      await nav(page).getByRole('button', { name: 'Nouveau dossier', exact: true }).click();
      const dialog = page.getByRole('dialog', { name: 'Nouveau dossier dans « Sans projet »' });
      await dialog.getByRole('textbox').fill('Lectures');
      await dialog.getByRole('button', { name: 'Créer' }).click();
      // In-app navigation: a reload would lose the fake backend's folder.
      await page.evaluate(() => (location.hash = '#/notes/2'));
      return page.getByRole('combobox', { name: 'Dossier de la note' });
    },
  },
  {
    name: 'project of a meeting',
    before: 20.8,
    open: async (page) => {
      await page.goto('/#/meetings/daily-cygne');
      return page.locator('main.content').getByRole('combobox', { name: 'Projet de la réunion' });
    },
  },
  {
    name: 'project of the live screen',
    before: 16.3,
    open: async (page) => {
      await page.goto('/#/live');
      await page.locator('main.content').getByRole('button', { name: 'Démarrer l’écoute' }).click();
      // The status line's one: the list of the screen before listening has the same name.
      return page.locator('.projchip').getByRole('combobox', { name: 'Projet de la réunion' });
    },
  },
  {
    name: 'playback speed',
    before: 26.2,
    open: async (page) => {
      await page.goto('/#/meetings/daily-cygne');
      return page.getByRole('combobox', { name: 'Vitesse de lecture' });
    },
  },
];

const look = (list: Locator) =>
  list.evaluate((el) => {
    const s = getComputedStyle(el);
    return { appearance: s.appearance, image: s.backgroundImage };
  });

/** Width the list takes beyond its longest choice. */
const overhead = (list: Locator) =>
  list.evaluate((el: HTMLSelectElement) => {
    const s = getComputedStyle(el);
    const probe = el.cloneNode(false) as HTMLSelectElement;
    const option = new Option('MMMMMMMMMMMMMMMM');
    probe.append(option);
    probe.style.cssText = 'width:auto;max-width:none;flex:none;min-width:0';
    el.parentElement!.append(probe);
    const pen = document.createElement('canvas').getContext('2d')!;
    pen.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`;
    const extra = probe.getBoundingClientRect().width - pen.measureText(option.text).width;
    probe.remove();
    return extra;
  });

for (const { name, before, open } of LISTS) {
  test(`${name}: the app's chevron, on hover and in forced colours too, without taking the name's room`, async ({ page }) => {
    const list = await open(page);
    await expect(list).toBeVisible();
    const chevron = { appearance: 'none', image: expect.stringContaining('data:image/svg+xml') };
    expect(await look(list)).toEqual(chevron);
    // Half a pixel for the text measure, which differs between the canvas and the list with some fonts.
    expect(await overhead(list)).toBeLessThanOrEqual(before + 0.5);
    const size = (await list.boundingBox())!;
    expect(Math.min(size.width, size.height), 'the click target').toBeGreaterThanOrEqual(24);
    await list.hover();
    expect(await look(list)).toEqual(chevron);
    await page.emulateMedia({ forcedColors: 'active' });
    expect(await look(list)).toEqual(chevron);
  });
}

test('project of a meeting: a long name leaves the chevron and the link in the narrow column', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await page.goto('/#/meetings/daily-cygne');
  const list = page.locator('main.content').getByRole('combobox', { name: 'Projet de la réunion' });
  await list.evaluate((el: HTMLSelectElement) => {
    el.selectedOptions[0].text = 'Refonte du portail des adhérents et des inscriptions';
  });
  const column = (await page.locator('main.content .row.meta.wrap').boundingBox())!;
  for (const control of [list, page.locator('main.content').getByRole('link', { name: 'Ouvrir le projet' })]) {
    const box = (await control.boundingBox())!;
    expect(box.x + box.width).toBeLessThanOrEqual(column.x + column.width + 0.5);
  }
});
