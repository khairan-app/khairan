// The home screen « Aujourd’hui » against the fake backend (mock.ts): its demo day holds the
// Daily CYGNE meeting (09:30), a note (10:12) and the calendar event « Point d’équipe » (16:30).
import { expect, test, type Page } from '@playwright/test';

async function openToday(page: Page, at = '2026-11-26T11:40:00+01:00') {
  await page.clock.install({ time: new Date(at) });
  await page.goto('/#/today');
  await expect(page.locator('main').getByRole('heading', { name: 'Aujourd’hui', level: 1 })).toBeVisible();
}
const main = (page: Page) => page.locator('main');
/** « Nouvelle note » beside the field: a line typed there is a note of its own, not the day's (#1178). */
const chooseNewNote = (page: Page) => main(page).getByRole('radio', { name: 'Nouvelle note' }).click();

test('shows today’s meetings and notes in time order, with the now line', async ({ page }) => {
  await openToday(page);
  const day = main(page).getByRole('list', { name: 'La journée' });
  await expect(day.locator('> li')).toHaveText([
    /Daily CYGNE/,
    /Idées pour la reprise sur erreur/,
    /maintenant · 11:40/,
    /Point d’équipe/,
  ]);
  await expect(main(page).getByRole('region', { name: 'La journée' })).not.toContainText('Revue d\'architecture');
});

test.describe('where the day is cut in two', () => {
  test.use({ locale: 'en-US' });
  test('an hour keeps to one line, and the titles to one column', async ({ page }) => {
    await page.clock.install({ time: new Date('2026-11-26T11:40:00+01:00') });
    // The fake backend's settings say French, whatever the browser's language.
    await page.goto('/#/settings?section=profile');
    await page.getByLabel('Langue').selectOption('en');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await page.goto('/#/today');
    const day = main(page).getByRole('list', { name: 'The day' });
    await expect(day.locator('.h')).toHaveText(['09:30 AM', '10:12 AM', '04:30 PM']);
    const lines = (all: Element[]) =>
      all.map((e) => {
        const text = document.createRange();
        text.selectNodeContents(e);
        return new Set([...text.getClientRects()].map((r) => r.top)).size;
      });
    expect(await day.locator('.h').evaluateAll(lines)).toEqual([1, 1, 1]);
    const left = await day.locator('.ti').evaluateAll((all) => all.map((e) => Math.round(e.getBoundingClientRect().left)));
    expect(new Set(left).size, String(left)).toBe(1);
  });
});

test('a coming event can be prepared', async ({ page }) => {
  await openToday(page);
  const row = main(page).getByRole('list', { name: 'La journée' }).locator('li', { hasText: 'Point d’équipe' });
  await row.getByRole('button', { name: 'Préparer' }).click();
  await expect(page).toHaveURL(/#\/meetings\/prevue-\d+/);
  await expect(main(page).getByRole('region', { name: 'Détail de la réunion' }).getByRole('heading', { name: 'Point d’équipe' })).toBeVisible();
});

test('capture field creates a note and opens it', async ({ page }) => {
  await openToday(page);
  await chooseNewNote(page);
  await main(page).getByRole('textbox', { name: 'Écrire une nouvelle note…' }).fill('Penser au budget');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/notes\/\d+/);
  const body = main(page).getByRole('region', { name: 'Détail de la note' }).getByRole('textbox', { name: 'Texte de la note' });
  await expect(body).toHaveText('Penser au budget');
  await expect(body).toBeFocused();
  await page.keyboard.type(' des balises');
  await expect(body).toHaveText('Penser au budget des balises');
});

test('capture field: Enter during composition does nothing; Enter twice creates one note', async ({ page }) => {
  await openToday(page);
  await chooseNewNote(page);
  const field = main(page).getByRole('textbox', { name: 'Écrire une nouvelle note…' });
  await field.fill('Brouillon');
  await field.dispatchEvent('keydown', { key: 'Enter', isComposing: true });
  await expect(page).toHaveURL(/#\/today/);
  await expect(field).toHaveValue('Brouillon');

  await field.fill('Une seule note rapide');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/notes\/\d+/);
  await page.goto('/#/notes');
  const list = main(page).getByRole('region', { name: 'Liste des notes' });
  await expect(list.getByRole('link', { name: /Une seule note rapide/ })).toHaveCount(1);
});

