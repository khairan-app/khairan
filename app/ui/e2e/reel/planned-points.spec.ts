// Points to raise (#1098) on the real core with the fake agent: lines prepared before a meeting,
// their state written by the summary, shown by the card, corrected and carried over.
import { expect, test } from '@playwright/test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { go } from './helpers';

test('points: their state comes with the summary, is corrected and carried over (#1098)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'khairan-e2e-points-'));
  const file = path.join(folder, 'revue.vtt');
  fs.writeFileSync(file, 'WEBVTT\n\n00:00:05.000 --> 00:00:09.000\n<v Moi>Le devis des lanternes est arrivé.</v>\n');
  const ids: string[] = [];
  try {
    const startedAt = new Date(Date.now() - 86_400_000);
    const held = (await invoke('import_transcript', { path: file, title: 'Revue des lanternes', startedAt: startedAt.toISOString() })) as { meeting_id: string };
    ids.push(held.meeting_id);
    // Lines written before the meeting, as its notes prepared while it was planned.
    for (const text of ['- [ ] Devis', '- [ ] Livraison']) {
      const ts = new Date(startedAt.getTime() - 600_000).toISOString();
      await invoke('restore_note', { meetingId: held.meeting_id, text, ts, atS: null, kind: 'text', private: false, source: 'user' });
    }
    const next = await invoke('plan_meeting', { title: 'Revue des lanternes', scheduledAt: new Date(Date.now() + 4 * 86_400_000).toISOString() });
    ids.push(next.id);
    await invoke('regenerate_report', { id: held.meeting_id });

    // Written before the page is opened: opened meanwhile, it can miss the event that says so.
    await expect.poll(async () => (await invoke('get_meeting', { id: held.meeting_id })).point_states?.length ?? 0, { timeout: 60_000 }).toBe(2);
    await go(page, `/meetings/${held.meeting_id}`);
    const detail = page.getByRole('region', { name: 'Détail de la réunion' });
    const card = detail.getByRole('region', { name: 'Points prévus' });
    await expect(card.getByRole('combobox', { name: 'État du point « Devis »' })).toHaveValue('covered', { timeout: 60_000 });
    await expect(card.getByRole('combobox', { name: 'État du point « Livraison »' })).toHaveValue('not_covered');
    await card.getByRole('button', { name: /Voir la transcription/ }).click();
    await expect(page.getByRole('complementary', { name: 'Transcription' })).toBeVisible();

    await card.getByRole('button', { name: 'Reporter' }).click();
    await page.getByRole('menuitem', { name: /Revue des lanternes/ }).click();
    await expect(card.getByRole('button', { name: /^Reporté · Revue des lanternes/ })).toBeVisible();
    expect((await invoke('get_meeting', { id: next.id })).notes.map((n: { text: string }) => n.text)).toEqual(['- [ ] Livraison']);
  } finally {
    for (const id of ids) await invoke('delete_meeting', { id });
    await invoke('empty_meeting_trash');
    fs.rmSync(folder, { recursive: true, force: true });
  }
});
