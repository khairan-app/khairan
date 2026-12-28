// « Importer des notes » (#1531), on both systems: the files are played in the browser (`intake.ts`).
import { expect, test, type Page } from '@playwright/test';
import { call, openPhone, shown, tab, type Os } from './phone';

const text = (name: string, body: string) => ({ name, mimeType: 'text/plain', buffer: Buffer.from(body) });
const give = (page: Page, ...files: ReturnType<typeof text>[]) => shown(page).locator('[data-pick="notes"]').setInputFiles(files);
const fromSettings = async (page: Page) => {
  await page.locator('[data-go="settings"]').tap();
  await shown(page).getByRole('button', { name: 'Importer des notes' }).tap();
};
const bring = (page: Page, n = 1) => shown(page).getByRole('button', { name: n === 1 ? 'Importer 1 note' : `Importer ${n} notes`, exact: true }).tap();
type Note = { title: string; confidential: boolean; project_id: number | null };
const notes = async (page: Page) => (await call<{ memos: Note[] }>(page, 'list_memo_summaries', { filter: { limit: 200 } })).memos;

for (const os of ['ios', 'android'] as Os[]) {
  test.describe(os, () => {
    test('says how to get the notes out of this phone’s app, then brings one file in', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      await fromSettings(page);
      const other = os === 'android' ? 'Depuis Notes d’Apple' : 'Depuis Samsung Notes';
      await expect(shown(page).getByText(os === 'android' ? 'Depuis Samsung Notes' : 'Depuis Notes d’Apple')).toBeVisible();
      await expect(shown(page).getByText(other)).toHaveCount(0);
      // An iPhone asks between photos and files first, unless told that no photo will do.
      const kinds = await shown(page).locator('[data-pick="notes"]').getAttribute('accept');
      expect(kinds).toBe(os === 'ios' ? '.md,.markdown,.txt,.zip' : null);
      await give(page, text('Courses.txt', 'Du pain'));
      await expect(shown(page).getByText('1 nouvelle note', { exact: true })).toBeVisible();
      await bring(page);
      await expect(shown(page).getByText('1 note importée', { exact: true })).toBeVisible();
      await shown(page).getByRole('button', { name: 'Voir les notes' }).tap();
      await expect(shown(page).locator('[data-note]')).toHaveCount(1);
      await expect(shown(page).locator('[data-note]')).toContainText('Courses');
    });

    test('several files are one import, and what cannot be read says why', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      await tab(page, 'notes').tap();
      await shown(page).getByRole('button', { name: 'Importer des notes…' }).tap();
      await give(page, text('a.txt', 'Un'), text('a.txt', 'Deux'), text('export.zip', 'made up'), text('lettre.docx', 'x'), text('vide.txt', ''));
      await expect(shown(page).getByText('4 nouvelles notes', { exact: true })).toBeVisible();
      await expect(shown(page).getByRole('heading', { name: '2 fichiers illisibles' })).toBeVisible();
      await expect(shown(page).locator('[data-unreadable]')).toContainText('lettre.docx');
      await expect(shown(page).locator('[data-unreadable]')).toContainText('La note est vide.');
      // The list of the notes is behind a tap.
      await expect(shown(page).locator('[data-found]')).toHaveCount(0);
      await shown(page).getByRole('button', { name: 'Voir la liste' }).tap();
      await expect(shown(page).locator('[data-found] li')).toHaveCount(4);
      await bring(page, 4);
      await expect(shown(page).getByText('4 notes importées', { exact: true })).toBeVisible();
      expect(await notes(page)).toHaveLength(4);
    });

    test('files whose notes are all here already bring nothing', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      await fromSettings(page);
      await give(page, text('a.txt', 'Un'));
      await bring(page);
      await shown(page).getByRole('button', { name: 'Importer d’autres fichiers' }).tap();
      await give(page, text('a.txt', 'Un'));
      await expect(shown(page).getByText('Aucune nouvelle note', { exact: true })).toBeVisible();
      await expect(shown(page).getByText('1 note est déjà là', { exact: true })).toBeVisible();
      await expect(shown(page).getByRole('button', { name: /^Importer \d/ })).toHaveCount(0);
      expect(await notes(page)).toHaveLength(1);
    });

    test('notes go where chosen, and are confidential in a confidential project', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      const project = await call<{ id: number }>(page, 'create_project', { name: 'Chantier secret' });
      await call(page, 'set_project_settings', { id: project.id, settings: { repoIds: null, connectors: null, correlation: null, confidential: true, retentionDays: null } });
      await fromSettings(page);
      await give(page, text('a.txt', 'Un'));
      const confidential = shown(page).getByRole('switch', { name: /^Confidentielles/ });
      await expect(confidential).not.toBeChecked();
      await shown(page).getByRole('button', { name: /^Destination/ }).tap();
      await page.getByRole('radio', { name: 'Chantier secret' }).tap();
      await expect(confidential).toBeChecked();
      await expect(confidential).toBeDisabled();
      await bring(page);
      await expect(shown(page).getByText('1 note importée', { exact: true })).toBeVisible();
      expect(await notes(page)).toMatchObject([{ project_id: project.id, confidential: true }]);
      await shown(page).getByRole('button', { name: 'Voir les notes' }).tap();
      await expect(shown(page).locator('[data-note]')).toHaveCount(1);
    });

    test('an import given up keeps what came in', async ({ page }) => {
      await openPhone(page, { os, empty: true, plays: { import: 'slow' } });
      await fromSettings(page);
      await give(page, text('a.txt', 'Un'), text('b.txt', 'Deux'));
      await bring(page, 2);
      await expect(shown(page).getByText('1 sur 2')).toBeVisible();
      await shown(page).getByRole('button', { name: 'Arrêter' }).tap();
      await expect(shown(page).getByText('Import arrêté. Choisissez les mêmes fichiers pour avoir le reste.')).toBeVisible();
      expect(await notes(page)).toHaveLength(1);
    });

    test('a long list of files is drawn as it is reached', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      await fromSettings(page);
      await give(page, ...Array.from({ length: 200 }, (_, i) => text(`note-${i}.txt`, `Texte ${i}`)));
      await shown(page).getByRole('button', { name: 'Voir la liste' }).tap();
      const lines = shown(page).locator('[data-found] li');
      await expect(lines.first()).toBeVisible();
      expect(await lines.count()).toBeLessThan(200);
    });
  });
}
