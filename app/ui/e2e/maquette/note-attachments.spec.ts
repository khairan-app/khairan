// Note attachments end-to-end tests (#1095) against the mock backend: attaching images & documents
// on a new note, inline image block widget, file chip, `/` menu, bare URL paste, bottom strip
// (removing chip from text keeps attachment; deleting from strip removes it), `.zip` export menu,
// search (`memo_file` under Notes), Settings → Privacy disk usage, and WCAG A/AA in light & dark.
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
