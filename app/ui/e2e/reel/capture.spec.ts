// The quick capture window (#1179) on the real core: what it saves is in the notes of the main
// window, for both choices.
import { expect, test } from '@playwright/test';
import { go, main } from './helpers';

test('a line of the note of the day and a new note are saved', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  // Unique at each run of the test against the same data folder.
  const stamp = Date.now();
  let memoId: number | null = null;
  try {
    await page.goto('/capture.html?backend=http');
    const field = page.getByRole('textbox');
    await expect(field).toBeFocused();
    await page.getByRole('radio', { name: 'Note du jour', exact: true }).click();
    await field.fill(`Ligne rapide ${stamp}`);
    await field.press('ControlOrMeta+Enter');
    await expect(field).toHaveValue('');

    await page.getByRole('radio', { name: 'Nouvelle note', exact: true }).click();
    await field.fill(`Note rapide ${stamp}\nAvec sa suite`);
    await page.getByRole('switch', { name: 'Confidentielle' }).check();
    await page.getByRole('button', { name: 'Enregistrer' }).click();
    await expect(field).toHaveValue('');
    await expect(page.getByRole('alert')).toHaveCount(0);

    await go(page, '/notes');
    const list = main(page).getByRole('region', { name: 'Liste des notes' });
    // Confidential: the list shows none of its text. The latest one is the note just saved.
    await expect(list).not.toContainText(`Note rapide ${stamp}`);
    await list.getByRole('link', { name: /Confidentielle/ }).first().click();
    await expect(page).toHaveURL(/#\/notes\/\d+/);
    memoId = Number(/notes\/(\d+)/.exec(page.url())![1]);
    const editor = main(page).getByRole('region', { name: 'Détail de la note' });
    await expect(editor.getByRole('textbox', { name: 'Texte de la note' })).toContainText(`Note rapide ${stamp}`);
    await expect(editor.getByRole('switch', { name: 'Confidentielle' })).toBeChecked();

    await go(page, '/today');
    await expect(main(page).locator('a[data-day-note]')).toContainText(`Ligne rapide ${stamp}`);
  } finally {
    // The other tests share the data folder, and expect no note of the day.
    const day = (await invoke('get_day_note')) as { id: number } | null;
    if (day) await invoke('delete_memo', { id: day.id });
    if (memoId !== null) await invoke('delete_memo', { id: memoId });
  }
});