test('empty Enter opens a new note; Escape clears, and a toast brings the draft back', async ({ page }) => {
  await openToday(page);
  await chooseNewNote(page);
  const field = main(page).getByRole('textbox', { name: 'Écrire une nouvelle note…' });
  await field.fill('à effacer');
  await field.press('Escape');
  await expect(field).toHaveValue('');
  await page.getByRole('button', { name: 'Rétablir le brouillon' }).click();
  await expect(field).toHaveValue('à effacer');
  await expect(field).toBeFocused();
  await field.press('Escape');
  await expect(field).toHaveValue('');
  await field.press('Enter');
  await expect(page).toHaveURL(/#\/notes\/new/);
});

test('the draft survives the window being reloaded (destroyed, or the app restarted)', async ({ page }) => {
  await openToday(page);
  await chooseNewNote(page);
  const field = () => main(page).getByRole('textbox', { name: 'Écrire une nouvelle note…' });
  await field().fill('Relire le plan CYGNE avant jeudi');
  await page.reload();
  await expect(field()).toHaveValue('Relire le plan CYGNE avant jeudi');
  // Sent as a note: nothing is kept for the next window.
  await field().press('Enter');
  await expect(page).toHaveURL(/#\/notes\/\d+/);
  await page.goto('/#/today');
  await expect(field()).toHaveValue('');
});

test('a draft in the capture field survives starting to listen and coming back', async ({ page }) => {
  await openToday(page);
  await chooseNewNote(page);
  const field = () => main(page).getByRole('textbox', { name: 'Écrire une nouvelle note…' });
  await field().fill('Idée pour Paul : démo du jalon CYGNE');
  // The sidebar's button starts listening and moves to « En direct ».
  const nav = page.getByRole('navigation', { name: 'Navigation principale' });
  await nav.getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await expect(page).toHaveURL(/#\/live/);
  await nav.getByRole('link', { name: 'Aujourd’hui', exact: true }).click();
  await expect(field()).toHaveValue('Idée pour Paul : démo du jalon CYGNE');
  // Kept as a draft only: no note was created.
  await page.goto('/#/notes');
  const notes = main(page).getByRole('region', { name: 'Liste des notes' });
  // The list has loaded (a demo note), so a missing note is really missing.
  await expect(notes.getByRole('link', { name: /Idées pour la reprise sur erreur/ })).toBeVisible();
  await expect(notes.getByRole('link', { name: /démo du jalon/ })).toHaveCount(0);
});

test('open actions: checking one marks it done', async ({ page }) => {
  await openToday(page);
  const rail = main(page).getByRole('region', { name: 'Actions ouvertes' });
  const text = 'Ajouter la reprise sur erreur dans ms-booking';
  await expect(rail).toContainText(text);
  // Owner, due date and meeting are separated by « · » with a space on each side.
  await expect(rail.locator('li', { hasText: text }).locator('.m')).toHaveText(/^Moi · \S.* · \S/);
  const boxes = rail.getByRole('checkbox');
  const next = await boxes.nth(1).getAttribute('aria-label');
  // It goes away at once: `check` would look for it again, to see that it is ticked.
  await rail.getByRole('checkbox', { name: `Fait : ${text}` }).click();
  await expect(rail).not.toContainText(text);
  // The focus goes on to the next action, and one status says it is done: the message.
  expect(next).toBeTruthy();
  await expect(rail.getByRole('checkbox', { name: next!, exact: true })).toBeFocused();
  await expect(page.getByRole('status').filter({ hasText: 'Action marquée comme faite.' })).toHaveCount(1);
  await rail.getByRole('link', { name: 'Tout voir' }).click();
  await expect(page).toHaveURL(/#\/actions/);
});

test('a confidential note shows « Confidentielle » in the timeline and never its text', async ({ page }) => {
  await openToday(page);
  await chooseNewNote(page);
  await main(page).getByRole('textbox', { name: 'Écrire une nouvelle note…' }).fill('Budget secret du trimestre');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/notes\/\d+/);
  const editor = main(page).getByRole('region', { name: 'Détail de la note' });
  await expect(editor.getByRole('textbox', { name: 'Texte de la note' })).toHaveText('Budget secret du trimestre');
  await editor.getByRole('switch', { name: 'Confidentielle' }).click();
  await expect(editor.getByRole('switch', { name: 'Confidentielle' })).toBeChecked();
  await page.goto('/#/today');
  await expect(main(page).getByRole('heading', { name: 'Aujourd’hui', level: 1 })).toBeVisible();
  await expect(main(page).getByRole('list', { name: 'La journée' }).locator('li.note', { hasText: 'Confidentielle' })).not.toHaveCount(0);
  await expect(page.locator('body')).not.toContainText('Budget secret');
});

test('an event under way stays in the day, with « Préparer »', async ({ page }) => {
  await openToday(page, '2026-11-26T16:45:00+01:00');
  const day = main(page).getByRole('list', { name: 'La journée' });
  const row = day.locator('li', { hasText: 'Point d’équipe' });
  await expect(row.getByRole('button', { name: 'Préparer' })).toBeVisible();
  const items = await day.locator('> li').allInnerTexts();
  expect(items.findIndex((x) => x.includes('Point d’équipe'))).toBeLessThan(items.findIndex((x) => x.includes('maintenant')));
});

test('level-only live events do not reload the day; a state change does', async ({ page }) => {
  await openToday(page);
  // `list_actions` is only called by the home screen in the main window (the sidebar's recents
  // call `list_meetings` and `list_memo_summaries`), so the count measures the home screen's own reloads.
  const count = () => page.evaluate(() => (window as unknown as { __stenoMock: { callCount(c: string): number } }).__stenoMock.callCount('list_actions'));
  await expect(main(page).getByRole('list', { name: 'La journée' })).toContainText('Daily CYGNE');
  const before = await count();
  await page.evaluate(() => (window as unknown as { __stenoMock: { startListening(): boolean } }).__stenoMock.startListening());
  await expect.poll(count).toBeGreaterThan(before);
  await page.waitForTimeout(300); // let the reload after the state change settle
  const settled = await count();
  // Many level events (every 250 ms while listening) later: no further reload.
  await page.waitForTimeout(1500);
  expect(await count()).toBe(settled);
});

test('recent notes: no excerpt for a confidential note', async ({ page }) => {
  await openToday(page);
  const rail = main(page).getByRole('region', { name: 'Notes récentes' });
  const row = rail.getByRole('listitem').filter({ hasText: 'Préparer mon point individuel' });
  await expect(row).toBeVisible();
  await expect(row.getByText('Confidentielle')).toBeAttached();
  await expect(main(page)).not.toContainText('charge de travail');
});

test('empty day', async ({ page }) => {
  // After 16:30 the event is over: delete the meeting and the note of the day through the UI.
  await openToday(page, '2026-11-26T17:30:00+01:00');
  await page.goto('/#/meetings/daily-cygne');
  await main(page).getByRole('button', { name: 'Supprimer la réunion' }).click();
  await expect(page).toHaveURL(/#\/meetings$/);
  await page.goto('/#/notes/4');
  const editor = main(page).getByRole('region', { name: 'Détail de la note' });
  await expect(editor.getByRole('textbox', { name: 'Titre de la note' })).toHaveValue('Idées pour la reprise sur erreur');
  await editor.getByRole('button', { name: 'Actions sur la note' }).focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('End');
  await expect(page.getByRole('menuitem', { name: 'Supprimer' })).toBeFocused();
  await page.keyboard.press('Enter');
  const confirm = page.getByRole('dialog', { name: 'Supprimer cette note ?' });
  await confirm.getByRole('button', { name: 'Supprimer', exact: true }).focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/notes$/);
  await page.goto('/#/today');
  await expect(main(page).getByText('Rien encore aujourd’hui.', { exact: true })).toBeVisible();
});

test('a failing source never shows an empty day, and the rest of the screen still renders', async ({ page }) => {
  await page.addInitScript(() => {
    // The mock registers itself on `window` once created: fail the meetings list as soon as it exists.
    const timer = setInterval(() => {
      const mock = (window as unknown as { __stenoMock?: { fail(c: string): void } }).__stenoMock;
      if (mock) {
        mock.fail('list_meetings');
        clearInterval(timer);
      }
    }, 1);
  });
  await openToday(page);
  await expect(main(page).getByText('La journée n’a pas pu être chargée.')).toBeVisible();
  await expect(main(page).getByText('Rien encore aujourd’hui.')).toHaveCount(0);
  // The other sources still show.
  await expect(main(page).getByRole('region', { name: 'Notes récentes' })).toContainText('Préparer mon point individuel');
  await expect(main(page).getByRole('region', { name: 'Actions ouvertes' })).toContainText('Ajouter la reprise sur erreur dans ms-booking');
});

test('Récents mixes notes and meetings', async ({ page }) => {
  await openToday(page);
  const recents = page.getByRole('navigation').getByRole('list', { name: 'Récents', exact: true });
  const rows = recents.locator('> li');
  const note = rows.filter({ hasText: 'Idées pour la reprise sur erreur' });
  const meeting = rows.filter({ hasText: 'Daily CYGNE' });
  await expect(note).toHaveCount(1);
  await expect(meeting).toHaveCount(1);
  await expect(note.getByRole('img', { name: 'Note', exact: true })).toBeVisible();
  await expect(meeting.getByRole('img', { name: 'Réunion', exact: true })).toBeVisible();
  const order = await rows.allInnerTexts();
  expect(order.findIndex((x) => x.includes('Idées pour la reprise'))).toBeLessThan(order.findIndex((x) => x.includes('Daily CYGNE')));
  const locked = rows.filter({ hasText: 'Préparer mon point individuel' });
  await expect(locked.getByRole('img', { name: 'Confidentielle' })).toBeVisible();
  await expect(locked).not.toContainText('charge de travail');

  await page.goto('/#/notes/4');
  await expect(note.getByRole('link')).toHaveAttribute('aria-current', 'page');
});
