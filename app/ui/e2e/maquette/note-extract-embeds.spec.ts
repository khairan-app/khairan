// Embedded meeting extracts end-to-end tests (#1093) against the mock backend:
// inserting an extract card via `/int` (« Intégrer un extrait »), displaying title, meeting, date
// and sentences, playing & pausing against the mock kept audio without collapsing or navigating,
// showing struck-through « Supprimé » after the extract is deleted, and axe WCAG A/AA in light & dark.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

async function createDemoExtract(page: Page, title: string) {
  await page.goto('/#/meetings/daily-cygne?tab=transcript');
  const main = page.locator('main');
  await main.getByRole('button', { name: 'Choisir un passage' }).click();
  const pick = (text: string) => main.locator('li.seg', { hasText: text }).getByRole('checkbox');
  await pick('Sur APP-1251, je propose').focus();
  await page.keyboard.press('Space');
  await pick('Donc décision : pagination par 500').focus();
  await page.keyboard.press('Shift+Space');
  const bar = main.getByRole('group', { name: 'Nouvel extrait' });
  const titleInput = bar.getByRole('textbox', { name: 'Titre ou commentaire de l’extrait (facultatif)' });
  await titleInput.fill(title);
  await titleInput.press('Enter');
  await expect(page.getByText(`Extrait enregistré : ${title}`, { exact: true })).toBeVisible();
}

test('embed an extract via / menu, play mock audio, and show Supprimé when deleted', async ({ page }) => {
  await createDemoExtract(page, 'Pagination du batch');

  // Open a new note and embed the extract via `/int` → « Intégrer un extrait ».
  await page.goto('/#/notes/new');
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await expect(body).toBeFocused();
  await page.keyboard.type('/int');
  const embedOption = page.getByRole('option', { name: 'Intégrer un extrait' });
  await expect(embedOption).toBeVisible();
  await embedOption.click();

  // The extract picker opens automatically on `!@`.
  const extractOption = page.getByRole('option', { name: /Pagination du batch/ });
  await expect(extractOption).toBeVisible();
  await extractOption.click();

  // The embedded extract card renders immediately with title, meeting, sentences and ▶ button.
  const card = body.locator('.cm-extract-card');
  await expect(card).toHaveCount(1);
  await expect(card).toContainText('Pagination du batch');
  await expect(card).toContainText('Daily CYGNE');
  await expect(card).toContainText('Sur APP-1251, je propose');

  // Play & pause against the mock kept audio without navigating away or collapsing the card.
  const playBtn = card.locator('[data-extract-play]');
  await expect(playBtn).toBeVisible();
  await expect(playBtn).toHaveAttribute('aria-pressed', 'false');
  await playBtn.click();
  await expect(playBtn).toHaveAttribute('aria-pressed', 'true');
  await expect(page).toHaveURL(/#\/notes\/\d+$/);
  await playBtn.click();
  await expect(playBtn).toHaveAttribute('aria-pressed', 'false');

  // Remember the note URL, delete the extract on the meeting page, then come back to the note.
  const noteUrl = page.url();
  await page.goto('/#/meetings/daily-cygne?tab=transcript');
  const item = page.locator('main li.extract', { hasText: 'Pagination du batch' });
  await item.getByRole('button', { name: 'Actions sur l’extrait « Pagination du batch »' }).click();
  await page.getByRole('menuitem', { name: 'Supprimer…' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Supprimer' }).click();
  await expect(item).toHaveCount(0);

  await page.goto(noteUrl);
  const deletedCard = page.locator('main .cm-extract-card.cm-extract-deleted');
  await expect(deletedCard).toHaveCount(1);
  await expect(deletedCard).toContainText('Pagination du batch');
  await expect(deletedCard).toContainText('Supprimé');
});

for (const scheme of ['light', 'dark'] as const) {
  test(`embedded extract card has no WCAG A/AA violation (${scheme} theme)`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    await createDemoExtract(page, 'Décision pagination');

    await page.goto('/#/notes/new');
    await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
    const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
    await expect(body).toBeFocused();
    await page.keyboard.type('!@pagination');
    const opt = page.getByRole('option', { name: /Décision pagination/ });
    await expect(opt).toBeVisible();
    await opt.click();

    await expect(body.locator('.cm-extract-card [data-extract-play]')).toBeVisible();

    const { violations } = await new AxeBuilder({ page })
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
      .analyze();
    expect(violations, JSON.stringify(violations, null, 2)).toEqual([]);
  });
}
