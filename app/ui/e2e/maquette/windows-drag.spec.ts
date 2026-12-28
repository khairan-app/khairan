// Dragging on Windows. The app's window takes the system's drops there, for the paths of the files dropped on it, and
// refuses what is not a file: the page hears « dragstart », then nothing until « dragend ». Chromium runs the tests,
// where the page hears it all: what would not reach it on Windows is kept from it here.
import { expect, test, type Page } from '@playwright/test';

async function openNotes(page: Page) {
  await page.addInitScript(() => {
    for (const type of ['dragenter', 'dragover', 'dragleave', 'drop']) {
      window.addEventListener(type, (e) => { if (e.isTrusted) e.stopImmediatePropagation(); }, true);
    }
  });
  await page.goto('/?platform=windows#/notes');
  const main = page.locator('main');
  const side = page.getByRole('navigation', { name: 'Navigation principale' });
  const tree = side.getByRole('tree', { name: 'Dossiers' });
  const folder = async (parent: RegExp, name: string) => {
    await tree.getByRole('treeitem', { name: parent }).click();
    await side.getByRole('button', { name: 'Nouveau dossier', exact: true }).click();
    const dialog = page.getByRole('dialog', { name: /^Nouveau (sous-)?dossier/ });
    await dialog.getByRole('textbox').fill(name);
    await dialog.getByRole('button', { name: 'Créer' }).click();
    const item = tree.getByRole('treeitem', { name: new RegExp(`^${name}`) });
    await expect(item).toBeVisible();
    return item;
  };
  return { list: main.getByRole('region', { name: 'Liste des notes' }), tree, folder };
}

test('Windows: a note dragged onto a folder goes into it', async ({ page }) => {
  const { list, tree, folder } = await openNotes(page);
  const suivi = await folder(/^CYGNE/, 'Suivi');
  await tree.getByRole('treeitem', { name: /^Sans projet/ }).click();
  await list.getByRole('link', { name: /Atelier du jeudi/ }).dragTo(suivi);
  await expect(suivi).toHaveAccessibleName(/1 note/);
  await suivi.click();
  await expect(list.getByRole('link', { name: /Atelier du jeudi/ })).toContainText('Suivi');
});

test('Windows: a folder dragged onto another goes into it, never into itself', async ({ page }) => {
  const { tree, folder } = await openNotes(page);
  const lectures = await folder(/^Sans projet/, 'Lectures');
  const romans = await folder(/^Lectures/, 'Romans');
  const suivi = await folder(/^CYGNE/, 'Suivi');
  await expect(romans).toHaveAttribute('aria-level', '3');

  // Into its own sub-folder: refused, nothing moves.
  await lectures.dragTo(romans);
  await expect(romans).toHaveAttribute('aria-level', '3');
  await expect(lectures).toHaveAttribute('aria-level', '2');

  await lectures.dragTo(suivi);
  await expect(lectures).toHaveAttribute('aria-level', '3');
  await expect(tree.getByRole('treeitem', { name: /^Romans/ })).toHaveAttribute('aria-level', '4');
});

test('Windows: the folder under the pointer is shown, and Escape gives the drag up', async ({ page }) => {
  const { list, tree, folder } = await openNotes(page);
  const suivi = await folder(/^CYGNE/, 'Suivi');
  await tree.getByRole('treeitem', { name: /^Sans projet/ }).click();
  const note = list.getByRole('link', { name: /Atelier du jeudi/ });
  const url = page.url();
  await note.hover();
  await page.mouse.down();
  await suivi.hover();
  await suivi.hover({ position: { x: 20, y: 8 } });
  await expect(suivi).toHaveClass(/\bdrop\b/);
  // The name of what is held follows the pointer.
  await expect(page.locator('[data-page-drag="taken"]')).toHaveText(/^Atelier du jeudi/);

  await page.keyboard.press('Escape');
  await expect(suivi).not.toHaveClass(/\bdrop\b/);
  await expect(page.locator('[data-page-drag]')).toHaveCount(0);
  await page.mouse.up();
  await expect(suivi).toHaveAccessibleName(/0 note/);

  // Let go on the row it was taken from: neither moved nor opened.
  await note.hover();
  await page.mouse.down();
  await suivi.hover();
  await note.hover();
  await page.mouse.up();
  await expect(page.locator('[data-page-drag]')).toHaveCount(0);
  expect(page.url()).toBe(url);
  // And a click opens it, as before.
  await note.click();
  await expect(page).toHaveURL(/#\/notes\/\d+/);
});
