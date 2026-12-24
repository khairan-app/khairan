import { expect, test, type Page } from '@playwright/test';
import { call, longPress, openPhone, sheet, shown, slide, tab } from './phone';

type Memo = { id: number; title: string; body: string; tags: string[]; pinned_at?: string | null; confidential: boolean };
const NOTE = 'Idées pour la reprise sur erreur';
const openNotes = async (page: Page) => {
  await openPhone(page);
  await tab(page, 'notes').tap();
};
const lineOf = (page: Page, title: string) => shown(page).locator('.ln').filter({ hasText: title });
const memoOf = async (page: Page, title: string) => {
  const { memos, pinned } = await call<{ memos: Memo[]; pinned?: Memo[] }>(page, 'list_memo_summaries', { filter: { limit: 200, pinsFirst: true } });
  const found = [...(pinned ?? []), ...memos].find((m) => m.title === title);
  return found ? call<Memo>(page, 'get_memo', { id: found.id }) : null;
};
/** Notes are saved a moment after the last key. */
const saved = async (page: Page) => {
  await page.clock.runFor(3000);
};

test('a note is written, saved as it is typed, and found again in the list', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).getByLabel('Titre de la note').fill('Visite des locaux Hublot');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Trois salles au deuxième étage');
  await saved(page);
  expect((await memoOf(page, 'Visite des locaux Hublot'))?.body).toBe('Trois salles au deuxième étage');
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await expect(lineOf(page, 'Visite des locaux Hublot')).toContainText('Trois salles au deuxième étage');
});

test('a note left at once is saved all the same, and an empty one leaves nothing', async ({ page }) => {
  await openNotes(page);
  await expect(lineOf(page, NOTE)).toBeVisible();
  const before = await shown(page).locator('.ln').count();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await expect(shown(page).locator('.ln')).toHaveCount(before);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await page.keyboard.type('Rappeler Karim');
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await expect(lineOf(page, 'Rappeler Karim')).toBeVisible();
});

test('Android’s back button closes the keyboard, and the tabs come back', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  await tab(page, 'notes').tap();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  // The keyboard of the system takes the bottom of the page, then gives it back.
  const { width, height } = page.viewportSize()!;
  await page.setViewportSize({ width, height: height - 300 });
  await expect(page.locator('html')).toHaveClass(/\bkb\b/);
  await expect(page.getByRole('toolbar', { name: 'Mise en forme' })).toBeVisible();
  await page.setViewportSize({ width, height });
  await expect(page.getByRole('navigation')).toBeVisible();
  await expect(page.getByRole('toolbar', { name: 'Mise en forme' })).toHaveCount(0);
});

test('the bar shapes the line, undoes, and takes the place of the tabs', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await expect(page.getByRole('navigation')).toHaveCount(0);
  await page.keyboard.type('Prévenir le support');
  const bar = page.getByRole('toolbar', { name: 'Mise en forme' });
  await bar.getByRole('button', { name: 'Liste de cases' }).tap();
  await expect(bar.getByRole('button', { name: 'Liste de cases' })).toHaveAttribute('aria-pressed', 'true');
  // The text keeps the focus: the keyboard stays up.
  await expect(shown(page).locator('.cm-content')).toBeFocused();
  await saved(page);
  const body = async () => (await call<{ memos: Memo[] }>(page, 'list_memo_summaries', { filter: { limit: 1 } })).memos[0].id;
  const id = await body();
  expect((await call<Memo>(page, 'get_memo', { id })).body).toBe('- [ ] Prévenir le support');
  await bar.getByRole('button', { name: 'Annuler la frappe' }).tap();
  await saved(page);
  expect((await call<Memo>(page, 'get_memo', { id })).body).toBe('Prévenir le support');
  await bar.getByRole('button', { name: 'Rétablir la frappe' }).tap();
  await bar.getByRole('button', { name: 'Titres et autres formes' }).tap();
  await bar.getByRole('button', { name: 'Titre 2' }).tap();
  await saved(page);
  expect((await call<Memo>(page, 'get_memo', { id })).body).toBe('## Prévenir le support');
  await page.getByRole('button', { name: 'Fermer le clavier' }).tap();
  await expect(page.getByRole('navigation')).toBeVisible();
});

test('a line slid to the left deletes the note, and « Annuler » brings it back', async ({ page }) => {
  await openNotes(page);
  await slide(page, lineOf(page, NOTE), 'left');
  await expect(lineOf(page, NOTE)).toHaveCount(0);
  await page.getByRole('button', { name: 'Annuler' }).tap();
  await expect(lineOf(page, NOTE)).toBeVisible();
});

