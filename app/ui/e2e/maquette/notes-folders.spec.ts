// Note folders (#1221) against the fake backend (mock.ts): the tree in the sidebar under « Notes »,
// a folder created, a sub-folder, a note moved from the list and from the editor, the list filtered
// by a folder and its sub-folders, a folder renamed by keyboard and deleted with a confirmation.
import { expect, test } from '@playwright/test';

test('create folders, move notes into them, filter the list, rename and delete (#1221)', async ({ page }) => {
  await page.goto('/#/notes');
  const main = page.locator('main');
  const list = main.getByRole('region', { name: 'Liste des notes' });
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();
  const side = page.getByRole('navigation', { name: 'Navigation principale' });
  const tree = side.getByRole('tree', { name: 'Dossiers' });
  await expect(tree.getByRole('treeitem', { name: /^Sans projet/ })).toBeVisible();
  await expect(tree.getByRole('treeitem', { name: /^CYGNE/ })).toBeVisible();

  // A folder at the root of « Sans projet », then a sub-folder in it.
  await tree.getByRole('treeitem', { name: /^Sans projet/ }).click();
  await side.getByRole('button', { name: 'Nouveau dossier', exact: true }).click();
  let dialog = page.getByRole('dialog', { name: 'Nouveau dossier dans « Sans projet »' });
  await dialog.getByRole('textbox').fill('Lectures');
  await dialog.getByRole('button', { name: 'Créer' }).click();
  const lectures = tree.getByRole('treeitem', { name: /^Lectures/ });
  await expect(lectures).toBeFocused();
  await side.getByRole('button', { name: 'Nouveau dossier', exact: true }).click();
  dialog = page.getByRole('dialog', { name: 'Nouveau sous-dossier de « Lectures »' });
  await dialog.getByRole('textbox').fill('Romans');
  await dialog.getByRole('button', { name: 'Créer' }).click();
  const romans = tree.getByRole('treeitem', { name: /^Romans/ });
  await expect(romans).toHaveAttribute('aria-level', '3');

  // A note moved into « Romans » from the list's context menu.
  await list.getByRole('link', { name: /Atelier du jeudi/ }).click({ button: 'right' });
  await page.locator('[data-context-menu]').getByRole('menuitem', { name: 'Déplacer vers…' }).click();
  dialog = page.getByRole('dialog', { name: 'Déplacer la note' });
  await dialog.getByRole('combobox', { name: 'Destination' }).selectOption({ label: '      Romans' });
  await dialog.getByRole('button', { name: 'Déplacer' }).click();
  await expect(romans).toHaveAccessibleName(/1 note/);
  await expect(lectures).toHaveAccessibleName(/1 note/);

  // « Lectures » shows the notes of its sub-folders too.
  await lectures.click();
  await expect(list.locator('[data-notes-folder]')).toHaveText('Lectures');
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();
  await expect(list.getByRole('link', { name: /Idées pour la reprise/ })).toBeHidden();

  // Another note moved from its editor's folder picker: it joins the list shown.
  await list.getByRole('button', { name: 'Ne plus filtrer par dossier' }).click();
  await list.getByRole('link', { name: /Idées pour la reprise/ }).click();
  const editor = main.getByRole('region', { name: 'Détail de la note' });
  await editor.getByRole('combobox', { name: 'Dossier de la note' }).selectOption({ label: 'Lectures' });
  await lectures.click();
  await expect(list.getByRole('link', { name: /Idées pour la reprise/ })).toBeVisible();
  await expect(lectures).toHaveAccessibleName(/2 notes/);

  // Renamed by keyboard (F2), then deleted with a confirmation: its notes go to the trash.
  await lectures.focus();
  await page.keyboard.press('F2');
  dialog = page.getByRole('dialog', { name: 'Renommer le dossier' });
  await dialog.getByRole('textbox').fill('Lectures du soir');
  await dialog.getByRole('button', { name: 'Renommer' }).click();
  const renamed = tree.getByRole('treeitem', { name: /^Lectures du soir/ });
  await expect(renamed).toBeVisible();
  await renamed.focus();
  await page.keyboard.press('Delete');
  dialog = page.getByRole('dialog', { name: 'Supprimer le dossier « Lectures du soir » ?' });
  await expect(dialog).toContainText('ses 2 notes vont dans la corbeille');
  await dialog.getByRole('button', { name: 'Supprimer' }).click();
  await expect(renamed).toBeHidden();
  await expect(page.getByText('Dossier supprimé, 2 notes mises à la corbeille.')).toBeVisible();
  await expect(list.locator('[data-notes-folder]')).toBeHidden();
  await expect(list.locator('[data-notes-trash-count]')).toHaveText('2');
});

