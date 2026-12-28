// A phone that is folded, unfolded, turned, or whose screen is shared: nothing that is being done is lost, and the page is the
// same one before and after.
import { expect, test, type Locator, type Page } from '@playwright/test';
import { call, drag, keyboard, letGo, list, openPhone, resize, type Room, ROOMS, sheet, shown, startsRecording, tab } from './phone';

const PHONE: Room = ROOMS.foldClosed;
const OPEN: Room = ROOMS.foldOpen;

const notes = (page: Page, text: string) => page.locator('.pane:not(.off) [data-note]').filter({ hasText: text }).first();
async function openNote(page: Page, text = 'reprise sur erreur') {
  await tab(page, 'notes').tap();
  await notes(page, text).tap();
  await shown(page).locator('.cm-content').waitFor();
}
/** Scrolls `part` to the point `y`. The page notes the line at the top a moment after it hears of it (`keepPlace.ts`), and a busy
 *  machine tells it late. */
async function scrollTo(part: Locator, y: number) {
  await part.evaluate((e, y) => new Promise((told) => (e.addEventListener('scroll', told, { once: true }), e.scrollTo(0, y))), y);
  await part.page().clock.runFor(200);
}
/** The same, to `share` of what it holds. */
const scroll = async (part: Locator, share: number) => scrollTo(part, await part.evaluate((e, share) => (e.scrollHeight - e.clientHeight) * share, share));
/** The same element after a change: it was moved, not made again. */
const mark = (page: Page, css: string) => page.locator(css).first().evaluate((e) => ((e as HTMLElement).dataset.kept = 'yes'));

test.describe('a note being written', () => {
  test('keeps its cursor, its keyboard and what can be undone, folded and unfolded', async ({ page }) => {
    await openPhone(page, { os: 'android', room: OPEN });
    await openNote(page);
    const text = shown(page).locator('.cm-content');
    await text.tap();
    await page.keyboard.press('End');
    await page.keyboard.type(' Voir avec Camille');
    await mark(page, '.pane:not(.off) .cm-editor');

    await resize(page, PHONE);
    await expect(text).toBeFocused();
    await expect(shown(page)).toHaveAttribute('data-place', 'alone');
    await page.keyboard.type(' et Thomas');
    await resize(page, OPEN);
    await expect(text).toBeFocused();
    await page.keyboard.type(', lundi');
    await expect(text).toContainText('Voir avec Camille et Thomas, lundi');
    await expect(page.locator('.pane:not(.off) .cm-editor')).toHaveAttribute('data-kept', 'yes');
    // Its line is lit in the list next to it.
    await expect(list(page).locator('[aria-current=true]')).toHaveCount(1);
    const undo = page.locator('#strip').getByRole('button', { name: 'Annuler la frappe' });
    for (let i = 0; i < 6 && (await text.innerText()).includes('Camille'); i++) await undo.tap();
    await expect(text).not.toContainText('Camille');
    await expect(text).toContainText('Reprendre au dernier créneau confirmé');
  });

  test('keeps the keyboard of an Android phone, whose page does not know it is still up', async ({ page }) => {
    await openPhone(page, { os: 'android', room: OPEN });
    await openNote(page);
    const text = shown(page).locator('.cm-content');
    await text.tap();
    await resize(page, { ...OPEN, keyboard: 300 });
    const up = page.locator('html.kb');
    await expect(up).toHaveCount(1);
    await resize(page, { ...PHONE, keyboard: 280 });
    await page.waitForTimeout(50);
    await expect(text).toBeFocused();
    await expect(up).toHaveCount(1);
    // Closed by the user, as before.
    await page.clock.runFor(800);
    await resize(page, PHONE);
    await expect(up).toHaveCount(0);
    await expect(text).not.toBeFocused();
    // Closed by the phone while it was unfolded: it is asked for again, and the cursor waits for it.
    await page.evaluate(() => addEventListener('playedkeyboard', () => ((window as unknown as { asked: number }).asked = ((window as unknown as { asked?: number }).asked ?? 0) + 1)));
    const asked = () => page.evaluate(() => (window as unknown as { asked?: number }).asked ?? 0);
    await text.tap();
    await resize(page, { ...PHONE, keyboard: 280 });
    await expect(up).toHaveCount(1);
    await resize(page, OPEN);
    await page.clock.runFor(800);
    await expect.poll(asked).toBe(1);
    await expect(text).toBeFocused();
    await resize(page, { ...OPEN, keyboard: 300 });
    await page.clock.runFor(800);
    await expect(up).toHaveCount(1);
    // Closed just before the size changes, as when the lock screen passes in between.
    await resize(page, { ...OPEN, keyboard: 0 });
    await expect(text).not.toBeFocused();
    await resize(page, PHONE);
    await expect.poll(asked).toBe(2);
    await expect(text).toBeFocused();
    // Closed, then something else is touched: nothing comes back.
    await resize(page, { ...PHONE, keyboard: 280 });
    await page.clock.runFor(800);
    await resize(page, PHONE);
    await shown(page).locator('h1, .pg-top').first().tap();
    await resize(page, OPEN);
    expect(await asked()).toBe(2);
  });

  test('keeps the page of a keyboard on an iPhone that is unfolded while it is up', async ({ page }) => {
    await openPhone(page, { os: 'ios', room: ROOMS.duoClosed });
    await openNote(page);
    await shown(page).locator('.cm-content').tap();
    await resize(page, { ...ROOMS.duoClosed, keyboard: 300 });
    const up = page.locator('html.kb');
    await expect(up).toHaveCount(1);
    await resize(page, { ...ROOMS.duoOpen, keyboard: 290 });
    await page.clock.runFor(1500);
    await expect(up).toHaveCount(1);
    await resize(page, ROOMS.duoOpen);
    await expect(up).toHaveCount(0);
  });

  test('stays above the fold of a phone set on a table, and its bar with it', async ({ page }) => {
    await openPhone(page, { room: ROOMS.duoTable });
    await openNote(page);
    await shown(page).locator('.cm-content').tap();
    const fold = ROOMS.duoTable.fold;
    const bar = (await page.locator('#strip > *').first().boundingBox())!;
    expect(bar.y + bar.height).toBeLessThanOrEqual(fold.y + 1);
    const [above, below] = [(await shown(page).boundingBox())!, (await list(page).boundingBox())!];
    expect(above.y + above.height).toBeLessThanOrEqual(fold.y + 1);
    expect(below.y).toBeGreaterThanOrEqual(fold.y + fold.height - 1);
  });
});