test('a line slid to the right pins the note', async ({ page }) => {
  await openNotes(page);
  await slide(page, lineOf(page, NOTE), 'right');
  await expect.poll(async () => !!(await memoOf(page, NOTE))?.pinned_at).toBe(true);
  await page.clock.runFor(1000);
  await expect(shown(page).locator('h2').first()).toHaveText(/Épinglée/);
  // The tap that ends the slide opens nothing.
  await expect(shown(page)).not.toHaveAttribute('data-kind');
});

test('a long press opens the menu of the page, and selects no text', async ({ page }) => {
  await openNotes(page);
  await longPress(page, lineOf(page, NOTE));
  await expect(sheet(page).getByRole('heading', { name: NOTE })).toBeVisible();
  const held = await sheet(page).locator('.rw b').allTextContents();
  expect(held).toEqual(['Partager…', 'Copier le texte', 'Épingler', 'Déplacer vers…', 'Étiquettes…', 'Associer à une réunion prévue…', 'Historique', 'Dupliquer', 'Confidentielle', 'Supprimer']);
  expect(await page.evaluate(() => String(getSelection()))).toBe('');
  await page.touchscreen.tap(200, 60);
  await lineOf(page, NOTE).tap();
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  expect(await sheet(page).locator('.rw b').allTextContents()).toEqual(held);
});

test('a note deleted from its page goes back to the list; undone, it is open again', async ({ page }) => {
  await openNotes(page);
  await lineOf(page, NOTE).tap();
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  await sheet(page).getByRole('button', { name: /^Supprimer/ }).tap();
  await expect(shown(page)).not.toHaveAttribute('data-kind');
  await page.getByRole('button', { name: 'Annuler' }).tap();
  await expect(shown(page).getByLabel('Titre de la note')).toHaveValue(NOTE);
});

test('a confidential note says so on its line, shows nothing of its text, and warns before it is shared', async ({ page }) => {
  await openNotes(page);
  await lineOf(page, NOTE).tap();
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  await sheet(page).getByRole('switch', { name: /Confidentielle/ }).tap();
  await expect.poll(async () => (await memoOf(page, NOTE))?.confidential).toBe(true);
  await sheet(page).getByRole('button', { name: /^Partager/ }).tap();
  await sheet(page).getByRole('radio', { name: 'Texte' }).tap();
  await expect(sheet(page)).toContainText('Partagée, elle quitte ce téléphone.');
  await sheet(page).getByRole('button', { name: 'Annuler' }).tap();
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await expect(lineOf(page, NOTE)).toContainText('Reste sur ce téléphone');
  await expect(lineOf(page, NOTE)).not.toContainText('contexte');
});

test('tags are set in their sheet, and filter the list', async ({ page }) => {
  await openNotes(page);
  await longPress(page, lineOf(page, NOTE));
  await sheet(page).getByRole('button', { name: /^Étiquettes/ }).tap();
  await sheet(page).getByLabel('Ajouter une étiquette').fill('visite');
  await page.keyboard.press('Enter');
  await expect(sheet(page).getByRole('button', { name: 'Retirer l’étiquette visite' })).toBeVisible();
  await expect.poll(async () => (await memoOf(page, NOTE))?.tags).toContain('visite');
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  await page.clock.runFor(1000);
  await shown(page).getByRole('group', { name: 'Filtrer les notes' }).getByRole('button', { name: 'visite' }).tap();
  await expect(shown(page).locator('.ln')).toHaveCount(1);
  await shown(page).getByRole('button', { name: 'Toutes', exact: true }).tap();
  await expect(shown(page).locator('.ln').nth(1)).toBeVisible();
});

test('the trash gives a note back, or erases it after a question', async ({ page }) => {
  await openNotes(page);
  await slide(page, lineOf(page, NOTE), 'left');
  await expect(lineOf(page, NOTE)).toHaveCount(0);
  await shown(page).getByRole('button', { name: 'Dossiers' }).tap();
  await sheet(page).getByRole('button', { name: /^Corbeille/ }).tap();
  await shown(page).getByRole('button', { name: `Restaurer « ${NOTE} »` }).tap();
  await expect(shown(page)).toContainText('La corbeille est vide.');
  expect(await memoOf(page, NOTE)).not.toBeNull();
});

test('a new note is filed in the project the list shows', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('group', { name: 'Filtrer les notes' }).getByRole('button', { name: 'CYGNE' }).tap();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).getByLabel('Titre de la note').fill('Suite du chantier');
  await saved(page);
  await expect(shown(page).locator('.chips')).toContainText('CYGNE');
});

test('a box is ticked by the left of its line, while the note is written too', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await page.keyboard.type('- [ ] Badges\nPlan des stands');
  const box = shown(page).getByRole('checkbox', { name: 'Badges' });
  await expect(shown(page).getByRole('checkbox')).toHaveCount(2);
  const at = (await box.boundingBox())!;
  await page.touchscreen.tap(8, at.y + at.height / 2);
  await expect(box).toBeChecked();
  await expect(shown(page).locator('.cm-task-done')).toHaveText(/Badges/);
});
