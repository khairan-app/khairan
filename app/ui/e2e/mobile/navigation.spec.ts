import { expect, test } from '@playwright/test';
import { call, drag, inSight, openPhone, opens, sheet, shown, tab } from './phone';

test('each tab keeps its place, and its pages, while another is shown', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'notes').tap();
  await shown(page).getByText('Idées pour la reprise sur erreur').tap();
  await tab(page, 'meetings').tap();
  await expect(shown(page).locator('.ln').nth(4)).toBeAttached();
  // The coming meetings arrive on their own, above.
  await page.clock.runFor(500);
  await shown(page).evaluate((el) => el.scrollTo(0, 300));
  await tab(page, 'notes').tap();
  await expect(shown(page).getByLabel('Titre de la note')).toHaveValue('Idées pour la reprise sur erreur');
  await tab(page, 'meetings').tap();
  expect(await shown(page).evaluate((el) => el.scrollTop)).toBe(300);
  // The tab already shown: back to its top.
  await tab(page, 'meetings').tap();
  await expect.poll(() => shown(page).evaluate((el) => el.scrollTop)).toBe(0);
  // From a page: back to the list.
  await tab(page, 'notes').tap();
  await tab(page, 'notes').tap();
  await expect(shown(page).getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
});

test('coming back to a list finds it where it was left, with the focus on the line that was opened', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  const line = shown(page).locator('.ln [data-meeting]').nth(3);
  await line.scrollIntoViewIfNeeded();
  const [id, top] = [await line.getAttribute('data-meeting'), await shown(page).evaluate((el) => el.scrollTop)];
  await line.focus();
  await line.tap();
  await shown(page).getByRole('button', { name: 'Retour : Réunions' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Réunions', exact: true })).toBeAttached();
  expect(await shown(page).evaluate((el) => el.scrollTop)).toBe(top);
  await expect(shown(page).locator(`.ln [data-meeting="${id}"]`)).toBeFocused();
});

// The system closes an app that is out of sight when it wants its memory back, and starts it from nothing once it is opened again.
test('closed by the phone while it was out of sight, the app opens again where it was left, once', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  await shown(page).getByText('Daily CYGNE').first().tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'meeting');
  const name = await shown(page).getByRole('heading', { level: 1 }).textContent();
  await shown(page).evaluate((el) => el.scrollTo(0, 260));
  await inSight(page, false);
  await page.reload();
  await expect(shown(page).getByRole('heading', { level: 1 })).toHaveText(name!);
  await expect.poll(() => shown(page).evaluate((el) => el.scrollTop)).toBe(260);
  await shown(page).getByRole('button', { name: 'Retour : Réunions' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Réunions', exact: true })).toBeVisible();
  // It failed while it was looked at: it does not go back to what may have made it fail.
  await page.reload();
  await expect(shown(page).getByRole('heading', { name: 'Aujourd’hui' })).toBeVisible();
});

test('opened again more than an hour later, or after it was looked at since, the app starts from « Aujourd’hui »', async ({ page }) => {
  await openPhone(page);
  const leaves = async () => {
    await tab(page, 'notes').tap();
    await shown(page).getByText('Idées pour la reprise sur erreur').tap();
    await expect(shown(page)).toHaveAttribute('data-kind', 'note');
    await inSight(page, false);
  };
  await leaves();
  await page.clock.setSystemTime(new Date('2026-11-26T15:10:00+01:00'));
  await page.reload();
  await expect(shown(page).getByRole('heading', { name: 'Aujourd’hui' })).toBeVisible();
  await leaves();
  await inSight(page, true);
  await page.reload();
  await expect(shown(page).getByRole('heading', { name: 'Aujourd’hui' })).toBeVisible();
});

test('on iPhone, a swipe from the left edge goes back, and only from the edge', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'notes').tap();
  await shown(page).getByText('Idées pour la reprise sur erreur').tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'note');
  await drag(page, { x: 120, y: 500 }, { x: 360, y: 500 });
  await expect(shown(page)).toHaveAttribute('data-kind', 'note');
  // Not far enough: the page comes back.
  await drag(page, { x: 6, y: 500 }, { x: 60, y: 502 });
  await expect(shown(page)).toHaveAttribute('data-kind', 'note');
  await drag(page, { x: 6, y: 500 }, { x: 300, y: 505 });
  await expect(shown(page)).not.toHaveAttribute('data-kind');
});