test('on a table, a keyboard leaves the page above the fold and its bar below, without a strip of the list', async ({ page }) => {
  await openPhone(page, { os: 'android', room: ROOMS.duoTable });
  const { fold } = ROOMS.duoTable;
  await openNote(page);
  await shown(page).locator('.cm-content').tap();
  await keyboard(page, 300);
  await expect(page.locator('html.kb.table')).toHaveCount(1);
  const above = (await shown(page).boundingBox())!;
  expect(above.y + above.height).toBeLessThanOrEqual(fold.y + 1);
  const bar = (await page.locator('#strip > *').first().boundingBox())!;
  expect(bar.y).toBeGreaterThanOrEqual(fold.y + fold.height);
  expect(Math.round(bar.y + bar.height)).toBe(ROOMS.duoTable.height - 300);
  expect(Math.round(bar.x)).toBe(0);
  await expect(list(page)).not.toBeVisible();
  await expect(page.getByRole('navigation')).not.toBeVisible();
  // A keyboard that leaves no room below the fold: the bar goes above it.
  await keyboard(page, 440);
  await expect.poll(async () => { const b = (await page.locator('#strip > *').first().boundingBox())!; return Math.round(b.y + b.height); }).toBe(fold.y);
  await keyboard(page, 0);
  await expect(list(page)).toBeVisible();
});

test('what was last touched fills the screen once closed, and back gives the list, at its line', async ({ page }) => {
  await openPhone(page, { os: 'android', room: OPEN });
  await tab(page, 'meetings').tap();
  await page.locator('.ln [data-meeting="daily-cygne"]').tap();
  await expect(list(page)).toHaveAttribute('data-tab', 'meetings');
  await shown(page).locator('h1').tap();
  await resize(page, PHONE);
  await expect(shown(page).locator('h1')).toHaveText('Daily CYGNE');
  await shown(page).locator('.bk').tap();
  await expect(shown(page)).toHaveAttribute('data-tab', 'meetings');
  await expect(shown(page).locator('.ln [data-meeting="daily-cygne"]')).toBeInViewport();

  // The list was touched last: it is the one that stays.
  await resize(page, OPEN);
  await page.locator('.ln [data-meeting="daily-cygne"]').tap();
  await list(page).locator('h1').tap();
  await resize(page, PHONE);
  await expect(shown(page).locator('h1')).toHaveText('Réunions');
  // Opened again, the meeting is still next to it.
  await resize(page, OPEN);
  await expect(shown(page).locator('h1')).toHaveText('Daily CYGNE');
});

