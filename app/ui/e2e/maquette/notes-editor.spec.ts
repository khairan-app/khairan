// The note body's live-preview editor (CodeMirror), by keyboard where possible, against the fake
// backend (mock.ts): rendering off the cursor line, lists and tasks, the `/` menu, ⌘K, a 1 MiB note.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

type Mock = {
  createMemo(title: string, body: string): number;
  memoBody(id: number): string;
  editMemo(id: number, patch: { title?: string; body?: string }): void;
};

async function newNote(page: Page) {
  await page.goto('/#/notes/new');
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  // A new note focuses its body once mounted.
  await expect(body).toBeFocused();
  return body;
}

test('the empty note shows its placeholder, which is not text of the editor', async ({ page }) => {
  const body = await newNote(page);
  const shown = body.locator('.cm-placeholder');
  await expect(shown).toBeVisible();
  expect(await shown.evaluate((el) => getComputedStyle(el, '::before').content)).toBe('"Écrivez votre note…"');
  expect(await body.textContent()).not.toContain('Écrivez votre note');
  await page.keyboard.type('Essai');
  await expect(shown).toHaveCount(0);
});

test('markdown renders off the cursor line', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('# Plan');
  await page.keyboard.press('Enter');
  await page.keyboard.type('du **jeudi**');
  const first = body.locator('.cm-line').first();
  // The cursor is on line 2: line 1 is rendered as a heading, its `#` hidden.
  await expect(first).toHaveClass(/cm-h1/);
  await expect(first).not.toContainText('#');
  await expect(body.locator('.cm-line').nth(1)).toContainText('**jeudi**');
  // Moving up puts the cursor on the heading (raw again) and takes it off line 2: its `**` are hidden.
  await page.keyboard.press('ArrowUp');
  await expect(first).toContainText('# Plan');
  await expect(body.locator('.cm-line').nth(1)).not.toContainText('**');
  await expect(body.locator('.cm-line').nth(1)).toContainText('du jeudi');
});

test('lists continue and tasks toggle', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('- [ ] relire');
  await page.keyboard.press('Enter');
  await page.keyboard.type('chiffrer');
  await expect(body).toContainText('- [ ] chiffrer');
  const box = body.getByRole('checkbox').first();
  await expect(box).not.toBeChecked();
  await box.click();
  await expect(box).toBeChecked();
  // The cursor is still on line 2; going up shows line 1 raw, as saved.
  await page.keyboard.press('ArrowUp');
  await expect(body).toContainText('- [x] relire');
});

test('a task box ticks by keyboard and is named after its task as read', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('- [ ] relire **vite** [la doc](https://exemple.org)');
  await page.keyboard.press('Enter');
  await page.keyboard.type('fin');
  const box = body.getByRole('checkbox', { name: 'relire vite la doc', exact: true });
  await expect(box).not.toBeChecked();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ControlOrMeta+Enter');
  await page.keyboard.press('ArrowDown');
  await expect(box).toBeChecked();
  await page.keyboard.press('ArrowUp');
  await expect(body).toContainText('- [x] relire');
});

test('Tab nests a numbered item, Shift-Tab brings it back', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('1. semis');
  await page.keyboard.press('Enter');
  await page.keyboard.type('arrosage');
  await page.keyboard.press('Tab');
  await expect(body.locator('.cm-line').nth(1)).toHaveText('   2. arrosage');
  await page.keyboard.press('Shift+Tab');
  await expect(body.locator('.cm-line').nth(1)).toHaveText('2. arrosage');
});

