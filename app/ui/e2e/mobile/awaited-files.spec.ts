// The files of a note that are still on another of the user's devices: drawn in their place, and shown once they come.
import { expect, test, type Page } from '@playwright/test';
import { call, fileComes, openPhone, shown } from './phone';
import { awaitedNote, PLAN, QUOTE } from './screens';

/** One red pixel. */
const RED = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==';
const bodyOf = async (page: Page, id: number) => (await call<{ body: string }>(page, 'get_memo', { id })).body;
const back = (page: Page) => shown(page).getByRole('button', { name: /^Retour/ }).tap();

test('a photo and a file that are not here yet are drawn in their place', async ({ page }) => {
  await openPhone(page);
  await awaitedNote(page);
  await expect(shown(page).locator('.cm-file-awaited')).toHaveText(/^Image pas encore arrivéePlan du stand\s·\s1,2\sMo$/);
  await expect(shown(page).locator('.cm-file-chip')).toHaveText(/^devis-atelier-brindille\.pdf\s·\spas encore arrivé$/);
  await expect(shown(page).locator('.cm-content')).not.toContainText('steno:');
  for (const what of [shown(page).locator('.cm-file-none'), shown(page).locator('.cm-file-chip')]) {
    await what.tap();
    const said = page.getByText('Ce fichier est encore sur un autre de vos appareils. Il arrivera tout seul.');
    await expect(said).toBeVisible();
    await page.clock.runFor(10_000);
    await expect(said).toBeHidden();
  }
});

test('a photo comes while its note is written, and takes nothing from what is typed', async ({ page }) => {
  await openPhone(page);
  const id = await awaitedNote(page);
  await shown(page).locator('.cm-line').first().tap();
  await page.keyboard.press('End');
  await page.keyboard.type(' Prises au sol');
  await fileComes(page, PLAN.uid, RED);
  await page.clock.runFor(200);
  await expect(shown(page).locator('.cm-file-img')).toBeVisible();
  // The caret is where it was.
  await page.keyboard.type(' à demander.');
  await page.clock.runFor(3000);
  expect(await bodyOf(page, id)).toMatch(new RegExp(`^Le stand fait six mètres sur trois\\. Prises au sol à demander\\.\\n\\n!\\[Plan du stand\\]\\(steno:file/\\d+\\)\\n\\nVoir aussi le \\[${QUOTE.name}\\]\\(steno:file/~${QUOTE.uid}\\)`));
  await expect(shown(page).getByText('Modifiée ailleurs')).toHaveCount(0);
  // The other file is still awaited.
  await expect(shown(page).locator('.cm-file-chip')).toContainText('pas encore arrivé');
  await expect(shown(page).locator('.cm-file-deleted')).toHaveCount(0);
});

test('the line of the note shows its photo once it is there', async ({ page }) => {
  await openPhone(page);
  const id = await awaitedNote(page);
  await back(page);
  const line = shown(page).locator('.ln').filter({ has: page.locator(`[data-note="${id}"]`) });
  await expect(line).toContainText('Salon de Lyon');
  await expect(line.locator('.thumb')).toHaveCount(0);
  await fileComes(page, PLAN.uid, RED);
  await expect(async () => {
    await page.clock.runFor(500);
    await expect(line.locator('.thumb')).toBeVisible({ timeout: 200 });
  }).toPass();
  await expect(line).toContainText('1 photo');
});

test('a note whose text was emptied stays while a file is still to come', async ({ page }) => {
  await openPhone(page);
  const id = await awaitedNote(page);
  await shown(page).getByLabel('Titre de la note').fill('');
  await shown(page).locator('.cm-line').first().tap();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('Backspace');
  await back(page);
  await page.clock.runFor(3000);
  expect(await call(page, 'get_memo', { id })).toMatchObject({ body: '' });
});
