// A transcript's translation against the real core (#1028): asked from the panel, written by the
// fake `claude`, exported as subtitles with the original times, then deleted. Invented data only.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { expect, test } from '@playwright/test';
import { go } from './helpers';

const VTT = `WEBVTT

00:00:01.000 --> 00:00:04.250
<v Marie>On décide de garder le planning.

00:00:05.000 --> 00:00:08.500
<v Paul>Je relance le fournisseur avant vendredi.
`;

test('a transcript is translated, exported with the same times and deleted, the original unchanged', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd} : ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'khairan-e2e-transcript-translation-'));
  const file = path.join(dir, 'atelier-phare.vtt');
  fs.writeFileSync(file, VTT);
  const { meeting_id: id } = await invoke('import_transcript', { path: file, title: 'Atelier Phare', startedAt: '2026-03-05T10:00:00+01:00' });
  try {
    const original = await invoke('get_transcript', { id, includePrivate: true });
    const subtitles = (await invoke('export_meeting', { id, format: 'vtt' })) as string;

    await go(page, `/meetings/${id}?tab=transcript`);
    const panel = page.locator('#transcript-panel');
    await expect(panel.locator('li.seg')).toHaveCount(2);
    await panel.getByRole('button', { name: 'Traduire…' }).click();
    await page.getByRole('menuitem', { name: 'Anglais' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('2 phrases à traduire.');
    await expect(dialog).toContainText('1 demande');
    await dialog.getByRole('button', { name: 'Traduire', exact: true }).click();

    const choice = panel.getByRole('group', { name: 'Langue de la transcription' });
    await choice.getByRole('button', { name: 'Anglais' }).click({ timeout: 30_000 });
    await expect(panel.locator('li.seg p.text').filter({ hasText: '(in English)' })).toHaveCount(2);

    const translated = (await invoke('export_meeting', { id, format: 'vtt', language: 'en' })) as string;
    const times = (vtt: string) => vtt.split('\n').filter((l) => l.includes(' --> '));
    expect(times(translated)).toEqual(times(subtitles));
    expect(translated).toContain('(in English)');
    expect(await invoke('export_meeting', { id, format: 'vtt' })).toBe(subtitles);
    expect(await invoke('get_transcript', { id, includePrivate: true })).toEqual(original);

    await panel.getByRole('button', { name: /^Exporter/ }).click();
    const download = page.waitForEvent('download');
    await page.getByRole('menuitem', { name: /Sous-titres SRT/ }).click();
    expect((await download).suggestedFilename()).toBe('2026-03-05-atelier-phare-transcription-en.srt');

    await panel.getByRole('button', { name: 'Supprimer la traduction' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Supprimer', exact: true }).click();
    await expect(choice).toHaveCount(0);
    await expect(panel.locator('li.seg p.text').filter({ hasText: '(in English)' })).toHaveCount(0);
  } finally {
    await page.request.post('/api/invoke/delete_meeting', { data: { id } });
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
