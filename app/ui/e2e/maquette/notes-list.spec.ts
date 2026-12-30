// The header and the rows of the « Notes » list against the fake backend (mock.ts): one labelled
// « Nouvelle note » (the sidebar's, the header's being an icon, #1265), the import as a button of
// its own, and the notes taken in meetings (#1297).
import { expect, test, type Page } from '@playwright/test';

const notesList = (page: Page) => page.locator('main').getByRole('region', { name: 'Liste des notes' });

test('the header gives « Nouvelle note » as an icon and the import as its own button', async ({ page }) => {
  await page.goto('/#/notes');
  const list = notesList(page);
  const fresh = list.getByRole('link', { name: 'Nouvelle note', exact: true });
  await expect(fresh).toHaveAttribute('title', 'Nouvelle note');
  await expect(fresh).toHaveText('');
  // The sidebar's « + », not the pencil of « Notes »: both read as the same action.
  expect(await fresh.locator('svg').innerHTML()).toBe(await page.locator('a.new-note svg').innerHTML());
  // No « … » here: that menu is the open note's.
  await expect(list.getByRole('button', { name: 'Actions sur les notes' })).toHaveCount(0);
  const importer = list.getByRole('button', { name: 'Importer des notes…', exact: true });
  await expect(importer).toHaveAttribute('title', 'Importer des notes…');
  await importer.click();
  await expect(page.getByRole('dialog', { name: 'Importer des notes' })).toBeVisible();
});