test('a list and a page stay at the line they were at', async ({ page }) => {
  await openPhone(page, { os: 'android', room: OPEN });
  for (let i = 0; i < 60; i++) await call(page, 'create_memo', { title: `Visite ${i}`, body: 'Un détail à retenir. '.repeat((i % 5) * 4) });
  await call(page, 'create_memo', { title: 'Longue', body: Array.from({ length: 120 }, (_, i) => `Ligne ${i}, ${'avec sa suite '.repeat(i % 6)}`).join('\n\n') });
  await tab(page, 'notes').tap();
  await notes(page, 'Longue').tap();
  await shown(page).locator('.cm-content').waitFor();
  // Safari has no anchor of its own.
  await page.addStyleTag({ content: '* { overflow-anchor: none !important }' });
  /** The first line whole under the head of what scrolls. */
  const topLine = (which: 'list' | 'page') =>
    page.evaluate((which) => {
      const all = [...document.querySelectorAll<HTMLElement>('.pane:not(.off) > [data-page]:not([inert])')];
      const node = which === 'list' ? all[0] : all.at(-1)!;
      const head = node.querySelector('.pg-top')!.getBoundingClientRect().bottom;
      const line = [...node.querySelectorAll<HTMLElement>('.ln, .cm-line')].find((e) => e.textContent?.trim() && e.getBoundingClientRect().bottom > head + 4)!;
      return line.textContent!.trim().slice(0, 12);
    }, which);
  await scroll(list(page), 0.4);
  await scroll(shown(page), 0.4);
  const [inList, inPage] = [await topLine('list'), await topLine('page')];
  const seen = async () => (await page.waitForTimeout(100), [await topLine('list'), await topLine('page')]);
  await shown(page).locator('.cm-content').dispatchEvent('pointerdown');
  await resize(page, ROOMS.window);
  expect((await seen())[1]).toBe(inPage);
  await resize(page, OPEN);
  expect(await seen()).toEqual([inList, inPage]);
  await list(page).dispatchEvent('pointerdown');
  await resize(page, ROOMS.window);
  expect((await seen())[0]).toBe(inList);
});

test('a transcription stays at the sentence it was at', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  await tab(page, 'meetings').tap();
  await page.locator('.ln [data-meeting="daily-cygne"]').tap();
  await shown(page).locator('[data-transcript]').tap();
  const text = sheet(page).locator('.in-sheet');
  await text.locator('.said').first().waitFor();
  await page.addStyleTag({ content: '* { overflow-anchor: none !important }' });
  const top = () => text.evaluate((e) => [...e.querySelectorAll<HTMLElement>('.said')].find((s) => s.getBoundingClientRect().bottom > e.getBoundingClientRect().top + 4)!.dataset.segment);
  await scroll(text, 0.6);
  const at = await top();
  for (const room of [ROOMS.window, OPEN, ROOMS.duoTable, PHONE]) {
    await resize(page, room);
    await page.waitForTimeout(100);
    expect(await top(), `${room.width} × ${room.height}`).toBe(at);
  }
});

test('between two lines, it is the next one that stays', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  await tab(page, 'meetings').tap();
  await page.locator('.ln [data-meeting="daily-cygne"]').tap();
  await page.addStyleTag({ content: '* { overflow-anchor: none !important }' });
  /** Points from the top of what scrolls, under its head, to `line`. */
  const under = (line: Locator) =>
    line.evaluate((e) => {
      const part = e.closest('.pg, .in-sheet')!;
      return e.getBoundingClientRect().top - Math.max(part.getBoundingClientRect().top, part.querySelector('.pg-top')?.getBoundingClientRect().bottom ?? 0);
    });
  const stays = async (part: Locator, line: Locator) => {
    await line.waitFor();
    await scrollTo(part, (await part.evaluate((e) => e.scrollTop)) + (await under(line)) - 4);
    for (const [change, room] of Object.entries({ keyboard: { ...PHONE, keyboard: 280 }, open: OPEN, window: ROOMS.window, closed: PHONE })) {
      await resize(page, room);
      await page.waitForTimeout(100);
      expect(Math.abs((await under(line)) - 4), `${await line.innerText()}, ${change}`).toBeLessThan(3);
    }
  };
  // In a card, then out of the cards.
  await stays(shown(page), shown(page).locator('li', { hasText: 'APP-1251 bloqué' }));
  await stays(shown(page), shown(page).getByRole('heading', { name: 'Questions ouvertes' }));
  await shown(page).locator('[data-transcript]').tap();
  await stays(sheet(page).locator('.in-sheet'), sheet(page).getByRole('heading', { name: 'Pagination du batch de stations' }));
});