test('the / menu inserts a table by keyboard', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('/tab');
  await expect(page.getByRole('option', { name: 'Tableau' })).toBeVisible();
  // CodeMirror ignores Enter for `interactionDelay` (75 ms) after the menu opens, so a fast
  // machine would type a newline instead of picking the option.
  await page.waitForTimeout(150);
  await page.keyboard.press('Enter');
  await expect(body.locator('.cm-table').first()).toBeVisible();
  // Escape closes the menu and the focus stays in the editor.
  await page.keyboard.press('Control+End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('/');
  await expect(page.getByRole('option', { name: 'Titre 1' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('option', { name: 'Titre 1' })).toHaveCount(0);
  await expect(body).toBeFocused();
});

test('a table shows as a table once the cursor leaves it, and its Markdown when a cell is clicked (#1163)', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('Avant.');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.keyboard.type('| Semis | Date |');
  await page.keyboard.press('Enter');
  await page.keyboard.type('| --- | ---: |');
  await page.keyboard.press('Enter');
  await page.keyboard.type('| **Radis** | lundi |');
  const table = body.locator('.cm-table-widget table');
  // The cursor is in it: its Markdown shows.
  await expect(table).toHaveCount(0);
  await expect(body).toContainText('| --- | ---: |');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Après.');
  await expect(table).toBeVisible();
  await expect(table.getByRole('columnheader')).toHaveText(['Semis', 'Date']);
  await expect(table.getByRole('cell')).toHaveText(['Radis', 'lundi']);
  await expect(table.locator('strong')).toHaveText('Radis');
  await expect(body).not.toContainText('| --- |');
  // Up from the line below enters the table: its Markdown shows again for editing.
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await expect(table).toHaveCount(0);
  await expect(body).toContainText('| --- | ---: |');
  // And Down from the line above enters it at its first line.
  await page.keyboard.press('ControlOrMeta+Home');
  await expect(table).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(table).toHaveCount(0);
  await page.keyboard.type('X');
  await expect(body).toContainText('X| Semis | Date |');
  await page.keyboard.press('Backspace');
  // Back below it, then a click in a cell puts the cursor in that cell.
  await page.keyboard.press('ControlOrMeta+End');
  await expect(table).toBeVisible();
  await table.getByRole('cell', { name: 'lundi' }).click();
  await expect(table).toHaveCount(0);
  await page.keyboard.type('et ');
  await expect(body).toContainText('| **Radis** | et lundi |');
});

test('the / menu leaves the cursor after the block marker', async ({ page }) => {
  for (const [query, option, marker] of [
    ['tit', 'Titre 1', '# '],
    ['cit', 'Citation', '> '],
    ['cases', 'Liste de cases', '- [ ] '],
  ] as const) {
    const body = await newNote(page);
    await page.keyboard.type(`/${query}`);
    await expect(page.getByRole('option', { name: option, exact: true })).toBeVisible();
    await page.waitForTimeout(150); // CodeMirror's `interactionDelay`, see above
    await page.keyboard.press('Enter');
    await page.keyboard.type('abc');
    // The cursor is still on the line, so it shows raw: marker first, then the typed text.
    await expect(body.locator('.cm-line').first()).toHaveText(`${marker}abc`);
  }
  // The formatting bar runs the same command.
  const body = await newNote(page);
  await page.getByRole('toolbar', { name: 'Mise en forme' }).getByRole('button', { name: 'Liste à puces' }).click();
  await page.keyboard.type('abc');
  await expect(body.locator('.cm-line').first()).toHaveText('- abc');
});

test.describe('dark appearance', () => {
  test.use({ colorScheme: 'dark' });

  test('the / menu follows the app theme', async ({ page }) => {
    await newNote(page);
    await page.keyboard.type('/');
    await expect(page.getByRole('option', { name: 'Titre 1' })).toBeVisible();
    const tip = page.locator('.cm-tooltip');
    // The app's dark surface, not CodeMirror's default light one (rgb(245, 245, 245)).
    await expect(tip).toHaveCSS('background-color', 'rgb(26, 35, 31)');
    await expect(tip.locator('li[aria-selected]')).toHaveCSS('color', 'rgb(234, 240, 236)');
    await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'dark' });
    await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
    const { violations } = await new AxeBuilder({ page })
      .include('.cm-tooltip')
      // The list is driven from the editor (arrows, Enter), not focused: CodeMirror's design.
      .disableRules('scrollable-region-focusable')
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
      .analyze();
    expect(violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
  });
});

