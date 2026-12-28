// On Windows, the system draws its title bar above the page, in the colour where the app's frame starts
// (`app/src-tauri/src/title_bar.rs`). In a browser there is no bar: what is checked here is that nothing at the top of
// the page shows where the bar ends.
import { expect, test, type Page } from '@playwright/test';

/** The colours of the first line of the page (its corner, its middle, its other end), and `--side-1`, as [r, g, b]. */
async function firstLine(page: Page) {
  const png = (await page.screenshot({ clip: { x: 0, y: 0, width: 1200, height: 1 } })).toString('base64');
  return page.evaluate(async (png) => {
    const image = new Image();
    image.src = `data:image/png;base64,${png}`;
    await image.decode();
    const canvas = document.createElement('canvas');
    [canvas.width, canvas.height] = [image.width, image.height];
    const at = canvas.getContext('2d')!;
    at.drawImage(image, 0, 0);
    const read = (x: number) => [...at.getImageData(x, 0, 1, 1).data].slice(0, 3);
    const seen = [0, 300, 600, 1199].map(read);
    at.fillStyle = getComputedStyle(document.documentElement).getPropertyValue('--side-1');
    at.fillRect(0, 0, 1, 1);
    return { seen, bar: read(0) };
  }, png);
}

for (const colorScheme of ['light', 'dark'] as const) {
  for (const theme of ['ocean', 'terracotta']) {
    test(`the frame goes on from the title bar: ${theme}, ${colorScheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await page.setViewportSize({ width: 1200, height: 780 });
      await page.goto('/#/meetings');
      await expect(page.locator('#sidebar .brand')).toBeVisible();
      // The settings bring the default theme back when they arrive.
      await expect(async () => {
        await page.evaluate((theme) => {
          document.documentElement.classList.add('title-bar-above');
          document.documentElement.dataset.theme = theme;
        }, theme);
        const { seen, bar } = await firstLine(page);
        expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe(theme);
        // The grain of the frame moves each colour a little.
        for (const colour of seen) colour.forEach((c, i) => expect(Math.abs(c - bar[i]), `${colour} for ${bar}`).toBeLessThanOrEqual(5));
      }).toPass({ timeout: 10_000 });
    });
  }
}
