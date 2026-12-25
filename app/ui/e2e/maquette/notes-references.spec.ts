// References in the note editor (issue #1092), by keyboard where possible, against the fake backend
// (mock.ts): `@` and `[[` menus, chips and how they open, a note created on the fly, kind filters,
// deleted targets, confidentiality spreading from a cited meeting, and an accessibility check.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

type Mock = { createMemo(title: string, body: string): number };

async function newNote(page: Page) {
  await page.goto('/#/notes/new');
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  // A new note focuses its body once mounted.
  await expect(body).toBeFocused();
  return body;
}

async function openNote(page: Page, title: string, body: string) {
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const id = await page.evaluate(([t, b]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo(t, b), [title, body]);
  await page.goto(`/#/notes/${id}`);
  const editor = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await expect(editor).toBeVisible();
  return { id, editor };
}

// CodeMirror ignores Enter for `interactionDelay` (75 ms) after a menu opens (see notes-editor.spec.ts).
async function pickByEnter(page: Page) {
  await page.waitForTimeout(150);
  await page.keyboard.press('Enter');
}

test('@ finds a meeting and inserts a chip that opens it', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('@daily cy');
  await expect(page.getByRole('option', { name: /Daily CYGNE/ })).toBeVisible();
  await pickByEnter(page);
  const chip = body.locator('.cm-ref');
  await expect(chip).toHaveCount(1);
  await expect(chip.locator('.cm-ref-title')).toHaveText('Daily CYGNE');
  // A chip whose target is not known yet only moves the cursor into it: wait for the answer.
  await expect(body.locator('.cm-ref-pending')).toHaveCount(0);
  const noteUrl = page.url();
  await chip.click();
  await expect(page).toHaveURL(/#\/meetings\/daily-cygne/);
  expect(page.url()).not.toBe(noteUrl);
});

test('Mod-click keeps the note open and shows the reference as typed', async ({ page }) => {
  const { editor } = await openNote(page, 'Suivi', 'Voir [Daily CYGNE](steno:meeting/daily-cygne) demain.');
  const chip = editor.locator('.cm-ref');
  await expect(chip.locator('.cm-ref-title')).toHaveText('Daily CYGNE');
  await expect(editor.locator('.cm-ref-pending')).toHaveCount(0);
  const url = page.url();
  await chip.click({ modifiers: [process.platform === 'darwin' ? 'Meta' : 'Control'] });
  await expect(editor).toContainText('steno:meeting/daily-cygne');
  await expect(editor.locator('.cm-ref')).toHaveCount(0);
  expect(page.url()).toBe(url);
});

test('[[ creates a note on the fly and stays', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('[[Nouvelle note');
  await expect(page.getByRole('option', { name: 'Créer la note « Nouvelle note »' })).toBeVisible();
  await pickByEnter(page);
  const chip = body.locator('.cm-ref');
  await expect(chip.locator('.cm-ref-title')).toHaveText('Nouvelle note');
  // Still on this note, which was created by the first input.
  await expect(page).toHaveURL(/#\/notes\/\d+$/);
  const url = page.url();
  const currentId = /notes\/(\d+)$/.exec(url)![1];
  // The created note is in the list, next to the one being written (current: aria-current).
  const list = page.locator('main').getByRole('region', { name: 'Liste des notes' });
  const created = list.locator('a.mitem:not([aria-current])', { hasText: 'Nouvelle note' });
  await expect(created).toHaveCount(1);
  // The page did not move to the created note, and the created note is another one.
  await expect(page).toHaveURL(url);
  expect(await created.getAttribute('href')).not.toMatch(new RegExp(`/notes/${currentId}$`));
});

// CodeMirror's own rules for the list and its rows are more specific than a plain theme rule, and
// jsdom does not compute that cascade (issue #1314).
test('the /, @ and [[ menus have the app font, the theme padding and eight rows', async ({ page }) => {
  for (const trigger of ['/', '@', '[[']) {
    await newNote(page);
    const appFont = await page.evaluate(() => getComputedStyle(document.body).fontFamily);
    await page.keyboard.type(trigger);
    const list = page.locator('.cm-tooltip-autocomplete > ul');
    await expect(list).toHaveCSS('font-family', appFont);
    await expect(list).toHaveCSS('padding', '4px');
    await expect(list.getByRole('option').first()).toHaveCSS('padding', '4px 8px');
    // At least eight entries show before scrolling (all of them in a shorter list).
    const rows = await list.evaluate((ul) => {
      const bottom = ul.getBoundingClientRect().bottom;
      const items = [...ul.querySelectorAll('li')];
      return { total: items.length, visible: items.filter((li) => li.getBoundingClientRect().bottom <= bottom).length };
    });
    expect(rows.visible, trigger).toBeGreaterThanOrEqual(Math.min(8, rows.total));
  }
});

test('filters switch by keyboard', async ({ page }) => {
  await newNote(page);
  await page.keyboard.type('@');
  const bar = page.getByRole('toolbar', { name: 'Types de référence' });
  await expect(bar).toBeVisible();
  await expect(bar.getByRole('button', { name: 'Tout', exact: true })).toHaveAttribute('aria-pressed', 'true');
  const menu = page.locator('.cm-tooltip-autocomplete');
  const notMeetings = menu
    .getByRole('option')
    .filter({ hasNot: page.getByRole('img', { name: 'Réunion', exact: true }) });
  // « Tout » lists other kinds too, so their absence below proves the filter.
  await expect.poll(() => notMeetings.count()).toBeGreaterThan(0);
  await page.keyboard.press('Alt+ArrowRight');
  await expect(bar.getByRole('button', { name: 'Réunions', exact: true })).toHaveAttribute('aria-pressed', 'true');
  await expect(bar.getByRole('button', { name: 'Tout', exact: true })).toHaveAttribute('aria-pressed', 'false');
  // Only meetings now. The old list stays up until the new one arrives, so wait for it first:
  // before that, « Daily CYGNE » also matches the actions and decisions of that meeting.
  await expect(notMeetings).toHaveCount(0);
  await expect(menu.getByRole('option', { name: /Daily CYGNE/ })).toBeVisible();
});

test('deleted targets are struck and actions fall back', async ({ page }) => {
  const { editor } = await openNote(
    page,
    'Anciennes pistes',
    '[Ancien point](steno:meeting/2020-01-01-0900-absent) et [Relancer](steno:action/daily-cygne/99999)',
  );
  const deleted = editor.locator('.cm-ref-deleted');
  await expect(deleted).toHaveCount(1);
  await expect(deleted).toContainText('Supprimé');
  await expect(deleted.locator('.cm-ref-title')).toHaveCSS('text-decoration-line', 'line-through');
  const moved = editor.locator('.cm-ref-moved');
  await expect(moved).toHaveCount(1);
  await expect(moved).toContainText('Plus dans le compte rendu');
});

test('a reference to a confidential meeting makes the note confidential, and says why', async ({ page }) => {
  const { editor } = await openNote(page, 'Préparation', 'Penser au [Point individuel](steno:meeting/one-on-one-thomas).');
  await expect(editor.locator('.cm-ref')).toHaveCount(1);
  const conf = page.locator('main').getByRole('switch', { name: 'Confidentielle' });
  await expect(conf).toBeChecked();
  await expect(page.locator('main')).toContainText('Confidentielle : cite « Point individuel »');
});

test('picking a confidential target from the menu warns that the note becomes confidential', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('@1:1');
  // Other kinds also contain « 1:1 »: look at meetings only, so Enter picks the meeting.
  await page.keyboard.press('Alt+ArrowRight');
  const option = page.getByRole('option', { name: /1:1 Thomas/ });
  await expect(option).toBeVisible();
  await expect(option).toHaveAttribute('aria-selected', 'true');
  await pickByEnter(page);
  await expect(body.locator('.cm-ref .cm-ref-title')).toHaveText('1:1 Thomas');
  await expect(page.getByRole('status').filter({ hasText: 'Cette note deviendra confidentielle' })).toBeVisible();
  await expect(page.locator('main').getByRole('switch', { name: 'Confidentielle' })).toBeChecked();
});

test('note page with chips passes axe', async ({ page }) => {
  const { editor } = await openNote(
    page,
    'Revue',
    'Voir [Daily CYGNE](steno:meeting/daily-cygne) et [Ancien point](steno:meeting/2020-01-01-0900-absent).',
  );
  await expect(editor.locator('.cm-ref')).toHaveCount(2);
  await expect(editor.locator('.cm-ref-deleted')).toHaveCount(1);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
  const { violations } = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
    .analyze();
  expect(violations, JSON.stringify(violations.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target) })), null, 1)).toEqual([]);
});
