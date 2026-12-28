// « Partager » to Khairan from another app (#1459), on both systems. What the system gives is played in the browser
// (`shared.ts`); what it becomes on a phone is checked by the tests of the core.
import { expect, test, type Page } from '@playwright/test';
import { call, openPhone, opens, sheet, shown, startsRecording, tab, type Os } from './phone';

type Thing = { name: string; type?: string; content?: string; tooBig?: boolean };
type Play = { title?: string; text?: string; url?: string; files?: Thing[]; show?: boolean };

const share = (page: Page, what: Play) => page.evaluate((w) => window.dispatchEvent(new CustomEvent('playedshare', { detail: w })), what);
type Note = { id: number; title: string; confidential: boolean; project_id: number | null };
const notes = async (page: Page) => (await call<{ memos: Note[] }>(page, 'list_memo_summaries', { filter: { limit: 200 } })).memos;
const editor = (page: Page) => shown(page).locator('.cm-content');
const picture = (name: string): Thing => ({ name, type: 'image/png', content: 'made up' });

for (const os of ['ios', 'android'] as Os[]) {
  // Android opens the note; an iPhone was not asked to, and only says it came.
  const android = os === 'android';
  const given = (what: Play): Play => ({ ...what, show: android });
  const reach = async (page: Page) => {
    if (android) return;
    await page.getByRole('button', { name: 'Ouvrir', exact: true }).tap();
  };

  test.describe(os, () => {
    test('a text is a note', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      await share(page, given({ text: 'Acheter des bulbes' }));
      if (!android) {
        await expect(page.getByText('Une note est arrivée.', { exact: true })).toBeVisible();
        await expect(editor(page)).toHaveCount(0);
      }
      await reach(page);
      await expect(editor(page)).toContainText('Acheter des bulbes');
      // Read, not written in: no keyboard.
      await expect(editor(page)).not.toBeFocused();
      expect(await notes(page)).toMatchObject([{ title: '', confidential: false, project_id: null }]);
    });

    test('a page keeps its title, its link and what was selected', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      await share(page, given({ title: 'Le potager', url: 'https://example.org/potager', text: 'Semer en mars' }));
      await reach(page);
      await expect(shown(page).getByRole('textbox', { name: 'Titre' })).toHaveValue('Le potager');
      await expect(editor(page)).toContainText('example.org');
      await expect(editor(page)).toContainText('Semer en mars');
    });

    test('two pictures are one note', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      await share(page, given({ files: [picture('a.png'), picture('b.png')] }));
      await reach(page);
      const names = async () => {
        const [note] = await notes(page);
        return note ? (await call<{ name: string }[]>(page, 'list_memo_files', { memoId: note.id })).map((f) => f.name) : [];
      };
      await expect.poll(names).toEqual(['a.png', 'b.png']);
      expect(await notes(page)).toHaveLength(1);
    });

    test('a file that is refused is said, and the rest is kept', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      await share(page, given({ text: 'Gardé', files: [{ name: 'film.mov', tooBig: true }] }));
      await expect(page.getByText('« film.mov » dépasse 20 Mo')).toBeVisible();
      expect(await notes(page)).toHaveLength(1);
    });

    test('a file of notes opens the import, the files already given', async ({ page }) => {
      await openPhone(page, { os, empty: true });
      await share(page, given({ files: [{ name: 'Courses.md', content: '# Courses\n\nDu pain' }] }));
      await expect(shown(page).getByRole('heading', { name: 'Importer des notes' })).toBeVisible();
      await expect(shown(page).getByText('1 nouvelle note', { exact: true })).toBeVisible();
      expect(await notes(page)).toHaveLength(0);
      await shown(page).getByRole('button', { name: 'Importer 1 note', exact: true }).tap();
      await expect(shown(page).getByText('1 note importée', { exact: true })).toBeVisible();
    });

    test('shared before the app was open, it is there when it opens', async ({ page }) => {
      // Not `empty`: the phone is emptied once the page is there, and the note of this share may be made before.
      await openPhone(page, { os, plays: { share: 'Vu au marché' } });
      if (android) await expect(editor(page)).toContainText('Vu au marché');
      else await expect(page.getByText('Une note est arrivée.', { exact: true })).toBeVisible();
    });
  });
}

test('files of notes shared one after the other are all given to the import', async ({ page }) => {
  await openPhone(page, { os: 'android', empty: true });
  await share(page, { files: [{ name: 'Courses.md', content: '# Courses\n\nDu pain' }] });
  await expect(shown(page).getByText('1 nouvelle note', { exact: true })).toBeVisible();
  await share(page, { files: [{ name: 'Bulbes.txt', content: 'Des tulipes' }] });
  await expect(shown(page).getByText('2 nouvelles notes', { exact: true })).toBeVisible();
  await shown(page).getByRole('button', { name: 'Importer 2 notes', exact: true }).tap();
  await expect(shown(page).getByText('2 notes importées', { exact: true })).toBeVisible();
});

