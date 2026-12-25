// The notes of the day in « Notes » and moving between them (#1178), against the fake backend:
// gathered behind one line, the bar above an opened one, and the home screen's link.
import { expect, test, type Page } from '@playwright/test';

/** Tuesday 15 December 2026 in the browser's zone or not: the times given carry theirs. */
const NOW = '2026-12-15T10:00:00+01:00';

type Mock = {
  seedDayNote(day: string, title: string, body?: string): number;
  createMemo(title: string, body: string): number;
  callCount(cmd: string): number;
  resetCounts(): void;
};

const main = (page: Page) => page.locator('main');
const list = (page: Page) => main(page).getByRole('region', { name: 'Liste des notes' });
const editor = (page: Page) => main(page).getByRole('region', { name: 'Détail de la note' });
const line = (page: Page) => list(page).getByRole('button', { name: /^Notes du jour/ });
const rows = (page: Page) => list(page).locator('[data-day-group] a.mitem .title');
const bar = (page: Page) => main(page).getByRole('navigation', { name: 'Note du jour et jours voisins' });
const barButton = (page: Page, name: string) => bar(page).getByRole('button', { name, exact: true });
const title = (page: Page) => editor(page).getByRole('textbox', { name: 'Titre de la note' });

/** Days of October to December 2026 with a note, today's last. */
const DAYS = ['2026-10-30', '2026-11-27', '2026-11-30', '2026-12-01', '2026-12-03', '2026-12-08', '2026-12-10', '2026-12-11', '2026-12-14', '2026-12-15'];
const name = (day: string) => `Carnet du ${day.slice(8)}/${day.slice(5, 7)}`;

/** « Notes » with a note of each of `days`; their ids by day. */
async function open(page: Page, days: string[] = DAYS, route = '/#/notes') {
  await page.clock.install({ time: new Date(NOW) });
  await page.goto('/#/notes');
  const ids = await seed(page, days);
  if (route !== '/#/notes') await page.goto(route);
  return ids;
}

/** The notes of `days`, also after a reload: the fake backend starts over. */
async function seed(page: Page, days: string[] = DAYS) {
  await expect(list(page).locator('a.mitem').first()).toBeVisible();
  const ids = await page.evaluate(
    (seed) => {
      const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
      return Object.fromEntries(seed.map(([day, title]) => [day, mock.seedDayNote(day, title, `Point du ${day}`)]));
    },
    days.map((d) => [d, name(d)] as const),
  );
  if (days.length) await expect(line(page)).toBeVisible();
  return ids as Record<string, number>;
}

test('gathered behind one line, opened by month, five days at first, and kept open', async ({ page }) => {
  await open(page);
  await expect(line(page)).toHaveAttribute('aria-expanded', 'false');
  await expect(line(page)).toContainText('10 notes · dernière aujourd’hui');
  await expect(list(page).getByRole('link', { name: /Carnet du/ })).toHaveCount(0);
  await line(page).focus();
  await page.keyboard.press('Enter');
  await expect(line(page)).toHaveAttribute('aria-expanded', 'true');
  await expect(rows(page)).toHaveText(['15/12', '14/12', '11/12', '10/12', '08/12'].map((d) => `Carnet du ${d}`));
  await expect(list(page).locator('[data-day-group] h2')).toHaveText(['décembre 2026']);
  const more = list(page).getByRole('button', { name: 'Voir les précédentes' });
  await more.focus();
  await page.keyboard.press('Enter');
  await expect(rows(page)).toHaveCount(10);
  await expect(list(page).locator('[data-day-group] h2')).toHaveText(['décembre 2026', 'novembre 2026', 'octobre 2026']);
  // The focus is on the first of the days it brought, and the button has gone.
  await expect(list(page).locator('[data-day-group] a.mitem').nth(5)).toBeFocused();
  await expect(more).toHaveCount(0);
  await page.reload();
  await seed(page);
  await expect(line(page)).toHaveAttribute('aria-expanded', 'true');
  await expect(rows(page)).toHaveCount(5);
  await line(page).click();
  await page.reload();
  await seed(page);
  await expect(line(page)).toHaveAttribute('aria-expanded', 'false');
});

test('no line without a note of the day; pinned ones above it, the others after, whatever the order', async ({ page }) => {
  await open(page, []);
  await expect(line(page)).toHaveCount(0);
  const day = await page.evaluate((d) => (window as unknown as { __stenoMock: Mock }).__stenoMock.seedDayNote(d, 'Carnet épinglé'), '2026-12-10');
  await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.seedDayNote('2026-12-15', 'Carnet du 15/12'));
  await expect(line(page)).toContainText('2 notes');
  await list(page).getByRole('button', { name: 'Sélectionner des notes' }).waitFor();
  await line(page).click();
  await list(page).getByRole('link', { name: /Carnet épinglé/ }).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Épingler' }).click();
  await expect(line(page)).toContainText('1 note · dernière aujourd’hui');
  await expect(rows(page)).toHaveText(['Carnet du 15/12']);
  await expect(list(page).locator(`[data-pinned-note="${day}"]`)).toHaveCount(1);
  await expect(list(page).getByRole('link', { name: /Carnet épinglé/ })).toHaveCount(1);
  for (const sort of ['created', 'title', 'updated']) {
    await list(page).getByRole('combobox', { name: 'Trier les notes' }).selectOption(sort);
    // In the document: the pinned one, then the line, then the other notes.
    await expect
      .poll(() =>
        list(page).evaluate((el) =>
          [...el.querySelectorAll('[data-pinned-note], [data-day-group], a.mitem:not([data-pinned-note])')]
            .filter((n) => !n.closest('[data-day-group]') || n.matches('[data-day-group]'))
            .map((n) => (n.matches('[data-day-group]') ? 'group' : n.matches('[data-pinned-note]') ? 'pinned' : 'note'))
            .slice(0, 3),
        ),
      )
      .toEqual(['pinned', 'group', 'note']);
  }
});

