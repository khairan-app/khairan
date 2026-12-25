// The checkboxes written in notes, in « Décisions & actions » (#1324), against the fake backend.
import { expect, test, type Page } from '@playwright/test';
import { measureLayout } from './layout-audit';

// As `window-sizes.spec.ts`: no page transition under the measure.
test.use({ contextOptions: { reducedMotion: 'reduce' } });

async function writeNote(page: Page, title: string, lines: string[]) {
  await page.goto('/#/notes/new');
  await page.getByRole('textbox', { name: 'Titre de la note' }).fill(title);
  await page.locator('[data-memo-body]').click();
  await page.keyboard.insertText(lines.join('\n'));
}
/** By the sidebar, as a person does: the fake backend keeps its notes while the page stays. */
const toActions = async (page: Page) => {
  await page.getByRole('navigation', { name: 'Navigation principale' }).getByRole('link', { name: 'Décisions & actions' }).click();
  await expect(page.getByRole('heading', { name: 'Décisions & actions', exact: true })).toBeVisible();
};
const group = (page: Page) => page.getByRole('region', { name: 'À cocher dans vos notes' });

test('a box written in a note is ticked from « Décisions & actions », put back, and found in the note', async ({ page }) => {
  // Typed and left at once: nothing typed is lost on the way.
  await writeNote(page, 'Courses', ['- [ ] Acheter des **piles**', '- [ ] Réserver la salle', '```', '- [ ] dans le code', '```']);
  await toActions(page);
  const box = group(page).getByRole('checkbox', { name: 'Fait : Acheter des piles', exact: true });
  await expect(box).toBeVisible();
  await expect(group(page).getByRole('checkbox')).toHaveCount(2);

  await box.focus();
  await page.keyboard.press('Space');
  const message = page.getByRole('status').filter({ hasText: 'Case cochée.' });
  await expect(message).toContainText('Acheter des piles');
  await expect(box).toHaveCount(0);
  await expect(group(page).getByRole('checkbox', { name: 'Fait : Réserver la salle', exact: true })).toBeFocused();

  await message.getByRole('button', { name: 'Annuler' }).click();
  await expect(box).not.toBeChecked();

  await box.click();
  await expect(box).toHaveCount(0);
  await group(page).getByRole('link', { name: 'Réserver la salle', exact: true }).click();
  await expect(page).toHaveURL(/#\/notes\/\d+\?find=/);
  await expect(page.locator('[data-memo-body]')).toContainText('Réserver la salle');
  await toActions(page);
  await page.getByLabel('Statut', { exact: true }).selectOption('done');
  await expect(group(page).getByRole('checkbox', { name: 'Fait : Acheter des piles', exact: true })).toBeChecked();
});

for (const [width, height] of [[1200, 780], [860, 560]]) {
  test(`the group of boxes fits a ${width}×${height} window`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await writeNote(page, 'Préparation de la réunion trimestrielle avec toutes les équipes du projet', [
      '- [ ] Relire le plan détaillé avant de l’envoyer à toute l’équipe, avec les annexes et le budget prévisionnel',
      ...Array.from({ length: 24 }, (_, i) => `- [ ] point ${i + 1}`),
    ]);
    await toActions(page);
    await expect(group(page).getByRole('link', { name: 'Voir les 5 autres dans la note' })).toBeVisible();
    expect((await measureLayout(page, 'main')).defects).toEqual([]);
  });
}
