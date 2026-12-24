// The « Importer » button of the meeting list (#1256): one menu for the four ways to bring a meeting
// in, each entry with its full text, and a header that fits the narrow list.
import { expect, test, type Page } from '@playwright/test';

const header = (page: Page) => page.getByRole('region', { name: /^(Liste des réunions|Meeting list)$/ }).locator('header');
const importButton = (page: Page) => header(page).getByRole('button', { name: /^(Importer|Import)$/ });

const ENTRIES = [
  { name: 'Un enregistrement audio ou vidéo…', dialog: 'Importer un enregistrement' },
  { name: 'Une transcription (VTT, SRT, texte, Markdown)…', dialog: 'Importer une transcription' },
  { name: 'Un dossier de transcriptions ou un export Granola…', dialog: 'Importer des transcriptions' },
  { name: 'Un fichier Khairan (.khairan, .zip)…', dialog: null },
];

test('the menu holds the four imports, each with its text and icon', async ({ page }) => {
  await page.goto('/#/meetings');
  await expect(importButton(page)).toHaveAttribute('aria-haspopup', 'menu');
  await expect(importButton(page)).toHaveAttribute('aria-expanded', 'false');
  await importButton(page).click();
  await expect(importButton(page)).toHaveAttribute('aria-expanded', 'true');
  const items = page.getByRole('menu', { name: 'Importer' }).getByRole('menuitem');
  await expect(items).toHaveText(ENTRIES.map((e) => e.name));
  for (const item of await items.all()) {
    await expect(item).toBeEnabled();
    await expect(item.locator('svg')).toHaveCount(1);
  }
});

for (const { name, dialog } of ENTRIES) {
  test(`« ${name} » starts its import`, async ({ page }) => {
    await page.goto('/#/meetings');
    await importButton(page).click();
    const item = page.getByRole('menuitem', { name, exact: true });
    if (dialog) {
      await item.click();
      await expect(page.getByRole('dialog', { name: dialog })).toBeVisible();
    } else {
      const [chooser] = await Promise.all([page.waitForEvent('filechooser'), item.click()]);
      expect(await chooser.element().getAttribute('accept')).toContain('.zip');
    }
    await expect(page.getByRole('menu')).toHaveCount(0);
  });
}

test('keyboard: Enter, Space and the down arrow open the menu, Escape gives the focus back', async ({ page }) => {
  await page.goto('/#/meetings');
  for (const key of ['Enter', 'Space', 'ArrowDown']) {
    await importButton(page).focus();
    await page.keyboard.press(key);
    await expect(page.getByRole('menuitem', { name: ENTRIES[0].name, exact: true })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(0);
    await expect(importButton(page)).toBeFocused();
  }
});

/** The fake backend's settings say French: English is chosen in the settings, as a user would. */
async function meetings(page: Page, lang: 'fr' | 'en') {
  if (lang === 'en') {
    await page.goto('/#/settings?section=profile');
    await page.getByLabel('Langue').selectOption('en');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    // Reloading before the save has landed would lose it.
    await expect(page.locator('[data-save-status]')).toHaveText('Saved');
    await page.goto('/#/meetings');
    await page.reload();
  } else await page.goto('/#/meetings');
  await expect(page.locator('html')).toHaveAttribute('lang', lang);
}

for (const lang of ['fr', 'en'] as const) {
  for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
    test(`header in ${lang} at ${size.width}×${size.height}: title, « Filtres » then « Importer » on one line`, async ({ page }) => {
      await page.setViewportSize(size);
      await meetings(page, lang);
      const title = header(page).getByRole('heading', { level: 1 });
      const filters = header(page).getByRole('button', { name: /^(Filtres|Filters)$/ });
      await expect(importButton(page)).toHaveText(lang === 'fr' ? 'Importer' : 'Import');
      const pane = (await header(page).boundingBox())!;
      const [t, f, i] = [(await title.boundingBox())!, (await filters.boundingBox())!, (await importButton(page).boundingBox())!];
      expect(t.x + t.width, '« Filtres » after the title').toBeLessThanOrEqual(f.x);
      expect(f.x + f.width, '« Importer » after « Filtres »').toBeLessThanOrEqual(i.x);
      expect(i.x + i.width, '« Importer » inside the list').toBeLessThanOrEqual(pane.x + pane.width);
      // One line: nothing wraps in the title or in a button.
      for (const part of [title, filters, importButton(page)]) expect((await part.boundingBox())!.height).toBeLessThan(34);
      expect(await title.evaluate((el) => el.scrollWidth <= el.clientWidth), 'the title is whole').toBe(true);
      await importButton(page).click();
      // Takes the panels that clip the menu into account.
      await expect(page.getByRole('menu')).toBeInViewport({ ratio: 0.99 });
    });
  }
}
