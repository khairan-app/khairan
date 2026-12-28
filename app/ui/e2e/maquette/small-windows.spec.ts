// The quick panel and quick capture are transparent windows, whose shape the page draws. On a Mac the system puts
// a material behind the page. On Windows and Linux there is none: what lies behind the window would be read
// through the page.
import { expect, test } from '@playwright/test';

const WINDOWS = [
  { name: 'the quick panel', url: '/#/tray', shape: 'div.tray' },
  { name: 'quick capture', url: '/capture.html', shape: '.capwin' },
];

for (const { name, url, shape } of WINDOWS) {
  for (const colorScheme of ['light', 'dark'] as const) {
    test(`${name} hides what is behind its window (${colorScheme})`, async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await page.goto(url);
      await expect(page.locator(shape)).toBeVisible();
      // What `platform.ts` puts there in the app on Windows and Linux.
      await page.evaluate(() => document.documentElement.classList.add('transparent-panel'));
      const opacity = await page.locator(shape).evaluate((el) => {
        const canvas = document.createElement('canvas').getContext('2d')!;
        canvas.fillStyle = getComputedStyle(el).backgroundColor;
        canvas.fillRect(0, 0, 1, 1);
        return canvas.getImageData(0, 0, 1, 1).data[3] / 255;
      });
      expect(opacity).toBe(1);
    });
  }
}
