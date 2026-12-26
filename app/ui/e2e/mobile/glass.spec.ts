// On an iPhone the tabs and « a recording goes on » float over the page, in glass: readable whatever passes under them, and
// opaque for who asked for more contrast. Android keeps its bar.
import { expect, test, type Page } from '@playwright/test';
import { cutText, paleText, smallTargets } from './measure';
import { openPhone, startsRecording, tab, type Phone } from './phone';

const PAGE = '.pane:not(.off) > [data-page]:not([inert])';
type Floating = 'nav.tabs' | 'section.on-air';

/** What the material lets through (1: nothing), and what it does to it. */
const material = (page: Page, of: Floating) =>
  page.locator(of).evaluate((e) => {
    const { backgroundColor: c, backdropFilter } = getComputedStyle(e);
    const alpha = c.includes('/') ? parseFloat(c.split('/')[1]) : c.startsWith('rgba') ? parseFloat(c.split(',')[3]) : 1;
    return { alpha, blurred: backdropFilter.includes('blur') };
  });

/** A meeting is being recorded, and « Réunions » is shown under the strip that says so. */
async function open(page: Page, phone: Phone, recording: boolean) {
  await openPhone(page, phone);
  if (recording) {
    await startsRecording(page);
    await page.locator('[data-recording]').getByRole('button', { name: 'Réduire l’enregistrement' }).tap();
    await page.locator('section.on-air').waitFor();
  }
  await tab(page, 'meetings').tap();
  await expect(page.locator(PAGE)).toContainText('Daily CYGNE');
}

test('the tabs and the strip of a recording float over the page, which shows through', async ({ page }) => {
  await openPhone(page);
  await startsRecording(page);
  await page.locator('[data-recording]').getByRole('button', { name: 'Réduire l’enregistrement' }).tap();
  for (const of of ['nav.tabs', 'section.on-air'] as const) {
    const box = (await page.locator(of).boundingBox())!;
    expect(box.x, of).toBe(20);
    expect(box.x + box.width, of).toBe(402 - 20);
    const seen = await material(page, of);
    expect(seen.alpha, of).toBeLessThan(0.9);
    expect(seen.blurred, of).toBe(true);
  }
  const [bar, strip] = [(await page.locator('nav.tabs').boundingBox())!, (await page.locator('section.on-air').boundingBox())!];
  expect(874 - (bar.y + bar.height)).toBe(21);
  expect(bar.y - (strip.y + strip.height)).toBeGreaterThanOrEqual(8);
});

const WAYS: Record<string, Phone> = {
  light: {},
  dark: { dark: true },
  'light, on a narrow iPhone': { size: { width: 375, height: 667 } },
  'dark, on a narrow iPhone': { dark: true, size: { width: 375, height: 667 } },
  'light, text at 200 %': { scale: 2 },
  'dark, text at 200 %': { dark: true, scale: 2 },
};
for (const [way, phone] of Object.entries(WAYS)) {
  for (const recording of [false, true]) {
    test(`names stay readable whatever passes under them, ${way}${recording ? ', during a recording' : ''}`, async ({ page }) => {
      await open(page, phone, recording);
      expect.soft(await smallTargets(page, 44)).toEqual([]);
      const pale = new Set<string>();
      for (let y = 0; y <= 330; y += 33) {
        await page.locator(PAGE).evaluate((e, y) => (e.scrollTop = y), y);
        for (const text of await paleText(page)) pale.add(`${y}: ${text}`);
        expect.soft(await cutText(page), `at ${y}`).toEqual([]);
      }
      expect([...pale]).toEqual([]);
    });
  }
}

/** A photo of one colour, as large as the page. */
const photo = (page: Page, colour: string) =>
  page.locator(PAGE).evaluate((e, colour) => {
    e.querySelector('[data-photo]')?.remove();
    const box = Object.assign(document.createElement('div'), { style: `position: absolute; z-index: 9; inset: 0; height: 2000px; background: ${colour}` });
    box.dataset.photo = '';
    e.append(box);
  }, colour);

