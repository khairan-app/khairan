// Notes outside meetings (issue #1081), by keyboard only, against the fake backend (mock.ts):
// write a note, tag it, file it in a project, find it with Search, open it from the hit, delete it.
import { expect, test } from '@playwright/test';

test('write, tag, find and delete a note, by keyboard only', async ({ page }) => {
  await page.goto('/#/notes');
  const main = page.locator('main');
  await expect(main.getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const list = main.getByRole('region', { name: 'Liste des notes' });
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();

  // « Nouvelle note » is a link: Enter opens the empty editor.
  await list.getByRole('link', { name: 'Nouvelle note', exact: true }).focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/notes\/new/);
  const editor = main.getByRole('region', { name: 'Détail de la note' });
  const title = editor.getByRole('textbox', { name: 'Titre de la note' });
  // A new note focuses its body once mounted: wait for it, or it could take the focus back from the title.
  await expect(editor.getByRole('textbox', { name: 'Texte de la note' })).toBeFocused();
  await title.focus();
  await page.keyboard.type('Plan de la rétro');
  // The note is created on the first input: the route becomes /notes/<id>.
  await expect(page).toHaveURL(/#\/notes\/\d+/);
  const body = editor.getByRole('textbox', { name: 'Texte de la note' });
  await body.click(); // the body is a CodeMirror editor, not a textarea
  await page.keyboard.type('Revoir les indicateurs de la rétrospective de février.');
  await expect(body).toHaveText('Revoir les indicateurs de la rétrospective de février.');
  await expect(list.getByRole('link', { name: /Plan de la rétro/ })).toBeVisible();

  // Tag « idée ».
  const tags = editor.getByRole('combobox', { name: 'Étiquettes de la note : ajouter' });
  await tags.focus();
  await page.keyboard.type('idée');
  await page.keyboard.press('Enter');
  await expect(editor.getByRole('group', { name: 'Étiquettes de la note' })).toContainText('idée');

  // Project CYGNE: a focused closed <select> changes with the keyboard.
  const project = editor.getByRole('combobox', { name: 'Projet de la note' });
  await project.focus();
  await page.keyboard.type('CY'); // type-ahead on the closed select
  await expect(project.locator('option:checked')).toHaveText('CYGNE');
  await expect(list.getByRole('link', { name: /Plan de la rétro/ })).toContainText('CYGNE');
  await expect(list.getByRole('link', { name: /Plan de la rétro/ })).toContainText('idée');

  // Leaving the editor flushes the autosave, so the body is saved before Search looks for it.
  // Search finds it by its text, and the hit opens the note.
  await page.goto('/#/search');
  await page.getByRole('searchbox', { name: 'Rechercher dans toutes les réunions' }).focus();
  await page.keyboard.type('rétrospective de février');
  await page.keyboard.press('Enter');
  const hit = page.locator('a.hit', { hasText: 'Plan de la rétro' });
  await expect(hit).toBeVisible();
  await expect(hit.locator('.kind')).toHaveText('Note');
  await hit.focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/notes\/\d+/);
  const editor2 = page.locator('main').getByRole('region', { name: 'Détail de la note' });
  await expect(editor2.getByRole('textbox', { name: 'Titre de la note' })).toHaveValue('Plan de la rétro');

  // Menu « ⋯ »: export is offered; then delete with confirmation.
  await editor2.getByRole('button', { name: 'Actions sur la note' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menuitem', { name: 'Exporter en Markdown' })).toBeVisible();
  await page.keyboard.press('End');
  await expect(page.getByRole('menuitem', { name: 'Supprimer' })).toBeFocused();
  await page.keyboard.press('Enter');
  const confirm = page.getByRole('dialog', { name: 'Supprimer cette note ?' });
  await confirm.getByRole('button', { name: 'Supprimer', exact: true }).focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/notes$/);
  await expect(page.locator('main').getByRole('link', { name: /Plan de la rétro/ })).toHaveCount(0);
  await expect(page.locator('main').getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();
});

test('the project filter keeps one project’s notes, or those filed in none', async ({ page }) => {
  await page.goto('/#/notes');
  const main = page.locator('main');
  const list = main.getByRole('region', { name: 'Liste des notes' });
  const filed = list.getByRole('link', { name: /Pistes pour la réservation de salles/ });
  const loose = list.getByRole('link', { name: /Atelier du jeudi/ });
  await expect(filed).toBeVisible();
  await expect(loose).toBeVisible();
  const filter = main.getByRole('combobox', { name: 'Projet', exact: true });
  await filter.selectOption({ label: 'CYGNE' });
  await expect(loose).toHaveCount(0);
  await expect(filed).toBeVisible();
  await filter.selectOption({ label: 'Sans projet' });
  await expect(filed).toHaveCount(0);
  await expect(loose).toBeVisible();
  await filter.selectOption({ label: 'Projets' });
  await expect(filed).toBeVisible();
  await expect(loose).toBeVisible();
});

test('each filter of the notes shows its name in full, and hovering one gives what it is set to', async ({ page }) => {
  await page.goto('/#/notes');
  const list = page.locator('main').getByRole('region', { name: 'Liste des notes' });
  const project = list.getByRole('combobox', { name: 'Projet', exact: true });
  const tag = list.getByRole('combobox', { name: 'Étiquette', exact: true });
  await expect(project).toBeVisible();
  await expect(tag).toBeVisible();
  // `scrollWidth` says nothing of a select's text: it is measured with the select's own font.
  const cut = () =>
    list.locator('.filters select').evaluateAll((els) =>
      (els as HTMLSelectElement[]).flatMap((el) => {
        const style = getComputedStyle(el);
        const pen = document.createElement('canvas').getContext('2d')!;
        pen.font = style.font;
        const text = el.selectedOptions[0].textContent!.trim();
        const room = el.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
        return pen.measureText(text).width > room ? [`${text}: ${pen.measureText(text).width} in ${room}`] : [];
      }),
    );
  expect(await cut()).toEqual([]);

  await expect(project).toHaveAttribute('title', 'Tous les projets');
  await expect(tag).toHaveAttribute('title', 'Toutes les étiquettes');
  await project.selectOption({ label: 'CYGNE' });
  await expect(project).toHaveAttribute('title', 'CYGNE');
  await project.selectOption({ label: 'Sans projet' });
  await expect(project).toHaveAttribute('title', 'Sans projet');
  await project.selectOption({ label: 'Projets' });
  await tag.selectOption('idée');
  await expect(tag).toHaveAttribute('title', 'idée');
  expect(await cut()).toEqual([]);
});

test('a confidential note never shows its text in the notes lists, only its title or « Note confidentielle »', async ({ page }) => {
  await page.goto('/#/notes');
  const main = page.locator('main');
  const list = main.getByRole('region', { name: 'Liste des notes' });
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();
  const id = await page.evaluate(() =>
    (window as unknown as { __stenoMock: { createMemo(t: string, b: string): number } }).__stenoMock.createMemo('', 'Budget secret du trimestre\nMontant à confirmer.'),
  );
  await page.goto(`/#/notes/${id}`);
  const editor = main.getByRole('region', { name: 'Détail de la note' });
  await expect(editor.getByRole('textbox', { name: 'Texte de la note' })).toContainText('Budget secret du trimestre');
  await expect(list.getByRole('link', { name: /Budget secret du trimestre/ })).toBeVisible();
  // Filed in CYGNE, then made confidential.
  await editor.getByRole('combobox', { name: 'Projet de la note' }).selectOption({ label: 'CYGNE' });
  await editor.getByRole('switch', { name: 'Confidentielle' }).click();
  await expect(editor.getByRole('switch', { name: 'Confidentielle' })).toBeChecked();
  await expect(list.getByRole('link', { name: /Note confidentielle/ })).toBeVisible();
  await expect(list).not.toContainText('Budget secret');
  // A titled confidential note: its title, never its first line.
  await expect(list.getByRole('link', { name: /Préparer mon point individuel/ })).toBeVisible();
  await expect(list).not.toContainText('Sujets à aborder');

  // The project's « Notes » tab, and the sidebar's « Récents », say the same.
  await page.goto('/#/projects/1?tab=notes');
  const notes = main.getByRole('link', { name: /Note confidentielle/ });
  await expect(notes).toBeVisible();
  await expect(main).not.toContainText('Budget secret');
  await expect(page.getByRole('list', { name: 'Récents' })).not.toContainText('Budget secret');
});

test('pin, sort (persisted), and duplicate notes from the list and editor (#1171)', async ({ page }) => {
  await page.goto('/#/notes');
  const main = page.locator('main');
  const list = main.getByRole('region', { name: 'Liste des notes' });
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();

  // Create two titled notes so alphabetical sort order is deterministic.
  const ids = await page.evaluate(() => {
    const mock = (window as unknown as { __stenoMock: { createMemo(t: string, b: string): number } }).__stenoMock;
    return {
      z: mock.createMemo('Zénith', 'Note Z'),
      a: mock.createMemo('Albatros', 'Note A'),
    };
  });

  // Sort by Title and verify persistence across reload (mock store resets on reload, localStorage keeps sort).
  const sortSel = list.locator('[data-notes-sort]');
  await sortSel.selectOption('title');
  await expect(list.locator('a.mitem').first()).toContainText('Albatros');
  await page.reload();
  await expect(list.locator('[data-notes-sort]')).toHaveValue('title');

  // Pin « Atelier du jeudi » via right-click context menu: appears under « Épinglées » at the top.
  await list.getByRole('link', { name: /Atelier du jeudi/ }).click({ button: 'right' });
  await page.locator('[data-context-menu]').getByRole('menuitem', { name: 'Épingler' }).click();
  await expect(list.locator('[data-notes-pinned-heading]')).toBeVisible();
  const pinnedRow = list.locator('[data-pinned-note]').first();
  await expect(pinnedRow).toContainText('Atelier du jeudi');

  // Open the pinned note and duplicate it via `⋯` menu: opens « Atelier du jeudi (copie) » (unpinned).
  await pinnedRow.click();
  const editor = main.getByRole('region', { name: 'Détail de la note' });
  await editor.getByRole('button', { name: 'Actions sur la note' }).click();
  await page.getByRole('menuitem', { name: 'Dupliquer' }).click();
  await expect(editor.getByLabel('Titre de la note')).toHaveValue('Atelier du jeudi (copie)');
});

test('delete moves a note to the 30-day trash with Undo, Restore and Empty trash (#1169)', async ({ page }) => {
  // Registered before the app's own listener: once asked, holds one `hashchange` back (see below).
  await page.addInitScript(() => {
    addEventListener('hashchange', (e) => {
      const w = window as unknown as { holdHashchange?: boolean };
      if (!w.holdHashchange) return;
      w.holdHashchange = false;
      e.stopImmediatePropagation();
      setTimeout(() => dispatchEvent(new HashChangeEvent('hashchange')), 1500);
    });
  });
  await page.goto('/#/notes');
  const main = page.locator('main');
  const list = main.getByRole('region', { name: 'Liste des notes' });
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();

  // Delete via right-click context menu: moves to Trash and shows toast with « Annuler ».
  await list.getByRole('link', { name: /Atelier du jeudi/ }).click({ button: 'right' });
  await page.locator('[data-context-menu]').getByRole('menuitem', { name: 'Supprimer' }).click();
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeHidden();
  await expect(list.locator('[data-notes-trash-count]')).toHaveText('1');
  await expect(page.getByText('Note déplacée dans la corbeille.')).toBeVisible();

  // Undo restores the note right away.
  await page.getByRole('button', { name: 'Annuler', exact: true }).click();
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();
  await expect(list.locator('[data-notes-trash-count]')).toBeHidden();

  // Delete again and inspect the « Corbeille » view.
  await list.getByRole('link', { name: /Atelier du jeudi/ }).click({ button: 'right' });
  await page.locator('[data-context-menu]').getByRole('menuitem', { name: 'Supprimer' }).click();
  await list.locator('[data-notes-trash-link]').click();
  const trash = main.locator('[data-memo-trash]');
  await expect(trash).toBeVisible();
  await expect(trash).toContainText('Atelier du jeudi');
  await expect(trash).toContainText('Suppression définitive le');

  // Restore from Trash.
  await trash.getByRole('button', { name: 'Restaurer' }).click();
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();

  // Delete the note, open again by the restore, and click « Corbeille » while the deletion is being
  // answered (#1342): on a busy machine the answer can be handled between the click and the
  // `hashchange` that tells the page its new address, and must not send it back to the list. That
  // order is forced here: the answer is slowed, and the `hashchange` held back until after it.
  await expect(page).toHaveURL(/#\/notes\/\d+$/);
  await page.evaluate(() => {
    const w = window as unknown as { __stenoMock: { slow(c: string, ms: number): void }; holdHashchange?: boolean };
    w.__stenoMock.slow('delete_memo', 500);
    w.holdHashchange = true;
  });
  await list.getByRole('link', { name: /Atelier du jeudi/ }).click({ button: 'right' });
  await page.locator('[data-context-menu]').getByRole('menuitem', { name: 'Supprimer' }).click();
  await list.locator('[data-notes-trash-link]').click();
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toBeHidden();
  await expect(trash).toContainText('Atelier du jeudi');
  await expect(page).toHaveURL(/#\/notes\/trash$/);

  // Empty the trash.
  await trash.locator('[data-empty-trash]').click();
  const confirm = page.getByRole('dialog', { name: 'Vider la corbeille ?' });
  await confirm.getByRole('button', { name: 'Vider la corbeille' }).click();
  await expect(trash).toContainText('La corbeille est vide');
  await expect(list.locator('[data-notes-trash-count]')).toBeHidden();
});
