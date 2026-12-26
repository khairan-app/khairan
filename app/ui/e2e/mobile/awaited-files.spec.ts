// The files of a note that are still on another of the user's devices: drawn in their place, and shown once they come.
import { expect, test, type Page } from '@playwright/test';
import { awaitFiles, call, fileComes, filesAsked, openPhone, setSync, shown, tab } from './phone';
import { awaitedNote, PLAN, QUOTE } from './screens';

/** One red pixel. */
const RED = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==';
const bodyOf = async (page: Page, id: number) => (await call<{ body: string }>(page, 'get_memo', { id })).body;
/** The name of a file that is not `uid`. */
const another = (uid: string) => uid.replace(/^01/, '02');
const back = (page: Page) => shown(page).getByRole('button', { name: /^Retour/ }).tap();

test('a photo and a file that are not here yet are drawn in their place', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const id = await awaitedNote(page);
  await expect(shown(page).locator('.cm-file-awaited')).toHaveText(/^Image pas encore arrivéePlan du stand\s·\s1,2\sMo$/);
  await expect(shown(page).locator('.cm-file-chip')).toHaveText(/^devis-atelier-brindille\.pdf\s·\spas encore arrivé$/);
  await expect(shown(page).locator('.cm-content')).not.toContainText('steno:');
  await filesAsked(page);
  for (const [what, uid] of [[shown(page).locator('.cm-file-none'), PLAN.uid], [shown(page).locator('.cm-file-chip'), QUOTE.uid]] as const) {
    await what.tap();
    const said = page.getByText('Ce fichier est encore sur un autre de vos appareils. Khairan va le chercher.');
    await expect(said).toBeVisible();
    expect(await filesAsked(page)).toEqual([{ memo: id, uid }]);
    await page.clock.runFor(10_000);
    await expect(said).toBeHidden();
  }
  const { devices } = await call<{ devices: Record<string, unknown>[] }>(page, 'device_sync_status');
  await setSync(page, { devices: devices.map((d) => ({ ...d, state: 'unreachable' })) });
  await page.clock.runFor(7000);
  await shown(page).locator('.cm-file-chip').tap();
  await expect(page.getByText('Il arrivera dès que cet appareil sera à portée.')).toBeVisible();
});

test('the images of a note come as it is opened, and are asked for once', async ({ page }) => {
  await openPhone(page, { sync: 'mobile' });
  const id = await awaitedNote(page);
  expect(await filesAsked(page)).toEqual([{ memo: id, uid: null }]);
  // It changes, from here and from elsewhere.
  await shown(page).locator('.cm-line').first().tap();
  await page.keyboard.press('End');
  await page.keyboard.type(' À revoir.');
  await page.clock.runFor(3000);
  await fileComes(page, PLAN.uid, RED);
  await page.clock.runFor(200);
  await expect(shown(page).locator('.cm-file-img')).toBeVisible();
  expect(await filesAsked(page)).toEqual([]);
  // An image added to it since, on the computer.
  await awaitFiles(page, id, [{ ...PLAN, uid: another(PLAN.uid) }]);
  await page.clock.runFor(200);
  await expect.poll(() => filesAsked(page)).toEqual([{ memo: id, uid: null }]);
  // A note that waits for nothing, or for a file only, asks for nothing.
  await back(page);
  const { id: other } = await call<{ id: number }>(page, 'create_memo', { title: 'Devis', body: `Voir le [${QUOTE.name}](steno:file/~${another(QUOTE.uid)}) avant jeudi.` });
  await awaitFiles(page, other, [{ ...QUOTE, uid: another(QUOTE.uid) }]);
  await tab(page, 'notes').tap();
  await shown(page).locator(`[data-note="${other}"]`).tap();
  await expect(shown(page).locator('.cm-file-chip')).toContainText('pas encore arrivé');
  await page.clock.runFor(1000);
  expect(await filesAsked(page)).toEqual([]);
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
