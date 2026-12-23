// The history of a note (#1168) from its `⋯` menu, against the fake backend: a passage deleted by
// mistake comes back, and the restoration can be undone the same way.
import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';

type Mock = { createMemo(title: string, body: string): number; memoBody(id: number): string };

test('a passage deleted by mistake comes back from the history', async ({ page }) => {
  await page.goto('/#/notes');
  // The fake backend is loaded with the app: a row of the list says it has answered.
  await expect(page.getByRole('region', { name: 'Liste des notes' }).getByRole('link', { name: /Atelier du jeudi/ })).toBeVisible();
  const passage = Array.from({ length: 12 }, (_, i) => `- Lanterne ${i + 1} : à vérifier avant la nuit`).join('\n');
  const text = `Tour du quai\n\n${passage}\n\nFin de ronde`;
  const id = await page.evaluate((body) => (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo('Ronde', body), text);
  const saved = () => page.evaluate((n) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(n), id);
  await page.goto(`/#/notes/${id}`);
  const editor = page.locator('main').getByRole('region', { name: 'Détail de la note' });
  const history = editor.locator('[data-memo-history]');
  const openHistory = async () => {
    await editor.getByRole('button', { name: 'Actions sur la note' }).click();
    await page.getByRole('menuitem', { name: 'Historique', exact: true }).click();
  };

  await openHistory();
  await expect(history.locator('[data-memo-history-empty]')).toBeVisible();

  await editor.getByRole('textbox', { name: 'Texte de la note' }).click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type('Tour du quai');
  await expect.poll(saved).toBe('Tour du quai');

  // The panel follows the save.
  await history.getByRole('list', { name: 'Versions de la note' }).getByRole('button').first().click();
  const preview = history.getByRole('region', { name: 'Aperçu de la version' });
  await expect(preview).toContainText('+ - Lanterne 3 : à vérifier avant la nuit');
  for (const scheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    const axe = await new AxeBuilder({ page }).include('[data-memo-history]').analyze();
    expect(axe.violations.map((v) => `${scheme}: ${v.id}`)).toEqual([]);
  }
  await history.getByRole('button', { name: 'Restaurer cette version' }).click();
  await expect.poll(saved).toBe(text);
  await expect(preview).toContainText('Cette version est identique au texte actuel.');

  // The text it replaced is a version too.
  await expect(history.getByRole('button', { name: /Avant une restauration/ })).toBeVisible();

  await history.getByRole('button', { name: 'Supprimer l’historique' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Supprimer l’historique' }).click();
  await expect(history.locator('[data-memo-history-empty]')).toBeVisible();
  expect(await saved()).toBe(text);
  await history.getByRole('button', { name: 'Fermer l’historique' }).click();
  await expect(history).toBeHidden();
});
