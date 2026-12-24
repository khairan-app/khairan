// A summary's translation against the real core (#1028): asked from the page, written by the fake
// `claude`, shown beside the original, exported as shown, then deleted. Invented data only.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { expect, test } from '@playwright/test';
import { go, main } from './helpers';

test('a summary is translated, exported as shown and deleted, the original unchanged', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd} : ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'khairan-e2e-translation-'));
  const file = path.join(dir, 'atelier-hublot.vtt');
  fs.writeFileSync(file, 'WEBVTT\n\n00:00:01.000 --> 00:00:04.000\n<v Marie>On décide de garder le planning.\n');
  const { meeting_id: id } = await invoke('import_transcript', { path: file, title: 'Atelier Hublot', startedAt: '2026-03-04T10:00:00+01:00' });
  try {
    await invoke('regenerate_report', { id });
    await expect.poll(async () => (await invoke('get_meeting', { id })).report?.markdown ?? '', { timeout: 30_000 }).toContain('## En bref');
    const original = (await invoke('get_meeting', { id })).report.markdown as string;

    await go(page, `/meetings/${id}`);
    const report = main(page).locator('article.report');
    await expect(report).toBeVisible();
    await main(page).getByRole('button', { name: 'Traduire…' }).click();
    await page.getByRole('menuitem', { name: 'Anglais' }).click();
    const choice = main(page).getByRole('group', { name: 'Langue du compte rendu' });
    await expect(choice.getByRole('button', { name: 'Original' })).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
    await choice.getByRole('button', { name: 'Anglais' }).click();
    await expect(report).toHaveAttribute('lang', 'en');
    await expect(report).toContainText('Team daily');
    await expect(main(page).getByRole('button', { name: 'Modifier', exact: true })).toHaveCount(0);

    const exported = await invoke('export_meeting', { id, language: 'en' });
    expect(exported).toContain('Team daily');
    expect(await invoke('export_meeting', { id })).not.toContain('Team daily');
    expect((await invoke('get_meeting', { id })).report.markdown).toBe(original);

    await main(page).getByRole('button', { name: /^Exporter/ }).last().click();
    const download = page.waitForEvent('download');
    await page.getByRole('menuitem', { name: /^Enregistrer en Markdown/ }).click();
    expect((await download).suggestedFilename()).toBe('2026-03-04-atelier-hublot-en.md');

    await main(page).getByRole('button', { name: 'Supprimer la traduction' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Supprimer', exact: true }).click();
    await expect(choice).toHaveCount(0);
    await expect(report).toContainText('verrou de créneau');
  } finally {
    await page.request.post('/api/invoke/delete_meeting', { data: { id } });
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
