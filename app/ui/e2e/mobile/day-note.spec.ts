// The note of the day on the phone (#1459, #1178): its card on « Aujourd'hui », the sheet that adds a line to it, and the days
// gathered behind one line of « Notes ».
import { expect, test, type Page } from '@playwright/test';
import { call, emit, list, longPress, openPhone, ROOMS, sheet, shown, slide, tab, type Phone } from './phone';

type DayNote = { id: number; day: string; line_count: number };
const card = (page: Page) => shown(page).locator('[data-day-card]');
const addRow = (page: Page) => card(page).locator('[data-add-line]');
const field = (page: Page) => sheet(page).getByRole('textbox', { name: /^(Ligne|Line)$/ });
const send = (page: Page) => sheet(page).getByRole('button', { name: /^(Ajouter|Add)$/ });
const note = (page: Page) => call<DayNote | null>(page, 'get_day_note');
/** As a line from a computer: the core writes it, the phone hears of it. */
const elsewhere = async (page: Page, text: string) => {
  await call(page, 'add_day_note_line', { text });
  await page.clock.runFor(1000);
};
type Mock = { fail: (cmd: string, why: string | false) => void; seedDayNote: (day: string, title: string, body?: string) => number };
const fails = (page: Page, cmd: string, why: string | false) =>
  page.evaluate(([c, w]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.fail(c as string, w as string | false), [cmd, why] as const);
async function add(page: Page, text: string) {
  await addRow(page).tap();
  await field(page).fill(text);
  await send(page).tap();
}

for (const os of ['ios', 'android'] as const)
  test(`a line is added from « Aujourd’hui », and its note shows once (${os})`, async ({ page }) => {
    await openPhone(page, { os });
    // Nothing is made by looking.
    await expect(addRow(page)).toHaveText('Ajouter une ligne à la note du jour');
    expect(await note(page)).toBeNull();
    await addRow(page).tap();
    await expect(field(page)).toBeFocused();
    await expect(send(page)).toBeDisabled();
    await field(page).fill('  ');
    await expect(send(page)).toBeDisabled();
    await field(page).fill('Rappeler le loueur de la salle');
    await send(page).tap();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(card(page)).toContainText('Note du jour');
    await expect(card(page)).toContainText('1 ligne');
    await expect(card(page)).toContainText('14:05');
    await expect(card(page)).toContainText('Rappeler le loueur de la salle');
    await expect(addRow(page)).toHaveText('Ajouter une ligne');
    // Not said a second time in « La journée ».
    await expect(shown(page).locator('.day').getByText('Jeudi 26 novembre 2026')).toHaveCount(0);
    await card(page).locator('[data-day-note]').tap();
    await expect(shown(page).locator('.cm-content')).toContainText('Rappeler le loueur de la salle');
  });

test('the card shows the last three lines, and no text of a confidential note', async ({ page }) => {
  await openPhone(page);
  for (const text of ['Un', 'Deux', 'Trois', 'Quatre']) await elsewhere(page, `Point ${text}`);
  await expect(card(page)).toContainText('4 lignes');
  await expect(card(page)).not.toContainText('Point Un');
  for (const text of ['Deux', 'Trois', 'Quatre']) await expect(card(page)).toContainText(`Point ${text}`);
  const { id } = (await note(page))!;
  await call(page, 'update_memo', { id, confidential: true });
  await page.clock.runFor(1000);
  await expect(card(page)).toContainText('Confidentielle');
  await expect(card(page)).not.toContainText('Point');
  await expect(card(page)).not.toContainText('lignes');
  await expect(addRow(page)).toHaveText('Ajouter une ligne');
});

test('a refused line stays in the field with the reason, and is sent again', async ({ page }) => {
  await openPhone(page);
  await fails(page, 'add_day_note_line', 'Le projet de la note du jour est archivé.');
  await add(page, 'Commander les badges');
  await expect(page.getByRole('alert')).toContainText('Le projet de la note du jour est archivé.');
  await expect(field(page)).toHaveValue('Commander les badges');
  await fails(page, 'add_day_note_line', false);
  await send(page).tap();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(card(page)).toContainText('Commander les badges');
});

test('a sheet closed without sending keeps what was typed', async ({ page }) => {
  await openPhone(page);
  await addRow(page).tap();
  await field(page).fill('Voir avec Camille\npour le stand');
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await addRow(page).tap();
  await expect(field(page)).toHaveValue('Voir avec Camille\npour le stand');
});

test('two touches on « Ajouter » send one line', async ({ page }) => {
  await openPhone(page);
  await addRow(page).tap();
  await field(page).fill('Une seule fois');
  await page.evaluate(() => (window as unknown as { __stenoMock: { slow: (c: string, ms: number) => void } }).__stenoMock.slow('add_day_note_line', 500));
  await send(page).evaluate((b: HTMLElement) => (b.click(), b.click()));
  await page.clock.runFor(2000);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(card(page)).toContainText('1 ligne');
});

test('the card follows what happens elsewhere, and keeps what it shows when a read fails', async ({ page }) => {
  await openPhone(page);
  await expect(addRow(page)).toHaveText('Ajouter une ligne à la note du jour');
  await elsewhere(page, 'Depuis l’ordinateur');
  await expect(card(page)).toContainText('Depuis l’ordinateur');
  await fails(page, 'get_day_note', 'Lecture impossible.');
  await elsewhere(page, 'Une autre');
  await expect(card(page)).toContainText('Depuis l’ordinateur');
  await fails(page, 'get_day_note', false);
  await emit(page, 'steno://memos', { id: null, change: 'meta', memo: null, write_id: null, links_changed: false });
  await page.clock.runFor(1000);
  await expect(card(page)).toContainText('Une autre');
  await call(page, 'delete_memo', { id: (await note(page))!.id });
  await page.clock.runFor(1000);
  await expect(addRow(page)).toHaveText('Ajouter une ligne à la note du jour');
});

test('at midnight the card is the new day’s', async ({ page }) => {
  await openPhone(page, { at: '2026-11-26T23:59:30+01:00' });
  await elsewhere(page, 'La veille');
  await expect(card(page)).toContainText('La veille');
  await page.clock.runFor(60_000);
  await expect(addRow(page)).toHaveText('Ajouter une ligne à la note du jour');
});

test('nothing of it on the very first day', async ({ page }) => {
  await openPhone(page, { empty: true });
  await expect(shown(page).getByRole('button', { name: 'Écrire une note…' })).toBeVisible();
  await page.clock.runFor(1000);
  await expect(card(page)).toHaveCount(0);
});

test('in English', async ({ page }) => {
  await openPhone(page, { lang: 'en' });
  await expect(addRow(page)).toHaveText('Add a line to today’s note');
  await add(page, 'Book the room');
  await expect(card(page)).toContainText('Today’s note');
  await expect(card(page)).toContainText('1 line');
  await tab(page, 'notes').tap();
  await expect(shown(page).locator('[data-day-group]')).toContainText('Daily notes');
  await expect(shown(page).locator('[data-day-group]')).toContainText('1 note · last today');
});

for (const room of ['foldOpen', 'duoOpen', 'duoTable'] as const)
  test(`the card stays in the day’s column: ${room}`, async ({ page }) => {
    await openPhone(page, { os: room === 'foldOpen' ? 'android' : 'ios', room: ROOMS[room] });
    await elsewhere(page, 'Sur grand écran');
    const [day, box, actions] = await Promise.all(
      [shown(page).locator('.day'), card(page), shown(page).locator('section.open')].map((l) => l.boundingBox()),
    );
    expect(box!.x).toBeLessThan(day!.x + 40);
    expect(box!.x + box!.width).toBeLessThanOrEqual(day!.x + day!.width + 40);
    expect(box!.y + box!.height).toBeLessThanOrEqual(day!.y);
    // What is left to do is beside the day, or below the fold.
    if (room === 'duoTable') expect(actions!.y).toBeGreaterThan(ROOMS.duoTable.fold.y);
    else expect(actions!.x).toBeGreaterThan(box!.x + box!.width - 1);
    if (room === 'duoTable') expect(box!.y + box!.height).toBeLessThan(ROOMS.duoTable.fold.y);
  });

/** Days as a computer left them: 40 in a row up to yesterday, then two older ones. */
async function seedDays(page: Page, phone: Phone = {}) {
  await openPhone(page, phone);
  await page.evaluate(() => {
    const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
    for (let n = 1; n <= 40; n++) {
      const d = new Date(2026, 10, 26 - n);
      const day = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
      mock.seedDayNote(day, `Journal du ${day}`, `- **09:00** Relevé ${n}`);
    }
    mock.seedDayNote('2025-03-03', 'Journal ancien', '- **09:00** Archive');
  });
  await page.clock.runFor(1000);
  await tab(page, 'notes').tap();
}
const group = (page: Page) => shown(page).locator('[data-day-group]');
const lines = (page: Page) => shown(page).locator('[data-note]');

test('« Notes » gathers the days behind one line, and opens them by month, page after page', async ({ page }) => {
  await seedDays(page);
  await expect(group(page)).toContainText('41 notes · dernière hier');
  await expect(lines(page).filter({ hasText: 'Journal' })).toHaveCount(0);
  await group(page).getByRole('button').tap();
  await expect(shown(page).getByRole('heading', { name: 'Notes du jour' })).toBeVisible();
  await expect(shown(page).getByRole('heading', { name: 'novembre 2026' })).toBeVisible();
  await expect(lines(page).first()).toContainText('Journal du 2026-11-25');
  // Under its month: an hour alone would be of today.
  await expect(lines(page).first().locator('time')).toHaveText('Hier');
  // The next pages come as the end of the list is near.
  await expect(async () => {
    await shown(page).evaluate((e) => e.scrollTo(0, e.scrollHeight));
    await page.clock.runFor(500);
    await expect(lines(page)).toHaveCount(41, { timeout: 200 });
  }).toPass();
  await expect(shown(page).getByRole('heading', { name: 'octobre 2026' })).toHaveCount(1);
  await expect(shown(page).getByRole('heading', { name: 'mars 2025' })).toHaveCount(1);
  await lines(page).filter({ hasText: 'Journal ancien' }).tap();
  await expect(shown(page).locator('.cm-content')).toContainText('Archive');
  await shown(page).getByRole('button', { name: 'Retour : Notes du jour' }).tap();
});

test('a day deleted or pinned leaves the days, and the search still finds each', async ({ page }) => {
  await seedDays(page);
  await group(page).getByRole('button').tap();
  await slide(page, shown(page).locator('.ln').filter({ hasText: 'Journal du 2026-11-25' }), 'left');
  await expect(lines(page).first()).toContainText('Journal du 2026-11-24');
  await slide(page, shown(page).locator('.ln').filter({ hasText: 'Journal du 2026-11-24' }), 'right');
  await expect(lines(page).first()).toContainText('Journal du 2026-11-23');
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await expect(group(page)).toContainText('39 notes · dernière le 23 novembre');
  // The pinned one is with the pinned notes, before the line.
  const pinned = lines(page).filter({ hasText: 'Journal du 2026-11-24' });
  await expect(pinned).toHaveCount(1);
  expect((await pinned.boundingBox())!.y).toBeLessThan((await group(page).boundingBox())!.y);
  await shown(page).getByRole('button', { name: 'Rechercher dans les notes' }).tap();
  await shown(page).getByRole('searchbox').fill('Archive');
  await page.clock.runFor(1000);
  await expect(shown(page).getByText('Journal ancien')).toBeVisible();
});

test('the filter of « Notes » applies, and no line is shown when it keeps no day', async ({ page }) => {
  await seedDays(page);
  const { memos } = await call<{ memos: { id: number }[] }>(page, 'list_day_notes', { filter: {}, limit: 2 });
  await call(page, 'set_memo_tags', { id: memos[0].id, tags: ['chantier'] });
  await page.clock.runFor(1000);
  await shown(page).locator('.cps').getByRole('button', { name: 'chantier' }).tap();
  await expect(group(page)).toContainText('1 note · dernière hier');
  await group(page).getByRole('button').tap();
  await expect(lines(page)).toHaveCount(1);
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await longPress(page, group(page).getByRole('button'));
  await call(page, 'delete_memo', { id: memos[0].id });
  await page.clock.runFor(1000);
  await expect(group(page)).toHaveCount(0);
});

test('on two pages, a day opens beside the days', async ({ page }) => {
  await seedDays(page, { os: 'android', room: ROOMS.foldOpen });
  await group(page).getByRole('button').tap();
  await expect(list(page).getByRole('heading', { name: 'Notes du jour' })).toBeVisible();
  await expect(page.getByText('Choisissez une note, elle s’ouvre ici.')).toBeVisible();
  await list(page).locator('[data-note]').first().tap();
  await expect(shown(page).locator('.cm-content')).toContainText('Relevé 1');
  await expect(list(page).locator('[aria-current=true]')).toHaveCount(1);
});
