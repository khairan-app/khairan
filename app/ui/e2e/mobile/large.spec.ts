// Thousands of notes, and one of a megabyte: what is not on the screen is not on the page either.
import { expect, test } from '@playwright/test';
import { call, openPhone, shown, tab } from './phone';

test('5,000 notes are shown a page at a time, and a note of a megabyte line by line', async ({ page }) => {
  await openPhone(page);
  const text = 'Avant la mise en service de mardi, repartir du dernier paquet réussi et **prévenir** le support.\n\n';
  const large = await call<{ id: number }>(page, 'create_memo', { title: 'Un mégaoctet', body: text.repeat(9500) });
  await call(page, 'set_memo_pinned', { id: large.id, pinned: true });
  await page.evaluate(() => {
    const mock = (window as unknown as { __stenoMock: { invokeNow: (cmd: string, args: unknown) => unknown } }).__stenoMock;
    for (let i = 0; i < 5000; i++) mock.invokeNow('create_memo', { title: `Note ${i}`, body: 'Une ligne' });
  });
  await page.clock.runFor(1000);
  await tab(page, 'notes').tap();
  const lines = shown(page).locator('.ln');
  await expect(lines).toHaveCount(51);
  await lines.last().scrollIntoViewIfNeeded();
  await expect(lines).toHaveCount(101);

  await shown(page).evaluate((el) => el.scrollTo(0, 0));
  await shown(page).locator(`[data-note="${large.id}"]`).tap();
  await shown(page).locator('.cm-content').click({ position: { x: 100, y: 40 } });
  await page.keyboard.type('Vu. ');
  await expect(shown(page).locator('.cm-content')).toContainText('Vu. ');
  expect(await shown(page).locator('.cm-line').count()).toBeLessThan(250);
});
