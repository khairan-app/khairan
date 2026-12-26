// Note attachments end-to-end tests (#1095) against the mock backend: attaching images & documents
// on a new note, inline image block widget, file chip, `/` menu, bare URL paste, bottom strip
// (removing chip from text keeps attachment; deleting from strip removes it), `.zip` export menu,
// search (`memo_file` under Notes), Settings → Privacy disk usage, and WCAG A/AA in light & dark;
// a file goes where it was put whatever is typed while it is stored, and once the note is left.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

// Valid 1×1 transparent PNG (67 bytes) so `<img>` loads cleanly in Chromium.
const PNG_1X1 = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64',
);

async function openNewNote(page: Page) {
  await page.goto('/#/notes/new');
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await expect(body).toBeFocused();
  return body;
}

test('attaching an image and a text file on a new note renders an image block, a chip, the strip and zip export', async ({ page }) => {
  const body = await openNewNote(page);

  // Attach an image via the hidden file input (same path as clicking the paperclip button).
  const input = page.locator('[data-memo-file-input]');
  await input.setInputFiles([
    { name: 'architecture.png', mimeType: 'image/png', buffer: PNG_1X1 },
    { name: 'spec-nova.txt', mimeType: 'text/plain', buffer: Buffer.from('Budget valide pour Nova 2027') },
  ]);

  // The blank new note was created automatically with a fallback title and got its route.
  await expect(page).toHaveURL(/#\/notes\/\d+$/);
  await expect(page.locator('[data-memo-title]')).toHaveValue('architecture');

  // Move the cursor to a fresh line at the bottom so the standalone image renders as a block widget.
  await body.click();
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Suite des notes');

  // Inline image renders as a block widget with a loaded <img>, and the text file as a chip.
  const imgBlock = body.locator('.cm-file-block');
  await expect(imgBlock).toHaveCount(1);
  await expect(imgBlock.locator('img')).toBeVisible();
  await expect(imgBlock.locator('.cm-file-name')).toHaveText('architecture.png');

  const chip = body.locator('.cm-file-chip');
  await expect(chip).toHaveCount(1);
  await expect(chip).toContainText('spec-nova.txt');

  // Bottom strip lists both files.
  const strip = page.locator('[data-memo-attachments]');
  await expect(strip).toBeVisible();
  await expect(strip.locator('[data-memo-file]')).toHaveCount(2);

  // Note actions menu now offers `.zip` export alongside Markdown.
  await page.getByRole('button', { name: 'Actions sur la note' }).click();
  await expect(page.getByRole('menuitem', { name: 'Exporter avec les pièces jointes (.zip)' })).toBeVisible();
  await page.keyboard.press('Escape');

  // Search finds the attached text file under the Notes group and links back to the note.
  await page.goto('/#/search?q=Budget');
  const noteGroup = page.locator('.group').filter({ hasText: 'Notes' });
  await expect(noteGroup).toBeVisible();
  await expect(noteGroup).toContainText('Pièce jointe');
  await expect(noteGroup).toContainText('spec-nova.txt');

  // Settings → Privacy shows the disk space used by note attachments.
  await page.goto('/#/settings?section=privacy');
  const usage = page.locator('[data-memo-files-usage]');
  await expect(usage).toBeVisible();
  await expect(usage).toContainText('2 fichiers');
});

test('removing a chip from the body keeps the attachment; deleting from the strip deletes it', async ({ page }) => {
  const body = await openNewNote(page);
  await page.locator('[data-memo-title]').fill('Revue contrat');
  await body.click();
  await page.locator('[data-memo-file-input]').setInputFiles({
    name: 'contrat.txt',
    mimeType: 'text/plain',
    buffer: Buffer.from('Clause de confidentialite'),
  });

  const strip = page.locator('[data-memo-attachments]');
  await expect(strip.locator('[data-memo-file]')).toHaveCount(1);

  // Clear the body completely: the file stays in the strip, and re-inserting puts the chip back.
  await body.click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('Backspace');
  await expect(strip.locator('[data-memo-file]')).toHaveCount(1);

  await strip.getByRole('button', { name: 'Insérer contrat.txt dans la note' }).click();
  await page.keyboard.press('Enter');
  await expect(body.locator('.cm-file-chip')).toContainText('contrat.txt');

  // Delete from the strip (with confirmation): the file disappears and the chip shows Supprimé.
  await strip.getByRole('button', { name: 'Supprimer contrat.txt' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Supprimer' }).click();
  await expect(strip).toHaveCount(0);
  await expect(body.locator('.cm-file-chip.cm-file-deleted')).toContainText('Supprimé');
});

test('slash menu offers attaching a file and bare URL paste formats as [domain](url) and lists external link', async ({ page }) => {
  const body = await openNewNote(page);

  // `/` menu lists « Joindre un fichier… ».
  await page.keyboard.type('/joindre');
  await expect(page.getByRole('option', { name: 'Joindre un fichier…' })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('Backspace');

  // Paste a bare external URL: becomes `[example.test](https://www.example.test/docs)` and appears in the links strip.
  await body.evaluate((el) => {
    const dt = new DataTransfer();
    dt.setData('text/plain', 'https://www.example.test/docs');
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
  });
  await expect(body).toContainText('[example.test](https://www.example.test/docs)');
  const strip = page.locator('[data-memo-attachments]');
  await expect(strip).toBeVisible();
  await expect(strip.locator('[data-memo-link]')).toContainText('example.test');
});

for (const scheme of ['light', 'dark'] as const) {
  test(`attachments UI has no WCAG A/AA violation (${scheme} theme)`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    const body = await openNewNote(page);
    await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
    await page.locator('[data-memo-title]').fill('Accessibilité pièces jointes');
    await page.locator('[data-memo-file-input]').setInputFiles([
      { name: 'capture.png', mimeType: 'image/png', buffer: PNG_1X1 },
      { name: 'annexe.txt', mimeType: 'text/plain', buffer: Buffer.from('Annexe') },
    ]);
    await body.click();
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Voir [Site exemple](https://example.test/a11y)');
    await page.waitForTimeout(350);

    await expect(body.locator('.cm-file-block')).toHaveCount(1);
    await expect(page.locator('[data-memo-attachments]')).toBeVisible();

    const { violations } = await new AxeBuilder({ page })
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
      .analyze();
    expect(violations, JSON.stringify(violations, null, 2)).toEqual([]);
  });
}

type Mock = {
  createMemo(title: string, body: string): number;
  memoBody(id: number): string;
  editMemo(id: number, patch: { title?: string; body?: string }): void;
  slow(cmd: string, ms: number): void;
  fail(cmd: string, on: boolean): void;
  awaitFile(memoId: number, file: { uid: string; name: string; mime: string; size: number }): void;
  fileComes(uid: string, data: string): void;
};
type WithMock = { __stenoMock: Mock };
const mockBody = (page: Page, id: number) => page.evaluate((i) => (window as unknown as WithMock).__stenoMock.memoBody(i), id);
/** Storing a file takes `ms` more. */
const slowFiles = (page: Page, ms: number) => page.evaluate((n) => (window as unknown as WithMock).__stenoMock.slow('add_memo_file', n), ms);

/** Opens a note made of `text`, with the caret at the end of its first line. */
async function openNote(page: Page, text: string): Promise<number> {
  await page.goto('/#/notes');
  await page.waitForFunction(() => '__stenoMock' in window);
  const id = await page.evaluate((b) => (window as unknown as WithMock).__stenoMock.createMemo('Visite des salles', b), text);
  await page.goto(`/#/notes/${id}`);
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await body.locator('.cm-line').first().click();
  await page.keyboard.press('End');
  await slowFiles(page, 700);
  return id;
}

/** Pastes files, or drops them at a point of the page. */
async function give(page: Page, names: string[], drop?: { x: number; y: number }) {
  await page.evaluate(
    ([list, base64, at]) => {
      const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
      const dt = new DataTransfer();
      for (const n of list) dt.items.add(new File([bytes], n, { type: 'image/png' }));
      const to = document.querySelector('.cm-content')!;
      const common = { bubbles: true, cancelable: true };
      to.dispatchEvent(at ? new DragEvent('drop', { ...common, dataTransfer: dt, clientX: at.x, clientY: at.y }) : new ClipboardEvent('paste', { ...common, clipboardData: dt }));
    },
    [names, PNG_1X1.toString('base64'), drop] as const,
  );
}
const images = (page: Page) => page.locator('main .cm-content .cm-file-block');

test('an image pasted goes where it was pasted, though the user goes on writing', async ({ page }) => {
  const id = await openNote(page, 'Trois salles\nBadges');
  await give(page, ['plan.png']);
  await page.keyboard.type(' à visiter');
  await page.keyboard.press('Home');
  await page.keyboard.type('Lundi : ');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('End');
  await page.keyboard.type(' et');
  await expect(images(page)).toHaveCount(1);
  // The caret is where the user writes.
  await page.keyboard.type(' plans');
  await expect.poll(() => mockBody(page, id)).toMatch(/^Lundi : Trois salles à visiter\n!\[plan\.png\]\([^)]*\)\n\nBadges et plans$/);
});

test('without a word typed meanwhile, the caret goes after the image', async ({ page }) => {
  const id = await openNote(page, 'Trois salles');
  await give(page, ['plan.png']);
  await expect(images(page).or(page.locator('main .cm-content', { hasText: 'plan.png' })).first()).toBeVisible();
  await page.keyboard.type('Badges');
  await expect.poll(() => mockBody(page, id)).toMatch(/^Trois salles\n!\[plan\.png\]\([^)]*\)\nBadges$/);
});

test('the title being typed keeps the keyboard when an image arrives', async ({ page }) => {
  const id = await openNote(page, 'Trois salles');
  await give(page, ['plan.png']);
  await page.locator('[data-memo-title]').fill('Visite');
  await expect(images(page)).toHaveCount(1);
  await page.keyboard.type(' de lundi');
  await expect(page.locator('[data-memo-title]')).toHaveValue('Visite de lundi');
  await expect.poll(() => mockBody(page, id)).toMatch(/^Trois salles\n!\[plan\.png\]\([^)]*\)\n$/);
});

test('an image dropped goes to the line it was dropped on, though the user goes on writing', async ({ page }) => {
  const id = await openNote(page, 'Trois salles\nBadges\nPlans');
  const line = (await page.locator('main .cm-line', { hasText: 'Badges' }).boundingBox())!;
  await give(page, ['plan.png'], { x: line.x + line.width - 10, y: line.y + line.height / 2 });
  await page.locator('main .cm-line').first().click();
  await page.keyboard.press('End');
  await page.keyboard.type(' à visiter');
  await expect(images(page)).toHaveCount(1);
  await expect.poll(() => mockBody(page, id)).toMatch(/^Trois salles à visiter\nBadges\n!\[plan\.png\]\([^)]*\)\n\nPlans$/);
});

