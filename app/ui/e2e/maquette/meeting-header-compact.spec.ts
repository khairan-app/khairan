// #1252, header part: the meeting's header takes little room, without anything leaving it.
import { expect, test, type Locator, type Page } from '@playwright/test';

const detail = (page: Page) => page.getByRole('region', { name: 'Détail de la réunion' });
const header = (page: Page) => detail(page).locator('header.dhead');
const bar = (page: Page) => header(page).getByRole('group', { name: 'Audio de la réunion' });

type Box = { x: number; y: number; width: number; height: number };
const box = async (l: Locator): Promise<Box> => (await l.boundingBox())!;

async function open(page: Page, width: number, height: number) {
  await page.setViewportSize({ width, height });
  await page.goto('/#/meetings/daily-cygne');
  await expect(bar(page)).toBeVisible();
}

const controls = (page: Page) => [
  bar(page).getByRole('button', { name: 'Lecture' }),
  bar(page).getByRole('button', { name: '−5 s' }),
  bar(page).getByRole('button', { name: '+5 s' }),
  bar(page).getByRole('combobox', { name: 'Vitesse de lecture' }),
  bar(page).getByRole('button', { name: 'Supprimer l’audio' }),
];

/** Every control is large enough, inside the bar, and reachable. */
async function expectReachable(page: Page) {
  const outer = await box(bar(page));
  for (const control of controls(page)) {
    await control.scrollIntoViewIfNeeded();
    const b = await box(control);
    expect(Math.min(b.width, b.height), 'at least 24×24').toBeGreaterThanOrEqual(24);
    expect(b.x + b.width, 'inside the bar').toBeLessThanOrEqual((await box(bar(page))).x + outer.width);
    await expect(control).toBeInViewport({ ratio: 1 });
  }
  expect(await header(page).evaluate((el) => el.scrollWidth - el.clientWidth), 'the header does not overflow').toBe(0);
}

test('at 1200×780 the audio bar is one line and « En bref » is near the top (#1252)', async ({ page }) => {
  await open(page, 1200, 780);
  const tops = await Promise.all(controls(page).map(async (c) => { const b = await box(c); return b.y + b.height / 2; }));
  expect(Math.max(...tops) - Math.min(...tops), 'the controls share one line').toBeLessThanOrEqual(2);
  expect((await box(bar(page))).height, 'one line high').toBeLessThanOrEqual(44);
  await expectReachable(page);
  const tags = await box(header(page).getByRole('group', { name: 'Étiquettes de la réunion' }));
  const people = await box(header(page).getByRole('list', { name: 'Participants' }));
  expect(Math.abs(tags.y + tags.height / 2 - (people.y + people.height / 2)), 'tags and participants share a line').toBeLessThanOrEqual(2);
  expect((await box(detail(page).getByRole('heading', { name: 'En bref' }))).y).toBeLessThanOrEqual(485);
});

test('at 860×560 « Compte rendu » is on the first screen and the audio stays reachable (#1252)', async ({ page }) => {
  await open(page, 860, 560);
  await expect(detail(page).getByRole('heading', { level: 2, name: 'Compte rendu' })).toBeInViewport({ ratio: 1 });
  await expectReachable(page);
});