test('a long paragraph stays at the words that were read', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  const words = Array.from({ length: 900 }, (_, i) => `mot${i + 1}`).join(' ');
  await call(page, 'create_memo', { title: 'Un long texte', body: `Le début.\n\n${words}` });
  await openNote(page, 'Un long texte');
  await page.addStyleTag({ content: '* { overflow-anchor: none !important }' });
  /** The number of the first word seen under the head of the page. */
  const first = () =>
    shown(page).evaluate((e) => {
      const box = e.getBoundingClientRect();
      const line = e.querySelector('.cm-line:last-child')!.getBoundingClientRect();
      const at = document.caretPositionFromPoint(line.left + 60, Math.max(box.top, e.querySelector('.pg-top')!.getBoundingClientRect().bottom) + 14)!;
      return +/mot(\d+)/.exec(at.offsetNode.textContent!.slice(at.offset))![1];
    });
  await scroll(shown(page), 0.7);
  const read = await first();
  expect(read).toBeGreaterThan(400);
  for (const room of [OPEN, ROOMS.window, PHONE]) {
    await resize(page, room);
    await page.waitForTimeout(150);
    await page.clock.runFor(200);
    // A few lines of it, never another part of the text.
    expect(Math.abs((await first()) - read), `${room.width} × ${room.height}`).toBeLessThan(25);
  }
});

test('the place is not taken from a screen that has just changed', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  await tab(page, 'meetings').tap();
  await page.locator('.ln [data-meeting="daily-cygne"]').tap();
  await shown(page).locator('[data-transcript]').tap();
  const text = sheet(page).locator('.in-sheet');
  await text.locator('.said').first().waitFor();
  await page.addStyleTag({ content: '* { overflow-anchor: none !important }' });
  const top = () => text.evaluate((e) => [...e.querySelectorAll<HTMLElement>('.said')].find((s) => s.getBoundingClientRect().bottom > e.getBoundingClientRect().top + 4)!.dataset.segment);
  await scroll(text, 0.6);
  const at = await top();
  // The finger has just moved, and the page has its new width before it is told of it.
  await text.evaluate((e) => new Promise((seen) => (e.addEventListener('scroll', seen, { once: true }), (e.scrollTop += 1))));
  const early = await page.addStyleTag({ content: '#app { right: calc(100vw - 300px) !important }' });
  await page.clock.runFor(200);
  await early.evaluate((e) => (e as Element).remove());
  await resize(page, OPEN);
  await page.waitForTimeout(100);
  expect(await top()).toBe(at);
});

test('opened, the page that filled the screen has its line in sight in the list', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  for (let i = 0; i < 60; i++) await call(page, 'create_memo', { title: `Visite ${i}`, body: 'Un détail à retenir. '.repeat((i % 5) * 4) });
  await tab(page, 'notes').tap();
  const line = list(page).locator('[aria-current=true]');
  // Its last whole line, then a list left somewhere else.
  await notes(page, 'Visite 20').scrollIntoViewIfNeeded();
  await notes(page, 'Visite 20').tap();
  await shown(page).locator('.cm-content').waitFor();
  await scroll(page.locator('.pg[data-tab=notes]:not([data-kind])'), 0);
  await resize(page, OPEN);
  await expect(line).toContainText('Visite 20');
  await expect(line).toBeInViewport({ ratio: 0.9 });
  // The list touched last stays where the finger left it.
  await list(page).locator('h1').tap();
  await scroll(list(page), 0);
  await resize(page, PHONE);
  await resize(page, OPEN);
  await page.waitForTimeout(100);
  expect(await list(page).evaluate((e) => e.scrollTop)).toBe(0);
});

