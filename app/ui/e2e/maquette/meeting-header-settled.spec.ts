// #1343: once « En bref » is visible, nothing above it moves it, however late a part of the header
// would be. Read frame by frame, at the tested window size and at the minimum one.
import { expect, test, type Page } from '@playwright/test';

const detail = (page: Page) => page.getByRole('region', { name: 'Détail de la réunion' });

type Frame = { title: string; top: number | null; audio: boolean };

/** Records, at every frame, the meeting shown, where « En bref » is, and whether the audio bar is there. */
function record() {
  const frames: Frame[] = [];
  (window as unknown as { __frames: Frame[] }).__frames = frames;
  const read = () => {
    const title = document.querySelector('.dhead h1')?.textContent;
    if (title) {
      const brief = document.querySelector('.brief');
      frames.push({
        title,
        top: brief ? Math.round(brief.getBoundingClientRect().top) : null,
        audio: !!document.querySelector('.dhead .audiobar'),
      });
    }
    requestAnimationFrame(read);
  };
  requestAnimationFrame(read);
}

const frames = (page: Page) => page.evaluate(() => (window as unknown as { __frames: Frame[] }).__frames);

/** Waits for the whole header, then a little more, so that anything late has been recorded. */
async function loaded(page: Page) {
  await expect(detail(page).getByRole('button', { name: 'Supprimer l’audio' })).toBeVisible();
  await expect(detail(page).getByRole('button', { name: 'Rattacher toute la série' })).toBeVisible();
  await page.waitForTimeout(400);
}

async function expectStill(page: Page, title: string) {
  const tops = (await frames(page)).filter((f) => f.title === title && f.top !== null).map((f) => f.top);
  expect(tops.length, 'frames with « En bref »').toBeGreaterThan(5);
  expect([...new Set(tops)], 'the positions « En bref » had').toHaveLength(1);
}

for (const [width, height] of [[1200, 780], [860, 560]] as const) {
  test.describe(`meeting page at ${width}×${height}: « En bref » does not move (#1343)`, () => {
    test.use({ viewport: { width, height } });

    test('when the meeting is opened', async ({ page }) => {
      await page.addInitScript(record);
      await page.goto('/#/meetings/daily-cygne');
      await loaded(page);
      await expectStill(page, 'Daily CYGNE');
    });

    test('going from another meeting, and back to one without its audio', async ({ page }) => {
      await page.goto('/#/meetings/revue-archi-brindille');
      await expect(detail(page).getByRole('heading', { level: 1, name: /Revue d'architecture/ })).toBeVisible();
      await page.evaluate(record);
      await page.evaluate(() => (location.hash = '#/meetings/daily-cygne'));
      await loaded(page);
      await expectStill(page, 'Daily CYGNE');

      await page.evaluate(() => (location.hash = '#/meetings/revue-archi-brindille'));
      await expect(detail(page).getByRole('heading', { level: 1, name: /Revue d'architecture/ })).toBeVisible();
      await page.waitForTimeout(400);
      const other = (await frames(page)).filter((f) => f.title.startsWith('Revue'));
      expect(other.filter((f) => f.audio), 'the audio bar of the previous meeting').toEqual([]);
      await expect(detail(page).getByRole('button', { name: 'Rattacher toute la série' })).toHaveCount(0);
    });
  });
}