// The seeded meeting with notes is the daily; the others are given theirs here.
type Mock = { invokeNow(cmd: string, args?: Record<string, unknown>): unknown };
const invoke = (page: Page, cmd: string, args: Record<string, unknown> = {}) =>
  page.evaluate(([c, a]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.invokeNow(c as string, a as Record<string, unknown>), [cmd, args] as const);

const meetingRows = (page: Page) => notesList(page).locator('a[data-meeting-row]');
const noteRows = (page: Page) => notesList(page).locator('a.mitem:not([data-meeting-row])');

async function openList(page: Page) {
  await page.goto('/#/notes');
  await expect(meetingRows(page).first()).toBeVisible();
}

test('the notes taken in a meeting are a row that opens the meeting on « Mes notes » (#1297)', async ({ page }) => {
  await openList(page);
  await expect(meetingRows(page)).toHaveCount(1);
  const row = meetingRows(page).first();
  await expect(row).toContainText('Vérifier le quota de l\'API des stations');
  await expect(row).toContainText('Réunion');
  await row.click();
  await expect(page).toHaveURL(/#\/meetings\/[^?]+\?tab=notes$/);
  await expect(page.locator('#notes-body')).toBeVisible();
  await expect(page.locator('#notes')).toBeInViewport();
});

test('« Hors réunion » and « Prises en réunion » filter the list (#1297)', async ({ page }) => {
  await openList(page);
  const list = notesList(page);
  const origin = list.getByRole('combobox', { name: 'Origine des notes' });
  await expect(origin.locator('option:checked')).toHaveText('Toutes les notes');
  await expect(noteRows(page)).toHaveCount(4);

  await origin.selectOption({ label: 'Prises en réunion' });
  await expect(noteRows(page)).toHaveCount(0);
  await expect(meetingRows(page)).toHaveCount(1);
  await expect(list.getByRole('status')).toHaveText('1 note trouvée');

  await origin.selectOption({ label: 'Hors réunion' });
  await expect(noteRows(page)).toHaveCount(4);
  await expect(meetingRows(page)).toHaveCount(0);
  await expect(list.getByRole('status')).toHaveText('4 notes trouvées');

  // Not remembered from one visit to the next.
  await page.goto('/#/meetings');
  await expect(list).toBeHidden();
  await page.goto('/#/notes');
  await expect(origin.locator('option:checked')).toHaveText('Toutes les notes');

  // A folder or a tag is about notes only.
  await list.getByRole('combobox', { name: 'Étiquette' }).selectOption('idée');
  await expect(noteRows(page)).toHaveCount(1);
  await expect(meetingRows(page)).toHaveCount(0);

  // Nothing typed in any meeting: said where they come from.
  await list.getByRole('combobox', { name: 'Étiquette' }).selectOption('');
  await origin.selectOption({ label: 'Prises en réunion' });
  const id = (await meetingRows(page).first().getAttribute('href'))!.split('/')[2].split('?')[0];
  await invoke(page, 'trash_meeting', { id });
  await expect(meetingRows(page)).toHaveCount(0);
  await expect(list.locator('[data-notes-list]')).toContainText('Les notes tapées pendant une réunion arrivent ici.');
});

test('a meeting row is read-only: not selected, not dragged, only opened (#1297)', async ({ page }) => {
  await openList(page);
  const list = notesList(page);
  const row = meetingRows(page).first();
  await expect(row).toHaveAttribute('draggable', 'false');

  await row.click({ modifiers: ['ControlOrMeta'] });
  await row.click({ modifiers: ['Shift'] });
  await expect(page).toHaveURL(/#\/notes$/);
  await expect(list.getByRole('toolbar', { name: 'Actions sur la sélection' })).toBeHidden();

  await list.locator('[data-notes-list]').focus();
  await page.keyboard.press('ControlOrMeta+a');
  await expect(list.getByRole('toolbar', { name: 'Actions sur la sélection' })).toContainText('4 notes sélectionnées');
  await expect(list.locator('[data-notes-list]').getByRole('checkbox')).toHaveCount(4);

  await row.click({ button: 'right' });
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem')).toHaveText(['Ouvrir la réunion']);
  await menu.getByRole('menuitem').click();
  await expect(page).toHaveURL(/#\/meetings\/[^?]+\?tab=notes$/);
});

test('a search finds the meetings’ notes, after the user’s own, under a heading (#1297)', async ({ page }) => {
  await openList(page);
  const list = notesList(page);
  const found = (await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.invokeNow('list_meeting_notes', {}))) as { meetings: { meeting_id: string }[] };
  await invoke(page, 'add_note', { meetingId: found.meetings[0].meeting_id, text: 'Reprise sur erreur à prévoir' });
  await list.getByRole('searchbox', { name: 'Rechercher dans les notes' }).fill('reprise');
  await expect(list.getByRole('status')).toHaveText(/notes? trouvées?/);
  await expect(meetingRows(page)).toHaveCount(1);
  await expect(list.locator('[data-notes-meetings-heading]')).toHaveText('Prises en réunion');
  const order = await list.locator('[data-notes-list]').evaluate((el) =>
    [...el.querySelectorAll('a.mitem, [data-notes-meetings-heading]')].map((x) => (x.matches('[data-meeting-row]') ? 'meeting' : x.matches('a') ? 'note' : 'heading')),
  );
  expect(order.slice(-2)).toEqual(['heading', 'meeting']);
  expect(order.filter((x) => x === 'note').length).toBeGreaterThan(0);
});

test('the list follows the notepads and the meetings (#1297)', async ({ page }) => {
  await openList(page);
  const list = notesList(page);
  const id = (await meetingRows(page).first().getAttribute('href'))!.split('/')[2].split('?')[0];
  const row = meetingRows(page).first();

  await invoke(page, 'rename_meeting', { id, title: 'Point Cygne' });
  await expect(row).toContainText('Point Cygne');

  // Confidential: its title and a lock, never its text.
  await invoke(page, 'set_confidential', { id, on: true });
  await expect(row).toContainText('Confidentielle');
  await expect(row).not.toContainText('quota');

  await invoke(page, 'trash_meeting', { id });
  await expect(meetingRows(page)).toHaveCount(0);
  await invoke(page, 'restore_meeting', { id });
  await expect(meetingRows(page)).toHaveCount(1);
  await expect(list.locator('[data-notes-list]')).toContainText('Point Cygne');
});

const listScroll = (page: Page) => notesList(page).locator('[data-notes-list]');
const origin = (page: Page) => notesList(page).getByRole('combobox', { name: 'Origine des notes' });
const sidebar = (page: Page, name: string) => page.locator('#side-nav, nav').getByRole('link', { name, exact: false }).first();
const idOf = async (row: ReturnType<typeof meetingRows>) => (await row.getAttribute('href'))!.split('/')[2].split('?')[0];
/** Lets what was scrolled into view be painted: a row's height is only an estimate until then. */
const painted = (page: Page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
/** Where the row sits in the list, from the top of what the list shows. */
const offsetOf = (page: Page, id: string) =>
  page.evaluate((meetingId) => {
    const row = document.querySelector(`a[href*="/meetings/${meetingId}?"]`)!;
    return Math.round(row.getBoundingClientRect().top - row.closest('[data-notes-list]')!.getBoundingClientRect().top);
  }, id);

/** Notes in eight meetings, then `notes` notes outside meetings, which are more recent. */
async function fill(page: Page, notes = 0) {
  await openList(page);
  await page.evaluate((count) => {
    const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
    const meetings = mock.invokeNow('list_meetings', { filter: {} }) as { id: string }[];
    for (const m of meetings.slice(0, 8)) mock.invokeNow('add_note', { meetingId: m.id, text: 'Reprise à prévoir' });
    for (let i = 0; i < count; i++) mock.invokeNow('create_memo', { title: `Relevé ${i}`, body: 'à classer' });
  }, notes);
}

test('a meeting row says when its notes were written, and the pill gives the meeting’s date (#1297)', async ({ page }) => {
  await openList(page);
  const row = meetingRows(page).first();
  const id = await idOf(row);
  await invoke(page, 'add_note', { meetingId: id, text: 'Ajout du jour' });
  await expect(row.locator('.when')).toHaveText(/^\d{2}:\d{2}$/);
  const started = (await invoke(page, 'list_meeting_notes')) as { meetings: { started_at: string }[] };
  const date = new Intl.DateTimeFormat('fr-FR', { day: 'numeric', month: 'short' }).format(new Date(started.meetings[0].started_at));
  await expect(row.locator('.meta')).toContainText(`Réunion du ${date.replace(/^1 /, '1er ')}`);
});

test('back from a meeting, the list is as it was left, once (#1297)', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await fill(page);
  const list = notesList(page);
  await origin(page).selectOption({ label: 'Prises en réunion' });
  await expect.poll(() => meetingRows(page).count()).toBeGreaterThan(4);
  const rows = await meetingRows(page).count();
  const row = meetingRows(page).last();
  const id = await idOf(row);
  await row.scrollIntoViewIfNeeded();
  await painted(page);
  const offset = await offsetOf(page, id);
  const scrolled = await listScroll(page).evaluate((el) => el.scrollTop);
  expect(scrolled).toBeGreaterThan(0);

  await row.click();
  await expect(list).toBeHidden();
  await sidebar(page, 'Notes').click();
  await expect(origin(page).locator('option:checked')).toHaveText('Prises en réunion');
  await expect(meetingRows(page)).toHaveCount(rows);
  await expect(meetingRows(page).last()).toBeFocused();
  await expect.poll(async () => Math.abs((await offsetOf(page, id)) - offset)).toBeLessThanOrEqual(2);

  // Once only: any other visit starts on every note.
  await page.goto('/#/meetings');
  await expect(list).toBeHidden();
  await page.goto('/#/notes');
  await expect(origin(page).locator('option:checked')).toHaveText('Toutes les notes');
});

test('Back in a small window, beside an open note: the row is in sight, the pane scrolled as it was', async ({ page }) => {
  await fill(page);
  await page.setViewportSize({ width: 600, height: 390 });
  await page.goto('/#/notes/1');
  await origin(page).selectOption({ label: 'Prises en réunion' });
  await expect.poll(() => meetingRows(page).count()).toBeGreaterThan(4);
  const row = meetingRows(page).last();
  await row.scrollIntoViewIfNeeded();
  await painted(page);
  await row.click();
  await expect(notesList(page)).toBeHidden();

  await page.goBack();
  await expect(meetingRows(page).last()).toBeFocused();
  await expect(meetingRows(page).last()).toBeInViewport({ ratio: 0.9 });
});

test('Back brings the order, the pages read and the row, the context menu included (#1297)', async ({ page }) => {
  await fill(page, 120);
  const list = notesList(page);
  await list.getByRole('combobox', { name: 'Trier les notes' }).selectOption({ label: 'Date de création' });
  // Another order is read from its first page.
  await expect(noteRows(page)).toHaveCount(50);
  const more = list.getByRole('button', { name: 'Afficher les notes plus anciennes' });
  await expect
    .poll(async () => {
      if (await more.isVisible()) await more.click().catch(() => {});
      return noteRows(page).count();
    })
    .toBe(124);
  const rows = await meetingRows(page).count();
  const row = meetingRows(page).last();
  const id = await idOf(row);
  await row.scrollIntoViewIfNeeded();
  await painted(page);
  const offset = await offsetOf(page, id);
  await row.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Ouvrir la réunion' }).click();
  await expect(list).toBeHidden();

  await page.goBack();
  await expect(noteRows(page)).toHaveCount(124);
  await expect(meetingRows(page)).toHaveCount(rows);
  await expect(meetingRows(page).last()).toBeFocused();
  await expect.poll(async () => Math.abs((await offsetOf(page, id)) - offset)).toBeLessThanOrEqual(2);
});

test('the row keeps its place when a row above takes its height late (#1297)', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await fill(page);
  await origin(page).selectOption({ label: 'Prises en réunion' });
  await expect.poll(() => meetingRows(page).count()).toBeGreaterThan(4);
  const row = meetingRows(page).last();
  const id = await idOf(row);
  await row.scrollIntoViewIfNeeded();
  await painted(page);
  const offset = await offsetOf(page, id);
  await row.click();
  await expect(notesList(page)).toBeHidden();
  // Ten frames after the row is given the focus, the first row grows, as one painted late does.
  await page.evaluate(() => {
    // Without scroll anchoring, as in WebKit, the app's engine on macOS: Chromium's would hide the move.
    document.head.insertAdjacentHTML('beforeend', '<style>* { overflow-anchor: none !important }</style>');
    const grow = (frames: number) => {
      if (frames) return void requestAnimationFrame(() => grow(frames - 1));
      const first = document.querySelector<HTMLElement>('[data-notes-list] a.mitem')!;
      first.style.paddingBottom = '160px';
      document.body.dataset.grown = 'true';
    };
    document.addEventListener('focusin', (e) => (e.target as Element).matches('[data-meeting-row]') && grow(10), { once: false });
  });
  await sidebar(page, 'Notes').click();
  await expect(page.locator('body')).toHaveAttribute('data-grown', 'true');
  await expect.poll(async () => Math.abs((await offsetOf(page, id)) - offset)).toBeLessThanOrEqual(2);
  await expect(meetingRows(page).last()).toBeInViewport();
});

test('a search is found again, without the meeting deleted meanwhile (#1297)', async ({ page }) => {
  await fill(page);
  const list = notesList(page);
  const search = list.getByRole('searchbox', { name: 'Rechercher dans les notes' });
  await search.fill('reprise');
  await expect(list.locator('[data-notes-meetings-heading]')).toBeVisible();
  await expect.poll(() => meetingRows(page).count()).toBeGreaterThan(4);
  const rows = await meetingRows(page).count();
  const row = meetingRows(page).first();
  const id = await idOf(row);
  await row.click();
  await expect(list).toBeHidden();
  await invoke(page, 'trash_meeting', { id });
  await sidebar(page, 'Notes').click();
  await expect(search).toHaveValue('reprise');
  await expect(meetingRows(page)).toHaveCount(rows - 1);
  await expect(list.locator('a.mitem:focus')).toHaveCount(0);
  await expect(page.locator('.toast.error')).toHaveCount(0);
});

test('« Toutes les notes du jour » chosen from elsewhere wins over what was left (#1297)', async ({ page }) => {
  await openList(page);
  await origin(page).selectOption({ label: 'Prises en réunion' });
  await meetingRows(page).first().click();
  await expect(notesList(page)).toBeHidden();
  await page.evaluate(() => (location.hash = '#/notes?days=1'));
  await expect(origin(page).locator('option:checked')).toHaveText('Toutes les notes');
});