test('an open sheet stays open, with what was typed in it', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  await tab(page, 'actions').tap();
  await shown(page).locator('.act .main').first().tap();
  const field = sheet(page).locator('textarea');
  await field.fill('Prévenir Sophie et Karim');
  await resize(page, OPEN);
  await expect(sheet(page)).toBeInViewport();
  await expect(field).toHaveValue('Prévenir Sophie et Karim');
  await expect(field).toBeFocused();
  await resize(page, PHONE);
  await expect(field).toHaveValue('Prévenir Sophie et Karim');
  await sheet(page).getByRole('button', { name: 'Enregistrer' }).tap();
  await expect(shown(page).locator('.act').first()).toContainText('Prévenir Sophie et Karim');
});

test('an action opens beside its list with its meeting, and what was typed is kept when another is opened', async ({ page }) => {
  await openPhone(page, { os: 'android', room: OPEN });
  await tab(page, 'actions').tap();
  await shown(page).locator('.act .main').first().tap();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(shown(page).getByRole('heading', { name: 'Daily CYGNE' })).toBeVisible();
  await shown(page).locator('textarea').first().fill('Prévenir Sophie et Karim');
  await list(page).locator('.act .main').nth(1).tap();
  await expect(list(page).locator('.act').first()).toContainText('Prévenir Sophie et Karim');
  await expect(shown(page).locator('textarea').first()).toHaveValue('Ajouter le déverrouillage en deux temps dans ms-fleet');
});

test('a line slid when the phone is folded goes back to its place, and nothing is done', async ({ page }) => {
  await openPhone(page, { os: 'android', room: OPEN });
  await tab(page, 'notes').tap();
  const line = notes(page, 'Atelier du jeudi');
  const box = (await line.boundingBox())!;
  await drag(page, { x: box.x + box.width - 20, y: box.y + 20 }, { x: box.x + 60, y: box.y + 20 }, { hold: true });
  await expect(page.locator('[data-ready]')).toHaveCount(1);
  // Without the browser taking the finger away, as it does with the size: a phone may leave it.
  await page.evaluate(() => dispatchEvent(new Event('resize')));
  await expect(page.locator('[data-ready], [data-to]')).toHaveCount(0);
  await letGo(page);
  await resize(page, PHONE);
  await expect(notes(page, 'Atelier du jeudi')).toBeVisible();
  await expect(page.locator('.toast')).toHaveCount(0);
});

test('a recording never notices: one start, no pause, and what is being noted stays', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  const id = await startsRecording(page);
  await page.clock.runFor(4000);
  const cover = page.locator('[data-recording]');
  await cover.getByRole('textbox').fill('Garder l’export');
  for (const room of [OPEN, { ...ROOMS.duoTable }, ROOMS.half, ROOMS.window, PHONE, OPEN]) {
    await resize(page, room);
    await page.clock.runFor(1000);
    await expect(cover).toBeVisible();
    await expect(cover.getByRole('textbox')).toHaveValue('Garder l’export');
    await expect(cover.getByRole('textbox')).toBeFocused();
  }
  // The tabs stay in reach beside it, not what it covers.
  await expect(page.getByRole('navigation')).toBeVisible();
  await expect(page.locator('section.on-air')).toHaveCount(1);
  await expect(page.locator('[inert] section.on-air')).toHaveCount(1);
  // Open, what is said shows next to it.
  await expect(cover.locator('.live')).toBeVisible();
  const live = await call<{ state: string; meeting: { id: string } }>(page, 'live_state');
  expect([live.state, live.meeting.id]).toEqual(['listening', id]);
  await cover.getByRole('textbox').press('Enter');
  await expect(cover.locator('.mine')).toContainText('Garder l’export');
});

test('a note typed during a recording is not cut in two by the phone that takes its keyboard away to fold', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  await startsRecording(page);
  await page.clock.runFor(4000);
  const cover = page.locator('[data-recording]');
  const field = cover.getByRole('textbox');
  const notes = cover.locator('.mine .ln');
  await field.tap();
  await resize(page, { ...PHONE, keyboard: 280 });
  await page.keyboard.type('Relire le plan');
  // The keyboard goes first, then the page has its new size.
  await resize(page, PHONE);
  await expect(field).not.toBeFocused();
  await page.clock.runFor(500);
  await resize(page, OPEN);
  await page.clock.runFor(3000);
  await expect(field).toBeFocused();
  await page.keyboard.type(' avant jeudi');
  await expect(field).toHaveValue('Relire le plan avant jeudi');
  await expect(notes).toHaveCount(0);
  // Closed by the user, it is one of the notes.
  await resize(page, { ...OPEN, keyboard: 300 });
  await page.clock.runFor(800);
  await resize(page, OPEN);
  await page.clock.runFor(3000);
  await expect(notes).toHaveCount(1);
  await expect(notes).toContainText('Relire le plan avant jeudi');
  await expect(field).toHaveValue('');
});