for (const dark of [false, true]) {
  const way = dark ? 'dark' : 'light';

  test(`what passes under the tabs is seen, ${way}`, async ({ page }) => {
    await open(page, { dark }, false);
    /** Of the glass, near its top and its end, where nothing is written. */
    const green = async (under: string) => {
      await photo(page, under);
      const bar = (await page.locator('nav.tabs').boundingBox())!;
      const png = await page.screenshot({ clip: { x: bar.x + bar.width - 12, y: bar.y + 14, width: 1, height: 1 }, scale: 'css' });
      return page.evaluate(async (png) => {
        const g = new OffscreenCanvas(1, 1).getContext('2d')!;
        g.drawImage(await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob()), 0, 0);
        return g.getImageData(0, 0, 1, 1).data[1];
      }, png.toString('base64'));
    };
    // The page alone, then as a line of text once blurred.
    const [bare, written] = dark ? ['#141b18', '#454e49'] : ['#fbfcf9', '#d0d5d2'];
    expect(Math.abs((await green(bare)) - (await green(written)))).toBeGreaterThanOrEqual(9);
  });

  // A photo in a note passes under the bar too, as dark, as bright or as coloured as it comes.
  test(`names stay readable over a photo, ${way}`, async ({ page }) => {
    await open(page, { dark }, true);
    for (const paused of [false, true]) {
      if (paused) await page.locator('section.on-air').getByRole('button', { name: 'Mettre en pause' }).tap();
      for (const colour of ['#000', '#fff', '#777', '#d00', '#0a0', '#00d', '#fe0']) {
        await photo(page, colour);
        expect.soft(await paleText(page), `${colour}${paused ? ', paused' : ''}`).toEqual([]);
      }
    }
  });

  test(`and so they do in each colour of the app, ${way}`, async ({ page }) => {
    await open(page, { dark }, true);
    await photo(page, dark ? '#fff' : '#000');
    const themes = await page.evaluate(() => [...document.styleSheets].flatMap((s) => [...s.cssRules].flatMap((r) => /^:root\[data-theme="?(\w+)"?\] \{/.exec(r.cssText)?.[1] ?? [])));
    expect(themes.length).toBeGreaterThanOrEqual(12);
    for (const theme of themes) {
      await page.evaluate((theme) => (document.documentElement.dataset.theme = theme), theme);
      expect.soft(await paleText(page), theme).toEqual([]);
    }
  });
}

for (const recording of [false, true]) {
  test(`the last line of a list goes above the ${recording ? 'strip of a recording' : 'tabs'}`, async ({ page }) => {
    await open(page, {}, recording);
    // The lines get their height as they come near the screen.
    await expect(async () => {
      const left = await page.locator(PAGE).evaluate((e) => {
        const was = e.scrollTop;
        e.scrollTop = e.scrollHeight;
        return e.scrollTop - was;
      });
      expect(left).toBe(0);
    }).toPass();
    const line = (await page.locator(`${PAGE} .ln`).last().boundingBox())!;
    const over = (await page.locator(recording ? 'section.on-air' : 'nav.tabs').boundingBox())!;
    expect(line.y + line.height).toBeLessThanOrEqual(over.y);
  });
}

for (const width of [320, 375]) {
  test(`on an iPhone ${width} points wide, each name of a tab has its place`, async ({ page }) => {
    await openPhone(page, { size: { width, height: 667 } });
    for (const chosen of ['today', 'notes', 'meetings', 'actions'] as const) {
      await tab(page, chosen).tap();
      const { names, bar } = await page.locator('nav.tabs').evaluate((nav) => {
        const text = (e: Element) => {
          const range = document.createRange();
          range.selectNodeContents(e);
          const { left, right } = range.getBoundingClientRect();
          return { left, right };
        };
        const { left, right } = nav.getBoundingClientRect();
        return { names: [...nav.querySelectorAll('span')].map(text), bar: { left, right } };
      });
      expect(names).toHaveLength(4);
      expect(names[0].left, chosen).toBeGreaterThanOrEqual(bar.left + 6);
      expect(names[3].right, chosen).toBeLessThanOrEqual(bar.right - 6);
      for (let i = 1; i < 4; i++) expect(names[i].left - names[i - 1].right, `${chosen}, ${i}`).toBeGreaterThanOrEqual(3);
    }
  });
}

test('without a home indicator, the bar still leaves the edge of the screen', async ({ page }) => {
  await openPhone(page, { size: { width: 375, height: 667 } });
  await page.evaluate(() => document.documentElement.style.setProperty('--sim-b', '0px'));
  const box = (await page.locator('nav.tabs').boundingBox())!;
  expect(667 - (box.y + box.height)).toBe(8);
});

test('with more contrast, nothing shows through', async ({ page }) => {
  await open(page, {}, true);
  await page.emulateMedia({ contrast: 'more' });
  for (const of of ['nav.tabs', 'section.on-air'] as const) expect(await material(page, of), of).toEqual({ alpha: 1, blurred: false });
});

// WebKit says nothing of it to a page: the iPhone's part of the app does.
test('with « Réduire la transparence », nothing shows through, as soon as it is on', async ({ page }) => {
  const set = (less: boolean) => page.evaluate((less) => {
    Object.assign(window, { playedLessTransparency: less });
    window.dispatchEvent(new Event('transparencychange'));
  }, less);
  await page.addInitScript(() => Object.assign(window, { playedLessTransparency: true }));
  await open(page, {}, true);
  for (const of of ['nav.tabs', 'section.on-air'] as const) await expect.poll(() => material(page, of), of).toEqual({ alpha: 1, blurred: false });
  await set(false);
  for (const of of ['nav.tabs', 'section.on-air'] as const) await expect.poll(() => material(page, of), of).toMatchObject({ blurred: true });
  await set(true);
  for (const of of ['nav.tabs', 'section.on-air'] as const) await expect.poll(() => material(page, of), of).toEqual({ alpha: 1, blurred: false });
});

test('Android keeps a bar as wide as the screen, which lets nothing through', async ({ page }) => {
  await open(page, { os: 'android' }, true);
  const box = (await page.locator('nav.tabs').boundingBox())!;
  expect([box.x, box.width, box.y + box.height]).toEqual([0, 412, 915]);
  for (const of of ['nav.tabs', 'section.on-air'] as const) expect(await material(page, of), of).toEqual({ alpha: 1, blurred: false });
});