test('files of notes shared during an import wait for its end', async ({ page }) => {
  await openPhone(page, { os: 'android', empty: true, plays: { import: 'slow' } });
  await share(page, { files: [{ name: 'Courses.md', content: '# Courses\n\nDu pain' }] });
  await shown(page).getByRole('button', { name: 'Importer 1 note', exact: true }).tap();
  await expect(shown(page).getByText('Import en cours', { exact: true })).toBeVisible();
  await share(page, { files: [{ name: 'Bulbes.txt', content: 'Des tulipes' }] });
  await shown(page).getByRole('button', { name: 'Arrêter', exact: true }).tap();
  await expect(shown(page).getByText('1 note importée', { exact: true })).toBeVisible();
  await shown(page).getByRole('button', { name: 'Importer d’autres fichiers', exact: true }).tap();
  await expect(shown(page).getByText('1 nouvelle note', { exact: true })).toBeVisible();
  await expect(shown(page).getByRole('button', { name: 'Importer 1 note', exact: true })).toBeVisible();
});

test('many files refused at once do not cover the screen with messages', async ({ page }) => {
  await openPhone(page, { os: 'android', empty: true });
  const films = Array.from({ length: 20 }, (_, n) => ({ name: `film ${n + 1}.mov`, tooBig: true }));
  await share(page, { text: 'Gardé', files: films, show: true });
  await expect(page.getByText('« film 2.mov » dépasse 20 Mo')).toBeVisible();
  await expect(page.getByText('18 autres éléments n’ont pas été gardés.', { exact: true })).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(3);
});

test('behind the lock of Android, nothing is made before it is unlocked', async ({ page }) => {
  await openPhone(page, { os: 'android', empty: true });
  await page.evaluate(() => ((window as { playedLocked?: boolean }).playedLocked = true));
  await share(page, { text: 'Secret du voisin', show: true });
  await tab(page, 'notes').tap();
  await expect(page.getByText('Secret du voisin')).toHaveCount(0);
  expect(await notes(page)).toHaveLength(0);
  await page.evaluate(() => {
    (window as { playedLocked?: boolean }).playedLocked = false;
    window.dispatchEvent(new Event('playedunlock'));
  });
  await expect(editor(page)).toContainText('Secret du voisin');
});

test('what is shared with an app that cannot open waits for it, and nothing is said over the reason', async ({ page }) => {
  await openPhone(page, { closed: 'une raison', plays: { share: 'Acheter des bulbes' } });
  await page.clock.runFor(1000);
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await page.clock.runFor(1000);
  await expect(page.locator('.start')).toContainText('Une raison');
  expect(await page.locator('.toast').count()).toBe(0);
  await opens(page);
  await page.locator('.start').getByRole('button', { name: 'Réessayer' }).tap();
  await page.getByRole('button', { name: 'Ouvrir', exact: true }).tap();
  await expect(editor(page)).toContainText('Acheter des bulbes');
});

// The app gives the focus back to what had opened the sheet: this is not the user going back to that page.
test('while a sheet is open, the note is shown in its place', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  await shown(page).getByRole('button', { name: 'Ajouter une ligne à la note du jour' }).tap();
  await expect(sheet(page)).toBeVisible();
  await share(page, { text: 'Acheter des bulbes', show: true });
  await expect(editor(page)).toContainText('Acheter des bulbes');
  await expect(sheet(page)).toHaveCount(0);
});

// With a screen reader, a button is reached long after its message was read, and the page knows nothing of what is read meanwhile.
test('the message stays until something is touched, then leaves', async ({ page }) => {
  await openPhone(page, { empty: true });
  await share(page, { text: 'Acheter des bulbes' });
  const arrived = page.getByText('Une note est arrivée.', { exact: true });
  await expect(arrived).toBeVisible();
  await page.clock.runFor(120_000);
  await expect(arrived).toBeVisible();
  await tab(page, 'notes').tap();
  await page.clock.runFor(8000);
  await expect(arrived).toBeVisible();
  await page.clock.runFor(4000);
  await expect(arrived).toHaveCount(0);
});

test('of several notes that came one after the other, the last is offered', async ({ page }) => {
  await openPhone(page, { empty: true });
  for (const text of ['Acheter des bulbes', 'Semer en mars']) {
    await share(page, { text });
    await expect.poll(async () => (await notes(page)).length).toBe(text === 'Semer en mars' ? 2 : 1);
  }
  await page.getByRole('button', { name: 'Ouvrir', exact: true }).tap();
  await expect(editor(page)).toContainText('Semer en mars');
  await expect(page.locator('.toast')).toHaveCount(0);
});

test('during a recording, its screen stays and the note is offered', async ({ page }) => {
  await openPhone(page, { os: 'android', empty: true });
  await startsRecording(page);
  await share(page, { text: 'Pendant la réunion', show: true });
  await expect(page.getByText('Une note est arrivée.', { exact: true })).toBeVisible();
  await expect(page.locator('[data-recording]')).toBeVisible();
  await page.getByRole('button', { name: 'Ouvrir', exact: true }).tap();
  await expect(editor(page)).toContainText('Pendant la réunion');
});