test('beside the notes, what is said stays at its last sentence whatever the screen becomes, until the user goes up in it', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  await startsRecording(page);
  const live = page.locator('[data-recording] .live');
  const left = () => live.evaluate((e) => Math.round(e.scrollHeight - e.scrollTop - e.clientHeight));
  await page.clock.runFor(120_000);
  for (const room of [OPEN, { ...ROOMS.duoTable }, ROOMS.half, OPEN]) {
    await resize(page, room);
    if (room === ROOMS.half) continue;
    await expect.poll(left).toBeLessThan(2);
    await expect.poll(() => live.evaluate((e) => e.scrollTop)).toBeGreaterThan(50);
  }
  await live.locator('li').last().tap();
  await live.evaluate((e) => new Promise((seen) => (e.addEventListener('scroll', seen, { once: true }), (e.scrollTop = 0))));
  await page.clock.runFor(30_000);
  await resize(page, PHONE);
  await resize(page, { ...ROOMS.duoTable });
  await page.clock.runFor(500);
  expect(await left()).toBeGreaterThan(60);
});

test('the settings are there once: at the top of the day, or under the tabs when these are on the side', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  const settings = page.getByRole('button', { name: 'Réglages' });
  await expect(settings).toHaveCount(1);
  await expect(shown(page).getByRole('button', { name: 'Réglages' })).toBeVisible();
  await resize(page, OPEN);
  await expect(settings).toHaveCount(1);
  await expect(page.getByRole('navigation').getByRole('button', { name: 'Réglages' })).toBeVisible();
  // Under its clock, an iPhone Duo has room for the tabs only.
  await resize(page, ROOMS.duoClosed);
  await expect(settings).toHaveCount(1);
  await expect(shown(page).getByRole('button', { name: 'Réglages' })).toBeVisible();
  await settings.tap();
  await expect(shown(page).locator('h1')).toHaveText('Réglages');
});

for (const name of ['duoClosed', 'duoLeft', 'duoRight', 'duoOpen', 'duoBook'] as const)
  test(`an iPhone Duo never hides a button behind its clock, its camera or another button: ${name}`, async ({ page }) => {
    const { taken, ...room } = ROOMS[name];
    await openPhone(page, { room: ROOMS[name] });
    /** What is touched and in sight: the tabs, the microphone and the buttons at the top of the page. */
    const buttons = () =>
      page.locator('.rail button, .pane:not(.off) .pg:not([data-place=hidden]) .pg-top button, .pane:not(.off) .pg:not([data-place=hidden]) .srch').evaluateAll((all) =>
        all.map((e) => ({ name: e.getAttribute('aria-label') ?? e.textContent!.trim(), box: e.getBoundingClientRect().toJSON() as DOMRect })).filter((b) => b.box.width > 0 && b.box.y >= 0),
      );
    const meet = (a: { x: number; y: number; width: number; height: number }, b: typeof a) => a.x + a.width > b.x + 1 && b.x + b.width > a.x + 1 && a.y + a.height > b.y + 1 && b.y + b.height > a.y + 1;
    for (const where of ['today', 'notes', 'meetings', 'actions'] as const) {
      await tab(page, where).tap();
      if (where === 'notes') await notes(page, 'reprise sur erreur').tap();
      if (where === 'meetings') await page.locator('.ln [data-meeting="daily-cygne"]').tap();
      await page.clock.runFor(700);
      const seen = await buttons();
      expect(seen.length, where).toBeGreaterThan(4);
      for (const [i, b] of seen.entries()) {
        const { x, y, right, bottom } = b.box;
        // Off the round corners of the screen, which have no margin where the strip is.
        expect(x >= 0 && y >= 12 && right <= room.width && bottom <= room.height - 8, `${where}, ${b.name} in the screen: ${x},${y} ${right},${bottom}`).toBe(true);
        for (const t of taken) expect(meet(b.box, t), `${where}, ${b.name} behind what the phone shows`).toBe(false);
        for (const other of seen.slice(i + 1)) expect(meet(b.box, other.box), `${where}, ${b.name} over ${other.name}`).toBe(false);
      }
      if (where === 'notes' || where === 'meetings') await page.keyboard.press('Escape');
    }
  });

