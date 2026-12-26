// Notes synced with a folder on disk (#1245) against the fake backend (mock.ts, where « CYGNE » is
// linked to the made-up vault `/home/demo/Coffre` and folders under `/home/demo/Depots` are git
// repositories): a project linked from the tree with the git warning, « Sans projet » and a
// confidential project refused, a paused link resumed or trashed, unlinking from the tree and from
// Settings, and an imported folder kept in sync.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Locator, type Page } from '@playwright/test';

type Mock = { setMemoSync(id: number, patch: Record<string, unknown>): void; invokeNow(cmd: string, args: Record<string, unknown>): unknown; memoBody(id: number): string };
const mock = (page: Page) => ({
  setMemoSync: (id: number, patch: Record<string, unknown>) =>
    page.evaluate(([i, p]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.setMemoSync(i as number, p as Record<string, unknown>), [id, patch] as const),
});

async function openNotes(page: Page) {
  await page.goto('/#/notes');
  const side = page.getByRole('navigation', { name: 'Navigation principale' });
  const tree = side.getByRole('tree', { name: 'Dossiers' });
  await expect(tree.getByRole('treeitem', { name: /^CYGNE/ })).toBeVisible();
  return { side, tree, list: page.locator('main').getByRole('region', { name: 'Liste des notes' }) };
}

/** Opens the tree's actions menu on `name`'s row. */
async function rowMenu(page: Page, side: Locator, tree: Locator, name: RegExp, label: string) {
  await tree.getByRole('treeitem', { name }).click();
  await side.getByRole('button', { name: `Actions sur « ${label} »` }).click();
  return page.getByRole('menu');
}

test('links a project from the tree and warns that the folder is in git (#1245)', async ({ page }) => {
  const { side, tree } = await openNotes(page);
  // The made-up vault linked to « CYGNE » shows on its row.
  await expect(tree.getByRole('treeitem', { name: /^CYGNE/ }).locator('[data-sync-badge="ok"]')).toBeVisible();
  await expect(tree.getByRole('treeitem', { name: /^CYGNE/ })).toHaveAccessibleName(/Synchronisé avec \/home\/demo\/Coffre/);

  const menu = await rowMenu(page, side, tree, /^Brindille/, 'Brindille');
  await menu.getByRole('menuitem', { name: 'Synchroniser avec un dossier…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Synchroniser « Brindille » avec un dossier' });
  await dialog.getByRole('textbox', { name: 'Chemin du dossier' }).fill('/home/demo/Depots/Brindille');
  await dialog.getByRole('button', { name: 'Continuer', exact: true }).click();
  await expect(dialog.getByRole('note')).toContainText('Ce dossier est suivi par git : les notes écrites ici peuvent être publiées par vos propres outils');
  await expect(dialog.getByRole('note')).toContainText('Les notes confidentielles n’y sont jamais écrites.');
  await dialog.getByRole('button', { name: 'Synchroniser', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('« Brindille » est synchronisé avec /home/demo/Depots/Brindille.', { exact: true })).toBeVisible();
  const brindille = tree.getByRole('treeitem', { name: /^Brindille/ });
  await expect(brindille.locator('[data-sync-badge]')).toBeVisible();
  // The first pass done (in the background), the row says when.
  await expect(brindille).toHaveAccessibleName(/Synchronisé avec \/home\/demo\/Depots\/Brindille · /);

  // A folder already linked is refused by the core, said in the dialog.
  const menu2 = await rowMenu(page, side, tree, /^Sans projet/, 'Sans projet');
  await menu2.getByRole('menuitem', { name: 'Nouveau dossier…' }).click();
  await page.getByRole('dialog', { name: 'Nouveau dossier dans « Sans projet »' }).getByRole('textbox').fill('Brouillons');
  await page.getByRole('dialog').getByRole('button', { name: 'Créer' }).click();
  const menu3 = await rowMenu(page, side, tree, /^Brouillons/, 'Brouillons');
  await menu3.getByRole('menuitem', { name: 'Synchroniser avec un dossier…' }).click();
  const second = page.getByRole('dialog', { name: 'Synchroniser « Brouillons » avec un dossier' });
  await second.getByRole('textbox', { name: 'Chemin du dossier' }).fill('/home/demo/Coffre');
  await second.getByRole('button', { name: 'Continuer', exact: true }).click();
  await expect(second.getByRole('alert')).toHaveText('Ce dossier est déjà synchronisé.');
});

test('« Sans projet » and a confidential project cannot be linked (#1245)', async ({ page }) => {
  // « Brindille » made confidential.
  await page.goto('/#/projects/2?tab=settings');
  await page.getByRole('checkbox', { name: 'Projet confidentiel' }).check();
  await page.getByRole('dialog').getByRole('button', { name: 'Rendre confidentiel' }).click();
  await expect(page.getByText(/Les réunions du projet sont confidentielles/)).toBeVisible();

  const { side, tree } = await openNotes(page);
  let menu = await rowMenu(page, side, tree, /^Sans projet/, 'Sans projet');
  let item = menu.getByRole('menuitem', { name: 'Synchroniser avec un dossier…' });
  await expect(item).toBeDisabled();
  await expect(item).toHaveAttribute('title', /synchronisez plutôt un de ses dossiers/);
  await page.keyboard.press('Escape');
  menu = await rowMenu(page, side, tree, /^Brindille/, 'Brindille');
  item = menu.getByRole('menuitem', { name: 'Synchroniser avec un dossier…' });
  await expect(item).toBeDisabled();
  await expect(item).toHaveAttribute('title', 'Un projet confidentiel ne peut pas être synchronisé.');
  // The core refuses it too, whatever the interface shows.
  const refused = await page.evaluate(() => {
    try {
      (window as unknown as { __stenoMock: Mock }).__stenoMock.invokeNow('link_memo_folder', { dir: '/home/demo/Depots/Brindille', projectId: 2 });
      return null;
    } catch (e) {
      return String(e);
    }
  });
  expect(refused).toBe('Un projet confidentiel ne peut pas être synchronisé.');
});

test('a link paused after many files disappeared offers to resume or to trash their notes (#1245)', async ({ page }) => {
  const { tree, list } = await openNotes(page);
  await mock(page).setMemoSync(1, { state: 'paused_deletions', pending_deletions: 24 });
  const cygne = tree.getByRole('treeitem', { name: /^CYGNE/ });
  await expect(cygne.locator('[data-sync-badge="warn"]')).toBeVisible();
  await expect(cygne).toHaveAccessibleName(/En pause\s: 24 fichiers ont disparu/);

  // The list of « CYGNE » says it, with both choices.
  await cygne.click();
  const banner = list.locator('[data-memo-sync-banner="paused_deletions"]');
  await expect(banner).toContainText('24 fichiers ont disparu du dossier synchronisé.');
  await expect(banner).toContainText('/home/demo/Coffre');
  await banner.getByRole('button', { name: 'Reprendre', exact: true }).click();
  await expect(banner).toBeHidden();
  await expect(page.getByText('Les fichiers disparus sont réécrits à partir des notes.', { exact: true })).toBeVisible();
  await expect(cygne.locator('[data-sync-badge="ok"]')).toBeVisible();

  // Paused again: trashed from Settings this time.
  await mock(page).setMemoSync(1, { state: 'paused_deletions', pending_deletions: 24 });
  await page.goto('/#/settings?section=notes-sync');
  const card = page.getByRole('region', { name: 'CYGNE' });
  await expect(card).toContainText('En pause : 24 fichiers ont disparu');
  await card.getByRole('button', { name: 'Mettre à la corbeille', exact: true }).click();
  await expect(page.getByText('Les notes des fichiers disparus sont dans la corbeille.', { exact: true })).toBeVisible();
  await expect(card.locator('[data-memo-sync-banner]')).toBeHidden();
  await expect(card.getByText('À jour', { exact: true })).toBeVisible();
});

test('a folder that another computer keeps says which one, and can be kept here instead', async ({ page }) => {
  const { tree, list } = await openNotes(page);
  await mock(page).setMemoSync(1, { state: 'paused_elsewhere', kept_by: 'Ordinateur du bureau' });
  const cygne = tree.getByRole('treeitem', { name: /^CYGNE/ });
  await expect(cygne).toHaveAccessibleName(/Tenu à jour par «\sOrdinateur du bureau\s»\s: \/home\/demo\/Coffre/);
  await expect(cygne.locator('[data-sync-badge="ok"]')).toBeVisible();
  // Nothing is wrong: the list of notes says nothing of it.
  await cygne.click();
  await expect(list.getByRole('link').first()).toBeVisible();
  await expect(list.locator('[data-memo-sync-banner]')).toHaveCount(0);

  await page.goto('/#/settings?section=notes-sync');
  const card = page.getByRole('region', { name: 'CYGNE' });
  await expect(card.getByText('Sur un autre ordinateur', { exact: true })).toBeVisible();
  await expect(card).toContainText('« Ordinateur du bureau » tient déjà ce dossier à jour.');
  await expect(card).toContainText('Vos notes restent synchronisées.');
  await card.getByRole('button', { name: 'Le tenir à jour ici', exact: true }).click();
  await expect(page.getByText('Cet ordinateur tient maintenant ce dossier à jour.', { exact: true })).toBeVisible();
  await expect(card.getByText('À jour', { exact: true })).toBeVisible();

  await mock(page).setMemoSync(1, { state: 'paused_elsewhere', kept_by: 'Ordinateur du bureau' });
  await card.getByRole('button', { name: 'Tenir les deux à jour', exact: true }).click();
  await expect(page.getByText('Chaque ordinateur tient maintenant son dossier à jour.', { exact: true })).toBeVisible();
  await expect(card.locator('[data-memo-sync-banner]')).toBeHidden();
});

test('a folder that no computer keeps any more waits for the user, one of a group not read yet does not', async ({ page }) => {
  const { tree, list } = await openNotes(page);
  await mock(page).setMemoSync(1, { state: 'paused_elsewhere' });
  const cygne = tree.getByRole('treeitem', { name: /^CYGNE/ });
  await expect(cygne.locator('[data-sync-badge="warn"]')).toBeVisible();
  await cygne.click();
  const banner = list.locator('[data-memo-sync-banner="paused_elsewhere"]');
  await expect(banner).toContainText('Plus aucun ordinateur ne tient ce dossier à jour. Vos notes n’y sont plus écrites.');
  await banner.getByRole('button', { name: 'Le tenir à jour ici', exact: true }).click();
  await expect(banner).toBeHidden();
  await expect(cygne.locator('[data-sync-badge="ok"]')).toBeVisible();

  // Until its devices are in step: nothing to do, and the reason in Settings.
  await mock(page).setMemoSync(1, { waiting: true });
  await expect(cygne).toHaveAccessibleName(/En attente\s: vos appareils se synchronisent pour la première fois\./);
  await expect(list.locator('[data-memo-sync-banner]')).toHaveCount(0);
  await page.goto('/#/settings?section=notes-sync');
  const card = page.getByRole('region', { name: 'CYGNE' });
  await expect(card.locator('[data-memo-sync-banner="waiting"]')).toHaveText('En attente : vos appareils se synchronisent pour la première fois.');
  await expect(card.getByText('En pause', { exact: true })).toBeVisible();
});

test('unlinking from the tree keeps the notes (#1245)', async ({ page }) => {
  const { side, tree } = await openNotes(page);
  const cygne = tree.getByRole('treeitem', { name: /^CYGNE/ });
  // The counts and the link are read apart: both are there before the name is kept.
  await expect(cygne).toHaveAccessibleName(/^CYGNE, [1-9]\d* notes?, Synchronisé/);
  const before = await cygne.getAttribute('aria-label');
  const menu = await rowMenu(page, side, tree, /^CYGNE/, 'CYGNE');
  await menu.getByRole('menuitem', { name: 'Délier le dossier…' }).click();
  const confirm = page.getByRole('dialog', { name: 'Délier « /home/demo/Coffre » ?' });
  await expect(confirm).toContainText('Les notes restent dans Khairan et les fichiers restent dans le dossier.');
  await confirm.getByRole('button', { name: 'Délier', exact: true }).click();
  await expect(page.getByText('Dossier délié.', { exact: true })).toBeVisible();
  await expect(cygne.locator('[data-sync-badge]')).toHaveCount(0);
  // Same notes count as before.
  await expect(cygne).toHaveAccessibleName(before!.split(', Synchronisé')[0]);
  const again = await rowMenu(page, side, tree, /^CYGNE/, 'CYGNE');
  await expect(again.getByRole('menuitem', { name: 'Synchroniser avec un dossier…' })).toBeEnabled();
});

test('Settings lists the synced folders and unlinks one (#1245)', async ({ page }) => {
  await page.goto('/#/settings?section=notes-sync');
  await expect(page.getByRole('heading', { name: 'Synchronisation', level: 1 })).toBeVisible();
  const card = page.getByRole('region', { name: 'Par un dossier ou un dépôt git' }).getByRole('region', { name: 'CYGNE' });
  await expect(card).toContainText('/home/demo/Coffre');
  await expect(card).toContainText('4 fichiers');
  await expect(card).toContainText('Dans un dépôt git : son historique peut garder ce que Khairan retire du dossier.');
  await card.getByRole('button', { name: 'Délier /home/demo/Coffre', exact: true }).click();
  await page.getByRole('dialog', { name: 'Délier « /home/demo/Coffre » ?' }).getByRole('button', { name: 'Délier', exact: true }).click();
  await expect(card).toBeHidden();
  await expect(page.getByText('Aucun dossier synchronisé. « Synchroniser avec un dossier… », dans l’arbre des notes, fait la même chose que « Choisir… ».', { exact: true })).toBeVisible();
});

test('a folder imported and kept in sync becomes a linked note folder (#1245)', async ({ page }) => {
  const { tree } = await openNotes(page);
  await page.locator('main').getByRole('button', { name: 'Importer des notes…', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Importer des notes' });
  await dialog.getByRole('textbox').fill('/home/demo/Depots/Carnet');
  await dialog.getByRole('button', { name: 'Continuer', exact: true }).click();
  const keep = dialog.getByRole('checkbox', { name: /^Garder synchronisé avec ce dossier/ });
  await keep.check();
  await expect(dialog.getByRole('checkbox', { name: /^Confidentielles/ })).toBeDisabled();
  await expect(dialog).toContainText('Un dossier « Carnet » est créé dans la destination.');
  await dialog.getByRole('button', { name: 'Importer et synchroniser', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('« Carnet » est synchronisé avec ce dossier : ses notes arrivent au fil de la lecture.', { exact: true })).toBeVisible();
  const carnet = tree.getByRole('treeitem', { name: /^Carnet/ });
  await expect(carnet).toHaveAttribute('aria-level', '2');
  await expect(carnet.locator('[data-sync-badge]')).toBeVisible();
  await expect(page.locator('main [data-notes-folder]')).toHaveText('Carnet');
});

test('many notes citing a renamed note wait for « Mettre à jour » or « Laisser » (#1279)', async ({ page }) => {
  const { tree, list } = await openNotes(page);
  await mock(page).setMemoSync(1, { pending_wikilinks: { notes: 34, renamed: 1, title: 'Budget 2027' } });
  const cygne = tree.getByRole('treeitem', { name: /^CYGNE/ });
  await expect(cygne).toHaveAccessibleName(/34 notes citent un ancien nom/);
  await cygne.click();
  const banner = list.locator('[data-memo-sync-banner="wikilinks"]');
  await expect(banner).toContainText('« Budget 2027 » a été renommée.');
  await expect(banner).toContainText('34 notes citent encore un ancien nom.');
  const r = await new AxeBuilder({ page }).include('[data-memo-sync-banner]').withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  expect(r.violations, JSON.stringify(r.violations, null, 2)).toEqual([]);
  await banner.getByRole('button', { name: 'Mettre à jour', exact: true }).click();
  await expect(page.getByText('Liens mis à jour.', { exact: true })).toBeVisible();
  await expect(banner).toBeHidden();

  // From Settings, left as they are.
  await mock(page).setMemoSync(1, { pending_wikilinks: { notes: 12, renamed: 3, title: 'Budget 2027' } });
  await page.goto('/#/settings?section=notes-sync');
  const card = page.getByRole('region', { name: 'CYGNE' });
  await expect(card).toContainText('3 notes ont été renommées.');
  await card.getByRole('button', { name: 'Laisser', exact: true }).click();
  await expect(page.getByText('Liens laissés tels quels.', { exact: true })).toBeVisible();
  await expect(card.locator('[data-memo-sync-banner]')).toBeHidden();
});

for (const scheme of ['light', 'dark'] as const) {
  test(`a paused link and its banners pass axe in the ${scheme} theme (#1245)`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    const { tree, list } = await openNotes(page);
    await mock(page).setMemoSync(1, {
      state: 'paused_deletions', pending_deletions: 24, file_errors: [{ path: 'Plans/Budget.md', error: 'Fichier trop gros.' }],
    });
    await tree.getByRole('treeitem', { name: /^CYGNE/ }).click();
    await expect(list.locator('[data-memo-sync-banner]')).toBeVisible();
    await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
    const tags = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];
    let r = await new AxeBuilder({ page }).include('[data-memo-sync-banner]').withTags(tags).analyze();
    expect(r.violations, JSON.stringify(r.violations, null, 2)).toEqual([]);
    await page.goto('/#/settings?section=notes-sync');
    await mock(page).setMemoSync(1, { state: 'paused_deletions', pending_deletions: 24, file_errors: [{ path: 'Plans/Budget.md', error: 'Fichier trop gros.' }] });
    await expect(page.locator('[data-memo-sync-link] [data-memo-sync-banner]')).toBeVisible();
    await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
    r = await new AxeBuilder({ page }).include('[data-memo-sync-link]').withTags(tags).analyze();
    expect(r.violations, JSON.stringify(r.violations, null, 2)).toEqual([]);
    await mock(page).setMemoSync(1, { state: 'paused_elsewhere', kept_by: 'Ordinateur du bureau', pending_deletions: 0, file_errors: [] });
    await expect(page.locator('[data-memo-sync-banner="kept_elsewhere"]')).toBeVisible();
    r = await new AxeBuilder({ page }).include('[data-memo-sync-link]').withTags(tags).analyze();
    expect(r.violations, JSON.stringify(r.violations, null, 2)).toEqual([]);
  });
}

test('the [[ menu of a synced note writes [[Name]] for a note of the same folder (#1279)', async ({ page }) => {
  await openNotes(page);
  const create = (title: string, projectId?: number) =>
    page.evaluate(
      ([t, p]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.invokeNow('create_memo', { title: t, body: 'Texte.', projectId: p }) as { id: number },
      [title, projectId] as const,
    );
  await create('Recette du lot 3', 1);
  await create('Recette de famille');
  const journal = await create('Journal de mars', 1);
  await page.goto(`/#/notes/${journal.id}`);
  const editor = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await editor.click();
  await page.keyboard.press('ControlOrMeta+End');
  const pick = async (query: string, title: string) => {
    await page.keyboard.type(` [[${query}`);
    const option = page.getByRole('option', { name: new RegExp(title) });
    await expect(option).toBeVisible();
    await option.click();
    await expect(editor.getByRole('link', { name: `Note : ${title}` })).toBeVisible();
  };
  await pick('Recette du', 'Recette du lot 3');
  await pick('Recette de fam', 'Recette de famille');
  await expect
    .poll(() => page.evaluate((i) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(i), journal.id))
    .toMatch(/^Texte\. \[\[Recette du lot 3\]\] \[Recette de famille\]\(steno:note\/\d+\)$/);
});

test('a wikilink of a synced note opens the note it names, which lists it (#1276)', async ({ page }) => {
  await openNotes(page);
  const create = (title: string, body: string) =>
    page.evaluate(
      ([t, b]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.invokeNow('create_memo', { title: t, body: b, projectId: 1 }) as { id: number },
      [title, body],
    );
  const target = await create('Recette du lot 3', 'Trois tests à refaire.');
  const text = 'Relire [[Recette du lot 3|la recette]] avant [[Une note absente]].';
  const journal = await create('Journal de mars', text);

  await page.goto(`/#/notes/${journal.id}`);
  const editor = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  const chip = editor.getByRole('link', { name: 'Note : la recette' });
  await expect(chip).toBeVisible();
  await expect(editor.getByRole('link')).toHaveCount(1);
  await expect(editor).toContainText('avant [[Une note absente]].');
  const { violations } = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  expect(violations.map((v) => v.id)).toEqual([]);

  await chip.click();
  await expect(page).toHaveURL(new RegExp(`#/notes/${target.id}$`));
  const citing = page.locator('[data-backlinks="note"]').getByRole('link', { name: /Journal de mars/ });
  await expect(citing).toContainText('Relire la recette avant');
  await citing.click();
  await expect(page).toHaveURL(new RegExp(`#/notes/${journal.id}$`));
});
