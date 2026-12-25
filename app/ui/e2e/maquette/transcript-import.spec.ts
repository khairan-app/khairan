// A transcript made by another tool imported as a meeting, against the fake backend (mock.ts):
// outside the app the window asks for the file's path, shows what the file holds, then its title,
// date, project and confidentiality. A Markdown file already imported offers to open its meeting.
import { expect, test } from '@playwright/test';

async function openPath(page: import('@playwright/test').Page, path: string) {
  await page.getByRole('region', { name: 'Liste des réunions' }).getByRole('button', { name: 'Importer', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Une transcription (VTT, SRT, texte, Markdown)…', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Importer une transcription' });
  await dialog.getByRole('textbox', { name: 'Chemin du fichier de transcription' }).fill(path);
  await dialog.getByRole('button', { name: 'Continuer', exact: true }).click();
  return dialog;
}

test('importer une transcription comme réunion', async ({ page }) => {
  await page.goto('/#/meetings');
  let dialog = await openPath(page, '/home/demo/Atelier_Hublot.m4a');
  await expect(page.getByText('Format de transcription non pris en charge (vtt, srt, txt ou md).', { exact: true })).toBeVisible();
  await dialog.getByRole('textbox', { name: 'Chemin du fichier de transcription' }).fill('/home/demo/atelier-hublot.vtt');
  await dialog.getByRole('button', { name: 'Continuer', exact: true }).click();
  await expect(dialog.getByText('WebVTT · 4 phrases · 3 intervenants · horodatée', { exact: true })).toBeVisible();
  await expect(dialog.getByText('Inès Moreau, Sacha Lefèvre, Lou Martin', { exact: true })).toBeVisible();
  const title = dialog.getByRole('textbox', { name: 'Titre de la réunion importée' });
  await expect(title).toHaveValue('atelier-hublot');
  await title.fill('Atelier Hublot lot deux');
  await dialog.getByRole('checkbox', { name: /Confidentielle/ }).check();
  await dialog.getByRole('button', { name: 'Importer', exact: true }).click();

  await expect(page).toHaveURL(/#\/meetings\/.*-txt-/);
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Transcription importée.', { exact: true })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Atelier Hublot lot deux' }).first()).toBeVisible();
  await expect(page.getByText(/Importée du fichier atelier-hublot\.vtt le/)).toBeVisible();
  await page.getByRole('region', { name: 'Détail de la réunion' }).getByRole('button', { name: 'Transcription', exact: true }).click();
  await expect(page.locator('#transcript-panel')).toBeVisible();
  await expect(page.getByText('La maquette est prête, il manque encore la recette.', { exact: true })).toBeVisible();

  // A Markdown file with an id, imported twice: the second time opens the meeting already there.
  await page.goto('/#/meetings');
  dialog = await openPath(page, '/home/demo/point-cygne.md');
  await expect(dialog.getByText('Markdown · 4 phrases · 3 intervenants · notes · sans horaires', { exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: 'Importer', exact: true }).click();
  await expect(page.getByText('Transcription importée.', { exact: true })).toBeVisible();
  await page.goto('/#/meetings');
  dialog = await openPath(page, '/home/demo/point-cygne.md');
  await expect(dialog.getByText('Cette transcription a déjà été importée : la réunion existe.', { exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Importer', exact: true })).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Ouvrir la réunion', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('heading', { name: 'point-cygne' }).first()).toBeVisible();
});