test('a note dragged onto a folder of the tree goes into it (#1221)', async ({ page }) => {
  await page.goto('/#/notes');
  const main = page.locator('main');
  const list = main.getByRole('region', { name: 'Liste des notes' });
  const side = page.getByRole('navigation', { name: 'Navigation principale' });
  const tree = side.getByRole('tree', { name: 'Dossiers' });
  await tree.getByRole('treeitem', { name: /^CYGNE/ }).click();
  await side.getByRole('button', { name: 'Nouveau dossier', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Nouveau dossier dans « CYGNE »' });
  await dialog.getByRole('textbox').fill('Suivi');
  await dialog.getByRole('button', { name: 'Créer' }).click();
  const suivi = tree.getByRole('treeitem', { name: /^Suivi/ });
  await expect(suivi).toBeVisible();
  // The list shows CYGNE's notes; one of « Sans projet » is shown again first.
  await tree.getByRole('treeitem', { name: /^Sans projet/ }).click();
  await list.getByRole('link', { name: /Atelier du jeudi/ }).dragTo(suivi);
  await expect(suivi).toHaveAccessibleName(/1 note/);
  await suivi.click();
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();
  // It joined CYGNE with its folder.
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toContainText('CYGNE');
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toContainText('Suivi');
});

test('notes imported into the folder shown, their folders below it, or from a folder’s menu (#1243)', async ({ page }) => {
  await page.goto('/#/notes');
  const main = page.locator('main');
  const side = page.getByRole('navigation', { name: 'Navigation principale' });
  const tree = side.getByRole('tree', { name: 'Dossiers' });
  await tree.getByRole('treeitem', { name: /^CYGNE/ }).click();
  await side.getByRole('button', { name: 'Nouveau dossier', exact: true }).click();
  let dialog = page.getByRole('dialog', { name: 'Nouveau dossier dans « CYGNE »' });
  await dialog.getByRole('textbox').fill('Archives');
  await dialog.getByRole('button', { name: 'Créer' }).click();
  const archives = tree.getByRole('treeitem', { name: /^Archives/ });
  await archives.click();

  // Started from the Notes page while « Archives » is shown: the import goes there.
  await main.getByRole('button', { name: 'Actions sur les notes' }).click();
  await page.getByRole('menuitem', { name: 'Importer des notes…', exact: true }).click();
  dialog = page.getByRole('dialog', { name: 'Importer des notes' });
  await dialog.getByLabel('Chemin du dossier, du fichier (.md, .txt) ou de l’archive (.zip)').fill('/home/demo/Coffre');
  await dialog.getByRole('button', { name: 'Continuer', exact: true }).click();
  const dest = dialog.getByRole('combobox', { name: 'Destination des notes importées' });
  await expect(dest.locator('option:checked')).toHaveText(/^\s*Archives$/);
  await expect(dialog.getByText('Les sous-dossiers de l’import sont recréés dans ce dossier.', { exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: 'Importer 2 notes', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(archives).toHaveAccessibleName(/2 notes/);
  // The import's « Tech » folder is made below « Archives », not at CYGNE's root.
  await archives.focus();
  await page.keyboard.press('ArrowRight');
  const tech = tree.getByRole('treeitem', { name: /^Tech/ });
  await expect(tech).toHaveAttribute('aria-level', '3');
  await expect(tech).toHaveAccessibleName(/1 note/);

  // « Nouvelle note » while CYGNE's root is shown files the note in CYGNE.
  await tree.getByRole('treeitem', { name: /^CYGNE/ }).click();
  await main.getByRole('link', { name: 'Nouvelle note', exact: true }).click();
  await expect(main.getByRole('combobox', { name: 'Projet de la note' }).locator('option:checked')).toHaveText('CYGNE');

  // From the tree's menu: « Importer des notes ici… » on « Sans projet ».
  await tree.getByRole('treeitem', { name: /^Sans projet/ }).click();
  await side.getByRole('button', { name: 'Actions sur « Sans projet »' }).click();
  await page.getByRole('menuitem', { name: 'Importer des notes ici…', exact: true }).click();
  dialog = page.getByRole('dialog', { name: 'Importer des notes' });
  await dialog.getByLabel('Chemin du dossier, du fichier (.md, .txt) ou de l’archive (.zip)').fill('/home/demo/notes.md');
  await dialog.getByRole('button', { name: 'Continuer', exact: true }).click();
  await expect(dest.locator('option:checked')).toHaveText('Sans projet');
});

test('from the home screen, « Déplacer vers… » on a recent note offers the folders, its own one chosen (#1221)', async ({ page }) => {
  await page.goto('/#/today');
  const recent = page.getByRole('navigation', { name: 'Navigation principale' }).getByRole('link', { name: /Idées pour la reprise/ });
  await expect(recent).toBeVisible();
  await page.evaluate(() => {
    const mock = (window as unknown as { __stenoMock: { invokeNow: (cmd: string, args?: Record<string, unknown>) => unknown } }).__stenoMock;
    const { memos } = mock.invokeNow('list_memo_summaries', { filter: { limit: 200 } }) as { memos: { id: number; title: string }[] };
    const folder = mock.invokeNow('create_memo_folder', { name: 'Lectures' }) as { id: number };
    mock.invokeNow('move_memo', { id: memos.find((m) => m.title.startsWith('Idées pour la reprise'))!.id, folderId: folder.id });
  });
  const destination = page.getByRole('dialog', { name: 'Déplacer la note' }).getByRole('combobox', { name: 'Destination' });
  await recent.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Déplacer vers…' }).click();
  await expect(destination.locator('option:checked')).toHaveText(/^\s*Lectures$/);
});
