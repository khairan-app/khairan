// No text under 12 px (#1264): what `window-sizes.spec.ts` does not open. Its screens are checked
// there, with the same measure (`text-audit.ts`), in both languages and at both window sizes.
import fs from 'node:fs';
import { expect, test, webkit, type Page } from '@playwright/test';
import { smallText } from './text-audit';

// The fake backend's meetings have fixed hours.
test.beforeEach(async ({ page }) => {
  await page.clock.install({ time: new Date('2026-11-26T11:40:00+01:00') });
});
test.use({ viewport: { width: 1200, height: 780 } });

const main = (page: Page) => page.locator('main.content');
const noSmallText = async (page: Page, root?: string) => expect(await smallText(page, root)).toEqual([]);

test('command palette', async ({ page }) => {
  await page.goto('/#/meetings');
  await expect(main(page).locator('a[href="#/meetings/daily-cygne"]')).toBeVisible();
  await page.locator('body').press('ControlOrMeta+k');
  const palette = page.getByRole('dialog', { name: 'Palette de commandes' });
  await expect(palette.getByRole('option').first()).toBeVisible();
  await noSmallText(page);
  await palette.getByRole('combobox').fill('Brindille');
  await expect(palette.getByRole('option', { name: /Revue d'architecture/ })).toBeVisible();
  await noSmallText(page);
});

test('« … » menu of a note', async ({ page }) => {
  await page.goto('/#/notes/1');
  await page.getByRole('button', { name: 'Actions sur la note' }).click();
  await expect(page.getByRole('menuitem').first()).toBeVisible();
  await noSmallText(page);
});

for (const [name, route, row] of [
  ['meeting', '/meetings', /Point incident ms-pricing/],
  ['note', '/notes', /Atelier du jeudi/],
] as const) {
  test(`context menu of a ${name} row`, async ({ page }) => {
    await page.goto(`/#${route}`);
    await main(page).getByRole('link', { name: row }).click({ button: 'right' });
    await expect(page.locator('[data-context-menu] [role="menuitem"]').first()).toBeVisible();
    await noSmallText(page);
  });
}

test('tooltip of a greyed-out control', async ({ page }) => {
  await page.goto('/#/settings?section=agent');
  await page.getByText(/^Autres agents/).click();
  await page.locator('label[data-agent="local"]').click();
  await expect(page.locator('[data-local-only]')).toBeVisible();
  await noSmallText(page);
  await expect(page.locator('[data-save-status]')).toHaveText('Enregistré');
  await page.evaluate(() => (location.hash = '#/meetings/daily-cygne'));
  const gate = page.locator('[data-unavailable="local-ai"]').first();
  await gate.hover();
  await expect(gate.getByRole('tooltip')).toBeVisible();
  await noSmallText(page);
});

test('actions and decisions with a late action', async ({ page }) => {
  // The fake backend's due dates are ahead of the clock it starts on: time goes by, then the screen.
  await page.goto('/#/meetings');
  await expect(main(page).locator('a[href="#/meetings/daily-cygne"]')).toBeVisible();
  await page.clock.setSystemTime(new Date('2026-12-26T11:40:00+01:00'));
  await page.evaluate(() => (location.hash = '#/actions'));
  await expect(main(page).locator('.due.late').first()).toBeVisible();
  await noSmallText(page);
  await main(page).locator('#atab-decisions').click();
  await expect(main(page).locator('#apanel a.sl').first()).toBeVisible();
  await noSmallText(page);
});

test('the checkboxes of the notes in « Décisions & actions »', async ({ page }) => {
  await page.goto('/#/notes');
  await expect(main(page).getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  // The fake backend's notes have no checkbox of their own.
  await page.evaluate(() =>
    (window as unknown as { __stenoMock: { createMemo(title: string, body: string): Promise<unknown> } }).__stenoMock.createMemo('Ma semaine', '- [ ] Relire mes notes'),
  );
  await page.evaluate(() => (location.hash = '#/actions'));
  await expect(main(page).getByRole('heading', { name: 'À cocher dans vos notes', exact: true })).toBeVisible();
  await noSmallText(page);
});

for (const section of ['agent', 'voice', 'audio', 'profile']) {
  test(`settings, ${section}: « Avancé » opened`, async ({ page }) => {
    await page.goto(`/#/settings?section=${section}`);
    await expect(page.locator('.credit')).toBeVisible();
    await main(page).locator('[data-advanced] summary').click();
    await expect(main(page).locator('[data-advanced][open]')).toBeVisible();
    await noSmallText(page);
  });
}

test('search of the settings, with and without results', async ({ page }) => {
  await page.goto('/#/settings?section=agent');
  const field = page.getByRole('combobox', { name: 'Chercher un réglage' });
  await field.fill('audio');
  await expect(page.getByRole('listbox', { name: 'Réglages trouvés' }).getByRole('option').first()).toBeVisible();
  await noSmallText(page);
  await field.fill('zzzz');
  await expect(main(page).getByText('Aucun réglage trouvé.', { exact: true })).toBeVisible();
  await noSmallText(page);
});

test('a setting row in the command palette', async ({ page }) => {
  await page.goto('/#/meetings');
  await expect(main(page).locator('a[href="#/meetings/daily-cygne"]')).toBeVisible();
  await page.locator('body').press('ControlOrMeta+k');
  const palette = page.getByRole('dialog', { name: 'Palette de commandes' });
  await palette.getByRole('combobox').fill('silence');
  await expect(palette.getByRole('option', { name: /^Fin de phrase/ })).toBeVisible();
  await noSmallText(page);
});

test('headings, code and small print written in a note', async ({ page }) => {
  await page.goto('/#/notes/1');
  const text = page.getByRole('textbox', { name: 'Texte de la note' });
  await text.click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.insertText('##### Cinquième\n\n###### Sixième\n\nUn `code` ici.\n\n```\nbloc\n```\n\n| a | b |\n| - | - |\n| `c` | d |\n\nFin');
  await expect(text).toContainText('Fin');
  await noSmallText(page);
});

// The macOS app is WebKit, whose text is wider than Chromium's: the bigger pills wrapped there only.
test('in WebKit, the pills of the lists take no more lines than before', async ({ baseURL }) => {
  // CI installs Chromium only: there, this is skipped.
  test.skip(!fs.existsSync(webkit.executablePath()), 'Playwright’s WebKit is not installed');
  const browser = await webkit.launch();
  try {
    for (const locale of ['fr-FR', 'en-US']) {
      for (const viewport of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
        const context = await browser.newContext({ baseURL, locale, viewport, reducedMotion: 'reduce' });
        const page = await context.newPage();
        await page.clock.install({ time: new Date('2026-11-26T11:40:00+01:00') });
        if (locale === 'en-US') {
          await page.goto('/#/settings?section=profile');
          await page.getByLabel('Langue').selectOption('en');
          await expect(page.getByLabel('Language')).toBeVisible();
        }
        // One digit per row: the lines its pills take.
        const lines = () => page.evaluate(() => [...document.querySelectorAll('main .mitem .meta')].map((meta) => {
          const mids = [...meta.children].map((c) => c.getBoundingClientRect()).filter((r) => r.height).map((r) => (r.top + r.bottom) / 2).sort((a, b) => a - b);
          return mids.filter((y, i) => i === 0 || y - mids[i - 1] > 8).length;
        }).join(''));
        for (const [route, expected] of [['/#/meetings', '2111211'], ['/#/notes', '1111']]) {
          await page.goto(route);
          await expect.poll(lines, `${route} ${locale} ${viewport.width}`).toBe(expected);
        }
        await context.close();
      }
    }
  } finally {
    await browser.close();
  }
});

test.describe('menu bar panel', () => {
  test.use({ viewport: { width: 360, height: 520 } });
  test('before and while listening', async ({ page }) => {
    await page.goto('/#/tray');
    await expect(page.getByText('Dernières réponses')).toBeVisible();
    await noSmallText(page);
    await page.getByRole('button', { name: 'Démarrer l’écoute' }).click();
    await expect(page.getByRole('button', { name: 'Arrêter l’écoute' })).toBeVisible();
    await noSmallText(page);
  });
});

for (const [name, query] of [
  ['island', ''],
  ['island around the notch', '?notch=200x32'],
] as const) {
  test(name, async ({ page }) => {
    await page.goto(`/#/island${query}`);
    await page.waitForFunction(() => '__stenoMock' in window);
    await page.evaluate(() => (window as unknown as { __stenoMock: { startListening(): boolean } }).__stenoMock.startListening());
    await page.locator('div.island').hover();
    await expect(page.getByRole('button', { name: 'Arrêter l’écoute' })).toBeVisible();
    await noSmallText(page);
  });
}
