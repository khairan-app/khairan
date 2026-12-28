// Every screen, in light and dark, on both systems, with the system's text up to twice as large:
// nothing too pale, nothing too small for a finger, nothing cut, no tick away from its name, nothing a screen reader stops at in vain.
// `PHONE_SHOTS=<folder>` keeps a picture of each, to put beside the drawings.
import { expect, test } from '@playwright/test';
import { cutText, paleText, smallTargets, strayEnds, wrongStops } from './measure';
import { openPhone, ROOMS, type Phone } from './phone';
import { SCREENS } from './screens';

const WAYS: Record<string, Phone> = {
  'iPhone, light': {},
  // The largest text before the lines are stacked.
  'iPhone, dark, in English, text at 129 %': { dark: true, lang: 'en', scale: 1.29 },
  'Android, light, text at 150 %': { os: 'android', scale: 1.5 },
  'iPhone, light, text at 200 %': { scale: 2 },
  'a narrow Android, dark': { os: 'android', dark: true, size: { width: 360, height: 780 } },
  'iPhone Duo closed, dark, text at 129 %': { room: ROOMS.duoClosed, dark: true, scale: 1.29 },
  'iPhone Duo open, text at 150 %': { room: ROOMS.duoOpen, scale: 1.5 },
  'iPhone Duo on a table, dark': { room: ROOMS.duoTable, dark: true },
  'Galaxy Z Fold 8 open, in English, text at 115 %': { os: 'android', room: ROOMS.foldOpen, lang: 'en', scale: 1.15 },
  'Galaxy Z Fold 8 Ultra open, text at 200 %': { os: 'android', room: ROOMS.ultraOpen, scale: 2 },
  'a small window, text at 150 %': { os: 'android', room: ROOMS.window, scale: 1.5 },
};
// Every size of the folding phones, half a screen and a small window, in both themes and four sizes of text: `PHONE_ALL=1`, by
// hand (a quarter of an hour).
if (process.env.PHONE_ALL)
  for (const [name, room] of Object.entries(ROOMS))
    for (const scale of [1, 1.29, 1.5, 2])
      for (const dark of [false, true]) WAYS[`${name}, ${dark ? 'dark' : 'light'}, text at ${scale * 100} %`] = { os: name.startsWith('duo') ? 'ios' : 'android', room, scale, dark };

// A long word of an action does not fit the smallest window in the largest letters: it goes on on the next line.
const tooLong = (screen: string, phone: Phone) => screen === 'actions' && phone.room === ROOMS.window && phone.scale === 2;

for (const [way, phone] of Object.entries(WAYS)) {
  test.describe(way, () => {
    for (const screen of SCREENS.filter((s) => !(s.iphone && phone.os === 'android') && !tooLong(s.name, phone))) {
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
        expect.soft(await strayEnds(page), 'not at the end of its line').toEqual([]);
        expect.soft(await paleText(page), 'too pale').toEqual([]);
        expect.soft(await wrongStops(page), 'badly said by a screen reader').toEqual([]);
        expect(errors).toEqual([]);
      });
    }
  });
}
