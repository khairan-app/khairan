// Many transcripts at once (a folder, or a Granola export), against the fake backend (mock.ts):
// outside the app the batch window explains how to export from Granola and asks for the path, lists
// what it found with checkboxes, imports the chosen items, and knows them when opened again.
import { expect, test } from '@playwright/test';

async function openPath(page: import('@playwright/test').Page, path: string) {
  await page.getByRole('button', { name: 'Importer', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Un dossier de transcriptions ou un export Granola…', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Importer des transcriptions' });
  await expect(dialog.getByText(/Generate CSV/)).toBeVisible();
  await dialog.getByRole('textbox', { name: 'Chemin du dossier ou de l’export (.csv)' }).fill(path);
  await dialog.getByRole('button', { name: 'Continuer', exact: true }).click();
  return dialog;
}

test('importer des transcriptions depuis un export Granola', async ({ page }) => {
  await page.goto('/#/meetings');
  let dialog = await openPath(page, '/home/demo/photo.png');
  await expect(page.getByText('Ni un dossier ni un export Granola (.csv).', { exact: true })).toBeVisible();
  await dialog.getByRole('textbox', { name: 'Chemin du dossier ou de l’export (.csv)' }).fill('/home/demo/granola-export.csv');
  await dialog.getByRole('button', { name: 'Continuer', exact: true }).click();
  await expect(dialog.getByText('Export Granola · 3 éléments · 1 non importable ou déjà présent', { exact: true })).toBeVisible();
  const items = dialog.getByRole('list', { name: 'Éléments à importer' });
  await expect(items.getByText('Ni transcription ni notes dans cette note.', { exact: true })).toBeVisible();
  await expect(items.getByRole('checkbox')).toHaveCount(3);
  await expect(items.getByRole('checkbox').nth(2)).toBeDisabled();
  // Only the first one.
  await items.getByRole('checkbox').nth(1).uncheck();
  await dialog.getByRole('button', { name: 'Importer 1 réunion', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('1 réunion importée.', { exact: true })).toBeVisible();
  await page.getByText('Point Cygne', { exact: true }).first().click();
  await expect(page.getByText(/Importée de Granola \(granola-export\.csv\) le/)).toBeVisible();

  // Opened again: the one imported is known, the other is still offered.
  await page.goto('/#/meetings');
  dialog = await openPath(page, '/home/demo/granola-export.csv');
  await expect(dialog.getByText('Export Granola · 3 éléments · 2 non importables ou déjà présents', { exact: true })).toBeVisible();
  await expect(dialog.getByText('Déjà importée', { exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Importer 1 réunion', exact: true })).toBeEnabled();
});