test('the search finds them one by one, and a filter counts the ones it keeps', async ({ page }) => {
  await open(page);
  await list(page).getByRole('searchbox', { name: 'Rechercher dans les notes' }).fill('Carnet');
  await expect(list(page).getByRole('link', { name: /Carnet du/ })).toHaveCount(10);
  await expect(line(page)).toHaveCount(0);
  await list(page).getByRole('searchbox', { name: 'Rechercher dans les notes' }).fill('');
  await expect(line(page)).toBeVisible();
  await list(page).getByRole('combobox', { name: 'Projet' }).selectOption({ label: 'CYGNE' });
  await expect(line(page)).toHaveCount(0);
  await list(page).getByRole('combobox', { name: 'Projet' }).selectOption('none');
  await expect(line(page)).toContainText('10 notes');
});

test('a line added, a new name, the lock and the trash change the line and the rows without reading the list again', async ({ page }) => {
  const ids = await open(page);
  await line(page).click();
  await list(page).getByRole('link', { name: /Carnet du 14\/12/ }).click();
  await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.resetCounts());
  await title(page).fill('Bilan du lundi');
  await expect(rows(page).nth(1)).toHaveText('Bilan du lundi');
  await expect(bar(page)).toContainText('Note du lundi 14 décembre');
  await editor(page).getByRole('switch', { name: 'Confidentielle' }).click();
  const row = list(page).locator('[data-day-group] a.mitem').nth(1);
  await expect(row).toContainText('Confidentielle');
  await expect(row).not.toContainText('Point du');
  await expect(bar(page)).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.callCount('list_memo_summaries'))).toBe(0);
  await row.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Supprimer' }).click();
  await expect(line(page)).toContainText('9 notes');
  await expect(rows(page)).toHaveCount(5);
  await page.goto(`/#/notes/${ids['2026-12-15']}`);
  await barButton(page, 'Jour précédent').click();
  await expect(title(page)).toHaveValue('Carnet du 11/12');
});

test('the open note marks the closed line, which does not open by itself', async ({ page }) => {
  const ids = await open(page);
  await page.goto(`/#/notes/${ids['2026-12-03']}`);
  await expect(line(page)).toHaveAttribute('aria-current', 'true');
  await expect(line(page)).toHaveAttribute('aria-expanded', 'false');
  await list(page).getByRole('link', { name: /Atelier|Pistes|reprise/ }).first().click();
  await expect(line(page)).not.toHaveAttribute('aria-current', 'true');
  await expect(bar(page)).toHaveCount(0);
});

test('a filter that leaves the open note out takes its mark off the line', async ({ page }) => {
  const ids = await open(page);
  await page.goto(`/#/notes/${ids['2026-12-14']}`);
  await editor(page).getByRole('combobox', { name: 'Projet' }).selectOption({ label: 'CYGNE' });
  await page.goto(`/#/notes/${ids['2026-12-15']}`);
  await expect(line(page)).toHaveAttribute('aria-current', 'true');
  await list(page).getByRole('combobox', { name: 'Projet' }).selectOption({ label: 'CYGNE' });
  await expect(line(page)).toContainText('1 note');
  await expect(line(page)).not.toHaveAttribute('aria-current', 'true');
});

test('ticking: the rows of the open group, and « Tout sélectionner » takes what is on screen', async ({ page }) => {
  await open(page);
  // The rows of meetings are never ticked (#1297).
  const plain = await list(page).locator('a.mitem:not([data-meeting-row])').count();
  await list(page).getByRole('button', { name: 'Sélectionner des notes' }).click();
  const all = list(page).getByRole('checkbox', { name: 'Tout sélectionner' });
  await all.check();
  await expect(list(page).getByText(`${plain} notes sélectionnées`)).toBeVisible();
  await all.uncheck();
  await line(page).click();
  await expect(rows(page)).toHaveCount(5);
  await all.check();
  await expect(list(page).getByText(`${plain + 5} notes sélectionnées`)).toBeVisible();
  // Closing the group takes its rows out of the selection.
  await line(page).click();
  await expect(list(page).getByText(`${plain} notes sélectionnées`)).toBeVisible();
});