test('a note left while its images are being stored gets them in its text', async ({ page }) => {
  const id = await openNote(page, 'Trois salles\nBadges');
  await give(page, ['plan.png', 'badge.png']);
  await page.keyboard.type(' à visiter');
  // Another one, further down, stored at the same time.
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('End');
  await give(page, ['scene.png']);
  await page.goto('/#/actions');
  await expect(page.locator('main .cm-content')).toHaveCount(0);
  await expect.poll(() => mockBody(page, id)).toMatch(/^Trois salles à visiter\n!\[plan\.png\]\([^)]*\)\n!\[badge\.png\]\([^)]*\)\n\nBadges\n!\[scene\.png\]\([^)]*\)\n$/);
});

test('images added to a note changed elsewhere are not lost when it is left on the other version', async ({ page }) => {
  const id = await openNote(page, 'Trois salles');
  await give(page, ['plan.png']);
  await page.keyboard.type(' à visiter');
  await page.evaluate((i) => (window as unknown as WithMock).__stenoMock.editMemo(i, { body: 'Écrit ailleurs' }), id);
  await page.evaluate(() => (location.hash = '#/actions'));
  const ask = page.getByRole('button', { name: 'Quitter sans enregistrer' });
  await expect(ask.or(page.getByRole('heading', { name: 'Décisions & actions' })).first()).toBeVisible();
  if (await ask.isVisible()) await ask.click();
  await expect.poll(() => mockBody(page, id)).toMatch(/^Écrit ailleurs\n!\[plan\.png\]\([^)]*\)\n$/);
});