test('⌘K inserts a link and the palette stays closed', async ({ page }) => {
  const body = await newNote(page);
  await page.keyboard.type('voir');
  await page.keyboard.press('ControlOrMeta+k');
  await expect(page.getByRole('dialog', { name: 'Palette de commandes' })).toHaveCount(0);
  await expect(body).toBeFocused();
  await expect(body).toContainText('voir[](https://)');
});

test('a 1 MiB note opens and takes a keystroke', async ({ page }) => {
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  // Created through the fake backend's test helper: typing 1 MiB would test Playwright, not the editor.
  const line = 'Ligne de la note numéro 0000, un peu de texte pour la remplir bien comme il faut.\n';
  const text = line.repeat(Math.floor(1_000_000 / line.length));
  const id = await page.evaluate(
    ([t]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo('Gros carnet', t),
    [text],
  );
  await page.goto(`/#/notes/${id}`);
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await expect(body).toBeVisible();
  await body.click();
  await page.keyboard.press('ControlOrMeta+End');
  await page.keyboard.type('x');
  await expect
    .poll(() => page.evaluate((i) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(i), id))
    .toMatch(/x$/);
});

test('note page passes axe', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const body = await newNote(page);
  await page.keyboard.type('# Titre\n\n| Semis | Date |\n| --- | --- |\n| Radis | lundi |\n\n- [ ] une case\n- un point\n\n[lien](https://exemple.org)');
  // A code block with its colours and its « Copier » button (#1177).
  await page.keyboard.type('\n\n```rust\nfn semer() {}\n```');
  await expect(body.getByRole('button', { name: 'Copier le code', exact: true })).toBeVisible();
  await expect(body).toContainText('une case');
  await expect(body.locator('.cm-table-widget table')).toBeVisible();
  await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
  await page.waitForLoadState('networkidle');
  await page.waitForTimeout(400);
  const { violations } = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  expect(violations.map((v) => `${v.id}: ${v.help} ${v.nodes.map((n) => n.html).join(' | ')}`)).toEqual([]);
});