test('while a keyboard is up, the strip of an iPhone Duo has the buttons of the page, and no tab over them', async ({ page }) => {
  await openPhone(page, { room: ROOMS.duoOpen });
  await openNote(page);
  await shown(page).locator('.cm-content').tap();
  await keyboard(page, 264);
  await expect(page.locator('html.kb')).toHaveCount(1);
  await expect(page.getByRole('navigation')).not.toBeVisible();
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  await expect(sheet(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await keyboard(page, 0);
  await expect(page.getByRole('navigation')).toBeVisible();
});

test('nothing starts, opens or is touched by unfolding', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  for (const name of ['today', 'notes', 'meetings', 'actions'] as const) {
    await tab(page, name).tap();
    await resize(page, OPEN);
    await expect(page.locator('.pane:not(.off) > [data-place=page][data-page]')).toHaveCount(0);
    await resize(page, PHONE);
    await expect(shown(page)).toHaveCount(1);
  }
  expect((await call<{ state: string }>(page, 'live_state')).state).toBe('idle');
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('a confidential note stays hidden in the list of open apps, beside its list and under another page', async ({ page }) => {
  await openPhone(page, { os: 'android', room: PHONE });
  const hidden = () => page.evaluate(() => document.documentElement.hasAttribute('data-hidden-in-switcher'));
  await openNote(page, 'Préparer mon point individuel');
  await expect.poll(hidden).toBe(true);
  await resize(page, OPEN);
  expect(await hidden()).toBe(true);
  await list(page).locator('h1').tap();
  await resize(page, PHONE);
  // The list is in front, the note one gesture away.
  await expect(shown(page).locator('h1')).toHaveText('Notes');
  expect(await hidden()).toBe(true);
  await resize(page, OPEN);
  await notes(page, 'reprise sur erreur').tap();
  await expect.poll(hidden).toBe(false);
});

test('a keyboard goes from one page to the other, and Escape closes only what has the screen', async ({ page }) => {
  await openPhone(page, { room: ROOMS.duoOpen });
  await tab(page, 'meetings').tap();
  await page.locator('.ln [data-meeting="daily-cygne"]').tap();
  await expect(page.getByRole('region', { name: 'Réunions' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Réunion', exact: true })).toBeFocused();
  await page.keyboard.press('F6');
  await expect(list(page).locator('[aria-current=true]')).toBeFocused();
  await page.keyboard.press('F6');
  await expect(shown(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(shown(page).locator('h1')).toHaveText('Daily CYGNE');
  await expect(list(page).locator('[aria-current=true]')).toBeFocused();
  await resize(page, ROOMS.duoClosed);
  await expect(shown(page)).toHaveAttribute('data-place', 'alone');
  await page.keyboard.press('Escape');
  await expect(shown(page).locator('h1')).toHaveText('Réunions');
});

test('opening a note next to 3 000 does not draw the list again', async ({ page }) => {
  await openPhone(page, { room: ROOMS.duoOpen });
  await page.evaluate(() => {
    const m = (window as unknown as { __stenoMock: { invokeNow: (c: string, a: unknown) => unknown } }).__stenoMock;
    for (let i = 0; i < 3000; i++) m.invokeNow('create_memo', { title: `Note ${i}`, body: `Détail ${i}.` });
  });
  await tab(page, 'notes').tap();
  await notes(page, 'Note 2999').tap();
  await shown(page).locator('.cm-content').waitFor();
  await page.evaluate(() => {
    const count = ((window as unknown as { drawn: { added: number; changed: number } }).drawn = { added: 0, changed: 0 });
    new MutationObserver((all) => {
      for (const m of all) m.type === 'childList' ? (count.added += m.addedNodes.length) : count.changed++;
    }).observe(document.querySelector('[data-place=list]')!, { subtree: true, childList: true, attributes: true, characterData: true });
  });
  await notes(page, 'Note 2995').tap();
  await expect(shown(page).locator('.cm-content')).toContainText('Détail 2995');
  const drawn = await page.evaluate(() => (window as unknown as { drawn: { added: number; changed: number } }).drawn);
  expect(drawn.added).toBe(0);
  // The line left and the line opened, and little else.
  expect(drawn.changed).toBeLessThan(12);
});