test('a new note left while its only image fails to be stored is not kept', async ({ page }) => {
  await openNewNote(page);
  await slowFiles(page, 500);
  await page.evaluate(() => (window as unknown as WithMock).__stenoMock.fail('add_memo_file', true));
  await give(page, ['plan-du-phare.png']);
  await expect(page.locator('[data-memo-title]')).toHaveValue('plan-du-phare');
  await page.goto('/#/notes');
  await expect(page.getByText('Échec simulé : add_memo_file').first()).toBeVisible();
  await expect(page.locator('main').getByText('plan-du-phare')).toHaveCount(0);
});

test('an image with a very long name does not widen the note', async ({ page }) => {
  await openNote(page, 'Trois salles');
  const editor = page.locator('main .cm-editor');
  const before = (await editor.boundingBox())!.width;
  await give(page, [`${'plan-de-la-salle-'.repeat(12)}.png`, `${'plan de la salle '.repeat(12)}.png`]);
  await expect(images(page)).toHaveCount(2);
  expect((await editor.boundingBox())!.width).toBe(before);
  const card = (await images(page).first().boundingBox())!;
  const button = (await images(page).first().getByRole('button', { name: /^Modifier/ }).boundingBox())!;
  expect(button.x + button.width).toBeLessThanOrEqual(card.x + card.width);
});