test('a change made elsewhere shows in the body being read, its caret left where it was (#1152, #1279)', async ({ page }) => {
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const id = await page.evaluate(() =>
    (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo('Carnet des balises', 'Relever les balises du port.'),
  );
  await page.goto(`/#/notes/${id}`);
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await body.click();
  await page.keyboard.press('ControlOrMeta+Home');
  for (let i = 0; i < 8; i++) await page.keyboard.press('ArrowRight');
  await expect(body).toBeFocused();
  // Another window saves the note while the caret is in this one's body, after « Relever ».
  await page.evaluate(
    (i) => (window as unknown as { __stenoMock: Mock }).__stenoMock.editMemo(i, { body: 'Relever les balises du port et du chenal.' }),
    id,
  );
  // The change shows, and typing goes on from it without a conflict.
  await expect(body).toHaveText('Relever les balises du port et du chenal.');
  await expect(body).toBeFocused();
  await page.keyboard.type('vite ');
  await expect
    .poll(() => page.evaluate((i) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(i), id))
    .toBe('Relever vite les balises du port et du chenal.');
  await expect(page.locator('[data-memo-conflict]')).toHaveCount(0);
});

test('a line added elsewhere while the note is typed in: both stay, in the middle of a word too (#1459)', async ({ page }) => {
  const DAY = '- **09:10** Relire le plan\n- **09:40** Appeler le port';
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const id = await page.evaluate((d) => (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo('Jeudi 17 décembre 2026', d), DAY);
  await page.goto(`/#/notes/${id}`);
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  const elsewhere = (from: string, line: string) =>
    page.evaluate(
      ([i, before, l]) => {
        const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
        if (mock.memoBody(Number(i)) !== before) throw new Error(`saved already: ${mock.memoBody(Number(i))}`);
        mock.editMemo(Number(i), { body: `${before}\n${l}` });
      },
      [String(id), from, line],
    );
  const stored = () => page.evaluate((i) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(i), id);
  await body.click();
  await page.keyboard.press('ControlOrMeta+End');
  // Between two keys, before the first one is saved.
  await page.keyboard.type(' de');
  await elsewhere(DAY, '- **10:05** Commander les bouées');
  await page.keyboard.type('main');
  const first = `${DAY} demain\n- **10:05** Commander les bouées`;
  await expect.poll(stored).toBe(first);
  // While a word is being composed, as a phone's keyboard does with each one.
  const keyboard = await page.context().newCDPSession(page);
  const compose = (text: string) => keyboard.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
  await page.keyboard.type(' ');
  await expect.poll(stored).toBe(first.replace('demain', 'demain '));
  await compose('mat');
  await elsewhere(first.replace('demain', 'demain '), '- **10:06** Et les cordages');
  await expect(body).toContainText('Et les cordages');
  await compose('matin');
  await keyboard.send('Input.insertText', { text: 'matin' });
  await page.keyboard.type(' !');
  await expect.poll(stored).toBe(`${DAY} demain matin !\n- **10:05** Commander les bouées\n- **10:06** Et les cordages`);
  await expect(page.locator('[data-memo-conflict]')).toHaveCount(0);
  await expect(body).toBeFocused();
  // Undoing takes back what was typed, not the lines added elsewhere.
  for (let i = 0; i < 6; i++) await page.keyboard.press('ControlOrMeta+z');
  await expect(body).toContainText('Et les cordages');
  await expect(body).not.toContainText('matin');
});

test('find & replace, outline, word count, and axe on open tools (#1174)', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const id = await page.evaluate(() =>
    (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo(
      'Carnet Phare',
      '# Introduction\nPoint phare avec [Phare](steno:meeting/phare-7).\n\n## Budget\nSuivi phare.',
    ),
  );
  await page.goto(`/#/notes/${id}`);

  // Word & character count visible at bottom of note.
  await expect(page.locator('[data-note-stats]')).toContainText('mots');

  // Outline button opens side panel listing the two headings.
  await page.locator('[data-note-outline-toggle]').click();
  const outline = page.locator('[data-note-outline]');
  await expect(outline).toBeVisible();
  await expect(outline.locator('[data-note-outline-item]')).toHaveCount(2);
  await outline.locator('[data-note-outline-item="1"]').click();

  // Open Find & Replace bar with Ctrl/Cmd+F, search "phare", check axe while both tools are open.
  // The pages run with a macOS user agent: ⌘F (Ctrl+F is the editor's "cursor right" there).
  await page.keyboard.press('Meta+f');
  const findInput = page.locator('[data-note-find-input]');
  await expect(findInput).toBeFocused();
  await findInput.fill('phare');
  await expect(page.locator('[data-note-find-count]')).toHaveText('1/3');

  await page.locator('[data-note-replace-toggle]').click();
  await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
  const { violations } = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  expect(violations.map((v) => `${v.id}: ${v.help} ${v.nodes.map((n) => n.html).join(' | ')}`)).toEqual([]);

  // Replace all leaves `steno:meeting/phare-7` intact.
  await page.locator('[data-note-replace-input]').fill('Fanal');
  await page.locator('[data-note-replace-all]').click();
  await expect
    .poll(() => page.evaluate((i) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(i), id))
    .toBe('# Introduction\nPoint Fanal avec [Fanal](steno:meeting/phare-7).\n\n## Budget\nSuivi Fanal.');

  // Escape closes find bar and returns focus to the editor, then Undo reverts all replacements at once.
  await page.locator('[data-note-find-input]').press('Escape');
  await expect(page.locator('[data-note-find-bar]')).toBeHidden();
  await page.keyboard.press('ControlOrMeta+z');
  await expect
    .poll(() => page.evaluate((i) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(i), id))
    .toBe('# Introduction\nPoint phare avec [Phare](steno:meeting/phare-7).\n\n## Budget\nSuivi phare.');
});
