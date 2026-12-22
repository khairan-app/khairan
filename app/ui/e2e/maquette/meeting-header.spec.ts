// #1315: the buttons beside a meeting's title, at the window's minimum size (860×560), where the
// meeting is read in a narrow panel beside the list.
import { expect, test, type Locator, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main.content');
const header = (page: Page) => main(page).locator('header.dhead');
const LONG_TITLE = 'Refonte du moteur de réservation : export_des_créneaux_partagés_entre_agences';

type Box = { x: number; y: number; width: number; height: number };
const box = async (l: Locator): Promise<Box> => (await l.boundingBox())!;

/** A meeting stopped a moment ago: « Reprendre l’écoute » is offered on its page. */
async function openStoppedMeeting(page: Page) {
  await page.goto('/#/live');
  await main(page).getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await main(page).getByRole('button', { name: 'Arrêter l’écoute' }).click();
  await page.getByRole('dialog', { name: 'Réunion terminée' }).getByRole('button', { name: 'Plus tard' }).click();
  await expect(header(page).getByRole('button', { name: 'Reprendre l’écoute' })).toBeVisible();
}

async function rename(page: Page, title: string) {
  await header(page).getByRole('button', { name: 'Renommer la réunion' }).click();
  await page.getByRole('dialog').getByRole('textbox').fill(title);
  await page.keyboard.press('Enter');
  await expect(header(page).getByRole('heading', { level: 1, name: title, exact: true })).toBeVisible();
  await main(page).locator('.doc').evaluate((el) => (el.scrollLeft = 0));
}

const tools = (page: Page) =>
  ['Transcription', 'Reprendre l’écoute', 'Renommer la réunion', 'Réunion confidentielle', 'Supprimer la réunion'].map((name) =>
    header(page).getByRole('button', { name, exact: true }),
  );

async function expectHeaderUsable(page: Page) {
  for (const button of tools(page)) {
    // `toBeInViewport` takes the panels that clip the button into account.
    await expect(button).toBeInViewport({ ratio: 0.99 });
    expect(await button.evaluate((el) => el.scrollWidth <= el.clientWidth), 'the label is not cut').toBe(true);
    await button.click({ trial: true });
  }
  expect(await main(page).locator('.doc').evaluate((el) => el.scrollWidth - el.clientWidth), 'no horizontal scroll').toBe(0);
  const title = header(page).getByRole('heading', { level: 1 });
  expect((await box(title)).width, 'the title keeps a readable width').toBeGreaterThanOrEqual(150);
  expect(await title.evaluate((el) => el.scrollWidth <= el.clientWidth), 'the title is not cut').toBe(true);
}

for (const height of [560, 600]) {
  for (const [kind, title] of [['short', 'Point CYGNE'], ['long', LONG_TITLE]] as const) {
    test(`meeting with a ${kind} title at 860×${height}: every button beside it is reachable (#1315)`, async ({ page }) => {
      await page.setViewportSize({ width: 860, height });
      await openStoppedMeeting(page);
      await rename(page, title);
      await expectHeaderUsable(page);
      // The transcript panel covers the meeting at this width: closed, it gives the header back.
      await header(page).getByRole('button', { name: 'Transcription', exact: true }).click();
      const panel = main(page).locator('#transcript-panel');
      await expect(panel).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(panel).toHaveCount(0);
      await expectHeaderUsable(page);
    });
  }
}

test('at 1200×780 the buttons stay on the line of the title (#1315)', async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 780 });
  await openStoppedMeeting(page);
  const title = await box(header(page).getByRole('heading', { level: 1 }));
  for (const button of tools(page)) {
    const b = await box(button);
    expect(b.x, 'at the right of the title').toBeGreaterThanOrEqual(title.x + title.width);
    expect(b.y, 'on its first line').toBeLessThan(title.y + 10);
  }
});

// A wide window with the transcript panel beside the meeting leaves the header narrow too.
test('at 1440×900 with the transcript beside the meeting, the title is not squeezed by its buttons (#1315)', async ({ page }) => {
  await openStoppedMeeting(page);
  await header(page).getByRole('button', { name: 'Transcription', exact: true }).click();
  await expect(main(page).locator('#transcript-panel')).toBeVisible();
  await expectHeaderUsable(page);
});