test('files still on another device are drawn in their place, and come while the note is written', async ({ page }) => {
  const plan = { uid: '0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f', name: 'plan-du-stand.png', mime: 'image/png', size: 1_258_291 };
  const quote = { uid: '0191e0a0-7c1e-7cc3-98c4-dc0c0c073990', name: 'devis.pdf', mime: 'application/pdf', size: 402_100 };
  const id = await openNote(page, `Le stand\n\n![Plan](steno:file/~${plan.uid})\n\nVoir le [devis.pdf](steno:file/~${quote.uid}) avant jeudi.`);
  await page.evaluate(([i, all]) => all.forEach((f) => (window as unknown as WithMock).__stenoMock.awaitFile(i, f)), [id, [plan, quote]] as const);

  const body = page.locator('main .cm-content');
  await expect(body.locator('.cm-file-awaited')).toHaveText(/^Image pas encore arrivée\s*Plan\s·\s1,2\sMo$/);
  await expect(body.locator('.cm-file-chip')).toHaveText(/^devis\.pdf\s·\spas encore arrivé$/);
  await expect(body).not.toContainText('steno:');
  const lines = page.locator('[data-memo-attachments] [data-awaited-file]');
  await expect(lines).toHaveCount(2);
  await expect(lines.last()).toContainText(/devis\.pdf.*393\sKo · pas encore arrivé/);
  await body.locator('.cm-file-none').click();
  await expect(page.getByText('Ce fichier est encore sur un autre de vos appareils. Il arrivera tout seul.')).toBeVisible();

  await body.locator('.cm-line').first().click();
  await page.keyboard.press('End');
  await page.keyboard.type(' fait six');
  await page.evaluate(([u, data]) => (window as unknown as WithMock).__stenoMock.fileComes(u, data), [plan.uid, PNG_1X1.toString('base64')] as const);
  await expect(body.locator('.cm-file-img')).toBeVisible();
  await page.keyboard.type(' mètres.');
  await expect.poll(() => mockBody(page, id)).toMatch(new RegExp(`^Le stand fait six mètres\\.\\n\\n!\\[Plan\\]\\(steno:file/\\d+\\)\\n\\nVoir le \\[devis\\.pdf\\]\\(steno:file/~${quote.uid}\\)`));
  await expect(page.getByText('Modifiée ailleurs')).toHaveCount(0);
  await expect(lines).toHaveCount(1);
  await expect(page.locator('[data-memo-attachments] [data-memo-file]')).toHaveCount(1);
});
