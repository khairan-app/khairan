// Text zoomed to 200 % with real scrollbars, as in the app: Playwright's Chromium hides them by
// default (`--hide-scrollbars`), which hides layout bugs a 10 px scrollbar causes in narrow columns.
// Its own file: a launch option forces a new worker, which `test.use` only allows at the top level.
import { expect, test } from '@playwright/test';

test.use({
  launchOptions: [
    async ({ launchOptions }, use) => use({ ...launchOptions, ignoreDefaultArgs: ['--hide-scrollbars'] }),
    { scope: 'worker' },
  ],
});

test('short zoomed window: the rail scrolls its sections without a sideways scrollbar', async ({ page }) => {
  // A 1200 × 780 window at 200 %.
  await page.setViewportSize({ width: 600, height: 390 });
  await page.goto('/#/meetings');
  await expect(page.getByRole('button', { name: 'Afficher la barre latérale' })).toBeVisible();
  // The call offer and the update badge appear once loaded and shorten the list: wait for them.
  await expect(page.locator('#sidebar a.live-card.offer')).toBeVisible();
  await expect(page.locator('#sidebar .upd')).toBeVisible();
  const list = page.locator('#sidebar .nav');
  // The sections do not fit: the list scrolls vertically…
  await expect.poll(() => list.evaluate((e) => e.scrollHeight - e.clientHeight)).toBeGreaterThan(0);
  // …and never sideways.
  expect(await list.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  // The last section can still be scrolled to.
  const settings = page.getByRole('navigation', { name: 'Navigation principale' }).getByRole('link', { name: 'Réglages', exact: true });
  await settings.scrollIntoViewIfNeeded();
  await expect(settings).toBeInViewport();
});

// ⌘− twice in the app: a 1200 × 780 window at 60 % is 2000 × 1300 CSS px. The macOS window buttons
// keep their size in screen pixels, and WebKit's minimum font size (9 screen px) makes small text
// larger than the layout expects: both are emulated here.
test('zoomed out: the content clears the window buttons and the list does not scroll sideways', async ({ page }) => {
  const zoom = 0.6;
  await page.setViewportSize({ width: 2000, height: 1300 });
  await page.addInitScript(() => localStorage.setItem('steno.sidebar.collapsed', '1'));
  await page.goto('/#/today');
  // The fake backend is loaded after the page.
  await page.waitForFunction(() => '__stenoMock' in window);
  await page.evaluate((z) => {
    (window as unknown as { __stenoMock: { permission(k: string, v: string): void } }).__stenoMock.permission('calendar', 'unknown');
    document.documentElement.classList.add('native-vibrancy');
    document.documentElement.style.setProperty('--page-zoom', String(z));
  }, zoom);
  await page.addStyleTag({ content: '.listpane * { font-size: 15px !important; }' });
  await page.goto('/#/meetings');
  await expect(page.getByRole('button', { name: 'Afficher la barre latérale' })).toBeVisible();
  const cal = page.getByRole('button', { name: 'Afficher les réunions de mon calendrier' });
  await expect(cal).toBeVisible();

  // The content starts 30 screen px from the top, under the window buttons, at any zoom.
  // (`top` is transitioned: wait for it to settle.)
  await expect.poll(async () => (await page.locator('main.content').boundingBox())!.y * zoom).toBeGreaterThanOrEqual(29.5);

  // The list never scrolls sideways, and its calendar button stays inside it.
  const list = page.locator('.mlist');
  expect(await list.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  const listBox = (await list.boundingBox())!;
  const calBox = (await cal.boundingBox())!;
  expect(calBox.x + calBox.width).toBeLessThanOrEqual(listBox.x + listBox.width);
});

// Linux and Windows have no window buttons over the page, and Tauri's zoom keys there are not
// mirrored: whatever `--page-zoom` says, the offsets stay as they were.
for (const platform of ['linux', 'windows']) {
  test(`${platform}: the page zoom changes no offset`, async ({ page }) => {
    await page.setViewportSize({ width: 2000, height: 1300 });
    await page.addInitScript(() => localStorage.setItem('steno.sidebar.collapsed', '1'));
    await page.goto(`/?platform=${platform}#/meetings`);
    await expect(page.getByRole('button', { name: 'Afficher la barre latérale' })).toBeVisible();
    await page.evaluate(() => document.documentElement.style.setProperty('--page-zoom', '0.6'));
    const vars = await page.locator('.shell').evaluate((el) => {
      const s = getComputedStyle(el);
      return [s.getPropertyValue('--titlebar').trim(), s.getPropertyValue('--rail-top').trim()];
    });
    expect(vars).toEqual(['22px', '8px']);
    await expect.poll(async () => (await page.locator('main.content').boundingBox())!.y).toBe(8);
  });
}