test('the arrows of the list go through the group', async ({ page }) => {
  await open(page);
  await line(page).click();
  await list(page).getByRole('link', { name: /Carnet du 15\/12/ }).click();
  await list(page).locator('[data-day-group] a.mitem').first().focus();
  for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowDown');
  await expect(title(page)).toHaveValue('Carnet du 08/12');
  await page.keyboard.press('ArrowDown');
  await expect(list(page).locator('a.mitem:focus')).not.toContainText('Carnet du');
  await page.keyboard.press('ArrowUp');
  await expect(title(page)).toHaveValue('Carnet du 08/12');
});

test('the bar moves over the days that have a note, with the keyboard, and says which', async ({ page }) => {
  const ids = await open(page);
  await page.goto(`/#/notes/${ids['2026-12-15']}`);
  await expect(bar(page)).toContainText('Note du jour');
  await expect(barButton(page, 'Jour suivant')).toHaveAttribute('aria-disabled', 'true');
  await expect(barButton(page, 'Aujourd’hui')).toHaveCount(0);
  await barButton(page, 'Jour précédent').focus();
  await page.keyboard.press('Enter');
  await expect(bar(page)).toContainText('Note du lundi 14 décembre');
  await expect(barButton(page, 'Jour précédent')).toBeFocused();
  await expect(barButton(page, 'Jour précédent')).toHaveAttribute('aria-disabled', 'false');
  await page.keyboard.press('Enter');
  await expect(title(page)).toHaveValue('Carnet du 11/12');
  await barButton(page, 'Aujourd’hui').click();
  await expect(title(page)).toHaveValue('Carnet du 15/12');
  await page.goto(`/#/notes/${ids['2026-10-30']}`);
  await expect(bar(page)).toContainText('Note du vendredi 30 octobre');
  await expect(barButton(page, 'Jour précédent')).toHaveAttribute('aria-disabled', 'true');
  await barButton(page, 'Jour suivant').click();
  await expect(title(page)).toHaveValue('Carnet du 27/11');
});

test('« Jours précédents »: the last seven, Escape closes it, and « Toutes les notes du jour » opens the group', async ({ page }) => {
  const ids = await open(page);
  await page.goto(`/#/notes/${ids['2026-12-15']}`);
  const button = barButton(page, 'Jours précédents');
  await button.focus();
  await page.keyboard.press('Enter');
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem')).toHaveText([
    'Lundi 14 décembre', 'Vendredi 11 décembre', 'Jeudi 10 décembre', 'Mardi 8 décembre', 'Jeudi 3 décembre', 'Mardi 1 décembre', 'Lundi 30 novembre',
    'Toutes les notes du jour',
  ].map((s) => new RegExp(s.replace("1 déc", "1(er)? déc"))));
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await expect(button).toBeFocused();
  await list(page).getByRole('searchbox', { name: 'Rechercher dans les notes' }).fill('Carnet');
  await expect(line(page)).toHaveCount(0);
  await button.click();
  await menu.getByRole('menuitem', { name: 'Toutes les notes du jour' }).click();
  await expect(line(page)).toHaveAttribute('aria-expanded', 'true');
  await expect(line(page)).toBeFocused();
  await expect(list(page).getByRole('searchbox', { name: 'Rechercher dans les notes' })).toHaveValue('');
});

test('without a note today, « Aujourd’hui » goes home and creates nothing', async ({ page }) => {
  const ids = await open(page, DAYS.slice(0, -1));
  await expect(line(page)).toContainText('dernière hier');
  await page.goto(`/#/notes/${ids['2026-12-14']}`);
  await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.resetCounts());
  await barButton(page, 'Aujourd’hui').click();
  await expect(page).toHaveURL(/#\/today$/);
  expect(await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.callCount('add_day_note_line'))).toBe(0);
});

test('the home screen leads to the previous days, only when there are some', async ({ page }) => {
  await open(page, []);
  await page.goto('/#/today');
  const link = main(page).getByRole('link', { name: 'Notes des jours précédents' });
  const field = main(page).getByRole('textbox', { name: 'Ajouter à la note du jour…' });
  await field.fill('Premier point');
  await field.press('Enter');
  await expect(main(page).locator('a[data-day-note]')).toContainText('Premier point');
  await expect(link).toHaveCount(0);
  await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.seedDayNote('2026-12-10', 'Carnet du 10/12'));
  await expect(link).toBeVisible();
  await link.focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/notes$/);
  await expect(line(page)).toHaveAttribute('aria-expanded', 'true');
  await expect(rows(page)).toHaveCount(2);
});

test('after midnight, the line and the bar say the new day', async ({ page }) => {
  const ids = await open(page);
  await page.goto(`/#/notes/${ids['2026-12-15']}`);
  await expect(bar(page)).toContainText('Note du jour');
  await page.clock.setSystemTime(new Date('2026-12-16T00:05:00+01:00'));
  await page.clock.fastForward('24:00:00');
  await expect(bar(page)).toContainText('Note du mardi 15 décembre');
  await expect(barButton(page, 'Aujourd’hui')).toBeVisible();
  await expect(line(page)).not.toContainText('aujourd’hui');
});
