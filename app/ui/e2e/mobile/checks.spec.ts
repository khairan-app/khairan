// Every screen, in light and dark, on both systems, with the system's text up to twice as large:
// nothing too pale, nothing too small for a finger, nothing cut.
// `PHONE_SHOTS=<folder>` keeps a picture of each, to put beside the drawings.
import { expect, test } from '@playwright/test';
import { cutText, paleText, smallTargets } from './measure';
import { openPhone, type Phone } from './phone';
import { SCREENS } from './screens';

const WAYS: Record<string, Phone> = {
  'iPhone, light': {},
  'iPhone, dark, in English': { dark: true, lang: 'en' },
  'Android, light, text at 150 %': { os: 'android', scale: 1.5 },
  'iPhone, light, text at 200 %': { scale: 2 },
  'Android, dark': { os: 'android', dark: true },
};

for (const [way, phone] of Object.entries(WAYS)) {
  test.describe(way, () => {
    for (const screen of SCREENS.filter((s) => !(s.iphone && phone.os === 'android'))) {
      test(screen.name, async ({ page }) => {
        const errors: string[] = [];
        page.on('pageerror', (e) => errors.push(e.message));
        await openPhone(page, { ...screen.phone, ...phone });
        await screen.go(page);
        await page.clock.runFor(700);
        await page.waitForTimeout(50);
        if (process.env.PHONE_SHOTS) await page.screenshot({ path: `${process.env.PHONE_SHOTS}/${screen.name}-${way.replace(/[^a-zA-Z0-9]+/g, '-')}.png` });
        expect.soft(await smallTargets(page, phone.os === 'android' ? 48 : 44), 'too small for a finger').toEqual([]);
        expect.soft(await cutText(page), 'cut or off the screen').toEqual([]);
        expect.soft(await paleText(page), 'too pale').toEqual([]);
        expect(errors).toEqual([]);
      });
    }
  });
}