test('at the edge of a list, the swipe never slides a line', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'notes').tap();
  const line = shown(page).locator('.ln').first();
  const box = (await line.boundingBox())!;
  await drag(page, { x: 8, y: box.y + 20 }, { x: 260, y: box.y + 20 }, { hold: true });
  await expect(line).not.toHaveAttribute('data-to');
});

test('Android has its own way back: the edge is left to it', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  await tab(page, 'notes').tap();
  await shown(page).getByText('Idées pour la reprise sur erreur').tap();
  await drag(page, { x: 6, y: 500 }, { x: 300, y: 505 });
  await expect(shown(page)).toHaveAttribute('data-kind', 'note');
});

test('Android’s back closes the sheet, then the page, then goes to « Aujourd’hui », and only then leaves the app', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  /** Its button or its gesture, as `MainActivity.kt` tells them: whether the app is to be left. */
  const back = () => page.evaluate(() => window.dispatchEvent(new Event('systemback', { cancelable: true })));
  await tab(page, 'notes').tap();
  await shown(page).getByText('Idées pour la reprise sur erreur').tap();
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  await expect(sheet(page)).toBeVisible();
  expect(await back()).toBe(false);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(shown(page)).toHaveAttribute('data-kind', 'note');
  expect(await back()).toBe(false);
  await expect(shown(page).getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  expect(await back()).toBe(false);
  await expect(tab(page, 'today')).toHaveAttribute('aria-current', 'page');
  expect(await back()).toBe(true);
});

test('a sheet takes the focus, keeps the rest out of reach, and gives the focus back', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'notes').tap();
  const folders = shown(page).getByRole('button', { name: 'Dossiers' });
  await folders.focus();
  await folders.tap();
  await expect(sheet(page).getByRole('heading', { name: 'Dossiers' })).toBeFocused();
  await expect(page.locator('main')).toHaveAttribute('inert');
  await expect(page.locator('.bar')).toHaveAttribute('inert');
  await sheet(page).getByRole('button', { name: 'Fermer' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(folders).toBeFocused();
});

test('a sheet is pulled down by its top, or left by a tap outside', async ({ page }) => {
  await openPhone(page);
  const later = page.getByRole('button', { name: 'Enregistrer une réunion', exact: true });
  await later.tap();
  await expect(sheet(page)).toContainText('Démarrer l’enregistrement');
  const box = (await sheet(page).boundingBox())!;
  await drag(page, { x: 200, y: box.y + 12 }, { x: 200, y: box.y + 40 });
  await expect(sheet(page)).toBeVisible();
  await drag(page, { x: 200, y: box.y + 12 }, { x: 200, y: box.y + 180 });
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await later.tap();
  await page.touchscreen.tap(200, 100);
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('an empty phone says where to start, and its lists say what they are for', async ({ page }) => {
  await openPhone(page, { empty: true });
  await expect(shown(page).getByRole('heading', { name: 'Pour commencer' })).toBeVisible();
  await shown(page).getByRole('button', { name: /Relier un ordinateur/ }).tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'link');
  await shown(page).getByRole('button', { name: 'Retour', exact: true }).tap();
  await shown(page).getByRole('button', { name: /Voir une réunion d’exemple/ }).tap();
  await expect(shown(page)).toContainText('Un exemple inventé. Rien n’est enregistré ni envoyé.');
  await shown(page).getByRole('button', { name: 'Effacer cet exemple' }).tap();
  await expect(shown(page).getByRole('button', { name: /Voir une réunion d’exemple/ })).toHaveCount(0);

  await tab(page, 'notes').tap();
  await expect(shown(page)).toContainText('Aucune note pour l’instant.');
  await tab(page, 'actions').tap();
  await expect(shown(page)).toContainText('Aucune action en attente.');
  await tab(page, 'notes').tap();
  await shown(page).getByRole('button', { name: 'Écrire une note' }).tap();
  await expect(shown(page).getByLabel('Titre de la note')).toBeVisible();
});

test('the words of the lists follow the day, past midnight and when the app comes back', async ({ page }) => {
  await openPhone(page, { at: '2026-11-26T23:58:00+01:00' });
  const [action] = await call<{ id: number }[]>(page, 'list_actions', { filter: { status: 'open' } });
  await call(page, 'update_action', { id: action.id, due: '2026-11-27' });
  await call(page, 'create_memo', { title: 'Affiche', body: 'Rouge' });
  await tab(page, 'actions').tap();
  const line = shown(page).locator('.act', { has: page.locator(`[data-action="${action.id}"]`) });
  await expect(line).toContainText('demain');
  await tab(page, 'notes').tap();
  await expect(shown(page).locator('h2').filter({ hasText: 'Aujourd’hui' })).toHaveCount(1);
  await tab(page, 'today').tap();
  await expect(shown(page).locator('.date')).toHaveText('Jeudi 26 novembre');
  await page.clock.runFor(3 * 60_000);
  await expect(shown(page).locator('.date')).toHaveText('Vendredi 27 novembre');
  await tab(page, 'actions').tap();
  await expect(line).toContainText('aujourd’hui');
  await tab(page, 'notes').tap();
  await expect(shown(page).locator('h2').filter({ hasText: 'Aujourd’hui' })).toHaveCount(0);
  await expect(shown(page).locator('h2').filter({ hasText: 'Hier' })).toHaveCount(1);
  // The phone slept: no timer ran, and the page is shown again two days later.
  await page.clock.setSystemTime(new Date('2026-11-29T09:00:00+01:00'));
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await tab(page, 'actions').tap();
  await expect(line.locator('em')).toHaveText('vendredi');
});

test('a phone turned or a screen shared is no keyboard: the tabs stay', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  const tabs = page.getByRole('navigation');
  const half = 457;
  const { width, height } = page.viewportSize()!;
  for (const size of [{ width: height, height: width }, { width, height: half }, { width, height }]) {
    await page.setViewportSize(size);
    await page.clock.runFor(500);
    await expect(tabs).toBeVisible();
    await expect(page.locator('html')).not.toHaveClass(/\bkb\b/);
  }

  // In half a screen, the keyboard is still seen, and its end too.
  await page.setViewportSize({ width, height: half });
  await tab(page, 'notes').tap();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await page.setViewportSize({ width, height: half - 200 });
  await expect(page.locator('html')).toHaveClass(/\bkb\b/);
  await page.setViewportSize({ width, height: half });
  await expect(tabs).toBeVisible();
});

