// The meetings' trash against the real core (#1258): delete, undo, delete again, find it by its old
// address, restore, then delete for good.
import { expect, test } from '@playwright/test';
import { go } from './helpers';

test('a meeting goes to the trash, comes back, then is deleted for good', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd} : ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  // Planned, with a tag: it holds something of the user's, so it goes to the trash.
  const planned = await invoke('plan_meeting', { title: 'Atelier Phare', scheduledAt: new Date(Date.now() + 86_400_000).toISOString() });
  await invoke('tag_meetings', { ids: [planned.id], add: ['budget'] });
  try {
    await go(page, `/meetings/${planned.id}`);
    const detail = page.getByRole('region', { name: 'Détail de la réunion' });
    await detail.getByRole('button', { name: 'Supprimer la réunion' }).click();
    await page.getByRole('button', { name: 'Annuler', exact: true }).click();
    await expect(detail.getByRole('heading', { level: 1 })).toHaveText('Atelier Phare');
    await expect(page).toHaveURL(new RegExp(`#/meetings/${planned.id}`));

    await detail.getByRole('button', { name: 'Supprimer la réunion' }).click();
    await expect(page).toHaveURL(/#\/meetings$/);
    await go(page, `/meetings/${planned.id}`);
    await expect(detail.getByRole('heading', { name: 'Cette réunion est dans la corbeille' })).toBeVisible();
    await detail.getByRole('link', { name: 'Ouvrir la corbeille' }).click();
    const item = page.locator('[data-meeting-trash]').getByRole('article', { name: 'Atelier Phare' });
    await expect(item).toContainText('30 jours restants');
    await item.getByRole('button', { name: 'Restaurer' }).click();
    await expect(detail.getByRole('heading', { level: 1 })).toHaveText('Atelier Phare');
    expect((await invoke('get_meeting', { id: planned.id })).tags).toEqual(['budget']);

    await detail.getByRole('button', { name: 'Supprimer la réunion' }).click();
    await page.getByRole('link', { name: /^Corbeille/ }).click();
    await item.getByRole('button', { name: 'Supprimer définitivement' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Supprimer définitivement' }).click();
    await expect(item).toHaveCount(0);
    expect((await invoke('list_trashed_meetings')).meetings.map((m: { id: string }) => m.id)).not.toContain(planned.id);
  } finally {
    await page.request.post('/api/invoke/delete_meeting', { data: { id: planned.id } });
  }
});