test('two fingers do not enlarge the page: its bars would be out of the screen', async ({ page }) => {
  await openPhone(page);
  const { width } = page.viewportSize()!;
  const fingers = await page.context().newCDPSession(page);
  await fingers.send('Input.synthesizePinchGesture', { x: 200, y: 400, scaleFactor: 1.6, gestureSourceType: 'touch' });
  expect(await page.evaluate(() => [visualViewport!.scale, visualViewport!.width, innerWidth])).toEqual([1, width, width]);
});

test('once the keyboard is closed the page has the whole screen, even on an iPhone that still gives it less', async ({ page }) => {
  // iOS 26.0 does: 24 points short, and as many lower (https://bugs.webkit.org/show_bug.cgi?id=297779).
  const gives = (height: number, top: number) =>
    page.evaluate(
      ([h, y]) => {
        Object.defineProperty(visualViewport, 'height', { configurable: true, get: () => h });
        Object.defineProperty(visualViewport, 'offsetTop', { configurable: true, get: () => y });
        visualViewport!.dispatchEvent(new Event('resize'));
      },
      [height, top] as const,
    );
  const place = async () => {
    const box = (await page.locator('#app').boundingBox())!;
    return [box.y, box.height];
  };
  const leave = () => page.evaluate(() => (document.activeElement as HTMLElement).blur());
  await openPhone(page);
  const { height } = page.viewportSize()!;
  await tab(page, 'notes').tap();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  const text = shown(page).locator('.cm-content');
  await text.tap();
  await gives(height - 336, 24);
  expect(await place()).toEqual([24, height - 336]);
  // It may also stay up from a field to the next, and nothing says so.
  await leave();
  await expect.poll(place).toEqual([0, height]);
  await text.focus();
  await expect.poll(place).toEqual([24, height - 336]);
  await leave();
  await gives(height - 24, 24);
  expect(await place()).toEqual([0, height]);
});

test('while the core opens, the page says it is loading, then that it prepares the notes', async ({ page }) => {
  await page.clock.install();
  await page.addInitScript(() => localStorage.setItem('khairan.phone.welcomed', '1'));
  // The page asks before the fake backend is there: held back until told.
  let go = () => {};
  const held = new Promise<void>((done) => (go = done));
  await page.route(/\/mock[^/]*\.js/, async (route) => {
    await held;
    await route.continue();
  });
  await page.goto('/mobile.html?os=android');
  const said = page.locator('.start [role="status"]');
  await page.clock.runFor(300);
  await expect(said).toHaveText('Chargement…');
  await page.clock.runFor(2000);
  await expect(said).toHaveText('Préparation de vos notes…');
  go();
  await page.waitForFunction(() => '__stenoMock' in window);
  await page.clock.runFor(1000);
  await expect(shown(page).getByRole('heading', { name: 'Aujourd’hui' })).toBeVisible();
  await expect(said).toHaveCount(0);
});

test('an app that could not open says why, gives its log away, and opens once more when asked', async ({ page }) => {
  await openPhone(page, { closed: `une raison et un mot plus long qu’une ligne : ${'khairan'.repeat(20)}` });
  const start = page.locator('.start');
  await expect(start).toContainText('Khairan n’a pas pu s’ouvrir');
  await expect(start).toContainText('Une raison et un mot plus long');
  expect(await start.evaluate((e) => e.scrollWidth - e.clientWidth), 'nothing slides sideways').toBe(0);
  await expect(page.getByRole('navigation')).toHaveCount(0);
  await start.getByRole('button', { name: 'Envoyer le journal technique' }).tap();
  await expect(page.locator('html')).toHaveAttribute('data-log-given');
  // Still closed: it says so again.
  await start.getByRole('button', { name: 'Réessayer' }).tap();
  await expect(start.getByRole('button', { name: 'Réessayer' })).toBeVisible();
  await opens(page);
  await start.getByRole('button', { name: 'Réessayer' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Aujourd’hui' })).toBeVisible();
  await expect(start).toHaveCount(0);
});

test('a confidential note, meeting or project on screen is left out of the list of open apps', async ({ page }) => {
  await openPhone(page);
  const hidden = () => page.evaluate(() => document.documentElement.hasAttribute('data-hidden-in-switcher'));
  const { memos } = await call<{ memos: { id: number; title: string; confidential: boolean }[] }>(page, 'list_memo_summaries', { filter: { limit: 200 } });
  const note = memos.find((m) => m.title === 'Idées pour la reprise sur erreur')!;
  await tab(page, 'notes').tap();
  await shown(page).getByText(note.title).first().tap();
  await expect(shown(page).getByLabel('Titre de la note')).toHaveValue(note.title);
  expect(await hidden()).toBe(false);
  // Made confidential while it is open, here or on another device.
  await call(page, 'update_memo', { id: note.id, confidential: true });
  await expect.poll(hidden).toBe(true);
  // Another tab, and back.
  await tab(page, 'today').tap();
  await expect.poll(hidden).toBe(false);
  await tab(page, 'notes').tap();
  await expect.poll(hidden).toBe(true);
  // Its earlier texts say as much.
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  await sheet(page).getByRole('button', { name: 'Historique' }).tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'history');
  await expect.poll(hidden).toBe(true);
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await expect.poll(hidden).toBe(false);

  const [held] = await call<{ id: string }[]>(page, 'list_meetings', { filter: { limit: 1 } });
  await call(page, 'set_confidential', { id: held!.id, on: true });
  await tab(page, 'meetings').tap();
  await shown(page).locator(`.ln [data-meeting="${held!.id}"]`).tap();
  await expect.poll(hidden).toBe(true);
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await expect.poll(hidden).toBe(false);

  // The meetings of one project.
  await tab(page, 'meetings').tap();
  const projects = await call<{ id: number; name: string; confidential: boolean }[]>(page, 'list_projects');
  const project = projects.find((p) => !p.confidential && p.name.startsWith('Cygne')) ?? projects[0]!;
  await shown(page).getByRole('button', { name: project.name, exact: true }).first().tap();
  expect(await hidden()).toBe(false);
  const settings = { repoIds: null, connectors: null, correlation: null, confidential: true, retentionDays: null };
  await call(page, 'set_project_settings', { id: project.id, settings });
  await expect.poll(hidden).toBe(true);
});

test.describe('in the United States', () => {
  test.use({ locale: 'en-US' });
  for (const scale of [1, 1.25]) {
    test(`an hour keeps to one line in the day, its text at ${scale * 100} %`, async ({ page }) => {
      await openPhone(page, { lang: 'en', scale });
      const day = shown(page).locator('.day');
      const hours = day.locator('time');
      await expect(hours.first()).toHaveText(/^9:30\sAM$/);
      await expect(hours.last()).toHaveText(/^4:30\sPM$/);
      // The longest one an hour can be.
      const tall = await hours.first().evaluate((el) => {
        const lines = () => el.getBoundingClientRect().height;
        const one = parseFloat(getComputedStyle(el).fontSize) * 2;
        el.textContent = '12:45 PM';
        const { width } = el.getBoundingClientRect();
        return { oneLine: lines() < one, inside: el.scrollWidth <= Math.ceil(width) };
      });
      expect(tall).toEqual({ oneLine: true, inside: true });
    });
  }
});
